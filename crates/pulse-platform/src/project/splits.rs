//! Merge base configuration splits only. Installation uses original signed files.
use super::*;
use apk::xml::Document;

fn member(z: &mut ZipArchive<File>, name: &str, max: u64) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    z.by_name(name)?.take(max + 1).read_to_end(&mut b)?;
    if b.len() as u64 > max {
        return Err("Entry too large".into());
    }
    Ok(b)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Identity {
    pub package: String,
    pub version: String,
    pub split: String,
    pub target: String,
    pub requires: BTreeSet<String>,
    pub min_sdk: u32,
    pub feature: bool,
    pub needs_splits: bool,
    pub abis: BTreeSet<String>,
}
pub fn identity(path: &Path) -> Result<Identity> {
    let mut z = ZipArchive::new(File::open(path)?)?;
    let xml = decode_xml(&member(&mut z, "AndroidManifest.xml", 16 << 20)?)?;
    let doc = roxmltree::Document::parse(&xml)?;
    let root = doc.root_element();
    let android = "http://schemas.android.com/apk/res/android";
    let package = root
        .attribute("package")
        .ok_or("Missing package")?
        .to_owned();
    let version = format!(
        "{}:{}",
        root.attribute((android, "versionCodeMajor")).unwrap_or("0"),
        root.attribute((android, "versionCode"))
            .ok_or("Missing version")?
    );
    let mut abis = BTreeSet::new();
    for i in 0..z.len() {
        let entry = z.by_index_raw(i)?;
        let name = entry.name()?;
        if let Some((abi, path)) = name.strip_prefix("lib/").and_then(|n| n.split_once('/'))
            && path.ends_with(".so")
        {
            abis.insert(abi.to_owned());
        }
    }
    let attr = |key| {
        root.attribute((android, key))
            .or_else(|| root.attribute(key))
    };
    let requires = root
        .children()
        .filter(|n| n.has_tag_name("uses-split"))
        .filter_map(|n| n.attribute((android, "name")))
        .map(str::to_owned)
        .collect();
    let min_sdk = root
        .children()
        .find(|n| n.has_tag_name("uses-sdk"))
        .and_then(|n| n.attribute((android, "minSdkVersion")))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    Ok(Identity {
        abis,
        requires,
        min_sdk,
        needs_splits: attr("requiredSplitTypes").is_some_and(|s| !s.is_empty())
            || root.descendants().any(|node| {
                ((node == root || node.has_tag_name("application"))
                    && matches!(
                        node.attribute((android, "isSplitRequired")),
                        Some("true" | "1")
                    ))
                    || (node.has_tag_name("meta-data")
                        && node.attribute((android, "name"))
                            == Some("com.android.vending.splits.required")
                        && matches!(node.attribute((android, "value")), Some("true" | "1")))
            }),
        feature: matches!(attr("isFeatureSplit"), Some("true" | "1")),
        package,
        version,
        split: root.attribute("split").unwrap_or_default().into(),
        target: attr("configForSplit").unwrap_or_default().into(),
    })
}

// Android Build Tools can verify signing schemes unsupported by rust-apk.
pub fn certificates(path: &Path) -> Result<BTreeSet<String>> {
    if let Ok(report) = apk::sign::verify(path) {
        let ids = report
            .signers()
            .iter()
            .map(|s| {
                s.certificate()
                    .sha256_fingerprint()
                    .iter()
                    .map(|v| format!("{v:02x}"))
                    .collect::<String>()
            })
            .collect::<BTreeSet<_>>();
        if !ids.is_empty() {
            return Ok(ids);
        }
    }
    let jar = crate::profile::sdk_signer().ok_or("Cannot verify APK signature without SDK")?;
    let java = std::env::var_os("JAVA_HOME")
        .map(|dir| PathBuf::from(dir).join("bin/java"))
        .unwrap_or_else(|| "java".into());
    let mut cmd = std::process::Command::new(java);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let output = cmd
        .arg("-jar")
        .arg(jar)
        .args(["verify", "--print-certs"])
        .arg(path)
        .output()?;
    if !output.status.success() {
        return Err("APK verification failed".into());
    }
    let ids = std::str::from_utf8(&output.stdout)?
        .lines()
        .filter(|l| l.starts_with("Signer #") || l.starts_with("V") && l.contains(" Signer:"))
        .filter_map(|l| l.split_once(" certificate SHA-256 digest: "))
        .map(|(_, v)| v.trim().to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    if ids.is_empty()
        || ids
            .iter()
            .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("Missing signing certificate".into());
    }
    Ok(ids)
}

