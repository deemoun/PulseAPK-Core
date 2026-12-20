//! Index Android IDs once per snapshot. No archive member becomes a host path.
use super::{assets, reader::Detail, short, size};
use pulse_dex::resources::{EntryValue, ResourceTable, Value};
use pulse_inspect::deep::Control;
use pulse_platform::project::repack::Changes;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub type Cache = Arc<OnceLock<Result<Catalog>>>;
#[derive(Debug, Default)]
pub struct Catalog {
    pub names: BTreeMap<u32, String>,
    pub paths: BTreeMap<String, Vec<u32>>,
    pub files: BTreeMap<u32, Vec<String>>,
    pub literals: BTreeMap<String, String>,
    by_name: BTreeMap<String, u32>,
}
pub fn catalog<'a>(cache: &'a Cache, path: &Path, changes: &Changes) -> Result<&'a Catalog> {
    cache
        .get_or_init(|| {
            if let Some(table) = changes.get(assets::TABLE) {
                Catalog::parse(table)
            } else {
                Catalog::parse(&assets::read(path, assets::TABLE)?)
            }
        })
        .as_ref()
        .map_err(Clone::clone)
}
impl Catalog {
    pub fn parse(b: &[u8]) -> Result<Self> {
        let mut index = Self::default();
        let t = ResourceTable::parse(b).map_err(err)?;
        for r in t.resources() {
            let id = r.id().0;
            let name = format!("@{}/{}", r.type_name(), r.name());
            index.names.insert(id, name.clone());
            index.by_name.insert(name.clone(), id);
            for (cfg, value) in r.values() {
                if let EntryValue::Simple(v) = value {
                    if let Value::String(p) = &v
                        && p.starts_with("res/")
                        && r.type_name() != "string"
                    {
                        index.paths.entry(p.clone()).or_default().push(id);
                        index.files.entry(id).or_default().push(p.clone());
                    }
                    if cfg.is_default() {
                        let literal = match v {
                            Value::Color(c) => format!("#{:08X}", c.argb),
                            Value::String(s) => s,
                            _ => continue,
                        };
                        index.literals.insert(name.clone(), literal);
                    }
                }
            }
        }
        Ok(index)
    }
    pub fn resolve(&self, q: &str) -> Option<u32> {
        let q = q.trim().trim_start_matches('@');
        if q.contains('/') {
            return self.by_name.get(&format!("@{q}")).copied();
        }
        let raw = q.trim_start_matches("0x").trim_start_matches("0X");
        u32::from_str_radix(raw, 16)
            .ok()
            .filter(|n| self.names.contains_key(n))
            .or_else(|| q.parse().ok().filter(|n| self.names.contains_key(n)))
    }
    pub fn literal<'a>(&'a self, v: &'a str) -> &'a str {
        self.resolve(v)
            .and_then(|id| self.names.get(&id))
            .and_then(|k| self.literals.get(k))
            .map_or(v, String::as_str)
    }
}
#[derive(Debug, Clone)]
pub enum Mode {
    Resolve(String),
    References(String),
    Sizes,
    Diff(PathBuf),
    Build(
        Option<PathBuf>,
        Option<super::explorer::ResourceInputs>,
        pulse_core::DexMode,
    ),
    Validate,
}
#[derive(Debug, Default)]
pub struct Report {
    pub rows: Vec<(String, String, u64)>,
    pub heading: String,
    pub lines: BTreeMap<usize, usize>,
    pub records: BTreeMap<usize, pulse_inspect::desktop::Key>,
    pub kind: usize,
    pub smali: Option<String>,
    pub hits: BTreeMap<usize, (usize, usize)>,
    pub partial: bool,
}
impl Report {
    fn add(&mut self, p: &str, title: String, n: u64) {
        if self.rows.len() < 20000 {
            self.rows.push((p.into(), title, n))
        } else {
            self.partial = true
        }
    }
}
type Zip = zip::ZipArchive<File>;
type Meta = BTreeMap<String, (u64, u64, u32)>;
fn metadata(z: &mut Zip) -> Result<Meta> {
    let mut map = Meta::new();
    for i in 0..z.len() {
        let e = z.by_index_raw(i).map_err(err)?;
        let path = e.name().map_err(err)?.into_owned();
        if !e.is_dir()
            && map
                .insert(path, (e.size(), e.compressed_size(), e.crc32()))
                .is_some()
        {
            return Err("Duplicate APK member".into());
        }
    }
    Ok(map)
}
fn values(zip: &mut Zip) -> Result<BTreeMap<(bool, String, String), String>> {
    let raw = assets::bounded(zip.by_name(assets::TABLE).map_err(err)?)?;
    Ok(assets::cells(&raw)?
        .into_iter()
        .map(|c| ((c.color, c.name, c.qualifier), c.text))
        .collect())
}
fn resource(p: &str) -> bool {
    p.starts_with("res/")
        || p.starts_with("assets/")
        || matches!(p, "AndroidManifest.xml" | "resources.arsc")
}
pub fn check_links(xml: &str, index: &Catalog) -> BTreeSet<String> {
    let mut missing = BTreeSet::new();
    if let Ok(doc) = roxmltree::Document::parse(xml) {
        for a in doc.descendants().flat_map(|n| n.attributes()) {
            let v = a.value();
            if v.starts_with("@0x7f") && index.resolve(v).is_none() {
                missing.insert(v.into());
            }
        }
    }
    missing
}
pub(crate) fn diagnostics(path: &Path, edits: &Changes) -> Result<Vec<(String, String)>> {
    let mut issues = Vec::new();
    let cache = Cache::default();
    let fonts = "assets/flutter_assets/FontManifest.json";
    let manifest = "assets/flutter_assets/AssetManifest.json";
    if edits.contains_key(fonts) || edits.contains_key(manifest) {
        let mut z = Zip::new(File::open(path).map_err(err)?).map_err(err)?;
        let names = metadata(&mut z)?.into_keys().collect::<BTreeSet<_>>();
        for key in [manifest, fonts]
            .into_iter()
            .filter(|k| edits.contains_key(*k))
        {
            let scope = BTreeSet::from([key.to_owned()]);
            match super::work::manifest(path, edits, &scope, &Control::default()) {
                Ok(map) => {
                    for (name, paths) in map {
                        for missing in paths.iter().filter(|p| !names.contains(*p)) {
                            issues.push((key.to_owned(), format!("{name} → {missing}")));
                            if issues.len() >= 2000 {
                                return Ok(issues);
                            }
                        }
                    }
                }
                Err(e) => issues.push((key.to_owned(), e)),
            }
        }
    }
    for (p, data) in edits {
        if issues.len() >= 2000 {
            break;
        }
        if p.ends_with(".xml") || p.ends_with(".svg") {
            let xml = match assets::decode(data) {
                Ok(x) => x,
                Err(e) => {
                    issues.push((p.clone(), e));
                    continue;
                }
            };
            if let Err(e) = roxmltree::Document::parse(&xml) {
                issues.push((p.clone(), e.to_string()));
            } else if xml.contains("@0x7f") {
                match catalog(&cache, path, edits) {
                    Ok(index) => {
                        for missing in check_links(&xml, index)
                            .into_iter()
                            .take(2000 - issues.len())
                        {
                            issues.push((p.clone(), format!("→ {missing}")))
                        }
                    }
                    Err(e) => issues.push((p.clone(), e)),
                }
            }
        } else if super::group(6, p)
            && let Err(e) = serde_json::from_slice::<serde::de::IgnoredAny>(data)
        {
            issues.push((p.clone(), e.to_string()));
        }
    }
    Ok(issues)
}
pub fn validate_edits(path: &Path, edits: &Changes) -> Result<()> {
    let issues = diagnostics(path, edits)?;
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues
            .into_iter()
            .map(|(p, v)| format!("{p} · {v}"))
            .collect::<Vec<_>>()
            .join("\n"))
    }
}
pub fn run(
    path: &Path,
    mode: Mode,
    changes: &Changes,
    cache: &Cache,
    stop: &Control,
) -> Result<Detail> {
    let mut z = Zip::new(File::open(path).map_err(err)?).map_err(err)?;
    let files = metadata(&mut z)?;
    let mut report = Report {
        kind: match mode {
            Mode::Resolve(_) => 1,
            Mode::References(_) => 2,
            Mode::Sizes => 4,
            Mode::Diff(_) => 5,
            Mode::Build(..) => 6,
            Mode::Validate => 7,
        },
        ..Default::default()
    };
    let cancel = || {
        if stop.running() {
            Ok(())
        } else {
            Err("Cancelled".to_owned())
        }
    };
    match mode {
        Mode::Sizes => {
            let mut sums: BTreeMap<String, u64> = BTreeMap::new();
            for (p, (_, b, _)) in &files {
                let k = p
                    .split_once('/')
                    .map(|v| v.0)
                    .unwrap_or(if p.ends_with(".dex") { "DEX" } else { "APK" });
                *sums.entry(k.into()).or_default() += b
            }
            let sum = sums.values().sum::<u64>();
            report.heading = format!("Σ {}", size(sum));
            for (k, v) in sums {
                report.add(
                    "",
                    format!(
                        "{k}   {}   {:.1}%",
                        size(v),
                        100. * v as f64 / sum.max(1) as f64
                    ),
                    v,
                )
            }
            report.rows.sort_by_key(|v| std::cmp::Reverse(v.2));
            let mut entries = files.iter().collect::<Vec<_>>();
            entries.sort_by_key(|(_, v)| std::cmp::Reverse(v.1));
            for (p, (_, packed, _)) in entries {
                report.add(p, format!("{}   {}", size(*packed), short(p, 70)), *packed)
            }
        }
        Mode::Diff(other) => {
            let mut right = Zip::new(File::open(&other).map_err(err)?).map_err(err)?;
            let after = metadata(&mut right)?;
            report.heading = format!(
                "APK → {}",
                other.file_name().unwrap_or_default().to_string_lossy()
            );
            for p in files.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
                cancel()?;
                if !resource(p) {
                    continue;
                }
                let (sign, n) = match (files.get(p), after.get(p)) {
                    (Some((a, _, c)), Some((b, _, d))) if (a, c) != (b, d) => ("Δ", *b),
                    (None, Some((b, ..))) => ("+", *b),
                    (Some((a, ..)), None) => ("−", *a),
                    _ => continue,
                };
                report.add(
                    if sign == "+" { "" } else { p },
                    format!("{sign}   {}   {}", short(p, 70), size(n)),
                    0,
                );
                if p == assets::TABLE && sign == "Δ" {
                    if let (Ok(old), Ok(new)) = (values(&mut z), values(&mut right)) {
                        for k in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
                            cancel()?;
                            let (a, b) = (old.get(k), new.get(k));
                            if a == b {
                                continue;
                            }
                            let kind = if k.0 { "color" } else { "string" };
                            let show =
                                |v: Option<&String>| v.map_or_else(|| "—".into(), |s| short(s, 56));
                            report.add(
                                p,
                                format!(
                                    "@{kind}/{} [{}]   {} → {}",
                                    short(&k.1, 52),
                                    short(&k.2, 20),
                                    show(a),
                                    show(b)
                                ),
                                0,
                            )
                        }
                    } else {
                        report.partial = true
                    }
                }
            }
        }
        Mode::Build(session, smali, dex_mode) => {
            let smali = if smali.is_some() {
                smali
            } else if let Some(root) = session {
                let digest = pulse_platform::project::repack::fingerprint(path).map_err(err)?;
                super::explorer::saved_resource_inputs(path, &root, &digest)?
            } else {
                None
            };
            let mut changes = changes.clone();
            if let Some((idx, edits)) = smali
                && !edits.is_empty()
            {
                if !idx.matches_apk(path).map_err(err)? {
                    return Err("APK changed".into());
                }
                for id in edits.keys() {
                    if let Some(c) = idx.classes.get(*id) {
                        report.add("", format!("Smali · {}", c.name), 0)
                    }
                }
                changes.extend(idx.replacements_with_mode(&edits, dex_mode).map_err(err)?)
            }
            let issues = diagnostics(path, &changes)?;
            for (p, msg) in issues {
                report.add(&p, format!("⚠ {p} · {msg}"), 0);
            }

            let original = std::fs::metadata(path).map_err(err)?.len();
            let mut total = original;
            for (p, b) in &changes {
                cancel()?;
                let (_, old, _) = files.get(p).ok_or_else(|| p.clone())?;
                let new = if z.by_name(p).map_err(err)?.compression()
                    == zip::CompressionMethod::Deflated
                {
                    let mut encoder =
                        flate2::write::DeflateEncoder::new(std::io::sink(), Default::default());
                    encoder.write_all(b).map_err(err)?;
                    encoder.try_finish().map_err(err)?;
                    encoder.total_out()
                } else {
                    b.len() as u64
                };
                total = total.saturating_sub(*old).saturating_add(new);
                report.add(
                    p,
                    format!("{}   {} → {}", short(p, 64), size(*old), size(new)),
                    new,
                )
            }
            report.heading = format!(
                "APK   {} → ≈ {}   ({:+} B)",
                size(original),
                size(total),
                i128::from(total) - i128::from(original)
            )
        }
        Mode::Resolve(q) => {
            let t = catalog(cache, path, changes)?;
            let query = q.to_lowercase();
            let exact = t.resolve(&q);
            for (&id, name) in &t.names {
                if Some(id) == exact
                    || name.to_lowercase().contains(&query)
                    || format!("0x{id:08x}").contains(&query)
                {
                    let label = format!("0x{id:08x}   {name}");
                    if let Some(paths) = t.files.get(&id) {
                        for p in paths {
                            report.add(p, format!("{label}   {}", short(p, 50)), 0)
                        }
                    } else {
                        report.add(assets::TABLE, label, 0)
                    }
                }
            }
            if let Some(id) = exact {
                report.smali = Some(format!("0x{id:08x}"))
            }
        }
        Mode::Validate | Mode::References(_) => {
            let t = catalog(cache, path, changes);
            let mut needles = vec![];
            let validate = matches!(mode, Mode::Validate);
            if let Mode::References(q) = mode {
                if q.is_empty() {
                    return Err("Enter a resource ID, name or path".into());
                }
                let id = t
                    .as_ref()
                    .ok()
                    .and_then(|c| c.resolve(&q).or_else(|| c.paths.get(&q)?.first().copied()));
                if let (Some(id), Ok(t)) = (id, &t) {
                    needles.push(format!("@0x{id:08x}"));
                    needles.push(t.names[&id].clone());
                    report.smali = Some(format!("0x{id:08x}"))
                } else {
                    // Flutter manifests store paths relative to the asset bundle root.
                    if let Some(relative) = q
                        .strip_prefix("assets/flutter_assets/")
                        .or_else(|| q.strip_prefix("flutter_assets/"))
                        .filter(|s| !s.is_empty())
                    {
                        needles.push(relative.to_string());
                        let target = format!("assets/flutter_assets/{relative}");
                        let bin = "assets/flutter_assets/AssetManifest.bin";
                        if files.contains_key(bin) {
                            cancel()?;
                            let doc = pulse_inspect::PulseInspect::builder()
                                .memory_limit_mb(192)
                                .cancellation(stop.clone())
                                .open(path)
                                .and_then(|mut apk| apk.document(bin));
                            if let Ok(doc) = doc {
                                for (id, row) in doc
                                    .items
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, r)| r.links.contains(&target))
                                {
                                    if report.rows.len() >= 20000 {
                                        report.partial = true;
                                        break;
                                    }
                                    report.records.insert(
                                        report.rows.len(),
                                        pulse_inspect::desktop::Key::Record {
                                            path: bin.into(),
                                            kind: row.kind.into(),
                                            id: id as i64,
                                        },
                                    );
                                    report.add(
                                        bin,
                                        format!("AssetManifest.bin   ·   {}", short(&row.name, 72)),
                                        0,
                                    );
                                }
                            } else {
                                report.partial = true
                            }
                        }
                    } else {
                        needles.push(q.clone());
                    }
                    report.smali = Some(q.trim_start_matches("assets/").into())
                }
                report.heading = needles.join("   ");
            } else if let Ok(t) = &t {
                for p in t.paths.keys().filter(|p| !files.contains_key(*p)) {
                    report.add(assets::TABLE, format!("× {p}"), 0)
                }
            } else if files.contains_key(assets::TABLE) {
                report.add(assets::TABLE, "× resources.arsc".into(), 0)
            }
            if validate
                && files
                    .keys()
                    .any(|p| p.starts_with("assets/flutter_assets/"))
            {
                let names = files.keys().cloned().collect();
                match super::work::manifest(path, changes, &names, stop) {
                    Ok(map) => {
                        for (key, links) in map {
                            for link in links {
                                if !files.contains_key(&link) {
                                    let source = if key.starts_with("Font: ") {
                                        "assets/flutter_assets/FontManifest.json"
                                    } else if files
                                        .contains_key("assets/flutter_assets/AssetManifest.json")
                                    {
                                        "assets/flutter_assets/AssetManifest.json"
                                    } else {
                                        "assets/flutter_assets/AssetManifest.bin"
                                    };
                                    report.add(source, format!("{key} -> {link} ?"), 0)
                                }
                            }
                        }
                    }
                    Err(e) => report.add("", format!("AssetManifest: {e}"), 0),
                }
            }
            let mut budget = 256u64 << 20;
            for (p, (len, ..)) in &files {
                cancel()?;
                if !resource(p) {
                    continue;
                }
                if validate && (super::group(2, p) || super::group(4, p)) && !p.ends_with(".svg") {
                    use std::io::Read;
                    let mut header = vec![];
                    if let Some(b) = changes.get(p) {
                        header.extend(b.iter().take(32))
                    } else {
                        z.by_name(p)
                            .map_err(err)?
                            .take(32)
                            .read_to_end(&mut header)
                            .map_err(err)?;
                    }
                    let valid = if super::group(4, p) {
                        matches!(
                            header.get(..4),
                            Some(b"OTTO" | b"ttcf" | b"true" | b"\0\x01\0\0")
                        )
                    } else {
                        ::image::guess_format(&header).is_ok()
                    };
                    if !valid {
                        report.add(p, format!("× {p}"), 0)
                    }
                    continue;
                }
                if !assets::text(p) {
                    continue;
                }
                if *len > 16 << 20 || *len > budget {
                    report.partial = true;
                    continue;
                }
                budget -= len;
                let data = if let Some(v) = changes.get(p) {
                    v.clone()
                } else {
                    Arc::new(assets::bounded(z.by_name(p).map_err(err)?)?)
                };
                let Ok(xml) = assets::decode(&data) else {
                    report.add(p, format!("× {p}"), 0);
                    continue;
                };
                if validate {
                    if (super::group(6, p)
                        && serde_json::from_str::<serde_json::Value>(&xml).is_err())
                        || (p.ends_with(".xml") && roxmltree::Document::parse(&xml).is_err())
                    {
                        report.add(p, format!("× {p}"), 0)
                    }
                    if p.ends_with(".xml")
                        && let Ok(t) = &t
                    {
                        for v in check_links(&xml, t) {
                            report.add(p, format!("{p} → {v}"), 0)
                        }
                    }
                } else {
                    for (line, text) in xml.lines().enumerate() {
                        if needles.iter().any(|n| {
                            text.match_indices(n).any(|(i, _)| {
                                text[i + n.len()..]
                                    .chars()
                                    .next()
                                    .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                            })
                        }) {
                            if report.rows.len() < 20000 {
                                report.lines.insert(report.rows.len(), line);
                            }
                            report.add(
                                p,
                                format!(
                                    "{}  L{}   {}",
                                    short(p, 52),
                                    line + 1,
                                    short(text.trim(), 64)
                                ),
                                0,
                            )
                        }
                    }
                }
            }
        }
    }
    if report.kind == 2
        && files.contains_key("classes.dex")
        && let Some(needle) = report.smali.clone().filter(|q| !q.is_empty())
    {
        let token = pulse_dex::CancellationToken::default();
        let mut job = pulse_dex::Job::new(token.clone(), |_| {
            if !stop.running() {
                token.cancel()
            }
        });
        if job
            .search(path, pulse_dex::Scope::Line, &needle, |hit| {
                if report.rows.len() >= 20000 {
                    report.partial = true;
                    token.cancel();
                    return Ok(());
                }
                report.hits.insert(report.rows.len(), (hit.index, hit.line));
                report.add(
                    "",
                    format!(
                        "Smali · {} · {} · L{}   {}",
                        hit.dex,
                        short(&hit.class, 92),
                        hit.line,
                        short(hit.text.trim(), 72)
                    ),
                    0,
                );
                Ok(())
            })
            .is_err()
        {
            report.partial = true
        }
        cancel()?;
    }
    Ok(Detail {
        report: Some(Box::new(report)),
        ..Default::default()
    })
}
