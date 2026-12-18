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
    out.sections.push(("ResourceInfo", 0));
    for v in info.versions {
        out.add(&v.source, format!("{}  {}", v.component, v.version))
    }
    for hint in info.modes {
        out.add("", format!("Dart · {hint}"))
    }
    let total = info.sizes.values().sum::<u64>().max(1);
    for (k, v) in info.sizes {
        out.shares.insert(out.rows.len(), v as f32 / total as f32);
        out.add(
            "",
            format!(
                "{k}   {}   ·   {:.1}%",
                size(v),
                v as f64 * 100. / total as f64
            ),
        )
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
    for (pkg, files) in info.packages {
        out.add("", format!("📦 {pkg}  ·  {}", files.len()));
        for p in files {
            out.add(&p, format!("  ↳ {}", p.trim_start_matches(ROOT)))
        }
    }
    out.sections.push(("FlutterPlugins", out.rows.len()));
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
                out.add(dex, format!("Plugin   {plugin}   ·   {class}"));
            }
        }
    }
    for (dex, items) in info.plugins {
        for class in items {
            out.add(&dex, format!("Plugin?   {class}   ·   {dex}"))
        }
    }
    for warning in info.warnings {
        out.add("", format!("⚠ {warning}"));
        out.partial = true
    }
    out.sections.push(("FlutterAssets", out.rows.len()));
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
