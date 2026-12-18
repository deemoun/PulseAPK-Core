use super::*;
use std::io::{Cursor, Read};
pub(super) fn stamp(p: &Path) -> Option<(std::time::SystemTime, u64)> {
    let m = p.symlink_metadata().ok()?;
    if !m.is_file() {
        return None;
    }
    Some((m.modified().ok()?, m.len()))
}
#[cfg(unix)]
pub(in crate::resources) fn free(p: &Path) -> R<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(err)?;
    let mut stat = std::mem::MaybeUninit::uninit();
    // SAFETY: the name is NUL-terminated and stat is read only on success.
    let stat = unsafe {
        if libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) != 0 {
            return Err(err(std::io::Error::last_os_error()));
        }
        stat.assume_init()
    };
    #[allow(clippy::unnecessary_cast)]
    Ok((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}
#[cfg(windows)]
pub(in crate::resources) fn free(p: &Path) -> R<u64> {
    use std::os::windows::ffi::OsStrExt;
    let name: Vec<_> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0;
    // SAFETY: the path is terminated, remaining outputs are optional.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            name.as_ptr(),
            &mut n,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(err(std::io::Error::last_os_error()));
    }
    Ok(n)
}
fn handle(img: ::image::DynamicImage) -> Handle {
    let buf = img.thumbnail(1100, 760).to_rgba8();
    Handle::from_rgba(buf.width(), buf.height(), buf.into_raw())
}
fn transform(input: &[u8], ops: &str, crop: &str) -> R<Vec<u8>> {
    use ::image::{ImageFormat, imageops::FilterType};
    let fmt = ::image::guess_format(input).map_err(err)?;
    let mut img = assets::image(input)?;
    if !crop.trim().is_empty() {
        let nums = crop
            .split(',')
            .map(|v| v.trim().parse::<u32>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        let &[x, y, w, h] = nums.as_slice() else {
            return Err("x,y,w,h".into());
        };
        if w == 0
            || h == 0
            || x > img.width()
            || y > img.height()
            || w > img.width() - x
            || h > img.height() - y
        {
            return Err("x,y,w,h".into());
        }
        img = img.crop_imm(x, y, w, h)
    }
    for op in ops.split_whitespace().take(17) {
        img = match op {
            "90" => img.rotate90(),
            "180" => img.rotate180(),
            "270" => img.rotate270(),
            "↔" => img.fliph(),
            "↕" => img.flipv(),
            _ => {
                let (w, h) = op.split_once('x').ok_or("WxH")?;
                let (w, h) = (
                    w.parse::<u32>().map_err(err)?,
                    h.parse::<u32>().map_err(err)?,
                );
                if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16000000 {
                    return Err("WxH ≤ 16 MP".into());
                }
                img.resize_exact(w, h, FilterType::Triangle)
            }
        }
    }
    if ops.split_whitespace().count() > 16 {
        return Err("≤ 16".into());
    }
    if fmt == ImageFormat::Jpeg {
        img = img.to_rgb8().into()
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, fmt).map_err(err)?;
    Ok(out.into_inner())
}
pub(super) fn sample(data: &[u8], s: &str, px: &str) -> R<Handle> {
    use ab_glyph::{Font as _, FontRef, ScaleFont, point};
    let f = FontRef::try_from_slice(data).map_err(err)?;
    let f = f.as_scaled(px.parse::<u16>().unwrap_or(48).clamp(8, 180) as f32);
    let mut img = ::image::RgbaImage::from_pixel(1100, 240, ::image::Rgba([250, 250, 250, 255]));
    let mut x = 12.;
    let mut last = None;
    for c in s.chars().take(256) {
        let mut g = f.scaled_glyph(c);
        if let Some(a) = last {
            x += f.kern(a, g.id)
        }
        g.position = point(x, 120. - f.height() / 2. + f.ascent());
        last = Some(g.id);
        x += f.h_advance(g.id);
        if let Some(out) = f.outline_glyph(g) {
            let min = out.px_bounds().min;
            out.draw(|i, j, v| {
                if let Some(p) = img.get_pixel_mut_checked(
                    (min.x as i32 + i as i32) as u32,
                    (min.y as i32 + j as i32) as u32,
                ) {
                    let k = (250. - 225. * v) as u8;
                    *p = ::image::Rgba([k, k, k, 255])
                }
            })
        }
        if x > 1100. {
            break;
        }
    }
    Ok(Handle::from_rgba(1100, 240, img.into_raw()))
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Translation {
    path: String,
    key: String,
    value: String,
}
fn transfer(path: &Path, rows: &[Translation]) -> R<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Path")?).map_err(err)?;
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        serde_json::to_writer_pretty(&mut tmp, rows).map_err(err)?
    } else {
        let mut csv = csv::Writer::from_writer(&mut tmp);
        for r in rows {
            csv.serialize(r).map_err(err)?
        }
        csv.flush().map_err(err)?
    }
    tmp.persist_noclobber(path).map_err(err)?;
    Ok(())
}
fn receive(path: &Path) -> R<Vec<Translation>> {
    let f = File::open(path).map_err(err)?;
    if f.metadata().map_err(err)?.len() > 96 << 20 {
        return Err("96 MiB".into());
    }
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("json"))
    {
        serde_json::from_reader(f).map_err(err)
    } else {
        csv::Reader::from_reader(f)
            .deserialize()
            .collect::<Result<_, _>>()
            .map_err(err)
    }
}
impl Request {
    pub(super) fn extra(&self, file: Option<PathBuf>) -> R<Report> {
        let mut out = Report::default();
        let p = &self.p;
        checked(&self.stop)?;
        if matches!(
            self.mode,
            Transform | TranslationsIn | TranslationsOut | Diff
        ) && fingerprint(&self.path, &self.stop)? != self.digest
        {
            return Err("APK changed".into());
        }
        match self.mode {
            Transform => {
                if !image_file(p) {
                    return Err(p.clone());
                }
                let old = bytes(&self.path, &self.edits, p)?;
                if self.find.trim().is_empty() && self.value.trim().is_empty() {
                    let img = assets::image(&old)?;
                    out.add(
                        "",
                        format!(
                            "{} × {} · {}",
                            img.width(),
                            img.height(),
                            size(old.len() as u64)
                        ),
                    );
                    out.dims = (img.width(), img.height());
                    out.images.push(handle(img));
                    return Ok(out);
                }
                let data = transform(&old, &self.find, &self.value)?;
                assets::validate(p, &data, &old)?;
                let img = assets::image(&data)?;
                out.add(
                    p,
                    format!(
                        "{} × {} · {}",
                        img.width(),
                        img.height(),
                        size(data.len() as u64)
                    ),
                );
                out.images.push(handle(img));
                if data != old {
                    let mut next = self.edits.clone();
                    if next.contains_key(p) && assets::read(&self.path, p)? == data {
                        next.remove(p);
                    } else {
                        next.insert(p.clone(), Arc::new(data));
                    }
                    out.changes = Some(next)
                }
            }
            Font => out.images.push(sample(
                &bytes(&self.path, &self.edits, p)?,
                &self.find,
                &self.value,
            )?),
            Diff => {
                if let Some(path) = file {
                    self.diff(&mut out, &path)?
                }
            }
            Gallery => {
                let Output::Library(lib) = self.lib.as_ref() else {
                    return Err("Library".into());
                };
                let mut groups = BTreeMap::<String, Vec<&str>>::new();
                for f in &lib.files {
                    if f.path.starts_with(ROOT) && image_file(&f.path) {
                        groups.entry(variants(&f.path)).or_default().push(&f.path)
                    }
                }
                let mut z =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                for (k, files) in groups {
                    for f in files {
                        if out.rows.len() >= 10000 {
                            out.partial = true;
                            return Ok(out);
                        }
                        checked(&self.stop)?;
                        self.progress.fetch_add(1, Ordering::Relaxed);
                        let name = f.trim_start_matches(ROOT);
                        out.add(
                            f,
                            if k == f {
                                name.to_owned()
                            } else {
                                format!("{}   ·   {name}", k.trim_start_matches(ROOT))
                            },
                        );
                        if out.rows.len() > self.page && out.rows.len() <= self.page + PAGE {
                            let mut entry = z.by_name(f).map_err(err)?;
                            let mut data = Vec::new();
                            if let Some(b) = self.edits.get(f) {
                                data.extend_from_slice(b)
                            } else if entry.size() <= 8 << 20 {
                                entry
                                    .by_ref()
                                    .take(8 << 20)
                                    .read_to_end(&mut data)
                                    .map_err(err)?;
                            }
                            if let Ok(img) = assets::image(&data) {
                                let b = img.thumbnail(180, 180).to_rgba8();
                                out.thumbs.insert(
                                    f.into(),
                                    Handle::from_rgba(b.width(), b.height(), b.into_raw()),
                                );
                            }
                        }
                    }
                }
            }
            TranslationsIn => {
                if let Some(path) = file {
                    let mut groups = BTreeMap::<String, BTreeMap<String, String>>::new();
                    for row in receive(&path)? {
                        if !locales::candidate(&row.path)
                            || !assets::editable(&row.path)
                            || !group(6, &row.path)
                            || row.key.split('/').any(|k| k.starts_with('@'))
                            || groups
                                .entry(row.path.clone())
                                .or_default()
                                .insert(row.key, row.value)
                                .is_some()
                        {
                            return Err(row.path);
                        }
                    }
                    let mut next = self.edits.clone();
                    let mut budget = 256usize << 20;
                    for (k, values) in groups {
                        checked(&self.stop)?;
                        self.progress.fetch_add(1, Ordering::Relaxed);
                        let old = bytes(&self.path, &self.edits, &k)?;
                        let mut obj: serde_json::Value =
                            serde_json::from_slice(&old).map_err(err)?;
                        let mut n = 0;
                        for (key, v) in values {
                            let dest = obj
                                .pointer_mut(&format!("/{key}"))
                                .filter(|x| x.is_string())
                                .ok_or_else(|| format!("{k} / {key}"))?;
                            if *dest != v {
                                *dest = v.into();
                                n += 1;
                            }
                        }
                        if n > 0 {
                            let data = serde_json::to_vec_pretty(&obj).map_err(err)?;
                            budget = budget.checked_sub(data.len()).ok_or("256 MiB")?;
                            assets::validate(&k, &data, &old)?;
                            out.add(&k, format!("{k} × {n}"));
                            next.insert(k, Arc::new(data));
                        }
                    }
                    if next.len() > 4096 {
                        return Err("Change set exceeds limit".into());
                    }
                    if !out.rows.is_empty() {
                        out.changes = Some(next)
                    }
                }
            }
            TranslationsOut | TranslateTable => self.translations(&mut out, file)?,
            _ => unreachable!(),
        }
        checked(&self.stop)?;
        Ok(out)
    }
    fn translations(&self, out: &mut Report, file: Option<PathBuf>) -> R<()> {
        let Output::Library(lib) = self.lib.as_ref() else {
            return Err("Library".into());
        };
        let mut z = zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
        let mut rows = Vec::new();
        let mut by_file = BTreeMap::new();
        let mut budget = 64usize << 20;
        for f in &lib.files {
            checked(&self.stop)?;
            self.progress.fetch_add(1, Ordering::Relaxed);
            let p = &f.path;
            if !locales::candidate(p) || !assets::editable(p) {
                continue;
            }
            if self.edits.get(p).map_or(f.unpacked, |b| b.len() as u64) > 16 << 20 {
                out.partial = true;
                continue;
            }
            let data = if let Some(b) = self.edits.get(p) {
                b.as_ref().clone()
            } else {
                assets::bounded(z.by_name(p).map_err(err)?)?
            };
            let Ok(s) = std::str::from_utf8(&data) else {
                out.partial = true;
                continue;
            };
            if self.mode == TranslateTable
                && serde_json::from_str::<serde_json::Value>(s).is_ok_and(|v| v.is_object())
            {
                by_file.entry(p.clone()).or_insert_with(BTreeMap::new);
            }
            for cell in assets::fields(p, s) {
                budget = budget
                    .checked_sub(p.len() + cell.name.len() + cell.text.len() + 128)
                    .ok_or("64 MiB")?;
                if self.mode == TranslationsOut {
                    rows.push(Translation {
                        path: p.clone(),
                        key: cell.name,
                        value: cell.text,
                    })
                } else {
                    by_file
                        .entry(p.clone())
                        .or_insert_with(BTreeMap::new)
                        .insert(cell.name, cell.text);
                }
            }
        }
        if self.mode == TranslationsOut {
            if let Some(dest) = file {
                checked(&self.stop)?;
                transfer(&dest, &rows)?;
                out.add("", format!("{} · {}", dest.display(), rows.len()))
            }
            return Ok(());
        }
        let mut files = by_file
            .keys()
            .filter(|p| {
                self.find.is_empty()
                    || p.contains(&self.find)
                    || !self.value.is_empty() && p.contains(&self.value)
            })
            .cloned()
            .collect::<Vec<_>>();
        files.sort_by_key(|k| {
            (
                !self.find.is_empty() && !k.contains(&self.find),
                !k.ends_with(".arb"),
            )
        });
        if files.is_empty() {
            return Ok(());
        }
        let mut header = vec!["Key".into()];
        header.extend(files.iter().cloned());
        out.table.push(header);
        let keys = files
            .iter()
            .flat_map(|p| by_file[p].keys())
            .collect::<BTreeSet<_>>();
        out.coverage = files
            .iter()
            .map(|p| {
                (
                    by_file[p].values().filter(|v| !v.trim().is_empty()).count(),
                    keys.len(),
                )
            })
            .collect();
        let limit = (200_000 / files.len()).min(10000);
        out.partial |= keys.len() > limit;
        for k in keys.into_iter().take(limit) {
            checked(&self.stop)?;
            let mut row = vec![k.clone()];
            for f in &files {
                if by_file[f].get(k).is_none_or(|v| v.trim().is_empty()) {
                    out.gaps.insert((out.table.len(), row.len()));
                }
                row.push(
                    by_file[f]
                        .get(k)
                        .map_or_else(|| "⚠ —".into(), |v| short(v, 240)),
                )
            }
            out.table.push(row);
        }
        Ok(())
    }

