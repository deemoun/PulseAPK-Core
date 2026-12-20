// Keep only DEX files in a private temporary workspace. ZIP member names
// are display data, never filesystem paths. No resource or manifest decode.
use super::{File, Path, Result, ZipArchive};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Seek},
};
use tempfile::TempDir;

fn fingerprint(file: &mut File) -> Result<String> {
    file.rewind()?;
    let mut hash = Sha256::new();
    io::copy(file, &mut hash)?;
    file.rewind()?;
    Ok(format!("{:x}", hash.finalize()))
}
pub type Edits = BTreeMap<usize, String>;

#[derive(Debug)]
pub struct Class {
    pub name: String,
    pub dex: usize,
    pub is_interface: bool,
    pub is_abstract: bool,
    pub is_enum: bool,
    ordinal: usize,
}
pub struct Index {
    dir: TempDir,
    // One parsed DEX per snapshot. Evict before loading another DEX.
    cached: std::sync::Mutex<Option<(usize, pulse_dex::DexFile)>>,
    pub digest: String,
    versions: Vec<u32>,
    pub dex_names: Vec<String>,
    pub classes: Vec<Class>,
}
impl std::fmt::Debug for Index {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Index")
            .field("dex_names", &self.dex_names)
            .field("classes", &self.classes.len())
            .finish_non_exhaustive()
    }
}
impl Index {
    pub fn matches_apk(&self, path: &Path) -> Result<bool> {
        Ok(fingerprint(&mut File::open(path)?)? == self.digest)
    }
    pub fn open(apk: &Path) -> Result<Self> {
        Self::open_with_progress(apk, |_, _| true)
    }
    /// Counts visited ZIP entries. Returning false stops before the next entry.
    pub fn open_with_progress(
        apk: &Path,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Self> {
        let mut file = File::open(apk)?;
        let digest = fingerprint(&mut file)?;
        let mut archive = ZipArchive::new(file)?;
        let dir = tempfile::Builder::new()
            .prefix("pulse-explorer-")
            .tempdir()?;
        let mut classes = Vec::new();
        let mut dex_names = Vec::new();
        let mut versions = Vec::new();
        let mut remaining = 512 * 1024 * 1024u64;
        let mut text_budget = 64 * 1024 * 1024usize;
        for i in 0..archive.len() {
            if !progress(i, archive.len()) {
                return Err(io::Error::from(io::ErrorKind::Interrupted).into());
            }
            let mut entry = archive.by_index(i)?;
            let name = entry.name()?.into_owned();
            if entry.is_dir() || !name.to_ascii_lowercase().ends_with(".dex") {
                continue;
            }
            let size = entry.size();
            let dex = dex_names.len();
            if dex >= 128 || size > 256 * 1024 * 1024 || size > remaining || name.len() > 1024 {
                return Err("DEX size limit exceeded".into());
            }
            remaining -= size;
            let path = dir.path().join(format!("{dex}.dex"));
            super::extract(&mut entry, &path, size)?;
            let (descriptors, class_flags) = {
                let bytes = fs::read(&path)?;
                let names = pulse_dex::DexFile::index(&bytes)?;
                let version = std::str::from_utf8(bytes.get(4..7).ok_or("Truncated DEX header")?)?
                    .parse::<u32>()?;
                versions.push(version);
                // DEX class_defs are in descriptor index order. ACC_INTERFACE is bit 9.
                let start = u32::from_le_bytes(
                    bytes
                        .get(100..104)
                        .ok_or("Missing class_defs_off")?
                        .try_into()?,
                ) as usize;
                let flags = bytes
                    .get(start..)
                    .ok_or("Invalid class_defs_off")?
                    .as_chunks::<32>()
                    .0
                    .iter()
                    .take(names.len())
                    .map(|def| def[5])
                    .collect::<Vec<_>>();
                if flags.len() != names.len() {
                    return Err("Truncated class definitions".into());
                }
                (names, flags)
            };
            let mut dex_budget = 32 * 1024 * 1024usize;
            for (ordinal, line) in descriptors.iter().enumerate() {
                let bytes = line.len() + 1;
                dex_budget = dex_budget
                    .checked_sub(bytes)
                    .ok_or("DEX index size limit exceeded")?;
                text_budget = text_budget
                    .checked_sub(bytes)
                    .ok_or("Class index size limit exceeded")?;
                if classes.len() >= 500_000 {
                    return Err("Class count size limit exceeded".into());
                }
                let name = line
                    .strip_prefix('L')
                    .and_then(|n| n.strip_suffix(';'))
                    .unwrap_or(line)
                    .replace('/', ".");
                classes.push(Class {
                    name,
                    dex,
                    ordinal,
                    is_interface: class_flags[ordinal] & 2 != 0,
                    is_abstract: class_flags[ordinal] & 4 != 0,
                    is_enum: class_flags[ordinal] & 0x40 != 0,
                });
            }
            dex_names.push(name);
        }
        if !progress(archive.len(), archive.len()) {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        classes.sort_unstable_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then(a.dex.cmp(&b.dex))
                .then(a.ordinal.cmp(&b.ordinal))
        });
        Ok(Self {
            dir,
            cached: Default::default(),
            digest,
            dex_names,
            versions,
            classes,
        })
    }

