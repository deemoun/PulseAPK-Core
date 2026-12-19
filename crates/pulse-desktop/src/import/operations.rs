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
    splits::merge(&parts, &out, || !stop.load(Ordering::Relaxed)).map_err(|_| "SplitInvalid")?;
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
    let mut z =
        ZipArchive::new(File::open(path).map_err(|_| "BadArchive")?).map_err(|_| "BadArchive")?;
    let temp = tempfile::tempdir().map_err(|_| "BundleWrite")?;
    let orig = archive::extract(path, chosen, temp.path(), stop)?;
    let part = splits::identity(&orig).map_err(|_| "SplitInvalid")?;
    let new = splits::identity(replacement).map_err(|_| "SplitInvalid")?;
    if part != new {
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
        } else if name == "manifest.json" {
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
    let dest = dir.join("repacked.xapk");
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
