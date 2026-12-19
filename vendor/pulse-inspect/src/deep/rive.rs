//! Selected Rive records. Stop at unknown wire types to preserve synchronization.
use super::*;
fn uint(b: &mut &[u8]) -> Result<u32> {
    let mut n = 0;
    for shift in (0..=28).step_by(7) {
        let (v, rest) = b.split_first().ok_or("short varint")?;
        *b = rest;
        if shift == 28 && *v > 15 {
            return Err("overflow".into());
        }
        n |= u32::from(*v & 127) << shift;
        if *v < 128 {
            return Ok(n);
        }
    }
    Err("invalid varint".into())
}
/// Inspect a Rive resource. An unsupported property yields a partial document.
pub fn inspect(path: &str, bytes: &[u8]) -> Result<Document> {
    let mut b = bytes.strip_prefix(b"RIVE").ok_or("Rive signature")?;
    let mut d = Document {
        path: path.into(),
        ..Default::default()
    };
    let major = uint(&mut b)?;
    let minor = uint(&mut b)?;
    let file = uint(&mut b)?;
    d.add(
        "rive",
        path,
        json!({"major":major,"minor":minor,"file":file}),
    )?;
    if major != 7 {
        return Err("expected Rive v7".into());
    }
    let mut ids = vec![];
    loop {
        let k = uint(&mut b)?;
        if k == 0 {
            break;
        }
        if ids.len() >= 4096 {
            return Err("key limit".into());
        }
        ids.push(k)
    }
    let mut types = BTreeMap::new();
    for chunk in ids.chunks(4) {
        let bits = word(b, 0)?;
        b = &b[4..];
        for (i, &id) in chunk.iter().enumerate() {
            types.insert(id, (bits >> (i * 2)) & 3);
        }
    }
    let mut board = None;
    while !b.is_empty() {
        let at = bytes.len() - b.len();
        let class = uint(&mut b)?;
        let mut label = String::new();
        let mut fields = serde_json::Map::new();
        loop {
            let k = uint(&mut b)?;
            if k == 0 {
                break;
            }
            let ty = match k {
                4 | 55 => 1,
                5 | 56 | 57 | 59..=62 | 149 | 236 | 376 | 536 | 583 => 0,
                7 | 8 | 11 | 12 | 58 => 2,
                _ => match types.get(&k) {
                    Some(&v) => v,
                    None => {
                        d.diagnostics
                            .push(format!("Unknown property {k} at object offset {at}"));
                        return Ok(d);
                    }
                },
            };
            match ty {
                0 => {
                    let number = uint(&mut b)?;
                    if fields.len() < 128 {
                        fields.insert(k.to_string(), json!(number));
                    }
                }
                1 => {
                    let n = uint(&mut b)? as usize;
                    let data = slice(b, 0, n)?;
                    if matches!(k, 4 | 55) && n <= 4096 {
                        label = utf(data)?.into()
                    }
                    b = &b[n..]
                }
                _ => {
                    if fields.len() < 128 {
                        fields.insert(k.to_string(), json!(word(b, 0)?));
                    }
                    b = b.get(4..).ok_or("short property")?;
                }
            }
        }
        let kind = match class {
            1 => "artboard",
            31 => "animation",
            53 => "state_machine",
            61 => "animation_state",
            _ => continue,
        };
        if class == 1 {
            board = Some(at)
        }
        d.add(
            kind,
            label,
            json!({"offset":at,"artboard":board,"numeric_properties":fields}),
        )?;
    }
    Ok(d)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn objects() {
        let b = b"RIVE\x07\x00\x01\x00\x01\x04\x01A\x00\x1f\x37\x01B\x00\x35\x37\x01C\x00";
        let d = inspect("demo.riv", b).unwrap();
        assert_eq!(d.items[1].name, "A");
        assert_eq!(d.items[2].name, "B");
        assert_eq!(d.items[3].kind, "state_machine");
        assert!(inspect("x", &b[..b.len() - 1]).is_err());
    }
}
