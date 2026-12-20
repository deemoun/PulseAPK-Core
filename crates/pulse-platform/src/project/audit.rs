use super::*;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub package: String,
    pub dex: usize,
    pub classes: u64,
    pub methods: u64,
    pub bytes: u64,
}
pub fn verify(path: &Path, signed: bool) -> Result<Stats> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let mut stats = Stats {
        bytes: fs::metadata(path)?.len(),
        ..Default::default()
    };
    let mut manifest = false;
    let mut names = BTreeSet::new();
    let mut classes = BTreeSet::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        if entry.is_dir() {
            continue;
        }
        safe(&portable_member(&name))?;
        if !names.insert(name.clone()) {
            return Err(format!("Duplicate entry {name}").into());
        }
        if !dex(&name) && name != "AndroidManifest.xml" && name != "resources.arsc" {
            continue;
        }
        let mut data = Vec::new();
        let size = entry.size();
        if size > 512 << 20 || entry.by_ref().take(size + 1).read_to_end(&mut data)? as u64 != size
        {
            return Err(format!("Invalid size {name}").into());
        }
        if name == "AndroidManifest.xml" {
            let xml = decode_xml(&data)?;
            let doc = roxmltree::Document::parse(&xml)?;
            let root = doc.root_element();
            manifest = root.has_tag_name("manifest");
            stats.package = root.attribute("package").unwrap_or_default().to_owned();
        } else if name == "resources.arsc" {
            apk::res::ResourceTable::parse(&data).map_err(|e| format!("{name}: {e}"))?;
        } else {
            pulse_dex::verify_dex(&data).map_err(|e| format!("{name}: {e}"))?;
            for class in pulse_dex::DexFile::index(&data)? {
                if !classes.insert(class) {
                    return Err(format!("{name}: duplicate class").into());
                }
            }
            let (c, m) = overview::counts(&data)?;
            stats.classes += c;
            stats.methods += m;
            stats.dex += 1;
        }
    }
    if stats.dex > 0 && !names.contains("classes.dex") {
        return Err("Missing classes.dex".into());
    }
    if !manifest {
        return Err("Invalid AndroidManifest.xml".into());
    }
    if signed {
        splits::certificates(path)?;
    }
    Ok(stats)
}

