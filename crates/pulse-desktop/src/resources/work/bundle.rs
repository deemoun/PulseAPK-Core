use super::*;
pub(super) fn variants(p: &str) -> String {
    let Some((dir, name)) = p.rsplit_once('/') else {
        return p.into();
    };
    if p.starts_with(ROOT)
        && let Some((base, density)) = dir.rsplit_once('/')
        && let Some(x) = density
            .strip_suffix('x')
            .and_then(|x| x.parse::<f32>().ok())
        && x.is_finite()
        && x > 0.
    {
        return format!("{base}/{name}");
    }
    p.to_owned()
}
pub(in crate::resources) fn image_file(p: &str) -> bool {
    assets::replaceable(p) && matches!(p.rsplit('.').next(), Some("png" | "jpg" | "jpeg" | "webp"))
}
pub(in crate::resources) fn manifest(
    path: &Path,
    edits: &Changes,
    names: &BTreeSet<String>,
    stop: &Control,
) -> R<BTreeMap<String, BTreeSet<String>>> {
    let mut out = BTreeMap::<String, BTreeSet<String>>::new();
    if names.contains(BIN) {
        let mut apk = pulse_inspect::PulseInspect::builder()
            .memory_limit_mb(192)
            .cancellation(stop.clone())
            .open(path)
            .map_err(err)?;
        for item in &apk.document(BIN).map_err(err)?.items {
            let k = if item.name.starts_with(ROOT) {
                item.name.clone()
            } else {
                format!("{ROOT}{}", item.name)
            };
            out.entry(k)
                .or_default()
                .extend(item.links.iter().filter(|p| p.starts_with(ROOT)).cloned());
        }
    }
    if names.contains(JSON) {
        let data = bytes(path, edits, JSON)?;
        let map = serde_json::from_slice::<BTreeMap<String, Vec<String>>>(&data).map_err(err)?;
        for (key, v) in map {
            out.entry(format!("{ROOT}{key}"))
                .or_default()
                .extend(v.into_iter().map(|s| format!("{ROOT}{s}")));
        }
    }
    let fonts = "assets/flutter_assets/FontManifest.json";
    if names.contains(fonts) {
        let data = bytes(path, edits, fonts)?;
        let groups = serde_json::from_slice::<Vec<serde_json::Value>>(&data).map_err(err)?;
        for group in groups {
            let family = group["family"].as_str().ok_or("Invalid font family")?;
            let links = out.entry(format!("Font: {family}")).or_default();
            for item in group["fonts"].as_array().ok_or("Invalid font variants")? {
                let p = item["asset"].as_str().ok_or("Missing font asset")?;
                links.insert(format!("{ROOT}{p}"));
            }
        }
    }
    Ok(out)
}
pub(super) fn flutter(
    path: &Path,
    edits: &Changes,
    names: &BTreeSet<String>,
    stop: &Control,
    out: &mut Report,
) -> R<()> {
    let mut apk = pulse_inspect::PulseInspect::builder()
        .memory_limit_mb(192)
        .cancellation(stop.clone())
        .open(path)
        .map_err(err)?;
    let info = apk.flutter(true).map_err(err)?;
    for p in names.iter().filter(|p| group(9, p)) {
        out.access[match access(p) {
            "AssetEditable" => 0,
            "AssetReplace" => 1,
            _ => 2,
        }] += 1;
    }
    out.sections.push(("ResourceInfo", 0));
    revisions(path, names, out)?;
    let notes = licenses(path, names);
    let mut packages = info.packages;
    for k in notes.keys() {
        packages.entry(k.clone()).or_default();
    }
    out.cards
        .push(format!("Flutter · {}", size(info.sizes.values().sum())));
    out.cards.push(format!("pkg · {}", packages.len()));
    out.cards.push(format!(
        "{} PNG / SVG / WebP",
        names
            .iter()
            .filter(|p| p.starts_with(ROOT) && group(2, p))
            .count()
    ));
    let kernel = names.iter().any(|n| n.ends_with("/kernel_blob.bin"));
    let aot = names.iter().any(|n| n.ends_with("/libapp.so"));
    let mode = if kernel {
        "Debug · kernel_blob.bin"
    } else if aot
        && info.modes.iter().any(|m| m.contains("profile"))
        && !info.modes.iter().any(|m| m.contains("release"))
    {
        "Profile ? · AOT"
    } else if aot
        && info.modes.iter().any(|m| m.contains("release"))
        && !info.modes.iter().any(|m| m.contains("profile"))
    {
        "Release ? · AOT"
    } else if aot {
        "Profile / Release ? · AOT"
    } else {
        "Dart ?"
    };
    out.cards.push(mode.into());
    for v in info.versions {
        out.add(&v.source, format!("{}  {}", v.component, v.version))
    }
    for hint in info.modes {
        out.add(
            "",
            format!(
                "Dart · {hint} · {}",
                if hint.contains("kernel") {
                    "kernel_blob.bin"
                } else {
                    "snapshot"
                }
            ),
        )
    }
    let total = info.sizes.values().sum::<u64>().max(1);
    let mut breakdown = BTreeMap::<&str, Vec<(u64, &String)>>::new();
    for (p, m) in &info.files.members {
        let group = if p.ends_with("/libflutter.so") {
            "engine"
        } else if p.ends_with("/libapp.so") || p.ends_with("_snapshot_data") {
            "snapshots"
        } else if p == "assets/flutter_assets/kernel_blob.bin" {
            "kernel"
        } else if p.starts_with("assets/flutter_assets/packages/") {
            "packages"
        } else {
            "assets"
        };
        breakdown.entry(group).or_default().push((m.bytes, p));
    }
    for (k, v) in info.sizes {
        let start = out.rows.len();
        out.shares.insert(out.rows.len(), v as f32 / total as f32);
        out.add(
            "",
            format!(
                "{k}   {}   ·   {:.1}%",
                size(v),
                v as f64 * 100. / total as f64
            ),
        );
        if let Some(group) = breakdown.get_mut(k.as_str()) {
            group.sort_unstable_by(|a, b| b.cmp(a));
            for (n, p) in group.iter().take(20) {
                out.add(
                    p,
                    format!("  ↳ {} · {}", size(*n), p.trim_start_matches(ROOT)),
                )
            }
            out.end_branch(start);
        }
    }
    if !info.snapshots.is_empty() {
        out.sections.push(("DartOverview", out.rows.len()))
    }
    for (p, items) in info.snapshots {
        for value in items {
            let title = value["symbol"].as_str().unwrap_or(&p);
            let arch = value["architecture"].as_str().unwrap_or("");
            let hash = value["hash"].as_str().unwrap_or("");
            let n = value["bytes"].as_u64().unwrap_or_default();
            out.add(
                &p,
                format!("{title}   {arch}   {}\n{p}   ·   {hash}", size(n)),
            )
        }
    }
    out.sections.push(("FlutterPackages", out.rows.len()));
    for (pkg, files) in packages {
        checked(stop)?;
        let spec = format!("{ROOT}packages/{pkg}/pubspec.yaml");
        if names.contains(&spec)
            && let Ok(data) = bytes(path, edits, &spec)
            && let Ok(y) = std::str::from_utf8(&data)
            && let Some(v) = y.lines().find_map(|s| s.strip_prefix("version:"))
        {
            out.add(&spec, format!("{pkg} · {}", v.trim()))
        }
        let start = out.rows.len();
        let prefix = format!("{ROOT}packages/{pkg}/");
        out.add(
            if files.is_empty() { "" } else { &prefix },
            format!(
                "{pkg}  ·  {} · {}",
                files.len(),
                size(
                    files
                        .iter()
                        .map(|p| edits.get(p).map_or_else(
                            || info.files.members.get(p).map_or(0, |f| f.bytes),
                            |v| v.len() as u64
                        ))
                        .sum()
                )
            ),
        );
        if let Some(note) = notes.get(&pkg) {
            out.add("", format!("   ├─ NOTICES · {note}"))
        }
        for p in files {
            out.add(&p, format!("  ↳ {}", p.trim_start_matches(ROOT)))
        }
        out.end_branch(start);
    }
    out.sections.push(("FlutterPlugins", out.rows.len()));
    registrations(&mut apk, names, stop, out)?;
    for (dex, items) in info.plugins {
        let start = out.rows.len();
        out.add("", format!("{dex} · {}", items.len()));
        for class in items {
            out.add(
                &dex,
                format!("Plugin?   {class}   ·   {dex} · class / interface"),
            )
        }
        out.end_branch(start);
    }
    for warning in info.warnings {
        out.add("", format!("⚠ {warning}"));
        out.partial = true
    }
    out.sections.push(("FlutterAssets", out.rows.len()));
    fonts(path, edits, names, out)?;
    let mut groups = BTreeMap::<&str, Vec<&str>>::new();
    for p in names
        .iter()
        .filter(|p| p.starts_with(ROOT) && !p.starts_with("assets/flutter_assets/packages/"))
    {
        let key = if group(2, p) {
            "PNG / SVG / WebP"
        } else if group(4, p) {
            "TTF / OTF"
        } else if group(3, p) {
            "Audio"
        } else if group(6, p) {
            "JSON / ARB"
        } else {
            "Flutter"
        };
        groups.entry(key).or_default().push(p);
    }
    for (key, items) in groups {
        out.add("", format!("{key}  ·  {}", items.len()));
        for p in items {
            out.add(
                p,
                format!(
                    "  ↳ {}{}",
                    if edits.contains_key(p) { "● " } else { "" },
                    p.trim_start_matches(ROOT)
                ),
            )
        }
    }
    Ok(())
}

