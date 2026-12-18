//! Resource reports built on the current overlay. All ZIP work runs off the UI thread.
use super::*;
use ::image::{ImageEncoder, ImageFormat};
use std::io::Cursor;

fn optimize(data: &[u8], quality: u8) -> R<Vec<u8>> {
    use ::image::codecs::{jpeg, png};
    let original = assets::image(data)?;
    // Re-encoding a single decoded frame would silently discard the animation.
    let animated = match ::image::guess_format(data).map_err(err)? {
        ImageFormat::Png => png::PngDecoder::new(Cursor::new(data))
            .map_err(err)?
            .is_apng()
            .map_err(err)?,
        ImageFormat::WebP => ::image::codecs::webp::WebPDecoder::new(Cursor::new(data))
            .map_err(err)?
            .has_animation(),
        _ => false,
    };
    if animated {
        return Err("APNG / animated WebP".into());
    }
    let mut compressed = Vec::new();
    match ::image::guess_format(data).map_err(err)? {
        ImageFormat::Png => {
            let encoder = png::PngEncoder::new_with_quality(
                &mut compressed,
                png::CompressionType::Best,
                png::FilterType::Adaptive,
            );
            encoder
                .write_image(
                    original.as_bytes(),
                    original.width(),
                    original.height(),
                    original.color().into(),
                )
                .map_err(err)?;
        }
        ImageFormat::Jpeg => jpeg::JpegEncoder::new_with_quality(&mut compressed, quality)
            .encode_image(&original.to_rgb8())
            .map_err(err)?,
        ImageFormat::WebP => original
            .write_to(&mut Cursor::new(&mut compressed), ImageFormat::WebP)
            .map_err(err)?,
        _ => return Err("PNG / JPEG / WebP".into()),
    }
    if compressed.len() >= data.len() {
        return Ok(data.to_vec());
    }
    let decoded = assets::image(&compressed)?;
    if decoded.width() != original.width() || decoded.height() != original.height() {
        return Err("Image dimensions".into());
    }
    Ok(compressed)
}
fn category(p: &str) -> &'static str {
    if p.starts_with("assets/flutter_assets/packages/") {
        "packages"
    } else if p.starts_with(ROOT) {
        "flutter_assets"
    } else if p.starts_with("res/") {
        "res"
    } else if p.starts_with("assets/") {
        "assets"
    } else if p.starts_with("lib/") {
        "lib"
    } else if p.ends_with(".dex") {
        "DEX"
    } else {
        "APK"
    }
}
fn tree(out: &mut Report, files: &BTreeMap<&str, u64>, level: usize, prefix: &str) {
    let mut folders = BTreeMap::<&str, BTreeMap<&str, u64>>::new();
    for (&path, &n) in files {
        let Some((dir, _)) = path.split_once('/') else {
            continue;
        };
        folders
            .entry(dir)
            .or_default()
            .insert(&path[dir.len() + 1..], n);
    }
    for (dir, children) in folders {
        let start = out.rows.len();
        out.add(
            "",
            format!(
                "{}{} /  · {} · {}",
                "  ".repeat(level),
                dir,
                children.len(),
                size(children.values().sum())
            ),
        );
        if level < 20 {
            tree(out, &children, level + 1, &format!("{prefix}{dir}/"));
        } else {
            out.partial = true
        }
        out.end_branch(start);
    }
    for (&p, &n) in files.iter().filter(|(p, _)| !p.contains('/')) {
        let file = format!("{ROOT}{prefix}{p}");
        out.add(
            &file,
            format!("{}{}   · {}", "  ".repeat(level), p, size(n)),
        )
    }
}
impl Request {
    pub(super) fn rc(&self, chosen: Option<PathBuf>) -> R<Report> {
        let Output::Library(lib) = self.lib.as_ref() else {
            return Err("APK".into());
        };
        let mut out = Report::default();
        let p = &self.p;
        let files = lib
            .files
            .iter()
            .map(|f| {
                (
                    f.path.as_str(),
                    self.edits
                        .get(&f.path)
                        .map_or(f.unpacked, |b| b.len() as u64),
                )
            })
            .collect::<BTreeMap<_, _>>();
        checked(&self.stop)?;
        match self.mode {
            Optimize => {
                let old = bytes(&self.path, &self.edits, p)?;
                let q = self.find.parse::<u8>().unwrap_or(88).clamp(1, 100);
                let new = optimize(&old, q)?;
                for data in [&old, &new] {
                    let image = assets::image(data)?;

                    let thumb = image.thumbnail(1000, 800).into_rgba8();
                    out.dims = (thumb.width(), thumb.height());
                    out.images.push(Handle::from_rgba(
                        thumb.width(),
                        thumb.height(),
                        thumb.into_raw(),
                    ));
                    out.add(p, size(data.len() as u64))
                }
                out.rows[1].1.push_str(&format!(
                    "  ·  −{}  ({:.1}%)",
                    size((old.len() - new.len()) as u64),
                    100. * (old.len() - new.len()) as f64 / old.len().max(1) as f64
                ));
                if new.len() < old.len() {
                    assets::validate(p, &new, &old)?;
                    let mut next = self.edits.clone();
                    next.insert(p.clone(), Arc::new(new));
                    out.changes = Some(next)
                }
            }
            Inventory => {
                let mut groups = BTreeMap::<_, Vec<_>>::new();
                let total = files.values().sum::<u64>().max(1);
                let mut grouped = BTreeMap::<u64, Vec<&str>>::new();
                for (&k, &n) in &files {
                    groups.entry(category(k)).or_default().push((n, k));
                    if n > 0 && (k.starts_with("res/") || k.starts_with("assets/")) {
                        grouped.entry(n).or_default().push(k)
                    }
                }
                let mut savings = 0;
                let mut z =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                for (n, group) in grouped.into_iter().filter(|(_, g)| g.len() > 1) {
                    let mut counts = BTreeMap::new();
                    for k in group {
                        checked(&self.stop)?;
                        use sha2::{Digest, Sha256};
                        let mut digest = Sha256::new();
                        if let Some(data) = self.edits.get(k) {
                            digest.update(data.as_slice())
                        } else {
                            std::io::copy(&mut z.by_name(k).map_err(err)?, &mut digest)
                                .map_err(err)?;
                        }
                        if counts.insert(digest.finalize(), ()).is_some() {
                            savings += n
                        }
                    }
                }
                out.add("", format!("Σ {}   ·   ≡ {}", size(total), size(savings)));
                for (kind, mut items) in groups {
                    let start = out.rows.len();
                    let n = items.iter().map(|i| i.0).sum::<u64>();
                    out.shares.insert(start, n as f32 / total as f32);
                    out.add(
                        "",
                        format!(
                            "{kind} · {} · {} · {:.1}%",
                            items.len(),
                            size(n),
                            100. * n as f64 / total as f64
                        ),
                    );
                    items.sort_unstable_by(|a, b| b.cmp(a));
                    for (n, k) in items {
                        out.add(k, format!("  {}   {k}", size(n)))
                    }
                    out.end_branch(start)
                }
            }
            AssetTree => {
                let assets = files
                    .into_iter()
                    .filter_map(|(p, n)| Some((p.strip_prefix(ROOT)?, n)))
                    .collect();
                tree(&mut out, &assets, 0, "");
            }
            Links => {
                let report = inspect::run(
                    &self.path,
                    inspect::Mode::References(p.clone()),
                    &self.edits,
                    &Default::default(),
                    &self.stop,
                )?
                .report
                .ok_or("References")?;
                out.partial = report.partial;
                let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
                for (file, label, _) in report.rows {
                    if !file.is_empty() {
                        groups
                            .entry(category(&file))
                            .or_default()
                            .insert((file, label));
                    }
                }
                for (category, children) in groups {
                    let start = out.rows.len();
                    out.add("", format!("{category} · {}", children.len()));
                    for (file, label) in children {
                        out.add(&file, format!("  ↳ {file}  · {label}"))
                    }
                    out.end_branch(start);
                }
            }
            FlutterDelta => {
                let Some(path) = chosen else { return Ok(out) };
                let mut other =
                    zip::ZipArchive::new(File::open(&path).map_err(err)?).map_err(err)?;
                let mut old =
                    zip::ZipArchive::new(File::open(&self.path).map_err(err)?).map_err(err)?;
                let keys = other
                    .file_names()
                    .filter_map(|v| v.ok().map(|v| v.to_string()))
                    .chain(files.keys().map(|k| k.to_string()))
                    .filter(|k| group(9, k))
                    .collect::<BTreeSet<_>>();
                let mut stat = [0; 3];
                for k in keys {
                    checked(&self.stop)?;
                    let left = files.get(k.as_str()).copied();
                    let right = match other.by_name(&k) {
                        Ok(f) => Some((f.size(), f.crc32())),
                        Err(zip::result::ZipError::FileNotFound) => None,
                        Err(e) => return Err(err(e)),
                    };
                    let (sign, i) = match (left, right) {
                        (None, Some(_)) => ("+", 0),
                        (Some(_), None) => ("-", 2),
                        (Some(n), Some((m, crc)))
                            if n != m
                                || if let Some(data) = self.edits.get(&k) {
                                    let mut entry = other.by_name(&k).map_err(err)?;
                                    let mut block = [0u8; 16384];
                                    let mut different = false;
                                    for chunk in data.chunks(block.len()) {
                                        checked(&self.stop)?;
                                        std::io::Read::read_exact(
                                            &mut entry,
                                            &mut block[..chunk.len()],
                                        )
                                        .map_err(err)?;
                                        if &block[..chunk.len()] != chunk {
                                            different = true;
                                            break;
                                        }
                                    }
                                    different
                                } else {
                                    old.by_name(&k).map_err(err)?.crc32() != crc
                                } =>
                        {
                            ("Δ", 1)
                        }
                        _ => continue,
                    };
                    stat[i] += 1;
                    out.add(
                        if left.is_some() { &k } else { "" },
                        format!(
                            "{sign} {} → {}  · {}",
                            size(left.unwrap_or(0)),
                            size(right.map_or(0, |x| x.0)),
                            k.trim_start_matches(ROOT)
                        ),
                    );
                }
                out.cards
                    .push(format!("+ {}   Δ {}   − {}", stat[0], stat[1], stat[2]));
                for mode in [AssetDiff, TranslationDiff] {
                    let mut q = self.clone();
                    q.mode = mode;
                    match q.inspect_resources(Some(path.clone())) {
                        Ok(r) => {
                            let start = out.rows.len();
                            out.add(
                                "",
                                format!(
                                    "{} · {}",
                                    if mode == AssetDiff {
                                        "AssetManifest"
                                    } else {
                                        "JSON / ARB"
                                    },
                                    r.rows.len()
                                ),
                            );
                            for (k, v) in r.rows {
                                out.add(&k, v)
                            }
                            out.end_branch(start);
                            out.partial |= r.partial
                        }
                        Err(e) => {
                            checked(&self.stop)?;
                            out.partial = true;
                            out.add("", format!("⚠ {e}"))
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok(out)
    }
}