// Process-local cache. Never trust a DEX supplied in a writable project cache.
type Items = std::collections::VecDeque<([u8; 32], Arc<Vec<u8>>)>;
static CACHE: Mutex<Items> = Mutex::new(Items::new());
pub fn cache_bytes() -> usize {
    CACHE
        .lock()
        .map(|c| c.iter().map(|(_, d)| d.len()).sum())
        .unwrap_or_default()
}
pub fn clear_cache() {
    if let Ok(mut c) = CACHE.lock() {
        c.clear()
    }
}
pub(super) fn key(root: &Path) -> Result<[u8; 32]> {
    let mut todo = vec![root.to_owned()];
    let mut files = vec![];
    while let Some(dir) = todo.pop() {
        for e in dir.read_dir()? {
            let e = e?;
            if e.file_type()?.is_dir() {
                todo.push(e.path())
            } else if e.path().extension().is_some_and(|s| s == "smali")
                || e.file_name() == "dex-version"
            {
                files.push(e.path())
            }
        }
    }
    files.sort();
    let mut hash = Sha256::new();
    for p in files {
        let name = p.strip_prefix(root)?.as_os_str().as_encoded_bytes();
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        let mut h = Sha256::new();
        io::copy(&mut File::open(&p)?, &mut h)?;
        hash.update(h.finalize());
    }
    Ok(hash.finalize().into())
}
pub(super) fn assemble(
    src: &Path,
    out: &Path,
    mode: pulse_core::DexMode,
    opt: pulse_dex::BuildOptions,
    mut report: impl FnMut(&str),
) -> Result<()> {
    let before = key(src)?;
    if !opt.strict
        && let Some(data) = CACHE.lock().ok().and_then(|c| {
            c.iter()
                .find(|(id, _)| *id == before)
                .map(|(_, b)| b.clone())
        })
    {
        File::create_new(out)?.write_all(&data)?;
        report("Cache ✓");
        return Ok(());
    }
    opt.build_with_mode_and_progress(src, out, policy(mode), report)
        .map_err(|e| format!("{}: {e}", src.display()))?;
    let limit = if mode == pulse_core::DexMode::LowMemory {
        0
    } else {
        96 << 20
    };
    if fs::metadata(out)?.len() <= limit && key(src)? == before {
        let data = Arc::new(fs::read(out)?);
        if let Ok(mut cache) = CACHE.lock() {
            cache.push_back((before, data));
            while cache.iter().map(|(_, b)| b.len()).sum::<usize>() > limit as usize {
                cache.pop_front();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_and_missing_primary_dex_fail_verification() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let apk = tmp.path().join("test.apk");
        let xml = link::Linker::new()?.compile(r#"<manifest package="org.example.audit" />"#)?;
        let src = tmp.path().join("test.smali");
        fs::write(&src, ".class public LAudit;\n.super Ljava/lang/Object;\n")?;
        let dex = tmp.path().join("classes.dex");
        assemble(
            tmp.path(),
            &dex,
            Default::default(),
            Default::default(),
            |_| {},
        )?;
        let bytes = fs::read(dex)?;
        for (files, expected) in [
            (vec![("classes.dex", &bytes[..8])], "classes.dex:"),
            (vec![("classes2.dex", &bytes[..])], "Missing classes.dex"),
            (
                vec![("classes.dex", &bytes[..]), ("classes2.dex", &bytes[..])],
                "duplicate class",
            ),
        ] {
            let mut z = ZipWriter::new(File::create(&apk)?);
            z.start_file("AndroidManifest.xml", SimpleFileOptions::default())?;
            z.write_all(&xml)?;
            for (name, data) in files {
                z.start_file(name, SimpleFileOptions::default())?;
                z.write_all(data)?;
            }
            z.finish()?;
            let error = verify(&apk, false).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
        Ok(())
    }
    #[test]
    fn changed_content_and_version_invalidate_cache() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("test.smali");
        for (i, class) in ["CacheOne", "CacheOne", "CacheTwo", "CacheTwo"]
            .iter()
            .enumerate()
        {
            fs::write(
                &src,
                format!(".class public L{class};\n.super Ljava/lang/Object;\n"),
            )?;
            if i == 3 {
                fs::write(dir.path().join("dex-version"), b"dex\n039\0")?;
            }
            let out = dir.path().join(format!("{i}.dex"));
            let mut hit = false;
            assemble(
                dir.path(),
                &out,
                Default::default(),
                Default::default(),
                |s| hit |= s.starts_with("Cache"),
            )?;
            assert_eq!(hit, i == 1);
            let dex = pulse_dex::DexFile::open(out)?;
            assert_eq!(dex.version(), if i == 3 { 39 } else { 35 });
            assert_eq!(dex.classes(), [format!("L{class};")]);
        }
        Ok(())
    }
}

#[test]
#[ignore = "PULSE_STRESS_LIST lists local real APKs"]
fn stress_rebuild() -> Result<()> {
    let list = fs::read_to_string(std::env::var_os("PULSE_STRESS_LIST").unwrap())?;
    let mut errors = vec![];
    for line in list.lines() {
        let start = std::time::Instant::now();
        let apk = Path::new(line);
        let work = || -> Result<Stats> {
            let tmp = tempfile::tempdir()?;
            let root = tmp.path().join("src");
            let out = tmp.path().join("built.apk");
            decode_selected(apk, &root, false, false, |_| false)?;
            build(&root, &out)?;
            let stats = verify(&out, false)?;
            if splits::identity(&out)? != splits::identity(apk)? {
                return Err("identity mismatch".into());
            }
            Ok(stats)
        };
        match work() {
            Ok(s) => println!(
                "REBUILD {} {} {} {}",
                apk.file_name().unwrap().to_string_lossy(),
                s.classes,
                s.methods,
                start.elapsed().as_millis()
            ),
            Err(e) => {
                println!("FAIL {line} {e}");
                errors.push(line);
            }
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}