// Flutter's notices group package names above a blank line and license body.
pub(super) fn licenses(path: &Path, names: &BTreeSet<String>) -> BTreeMap<String, String> {
    use std::io::Read;
    let mut found = BTreeMap::new();
    for p in [
        "assets/flutter_assets/NOTICES.Z",
        "assets/flutter_assets/NOTICES",
    ] {
        if !names.contains(p) {
            continue;
        }
        let Ok(data) = assets::read(path, p) else {
            continue;
        };
        let mut notices = String::new();
        let reader: Box<dyn Read> = if data.starts_with(&[31, 139]) {
            Box::new(flate2::read::GzDecoder::new(data.as_slice()))
        } else {
            Box::new(data.as_slice())
        };
        if reader.take(8 << 20).read_to_string(&mut notices).is_err() {
            continue;
        }
        for entry in notices
            .split(&format!("\n{}\n", "-".repeat(80)))
            .skip(1)
            .take(4096)
        {
            let Some((names, text)) = entry.split_once("\n\n") else {
                continue;
            };
            let license = if text.contains("Permission is hereby granted, free of charge") {
                "MIT?"
            } else if text.contains("Apache License") && text.contains("Version 2.0") {
                "Apache-2.0?"
            } else if text.contains("Redistribution and use in source and binary forms") {
                "BSD?"
            } else {
                "NOTICES"
            };
            let note = short(text.lines().next().unwrap_or(""), 85);
            for name in names.lines().take(200) {
                if found.len() >= 4096 {
                    return found;
                }
                if name.len() <= 128 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    found.insert(name.into(), format!("{license} · {note}"));
                }
            }
        }
    }
    found
}
pub(super) fn fonts(
    path: &Path,
    edits: &Changes,
    names: &BTreeSet<String>,
    out: &mut Report,
) -> R<()> {
    let key = "assets/flutter_assets/FontManifest.json";
    if !names.contains(key) {
        return Ok(());
    }
    let data = bytes(path, edits, key)?;
    if data.len() > 4 << 20 {
        out.partial = true;
        return Ok(());
    }
    let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(&data) else {
        out.partial = true;
        return Ok(());
    };
    out.add(key, "FontManifest.json");
    for item in items {
        let family = item["family"].as_str().unwrap_or("?");
        out.add(key, format!("  ├─ {family}"));
        for font in item["fonts"].as_array().into_iter().flatten() {
            let Some(asset) = font["asset"].as_str() else {
                continue;
            };
            let p = format!("{ROOT}{asset}");
            let weight = font["weight"].as_u64().unwrap_or(400);
            let style = font["style"].as_str().unwrap_or("normal");
            let ok = names.contains(&p);
            out.add(
                if ok { &p } else { "" },
                format!(
                    "  │   └─ {} {weight} {style}   {asset}",
                    if ok { "" } else { "⚠" }
                ),
            )
        }
    }
    Ok(())
}
fn revisions(path: &Path, names: &BTreeSet<String>, out: &mut Report) -> R<()> {
    // Engine metadata can also be packaged in a Flutter SDK version JSON.
    let mut candidates = BTreeMap::<&str, Vec<&str>>::new();
    for line in include_str!("flutter-engines.txt").lines() {
        if let Some((hash, version)) = line.split_once(' ') {
            candidates.entry(hash).or_default().push(version)
        }
    }
    for k in names
        .iter()
        .filter(|k| k.ends_with("/flutter.version.json") || k.ends_with("/flutter_version.json"))
        .take(8)
    {
        let data = assets::read(path, k)?;
        let Ok(obj) = serde_json::from_slice::<serde_json::Value>(&data) else {
            continue;
        };
        if let Some(id) = obj["engineRevision"].as_str() {
            out.add(k, format!("engineRevision · {id}"));
            if let Some(tags) = candidates.get(id) {
                out.add(k, format!("Flutter SDK ? · {}", tags.join(" / ")))
            }
        }
        if let Some(v) = obj["frameworkVersion"].as_str() {
            out.add(k, format!("Flutter · {v} · {k}"))
        }
    }
    Ok(())
}

