// Native projects are deliberately distinct from Apktool projects.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
use tokio::sync::{mpsc, oneshot};
use zip::{CompressionMethod as Method, ZipArchive, ZipWriter, write::SimpleFileOptions};
pub mod explore;
mod link;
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
        let n = self.counts.entry(name.to_lowercase()).or_default();
        *n += 1;
        let dir = match (*n, old) {
            (1, true) => root.join("files"),
            (1, false) => root.to_owned(),
            (_, true) => root.join("case-variants").join(n.to_string()),
            (_, false) => root.join(".pulseapk/case-variants").join(n.to_string()),
        };
        Ok(dir.join(name))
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
pub fn dex_tool() -> Result<PathBuf> {
    let tool = std::env::var_os("PULSE_DEX_TOOL")
        .map(PathBuf::from)
        .unwrap_or(
            std::env::current_exe()?
                .with_file_name(format!("pulse-dex{}", std::env::consts::EXE_SUFFIX)),
        );
    if !tool.is_absolute() || !tool.is_file() {
        return Err("Install pulse-dex beside PulseAPK or disable source decoding.".into());
    }
    Ok(tool)
}
fn helper(mode: &str, src: &Path, dst: &Path) -> Result<()> {
    // Keep a bounded diagnostic for the editor while draining verbose helper output.
    let mut child = Command::new(dex_tool()?)
        .arg(mode)
        .arg(src)
        .arg(dst)
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut pipe = child.stderr.take().expect("piped stderr");
    let mut bytes = Vec::new();
    let diagnostic = pipe
        .by_ref()
        .take(2048)
        .read_to_end(&mut bytes)
        .and_then(|_| io::copy(&mut pipe, &mut io::sink()));
    drop(pipe);
    let status = child.wait()?;
    diagnostic?;
    if !status.success() {
        let reason = String::from_utf8_lossy(&bytes);
        let message = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        return Err(format!(
            "pulse-dex {mode} failed ({status}) {}",
            message.chars().take(420).collect::<String>()
        )
        .into());
    }
    Ok(())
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
        safe(&name)?;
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
            helper("decode", &path, &smali(root, &name))?;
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
fn plain_folder(root: &Path) -> Result<Project> {
    fn collect(root: &Path, dir: &Path, entries: &mut Vec<Entry>) -> Result<()> {
        for entry in dir.read_dir()? {
            let path = entry?.path();
            let name = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Invalid filename")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            let leaf = path.file_name().unwrap().to_string_lossy();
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
                collect(root, &path, entries)?;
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
    collect(root, root, &mut entries)?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Project {
        version: 2,
        entries,
    })
}

fn build(root: &Path, output: &Path) -> Result<()> {
    check_tree(root, 0)?;
    let old = legacy(root);
    let index = root.join(if old { LEGACY } else { MARKER });
    let p: Project = if index.is_file() {
        serde_json::from_reader(File::open(index)?)?
    } else {
        plain_folder(root)?
    };
    if !matches!(p.version, 1 | 2) || !p.entries.iter().any(|e| e.name == "AndroidManifest.xml") {
        return Err("Invalid native project".into());
    }
    let scratch = tempfile::tempdir_in(output.parent().unwrap())?;
    let mut linker = link::Linker::new()?;
    let compiled = if p.entries.iter().any(|e| matches!(e.kind, Kind::Table)) {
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
    for Entry { name, stored, kind } in p.entries {
        safe(&name)?;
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
                let binary = linker
                    .compile(&fs::read_to_string(path)?)
                    .map_err(|e| format!("{name}: {e}"))?;
                zip.write_all(&binary)?;
            }
            Kind::Table if name == "resources.arsc" => {
                zip.write_all(compiled.as_deref().ok_or("Missing compiled table")?)?
            }
            Kind::Strings if name == "resources.arsc" => {
                zip.write_all(&strings::build(fs::read(path)?, root)?)?
            }
            Kind::Dex if dex(&name) => {
                let out = scratch.path().join(&name);
                helper("build", &smali(root, &name), &out)?;
                io::copy(&mut File::open(out)?, &mut zip)?;
            }
            _ => return Err("Invalid native entry type".into()),
        }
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
    run_native(
        move || match options {
            Some((res, src)) => decode(&input, &output, res, src),
            None => build(&input, &output),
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
    let _ = log.try_send("• Native Rust APK\n".into());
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
    #[ignore = "requires Preview 3 small fixture and pulse-dex"]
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