pub fn same_signer(a: &Path, b: &Path) -> Result<bool> {
    Ok(certificates(a)? == certificates(b)?)
}
pub fn validated(files: &[PathBuf], merge: bool) -> Result<Vec<PathBuf>> {
    let mut parts = files
        .iter()
        .map(|p| Ok((identity(p)?, p.clone())))
        .collect::<Result<Vec<_>>>()?;
    parts.sort_by(|a, b| a.0.split.cmp(&b.0.split));
    let (base, path) = parts.first().ok_or("Missing base")?;
    if !base.split.is_empty() || files.len() == 1 && base.needs_splits {
        return Err("Missing base".into());
    }
    if parts.len() > 128
        || files
            .iter()
            .any(|p| fs::metadata(p).is_ok_and(|m| m.len() > 1024 * 1024 * 1024))
    {
        return Err("Split set exceeds verification limits".into());
    }
    let signer = certificates(path)?;
    let mut seen = BTreeSet::new();
    for (part, p) in &parts {
        if part.package != base.package
            || part.version != base.version
            || !seen.insert(part.split.as_str())
        {
            return Err("Mismatched split set".into());
        }
        if p != path
            && merge
            && (part.feature || !part.split.starts_with("config.") || !part.target.is_empty())
        {
            return Err("Feature split".into());
        }
        if p != path && certificates(p)? != signer {
            return Err("Mismatched certificates".into());
        }
    }
    if parts.iter().any(|(s, _)| {
        (!s.target.is_empty() && !seen.contains(s.target.as_str()))
            || s.requires.iter().any(|name| !seen.contains(name.as_str()))
    }) {
        return Err("Missing feature".into());
    }
    Ok(parts.into_iter().map(|(_, p)| p).collect())
}

