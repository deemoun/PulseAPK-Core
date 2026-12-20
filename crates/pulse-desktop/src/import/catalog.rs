//! Bounded, read-only views. Never load JVM classes or run archive contents.
use super::{archive::Entry, *};
use std::{
    fs::File,
    io::{Read, Write},
};
use zip::ZipArchive;

type Result<T> = std::result::Result<T, &'static str>;
pub(super) fn ext(p: &Path, s: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(s))
}
pub(super) fn is_catalog(p: &Path) -> bool {
    ["dex", "aab", "aar", "jar", "obb"]
        .iter()
        .any(|s| ext(p, s))
}
fn dex_bytes(p: &Path) -> Result<Vec<u8>> {
    let f = File::open(p).map_err(|_| "InvalidApk")?;
    let mut b = Vec::new();
    f.take((256 << 20) + 1)
        .read_to_end(&mut b)
        .map_err(|_| "BundleInvalid")?;
    if b.len() > 256 << 20 {
        return Err("BundleLimit");
    }
    Ok(b)
}
pub(super) fn scan(path: &Path) -> Result<Vec<Entry>> {
    let mut total = 0usize;
    if ext(path, "dex") {
        let bytes = dex_bytes(path)?;
        return pulse_dex::DexFile::index(&bytes)
            .map_err(|_| "BadArchive")?
            .into_iter()
            .enumerate()
            .map(|(n, name)| {
                total += name.len();
                if total > 32 << 20 || n >= 500_000 {
                    return Err("BundleLimit");
                }
                Ok(Entry {
                    name,
                    index: Some(n),
                    size: 0,
                    crc: 0,
                })
            })
            .collect();
    }
    let mut z = open(path)?;
    if ext(path, "aab")
        && (z.index_for_name("BundleConfig.pb").is_none()
            || z.index_for_name("base/manifest/AndroidManifest.xml")
                .is_none())
    {
        return Err("BadArchive");
    }
    if z.len() > 150_000 {
        return Err("BundleLimit");
    }
    let mut rows = Vec::new();
    for n in 0..z.len() {
        let f = z.by_index_raw(n).map_err(|_| "BadArchive")?;
        if !f.is_file() || f.is_symlink() {
            continue;
        }
        let name = f.name().map_err(|_| "BadArchive")?.into_owned();
        total += name.len();
        if name.len() > 1024 || total > 32 << 20 {
            return Err("BundleLimit");
        }
        rows.push(Entry {
            name,
            size: f.size(),
            index: Some(n),
            crc: f.crc32(),
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(rows)
}
fn open(path: &Path) -> Result<ZipArchive<File>> {
    ZipArchive::new(File::open(path).map_err(|_| "BadArchive")?).map_err(|_| "BadArchive")
}
fn member<'a>(z: &'a mut ZipArchive<File>, e: &Entry) -> Result<zip::read::ZipFile<'a, File>> {
    let f = z
        .by_index(e.index.ok_or("BadArchive")?)
        .map_err(|_| "BadArchive")?;
    if f.size() != e.size
        || f.crc32() != e.crc
        || f.name().map_err(|_| "BadArchive")? != e.name
        || !f.is_file()
        || f.is_symlink()
    {
        return Err("BadArchive");
    }
    Ok(f)
}
pub(super) fn preview(path: &Path, e: &Entry, java: bool) -> Result<String> {
    if ext(path, "dex") {
        let dex = pulse_dex::DexFile::from_bytes(&dex_bytes(path)?).map_err(|_| "BadArchive")?;
        let n = e.index.ok_or("BadArchive")?;
        if dex.classes().get(n) != Some(&e.name) {
            return Err("BadArchive");
        }
        let text = if java {
            dex.java_at(n).map(|v| v.text)
        } else {
            dex.smali_at(n)
        };
        return text.map_err(|_| "BadArchive");
    }
    let mut z = open(path)?;
    let mut b = Vec::new();
    let limit = if e.name.ends_with(".class") {
        4 << 20
    } else {
        64 << 10
    };
    member(&mut z, e)?
        .take(limit)
        .read_to_end(&mut b)
        .map_err(|_| "BadArchive")?;
    if e.name.ends_with(".class") {
        return class_outline(&b).ok_or("BadArchive");
    }
    if let Ok(text) = std::str::from_utf8(&b)
        && !text.contains('\0')
    {
        return Ok(text.into());
    }
    Ok(b.chunks(16)
        .take(256)
        .enumerate()
        .map(|(i, line)| format!("{:06x}   {:02x?}\n", 16 * i, line))
        .collect())
}
pub(super) fn export(
    path: &Path,
    e: &Entry,
    dir: &Path,
    stop: &AtomicBool,
    java: bool,
) -> Result<PathBuf> {
    if e.size > 4_u64 << 30 {
        return Err("BundleLimit");
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "BundleWrite")?;
    let name = if ext(path, "dex") {
        let text = preview(path, e, java)?;
        tmp.write_all(text.as_bytes()).map_err(|_| "BundleWrite")?;
        format!(
            "{}.{}",
            e.name.trim_end_matches(';'),
            if java { "java" } else { "smali" }
        )
    } else {
        let mut z = open(path)?;
        archive::copy(member(&mut z, e)?, tmp.as_file_mut(), e.size, stop)?;
        e.name.clone()
    };
    let leaf = name.rsplit('/').next().unwrap_or_default();
    let safe = leaf
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(140)
        .collect::<String>();
    let dest = dir.join(format!(
        "entry-{}-{}",
        e.index.unwrap_or(0),
        safe.trim_end_matches('.')
    ));
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    tmp.persist_noclobber(&dest).map_err(|_| "FileExists")?;
    Ok(dest)
}

// JVM class file constant pool followed by field and method descriptors.
fn class_outline(mut b: &[u8]) -> Option<String> {
    fn u2(b: &mut &[u8]) -> Option<u16> {
        let mut v = [0; 2];
        b.read_exact(&mut v).ok()?;
        Some(u16::from_be_bytes(v))
    }
    fn u4(b: &mut &[u8]) -> Option<u32> {
        let mut v = [0; 4];
        b.read_exact(&mut v).ok()?;
        Some(u32::from_be_bytes(v))
    }
    if u4(&mut b)? != 0xcafebabe {
        return None;
    }
    let minor = u2(&mut b)?;
    let mut s = format!("JVM {}.{minor}\n", u2(&mut b)?);
    let count = u2(&mut b)? as usize;
    let mut utf = vec![""; count];
    let mut i = 1;
    while i < count {
        let tag = *b.split_off_first()?;
        let n = match tag {
            1 => {
                let n = u2(&mut b)? as usize;
                utf[i] = std::str::from_utf8(b.get(..n)?).unwrap_or("…");
                n
            }
            3 | 4 | 9..=12 | 17 | 18 => 4,
            5 | 6 => {
                i += 1;
                8
            }
            7 | 8 | 16 | 19 | 20 => 2,
            15 => 3,
            _ => return None,
        };
        b = b.get(n..)?;
        i += 1;
    }
    b = b.get(6..)?;
    let interfaces = u2(&mut b)? as usize;
    b = b.get(interfaces * 2..)?;
    for kind in ["Fields", "Methods"] {
        s.push_str(&format!("\n{kind}\n"));
        for _ in 0..u2(&mut b)? {
            let flags = u2(&mut b)?;
            let name = utf.get(u2(&mut b)? as usize)?;
            let descriptor = utf.get(u2(&mut b)? as usize)?;
            if flags & 1 != 0 {
                s.push_str("public ")
            }
            if flags & 8 != 0 {
                s.push_str("static ")
            }
            s.push_str(&format!("{name}  {descriptor}\n"));
            if s.len() > 1 << 20 {
                return None;
            }
            for _ in 0..u2(&mut b)? {
                u2(&mut b)?;
                let n = u4(&mut b)? as usize;
                b = b.get(n..)?;
            }
        }
    }
    Some(s)
}
