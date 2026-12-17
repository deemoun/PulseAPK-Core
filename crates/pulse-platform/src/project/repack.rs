//! Rebuild a single APK without unpacking member names onto the host.
use super::*;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};
pub type Changes = BTreeMap<String, Arc<Vec<u8>>>;

pub fn fingerprint(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
pub fn compile(source: &str, table: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut linker = link::Linker::new()?;
    if let Some(t) = table {
        linker.app(&apk::res::ResourceTable::parse(t)?)?;
    }
    let out = linker.compile(source)?;
    link::decode(&out)?;
    Ok(out)
}
pub fn compatible(first: &Path, second: &Path) -> Result<bool> {
    let signers = |p: &Path| -> Result<BTreeSet<_>> {
        Ok(apk::sign::verify(p)?
            .signers()
            .iter()
            .map(|s| s.certificate().sha256_fingerprint().to_vec())
            .collect())
    };
    let a = signers(first)?;
    Ok(!a.is_empty() && a == signers(second)?)
}
pub fn write(
    input: &Path,
    output: &Path,
    digest: &str,
    mut edits: Changes,
    mut running: impl FnMut() -> bool,
) -> Result<()> {
    if fingerprint(input)? != digest {
        return Err("APK changed. Reload before rebuilding.".into());
    }
    let mut src = ZipArchive::new(File::open(input)?)?;
    let mut out = ZipWriter::new(io::BufWriter::new(File::create_new(output)?));
    let mut expected = BTreeMap::new();
    for i in 0..src.len() {
        if !running() {
            return Err("Cancelled".into());
        }
        let mut entry = src.by_index(i)?;
        let name = entry.name()?.into_owned();
        if signature(&name) {
            continue;
        }
        let method = entry.compression();
        let replacement = edits.remove(&name);
        if expected
            .insert(name.clone(), (method, replacement.clone(), entry.crc32()))
            .is_some()
        {
            return Err("Duplicate entry".into());
        }
        if replacement.is_none() && method == Method::Deflated {
            out.raw_copy_file(entry)?;
            continue;
        }
        let mut opt = SimpleFileOptions::default().compression_method(method);
        if method == Method::Stored {
            opt = opt.with_alignment(alignment(&name))
        }
        out.start_file(&name, opt)?;
        if let Some(b) = replacement {
            out.write_all(&b)?
        } else {
            io::copy(&mut entry, &mut out)?;
        }
    }
    if !edits.is_empty() {
        return Err("Unknown replacement path".into());
    }
    out.finish()?.flush()?;
    let mut check = ZipArchive::new(File::open(output)?)?;
    if check.len() != expected.len() || !expected.contains_key("AndroidManifest.xml") {
        return Err("Incomplete APK".into());
    }
    for (path, (method, changed, crc)) in expected {
        if !running() {
            return Err("Cancelled".into());
        }
        let mut f = check.by_name(&path)?;
        if f.compression() != method
            || (method == Method::Stored
                && f.data_start()
                    .is_none_or(|n| n % u64::from(alignment(&path)) != 0))
        {
            return Err(format!("Invalid ZIP layout: {path}").into());
        }
        if let Some(bytes) = changed {
            let mut actual = Sha256::new();
            io::copy(&mut f, &mut actual)?;
            if actual.finalize() != Sha256::digest(&*bytes) {
                return Err(format!("Verification failed: {path}").into());
            }
        } else {
            if f.crc32() != crc {
                return Err("Unexpected CRC change".into());
            }
            io::copy(&mut f, &mut io::sink())?;
        }
    }
    Ok(())
}
fn alignment(name: &str) -> u16 {
    if name.starts_with("lib/") && name.ends_with(".so") {
        16384
    } else {
        4
    }
}

/// Follow resource references, including adaptive launcher foreground drawables.
pub fn links(path: &Path, xml: &[u8], launcher: bool) -> Result<Vec<String>> {
    use apk::res::{EntryValue, ResourceRef, ResourceTable, Value};
    let mut apk = apk::Apk::open(path)?;
    let data = apk.read_limited("resources.arsc", 128 << 20)?;
    let t = ResourceTable::parse(&data)?;
    let mut pending = vec![];
    if launcher {
        let m = apk.manifest()?;
        let app = m.application().ok_or("Missing application")?;
        for key in ["icon", "roundIcon"] {
            if let Some(Value::Reference(ResourceRef::Id(id))) =
                app.attr(Some("http://schemas.android.com/apk/res/android"), key)
            {
                pending.push(*id)
            }
        }
    } else if xml.starts_with(&[3, 0, 8, 0]) {
        let doc = apk::xml::Document::decode(xml)?;
        let mut elements = vec![&doc.root];
        while let Some(el) = elements.pop() {
            for attr in &el.attributes {
                if let Value::Reference(ResourceRef::Id(id)) = &attr.value {
                    pending.push(*id)
                }
            }
            elements.extend(el.elements());
        }
    }
    let mut seen = BTreeSet::new();
    let mut paths = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if seen.len() >= 128 {
            break;
        }
        if !seen.insert(id.0) {
            continue;
        }
        if let Some(res) = t.get(id) {
            for (_, v) in res.values() {
                match v {
                    EntryValue::Simple(Value::Reference(ResourceRef::Id(next))) => {
                        pending.push(next)
                    }
                    EntryValue::Simple(Value::String(p)) if p.starts_with("res/") => {
                        if launcher
                            && p.ends_with(".xml")
                            && let Ok(b) = apk.read_limited(&p, 1 << 20)
                            && let Ok(doc) = apk::xml::Document::decode(&b)
                        {
                            for el in doc.root.elements().filter(|e| e.name == "foreground") {
                                for a in &el.attributes {
                                    if let Value::Reference(ResourceRef::Id(i)) = &a.value {
                                        pending.push(*i)
                                    }
                                }
                            }
                        }
                        paths.insert(p);
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(paths.into_iter().collect())
}
