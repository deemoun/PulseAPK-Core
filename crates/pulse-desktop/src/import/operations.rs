use super::{
    archive::{self, Entry},
    *,
};
use pulse_platform::project::splits;
use std::{
    collections::BTreeSet,
    fs::File,
    io::{self, Read},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, &'static str>;
pub(super) fn suggest(entries: &[Entry], profile: (String, String, u32)) -> BTreeSet<usize> {
    let (abis, locale, dpi) = profile;
    let lang = locale.split(['-', '_']).next().unwrap_or_default();
    let densities = [
        ("ldpi", 120u32),
        ("mdpi", 160),
        ("tvdpi", 213),
        ("hdpi", 240),
        ("xhdpi", 320),
        ("xxhdpi", 480),
        ("xxxhdpi", 640),
    ];
    let mut selected = BTreeSet::new();
    let mut best_abi = None;
    let mut best_dpi = None;
    for (n, e) in entries.iter().enumerate() {
        let file = e
            .name
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let leaf = file.trim_end_matches(".apk");
        if leaf == "universal" {
            return BTreeSet::from([n]);
        }
        if matches!(leaf, "base" | "base-master") {
            selected.insert(n);
            continue;
        }
        let Some(key) = ["split_config.", "config.", "base-"]
            .iter()
            .find_map(|p| leaf.strip_prefix(p))
        else {
            continue;
        };
        if key == lang {
            selected.insert(n);
        }
        if let Some(pos) = abis
            .split(',')
            .position(|abi| abi.replace('-', "_") == key.replace('-', "_"))
        {
            best_abi = Some(best_abi.map_or((pos, n), |old| std::cmp::min(old, (pos, n))));
        }
        if let Some((_, d)) = densities.iter().find(|(s, _)| *s == key) {
            let pair = (d.abs_diff(dpi) as usize, n);
            best_dpi = Some(best_dpi.map_or(pair, |old| std::cmp::min(old, pair)));
        }
    }
    for (_, n) in [best_abi, best_dpi].into_iter().flatten() {
        selected.insert(n);
    }
    selected
}

pub(super) fn unpack(
    path: &Path,
    chosen: &[Entry],
    dir: &Path,
    stop: &AtomicBool,
) -> Result<Vec<PathBuf>> {
    if chosen.len() > 128
        || chosen
            .iter()
            .map(|e| e.size)
            .try_fold(0u64, u64::checked_add)
            .is_none_or(|n| n > 4 << 30)
    {
        return Err("BundleLimit");
    }
    chosen
        .iter()
        .map(|e| archive::extract(path, e, dir, stop))
        .collect()
}

pub(super) fn merge(
    path: &Path,
    chosen: &[Entry],
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf> {
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "BundleWrite")?;
    let parts = unpack(path, chosen, tmp.path(), stop)?;
    let out = tmp.path().join("merged-unsigned.apk");
    splits::merge(&parts, &out, || !stop.load(Ordering::Relaxed)).map_err(|e| {
        match e.to_string().as_str() {
            "Missing feature" | "Feature split" => "FeatureInstall",
            "Mismatched certificates" => "UpdateKeyMismatch",
            "Cancelled" => "Cancelled",
            "Conflicting split file" => "SplitConflict",
            _ => "SplitInvalid",
        }
    })?;
    let dest = dir.join("merged-unsigned.apk");
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    std::fs::hard_link(out, &dest).map_err(|_| "FileExists")?;
    Ok(dest)
}

pub(super) fn repack(
    path: &Path,
    chosen: &Entry,
    replacement: &Path,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf> {
    if chosen.index.is_none() {
        return Err("BadArchive");
    }
    let mut z =
        ZipArchive::new(File::open(path).map_err(|_| "BadArchive")?).map_err(|_| "BadArchive")?;
    let temp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
    let orig = archive::extract(path, chosen, temp.path(), stop)?;
    let part = splits::identity(&orig).map_err(|_| "SplitInvalid")?;
    let new = splits::identity(replacement).map_err(|_| "SplitInvalid")?;
    if (part.package, part.version, part.split, part.target)
        != (new.package, new.version, new.split, new.target)
    {
        return Err("SplitInvalid");
    }
    let items = archive::scan(path)?;
    if items
        .iter()
        .filter(|e| catalog::ext(Path::new(&e.name), "apk"))
        .count()
        > 1
        && !splits::same_signer(&orig, replacement).map_err(|_| "SplitInvalid")?
    {
        return Err("SplitInvalid");
    }
    let input = File::open(replacement).map_err(|_| "InvalidApk")?;
    let size = input.metadata().map_err(|_| "InvalidApk")?.len();
    if size > 4 << 30 {
        return Err("BundleLimit");
    }
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "BundleWrite")?;
    let mut writer = ZipWriter::new(tmp);
    let mut seen = BTreeSet::new();
    let mut replaced = false;
    for i in 0..z.len() {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled");
        }
        let f = z.by_index(i).map_err(|_| "BadArchive")?;
        let name = f.name().map_err(|_| "ZipUnsafe")?.into_owned();
        if !seen.insert(name.clone())
            || f.is_symlink()
            || f.enclosed_name().is_none()
            || name.contains('\\')
        {
            return Err("ZipUnsafe");
        }
        if name == chosen.name {
            writer
                .start_file(
                    &name,
                    SimpleFileOptions::default().compression_method(f.compression()),
                )
                .map_err(|_| "BundleWrite")?;
            if io::copy(&mut (&input).take(size + 1), &mut writer).map_err(|_| "BundleWrite")?
                != size
            {
                return Err("BundleWrite");
            }
            replaced = true;
        } else if name == "manifest.json" && catalog::ext(path, "xapk") {
            let mut data = Vec::new();
            f.take(2_097_153)
                .read_to_end(&mut data)
                .map_err(|_| "BadArchive")?;
            if data.len() > 2_097_152 {
                return Err("BundleLimit");
            }
            let mut json: serde_json::Value =
                serde_json::from_slice(&data).map_err(|_| "BadArchive")?;
            if let Some(n) = json.get_mut("total_size")
                && let Some(old) = n.as_u64()
            {
                *n = serde_json::json!(
                    old.checked_sub(chosen.size)
                        .and_then(|v| v.checked_add(size))
                        .ok_or("BadArchive")?
                );
            }
            writer
                .start_file(name, SimpleFileOptions::default())
                .map_err(|_| "BundleWrite")?;
            serde_json::to_writer(&mut writer, &json).map_err(|_| "BundleWrite")?;
        } else {
            writer.raw_copy_file(f).map_err(|_| "BundleWrite")?;
        }
    }
    if !replaced || stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    let tmp = writer.finish().map_err(|_| "BundleWrite")?;
    let ext = ["xapk", "apkm", "apks", "apkx"]
        .into_iter()
        .find(|ext| catalog::ext(path, ext))
        .ok_or("BadArchive")?;
    let dest = dir.join(format!("repacked.{ext}"));
    tmp.persist_noclobber(&dest).map_err(|_| "FileExists")?;
    Ok(dest)
}