    fn diff(&self, out: &mut Report, path: &Path) -> R<()> {
        let open = |p: &Path| zip::ZipArchive::new(File::open(p).map_err(err)?).map_err(err);
        out.other_apk = Some(path.to_path_buf());
        let mut a = open(&self.path)?;
        let mut b = open(path)?;
        let names = a
            .file_names()
            .chain(b.file_names())
            .filter_map(|s| s.ok().map(|v| v.to_string()))
            .collect::<BTreeSet<_>>();
        for p in names {
            checked(&self.stop)?;
            self.progress.fetch_add(1, Ordering::Relaxed);
            if !(p.starts_with("res/")
                || p.starts_with("assets/")
                || p == "AndroidManifest.xml"
                || p == "resources.arsc")
            {
                continue;
            }
            let (mut l, mut r) = match (a.by_name(&p), b.by_name(&p)) {
                (Ok(l), Ok(r)) => (l, r),
                (Err(zip::result::ZipError::FileNotFound), Ok(_)) => {
                    out.add("", format!("+ {p}"));
                    continue;
                }
                (Ok(_), Err(zip::result::ZipError::FileNotFound)) => {
                    out.add(&p, format!("- {p}"));
                    continue;
                }
                _ => return Err(p),
            };
            if l.size() == r.size() && l.crc32() == r.crc32() && !self.edits.contains_key(&p) {
                continue;
            }
            if assets::text(&p)
                && l.size().max(r.size()) <= 1 << 20
                && self.edits.get(&p).is_none_or(|d| d.len() <= 1 << 20)
            {
                let left = if let Some(v) = self.edits.get(&p) {
                    v.as_ref().clone()
                } else {
                    assets::bounded(&mut l)?
                };
                let right = assets::bounded(&mut r)?;
                if left == right {
                    continue;
                }
                out.add(&p, format!("Δ {p}"));
                if let (Ok(x), Ok(y)) = (assets::decode(&left), assets::decode(&right)) {
                    for change in similar::TextDiff::configure()
                        .timeout(std::time::Duration::from_millis(80))
                        .diff_lines(&x, &y)
                        .iter_all_changes()
                    {
                        checked(&self.stop)?;
                        if change.tag() != similar::ChangeTag::Equal {
                            let n = change.old_index().or(change.new_index()).unwrap_or(0) + 1;
                            out.add(
                                &p,
                                format!("{} {n}  {}", change.tag(), short(change.value(), 200)),
                            );
                            if out.rows.len() >= 10000 {
                                out.partial = true;
                                break;
                            }
                        }
                    }
                }
            } else {
                if assets::text(&p) {
                    out.partial = true
                }
                out.add(
                    &p,
                    format!(
                        "Δ {p}  {} → {}",
                        size(self.edits.get(&p).map_or(l.size(), |v| v.len() as u64)),
                        size(r.size())
                    ),
                )
            }
            if out.rows.len() >= 10000 {
                out.partial = true;
                break;
            }
        }
        let mut summary = |path: &Path| -> R<BTreeSet<String>> {
            checked(&self.stop)?;
            let mut apk = pulse_inspect::PulseInspect::builder()
                .memory_limit_mb(192)
                .cancellation(self.stop.clone())
                .open(path)
                .map_err(err)?;
            if !apk.entries().iter().any(|e| e.path.starts_with(ROOT)) {
                return Ok(Default::default());
            }
            let info = apk.flutter(true).map_err(err)?;
            let names = apk
                .entries()
                .iter()
                .map(|f| f.path.clone())
                .collect::<BTreeSet<_>>();
            let mut keys = info
                .packages
                .into_keys()
                .map(|v| format!("Package {v}"))
                .collect::<BTreeSet<_>>();
            keys.extend(
                info.plugins
                    .into_values()
                    .flatten()
                    .map(|v| format!("Plugin? {v}")),
            );
            keys.extend(
                bundle::licenses(path, &names)
                    .into_keys()
                    .map(|v| format!("Package {v}")),
            );
            let mut details = Report::default();
            bundle::registrations(&mut apk, &names, &self.stop, &mut details)?;
            keys.extend(
                details
                    .rows
                    .into_iter()
                    .map(|(_, s)| s.split(" · classes").next().unwrap_or(&s).to_owned()),
            );
            out.partial |= details.partial;
            Ok(keys)
        };
        let first = summary(&self.path)?;
        let second = summary(path)?;
        for k in first.symmetric_difference(&second).take(1000) {
            out.rows.insert(
                0,
                (
                    String::new(),
                    format!("{} {k}", if first.contains(k) { "-" } else { "+" }),
                ),
            )
        }
        Ok(())
    }
}

/// Preflight large members without buffering non-matches. Preserve cross-block hits.
pub(super) fn contains(mut reader: impl Read, needle: &str, stop: &Control) -> R<bool> {
    if needle.is_empty() || needle.len() > 65536 {
        return Ok(true);
    }
    let matcher = regex::bytes::Regex::new(&regex::escape(needle)).map_err(err)?;
    let overlap = needle.len() - 1;
    let mut data = vec![0; 65536 + overlap];
    let mut start = 0;
    loop {
        checked(stop)?;
        let n = reader.read(&mut data[start..]).map_err(err)?;
        if n == 0 {
            return Ok(false);
        }
        let end = start + n;
        if matcher.is_match(&data[..end]) {
            return Ok(true);
        }
        start = end.min(overlap);
        data.copy_within(end - start..end, 0)
    }
}
