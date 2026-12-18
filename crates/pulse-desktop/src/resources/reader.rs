//! Archive I/O and decoders run on the blocking pool. APK member names are never host paths.
use super::*;
const HISTORY: usize = 5;
use pulse_inspect::{
    PulseInspect,
    deep::{Document, Preview, Session},
    desktop::Key,
};
use pulse_platform::project::repack::{self, Changes};
use std::io::{Read, Write};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug)]
pub(crate) struct Library {
    pub digest: String,
    pub icons: Vec<String>,
    pub restored: Changes,
    pub revisions: Vec<Changes>,
    pub largest: Vec<usize>,
    pub files: Vec<pulse_inspect::Entry>,
    pub tech: Vec<String>,
    pub summary: Vec<(String, usize, u64)>,
    pub frameworks: Vec<&'static str>,
}
#[derive(Debug, Default)]
pub(crate) struct Detail {
    pub binary: bool,
    pub text: String,
    pub report: Option<Box<inspect::Report>>,
    pub drawing: Option<iced::widget::svg::Handle>,
    pub dimensions: Option<(u32, u32)>,
    pub source: bool,
    pub cells: Vec<assets::Cell>,
    pub mesh: Option<Arc<pulse_inspect::deep::Geometry>>,
    pub original: Option<String>,
    pub before: Option<iced::widget::image::Handle>,
    pub audio: Option<Arc<Vec<u8>>>,
    pub ids: Vec<u32>,
    pub decoded: Option<&'static str>,
    pub selected: Option<usize>,
    pub doc: Option<Arc<Document>>,
    pub png: Option<iced::widget::image::Handle>,
    pub export: Option<(&'static str, Arc<Vec<u8>>)>,
    pub links: Vec<String>,
}
#[derive(Debug)]
pub(crate) enum Output {
    Library(Library),
    Changed(Changes),
    Detail(Detail),
    Matches(Vec<(String, String, Option<Key>)>, bool),
    Saved(PathBuf),
}
#[derive(Debug, Clone)]
pub(crate) enum Job {
    Load,
    Inspect(inspect::Mode, Changes),
    Resume(PathBuf),
    Modify(String, assets::Op, Changes, String, Option<PathBuf>),
    Edited(String, Arc<Vec<u8>>),
    File(String, Option<Key>),
    Hex(String),
    EditedHex(Arc<Vec<u8>>),
    Search(String),
    Framework(&'static str),
    Unity(String, i64, &'static str),
    Save(String, PathBuf, Option<Arc<Vec<u8>>>),
}
fn picture(bytes: Vec<u8>) -> Detail {
    let png = iced::widget::image::Handle::from_bytes(bytes.clone());
    Detail {
        dimensions: dimensions(&bytes),
        png: Some(png),
        export: Some(("png", Arc::new(bytes))),
        ..Default::default()
    }
}
fn body(text: String) -> Detail {
    Detail {
        text,
        ..Default::default()
    }
}
fn json(v: &impl serde::Serialize) -> Result<Detail> {
    let bytes = serde_json::to_vec_pretty(v).map_err(err)?;
    let mut d = body(String::from_utf8_lossy(&bytes[..bytes.len().min(256 << 10)]).into_owned());
    if bytes.len() > 256 << 10 {
        d.text.push_str("\n…");
    }
    d.export = Some(("json", Arc::new(bytes)));
    Ok(d)
}
fn media(p: Preview) -> Detail {
    match p {
        Preview::Png(b) => picture(b),
        Preview::Text(s) => body(s),
        Preview::Hex(b) => hex(&b),
        Preview::Audio {
            channels,
            rate,
            samples,
        } => {
            let mut plot = ::image::RgbaImage::new(720, 140);
            for (i, part) in samples
                .chunks(samples.len().div_ceil(720).max(1))
                .enumerate()
            {
                let amp = part
                    .iter()
                    .map(|v| v.unsigned_abs() as u32)
                    .max()
                    .unwrap_or_default()
                    * 68
                    / 32768;
                for j in 69 - amp..=70 + amp {
                    plot.put_pixel(i as u32, j, ::image::Rgba([33, 183, 204, 255]));
                }
            }
            let mut out = std::io::Cursor::new(Vec::new());
            let mut d = body(format!(
                "{rate} Hz · {channels} ch · {:.2} s",
                samples.len() as f64 / (channels * rate as usize).max(1) as f64
            ));
            if plot.write_to(&mut out, ::image::ImageFormat::Png).is_ok() {
                d.png = Some(iced::widget::image::Handle::from_bytes(out.into_inner()))
            }
            d
        }
    }
}
fn hex(bytes: &[u8]) -> Detail {
    use std::fmt::Write;
    let mut s = String::new();
    for (i, row) in bytes.chunks(16).take(512).enumerate() {
        let _ = write!(s, "{:08X}   ", i * 16);
        for b in row {
            let _ = write!(s, "{b:02X} ");
        }
        s.push_str("  ");
        s.extend(
            row.iter()
                .map(|&v| if v.is_ascii_graphic() { v as char } else { '.' }),
        );
        s.push('\n');
    }
    if bytes.len() > 8192 {
        s.push('…')
    }
    Detail {
        binary: true,
        ..body(s)
    }
}
fn smart(data: &[u8]) -> Detail {
    if let Some((w, h)) = dimensions(data)
        .filter(|&(w, h)| w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 24 << 20)
    {
        return Detail {
            png: Some(iced::widget::image::Handle::from_bytes(data.to_vec())),
            dimensions: Some((w, h)),
            ..Default::default()
        };
    }
    if data.len() <= 256 << 10
        && let Ok(s) = assets::decode(data)
        && !s.chars().any(|c| c.is_control() && !c.is_whitespace())
    {
        return body(s);
    }
    hex(data)
}
fn prefix(path: &std::path::Path, p: &str) -> Result<Detail> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).map_err(err)?).map_err(err)?;
    let mut b = Vec::new();
    zip.by_name(p)
        .map_err(err)?
        .take(8193)
        .read_to_end(&mut b)
        .map_err(err)?;
    Ok(hex(&b))
}
// The deep reader borrows a whole APK. Use it only for nested bundles and Unity objects.
fn with_session<T>(
    path: &std::path::Path,
    stop: &Control,
    member: &str,
    f: impl FnOnce(&Session<'_>) -> Result<T>,
) -> Result<T> {
    const CAP: u64 = 128 << 20;
    let file = std::fs::File::open(path).map_err(err)?;
    if file.metadata().map_err(err)?.len() > CAP {
        // The deep API borrows a ZIP slice. Keep only the manifest, the
        // selected outer bundle and its companion streams in a private ZIP.
        let mut source = zip::ZipArchive::new(file).map_err(err)?;
        let outer = member.split_once("!/").map_or(member, |v| v.0);
        let mut dest = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let mut left = CAP;
        for key in [
            "AndroidManifest.xml",
            outer,
            &format!("{outer}.resS"),
            &format!("{outer}.resource"),
        ] {
            if !stop.running() {
                return Err("Cancelled".into());
            }
            let entry = match source.by_name(key) {
                Err(zip::result::ZipError::FileNotFound) if key != outer => continue,
                result => result.map_err(err)?,
            };
            left = left
                .checked_sub(entry.compressed_size())
                .ok_or("Unity bundle > 128 MiB")?;
            dest.raw_copy_file(entry).map_err(err)?;
        }
        let bytes = dest.finish().map_err(err)?.into_inner();
        if !stop.running() {
            return Err("Cancelled".into());
        }
        return f(&Session::new(&bytes, Default::default()).map_err(err)?);
    }
    let mut bytes = Vec::new();
    let mut input = file.take(CAP + 1);
    while stop.running() {
        let n = input
            .by_ref()
            .take(1 << 20)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if n == 0 {
            break;
        }
    }
    if !stop.running() || bytes.len() as u64 > CAP {
        return Err("Cancelled".into());
    }
    f(&Session::new(&bytes, Default::default()).map_err(err)?)
}
fn unity(s: &Session<'_>, p: &str, id: i64, kind: &str) -> Result<Detail> {
    match kind {
        "Texture2D" => Ok(picture(s.texture(p, id)?)),
        "Sprite" => Ok(picture(s.sprite_png(p, id)?)),
        "AudioClip" => {
            let b = s.audio(p, id)?;
            let ext = if b.starts_with(b"OggS") { "ogg" } else { "wav" };
            let mut d = json(&s.waveform(p, id, 64)?)?;
            d.audio = Some(Arc::new(b));
            d.export = Some((ext, d.audio.clone().unwrap()));
            Ok(d)
        }
        "Mesh" => {
            let m = s.mesh_data(p, id)?;
            let mut d = body(format!(
                "Mesh #{id}\n{} vertices · {} triangles\n{} normals · {} UV",
                m.geometry.positions.len(),
                m.geometry.indices.len() / 3,
                m.normals.len(),
                m.uv.len()
            ));
            d.export = Some(("glb", Arc::new(m.glb()?)));
            d.mesh = Some(Arc::new(m.geometry));
            Ok(d)
        }
        "Material" => json(&(s.material(p, id)?, s.material_properties(p, id)?)),
        "Shader" => json(&s.shader_info(p, id)?),
        "AnimationClip" => json(&s.animation(p, id)?),
        "Prefab" | "PrefabInstance" => json(&s.prefab_details(p, id)?),
        "GameObject" => json(&s.scene_path(p, id)?),
        "Transform" => json(&s.transform(p, id)?),
        _ => json(&s.typed_object(p, id)?.0),
    }
}
fn records(doc: Arc<Document>, key: Option<Key>) -> Detail {
    let mut d = body(doc.diagnostics.join("\n"));
    if let Some(Key::Record { kind, id, .. }) = key
        && let Some((i, _)) = doc.items.iter().enumerate().find(|(i, r)| {
            r.kind == kind
                && r.fields["id"]
                    .as_i64()
                    .or_else(|| r.fields["index"].as_i64())
                    .unwrap_or(*i as i64)
                    == id
        })
    {
        d.selected = Some(i)
    }
    d.doc = Some(doc);
    d
}
fn preview(apk: &mut PulseInspect, p: &str, key: Option<Key>, stop: &Control) -> Result<Detail> {
    if p.contains("!/") && !apk.entries().iter().any(|e| e.path == p) {
        return with_session(apk.path(), stop, p, |s| match s.open(p) {
            Ok(doc) if !doc.items.is_empty() => Ok(records(doc, key)),
            _ => s.preview(p).map(media),
        });
    }
    if p.ends_with(".so") {
        let elf =
            pulse_inspect::code::PagedElf::open(apk.path(), p, 256 << 20, |_, _| stop.running())
                .map_err(|e| format!("{e:?}"))?;
        return json(&elf.sections);
    }
    if p == "resources.arsc" || p.ends_with(".xml") {
        let raw = apk.read(p).map_err(err)?;
        let lines = explorer::archive::source(p, &raw)?;
        if !lines.is_empty() {
            let mut d = body(lines.join("\n"));
            d.decoded = Some(if p.ends_with(".xml") { "xml" } else { "txt" });
            return Ok(d);
        }
    }
    if p.ends_with("/kernel_blob.bin") {
        return json(&apk.dart_components(p).map_err(err)?);
    }
    if matches!(key, Some(Key::Record { .. })) {
        return Ok(records(apk.document(p).map_err(err)?, key));
    }
    match apk.preview(p).map_err(err)? {
        pulse_inspect::desktop::Preview::Records(_) => {
            Ok(records(apk.document(p).map_err(err)?, None))
        }
        pulse_inspect::desktop::Preview::Media(value) => Ok(media(value)),
    }
}
#[cfg(test)]
pub(super) fn run(path: PathBuf, job: Job, stop: Control) -> Result<Output> {
    cached(path, job, stop, Default::default(), Default::default())
}
pub(super) fn cached(
    path: PathBuf,
    job: Job,
    stop: Control,
    cache: inspect::Cache,
    changes: Changes,
) -> Result<Output> {
    if let Job::Inspect(mode, overlay) = job {
        return inspect::run(&path, mode, &overlay, &cache, &stop).map(Output::Detail);
    }
    if let Job::Modify(p, op, edits, digest, dir) = job {
        if let assets::Op::Export(file) = op {
            assets::save(&file, &digest, &edits, false)?;
            return Ok(Output::Saved(file));
        }
        if work::fingerprint(&path, &stop)? != digest {
            return Err("Reload the changed APK".into());
        }
        let updated = assets::change(&path, &p, edits, op, &digest)?;
        if !stop.running() {
            return Err("Cancelled".into());
        }
        if let Some(root) = dir {
            let current = root.join(format!("{digest}.zip"));
            let revision = |n| root.join(format!("{digest}.{n}.zip"));
            if current.is_file() {
                for n in (1..HISTORY).rev() {
                    if revision(n).exists() {
                        std::fs::rename(revision(n), revision(n + 1)).map_err(err)?
                    }
                }
                // Snapshot the old inode before the atomic replacement.
                let _ = std::fs::remove_file(revision(1));
                if std::fs::hard_link(&current, revision(1)).is_err() {
                    std::fs::copy(&current, revision(1)).map_err(err)?;
                }
            } else {
                assets::save(&revision(1), &digest, &Changes::new(), true)?;
            }
            assets::save(&current, &digest, &updated, true)?
        }
        return Ok(Output::Changed(updated));
    }
    let mut apk = PulseInspect::builder()
        .memory_limit_mb(192)
        .cancellation(stop.clone())
        .open(&path)
        .map_err(err)?;
    let detail = match job {
        Job::Inspect(..) | Job::Modify(..) => unreachable!(),
        Job::Load | Job::Resume(_) => {
            let digest = work::fingerprint(&path, &stop)?;
            let mut restored = Changes::new();
            let mut revisions = Vec::new();
            if let Job::Resume(root) = job {
                let f = root.join(format!("{digest}.zip"));
                if f.is_file() {
                    restored = assets::load(&path, &f, &digest)?;
                    let mut remaining = 96u64 << 20;
                    for i in 1..=HISTORY {
                        let prev = root.join(format!("{digest}.{i}.zip"));
                        let Ok(meta) = prev.metadata() else { break };
                        let Some(left) = remaining.checked_sub(meta.len()) else {
                            break;
                        };
                        remaining = left;
                        let Ok(v) = assets::load(&path, &prev, &digest) else {
                            break;
                        };
                        revisions.push(v)
                    }
                }
            }
            let tech = apk
                .technologies()
                .iter()
                .map(|t| format!("{t:?}"))
                .collect();
            let frameworks = apk
                .capabilities()
                .into_iter()
                .filter_map(|(k, v)| {
                    (v.enabled && v.candidates > 0 && matches!(k, "flutter" | "unity" | "kernel"))
                        .then_some(k)
                })
                .collect();
            let summary = apk
                .summary()
                .data
                .iter()
                .map(|(k, v)| (k.to_string(), v.files, v.unpacked))
                .collect();
            let entries = apk.entries();
            let mut largest: Vec<_> = (0..entries.len()).collect();
            largest.sort_unstable_by_key(|&i| std::cmp::Reverse(entries[i].unpacked));
            largest.truncate(8);
            let icons = repack::links(&path, &[], true).unwrap_or_default();
            return Ok(Output::Library(Library {
                icons,
                digest,
                restored,
                revisions,
                largest,
                tech,
                frameworks,
                summary,
                files: apk.entries().to_vec(),
            }));
        }
        Job::File(p, key) => {
            // Preserve the record selected in global search instead of opening the JSON at byte zero.
            if matches!(key, Some(Key::Record { .. }))
                && matches!(
                    p.as_str(),
                    "assets/flutter_assets/AssetManifest.json"
                        | "assets/flutter_assets/FontManifest.json"
                )
            {
                return preview(&mut apk, &p, key, &stop).map(Output::Detail);
            }
            let mut d = if group(2, &p) && !p.ends_with(".svg") && !p.contains("!/") {
                let bytes = assets::read(&path, &p)?;
                if let Some((w, h)) = dimensions(&bytes).filter(|&(w, h)| {
                    w <= 8192 && h <= 8192 && u64::from(w) * u64::from(h) <= 24 << 20
                }) {
                    Detail {
                        dimensions: Some((w, h)),
                        png: Some(iced::widget::image::Handle::from_bytes(bytes)),
                        ..Default::default()
                    }
                } else {
                    smart(&bytes)
                }
            } else if assets::editable(&p) && !p.ends_with(".svg") {
                let raw = assets::read(&path, &p)?;
                let mut d = match assets::decode(&raw) {
                    Ok(text) if !text.contains('\0') => body(text),
                    _ => return Ok(Output::Detail(smart(&raw))),
                };
                if raw.starts_with(&[3, 0, 8, 0]) {
                    d.links = repack::links(&path, &raw, false).unwrap_or_default();
                    d.decoded = Some("xml")
                }
                d
            } else {
                if group(4, &p)
                    && !p.contains("!/")
                    && let Ok(bytes) = assets::read(&path, &p)
                    && let Ok(font) = work::font_preview(&bytes)
                {
                    font
                } else {
                    match preview(&mut apk, &p, key, &stop) {
                        Ok(d) => d,
                        Err(_) if stop.running() && !p.contains("!/") && !p.ends_with(".so") => {
                            prefix(&path, &p)?
                        }
                        Err(e) => return Err(e),
                    }
                }
            };
            if d.binary
                && !p.contains("!/")
                && apk
                    .entries()
                    .iter()
                    .any(|f| f.path == p && f.unpacked <= 256 << 10)
                && let Ok(raw) = assets::read(&path, &p)
            {
                d = smart(&raw);
            }
            if assets::editable(&p) && !d.binary && (d.png.is_none() || p.ends_with(".svg")) {
                if p.ends_with(".svg") {
                    d.text = assets::decode(&assets::read(&path, &p)?)?
                }
                d.source = true;
                d.cells = assets::fields(&p, &d.text);
            }
            if p == assets::TABLE {
                d.cells = assets::cells(&assets::read(&path, &p)?)?;
            }
            if group(3, &p) {
                d.audio = Some(Arc::new(assets::read(&path, &p)?))
            }
            if p.starts_with("assets/flutter_assets/")
                && (p.ends_with(".json") || p.ends_with("AssetManifest.bin"))
            {
                d.links = apk
                    .asset_references(&p)
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
            }
            if p.starts_with("res/") {
                decorate(&path, &p, &mut d, &cache, &changes)
            }
            d
        }
        Job::Edited(p, b) => {
            let mut d = Detail::default();
            let old = assets::read(&path, &p)?;
            if p == assets::TABLE {
                d.cells = assets::cells(&b)?;
                d.text = explorer::archive::source(&p, &b)?.join("\n");
                d.original = Some(explorer::archive::source(&p, &old)?.join("\n"));
                d.decoded = Some("txt")
            } else if assets::editable(&p) {
                d.text = assets::decode(&b)?;
                d.source = true;
                d.cells = assets::fields(&p, &d.text);
                d.original = Some(assets::decode(&old)?);
                if p.starts_with("assets/flutter_assets/") && p.ends_with(".json") {
                    d.links = edited_links(&d.text, &apk);
                }
                if group(5, &p) {
                    d.links = repack::links(&path, &b, false).unwrap_or_default();
                    d.decoded = Some("xml")
                }
            } else if group(2, &p) {
                d.dimensions = dimensions(&b);
                d.png = Some(iced::widget::image::Handle::from_bytes(b.as_ref().clone()));
                d.before = Some(iced::widget::image::Handle::from_bytes(old));
            } else if group(3, &p) {
                d.audio = Some(b)
            } else if group(4, &p) {
                d = work::font_preview(&b).unwrap_or_else(|_| hex(&b))
            } else {
                d = hex(&b)
            }
            if p.starts_with("res/") {
                decorate(&path, &p, &mut d, &cache, &changes)
            }
            if p.ends_with(".svg") {
                d.drawing = render::live(&p, &d.text)
            }
            d
        }
        Job::EditedHex(bytes) => hex(&bytes),
        Job::Hex(p) => {
            if p.contains("!/") && !apk.entries().iter().any(|e| e.path == p) {
                with_session(&path, &stop, &p, |s| Ok(hex(&s.read(&p)?)))?
            } else {
                prefix(&path, &p)?
            }
        }
        Job::Search(q) => {
            let m = apk.global_search(&q, 500).map_err(err)?;
            let mut matched_files = std::collections::BTreeSet::new();
            let hits = m
                .hits
                .into_iter()
                .filter_map(|n| {
                    let p = match &n.key {
                        Key::File { path } => {
                            matched_files.insert(path.clone());
                            path.clone()
                        }
                        Key::Record { path, kind, .. }
                            if kind == "image"
                                && group(2, path)
                                && matched_files.contains(path) =>
                        {
                            return None;
                        }
                        Key::Record { path, .. } => path.clone(),
                        _ => return None,
                    };
                    let title = if matches!(n.key, Key::File { .. }) {
                        p.rsplit('/').next().unwrap_or(&p).to_owned()
                    } else {
                        n.label
                    };
                    Some((p, title, Some(n.key)))
                })
                .collect();
            return Ok(Output::Matches(hits, m.limited || !m.issues.is_empty()));
        }
        Job::Framework("flutter") => json(&apk.flutter(false).map_err(err)?)?,
        Job::Framework("kernel") => json(
            &pulse_inspect::kernel::Kernel::types(
                &apk.read("assets/flutter_assets/kernel_blob.bin")
                    .map_err(err)?,
            )
            .map_err(err)?,
        )?,
        Job::Framework(_) => json(&apk.unity().map_err(err)?)?,
        Job::Unity(p, id, k) => with_session(&path, &stop, &p, |s| unity(s, &p, id, k))?,
        Job::Save(p, dest, bytes) => {
            let parent = dest
                .parent()
                .ok_or("Invalid path")?
                .canonicalize()
                .map_err(err)?;
            let available = work::free(&parent)?.saturating_sub(1 << 20);
            let mut t = tempfile::NamedTempFile::new_in(&parent).map_err(err)?;
            if let Some(bytes) = bytes {
                if bytes.len() as u64 > available {
                    return Err("Disk full".into());
                }
                t.write_all(&bytes).map_err(err)?
            } else if p.contains("!/") && !apk.entries().iter().any(|e| e.path == p) {
                let data = with_session(&path, &stop, &p, |s| s.read(&p))?;
                if data.len() as u64 > available {
                    return Err("Disk full".into());
                }
                t.write_all(&data).map_err(err)?
            } else {
                if apk
                    .entries()
                    .iter()
                    .any(|f| f.path == p && f.unpacked > available)
                {
                    return Err("Disk full".into());
                }
                apk.copy_member(&p, &mut t, available).map_err(err)?;
            }
            if !stop.running() {
                return Err("Cancelled".into());
            }
            t.persist_noclobber(parent.join(dest.file_name().ok_or("Invalid path")?))
                .map_err(|e| err(e.error))?;
            return Ok(Output::Saved(dest));
        }
    };
    if detail.text.contains("0x") || detail.text.contains("0X") {
        let _ = inspect::catalog(&cache, &path, &changes);
    }
    Ok(Output::Detail(detail))
}

fn dimensions(b: &[u8]) -> Option<(u32, u32)> {
    ::image::ImageReader::new(std::io::Cursor::new(b))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}
fn decorate(
    path: &std::path::Path,
    p: &str,
    d: &mut Detail,
    cache: &inspect::Cache,
    changes: &Changes,
) {
    let empty = inspect::Catalog::default();
    let t = inspect::catalog(cache, path, changes).unwrap_or(&empty);
    d.ids = t.paths.get(p).cloned().unwrap_or_default();
    d.drawing = render::preview(p, &d.text, t)
        .map(|s| iced::widget::svg::Handle::from_memory(s.into_bytes()));
}

// The archive index still holds the original JSON while an edit is staged.
fn edited_links(text: &str, apk: &PulseInspect) -> Vec<String> {
    use serde_json::Value;
    if text.len() > 8 << 20 {
        return vec![];
    }
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return vec![];
    };
    let mut found = std::collections::BTreeSet::new();
    let mut pending = vec![&value];
    let mut add = |s: &str| {
        let path = format!("assets/flutter_assets/{s}");
        if apk
            .entries()
            .binary_search_by(|e| e.path.cmp(&path))
            .is_ok()
        {
            found.insert(path);
        }
    };
    while let Some(item) = pending.pop() {
        match item {
            Value::String(s) => add(s),
            Value::Object(map) => {
                for (k, v) in map {
                    add(k);
                    pending.push(v)
                }
            }
            Value::Array(a) => pending.extend(a),
            _ => {}
        }
    }
    found.into_iter().collect()
}

#[test]
fn smart_fallback_detects_content() {
    assert_eq!(smart(b"plain text").text, "plain text");
    assert!(smart(b"abc\0xx").binary);
    let mut bytes = std::io::Cursor::new(vec![]);
    ::image::RgbaImage::new(2, 3)
        .write_to(&mut bytes, ::image::ImageFormat::Png)
        .unwrap();
    assert_eq!(smart(bytes.get_ref()).dimensions, Some((2, 3)));
}