pub(super) async fn universal(
    path: &Path,
    jar: &Path,
    java: &str,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
    let tool = tmp.path().join("bundletool.jar");
    if tokio::fs::metadata(jar)
        .await
        .map_err(|_| "BundleTool")?
        .len()
        != 32520401
    {
        return Err("BundleTool");
    }
    let bytes = tokio::fs::read(jar).await.map_err(|_| "BundleTool")?;
    if format!("{:x}", Sha256::digest(&bytes))
        != "a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29"
    {
        return Err("BundleTool");
    }
    tokio::fs::write(&tool, bytes)
        .await
        .map_err(|_| "BundleWrite")?;
    let output = tmp.path().join("generated.apks");
    let mut cmd = tokio::process::Command::new(if java.is_empty() { "java" } else { java });
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd
        .arg("-jar")
        .arg(tool)
        .args(["build-apks", "--mode=universal"])
        .arg(format!("--bundle={}", path.display()))
        .arg(format!("--output={}", output.display()))
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "BundleTool")?;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled");
        }
        if let Some(status) = child.try_wait().map_err(|_| "BundleTool")? {
            if !status.success() {
                return Err("BundleTool");
            }
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let entries = archive::scan(&output)?;
    let apk = entries
        .iter()
        .find(|e| e.name == "universal.apk")
        .ok_or("BundleTool")?;
    archive::extract(&output, apk, dir, stop)
}