pub fn merge(files: &[PathBuf], output: &Path, running: impl Fn() -> bool) -> Result<()> {
    if files.len() < 2 {
        return Err("Missing splits".into());
    }
    let files = validated(files, true)?;
    let mut out = ZipWriter::new(File::create_new(output)?);
    let mut names = BTreeSet::new();
    let mut tables = Vec::new();
    let mut remaining = 4_u64 << 30;
    let mut table_budget = 128_u64 << 20;
    for (idx, path) in files.iter().enumerate() {
        let mut zip = ZipArchive::new(File::open(path)?)?;
        let mut zip_index = BTreeSet::new();
        for i in 0..zip.len() {
            if !running() {
                return Err("Cancelled".into());
            }
            let mut f = zip.by_index(i)?;
            let name = f.name()?.into_owned();
            if f.is_dir() || signature(&name) {
                continue;
            }
            if !f.is_file()
                || f.is_symlink()
                || name.contains('\\')
                || name.split('/').any(|s| matches!(s, "" | "." | ".."))
            {
                return Err("Invalid path".into());
            }
            if matches!(name.as_str(), "resources.arsc" | "AndroidManifest.xml")
                && !zip_index.insert(name.clone())
            {
                return Err("Duplicate metadata".into());
            }
            if name == "resources.arsc" {
                table_budget = table_budget.checked_sub(f.size()).ok_or("Resource limit")?;
                drop(f);
                tables.push(member(&mut zip, &name, 128 << 20)?);
                continue;
            }
            if name == "AndroidManifest.xml" {
                if idx != 0 {
                    continue;
                }
                drop(f);
                let mut doc = Document::decode(&member(&mut zip, &name, 16 << 20)?)?;
                doc.root.attributes.retain(|a| {
                    !matches!(
                        a.name.name.as_str(),
                        "requiredSplitTypes" | "splitTypes" | "isSplitRequired"
                    )
                });
                if let Some(app) = doc.root.element_mut("application") {
                    app.attributes.retain(|a| a.name.name != "isSplitRequired");
                    app.children.retain(|child| !matches!(child, apk::xml::Node::Element(e) if e.name=="meta-data" && e.attributes.iter().any(|a|matches!(&a.value,apk::res::Value::String(s) if s=="com.android.vending.splits.required" || s=="com.android.vending.splits"))));
                }
                out.start_file(&name, SimpleFileOptions::default())?;
                out.write_all(&doc.encode(&())?)?;
                continue;
            }
            if !names.insert(name.clone()) || (idx != 0 && dex(&name)) {
                return Err("Conflicting split file".into());
            }
            let size = f.size();
            remaining = remaining.checked_sub(size).ok_or("Size limit")?;
            let align = if name.ends_with(".so") { 16384 } else { 4 };
            let opt = SimpleFileOptions::default().compression_method(f.compression());
            out.start_file(
                &name,
                if f.compression() == Method::Stored {
                    opt.with_alignment(align)
                } else {
                    opt
                },
            )?;
            if io::copy(&mut f.by_ref().take(size + 1), &mut out)? != size {
                return Err("Size mismatch".into());
            }
        }
    }
    if !tables.is_empty() {
        let bytes = table::merge(&tables)?;
        out.start_file(
            "resources.arsc",
            SimpleFileOptions::default()
                .compression_method(Method::Stored)
                .with_alignment(4),
        )?;
        out.write_all(&bytes)?;
    }
    out.finish()?;
    // The merged manifest no longer requires its configuration splits, and
    // ABI-specific splits contribute their libraries to the base.
    let mut expected = identity(&files[0])?;
    expected.needs_splits = false;
    for config in &files[1..] {
        expected.abis.extend(identity(config)?.abis);
    }
    if identity(output)? != expected {
        return Err("Invalid merged APK".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "PULSE_SPLIT_DIR contains signed base.apk and config APKs"]
    fn real_split_merge() -> Result<()> {
        let d = PathBuf::from(std::env::var_os("PULSE_SPLIT_DIR").unwrap());
        let input = [d.join("base.apk"), d.join("en.apk"), d.join("xxhdpi.apk")];
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("merged.apk");
        merge(&input, &out, || true)?;
        let data = overview::read(&out)?;
        assert_eq!(data.package, identity(&input[0])?.package);
        assert!(data.dex > 0);
        Ok(())
    }
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires isolated emulator and PULSE_SPLIT_DIR"]
async fn real_install_set() {
    let serial = std::env::var("PULSE_INSTALL_EMULATOR").unwrap();
    assert!(serial.starts_with("emulator-"));
    let d = PathBuf::from(std::env::var_os("PULSE_SPLIT_DIR").unwrap());
    let settings = pulse_core::Settings {
        is_device_tools_enabled: true,
        adb_path: std::env::var("PULSE_ADB").unwrap(),
        ..Default::default()
    };
    let profile = crate::device::split_profile(&settings, &serial)
        .await
        .unwrap();
    assert!(!profile.0.is_empty() && profile.2 > 0);
    let paths = [
        "base",
        "en",
        "xxhdpi",
        "assets",
        "assets-xxhdpi",
        "java",
        "java-xxhdpi",
    ]
    .map(|s| d.join(format!("{s}.apk")));
    crate::device::install_set(&settings, &serial, paths.to_vec())
        .await
        .unwrap();
}