    // Native decode writes DEX ordinals before class names. The explorer list
    // is sorted by name, so an ordinal is never a list position.
    pub fn decoded_class(&self, path: &str) -> Option<usize> {
        let (dir, file) = path.split_once('/')?;
        let dex = if dir == "smali" {
            "classes.dex".to_string()
        } else {
            let n = dir.strip_prefix("smali_classes")?.parse::<u32>().ok()?;
            format!("classes{n}.dex")
        };
        let ordinal = file.split_once('_')?.0.parse::<usize>().ok()?;
        self.classes
            .iter()
            .position(|c| c.ordinal == ordinal && self.dex_names[c.dex] == dex)
    }
    pub fn version(&self, id: usize) -> Option<u32> {
        self.versions.get(self.classes.get(id)?.dex).copied()
    }
    pub fn editable(&self, id: usize) -> bool {
        self.classes
            .get(id)
            .is_some_and(|c| super::dex(&self.dex_names[c.dex]))
    }

    // Decode a verified snapshot so replacing an APK on disk cannot redirect edits.
    pub fn prepare(&self, apk: &Path, root: &Path, edits: &Edits) -> Result<()> {
        let mut groups = BTreeMap::new();
        for (&id, text) in edits {
            if !self.editable(id) {
                return Err("Expected a classes*.dex class".into());
            }
            let class = &self.classes[id];
            let name = &self.dex_names[class.dex];
            let descriptor = format!("L{};", class.name.replace('.', "/"));
            if !text
                .lines()
                .map(str::trim)
                .find(|line| line.starts_with(".class "))
                .is_some_and(|line| line.split_whitespace().any(|s| s == descriptor))
            {
                return Err(format!("Expected .class declaration for {descriptor}").into());
            }
            groups
                .entry(name.as_str())
                .or_insert_with(BTreeMap::new)
                .insert(class.ordinal, text);
        }
        if groups.is_empty() {
            return Err("No edited classes".into());
        }
        let mut snapshot = tempfile::NamedTempFile::new()?;
        io::copy(&mut File::open(apk)?, &mut snapshot)?;
        if fingerprint(snapshot.as_file_mut())? != self.digest {
            return Err("APK changed. Reload it before rebuilding.".into());
        }
        super::decode_selected(snapshot.path(), root, false, false, |name| {
            groups.contains_key(name)
        })?;
        for (name, mut changes) in groups {
            for entry in fs::read_dir(super::smali(root, name))? {
                let entry = entry?;
                let Some(id) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.split_once('_'))
                    .and_then(|(prefix, _)| prefix.parse::<usize>().ok())
                else {
                    continue;
                };
                if let Some(text) = changes.remove(&id) {
                    fs::write(entry.path(), text)?;
                }
            }
            if !changes.is_empty() {
                return Err("Missing decoded class".into());
            }
        }
        Ok(())
    }

    fn with_class<T>(
        &self,
        selection: usize,
        render: impl FnOnce(&pulse_dex::DexFile, usize) -> pulse_dex::Result<T>,
    ) -> Result<T> {
        let class = self.classes.get(selection).ok_or("Unknown Smali class")?;
        let mut cached = self.cached.lock().map_err(|_| "DEX cache unavailable")?;
        if cached.as_ref().is_none_or(|(id, _)| *id != class.dex) {
            *cached = None;
            let path = self.dir.path().join(format!("{}.dex", class.dex));
            *cached = Some((class.dex, pulse_dex::DexFile::open(path)?));
        }
        let (_, dex) = cached.as_ref().ok_or("Missing DEX snapshot")?;
        Ok(render(dex, class.ordinal)?)
    }
    pub fn java(
        &self,
        selection: usize,
        style: pulse_dex::JavaStyle,
    ) -> Result<pulse_dex::JavaView> {
        self.with_class(selection, |dex, ordinal| {
            dex.java_at_with_style(ordinal, style)
        })
    }
    pub fn source(&self, selection: usize) -> Result<String> {
        let text = self.with_class(selection, pulse_dex::DexFile::smali_at)?;
        if text.len() > 32 * 1024 * 1024 {
            return Err("Smali output exceeds size limit".into());
        }
        Ok(text)
    }
}
impl Index {
    /// Assemble only DEX members containing edited classes, keeping their original version.
    pub fn replacements(&self, edits: &Edits) -> Result<super::repack::Changes> {
        self.replacements_with_mode(edits, Default::default())
    }
    pub fn replacements_with_mode(
        &self,
        edits: &Edits,
        mode: pulse_core::DexMode,
    ) -> Result<super::repack::Changes> {
        let mode = super::resolve_mode(mode);
        let mut changed = super::repack::Changes::new();
        let mut dexes = std::collections::BTreeSet::new();
        for (&id, text) in edits {
            if !self.editable(id) {
                return Err("Invalid class selection".into());
            }
            let class = &self.classes[id];
            let descriptor = format!("L{};", class.name.replace('.', "/"));
            if !text
                .lines()
                .map(str::trim)
                .find(|l| l.starts_with(".class "))
                .is_some_and(|l| l.split_whitespace().any(|s| s == descriptor))
            {
                return Err(format!("Expected {descriptor}").into());
            }
            dexes.insert(class.dex);
        }
        for dex in dexes {
            let mut classes = self
                .classes
                .iter()
                .enumerate()
                .filter(|(_, c)| c.dex == dex)
                .collect::<Vec<_>>();
            classes.sort_by_key(|(_, c)| c.ordinal);
            let options = pulse_dex::BuildOptions {
                version: Some(self.versions[dex]),
                ..Default::default()
            };
            let source = |i: usize| edits.get(&i).cloned().map_or_else(|| self.source(i), Ok);
            let bytes = if mode == pulse_core::DexMode::Fast {
                let sources = classes
                    .into_iter()
                    .map(|(i, _)| source(i))
                    .collect::<Result<Vec<_>>>()?;
                options.assemble(&sources)?
            } else {
                // Keep small edits in memory. Spill one class at a time once
                // Balanced reaches PulseDEX's 96 MiB directory threshold.
                let mut pending = Vec::new();
                let mut size = 0usize;
                let mut dir = None;
                let mut ordinal = 0;
                for (i, _) in classes {
                    let text = source(i)?;
                    size = size.saturating_add(text.len());
                    pending.push(text);
                    if mode == pulse_core::DexMode::LowMemory || size >= 96 * 1024 * 1024 {
                        if dir.is_none() {
                            dir = Some(tempfile::tempdir()?);
                        }
                        if let Some(tmp) = &dir {
                            for text in pending.drain(..) {
                                fs::write(tmp.path().join(format!("{ordinal:010}.smali")), text)?;
                                ordinal += 1;
                            }
                        }
                    }
                }
                if let Some(tmp) = dir {
                    let out = tmp.path().join("classes.dex");
                    options.build_with_mode(tmp.path(), &out, super::policy(mode))?;
                    fs::read(out)?
                } else {
                    options.assemble(&pending)?
                }
            };
            pulse_dex::verify_dex(&bytes)?;
            changed.insert(self.dex_names[dex].clone(), std::sync::Arc::new(bytes));
        }
        Ok(changed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn original_d8_fixtures_are_read_from_the_correct_dex() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let apk = dir.path().join("classes.apk");
        let mut zip = zip::ZipWriter::new(File::create_new(&apk)?);
        for (key, bytes) in [
            (
                "classes.dex",
                include_bytes!("../../tests/fixtures/Ordinary.dex").as_slice(),
            ),
            (
                "classes2.dex",
                include_bytes!("../../tests/fixtures/Meadow.dex").as_slice(),
            ),
        ] {
            zip.start_file(key, zip::write::SimpleFileOptions::default())?;
            zip.write_all(bytes)?;
        }
        drop(zip.finish()?);
        let index = Index::open(&apk)?;
        for (name, dex, marker) in [
            ("Ordinary", 0, "orange orchard"),
            ("Meadow", 1, "green meadow"),
        ] {
            let i = index.classes.iter().position(|c| c.name == name).unwrap();
            assert_eq!(index.classes[i].dex, dex);
            assert!(index.source(i)?.contains(marker));
        }
        assert!(index.matches_apk(&apk)?);
        Ok(())
    }

    #[test]
    fn embedded_multidex_roundtrip_and_cache() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let apk = tmp.path().join("input.apk");
        let mut zip = zip::ZipWriter::new(File::create_new(&apk)?);
        let class =
            |name: &str| format!(".class public Ldemo/{name};\n.super Ljava/lang/Object;\n");
        let primary = pulse_dex::assemble(&[class("B"), class("C")])?;
        let second = pulse_dex::BuildOptions {
            version: Some(39),
            strict: true,
        }
        .assemble(&[class("A")])?;
        for (name, bytes) in [("classes.dex", &primary), ("classes2.dex", &second)] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())?;
            zip.write_all(bytes)?;
        }
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default(),
        )?;
        zip.write_all(b"manifest")?;
        drop(zip.finish()?);
        let index = Index::open(&apk)?;
        assert_eq!(
            index.decoded_class("smali_classes2/000000_A.smali"),
            Some(0)
        );
        assert_eq!(index.version(0), Some(39));
        assert_eq!(index.version(1), Some(35));
        assert!(index.source(1)?.contains("Ldemo/B;"));
        // Reading a second class from the same DEX must reuse the parsed snapshot.
        fs::remove_file(index.dir.path().join("0.dex"))?;
        assert!(index.source(2)?.contains("Ldemo/C;"));
        assert!(
            index
                .java(2, pulse_dex::JavaStyle::Readable)?
                .text
                .contains("class C")
        );
        assert!(
            index
                .java(0, pulse_dex::JavaStyle::Conservative)?
                .text
                .contains("class A")
        );
        let text = index.source(0)?;
        assert!(text.contains("Ldemo/A;"));
        let root = tmp.path().join("decoded");
        let edits = Edits::from([(0, text.replace(".class public ", ".class public final "))]);
        let reference = index.replacements_with_mode(&edits, pulse_core::DexMode::Fast)?;
        for mode in [
            pulse_core::DexMode::Balanced,
            pulse_core::DexMode::LowMemory,
        ] {
            assert_eq!(reference, index.replacements_with_mode(&edits, mode)?);
        }
        index.prepare(&apk, &root, &edits)?;
        let out = tmp.path().join("out.apk");
        super::super::build(&root, &out)?;
        let rebuilt = Index::open(&out)?;
        assert_eq!(rebuilt.version(0), Some(39));
        assert!(rebuilt.source(0)?.contains(".class public final Ldemo/A;"));
        assert_eq!(fs::read(rebuilt.dir.path().join("0.dex"))?, primary);
        fs::write(&apk, b"changed")?;
        assert!(
            index
                .prepare(&apk, &tmp.path().join("changed"), &edits)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn resources_only() {
        let apk = tempfile::NamedTempFile::new().unwrap();
        let mut zip = zip::ZipWriter::new(apk.reopen().unwrap());
        zip.start_file("res/icon.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"unrelated").unwrap();
        zip.finish().unwrap();
        let index = Index::open(apk.path()).unwrap();
        assert!(index.classes.is_empty());
        assert!(index.source(0).is_err());
    }
    #[test]
    #[ignore = "requires a test APK"]
    fn explore_apk() {
        let file = std::env::var_os("PULSE_TEST_APK").unwrap();
        let now = std::time::Instant::now();
        let index = Index::open(Path::new(&file)).unwrap();
        let dir = index.dir.path().to_owned();
        println!(
            "{} DEX • {} classes • indexed in {:?}",
            index.dex_names.len(),
            index.classes.len(),
            now.elapsed()
        );
        assert!(!index.classes.is_empty());
        for dex in 0..index.dex_names.len() {
            let n = index
                .classes
                .iter()
                .position(|c| c.dex == dex && c.name.ends_with(".MainActivity"))
                .or_else(|| index.classes.iter().position(|c| c.dex == dex))
                .unwrap();
            let now = std::time::Instant::now();
            let text = index.source(n).unwrap();
            let name = &index.classes[n].name;
            assert!(
                text.lines()
                    .any(|l| l.starts_with(".class") && l.contains(&name.replace('.', "/")))
            );
            println!(
                "{name} • {} lines • {:?}",
                text.lines().count(),
                now.elapsed()
            );
        }
        drop(index);
        assert!(!dir.exists());
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires PulseDebugFixture"]
fn edits_only_selected_dex() -> Result<()> {
    use std::io::Read;
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let fixture = File::open(std::env::var_os("PULSE_TEST_APK").unwrap())?;
    let mut original = ZipArchive::new(fixture)?;
    let input = dir.path().join("multi.apk");
    let mut zip = zip::ZipWriter::new(File::create_new(&input)?);
    let mut bytes = vec![];
    original.by_name("classes.dex")?.read_to_end(&mut bytes)?;
    for name in ["classes.dex", "classes2.dex"] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(&bytes)?;
    }
    zip.start_file(
        "AndroidManifest.xml",
        zip::write::SimpleFileOptions::default(),
    )?;
    io::copy(&mut original.by_name("AndroidManifest.xml")?, &mut zip)?;
    zip.finish()?;
    let index = Index::open(&input)?;
    let id = index
        .classes
        .iter()
        .position(|c| c.dex == 1 && c.name.ends_with(".MainActivity"))
        .unwrap();
    let source = index.source(id)?;
    let root = dir.path().join("project");
    let mut edits = Edits::from([(id, ".class public Lwrong;".into())]);
    assert!(index.prepare(&input, &root, &edits).is_err());
    edits.insert(
        id,
        source.replace("Pulse debug fixture", "Secondary edited"),
    );
    index.prepare(&input, &root, &edits)?;
    let output = dir.path().join("result.apk");
    super::build(&root, &output)?;
    let mut result = ZipArchive::new(File::open(&output)?)?;
    let mut primary = vec![];
    result.by_name("classes.dex")?.read_to_end(&mut primary)?;
    assert_eq!(primary, bytes);
    assert!(
        Index::open(&output)?
            .source(id)?
            .contains("Secondary edited")
    );
    Ok(())
}