type Profile = (String, String, u32);
pub(super) fn inspect(
    path: &Path,
    entries: &[Entry],
    profile: Option<(Profile, u32)>,
    stop: &AtomicBool,
) -> Result<(String, BTreeSet<usize>)> {
    let tmp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
    let installed_set = profile.is_some()
        && catalog::ext(path, "apks")
        && entries.iter().any(|e| e.name.starts_with("splits/"));
    let ids = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !installed_set || e.name.starts_with("splits/"))
        .filter(|(_, e)| e.index.is_none() || catalog::ext(Path::new(&e.name), "apk"))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    // The installation limit concerns only the selected set. Bundletool
    // archives can contain hundreds of alternative configurations.
    if ids
        .iter()
        .try_fold(0u64, |n, &i| n.checked_add(entries[i].size))
        .is_none_or(|n| n > 4 << 30)
    {
        return Err("BundleLimit");
    }
    let files = ids
        .iter()
        .map(|&i| archive::extract(path, &entries[i], tmp.path(), stop))
        .collect::<Result<Vec<_>>>()?;
    let mut parts = Vec::new();
    let mut lines = vec![];
    let mut selected = BTreeSet::new();
    for (n, file) in ids.iter().zip(&files) {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled");
        }
        let part = splits::identity(file).map_err(|_| "SplitInvalid")?;
        let mut deps = part.requires.clone();
        if !part.target.is_empty() {
            deps.insert(part.target.clone());
        }
        let mut label = if part.split.is_empty() {
            "base".into()
        } else {
            part.split.clone()
        };
        if !deps.is_empty() {
            label.push_str(&format!(
                " → {}",
                deps.into_iter().collect::<Vec<_>>().join(", ")
            ))
        }
        lines.push(format!(
            "{} · {} · {} · API {} · {} · {}",
            entries[*n].name,
            part.package,
            part.version,
            part.min_sdk,
            label,
            part.abis.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        parts.push(part);
    }
    let abis = parts
        .iter()
        .flat_map(|p| p.abis.iter().map(String::as_str))
        .collect::<BTreeSet<_>>();
    let locales = parts
        .iter()
        .filter_map(|p| p.split.rsplit_once("config.").map(|(_, name)| name))
        .filter(|name| {
            let code = name.split(['-', '_']).next().unwrap_or_default();
            (2..=3).contains(&code.len())
                && code.bytes().all(|b| b.is_ascii_lowercase())
                && code != "x86"
        })
        .collect::<BTreeSet<_>>();
    let features = parts
        .iter()
        .filter(|p| p.feature)
        .map(|p| p.split.as_str())
        .collect::<BTreeSet<_>>();
    lines.insert(
        0,
        format!(
            "{} APK · ABI [{}] · Locale [{}] · Modules [{}]",
            parts.len(),
            abis.into_iter().collect::<Vec<_>>().join(", "),
            locales.into_iter().collect::<Vec<_>>().join(", "),
            features.into_iter().collect::<Vec<_>>().join(", ")
        ),
    );
    if let Some((device, sdk)) = profile {
        let bases = parts
            .iter()
            .filter(|p| p.split.is_empty())
            .collect::<Vec<_>>();
        if bases.len() != 1
            || parts
                .iter()
                .any(|p| p.package != bases[0].package || p.version != bases[0].version)
        {
            return Err("SplitInvalid");
        }
        let mut modules = BTreeSet::from([String::new()]);
        loop {
            let old = modules.len();
            for p in &parts {
                if modules.contains(&p.split) {
                    modules.extend(p.requires.iter().cloned());
                }
            }
            if old == modules.len() {
                break;
            }
        }
        for module in modules {
            let mut candidates = vec![];
            let mut indices = vec![];
            for (i, part) in parts.iter().enumerate() {
                if part.split == module {
                    selected.insert(ids[i]);
                    continue;
                }
                if part.target != module || part.feature {
                    continue;
                }
                let Some((_, key)) = part.split.rsplit_once("config.") else {
                    continue;
                };
                let mut entry = entries[ids[i]].clone();
                entry.name = format!("config.{key}.apk");
                candidates.push(entry);
                indices.push(ids[i]);
            }
            for idx in suggest(&candidates, device.clone()) {
                selected.insert(indices[idx]);
            }
        }
        let compatible = |abi: &str| {
            device
                .0
                .split(',')
                .any(|a| a.replace('-', "_") == abi.replace('-', "_"))
        };
        let abi_parts = parts
            .iter()
            .any(|p| !p.abis.is_empty() && p.target.is_empty() && !p.feature);
        let chosen = ids
            .iter()
            .enumerate()
            .filter(|(_, n)| selected.contains(n))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if chosen.iter().any(|&i| {
            parts[i].min_sdk > sdk
                || !parts[i].abis.is_empty() && !parts[i].abis.iter().any(|a| compatible(a))
        }) || abi_parts && !chosen.iter().any(|&i| !parts[i].abis.is_empty())
        {
            return Err("IncompatibleDevice");
        }
        splits::validated(
            &chosen.iter().map(|&i| files[i].clone()).collect::<Vec<_>>(),
            false,
        )
        .map_err(|_| "SplitInvalid")?;
        lines.insert(
            0,
            format!(
                "✓ API {sdk} · {} · {} · {} dpi",
                device.0, device.1, device.2
            ),
        );
    }
    Ok((lines.join("\n"), selected))
}

