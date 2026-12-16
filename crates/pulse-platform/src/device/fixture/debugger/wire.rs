// The ART debugger reports the width of each kind of identifier at connection time.
use std::io::{self, Error, ErrorKind};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Duration, timeout},
};

pub(super) type Result<T> = io::Result<T>;
pub(super) fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "Invalid fixture debugger response")
}

pub(super) struct Data(pub Vec<u8>, usize);
impl Data {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let end = self.1.checked_add(n).ok_or_else(invalid)?;
        let bytes = self.0.get(self.1..end).ok_or_else(invalid)?;
        self.1 = end;
        Ok(bytes)
    }
    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn word(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn count(&mut self) -> Result<u32> {
        let n = self.word()?;
        if n > 65536 {
            return Err(invalid());
        }
        Ok(n)
    }
    pub fn text(&mut self) -> Result<String> {
        let n = self.count()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    pub fn id(&mut self, size: usize) -> Result<u64> {
        if !(1..=8).contains(&size) {
            return Err(invalid());
        }
        let mut bytes = [0; 8];
        bytes[8 - size..].copy_from_slice(self.take(size)?);
        Ok(u64::from_be_bytes(bytes))
    }
}
pub(super) fn put(out: &mut Vec<u8>, id: u64, width: usize) {
    out.extend_from_slice(&id.to_be_bytes()[8 - width..]);
}
#[derive(Default, Clone, Copy)]
pub(super) struct Sizes {
    pub field: usize,
    pub method: usize,
    pub object: usize,
    pub class: usize,
    pub frame: usize,
}

pub(super) struct Wire {
    stream: TcpStream,
    seq: u32,
    pub sizes: Sizes,
    event: Option<Data>,
}
impl Wire {
    pub async fn open(port: u16) -> Result<Self> {
        let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        stream.set_nodelay(true)?;
        let hello = b"JDWP-Handshake";
        stream.write_all(hello).await?;
        let mut response = [0; 14];
        stream.read_exact(&mut response).await?;
        if &response != hello {
            return Err(invalid());
        }
        let mut wire = Self {
            stream,
            seq: 0,
            sizes: Sizes::default(),
            event: None,
        };
        let mut d = wire.call(1, 7, &[]).await?;
        let mut width = || match d.word()? {
            n @ (1..=8) => Ok(n as usize),
            _ => Err(invalid()),
        };
        wire.sizes = Sizes {
            field: width()?,
            method: width()?,
            object: width()?,
            class: width()?,
            frame: width()?,
        };
        Ok(wire)
    }

    async fn packet(&mut self) -> Result<Option<Data>> {
        let n = self.stream.read_u32().await?;
        if !(11..=4_194_304).contains(&n) {
            return Err(invalid());
        }
        let seq = self.stream.read_u32().await?;
        let flags = self.stream.read_u8().await?;
        let code = self.stream.read_u16().await?;
        let mut body = vec![0; n as usize - 11];
        self.stream.read_exact(&mut body).await?;
        match flags {
            0 if code == 0x4064 && self.event.is_none() => {
                self.event = Some(Data(body, 0));
                Ok(None)
            }
            128 if self.seq == seq && code == 0 => Ok(Some(Data(body, 0))),
            128 if code == 101 => Err(Error::new(ErrorKind::NotFound, "No source metadata")),
            _ => Err(Error::other(format!("Unexpected debugger response {code}"))),
        }
    }
    pub async fn call(&mut self, set: u8, cmd: u8, args: &[u8]) -> Result<Data> {
        timeout(Duration::from_secs(4), async {
            self.seq = self.seq.wrapping_add(1);
            let mut packet = ((11 + args.len()) as u32).to_be_bytes().to_vec();
            packet.extend(self.seq.to_be_bytes());
            packet.extend([0, set, cmd]);
            packet.extend(args);
            self.stream.write_all(&packet).await?;
            loop {
                if let Some(data) = self.packet().await? {
                    return Ok(data);
                }
            }
        })
        .await?
    }

    // Only readiness participates in select. Dropping a partial packet read
    // on a button press would desynchronize the stream.
    pub async fn ready(&self) -> Result<()> {
        if self.event.is_some() {
            return Ok(());
        }
        if self.stream.peek(&mut [0u8; 1]).await? == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
    pub async fn event(&mut self) -> Result<Data> {
        if self.event.is_none() {
            self.packet().await?;
        }
        self.event.take().ok_or_else(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_and_short_replies() {
        let mut b = vec![];
        put(&mut b, 0x1234, 4);
        put(&mut b, u64::MAX, 8);
        let mut d = Data(b, 0);
        assert_eq!(d.id(4).unwrap(), 0x1234);
        assert_eq!(d.id(8).unwrap(), u64::MAX);
        assert!(d.word().is_err());
        assert!(Data(vec![255; 4], 0).text().is_err());
        assert!(Data(vec![1; 12], 0).id(9).is_err());
    }
}
