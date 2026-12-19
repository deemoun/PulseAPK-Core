use super::{BTreeSet, File, Path, Read, Result, ZipArchive};
use apk::{
    manifest::SdkVersion,
    res::{EntryValue, ResourceRef, ResourceTable, Value},
};
use sha2::{Digest, Sha256};
use std::io::Seek;

#[derive(Debug)]
pub struct Overview {
    pub flutter: Option<Flutter>,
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
    pub unverified_fingerprint: Option<String>,
    pub icon: Option<Vec<u8>>,
}
#[derive(Debug, Default)]
pub struct Flutter {
    pub assets: usize,
    pub engine_bytes: u64,
    pub app_bytes: u64,
    pub kernel: bool,
}
impl Flutter {
    fn record(&mut self, name: &str, size: u64) {
        if name.starts_with("assets/flutter_assets/") && !name.ends_with('/') {
            self.assets += 1;
            self.kernel |= name == "assets/flutter_assets/kernel_blob.bin";
        }
        if let Some((abi, lib)) = name.strip_prefix("lib/").and_then(|v| v.split_once('/'))
            && !abi.is_empty()
        {
            match lib {
                "libflutter.so" => self.engine_bytes = self.engine_bytes.saturating_add(size),
                "libapp.so" => self.app_bytes = self.app_bytes.saturating_add(size),
                _ => (),
            }
        }
    }
    fn detected(&self) -> bool {
        self.engine_bytes > 0 || self.kernel || (self.assets > 0 && self.app_bytes > 0)
    }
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
pub(super) fn counts(bytes: &[u8]) -> Result<(u64, u64)> {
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
// Read metadata from the central directory. Some Android builds include
// unlisted ZIP padding before the first entry. Signature verification below
// still runs on the unmodified file with the strict APK parser.
fn member(zip: &mut ZipArchive<File>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let f = zip.by_name(name)?;
    if f.size() > limit {
        return Err("Overview entry too large".into());
    }
    let mut bytes = Vec::new();
    f.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Overview entry too large".into());
    }
    Ok(bytes)
}
fn label(m: &apk::Manifest, table: Option<&ResourceTable<'_>>) -> Option<String> {
    let mut id = match m.label()? {
        Value::String(s) => return Some(s.clone()),
        Value::Reference(ResourceRef::Id(id)) => *id,
        _ => return None,
    };
    let table = table?;
    for _ in 0..32 {
        match table.get(id)?.default_value()? {
            EntryValue::Simple(Value::String(s)) => return Some(s),
            EntryValue::Simple(Value::Reference(ResourceRef::Id(next))) => id = next,
            _ => break,
        }
    }
    None
}
fn icon(
    zip: &mut ZipArchive<File>,
    m: &apk::Manifest,
    table: &ResourceTable<'_>,
) -> Option<Vec<u8>> {
    let Value::Reference(ResourceRef::Id(id)) = m
        .application()?
        .attr(Some("http://schemas.android.com/apk/res/android"), "icon")?
    else {
        return None;
    };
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
    member(zip, &path, 4 << 20).ok()
}
// This is metadata only. Never use it for trust decisions or upgrades.
fn embedded_fingerprint(path: &Path) -> Option<String> {
    use apk::sign::{BlockId, Certificate, SigningBlock};
    fn field<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
        let len = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let (v, rest) = data.get(4..)?.split_at_checked(len)?;
        *data = rest;
        Some(v)
    }
    let mut file = File::open(path).ok()?;
    let range = apk::archive::ApkLayout::read(&mut file)
        .ok()?
        .signing_block?;
    let len = range.end.checked_sub(range.start)?;
    if len > 8 << 20 {
        return None;
    }
    file.seek(std::io::SeekFrom::Start(range.start)).ok()?;
    let mut data = vec![0; len as usize];
    file.read_exact(&mut data).ok()?;
    let block = SigningBlock::parse(&data).ok()?;
    let mut scheme = block.get(BlockId::V3).or_else(|| block.get(BlockId::V2))?;
    let mut signers = field(&mut scheme)?;
    let mut signer = field(&mut signers)?;
    if !signers.is_empty() {
        return None;
    }
    let mut signed = field(&mut signer)?;
    field(&mut signed)?;
    let mut certs = field(&mut signed)?;
    let cert = Certificate::from_der(field(&mut certs)?).ok()?;
    Some(format!("SHA-256  {:x}", Sha256::digest(cert.der())))
}
pub fn read(path: &Path) -> Result<Overview> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash)?;
    file.rewind()?;
    let mut zip = ZipArchive::new(file)?;
    let (mut dex, mut classes, mut methods) = (0, 0, 0);
    let mut flutter = Flutter::default();
    let mut abis = BTreeSet::new();
    let mut budget = 512u64 << 20;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        let name = f.name()?;
        flutter.record(&name, f.size());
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
    let manifest = apk::Manifest::decode(&member(&mut zip, "AndroidManifest.xml", 16 << 20)?)?;
    let package = manifest.package().unwrap_or("—").to_owned();
    let bytes = member(&mut zip, "resources.arsc", 128 << 20).ok();
    let table = bytes.as_deref().and_then(|b| ResourceTable::parse(b).ok());
    let label = label(&manifest, table.as_ref()).unwrap_or_else(|| package.clone());
    let certificate = apk::sign::verify(path)
        .or_else(|_| apk::sign::verify_padded(path))
        .ok()
        .map(|v| {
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
        unverified_fingerprint: if certificate.is_none() {
            embedded_fingerprint(path)
        } else {
            None
        },
        flutter: flutter.detected().then_some(flutter),
        icon: table.as_ref().and_then(|t| icon(&mut zip, &manifest, t)),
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
    fn flutter_evidence_and_abi_totals() {
        let mut f = Flutter::default();
        f.record("lib/x86/libapp.so", 30);
        f.record("lib/x86/nested/libflutter.so", 1);
        f.record("assets/flutter_assets/", 0);
        assert!(!f.detected());
        f.record("lib/x86/libflutter.so", 90);
        f.record("lib/arm64-v8a/libflutter.so", 80);
        f.record("assets/flutter_assets/AssetManifest.bin", 6);
        assert!(f.detected());
        assert_eq!((f.engine_bytes, f.app_bytes, f.assets), (170, 30, 1));
        assert!(!f.kernel);
        let mut debug = Flutter::default();
        debug.record("assets/flutter_assets/kernel_blob.bin", 3);
        assert!(debug.detected() && debug.kernel);
    }
    #[test]
    fn definitions_exclude_external_references() {
        let bytes=pulse_dex::assemble(&[".class public Ldemo/A;\n.super Ljava/lang/Object;\n.method public static f()V\n    .locals 0\n    invoke-static {}, Lexternal/B;->other()V\n    return-void\n.end method\n"]).unwrap();
        assert_eq!(counts(&bytes).unwrap(), (1, 1));
        assert!(counts(&bytes[..100]).is_err());
    }
    #[test]
    #[ignore = "requires PULSE_TEST_APK"]
    fn padded_apk() {
        let path = std::path::PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let verified = apk::sign::verify_padded(&path).unwrap();
        assert_eq!(verified.certificate().subject(), "O=LocalSend");
        let temp = tempfile::tempdir().unwrap();
        let copy = temp.path().join("modified.apk");
        let mut data = std::fs::read(path).unwrap();
        for i in [31, 1024] {
            data[i] ^= 1;
            std::fs::write(&copy, &data).unwrap();
            assert!(apk::sign::verify_padded(&copy).is_err());
            data[i] ^= 1;
        }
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
