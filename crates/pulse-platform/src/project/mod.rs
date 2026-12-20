// Native projects are deliberately distinct from Apktool projects.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};
use zip::{CompressionMethod as Method, ZipArchive, ZipWriter, write::SimpleFileOptions};
mod apktool;
pub mod audit;
pub mod explore;
mod link;
#[cfg(test)]
mod release_matrix;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildEngine {
    InApp,
    Imported,
    Apktool,
}

pub fn build_engine(root: &Path, enabled: bool) -> Option<BuildEngine> {
    if native(root) {
        Some(BuildEngine::InApp)
    } else if root.join("apktool.yml").is_file() {
        if enabled {
            Some(BuildEngine::Apktool)
        } else if root.join("AndroidManifest.xml").is_file() {
            Some(BuildEngine::Imported)
        } else {
            None
        }
    } else {
        None
    }
}

pub mod repack;
pub mod splits;
/// Decode one Android binary XML document with the same namespace handling as project export.
pub fn decode_xml(data: &[u8]) -> Result<String> {
    link::decode(data)
}
pub mod overview;
mod strings;
mod table;
pub const MARKER: &str = ".pulseapk/entries.json";
const LEGACY: &str = "pulse-project.json";
pub fn legacy(root: &Path) -> bool {
    !root.join(MARKER).is_file()
        && root.join(LEGACY).is_file()
        && root.join("files/AndroidManifest.xml").is_file()
}
pub fn native(root: &Path) -> bool {
    root.join(MARKER).is_file()
        || legacy(root)
        || (!root.join("apktool.yml").is_file() && root.join("AndroidManifest.xml").is_file())
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Serialize, Deserialize)]
struct Project {
    version: u8,
    entries: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    stored: bool,
    kind: Kind,
}
#[derive(Serialize, Deserialize)]
enum Kind {
    Raw,
    Xml,
    Strings, // Preview 5
    Table,
    Dex,
}

/// Map a Kotlin module ZIP key to a portable filename. Never use the raw
/// colon as a Windows stream separator. The project index retains the ZIP key.
pub fn portable_member(name: &str) -> std::borrow::Cow<'_, str> {
    if name.contains(':')
        && name
            .strip_prefix("META-INF/")
            .and_then(|s| s.strip_suffix(".kotlin_module"))
            .is_some_and(|s| !s.contains('/') && !s.starts_with(':') && !s.ends_with(':'))
    {
        name.replace(':', "%3A").into()
    } else {
        name.into()
    }
}