pub(super) fn registrations(
    apk: &mut pulse_inspect::PulseInspect,
    names: &BTreeSet<String>,
    stop: &Control,
    out: &mut Report,
) -> R<()> {
    // Release builds may rename every plugin class, but Flutter's generated
    // registration diagnostics can still carry the original package name.
    let registration = regex::bytes::Regex::new(
        r"Error registering plugin ([a-zA-Z0-9_]{1,150}), ([a-zA-Z0-9_.$]{1,300})",
    )
    .map_err(err)?;
    for dex in names
        .iter()
        .filter(|p| p.starts_with("classes") && p.ends_with(".dex") && !p.contains('/'))
    {
        checked(stop)?;
        let Ok(data) = apk.read(dex) else {
            out.partial = true;
            continue;
        };
        let mut seen = BTreeSet::new();
        for cap in registration.captures_iter(&data).take(2048) {
            let plugin = String::from_utf8_lossy(&cap[1]);
            let class = String::from_utf8_lossy(&cap[2]);
            if seen.insert(plugin.to_string()) {
                out.add(
                    dex,
                    format!("Plugin   {plugin}   ·   {class} · {dex} · ✓ registration string"),
                );
            }
        }
    }
    Ok(())
}

impl Report {
    fn end_branch(&mut self, start: usize) {
        if self.rows.len() > start + 1 {
            self.branches.insert(start, self.rows.len());
        }
    }
    pub(super) fn visible(
        &self,
        start: usize,
        len: usize,
        expanded: &BTreeSet<usize>,
    ) -> Vec<usize> {
        let mut result = vec![];
        let mut i = start;
        while i < start + len {
            result.push(i - start);
            i = match self.branches.get(&i) {
                Some(&end) if !expanded.contains(&i) => end,
                _ => i + 1,
            };
        }
        result
    }
}
pub(super) fn asset_tree(
    entries: BTreeMap<String, BTreeSet<String>>,
    names: &BTreeSet<String>,
    stop: &Control,
    progress: &AtomicU64,
    out: &mut Report,
) -> R<()> {
    out.add("", "AssetManifest");
    let mut missing = BTreeSet::new();
    let mut dirs: Vec<(String, usize)> = vec![];
    for (key, links) in entries {
        checked(stop)?;
        progress.fetch_add(1, Ordering::Relaxed);
        if out.rows.len() >= 10000 {
            out.partial = true;
            break;
        }
        let name = key.trim_start_matches(ROOT);
        let mut prefix = String::new();
        let mut parts = name.split_terminator('/').peekable();
        let mut depth = 0;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() || depth >= 24 || key.starts_with("Font: ") {
                break;
            }
            prefix.push_str(part);
            prefix.push('/');
            if dirs.get(depth).is_none_or(|(p, _)| p != &prefix) {
                for (_, i) in dirs.drain(depth..) {
                    out.end_branch(i);
                }
                dirs.push((prefix.clone(), out.rows.len()));
                out.add("", format!("{}{part}/", "  ".repeat(depth)));
            }
            depth += 1;
        }
        for (_, i) in dirs.drain(depth..) {
            out.end_branch(i);
        }
        let start = out.rows.len();
        let exists = names.contains(&key);
        let missing_key = !exists && links.is_empty() && key.starts_with(ROOT);
        if missing_key {
            missing.insert(key.clone());
        }
        out.add(
            if exists { &key } else { "" },
            format!(
                "{}{}{}",
                "  ".repeat(depth),
                if missing_key { "⚠ " } else { "" },
                name.trim_start_matches(&prefix)
            ),
        );
        if exists {
            out.uses
                .entry(key.clone())
                .or_default()
                .push(if names.contains(BIN) { BIN } else { JSON }.into());
        }
        for link in links {
            if out.rows.len() >= 10000 {
                out.partial = true;
                break;
            }
            let ok = names.contains(&link);
            if !ok {
                missing.insert(link.clone());
            }
            out.uses.entry(link.clone()).or_default().push(key.clone());
            out.add(
                if ok { &link } else { "" },
                format!(
                    "{}{} {}",
                    "  ".repeat(depth + 1),
                    if ok { "↳" } else { "⚠" },
                    link.trim_start_matches(ROOT)
                ),
            );
        }
        out.end_branch(start);
    }
    for (_, i) in dirs {
        out.end_branch(i)
    }
    out.rows[0].1 = format!("AssetManifest   ·   ⚠ {}", missing.len());
    Ok(())
}
