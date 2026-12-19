use super::*;
use std::io::Read;
pub(in crate::resources) fn matches_filter(q: &str, p: &str, n: u64) -> bool {
    let name = p.to_lowercase();
    q.split_whitespace().all(|part| {
        if let Some(ext) = part.strip_prefix("ext:") {
            return name.ends_with(&format!(".{}", ext.trim_start_matches('.')));
        }
        if let Some(path) = part.strip_prefix("path:") {
            return name.contains(path);
        }
        if let Some(limit) = part.strip_prefix("size:") {
            let (num, greater) = if let Some(v) = limit.strip_prefix('>') {
                (v, true)
            } else if let Some(v) = limit.strip_prefix('<') {
                (v, false)
            } else {
                return false;
            };
            let cut = num
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(num.len());
            let factor = match &num[cut..] {
                "" | "b" => 1,
                "k" | "kb" | "kib" => 1024,
                "m" | "mb" | "mib" => 1048576,
                "g" | "gb" | "gib" => 1 << 30,
                _ => return false,
            };
            return num[..cut].parse::<f64>().is_ok_and(|v| {
                if greater {
                    n as f64 > v * factor as f64
                } else {
                    (n as f64) < v * factor as f64
                }
            });
        }
        name.contains(part)
    })
}
pub(in crate::resources) fn structured(q: &str) -> bool {
    q.split_whitespace()
        .any(|s| ["ext:", "path:", "size:"].iter().any(|v| s.starts_with(v)))
}
pub(super) fn safe_path(p: &str) -> R<()> {
    if p.contains(['\\', ':', '\0'])
        || p.split('/').any(|s| {
            matches!(s, "" | "." | "..") || s.ends_with(['.', ' ']) || {
                let v = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
                matches!(v.as_str(), "CON" | "NUL" | "PRN" | "AUX")
                    || (v.starts_with("COM") || v.starts_with("LPT"))
                        && v.len() == 4
                        && v.as_bytes()[3].is_ascii_digit()
            }
        })
    {
        return Err(format!("Invalid path: {p}"));
    }
    Ok(())
}
impl Request {
    fn folder(&self, root: &Path, out: &mut Report) -> R<()> {
        let mut zip = zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
        let mut files = self.selected.clone();
        if files.is_empty() {
            for name in zip.file_names() {
                let p = name.map_err(err)?;
                if p.starts_with(&self.find) && !p.ends_with('/') {
                    files.insert(p.to_string());
                }
            }
        }
        if files.is_empty() {
            return Err("Empty selection".into());
        }
        let mut budget = free(root)?.saturating_sub(1 << 20);
        for p in &files {
            checked(&self.stop)?;
            safe_path(&pulse_platform::project::portable_member(p))?;
            let n = if let Some(b) = self.edits.get(p) {
                b.len() as u64
            } else {
                zip.by_name(p).map_err(err)?.size()
            };
            budget = budget.checked_sub(n).ok_or("Disk full")?;
        }
        let tmp = tempfile::Builder::new()
            .prefix("PulseAPK-resources-")
            .tempdir_in(root)
            .map_err(err)?;
        let mut buf = vec![0; 65536];
        for p in &files {
            checked(&self.stop)?;
            let dest = tmp
                .path()
                .join(pulse_platform::project::portable_member(p).as_ref());
            std::fs::create_dir_all(dest.parent().ok_or("Folder")?).map_err(err)?;
            let mut f = File::create_new(dest).map_err(err)?;
            let mut reader: Box<dyn Read + '_> = if let Some(data) = self.edits.get(p) {
                Box::new(data.as_slice())
            } else {
                Box::new(zip.by_name(p).map_err(err)?)
            };
            loop {
                checked(&self.stop)?;
                let n = reader.read(&mut buf).map_err(err)?;
                if n == 0 {
                    break;
                }
                f.write_all(&buf[..n]).map_err(err)?;
            }
            self.progress.fetch_add(1, Ordering::Relaxed);
        }
        checked(&self.stop)?;
        out.add("", format!("{} · {}", files.len(), tmp.keep().display()));
        Ok(())
    }
    fn open_with(&self, app: &Path, out: &mut Report) -> R<()> {
        #[cfg(windows)]
        if !app
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
        {
            return Err("Select an .exe".into());
        }
        let ext = self.p.rsplit_once('.').map(|(_, v)| v).unwrap_or("bin");
        let suffix = if ext.len() <= 12 && ext.bytes().all(|c| c.is_ascii_alphanumeric()) {
            format!(".{ext}")
        } else {
            ".bin".into()
        };
        let mut tmp = tempfile::Builder::new()
            .prefix("PulseAPK-")
            .suffix(&suffix)
            .tempfile()
            .map_err(err)?;
        tmp.write_all(&bytes(&self.path, &self.edits, &self.p)?)
            .map_err(err)?;
        let path = tmp.into_temp_path();
        checked(&self.stop)?;
        #[cfg(target_os = "macos")]
        let ok = std::process::Command::new("open")
            .arg("-a")
            .arg(app)
            .arg(&path)
            .status()
            .map_err(err)?
            .success();
        #[cfg(not(target_os = "macos"))]
        let ok = {
            std::process::Command::new(app)
                .arg(&path)
                .spawn()
                .map_err(err)?;
            true
        };
        if !ok {
            return Err(err(app.display()));
        }
        out.add("", format!("{} · {}", app.display(), path.display()));
        out.external = Some(Arc::new(path));
        Ok(())
    }
    pub(super) fn finish(&self, chosen: Option<PathBuf>) -> R<Report> {
        checked(&self.stop)?;
        let mut out = Report::default();
        let Output::Library(lib) = self.lib.as_ref() else {
            return Err("Library".into());
        };
        match self.mode {
            SaveTree => {
                if let Some(root) = chosen {
                    if fingerprint(&self.path, &self.stop)? != self.digest {
                        return Err("APK changed".into());
                    }
                    self.folder(&root, &mut out)?
                }
            }
            OpenWith => {
                if let Some(app) = chosen {
                    self.open_with(&app, &mut out)?
                }
            }
            ByteSearch => {
                let needle = parse_hex(&self.find)?;
                let mut z =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                if let Some(data) = self.edits.get(&self.p) {
                    scan(
                        data.as_slice(),
                        &needle,
                        &self.stop,
                        &mut out,
                        &self.progress,
                    )?
                } else {
                    scan(
                        z.by_name(&self.p).map_err(err)?,
                        &needle,
                        &self.stop,
                        &mut out,
                        &self.progress,
                    )?
                }
            }
            Families => {
                if !lib
                    .files
                    .iter()
                    .any(|f| f.path == "assets/flutter_assets/FontManifest.json")
                {
                    return Ok(out);
                }
                let key = format!("{ROOT}FontManifest.json");
                let families: Vec<serde_json::Value> =
                    serde_json::from_slice(&bytes(&self.path, &self.edits, &key)?).map_err(err)?;
                for family in families {
                    let name = family["family"].as_str().unwrap_or("?");
                    for font in family["fonts"].as_array().into_iter().flatten() {
                        checked(&self.stop)?;
                        let Some(asset) = font["asset"].as_str() else {
                            continue;
                        };
                        let p = format!("{ROOT}{asset}");
                        if out.full() {
                            out.partial = true;
                            return Ok(out);
                        }
                        out.add(
                            &p,
                            format!(
                                "{name} · {} · {} · {asset}",
                                font["weight"].as_u64().unwrap_or(400),
                                font["style"].as_str().unwrap_or("normal")
                            ),
                        );
                        if out.rows.len() > self.page
                            && out.rows.len() <= self.page + PAGE
                            && let Ok(data) = bytes(&self.path, &self.edits, &p)
                            && let Ok(img) = extra::sample(&data, &self.find, &self.value)
                        {
                            out.thumbs.insert(p, img);
                        }
                    }
                }
            }
            Compatibility => {
                for (p, title) in [
                    (BIN, "AssetManifest.bin"),
                    (JSON, "AssetManifest.json"),
                    (
                        "assets/flutter_assets/FontManifest.json",
                        "FontManifest.json",
                    ),
                    ("assets/flutter_assets/kernel_blob.bin", "Kernel"),
                ] {
                    if lib.files.iter().any(|f| f.path == p) {
                        out.add(p, format!("✓ {title}"))
                    }
                }
                let names = lib.files.iter().map(|f| f.path.clone()).collect();
                match bundle::manifest(&self.path, &self.edits, &names, &self.stop) {
                    Ok(entries) => {
                        let missing: BTreeSet<_> = entries
                            .values()
                            .flatten()
                            .filter(|p| !names.contains(*p))
                            .collect();
                        out.add(
                            "",
                            format!("AssetManifest · {}   ⚠ {}", entries.len(), missing.len()),
                        );
                        for p in missing {
                            out.add("", format!("⚠ {p}"));
                        }
                    }
                    Err(e) => {
                        checked(&self.stop)?;
                        out.partial = true;
                        out.add("", format!("⚠ AssetManifest · {e}"));
                    }
                }
                let mut apk =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                let mut abis = BTreeMap::<&str, (usize, bool, bool)>::new();
                for f in &lib.files {
                    if let Some((abi, name)) =
                        f.path.strip_prefix("lib/").and_then(|v| v.split_once('/'))
                        && name.ends_with(".so")
                    {
                        let info = abis.entry(abi).or_default();
                        info.0 += 1;
                        info.1 |= name == "libflutter.so";
                        info.2 |= name == "libapp.so";
                    }
                }
                let kernel = names.contains("assets/flutter_assets/kernel_blob.bin");
                for (abi, (count, engine, app)) in abis {
                    let mark = |present| if present { "✓" } else { "—" };
                    out.add(
                        "",
                        format!(
                            "ABI · {abi} · {count} ELF · {} libflutter.so · {} libapp.so{}",
                            mark(engine),
                            mark(app),
                            if engine && !app && !kernel {
                                " ⚠"
                            } else {
                                ""
                            }
                        ),
                    );
                }
                let mut counts = [0usize; 3];
                let mut budget = 16u64 << 20;
                for f in &lib.files {
                    let k = &f.path;
                    checked(&self.stop)?;
                    if group(9, k) {
                        counts[match access(k) {
                            "AssetEditable" => 0,
                            "AssetReplace" => 1,
                            _ => 2,
                        }] += 1;
                    }
                    if (k.starts_with("lib/arm64-v8a/") || k.starts_with("lib/x86_64/"))
                        && k.ends_with(".so")
                    {
                        let mut entry = apk.by_name(k).map_err(err)?;
                        if entry.compression() == zip::CompressionMethod::Stored
                            && let Some(offset) = entry.data_start()
                            && !offset.is_multiple_of(16384)
                        {
                            out.add(k, format!("⚠ ZIP · {k} · {offset} % 16 KiB ≠ 0"));
                        }
                        let mut buf = Vec::new();
                        let n = entry
                            .by_ref()
                            .take(budget.min(65536))
                            .read_to_end(&mut buf)
                            .map_err(err)?;
                        budget -= n as u64;
                        let status = match load_alignment(&buf) {
                            Some(n) if n < 16384 => format!("⚠ ELF PT_LOAD {n} < 16 KiB"),
                            Some(_) => "✓ ELF PT_LOAD ≥ 16 KiB".into(),
                            None => {
                                out.partial = true;
                                "ELF PT_LOAD ?".into()
                            }
                        };
                        out.add(k, format!("{status} · {k} · {}", size(f.unpacked)));
                        continue;
                    }
                    if !group(9, k) {
                        continue;
                    }
                    if k.ends_with("libapp.so") || k.ends_with("libflutter.so") {
                        out.add(k, format!("ELF · {k} · {}", size(f.unpacked)))
                    }
                }
                if !names.contains(BIN) && !names.contains(JSON) {
                    out.add("", "⚠ AssetManifest.bin / AssetManifest.json")
                }
                let mut req = self.clone();
                req.mode = Duplicates;
                let duplicates = req.run(None)?;
                let paths = duplicates
                    .rows
                    .iter()
                    .filter(|(p, _)| p.starts_with(ROOT))
                    .collect::<Vec<_>>();
                out.add("", format!("Flutter · SHA-256 · × {}", paths.len()));
                for (p, _) in paths {
                    out.add(p, format!("≡ {p}"))
                }
                out.partial |= duplicates.partial;
                out.cards = counts.iter().map(usize::to_string).collect();
                match inspect::validate_edits(&self.path, &self.edits) {
                    Ok(()) => out.add("", "✓ Δ"),
                    Err(e) => out.add("", format!("⚠ {e}")),
                }
            }
            _ => unreachable!(),
        }
        Ok(out)
    }
}
// Inspect the ELF64 little-endian program headers only. No native code is loaded.
fn load_alignment(data: &[u8]) -> Option<u64> {
    let word = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?));
    let half =
        |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize);
    if !data.starts_with(b"\x7fELF\x02\x01") {
        return None;
    }
    let start = usize::try_from(word(32)?).ok()?;
    let stride = half(54)?;
    let count = half(56)?;
    if stride < 56 || start.checked_add(stride * count)? > data.len() {
        return None;
    }
    let mut min = None;
    for i in 0..count {
        let at = start + stride * i;
        if data[at..at + 4] == [1, 0, 0, 0] {
            let align = word(at + 48)?;
            if !align.is_power_of_two() || word(at + 8)? % align != word(at + 16)? % align {
                return None;
            }
            min = Some(min.map_or(align, |x: u64| x.min(align)));
        }
    }
    min
}