pub(super) fn expansions(
    path: &Path,
    entries: &[Entry],
    package: &str,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<Vec<(String, PathBuf)>> {
    let mut output = vec![];
    let mut names = BTreeSet::new();
    let mut zip =
        ZipArchive::new(File::open(path).map_err(|_| "BadArchive")?).map_err(|_| "BadArchive")?;
    for e in entries
        .iter()
        .filter(|e| catalog::ext(Path::new(&e.name), "obb"))
    {
        let leaf = e.name.rsplit('/').next().ok_or("BadArchive")?;
        if !pulse_platform::device::obb_name(package, leaf)
            || !names.insert(leaf)
            || e.size > 4 << 30
            || names.len() > 2
        {
            return Err("BadArchive");
        }
        let file = zip
            .by_index(e.index.ok_or("BadArchive")?)
            .map_err(|_| "BadArchive")?;
        if file.name().map_err(|_| "BadArchive")? != e.name
            || file.size() != e.size
            || file.crc32() != e.crc
        {
            return Err("BadArchive");
        }
        let dest = dir.join(leaf);
        archive::copy(
            file,
            &mut File::create_new(&dest).map_err(|_| "BundleWrite")?,
            e.size,
            stop,
        )?;
        output.push((leaf.to_owned(), dest));
    }
    Ok(output)
}

pub(super) fn export_set(
    file: &Path,
    parts: &[Entry],
    chosen: &[Entry],
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf> {
    let tmp = tempfile::tempdir_in(dir).map_err(|_| "BundleWrite")?;
    let count = parts
        .iter()
        .filter(|p| p.index.is_none() || catalog::ext(Path::new(&p.name), "apk"))
        .count();
    if chosen.len() != count || chosen.is_empty() {
        return Err("SplitInvalid");
    }
    let input = if chosen.len() == 1 {
        let path = archive::extract(file, &chosen[0], tmp.path(), stop)?;
        let id = splits::identity(&path).map_err(|_| "SplitInvalid")?;
        if id.needs_splits || !id.split.is_empty() || !id.requires.is_empty() {
            return Err("SplitInvalid");
        }
        path
    } else {
        merge(file, chosen, tmp.path(), stop)?
    };
    pulse_platform::project::audit::verify(&input, false).map_err(|_| "SplitInvalid")?;
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled");
    }
    let out = dir.join(if chosen.len() == 1 {
        "universal.apk"
    } else {
        "universal-unsigned.apk"
    });
    std::fs::hard_link(input, &out).map_err(|_| "FileExists")?;
    Ok(out)
}
