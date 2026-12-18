//! All replacements refer to existing APK members, never extracted filesystem paths.
use super::{colors, group, work};
use pulse_dex::resources::{AndroidResources, EntryValue, ResourceId, ResourceTable, Value};
use pulse_platform::project::repack::{self, Changes};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
type Result<T> = std::result::Result<T, String>;
pub const TABLE: &str = "resources.arsc";
const LIMIT: u64 = 128 << 20;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone, Debug)]
pub struct Cell {
    pub id: u32,
    pub name: String,
    pub qualifier: String,
    pub text: String,
    pub color: bool,
    pub range: Option<std::ops::Range<usize>>,
}
#[derive(Clone, Debug)]
pub enum Op {
    Translation {
        target: String,
        reference: String,
        key: String,
        value: String,
    },
    Bulk(Vec<Cell>),
    Text(String),
    Value(Cell),
    Replace(PathBuf),
    Icons(PathBuf),
    Import(PathBuf),
    Export(PathBuf),
    Restore(Changes),
}
pub fn text(p: &str) -> bool {
    matches!(
        p.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "xml"
            | "svg"
            | "json"
            | "arb"
            | "txt"
            | "html"
            | "htm"
            | "css"
            | "csv"
            | "md"
            | "properties"
            | "yaml"
            | "yml"
            | "js"
    )
}
pub fn replaceable(p: &str) -> bool {
    !p.contains("!/")
        && !p.ends_with(".9.png")
        && !p.to_ascii_lowercase().ends_with(".ico")
        && (2..=4).any(|g| group(g, p))
}
fn allowed(p: &str) -> bool {
    !p.contains("!/")
        && (p == TABLE
            || p == "AndroidManifest.xml"
            || ((p.starts_with("assets/")
                || p.starts_with("res/")
                || p.starts_with("lib/") && p.ends_with(".json"))
                && (text(p) || replaceable(p))))
}
pub fn editable(p: &str) -> bool {
    allowed(p) && text(p)
}
pub fn cells(b: &[u8]) -> Result<Vec<Cell>> {
    let t = ResourceTable::parse(b).map_err(err)?;
    let mut rows = vec![];
    for r in t
        .resources()
        .filter(|r| matches!(r.type_name(), "color" | "string"))
    {
        for (cfg, v) in r.values() {
            let (text, color) = match v {
                EntryValue::Simple(Value::String(s)) if r.type_name() == "string" => (s, false),
                EntryValue::Simple(Value::Color(c)) => (format!("#{:08X}", c.argb), true),
                _ => continue,
            };
            rows.push(Cell {
                id: r.id().0,
                name: r.name().into(),
                qualifier: if cfg.is_default() {
                    "default".into()
                } else {
                    cfg.to_string()
                },
                text,
                color,
                range: None,
            });
        }
    }
    rows.sort_by(|a, b| (&a.name, &a.qualifier).cmp(&(&b.name, &b.qualifier)));
    Ok(rows)
}
pub fn read(apk: &Path, p: &str) -> Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(File::open(apk).map_err(err)?).map_err(err)?;
    bounded(z.by_name(p).map_err(err)?)
}
pub(super) fn bounded(r: impl Read) -> Result<Vec<u8>> {
    let mut data = vec![];
    r.take(LIMIT + 1).read_to_end(&mut data).map_err(err)?;
    if data.len() as u64 > LIMIT {
        return Err("Edit limit: 128 MiB".into());
    }
    Ok(data)
}
pub fn decode(b: &[u8]) -> Result<String> {
    if b.starts_with(&[3, 0, 8, 0]) {
        pulse_platform::project::decode_xml(b).map_err(err)
    } else {
        String::from_utf8(b.to_vec()).map_err(err)
    }
}
pub fn image(bytes: &[u8]) -> Result<::image::DynamicImage> {
    let mut r = ::image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(LIMIT);
    r.limits(limits);
    r.decode().map_err(err)
}
pub(super) fn png_or_jpeg(source: &[u8], original: &[u8], resize: bool) -> Result<Vec<u8>> {
    let mut img = image(source)?;
    let format = ::image::guess_format(original).map_err(err)?;
    if !matches!(
        format,
        ::image::ImageFormat::Png | ::image::ImageFormat::Jpeg | ::image::ImageFormat::WebP
    ) {
        return Err("Unsupported image format".into());
    }
    if resize {
        let old = image(original)?;
        img = img.resize_exact(
            old.width(),
            old.height(),
            ::image::imageops::FilterType::Lanczos3,
        )
    }
    if format == ::image::ImageFormat::Jpeg {
        img = img.to_rgb8().into()
    }
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, format).map_err(err)?;
    Ok(out.into_inner())
}
pub(super) fn validate(p: &str, b: &[u8], old: &[u8]) -> Result<()> {
    if !allowed(p) || b.len() as u64 > LIMIT {
        return Err(format!("Unsupported replacement: {p}"));
    }
    if p == TABLE {
        let a = ResourceTable::parse(old).map_err(err)?;
        let t = ResourceTable::parse(b).map_err(err)?;
        if !a
            .resources()
            .map(|r| r.id())
            .eq(t.resources().map(|r| r.id()))
        {
            return Err("Resource IDs changed".into());
        }
    } else if text(p) {
        if b.starts_with(&[3, 0, 8, 0]) != old.starts_with(&[3, 0, 8, 0]) {
            return Err("XML encoding changed".into());
        }
        let s = decode(b)?;
        if group(6, p) {
            serde_json::from_str::<serde_json::Value>(&s).map_err(err)?;
            if work::locales::candidate(p) {
                work::locales::validate_json(old, b)?;
            }
        }
        if group(5, p) || p.ends_with(".svg") {
            let doc = roxmltree::Document::parse(&s).map_err(err)?;
            if p == "AndroidManifest.xml" && doc.root_element().tag_name().name() != "manifest" {
                return Err("Missing manifest root".into());
            }
        }
    } else if group(2, p) {
        image(b)?;
        if ::image::guess_format(b).map_err(err)? != ::image::guess_format(old).map_err(err)? {
            return Err("Wrong image encoding".into());
        }
    } else if group(3, p) {
        if audio_type(b).is_none() || audio_type(b) != audio_type(old) {
            return Err("Audio formats must match".into());
        }
        rodio::Decoder::try_from(std::io::Cursor::new(b.to_vec())).map_err(err)?;
    } else if group(4, p) {
        if b.get(..4) != old.get(..4) || b.len() < 12 {
            return Err("Font formats must match".into());
        }
        ttf_parser::Face::parse(b, 0).map_err(err)?;
    }
    Ok(())
}
fn audio_type(b: &[u8]) -> Option<u8> {
    if b.starts_with(b"OggS") {
        Some(0)
    } else if b.starts_with(b"RIFF") {
        Some(1)
    } else if b.starts_with(b"fLaC") {
        Some(2)
    } else if b.starts_with(b"ID3") || matches!(b, [255, 224..=255, ..]) {
        Some(3)
    } else {
        None
    }
}
pub fn change(apk: &Path, p: &str, mut edits: Changes, op: Op, digest: &str) -> Result<Changes> {
    if let Op::Translation {
        target,
        reference,
        key,
        value,
    } = op
    {
        let load = |name: &str| -> Result<serde_json::Value> {
            if !editable(name) || !super::work::locales::candidate(name) {
                return Err(err(name));
            }
            let data = match edits.get(name) {
                Some(v) => v.clone(),
                None => Arc::new(read(apk, name)?),
            };
            serde_json::from_slice(&data).map_err(err)
        };
        let mut json = load(&target)?;
        let template = load(&reference)?;
        if target == reference
            && let Some(src) = json.pointer_mut(&format!("/{key}"))
            && let Some(text) = src.as_str()
            && !text.trim().is_empty()
        {
            super::work::locales::verify(text, &value)?;
            *src = serde_json::Value::String(value);
        } else {
            super::work::locales::fill(&mut json, &template, &key, &value)?;
        }
        return change(
            apk,
            &target,
            edits,
            Op::Text(serde_json::to_string_pretty(&json).map_err(err)?),
            digest,
        );
    }
    if let Op::Restore(map) = op {
        return Ok(map);
    }
    if let Op::Import(f) = op {
        edits.extend(load(apk, &f, digest)?);
        return Ok(edits);
    }
    let old = read(apk, p)?;
    let current = edits.get(p).map_or(&old, |v| v.as_ref());
    let data = match op {
        Op::Bulk(cells) if p == TABLE => {
            if cells.is_empty() || cells.len() > 256 {
                return Err("1–256".into());
            }
            let mut table = AndroidResources::from_arsc(current.clone()).map_err(err)?;
            for cell in cells {
                table
                    .set_string_by_id(cell.id, &cell.qualifier, &cell.text)
                    .map_err(err)?
            }
            table.as_arsc().to_vec()
        }
        Op::Text(s) if editable(p) => {
            if old.starts_with(&[3, 0, 8, 0]) {
                let table = edits
                    .get(TABLE)
                    .map(|v| v.as_ref().clone())
                    .or_else(|| read(apk, TABLE).ok());
                repack::compile(&s, table.as_deref()).map_err(err)?
            } else {
                s.into_bytes()
            }
        }
        Op::Value(cell) if p == TABLE => {
            if cell.color {
                let mut b = current.clone();
                colors::replace(
                    &mut b,
                    ResourceId(cell.id),
                    &cell.qualifier,
                    u32::from_str_radix(cell.text.trim_start_matches('#'), 16).map_err(err)?,
                )?;
                b
            } else {
                let mut table = AndroidResources::from_arsc(current.clone()).map_err(err)?;
                table
                    .set_string_by_id(cell.id, &cell.qualifier, &cell.text)
                    .map_err(err)?;
                table.as_arsc().to_vec()
            }
        }
        Op::Replace(f) if replaceable(p) => {
            let b = bounded(File::open(f).map_err(err)?)?;
            if group(2, p) && !text(p) {
                png_or_jpeg(&b, &old, false)?
            } else {
                b
            }
        }
        Op::Icons(f) => {
            let b = bounded(File::open(f).map_err(err)?)?;
            let table = read(apk, TABLE)?;
            let t = ResourceTable::parse(&table).map_err(err)?;
            let mut found = false;
            for r in t
                .resources()
                .filter(|r| matches!(r.type_name(), "drawable" | "mipmap"))
            {
                let variants = r
                    .values()
                    .filter_map(|(_, v)| match v {
                        EntryValue::Simple(Value::String(x))
                            if replaceable(&x) && group(2, &x) && !text(&x) =>
                        {
                            Some(x)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if variants.iter().any(|x| x == p) {
                    for path in variants {
                        let original = read(apk, &path)?;
                        let new = png_or_jpeg(&b, &original, true)?;
                        validate(&path, &new, &original)?;
                        edits.insert(path, Arc::new(new));
                        found = true;
                    }
                }
            }
            if !found {
                return Err("Select a bitmap variant of the app icon".into());
            }
            return Ok(edits);
        }
        _ => return Err("Not editable".into()),
    };
    validate(p, &data, &old)?;
    if old == data {
        edits.remove(p);
    } else {
        edits.insert(p.into(), Arc::new(data));
    }
    Ok(edits)
}
// Change archives are bound to one source APK. Member names are never extracted to disk.
pub fn save(dest: &Path, digest: &str, changes: &Changes, autosave: bool) -> Result<()> {
    let parent = dest.parent().ok_or("Missing parent")?;
    std::fs::create_dir_all(parent).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(err)?;
    let mut z = zip::ZipWriter::new(tmp.as_file_mut());
    z.set_comment(digest.to_owned()).map_err(err)?;
    if changes.len() > 4096 || changes.values().map(|b| b.len()).sum::<usize>() > 256 << 20 {
        return Err("Change set exceeds limit".into());
    }
    for (path, data) in changes {
        z.start_file(
            path.as_str(),
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(err)?;
        z.write_all(data).map_err(err)?;
    }
    z.finish().map_err(err)?;
    if autosave {
        tmp.persist(dest).map_err(|e| err(e.error))?;
    } else {
        tmp.persist_noclobber(dest).map_err(|e| err(e.error))?;
    }
    Ok(())
}
pub fn load(apk: &Path, f: &Path, digest: &str) -> Result<Changes> {
    let mut z = zip::ZipArchive::new(File::open(f).map_err(err)?).map_err(err)?;
    if z.comment() != digest.as_bytes() || z.len() > 4096 {
        return Err("Changes belong to a different APK".into());
    }
    let mut edits = Changes::new();
    let mut total = 0;
    let mut source = zip::ZipArchive::new(File::open(apk).map_err(err)?).map_err(err)?;
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(err)?;
        let p = e.name().map_err(err)?.into_owned();
        let b = bounded(e)?;
        total += b.len();
        if total > 256 << 20 {
            return Err("Change set exceeds limit".into());
        }
        validate(&p, &b, &bounded(source.by_name(&p).map_err(err)?)?)?;
        if edits.insert(p, Arc::new(b)).is_some() {
            return Err("Duplicate change".into());
        }
    }
    Ok(edits)
}

fn color_literal(v: &str) -> Option<String> {
    let s = v.strip_prefix('#')?;
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut hex = match s.len() {
        3 | 4 => s.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 | 8 => s.to_owned(),
        _ => return None,
    };
    if hex.len() == 6 {
        hex.insert_str(0, "FF")
    }
    Some(format!("#{}", hex.to_ascii_uppercase()))
}
/// Attribute ranges refer to the exact decoded text displayed in the editor.
pub fn fields(p: &str, source: &str) -> Vec<Cell> {
    if p.ends_with(".xml") {
        let Ok(doc) = roxmltree::Document::parse(source) else {
            return vec![];
        };
        let mut rows = vec![];
        for el in doc.descendants().filter(|n| n.is_element()) {
            if el.tag_name().name() == "color"
                && let Some(node) = el.first_child().filter(|v| v.is_text())
                && let Some(raw) = node.text()
                && let Some(argb) = color_literal(raw.trim())
            {
                rows.push(Cell {
                    id: 0,
                    name: el.attribute("name").unwrap_or("color").into(),
                    qualifier: "color".into(),
                    text: argb,
                    color: true,
                    range: Some(node.range()),
                });
            }
            for a in el.attributes() {
                if p != "AndroidManifest.xml" {
                    if let Some(argb) = color_literal(a.value()) {
                        rows.push(Cell {
                            id: 0,
                            name: a.name().to_owned(),
                            qualifier: el.tag_name().name().into(),
                            text: argb,
                            color: true,
                            range: Some(a.range_value()),
                        })
                    }
                    continue;
                }
                if !matches!(
                    el.tag_name().name(),
                    "manifest" | "application" | "uses-sdk"
                ) {
                    continue;
                }
                rows.push(Cell {
                    id: 0,
                    name: a.name().to_owned(),
                    qualifier: el.tag_name().name().to_owned(),
                    text: a.value().into(),
                    color: false,
                    range: Some(a.range_value()),
                })
            }
        }
        return rows;
    }
    if group(6, p)
        && let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(source)
    {
        let mut rows = Vec::new();
        fn visit(v: &serde_json::Value, path: &str, kind: &str, rows: &mut Vec<Cell>) {
            match v {
                serde_json::Value::String(text) => rows.push(Cell {
                    id: 0,
                    name: path.into(),
                    text: text.clone(),
                    qualifier: kind.into(),
                    color: false,
                    range: None,
                }),
                serde_json::Value::Object(o) => {
                    for (k, v) in o {
                        if !k.starts_with('@') {
                            visit(
                                v,
                                &format!("{path}/{}", k.replace('~', "~0").replace('/', "~1")),
                                kind,
                                rows,
                            )
                        }
                    }
                }
                serde_json::Value::Array(items) => {
                    for (i, v) in items.iter().enumerate() {
                        visit(v, &format!("{path}/{i}"), kind, rows)
                    }
                }
                _ => (),
            }
        }
        for (k, v) in obj {
            if !k.starts_with('@') {
                visit(
                    &v,
                    &k.replace('~', "~0").replace('/', "~1"),
                    if p.ends_with(".arb") { "ARB" } else { "JSON" },
                    &mut rows,
                )
            }
        }
        return rows;
    }
    vec![]
}
pub fn update_field(src: &str, cell: &Cell) -> Result<String> {
    if let Some(range) = &cell.range {
        if src.get(range.clone()).is_none() {
            return Err("Reload XML".into());
        }
        let mut s = src.to_owned();
        let escaped = cell
            .text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;");
        s.replace_range(range.clone(), &escaped);
        return Ok(s);
    }
    let mut json = serde_json::from_str::<serde_json::Value>(src).map_err(err)?;
    let field = json
        .pointer_mut(&format!("/{}", cell.name))
        .filter(|v| v.is_string())
        .ok_or("Missing ARB key")?;
    *field = serde_json::Value::String(cell.text.clone());
    serde_json::to_string_pretty(&json).map_err(err)
}
