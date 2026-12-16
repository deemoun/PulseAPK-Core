// Keep only DEX files in a private temporary workspace. ZIP member names
// are display data, never filesystem paths. No resource or manifest decode.
use super::{File, Path, Read, Result, ZipArchive, helper};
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
    ordinal: usize,
}
#[derive(Debug)]
pub struct Index {
    dir: TempDir,
    pub digest: String,
    pub dex_names: Vec<String>,
    pub classes: Vec<Class>,
}
fn read_limited(path: &Path) -> Result<String> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut text = String::new();
    File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err("Smali output exceeds size limit".into());
    }
    Ok(text)
}

impl Index {
    pub fn open(apk: &Path) -> Result<Self> {
        let mut file = File::open(apk)?;
        let digest = fingerprint(&mut file)?;
        let mut archive = ZipArchive::new(file)?;
        let dir = tempfile::Builder::new()
            .prefix("pulse-explorer-")
            .tempdir()?;
        let mut classes = Vec::new();
        let mut dex_names = Vec::new();
        let mut remaining = 512 * 1024 * 1024u64;
        let mut text_budget = 64 * 1024 * 1024usize;
        for i in 0..archive.len() {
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
            let list = dir.path().join(format!("{dex}.list"));
            helper("index", &path, &list)?;
            let descriptors = read_limited(&list)?;
            text_budget = text_budget
                .checked_sub(descriptors.len())
                .ok_or("Class index size limit exceeded")?;
            for (ordinal, line) in descriptors.lines().enumerate() {
                if classes.len() >= 500_000 {
                    return Err("Class count size limit exceeded".into());
                }
                let name = line
                    .strip_prefix('L')
                    .and_then(|n| n.strip_suffix(';'))
                    .unwrap_or(line)
                    .replace('/', ".");
                classes.push(Class { name, dex, ordinal });
            }
            dex_names.push(name);
        }
        classes.sort_unstable_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then(a.dex.cmp(&b.dex))
                .then(a.ordinal.cmp(&b.ordinal))
        });
        Ok(Self {
            dir,
            digest,
            dex_names,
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

    pub fn source(&self, selection: usize) -> Result<String> {
        let class = self.classes.get(selection).ok_or("Unknown Smali class")?;
        let path = self.dir.path().join(format!("{}.dex", class.dex));
        let tmp = tempfile::tempdir_in(self.dir.path())?;
        let output = tmp.path().join("class.smali");
        helper(&format!("show:{}", class.ordinal), &path, &output)?;
        read_limited(&output)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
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
    #[ignore = "requires the built pulse-dex helper and a test APK"]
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
#[ignore = "requires PulseDebugFixture and the release pulse-dex helper"]
fn edits_only_selected_dex() -> Result<()> {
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
