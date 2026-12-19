//! Lazy APK-level reports for desktop clients.
#[cfg(feature = "flutter")]
use crate::InspectError;
use crate::{Index, InspectResult, PulseInspect, SCHEMA, Summary, VersionInfo};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
/// Selected framework footprint. Counts are expanded bytes across all ABIs.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct Framework {
    /// Confirmed versions with their evidence paths.
    pub versions: Vec<VersionInfo>,
    /// Expanded size grouped by payload purpose.
    pub sizes: BTreeMap<String, u64>,
    /// Quick comparison via ZIP CRC and size. Use index() for SHA-256 of decoded members.
    pub files: Index,
    /// Flutter package asset paths by package name.
    pub packages: BTreeMap<String, Vec<String>>,
    /// Plugin class candidates grouped by DEX member.
    pub plugins: BTreeMap<String, BTreeSet<String>>,
    /// Snapshot headers by path.
    pub snapshots: BTreeMap<String, Vec<serde_json::Value>>,
    /// Build hints, potentially different across architectures.
    pub modes: BTreeSet<String>,
    /// Readers that did not complete.
    pub warnings: Vec<String>,
}
impl Framework {
    fn new() -> Self {
        Self {
            files: Index {
                schema: SCHEMA,
                parser: "zip-crc32".into(),
                members: BTreeMap::new(),
                reused: 0,
            },
            versions: vec![],
            sizes: BTreeMap::new(),
            packages: BTreeMap::new(),
            plugins: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            modes: BTreeSet::new(),
            warnings: vec![],
        }
    }
    fn add(&mut self, p: &str, n: u64, crc: u32, group: &str) {
        *self.sizes.entry(group.into()).or_default() += n;
        self.files.members.insert(
            p.into(),
            Summary {
                bytes: n,
                digest: format!("crc32-{crc:08x}-{n}"),
                kinds: BTreeMap::new(),
            },
        );
    }
}
impl PulseInspect {
    /// Inventory Unity files and read version headers, without loading whole asset bundles.
    #[cfg(feature = "unity")]
    pub fn unity(&mut self) -> InspectResult<Framework> {
        let mut r = Framework::new();
        for i in 0..self.directory_len() {
            let (p, n, crc) = self.member_info(i)?;
            let group = if p.ends_with("/libunity.so") {
                "engine"
            } else if p.ends_with("/libil2cpp.so") {
                "il2cpp"
            } else if p.starts_with("assets/bin/Data/") && p.ends_with(".dll") {
                "assemblies"
            } else if p.ends_with("/global-metadata.dat") {
                "metadata"
            } else if p.starts_with("assets/bin/Data/")
                || p.ends_with(".bundle")
                || p.ends_with(".unity3d")
            {
                "assets"
            } else {
                continue;
            };
            r.add(&p, n, crc, group);
            if group == "assets" && n >= 20 {
                let b = self.prefix(i)?;
                if let Some(version) = crate::version::unity(&b, b.starts_with(b"UnityFS")) {
                    r.versions.push(VersionInfo {
                        component: "Unity".into(),
                        source: p,
                        version,
                    })
                }
            }
        }
        Ok(r)
    }
    /// Group Flutter assets, engine version evidence, and VM snapshots. DEX scanning is opt-in.
    #[cfg(feature = "flutter")]
    pub fn flutter(&mut self, plugins: bool) -> InspectResult<Framework> {
        let mut r = Framework::new();
        for i in 0..self.directory_len() {
            let (p, n, crc) = self.member_info(i)?;
            if plugins && p.starts_with("classes") && p.ends_with(".dex") && !p.contains('/') {
                let b = self.read(&p)?;
                if let Ok((dex, _)) =
                    apkscope::Dex::parse_with(&b, &apkscope::Limits::NONE.with_string_bytes(4096))
                {
                    for c in dex.classes() {
                        if let Ok(d) = c.descriptor()
                            && (d.raw().ends_with(b"Plugin;") || c.interfaces().is_ok_and(|list|list.iter().take(128).any(|id|dex.type_descriptor(id).is_ok_and(|name|name.raw()==b"Lio/flutter/embedding/engine/plugins/FlutterPlugin;"))))
                        {
                            let set = r.plugins.entry(p.clone()).or_default();
                            if set.len() >= 4096 {
                                return Err(InspectError::Limit);
                            }
                            set.insert(String::from_utf8_lossy(d.raw()).into_owned());
                        }
                    }
                } else {
                    r.warnings.push(p)
                }
                continue;
            }
            let group = if p.ends_with("/libflutter.so") {
                "engine"
            } else if p.ends_with("/libapp.so") || p.ends_with("_snapshot_data") {
                "snapshots"
            } else if p == "assets/flutter_assets/kernel_blob.bin" {
                r.modes.insert("debug (kernel)".into());
                "kernel"
            } else if let Some((package, _)) = p
                .strip_prefix("assets/flutter_assets/packages/")
                .and_then(|s| s.split_once('/'))
            {
                r.packages
                    .entry(package.into())
                    .or_default()
                    .push(p.clone());
                "packages"
            } else if p.starts_with("assets/flutter_assets/") {
                "assets"
            } else {
                continue;
            };
            r.add(&p, n, crc, group);
            if group == "engine" {
                crate::version::flutter(&self.read(&p)?, &p, &mut r.versions)
            }
            if group == "snapshots" {
                match self.document(&p) {
                    Ok(d) => {
                        r.warnings.extend(d.diagnostics.iter().cloned());
                        for row in d.items.iter().filter(|i| i.kind == "dart_snapshot") {
                            if let Some(mode) = row.fields["mode"].as_str()
                                && mode != "unknown"
                            {
                                r.modes.insert(mode.into());
                            }
                            r.snapshots
                                .entry(p.clone())
                                .or_default()
                                .push(row.fields.clone());
                        }
                    }
                    Err(InspectError::Invalid(reason)) => r.warnings.push(format!("{p}: {reason}")),
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(r)
    }
    /// Compare translated keys in two flat ARB/JSON resources. Metadata is excluded.
    #[cfg(feature = "flutter")]
    pub fn localization_diff(&mut self, base: &str, locale: &str) -> InspectResult<crate::Delta> {
        let mut strings = |p: &str| -> InspectResult<BTreeMap<String, String>> {
            let b = self.read(p)?;
            if b.len() > 8 << 20 {
                return Err(InspectError::Limit);
            }
            let map: BTreeMap<String, serde_json::Value> =
                serde_json::from_slice(&b).map_err(|e| InspectError::Invalid(e.to_string()))?;
            Ok(map
                .into_iter()
                .filter(|(k, _)| !k.starts_with('@'))
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_owned())))
                .collect())
        };
        let a = strings(base)?;
        let b = strings(locale)?;
        Ok(crate::Delta {
            removed: a.keys().filter(|k| !b.contains_key(*k)).cloned().collect(),
            added: b.keys().filter(|k| !a.contains_key(*k)).cloned().collect(),
            changed: a
                .keys()
                .filter(|k| b.get(*k).is_some_and(|v| v != &a[*k]))
                .cloned()
                .collect(),
            bytes: b.values().map(|v| v.len() as i128).sum::<i128>()
                - a.values().map(|v| v.len() as i128).sum::<i128>(),
        })
    }
}
/// Read Rive major, minor, file identifier and property keys.
#[cfg(feature = "flutter")]
pub fn rive_header(b: &[u8]) -> InspectResult<(u32, u32, u32, Vec<u32>)> {
    let bad = || InspectError::Invalid("invalid Rive header".into());
    let mut bytes = b.strip_prefix(b"RIVE").ok_or_else(bad)?.iter();
    let mut uint = || {
        let mut n = 0u32;
        for i in 0..5 {
            let v = *bytes.next().ok_or_else(bad)?;
            if i == 4 && v > 15 {
                return Err(bad());
            }
            n |= u32::from(v & 127) << (7 * i);
            if v < 128 {
                return Ok(n);
            }
        }
        Err(bad())
    };
    let head = (uint()?, uint()?, uint()?);
    let mut keys = vec![];
    loop {
        let k = uint()?;
        if k == 0 {
            break;
        }
        if keys.len() >= 4096 {
            return Err(InspectError::Limit);
        }
        keys.push(k)
    }
    Ok((head.0, head.1, head.2, keys))
}
/// Render a self-contained Lottie frame to RGBA8 with no external resource resolver.
#[cfg(feature = "lottie")]
pub fn lottie_frame(json: &str, frame: f32) -> InspectResult<rasterlottie::RasterFrame> {
    use rasterlottie::{Animation, RenderConfig, Renderer};
    if json.len() > 2 << 20 || !frame.is_finite() {
        return Err(InspectError::Limit);
    }
    let a = Animation::from_json_str(json).map_err(|e| InspectError::Invalid(e.to_string()))?;
    if !(1..=2048).contains(&a.width)
        || !(1..=2048).contains(&a.height)
        || a.layers.len() > 512
        || !a.assets.is_empty()
    {
        return Err(InspectError::Limit);
    }
    Renderer::default()
        .render_frame(&a, frame, RenderConfig::default())
        .map_err(|e| InspectError::Invalid(e.to_string()))
}
impl Framework {
    /// Group version, plugin and file changes from two builds of the same framework.
    pub fn compare(&self, next: &Self) -> serde_json::Value {
        let removed = self
            .versions
            .iter()
            .filter(|v| !next.versions.contains(v))
            .collect::<Vec<_>>();
        let added = next
            .versions
            .iter()
            .filter(|v| !self.versions.contains(v))
            .collect::<Vec<_>>();
        let old = self.plugins.values().flatten().collect::<BTreeSet<_>>();
        let new = next.plugins.values().flatten().collect::<BTreeSet<_>>();
        serde_json::json!({"files":self.files.diff(&next.files),"versions_added":added,"versions_removed":removed,"plugins_added":new.difference(&old).collect::<Vec<_>>(),"plugins_removed":old.difference(&new).collect::<Vec<_>>()})
    }
}
#[cfg(feature = "flutter")]
impl PulseInspect {
    /// Find packaged asset links in binary, font and JSON manifests or JSON declarations.
    pub fn asset_references(&mut self, path: &str) -> InspectResult<BTreeSet<String>> {
        if path.ends_with("AssetManifest.bin")
            || path.ends_with("AssetManifest.json")
            || path.ends_with("FontManifest.json")
        {
            let d = self.document(path)?;
            return Ok(d
                .items
                .iter()
                .flat_map(|r| r.links.iter())
                .filter(|p| self.entries().binary_search_by(|e| e.path.cmp(p)).is_ok())
                .cloned()
                .collect());
        }
        let b = self.read(path)?;
        if b.len() > 8 << 20 {
            return Err(InspectError::Limit);
        }
        let v: serde_json::Value =
            serde_json::from_slice(&b).map_err(|e| InspectError::Invalid(e.to_string()))?;
        let mut pending = vec![&v];
        let mut refs = BTreeSet::new();
        let mut resolve = |s: &str| {
            let key = format!("assets/flutter_assets/{s}");
            if self
                .entries()
                .binary_search_by(|e| e.path.cmp(&key))
                .is_ok()
            {
                refs.insert(key);
            }
        };
        while let Some(value) = pending.pop() {
            match value {
                serde_json::Value::String(s) => resolve(s),
                serde_json::Value::Array(a) => pending.extend(a),
                serde_json::Value::Object(o) => {
                    for (k, v) in o {
                        resolve(k);
                        pending.push(v)
                    }
                }
                _ => {}
            }
        }
        Ok(refs)
    }
}