#[test]
fn elf_alignment_is_bounded() {
    let mut data = [0u8; 120];
    data[..6].copy_from_slice(b"\x7fELF\x02\x01");
    data[32] = 64;
    data[54] = 56;
    data[56] = 1;
    data[64] = 1;
    data[113] = 16;
    assert_eq!(load_alignment(&data), Some(4096));
    data[113] = 64;
    assert_eq!(load_alignment(&data), Some(16384));
    assert_eq!(load_alignment(&data[..119]), None);
    data[32..40].fill(255);
    assert_eq!(load_alignment(&data), None);
}

fn parse_hex(s: &str) -> R<Vec<u8>> {
    let v = s.split_whitespace().collect::<String>();
    if v.is_empty()
        || v.len() > 1024
        || !v.len().is_multiple_of(2)
        || !v.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("HEX · DE AD BE EF".into());
    }
    (0..v.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&v[i..i + 2], 16).map_err(err))
        .collect()
}
fn scan(
    mut r: impl Read,
    needle: &[u8],
    stop: &Control,
    out: &mut Report,
    progress: &AtomicU64,
) -> R<()> {
    let mut buf = vec![0; 65536 + needle.len()];
    let mut start = 0;
    let mut pos = 0usize;
    loop {
        checked(stop)?;
        let n = r.read(&mut buf[start..]).map_err(err)?;
        if n == 0 {
            break;
        }
        let end = start + n;
        for (i, _) in buf[..end]
            .windows(needle.len())
            .enumerate()
            .filter(|(_, s)| *s == needle)
        {
            let slice = &buf[i..end.min(i + 32)];
            let ascii = slice
                .iter()
                .map(|b| {
                    if b.is_ascii_graphic() {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect::<String>();
            let hex = slice
                .iter()
                .map(|v| format!("{v:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            out.add("", format!("{:08X}   {hex}   {ascii}", pos + i));
            if out.full() {
                out.partial = true;
                return Ok(());
            }
        }
        start = end.min(needle.len() - 1);
        pos += end - start;
        buf.copy_within(end - start..end, 0);
        progress.fetch_add(n as u64, Ordering::Relaxed);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Selection {
    pub cursor: iced::Point,
    pub start: Option<iced::Point>,
    pub end: Option<iced::Point>,
}
impl Selection {
    pub(super) fn bounds(self) -> Option<[f32; 4]> {
        let (a, b) = (self.start?, self.end?);
        Some([
            a.x.min(b.x),
            a.y.min(b.y),
            (b.x - a.x).abs(),
            (b.y - a.y).abs(),
        ])
    }
    pub(super) fn region(self, (w, h): (u32, u32)) -> Option<String> {
        let [x, y, dx, dy] = self.bounds()?;
        let (x, y) = ((x * w as f32) as u32, (y * h as f32) as u32);
        let width = ((dx * w as f32).round() as u32).min(w.saturating_sub(x));
        let height = ((dy * h as f32).round() as u32).min(h.saturating_sub(y));
        (width > 0 && height > 0).then(|| format!("{x},{y},{width},{height}"))
    }
}
fn scroll_image(content: Element<'static, Msg>) -> Element<'static, Msg> {
    scrollable(content)
        .direction(iced::widget::scrollable::Direction::Both {
            vertical: Default::default(),
            horizontal: Default::default(),
        })
        .width(Fill)
        .height(Fill)
        .into()
}
pub(super) fn zoom_image(handle: Handle, scale: u16) -> Element<'static, Msg> {
    iced::widget::responsive(move |size| {
        let factor = scale as f32 / 100.;
        let img = iced::widget::image(handle.clone())
            .width((size.width * factor).max(1.))
            .height((size.height * factor).max(1.));
        scroll_image(
            container(img)
                .center_x(size.width * factor.max(1.))
                .center_y(size.height * factor.max(1.))
                .into(),
        )
    })
    .into()
}
pub(super) fn picture(w: &Work) -> Element<'static, Msg> {
    use iced::widget::{image, mouse_area, responsive, stack};
    let before = w.report.images[0].clone();
    let dims = w.report.dims;
    let other = w.report.images.get(1).cloned();
    let divider = w.divider.clamp(0.01, 0.99);
    let bounds = w.region.bounds();
    let show = other.is_some();
    let factor = if show {
        w.scale.clamp(25, 500) as f32 / 100.
    } else {
        1.
    };
    responsive(move |size| {
        let scale =
            factor * (size.width / dims.0.max(1) as f32).min(size.height / dims.1.max(1) as f32);
        let width = (dims.0 as f32 * scale).max(1.);
        let height = (dims.1 as f32 * scale).max(1.);
        let mut layers = stack![
            image(before.clone())
                .width(width)
                .height(height)
                .content_fit(iced::ContentFit::Fill)
        ];
        if let Some(h) = &other {
            let cut = ((dims.0 as f32 * divider).round() as u32).clamp(1, dims.0);
            layers = layers.push(
                image(h.clone())
                    .crop(iced::Rectangle {
                        x: 0,
                        y: 0,
                        width: cut,
                        height: dims.1,
                    })
                    .width(width * divider)
                    .height(height)
                    .content_fit(iced::ContentFit::Fill),
            );
            layers = layers.push(
                container(
                    container(space().width(2).height(height)).style(|t: &Theme| {
                        container::Style::default().background(t.palette().primary)
                    }),
                )
                .padding(iced::Padding::default().left(width * divider)),
            );
        } else if let Some([x, y, dx, dy]) = bounds {
            layers = layers.push(
                container(
                    container(space().width(width * dx).height(height * dy)).style(|t: &Theme| {
                        container::Style::default()
                            .background(t.palette().primary.scale_alpha(0.17))
                            .border(iced::Border::default().width(2).color(t.palette().primary))
                    }),
                )
                .padding(iced::Padding::default().left(x * width).top(y * height)),
            );
        }
        let area = mouse_area(layers.width(width).height(height))
            .interaction(if show {
                iced::mouse::Interaction::ResizingHorizontally
            } else {
                iced::mouse::Interaction::Crosshair
            })
            .on_move(move |pt| {
                send(Cmd::Pointer(iced::Point::new(
                    (pt.x / width).clamp(0., 1.),
                    (pt.y / height).clamp(0., 1.),
                )))
            })
            .on_press(send(Cmd::Drag(true)))
            .on_release(send(Cmd::Drag(false)))
            .on_exit(send(Cmd::Drag(false)));
        if show {
            scroll_image(
                container(area)
                    .center_x(width.max(size.width))
                    .center_y(height.max(size.height))
                    .into(),
            )
        } else {
            container(area).center(Fill).into()
        }
    })
    .into()
}
