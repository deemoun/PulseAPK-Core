use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use zip::ZipArchive;

type Result<T> = std::result::Result<T, &'static str>;
const MAX_SIZE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_PARTS: usize = 2048;

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub name: String,
    pub size: u64,
    pub(super) index: Option<usize>,
    pub(super) crc: u32,
}

pub(super) fn priority(name: &str) -> u8 {
    match name
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        n if n.ends_with(".obb") => 4,
        "universal.apk" => 0,
        "base.apk" | "base-master.apk" => 1,
        n if n.starts_with("config.") || n.starts_with("split_") => 3,
        _ => 2,
    }
}

pub(super) fn scan(path: &Path) -> Result<Vec<Entry>> {
    if super::catalog::is_catalog(path) {
        return super::catalog::scan(path);
    }
    let file = File::open(path).map_err(|_| "InvalidApk")?;
    let size = file.metadata().map_err(|_| "InvalidApk")?.len();
    let mut zip = ZipArchive::new(file).map_err(|_| "BundleInvalid")?;
    // Some exporters give a standalone APK a different extension.
    if zip.index_for_name("AndroidManifest.xml").is_some() {
        return Ok(vec![Entry {
            name: "APK".into(),
            size,
            index: None,
            crc: 0,
        }]);
    }
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i).map_err(|_| "BundleInvalid")?;
        let name = f.name().map_err(|_| "ZipUnsafe")?;
        if !name.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("apk") || ext.eq_ignore_ascii_case("obb")
        }) {
            continue;
        }
        if entries.len() >= MAX_PARTS || name.len() > 1024 {
            return Err("BundleLimit");
        }
        if f.encrypted()
            || !f.is_file()
            || f.is_symlink()
            || name.contains(['\\', ':'])
            || name.chars().any(char::is_control)
            || name.split('/').any(|p| matches!(p, "" | "." | ".."))
        {
            return Err("BundleInvalid");
        }
        if !names.insert(name.to_lowercase()) {
            return Err("ZipAmbiguous");
        }
        entries.push(Entry {
            name: name.into_owned(),
            size: f.size(),
            index: Some(i),
            crc: f.crc32(),
        });
    }
    if !entries
        .iter()
        .any(|e| !super::catalog::ext(Path::new(&e.name), "obb"))
    {
        return Err("BundleInvalid");
    }
    entries.sort_by_cached_key(|e| (priority(&e.name), e.name.to_lowercase()));
    Ok(entries)
}

pub(super) fn copy(
    mut src: impl Read,
    out: &mut File,
    expected: u64,
    stop: &AtomicBool,
) -> Result<()> {
    let mut buf = [0; 65536];
    let mut total = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled");
        }
        let n = src.read(&mut buf).map_err(|_| "BundleInvalid")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > expected {
            return Err("BundleInvalid");
        }
        out.write_all(&buf[..n]).map_err(|_| "BundleWrite")?;
    }
    if total != expected {
        return Err("BundleInvalid");
    }
    Ok(())
}

pub(super) fn extract(
    path: &Path,
    entry: &Entry,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf> {
    if entry.size > MAX_SIZE {
        return Err("BundleLimit");
    }
    let file = File::open(path).map_err(|_| "InvalidApk")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "BundleWrite")?;
    if let Some(i) = entry.index {
        let mut zip = ZipArchive::new(file).map_err(|_| "BundleInvalid")?;
        let f = zip.by_index(i).map_err(|_| "BundleInvalid")?;
        if f.name().map_err(|_| "BundleInvalid")? != entry.name
            || f.crc32() != entry.crc
            || f.size() != entry.size
            || !f.is_file()
        {
            return Err("BundleInvalid");
        }
        copy(f, tmp.as_file_mut(), entry.size, stop)?;
    } else {
        copy(file, tmp.as_file_mut(), entry.size, stop)?;
    }
    {
        let mut apk = ZipArchive::new(tmp.reopen().map_err(|_| "BundleWrite")?)
            .map_err(|_| "BundleInvalid")?;
        let manifest = apk
            .by_name("AndroidManifest.xml")
            .map_err(|_| "BundleInvalid")?;
        let mut bytes = Vec::new();
        const LIMIT: u64 = 16 * 1024 * 1024;
        manifest
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "BundleInvalid")?;
        if bytes.len() as u64 > LIMIT {
            return Err("BundleLimit");
        }
        let xml = pulse_platform::project::decode_xml(&bytes).map_err(|_| "BundleInvalid")?;
        if !roxmltree::Document::parse(&xml)
            .is_ok_and(|doc| doc.root_element().tag_name().name() == "manifest")
        {
            return Err("BundleInvalid");
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    // Never join an archive path to the filesystem or overwrite an earlier import.
    fn component(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .take(26)
            .collect()
    }
    let stem = component(&path.file_stem().unwrap_or_default().to_string_lossy());
    let mut prefix = format!("APK-{stem}");
    if entry.index.is_some() {
        let leaf = entry.name.rsplit('/').next().unwrap_or_default();
        let part = component(leaf.rsplit_once('.').map_or(leaf, |(s, _)| s));
        if !part.is_empty() {
            prefix.push('-');
            prefix.push_str(&part);
        }
    }
    for n in 0..1000 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let dest = dir.join(format!("{prefix}{suffix}.apk"));
        match tmp.persist_noclobber(&dest) {
            Ok(_) => return Ok(dest),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(_) => return Err("BundleWrite"),
        }
    }
    Err("FileExists")
}
