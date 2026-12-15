// Release assets and digests match the Android fixtures in .github/workflows/test.yml.
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Frida,
    Apktool,
    Signer,
}

mod frida;

struct Asset {
    file: &'static str,
    url: &'static str,
    digest: &'static str,
}
const APKTOOL: Asset = Asset {
    file: "apktool-3.0.2.jar",
    url: "https://github.com/iBotPeaches/Apktool/releases/download/v3.0.2/apktool_3.0.2.jar",
    digest: "eee4669a704a14e0623407e6701b0b91887e61e1e4049cb7a82833e14ae8b5fd",
};
const SIGNER: Asset = Asset {
    file: "uber-apk-signer-1.3.0.jar",
    url: "https://github.com/patrickfav/uber-apk-signer/releases/download/v1.3.0/uber-apk-signer-1.3.0.jar",
    digest: "e1299fd6fcf4da527dd53735b56127e8ea922a321128123b9c32d619bba1d835",
};

pub(crate) fn is_pinned_signer(bytes: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == SIGNER.digest
}

fn publish(path: &Path, bytes: &[u8], digest: &str) -> io::Result<()> {
    if format!("{:x}", Sha256::digest(bytes)) != digest {
        return Err(io::Error::other("SHA-256 mismatch. Download discarded."));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

async fn fetch(
    client: &reqwest::Client,
    dir: &Path,
    asset: &Asset,
    log: &mpsc::Sender<String>,
) -> io::Result<PathBuf> {
    let limit = if asset.file.ends_with(".tar.xz") {
        64
    } else {
        32
    } * 1024
        * 1024;
    let path = dir.join(asset.file);
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= limit as u64)
        && std::fs::read(&path)
            .is_ok_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == asset.digest)
    {
        let _ = log.try_send(format!("Verified cached {}\n", asset.file));
        return Ok(path);
    }
    let _ = log.try_send(format!("Downloading {} from GitHub…\n", asset.file));
    let mut response = client
        .get(asset.url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(io::Error::other)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(io::Error::other)? {
        if bytes.len() + chunk.len() > limit {
            return Err(io::Error::other("Unexpected download size."));
        }
        bytes.extend_from_slice(&chunk);
    }

    publish(&path, &bytes, asset.digest)?;
    let _ = log.try_send(format!("Verified {}\n", asset.file));
    Ok(path)
}

pub async fn install_one(
    root: &Path,
    tool: Tool,
    log: &mpsc::Sender<String>,
) -> io::Result<PathBuf> {
    let folder = root.join("rust/tools");
    std::fs::create_dir_all(&folder)?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(io::Error::other)?;
    match tool {
        Tool::Apktool => fetch(&client, &folder, &APKTOOL, log).await,
        Tool::Signer => fetch(&client, &folder, &SIGNER, log).await,
        Tool::Frida => frida::install(&client, &folder, log).await,
    }
}

pub async fn install(root: &Path, log: mpsc::Sender<String>) -> io::Result<(PathBuf, PathBuf)> {
    let apktool = install_one(root, Tool::Apktool, &log).await?;
    let signer = install_one(root, Tool::Signer, &log).await?;
    Ok((apktool, signer))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupted_download_keeps_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(APKTOOL.file);
        std::fs::write(&file, b"original").unwrap();
        assert!(publish(&file, b"invalid", APKTOOL.digest).is_err());
        assert_eq!(std::fs::read(file).unwrap(), b"original");
    }
    #[tokio::test]
    #[ignore = "downloads the pinned releases from GitHub"]
    async fn downloads() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = mpsc::channel(8);
        let (a, b) = install(dir.path(), tx).await.unwrap();
        assert!(a.is_file() && b.is_file());
        let (tx, mut rx) = mpsc::channel(8);
        assert_eq!(install(dir.path(), tx).await.unwrap(), (a, b));
        assert!(rx.recv().await.unwrap().contains("Verified cached"));
        assert!(rx.recv().await.unwrap().contains("Verified cached"));
    }
}