fn safe(name: &str) -> Result<()> {
    if name.len() > 4096
        || name.contains(['\\', ':', '\0'])
        || name.split('/').any(|s| {
            s.is_empty()
                || s == "."
                || s.ends_with(['.', ' '])
                || matches!(
                    s.split('.').next().unwrap().to_ascii_uppercase().as_str(),
                    "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
                )
                || ["COM", "LPT"].iter().any(|p| {
                    s.to_ascii_uppercase().starts_with(p)
                        && s.chars().nth(3).is_some_and(char::is_numeric)
                })
        })
    {
        return Err(format!("Unsafe archive path {name:?}").into());
    }
    Ok(())
}
// Android ZIP names are case-sensitive even on case-insensitive hosts.
#[derive(Default)]
struct Paths {
    exact: BTreeSet<String>,
    counts: std::collections::BTreeMap<String, usize>,
}
impl Paths {
    fn next(&mut self, root: &Path, name: &str, old: bool) -> Result<PathBuf> {
        if !self.exact.insert(name.to_owned()) {
            return Err("Duplicate ZIP entry".into());
        }
        let disk = portable_member(name);
        let n = self.counts.entry(disk.to_lowercase()).or_default();
        *n += 1;
        let dir = match (*n, old) {
            (1, true) => root.join("files"),
            (1, false) => root.to_owned(),
            (_, true) => root.join("case-variants").join(n.to_string()),
            (_, false) => root.join(".pulseapk/case-variants").join(n.to_string()),
        };
        Ok(dir.join(disk.as_ref()))
    }
}
fn signature(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.starts_with("META-INF/")
        && (n == "META-INF/MANIFEST.MF"
            || n.starts_with("META-INF/SIG-")
            || [".SF", ".RSA", ".DSA", ".EC"]
                .iter()
                .any(|s| n.ends_with(s)))
}
fn dex(name: &str) -> bool {
    name.strip_prefix("classes")
        .and_then(|s| s.strip_suffix(".dex"))
        .is_some_and(|s| s.bytes().all(|c| c.is_ascii_digit()))
}
fn check_tree(root: &Path, depth: usize) -> Result<()> {
    let info = root.symlink_metadata()?;
    if info.is_file() {
        return Ok(());
    }
    if !info.is_dir() || depth > 96 {
        return Err("Unsupported project link, file or depth".into());
    }
    for e in root.read_dir()? {
        check_tree(&e?.path(), depth + 1)?;
    }
    Ok(())
}
fn smali(root: &Path, name: &str) -> PathBuf {
    root.join(if name == "classes.dex" {
        "smali".into()
    } else {
        format!("smali_{}", name.trim_end_matches(".dex"))
    })
}
fn decode(input: &Path, root: &Path, resources: bool, sources: bool) -> Result<()> {
    decode_selected(input, root, resources, resources, |_| sources)
}
fn decode_selected(
    input: &Path,
    root: &Path,
    resources: bool,
    manifest: bool,
    selected: impl Fn(&str) -> bool,
) -> Result<()> {
    let mut zip = ZipArchive::new(File::open(input)?)?;
    fs::create_dir(root)?;
    fs::create_dir(root.join(".pulseapk"))?;
    let scratch = tempfile::tempdir_in(root)?;
    let mut entries = vec![];
    let mut total = 0u64;
    let mut paths = Paths::default();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name()?.into_owned();
        safe(&portable_member(&name))?;
        if signature(&name) {
            continue;
        }
        if f.is_symlink() {
            return Err("Archive links are unsupported".into());
        }
        let stored = f.compression() == Method::Stored;
        let size = f.size();
        total = total.saturating_add(size);
        if size > 512 * 1024 * 1024 || total > 2 * 1024 * 1024 * 1024 {
            return Err("APK extraction limit exceeded".into());
        }
        if name
            .split('/')
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case(".pulseapk"))
        {
            return Err("Reserved APK entry .pulseapk".into());
        }
        let dest = paths.next(root, &name, false)?;
        fs::create_dir_all(dest.parent().unwrap())?;
        let kind = if dex(&name) && selected(&name) {
            let path = scratch.path().join(&name);
            extract(&mut f, &path, size)?;
            pulse_dex::decode(&path, smali(root, &name))?;
            if name != "classes.dex" {
                let originals = root.join(".pulseapk/original-dex");
                fs::create_dir_all(&originals)?;
                fs::rename(path, originals.join(&name))?;
            }
            Kind::Dex
        } else if (manifest && name == "AndroidManifest.xml")
            || resources
                && (name == "resources.arsc"
                    || (name.starts_with("res/")
                        && !name.starts_with("res/raw")
                        && name.ends_with(".xml")))
        {
            let mut data = Vec::new();
            f.take(size + 1).read_to_end(&mut data)?;
            if data.len() as u64 != size {
                return Err("Wrong entry length".into());
            }
            if name == "resources.arsc" {
                table::decode(&data, root)?;
                Kind::Table
            } else if data.starts_with(&[3, 0, 8, 0]) {
                let xml = link::decode(&data).map_err(|e| format!("{name} decode: {e}"))?;
                File::create_new(dest)?.write_all(xml.as_bytes())?;
                // Optimized APKs can strip definitions required to recompile
                // custom attributes. Retain the exact original binary XML.
                let original = original_xml(root, &name);
                fs::create_dir_all(original.parent().unwrap())?;
                File::create_new(original)?.write_all(&data)?;
                Kind::Xml
            } else if name == "AndroidManifest.xml" {
                return Err("Expected binary Android manifest".into());
            } else {
                File::create_new(dest)?.write_all(&data)?;
                Kind::Raw
            }
        } else {
            extract(&mut f, &dest, size)?;
            Kind::Raw
        };
        entries.push(Entry { name, stored, kind });
    }
    if !entries.iter().any(|e| e.name == "AndroidManifest.xml") {
        return Err("Missing Android manifest".into());
    }
    fs::write(
        root.join(MARKER),
        serde_json::to_vec_pretty(&Project {
            version: 2,
            entries,
        })?,
    )?;
    Ok(())
}
fn extract(f: impl Read, path: &Path, size: u64) -> Result<()> {
    if io::copy(&mut f.take(size + 1), &mut File::create_new(path)?)? != size {
        return Err("Wrong entry length".into());
    }
    Ok(())
}
// A plain extracted APK has no entry index. Include APK payload paths only,
// so unrelated files in the chosen folder never become part of the app.
fn plain_folder(root: &Path, linked: bool) -> Result<Project> {
    fn collect(root: &Path, dir: &Path, entries: &mut Vec<Entry>, linked: bool) -> Result<()> {
        for entry in dir.read_dir()? {
            let path = entry?.path();
            let name = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Invalid filename")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            let leaf = path.file_name().unwrap().to_string_lossy();
            if linked
                && matches!(
                    name.as_str(),
                    "res" | "AndroidManifest.xml" | "resources.arsc"
                )
            {
                continue;
            }
            if leaf.starts_with('.') || signature(&name) {
                continue;
            }
            if path.is_dir() {
                if dir == root {
                    let dex_name = if name == "smali" {
                        Some("classes.dex".to_owned())
                    } else {
                        name.strip_prefix("smali_classes")
                            .map(|n| format!("classes{n}.dex"))
                            .filter(|n| dex(n))
                    };
                    if let Some(name) = dex_name {
                        entries.push(Entry {
                            name,
                            kind: Kind::Dex,
                            stored: false,
                        });
                        continue;
                    }
                    if !matches!(
                        name.as_str(),
                        "assets" | "lib" | "res" | "META-INF" | "kotlin"
                    ) {
                        continue;
                    }
                }
                if name == "res/values" || name.starts_with("res/values-") {
                    return Err("Missing .pulseapk resource table. Keep the hidden folder with decoded values.".into());
                }
                collect(root, &path, entries, linked)?;
                continue;
            }
            if dir == root
                && !dex(&name)
                && !matches!(name.as_str(), "AndroidManifest.xml" | "resources.arsc")
            {
                continue;
            }
            safe(&name)?;
            let mut kind = Kind::Raw;
            if name == "AndroidManifest.xml"
                || (name.starts_with("res/")
                    && !name.starts_with("res/raw")
                    && name.ends_with(".xml"))
            {
                let mut prefix = Vec::new();
                File::open(&path)?.take(256).read_to_end(&mut prefix)?;
                if prefix.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<') {
                    kind = Kind::Xml;
                }
            }
            let stored = name == "resources.arsc" || name.ends_with(".so") || dex(&name);
            entries.push(Entry { name, kind, stored });
        }
        Ok(())
    }
    let mut entries = vec![];
    collect(root, root, &mut entries, linked)?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Project {
        version: 2,
        entries,
    })
}

