use super::*;
use ::image::ImageDecoder;
use std::io::Cursor;
fn values(p: &str, data: &[u8]) -> R<BTreeMap<String, String>> {
    let text = assets::decode(data)?;
    serde_json::from_str::<serde_json::Value>(&text).map_err(err)?;
    Ok(assets::fields(p, &text)
        .into_iter()
        .map(|c| (c.name, c.text))
        .collect())
}
fn compare<T: PartialEq + std::fmt::Debug>(
    out: &mut Report,
    p: &str,
    a: &BTreeMap<String, T>,
    b: &BTreeMap<String, T>,
) {
    for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        if out.rows.len() >= 10000 {
            out.partial = true;
            break;
        }
        match (a.get(k), b.get(k)) {
            (Some(x), Some(y)) if x != y => out.add(p, format!("Δ {p} · {k}   {x:?} → {y:?}")),
            (Some(x), None) => out.add(p, format!("- {p} · {k}   {x:?}")),
            (None, Some(y)) => out.add(p, format!("+ {p} · {k}   {y:?}")),
            _ => (),
        }
    }
}
fn fill(
    source: &serde_json::Value,
    fields: &BTreeMap<String, String>,
    data: &[u8],
) -> R<Option<(String, usize)>> {
    let mut doc: serde_json::Value = serde_json::from_slice(data).map_err(err)?;
    let mut count = 0;
    for (k, v) in fields {
        if !v.trim().is_empty()
            && doc
                .pointer(&format!("/{k}"))
                .is_none_or(|val| val.as_str().is_some_and(|s| s.trim().is_empty()))
        {
            locales::fill(&mut doc, source, k, v)?;
            count += 1;
        }
    }
    if count == 0 {
        return Ok(None);
    }
    Ok(Some((
        serde_json::to_string_pretty(&doc).map_err(err)?,
        count,
    )))
}
fn names(path: &Path) -> R<BTreeSet<String>> {
    let zip = zip::ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
    zip.file_names()
        .map(|v| v.map(|s| s.to_string()).map_err(err))
        .collect()
}
fn copy_image(data: &[u8]) -> R<()> {
    let rgba = assets::image(data)?.into_rgba8();
    let image = arboard::ImageData {
        width: rgba.width() as usize,
        height: rgba.height() as usize,
        bytes: rgba.as_raw().as_slice().into(),
    };
    static CLIP: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);
    let mut guard = CLIP.lock().map_err(err)?;
    if guard.is_none() {
        *guard = Some(arboard::Clipboard::new().map_err(err)?)
    }
    guard.as_mut().unwrap().set_image(image).map_err(err)
}
fn font_info(out: &mut Report, data: &[u8]) -> R<()> {
    let face = ttf_parser::Face::parse(data, 0).map_err(err)?;
    let mut chars = BTreeSet::new();
    if let Some(cmap) = face.tables().cmap {
        for table in cmap.subtables.into_iter().filter(|t| t.is_unicode()) {
            table.codepoints(|n| {
                if let Some(c) = char::from_u32(n)
                    && !c.is_control()
                    && table.glyph_index(n).is_some()
                {
                    chars.insert(c);
                }
            });
        }
    }
    out.add(
        "",
        format!(
            "{:?} · {} · {} glyphs · {} Unicode",
            face.style(),
            face.weight().to_number(),
            face.number_of_glyphs(),
            chars.len()
        ),
    );
    for (lang, sample) in [
        ("EN", "abcdefghijklmnopqrstuvwxyz"),
        ("RU", "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"),
        ("UK", "іїєґ"),
        ("DE", "äöüß"),
        ("FR", "éèàçœ"),
        ("ES", "áéíóúñ"),
        ("AR", "العربية"),
        ("ZH", "中文汉字"),
        ("JA", "あいうえお"),
    ] {
        out.add(
            "",
            format!(
                "{lang} · {}/{}   {sample}",
                sample.chars().filter(|c| chars.contains(c)).count(),
                sample.chars().count()
            ),
        )
    }
    for chunk in chars.into_iter().collect::<Vec<_>>().chunks(72) {
        out.add(
            "",
            format!(
                "U+{:04X}   {}",
                chunk[0] as u32,
                chunk.iter().collect::<String>()
            ),
        )
    }
    Ok(())
}
impl Request {
    pub(super) fn inspect_resources(&self, chosen: Option<PathBuf>) -> R<Report> {
        let mut out = Report::default();
        let read = |p: &str| bytes(&self.path, &self.edits, p);
        let p = &self.p;
        let Output::Library(lib) = &*self.lib else {
            return Err("Missing library".into());
        };
        if matches!(
            self.mode,
            FolderReplace | FillMissing | TranslationDiff | AssetDiff
        ) && fingerprint(&self.path, &self.stop)? != self.digest
        {
            return Err("APK changed".into());
        }
        if matches!(self.mode, FolderReplace | TranslationDiff | AssetDiff) && chosen.is_none() {
            return Ok(out);
        }
        let mut budget = 128u64 << 20;
        checked(&self.stop)?;
        match self.mode {
            AssetDiff | TranslationDiff => {
                let other = chosen.ok_or("APK")?;
                let left = names(&self.path)?;
                let right = names(&other)?;
                let empty = Changes::default();
                if self.mode == AssetDiff {
                    let a = bundle::manifest(&self.path, &self.edits, &left, &self.stop)?;
                    let b = bundle::manifest(&other, &empty, &right, &self.stop)?;
                    compare(&mut out, "", &a, &b);
                } else {
                    for k in left.union(&right).filter(|p| locales::candidate(p)) {
                        checked(&self.stop)?;
                        if budget == 0 || out.rows.len() >= 10000 {
                            out.partial = true;
                            break;
                        }
                        let mut get = |present: bool, path: &Path, edits: &Changes| -> R<_> {
                            if !present {
                                return Ok(BTreeMap::new());
                            }
                            let data = bytes(path, edits, k)?;
                            budget = budget.saturating_sub(data.len() as u64);
                            values(k, &data)
                        };
                        match (
                            get(left.contains(k), &self.path, &self.edits),
                            get(right.contains(k), &other, &empty),
                        ) {
                            (Ok(a), Ok(b)) => compare(&mut out, k, &a, &b),
                            _ => {
                                out.partial = true;
                                out.add("", format!("⚠ {k}"))
                            }
                        }
                    }
                }
            }
            FontInfo => font_info(&mut out, &read(p)?)?,
            CopyImage => {
                copy_image(&read(p)?)?;
                out.add("", format!("✓ {p}"))
            }
            ImageInfo => {
                let data = read(p)?;
                let mut decoder = ::image::ImageReader::new(Cursor::new(&data))
                    .with_guessed_format()
                    .map_err(err)?
                    .into_decoder()
                    .map_err(err)?;
                let (x, y) = decoder.dimensions();
                out.add(
                    "",
                    format!(
                        "{x} × {y} · {:?} · α {}",
                        decoder.color_type(),
                        decoder.color_type().has_alpha()
                    ),
                );
                out.add(
                    "",
                    format!(
                        "ICC · {}",
                        decoder
                            .icc_profile()
                            .map_err(err)?
                            .map_or_else(|| "—".into(), |v| size(v.len() as u64))
                    ),
                );
                let mut zip =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                let f = zip.by_name(p).map_err(err)?;
                out.add(
                    "",
                    format!(
                        "APK · {} → {} · ZIP {:.1}%",
                        size(f.size()),
                        size(f.compressed_size()),
                        100. * f.compressed_size() as f64 / f.size().max(1) as f64
                    ),
                );
            }
            Densities => {
                let base = bundle::variants(p);
                for f in &lib.files {
                    if bundle::variants(&f.path) != base {
                        continue;
                    }
                    checked(&self.stop)?;
                    if out.rows.len() >= 24 {
                        out.partial = true;
                        break;
                    }
                    let img = assets::image(&read(&f.path)?)?;
                    let scale = if f.path == base {
                        "1x"
                    } else {
                        f.path.rsplit('/').nth(1).unwrap_or("")
                    };
                    out.add(
                        &f.path,
                        format!("{scale} · {}×{}", img.width(), img.height()),
                    );
                    let thumb = img.thumbnail(180, 180).into_rgba8();
                    out.thumbs.insert(
                        f.path.clone(),
                        Handle::from_rgba(thumb.width(), thumb.height(), thumb.into_raw()),
                    );
                }
            }
            FolderReplace | FillMissing => {
                let folder = chosen.map(|d| d.canonicalize().map_err(err)).transpose()?;
                let mut edits = self.edits.clone();
                let source = if self.mode == FillMissing {
                    if !locales::candidate(p) {
                        return Err("Select a JSON or ARB locale".into());
                    }
                    let data = read(p)?;
                    Some((
                        serde_json::from_slice(&data).map_err(err)?,
                        values(p, &data)?,
                    ))
                } else {
                    None
                };
                for f in &lib.files {
                    checked(&self.stop)?;
                    let k = &f.path;
                    let (op, summary) = if let Some((doc, fields)) = &source {
                        if k == p
                            || !locales::candidate(k)
                            || Path::new(k).parent() != Path::new(p).parent()
                            || Path::new(k).extension() != Path::new(p).extension()
                        {
                            continue;
                        }
                        let Some((text, count)) = fill(doc, fields, &read(k)?)? else {
                            continue;
                        };
                        (assets::Op::Text(text), format!("+{count}"))
                    } else {
                        if !(assets::replaceable(k) || assets::editable(k) && assets::text(k))
                            || !k.starts_with("assets/") && !k.starts_with("res/")
                        {
                            continue;
                        }
                        finish::safe_path(k)?;
                        let root = folder.as_ref().ok_or("Folder")?;
                        let file = root.join(k);
                        if !file.is_file() {
                            continue;
                        }
                        let file = file.canonicalize().map_err(err)?;
                        if !file.starts_with(root) {
                            return Err(k.clone());
                        }
                        let n = file.metadata().map_err(err)?.len();
                        budget = budget.checked_sub(n).ok_or("128 MiB")?;
                        (
                            if assets::text(k) {
                                assets::Op::Text(assets::decode(&assets::bounded(
                                    File::open(file).map_err(err)?,
                                )?)?)
                            } else {
                                assets::Op::Replace(file)
                            },
                            format!("{} → {}", size(f.unpacked), size(n)),
                        )
                    };
                    edits = assets::change(&self.path, k, edits, op, &self.digest)
                        .map_err(|e| format!("{k} · {e}"))?;
                    if edits.get(k) != self.edits.get(k) {
                        out.add(k, format!("{summary} · {k}"))
                    }
                    if out.rows.len() >= 10000 {
                        return Err("10000 files".into());
                    }
                }
                if edits != self.edits {
                    out.changes = Some(edits)
                }
            }
            Content => {
                if self.find.trim().is_empty() {
                    return Ok(out);
                }
                let mut zip =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                for f in &lib.files {
                    let k = &f.path;
                    if !assets::text(k) {
                        continue;
                    }
                    checked(&self.stop)?;
                    self.progress.fetch_add(1, Ordering::Relaxed);
                    let n = self.edits.get(k).map_or(f.unpacked, |v| v.len() as u64);
                    if n > budget || n > 4 << 20 {
                        out.partial = true;
                        continue;
                    }
                    budget -= n;
                    let data = if let Some(v) = self.edits.get(k) {
                        v.as_ref().clone()
                    } else {
                        assets::bounded(zip.by_name(k).map_err(err)?)?
                    };
                    let Ok(text) = assets::decode(&data) else {
                        out.partial = true;
                        continue;
                    };
                    for (i, line) in text.lines().enumerate() {
                        if let Some((at, _)) = line.match_indices(&self.find).next() {
                            if out.rows.len() >= 10000 {
                                out.partial = true;
                                return Ok(out);
                            }
                            out.hits.insert(out.rows.len(), i);
                            out.add(
                                k,
                                format!("{}:{}   {}", short(k, 80), i + 1, short(&line[at..], 120)),
                            );
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok(out)
    }
}