#[cfg(feature = "flutter")]
impl PulseInspect {
    /// Parse all debug Kernel components in a selected archive member.
    pub fn dart_components(&mut self, path: &str) -> InspectResult<Vec<crate::kernel::Component>> {
        self.config.emit(crate::Stage::Parsing)?;
        let parts = crate::kernel::Kernel::components(&self.read(path)?)?;
        self.config.emit(crate::Stage::Ready)?;
        Ok(parts)
    }
    /// Read string leaves in a JSON or ARB resource, with escaped JSON Pointer keys.
    /// ARB metadata is omitted. This does not infer strings from compiled code.
    pub fn translations(&mut self, path: &str) -> InspectResult<BTreeMap<String, String>> {
        let json = self.resource_json(path)?;
        let mut out = BTreeMap::new();
        let mut todo = vec![(String::new(), &json)];
        let mut used = 0usize;
        while let Some((prefix, v)) = todo.pop() {
            if out.len() > 65536 || todo.len() > 65536 || used > 16 << 20 {
                return Err(InspectError::Limit);
            }
            match v {
                serde_json::Value::String(s) => {
                    out.insert(prefix, s.clone());
                }
                serde_json::Value::Object(map) => {
                    for (key, value) in map {
                        if key.starts_with('@') && path.ends_with(".arb") {
                            continue;
                        }
                        used = used.saturating_add(prefix.len() + key.len() + 1);
                        if used > 16 << 20 || todo.len() >= 65536 {
                            return Err(InspectError::Limit);
                        }
                        todo.push((
                            format!("{prefix}/{}", key.replace('~', "~0").replace('/', "~1")),
                            value,
                        ))
                    }
                }
                _ => (),
            }
        }
        Ok(out)
    }
    fn resource_json(&mut self, path: &str) -> InspectResult<serde_json::Value> {
        if self
            .entries()
            .iter()
            .any(|e| e.path == path && e.unpacked > 8 << 20)
        {
            return Err(InspectError::Limit);
        }
        serde_json::from_slice(&self.read(path)?).map_err(|e| InspectError::Invalid(e.to_string()))
    }
    /// Explicit route names in a JSON routes object or a list of strings and named objects.
    pub fn declared_routes(&mut self, path: &str) -> InspectResult<BTreeSet<String>> {
        let json = self.resource_json(path)?;
        let mut names = BTreeSet::new();
        match &json["routes"] {
            serde_json::Value::Array(routes) => {
                for route in routes {
                    if let Some(name) = route.as_str().or_else(|| route["name"].as_str()) {
                        names.insert(name.to_owned());
                    }
                }
            }
            serde_json::Value::Object(map) => names.extend(map.keys().cloned()),
            _ => return Err(InspectError::Invalid("no route table".into())),
        }
        Ok(names)
    }
}