fn original_xml(root: &Path, name: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    root.join(".pulseapk/axml")
        .join(format!("{:x}", Sha256::digest(name.as_bytes())))
}

mod memory;
pub use memory::resolve_mode;
fn policy(mode: pulse_core::DexMode) -> pulse_dex::BuildMode {
    match mode {
        pulse_core::DexMode::Fast => pulse_dex::BuildMode::Fast,
        pulse_core::DexMode::Auto | pulse_core::DexMode::Balanced => pulse_dex::BuildMode::Balanced,
        pulse_core::DexMode::LowMemory => pulse_dex::BuildMode::LowMemory,
    }
}

#[cfg(test)]
fn build(root: &Path, output: &Path) -> Result<()> {
    build_mode(root, output, Default::default(), None)
}

fn build_mode(
    root: &Path,
    output: &Path,
    mode: pulse_core::DexMode,
    log: Option<&mpsc::Sender<String>>,
) -> Result<()> {
    check_tree(root, 0)?;
    let old = legacy(root);
    let index = root.join(if old { LEGACY } else { MARKER });
    let imported = !index.is_file() && root.join("apktool.yml").is_file();
    let scratch = tempfile::tempdir_in(output.parent().unwrap())?;
    let meta = imported
        .then(|| apktool::Metadata::read(root))
        .transpose()?;
    let linked = meta
        .as_ref()
        .map(|info| info.resources(root, scratch.path()))
        .transpose()?
        .flatten();
    let p: Project = if index.is_file() {
        serde_json::from_reader(File::open(index)?)?
    } else {
        plain_folder(root, linked.is_some())?
    };
    if !matches!(p.version, 1 | 2)
        || (linked.is_none() && !p.entries.iter().any(|e| e.name == "AndroidManifest.xml"))
    {
        return Err("Invalid PulseAPK project".into());
    }
    let dex_options = pulse_dex::BuildOptions {
        strict: std::env::var_os("PULSE_DEX_STRICT").is_some(),
        ..Default::default()
    };
    let progress = |name: &str, phase: &str| {
        if let Some(tx) = log {
            let _ = tx.try_send(format!("• {name} · {phase}\n"));
        }
    };
    let mut entries = p.entries;
    // Stage generated shards separately. Additional shards can follow the
    // numbered inputs, and must go through the usual ZIP collision checks.
    let staged = scratch.path().join("dex");
    if let Some(info) = &meta
        && entries.iter().any(|e| dex(&e.name))
    {
        fs::create_dir(&staged)?;
        // Do not silently discard noncanonical raw DEX names that the
        // Apktool importer would ignore (e.g. classes01.dex).
        for entry in entries.iter().filter(|e| dex(&e.name)) {
            let n = &entry.name[7..entry.name.len() - 4];
            if !n.is_empty() && (n.starts_with('0') || !n.parse::<u32>().is_ok_and(|i| i >= 2)) {
                return Err(format!("Invalid Apktool DEX name: {}", entry.name).into());
            }
        }
        entries.retain(|e| !dex(&e.name));
        pulse_dex::ApktoolFolder::open(root)?.build_with_mode(
            dex_options,
            policy(mode),
            |name, data| {
                File::create_new(staged.join(name))?.write_all(data)?;
                progress(name, "PulseDEX");
                entries.push(Entry {
                    name: name.to_owned(),
                    stored: info.stored(name) || root.join(name).is_file(),
                    kind: Kind::Dex,
                });
                Ok(())
            },
        )?;
    }
    let mut linker = link::Linker::new()?;
    let compiled = if entries.iter().any(|e| matches!(e.kind, Kind::Table)) {
        Some(table::build(root, &linker)?)
    } else {
        None
    };
    let lookup = compiled
        .as_deref()
        .map(apk::res::ResourceTable::parse)
        .transpose()?;
    if let Some(table) = lookup.as_ref() {
        linker.app(table)?;
    }
    let mut zip = ZipWriter::new(io::BufWriter::new(File::create_new(output)?));
    let mut paths = Paths::default();
    if let Some(info) = &meta {
        info.payload(root, linked, &mut zip, &mut paths.exact)?;
    }
    let mut next = entries.iter().filter(|e| dex(&e.name)).count() + 1;
    let mut extras = Vec::new();
    for Entry { name, stored, kind } in entries {
        let stored = stored || meta.as_ref().is_some_and(|info| info.stored(&name));
        safe(&portable_member(&name))?;
        if signature(&name) {
            return Err("Unexpected signature entry".into());
        }
        let path = paths.next(root, &name, old)?;
        let options = if stored {
            SimpleFileOptions::default()
                .compression_method(Method::Stored)
                .with_alignment(if name.starts_with("lib/") && name.ends_with(".so") {
                    16384
                } else {
                    4
                })
        } else {
            SimpleFileOptions::default().compression_method(Method::Deflated)
        };
        zip.start_file(&name, options)?;
        match kind {
            Kind::Raw => {
                io::copy(&mut File::open(path)?, &mut zip)?;
            }
            Kind::Xml => {
                let source = fs::read_to_string(&path)?;
                let original = original_xml(root, &name);
                let binary = if original.is_file() {
                    let bytes = fs::read(original)?;
                    (link::decode(&bytes).as_deref().ok() == Some(source.as_str())).then_some(bytes)
                } else {
                    None
                };
                let binary = match binary {
                    Some(bytes) => bytes,
                    None => linker
                        .compile(&source)
                        .map_err(|e| format!("{}: {e}", path.display()))?,
                };
                zip.write_all(&binary)?;
            }
            Kind::Table if name == "resources.arsc" => {
                zip.write_all(compiled.as_deref().ok_or("Missing compiled table")?)?
            }
            Kind::Strings if name == "resources.arsc" => {
                zip.write_all(&strings::build(fs::read(path)?, root)?)?
            }
            Kind::Dex if dex(&name) => {
                let out = if imported {
                    staged.join(&name)
                } else {
                    let out = scratch.path().join(&name);
                    let src = smali(root, &name);
                    if let Err(e) = audit::assemble(&src, &out, mode, dex_options, |phase| {
                        progress(&name, phase)
                    }) {
                        // PulseDEX 1.2 can fail to resolve some field descriptors.
                        // Only reuse an untouched secondary DEX after independent
                        // verification and a byte-for-byte Smali tree comparison.
                        let original = root.join(".pulseapk/original-dex").join(&name);
                        if !dex_options.strict
                            && name != "classes.dex"
                            && original.is_file()
                            && e.to_string().contains("missing type for field")
                        {
                            let temp = tempfile::tempdir_in(scratch.path())?;
                            let raw = temp.path().join("original.dex");
                            let n = io::copy(
                                &mut File::open(original)?.take((512 << 20) + 1),
                                &mut File::create_new(&raw)?,
                            )?;
                            if n > 512 << 20 {
                                return Err(e);
                            }
                            pulse_dex::verify_dex(&fs::read(&raw)?)?;
                            let check = temp.path().join("smali");
                            pulse_dex::decode(&raw, &check)?;
                            if audit::key(&src)? != audit::key(&check)? {
                                return Err(e);
                            }
                            progress(&name, "Verified original DEX");
                            io::copy(&mut File::open(raw)?, &mut zip)?;
                            continue;
                        }
                        if !e
                            .to_string()
                            .contains("reference index exceeds 16-bit range")
                        {
                            return Err(e);
                        }
                        let manifest = fs::read(root.join("AndroidManifest.xml"))?;
                        let xml = decode_xml(&manifest).or_else(|_| String::from_utf8(manifest))?;
                        let sdk = roxmltree::Document::parse(&xml)?
                            .descendants()
                            .find(|n| n.has_tag_name("uses-sdk"))
                            .and_then(|n| {
                                n.attribute((
                                    "http://schemas.android.com/apk/res/android",
                                    "minSdkVersion",
                                ))
                            })
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(1);
                        if sdk < 21 {
                            return Err(e);
                        }
                        progress(&name, "Multidex");
                        let stage = tempfile::tempdir_in(scratch.path())?;
                        fs::write(
                            stage.path().join("apktool.yml"),
                            format!("sdkInfo:\n  minSdkVersion: {sdk}\n"),
                        )?;
                        fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
                            fs::create_dir(dest)?;
                            for entry in fs::read_dir(src)? {
                                let entry = entry?;
                                let to = dest.join(entry.file_name());
                                if entry.file_type()?.is_dir() {
                                    copy_tree(&entry.path(), &to)?;
                                } else if entry.file_type()?.is_file() {
                                    fs::copy(entry.path(), to)?;
                                } else {
                                    return Err("Unexpected link".into());
                                }
                            }
                            Ok(())
                        }
                        copy_tree(&src, &stage.path().join("smali"))?;
                        pulse_dex::ApktoolFolder::open(stage.path())?.build_with_mode(
                            dex_options,
                            policy(mode),
                            |part, data| {
                                if part == "classes.dex" {
                                    fs::write(&out, data)?
                                } else {
                                    let extra = format!("classes{next}.dex");
                                    next += 1;
                                    File::create_new(stage.path().join(&extra))?.write_all(data)?;
                                    let dest = scratch.path().join(format!("overflow-{extra}"));
                                    fs::rename(stage.path().join(&extra), &dest)?;
                                    extras.push((extra, dest, stored));
                                }
                                Ok(())
                            },
                        )?;
                    }
                    out
                };
                io::copy(&mut File::open(out)?, &mut zip)?;
            }
            _ => return Err("Invalid PulseAPK entry type".into()),
        }
    }
    for (name, file, stored) in extras {
        if !paths.exact.insert(name.clone()) {
            return Err("Duplicate DEX output".into());
        }
        let opts = SimpleFileOptions::default()
            .compression_method(if stored {
                Method::Stored
            } else {
                Method::Deflated
            })
            .with_alignment(4);
        zip.start_file(name, opts)?;
        io::copy(&mut File::open(file)?, &mut zip)?;
    }
    zip.finish()?.flush()?;
    Ok(())
}
/// Patch decoding can leave resource payloads and unmodified DEX files opaque.
pub async fn decode_patch(
    input: PathBuf,
    output: PathBuf,
    resources: bool,
    sources: bool,
    preserve_secondary: bool,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    run_native(
        move || {
            decode_selected(&input, &output, resources, true, |name| {
                sources && (!preserve_secondary || name == "classes.dex")
            })
        },
        log,
        cancel,
    )
    .await
}

