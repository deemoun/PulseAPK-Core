use super::{BTreeSet, File, Path, Read, Result, ZipArchive};
use apk::{
    Apk,
    manifest::SdkVersion,
    res::{EntryValue, ResourceRef, ResourceTable, Value},
};
use sha2::{Digest, Sha256};
use std::io::Seek;

#[derive(Debug)]
pub struct Overview {
    pub label: String,
    pub package: String,
    pub version: String,
    pub min: String,
    pub target: String,
    pub size: u64,
    pub dex: usize,
    pub classes: u64,
    pub methods: u64,
    pub abis: String,
    pub sha: String,
    pub certificate: Option<String>,
    pub icon: Option<Vec<u8>>,
}
fn sdk(v: SdkVersion) -> String {
    match v {
        SdkVersion::Level(n) => n.to_string(),
        SdkVersion::Codename(s) => s,
    }
}
fn number(bytes: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        bytes
            .get(at..at.checked_add(4).ok_or("DEX offset")?)
            .ok_or("Invalid DEX header")?
            .try_into()?,
    ) as usize)
}
fn uleb(data: &mut &[u8]) -> Result<u32> {
    let mut v = 0;
    for shift in (0..35).step_by(7) {
        let (&b, next) = data.split_first().ok_or("Truncated class data")?;
        *data = next;
        if shift == 28 && b > 15 {
            return Err("Invalid class count".into());
        }
        v |= u32::from(b & 127) << shift;
        if b < 128 {
            return Ok(v);
        }
    }
    Err("Invalid ULEB128".into())
}
// method_ids includes references to other classes. Only count definitions in class_data_item.
fn counts(bytes: &[u8]) -> Result<(u64, u64)> {
    if !bytes.starts_with(b"dex\n") {
        return Err("Invalid DEX".into());
    }
    let count = number(bytes, 96)?;
    let offset = number(bytes, 100)?;
    if count > bytes.len().saturating_sub(offset) / 32 {
        return Err("Invalid class definitions".into());
    }
    let mut methods = 0;
    for i in 0..count {
        let at = number(bytes, offset + i * 32 + 24)?;
        if at == 0 {
            continue;
        }
        let mut data = bytes.get(at..).ok_or("Invalid class data")?;
        uleb(&mut data)?;
        uleb(&mut data)?;
        methods += u64::from(uleb(&mut data)?) + u64::from(uleb(&mut data)?);
    }
    Ok((count as u64, methods))
}
fn icon(apk: &mut Apk<File>, m: &apk::Manifest) -> Option<Vec<u8>> {
    let Value::Reference(ResourceRef::Id(id)) = m
        .application()?
        .attr(Some("http://schemas.android.com/apk/res/android"), "icon")?
    else {
        return None;
    };
    let bytes = apk.read_limited("resources.arsc", 128 << 20).ok()?;
    let table = ResourceTable::parse(&bytes).ok()?;
    let resource = table.get(*id)?;
    let path = resource
        .values()
        .filter_map(|(cfg, value)| {
            if let EntryValue::Simple(Value::String(path)) = value
                && (path.ends_with(".png") || path.ends_with(".webp"))
            {
                Some((cfg.density().0, path))
            } else {
                None
            }
        })
        .max_by_key(|v| v.0)?
        .1;
    apk.read_limited(&path, 4 << 20).ok()
}
pub fn read(path: &Path) -> Result<Overview> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    file.rewind()?;
    let mut zip = ZipArchive::new(file)?;
    let (mut dex, mut classes, mut methods) = (0, 0, 0);
    let mut abis = BTreeSet::new();
    let mut budget = 512u64 << 20;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = f.name()?;
        if let Some(rest) = name.strip_prefix("lib/")
            && let Some((abi, lib)) = rest.split_once('/')
            && lib.ends_with(".so")
            && !lib.contains('/')
            && abi.len() < 64
        {
            abis.insert(abi.to_string());
        }
        let Some(suffix) = name
            .strip_prefix("classes")
            .and_then(|n| n.strip_suffix(".dex"))
        else {
            continue;
        };
        if !suffix.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let limit = budget.min(256 << 20);
        if f.size() > limit || dex >= 128 {
            return Err("DEX size limit exceeded".into());
        }
        let mut buf = Vec::new();
        f.take(limit + 1).read_to_end(&mut buf)?;
        budget = budget
            .checked_sub(buf.len() as u64)
            .ok_or("DEX size limit exceeded")?;
        if buf.len() as u64 > limit {
            return Err("DEX size limit exceeded".into());
        }
        let (c, m) = counts(&buf)?;
        dex += 1;
        classes += c;
        methods += m;
    }
    let mut apk = Apk::open(path)?;
    let manifest = apk.manifest()?;
    let package = manifest.package().unwrap_or("—").to_owned();
    let label = apk
        .label()
        .ok()
        .flatten()
        .unwrap_or_else(|| package.clone());
    let certificate = apk::sign::verify(path).ok().map(|v| {
        v.signers()
            .iter()
            .map(|s| {
                let c = s.certificate();
                let digest: String = c
                    .sha256_fingerprint()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                format!("{}\nSHA-256  {digest}", c.subject())
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
    Ok(Overview {
        icon: icon(&mut apk, &manifest),
        label,
        package,
        version: format!(
            "{}  ·  versionCode {}",
            manifest.version_name().unwrap_or("—"),
            manifest
                .version_code()
                .map_or_else(|| "—".into(), |n| n.to_string())
        ),
        min: sdk(manifest.min_sdk()),
        target: manifest.target_sdk().map_or_else(|| "—".into(), sdk),
        size,
        dex,
        classes,
        methods,
        abis: abis.into_iter().collect::<Vec<_>>().join(", "),
        sha: format!("{:x}", hash.finalize()),
        certificate,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn definitions_exclude_external_references() {
        let bytes=pulse_dex::assemble(&[".class public Ldemo/A;\n.super Ljava/lang/Object;\n.method public static f()V\n    .locals 0\n    invoke-static {}, Lexternal/B;->other()V\n    return-void\n.end method\n"]).unwrap();
        assert_eq!(counts(&bytes).unwrap(), (1, 1));
        assert!(counts(&bytes[..100]).is_err());
    }
    #[test]
    #[ignore = "requires PULSE_TEST_APK"]
    fn real_overview() {
        let o = read(Path::new(&std::env::var_os("PULSE_TEST_APK").unwrap())).unwrap();
        eprintln!(
            "{} {} DEX {} classes {} methods icon={} signed={}",
            o.label,
            o.dex,
            o.classes,
            o.methods,
            o.icon.is_some(),
            o.certificate.is_some()
        );
        assert!(
            o.classes > 0
                && o.methods > 0
                && o.dex > 0
                && o.sha.len() == 64
                && !o.package.is_empty()
        );
    }
}