pub async fn run(
    input: PathBuf,
    output: PathBuf,
    options: Option<(bool, bool)>,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    run_with_mode(input, output, options, Default::default(), log, cancel).await
}

pub async fn run_with_mode(
    input: PathBuf,
    output: PathBuf,
    options: Option<(bool, bool)>,
    mode: pulse_core::DexMode,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    let progress = log.clone();
    let mode = resolve_mode(mode);
    if options.is_none() {
        let engine = if !native(&input) && input.join("apktool.yml").is_file() {
            if input.join("resources.arsc").is_file() {
                "In-App (apktool.yml)"
            } else {
                "In-App + AAPT2 (apktool.yml)"
            }
        } else {
            "In-App"
        };
        let _ = log.try_send(format!("• Build · {engine} · PulseDEX {mode:?}\n"));
    }
    run_native(
        move || match options {
            Some((res, src)) => decode(&input, &output, res, src),
            None => build_mode(&input, &output, mode, Some(&progress)),
        },
        log,
        cancel,
    )
    .await
}

async fn run_native(
    operation: impl FnOnce() -> Result<()> + Send + 'static,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> std::result::Result<(), String> {
    let cancelled = |c: &mut oneshot::Receiver<()>| {
        !matches!(c.try_recv(), Err(oneshot::error::TryRecvError::Empty))
    };
    if cancelled(cancel) {
        return Err("Cancelled".into());
    }
    let _ = log.try_send("• PulseAPK\n".into());
    let result = tokio::task::spawn_blocking(operation)
        .await
        .map_err(|e| e.to_string())?;
    if cancelled(cancel) {
        return Err("Cancelled".into());
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsafe_entries_and_signatures() {
        for name in [
            "../outside",
            "/absolute",
            "C:/a",
            "a\\b",
            "a/./b",
            "a/../b",
            "CON.txt",
            "dir//name",
        ] {
            assert!(safe(name).is_err(), "{name}");
        }
        assert!(signature("META-INF/CERT.rSa"));
        assert!(!signature("META-INF/services/example"));
    }
    #[test]
    fn modern_dex_headers_survive_native_rebuild() -> Result<()> {
        for version in [40, 41] {
            let dir = tempfile::tempdir()?;
            let src = dir.path().join("original.apk");
            let bytes = pulse_dex::BuildOptions {
                version: Some(version),
                strict: true,
            }
            .assemble(&[".class public LDemo;\n.super Ljava/lang/Object;\n"])?;
            let mut zip = ZipWriter::new(File::create_new(&src)?);
            zip.start_file("AndroidManifest.xml", SimpleFileOptions::default())?;
            zip.write_all(&[3, 0, 8, 0])?;
            zip.start_file("classes.dex", SimpleFileOptions::default())?;
            zip.write_all(&bytes)?;
            zip.finish()?;
            let folder = dir.path().join("decoded");
            decode_selected(&src, &folder, false, false, |_| true)?;
            let out = dir.path().join("rebuilt.apk");
            build_mode(&folder, &out, pulse_core::DexMode::LowMemory, None)?;
            let index = explore::Index::open(&out)?;
            assert_eq!(index.version(0), Some(version));
            assert!(index.source(0)?.contains("LDemo;"));
        }
        Ok(())
    }

    #[test]
    fn build_plain_and_legacy_folders() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let input = tmp.path().join("decoded");
        fs::create_dir_all(input.join("assets"))?;
        fs::write(input.join("AndroidManifest.xml"), [3, 0, 8, 0])?;
        fs::write(input.join("assets/item"), "plain")?;
        fs::write(input.join("classes.dex"), "dex")?;
        fs::write(input.join("notes.txt"), "private")?;
        assert!(native(&input));
        let apk = tmp.path().join("plain.apk");
        build(&input, &apk)?;
        let mut zip = ZipArchive::new(File::open(&apk)?)?;
        assert_eq!(zip.len(), 3);
        assert!(zip.by_name("notes.txt").is_err());
        assert_eq!(io::read_to_string(zip.by_name("assets/item")?)?, "plain");
        let old = tmp.path().join("old");
        fs::create_dir(&old)?;
        fs::rename(&input, old.join("files"))?;
        fs::write(
            old.join(LEGACY),
            r#"{"version":2,"entries":[{"name":"AndroidManifest.xml","stored":false,"kind":"Raw"},{"name":"assets/item","stored":false,"kind":"Raw"}]}"#,
        )?;
        assert!(native(&old) && legacy(&old));
        let out = tmp.path().join("old.apk");
        build(&old, &out)?;
        assert_eq!(ZipArchive::new(File::open(out)?)?.len(), 2);
        Ok(())
    }

    #[test]
    fn fdroid_unchanged_xml_preserves_bytes_and_edits_override_cache() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("sample.apk");
        let key = "AndroidManifest.xml";
        let bytes = link::Linker::new()?.compile(r#"<manifest package="org.example.before" />"#)?;
        let mut z = ZipWriter::new(File::create_new(&input)?);
        z.start_file(key, SimpleFileOptions::default())?;
        z.write_all(&bytes)?;
        z.finish()?;
        let root = dir.path().join("decoded");
        decode(&input, &root, true, false)?;
        for edited in [false, true] {
            if edited {
                let source = fs::read_to_string(root.join(key))?;
                fs::write(
                    root.join(key),
                    source.replace("org.example.before", "org.example.after"),
                )?;
            }
            let output = dir.path().join(format!("{edited}.apk"));
            build(&root, &output)?;
            let mut zip = ZipArchive::new(File::open(output)?)?;
            let mut data = Vec::new();
            zip.by_name(key)?.read_to_end(&mut data)?;
            if edited {
                assert!(link::decode(&data)?.contains("org.example.after"));
            } else {
                assert_eq!(data, bytes);
            }
        }
        Ok(())
    }

    #[test]
    fn fdroid_portable_roundtrip() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let input = tmp.path().join("modules.apk");
        let module = "META-INF/org.fdroid.fdroid.libs:download.kotlin_module";
        let literal = "META-INF/org.fdroid.fdroid.libs%3Adownload.kotlin_module";
        let mut z = ZipWriter::new(File::create_new(&input)?);
        for key in ["AndroidManifest.xml", module, literal] {
            z.start_file(key, SimpleFileOptions::default())?;
            z.write_all(key.as_bytes())?;
        }
        z.finish()?;
        let root = tmp.path().join("decoded");
        decode(&input, &root, false, false)?;
        assert_eq!(fs::read_to_string(root.join(literal))?, module);
        fs::write(root.join(literal), b"changed")?;
        let out = tmp.path().join("out.apk");
        build(&root, &out)?;
        let mut zip = ZipArchive::new(File::open(out)?)?;
        assert_eq!(io::read_to_string(zip.by_name(module)?)?, "changed");
        assert_eq!(io::read_to_string(zip.by_name(literal)?)?, literal);
        for key in [
            "C:/app",
            "assets/file:stream",
            "META-INF/../a:b.kotlin_module",
            "META-INF/a:b/c.kotlin_module",
        ] {
            assert!(safe(&portable_member(key)).is_err());
        }
        Ok(())
    }

    #[test]
    #[ignore = "PULSE_FDROID_APK points to F-Droid 2.0.3"]
    fn fdroid_full_decode_build() -> Result<()> {
        let input = PathBuf::from(std::env::var_os("PULSE_FDROID_APK").unwrap());
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("decoded");
        decode(&input, &root, true, true)?;
        let out = tmp.path().join("out.apk");
        build(&root, &out)?;
        let mut original = ZipArchive::new(File::open(input)?)?;
        let mut rebuilt = ZipArchive::new(File::open(out)?)?;
        for suffix in ["download", "index"] {
            let name = format!("META-INF/org.fdroid.fdroid.libs:{suffix}.kotlin_module");
            let bytes = fs::read(root.join(portable_member(&name).as_ref()))?;
            let read = |zip: &mut ZipArchive<File>| -> Result<Vec<u8>> {
                let mut data = Vec::new();
                zip.by_name(&name)?.read_to_end(&mut data)?;
                Ok(data)
            };
            assert_eq!(read(&mut original)?, bytes);
            assert_eq!(read(&mut rebuilt)?, bytes);
        }
        Ok(())
    }

    #[test]
    fn raw_roundtrip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("raw.apk");
        let mut z = ZipWriter::new(File::create_new(&input)?);
        for name in [
            "AndroidManifest.xml",
            "classes2.dex",
            "assets/test",
            "META-INF/CERT.SF",
        ] {
            z.start_file(name, SimpleFileOptions::default())?;
            z.write_all(b"test")?;
        }
        z.finish()?;
        let project = dir.path().join("project");
        decode(&input, &project, false, false)?;
        fs::write(project.join("assets/test"), b"edited")?;
        let out = dir.path().join("output.apk");
        build(&project, &out)?;
        let mut z = ZipArchive::new(File::open(out)?)?;
        assert_eq!(z.len(), 3);
        assert_eq!(io::read_to_string(z.by_name("assets/test")?)?, "edited");
        assert_eq!(io::read_to_string(z.by_name("classes2.dex")?)?, "test");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&input, project.join("link"))?;
            assert!(build(&project, &dir.path().join("bad.apk")).is_err());
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires Preview 3 small fixture"]
    fn native_edit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("project");
        let input = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let out = PathBuf::from(std::env::var_os("PULSE_TEST_SIGNED").unwrap());
        decode(&input, &project, true, true)?;
        let edits = [
            (
                "AndroidManifest.xml",
                "org.pulse.bench.small",
                "org.pulse.bench.changed",
            ),
            (
                "res/values/strings.xml",
                "Entry 0 for small",
                "Edited resource 🎶",
            ),
            (
                "smali/000000_org_pulse_bench_Item0.smali",
                "mul-int/lit8 p1, p1, 2",
                "mul-int/lit8 p1, p1, 7",
            ),
        ];
        for (name, before, after) in edits {
            let path = project.join(name);
            let original = fs::read_to_string(&path)?;
            assert!(original.contains(before));
            fs::write(path, original.replace(before, after))?;
        }
        build(&project, &out)?;
        let check = dir.path().join("check");
        decode(&out, &check, true, true)?;
        for (name, _, after) in edits {
            assert!(fs::read_to_string(check.join(name))?.contains(after));
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires Android SDK resource fixture"]
fn resource_fixture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("project");
    let input = PathBuf::from(std::env::var_os("PULSE_RESOURCE_INPUT").unwrap());
    let out = PathBuf::from(std::env::var_os("PULSE_RESOURCE_OUTPUT").unwrap());
    decode(&input, &root, true, false)?;
    assert!(!root.join("resources.arsc").exists());
    build(&root, &out)?;
    let res = root.join("res");
    let strings = res.join("values/strings.xml");
    fs::write(
        &strings,
        fs::read_to_string(&strings)?.replace("title\">Shared", "title\">Revised"),
    )?;
    fs::create_dir_all(res.join("values"))?;
    fs::create_dir_all(res.join("values-fr"))?;
    fs::create_dir_all(res.join("values-es"))?;
    fs::write(
        res.join("values/changes.xml"),
        r##"<resources>

      <string name="new_alias">@string/new_title</string>
      <string name="new_title">New title</string>
      <attr name="badgeMode"><enum name="largeBadge" value="9"/></attr>
      <attr name="badgeFlags"><flag name="topBadge" value="1"/><flag name="redBadge" value="4"/></attr>
      <attr name="badgeColor" format="reference|color"/>
      <string name="decorated">A 🎶 <b>bold <i>word</i></b></string>
      <style name="ThemeChild" parent="@style/ThemeExample"><item name="itemColor">#ff123456</item></style>
      <integer name="delta">99</integer><bool name="active">false</bool>
      <color name="accent">#ff112233</color><dimen name="space">20dp</dimen>
      <fraction name="scale">75%</fraction>
      <string-array name="words"><item>First</item><item>@string/title</item></string-array>
      <integer-array name="counts"><item>17</item><item>23</item></integer-array>
      <plurals name="items"><item quantity="one">Single</item><item quantity="other">Several</item></plurals>
    </resources>"##,
    )?;
    fs::write(
        res.join("values-fr/strings.xml"),
        r#"<resources><string name="title">Bonjour</string></resources>"#,
    )?;
    fs::write(
        res.join("values-es/strings.xml"),
        r#"<resources><string name="new_title">Nuevo</string></resources>"#,
    )?;
    let manifest = root.join("AndroidManifest.xml");
    let text = fs::read_to_string(&manifest)?;
    let label = text
        .split("android:label=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    fs::write(&manifest, text.replace(label, "@string/new_title"))?;
    let layout = root.join("res/layout/sample.xml");
    let original = fs::read_to_string(&layout)?;
    let edited = original.replace(
        "<TextView",
        r#"<TextView xmlns:local="http://schemas.android.com/apk/res/org.pulse.resources"
       local:badgeMode="largeBadge" local:badgeFlags="topBadge|redBadge"
       local:badgeColor="@android:color/white" "#,
    );
    fs::write(&layout, &edited)?;
    build(&root, &out.with_extension("edited.apk"))?;
    fs::write(&layout, edited.replace("largeBadge", "bogusOption"))?;
    assert!(build(&root, &out.with_extension("invalid.apk")).is_err());
    Ok(())
}
