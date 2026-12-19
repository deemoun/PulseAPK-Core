//! On-demand reports and transactional batch edits for the current APK.
use super::*;
use iced::widget::image::Handle;
use pulse_platform::project::repack::Changes;
use std::{collections::BTreeMap, fs::File, io::Write, path::Path};
type R<T> = std::result::Result<T, String>;
const ROOT: &str = "assets/flutter_assets/";
const BIN: &str = "assets/flutter_assets/AssetManifest.bin";
const JSON: &str = "assets/flutter_assets/AssetManifest.json";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Optimize,
    Inventory,
    AssetTree,
    Links,
    FlutterDelta,
    Timeline,
    Content,
    FolderReplace,
    FillMissing,
    AssetDiff,
    TranslationDiff,
    FontInfo,
    ImageInfo,
    CopyImage,
    Densities,
    Review,
    OpenWith,
    SaveTree,
    ByteSearch,
    Families,
    Compatibility,
    Transform,
    Font,
    TranslateTable,
    TranslationsIn,
    TranslationsOut,
    Diff,
    Gallery,
    Flutter,
    Manifest,
    Locales,
    Duplicates,
    Unused,
    Replace,
    Compare,
    Variants,
    History,
    External,
    Export,
    Summary,
    Dropped,
}
use Mode::*;
impl Mode {
    pub(super) fn title(self) -> &'static str {
        match self {
            Optimize => "RcOptimize",
            Inventory => "RcInventory",
            AssetTree => "RcAssetTree",
            Links => "RcLinks",
            FlutterDelta => "RcFlutterDelta",
            Timeline => "ResTimeline",
            Content => "ResContent",
            FolderReplace => "ResFolderReplace",
            FillMissing => "ResFillMissing",
            AssetDiff => "ResAssetDiff",
            TranslationDiff => "ResTranslationDiff",
            FontInfo => "ResFontInfo",
            ImageInfo => "ResImageInfo",
            CopyImage => "ResCopyImage",
            Densities => "ResCompareScales",
            Review => "ReviewChanges",
            OpenWith => "OpenWithApp",
            SaveTree => "ExportTree",
            ByteSearch => "ByteSearch",
            Families => "FamilySamples",
            Compatibility => "FlutterSupport",
            Transform => "TransformImage",
            Font => "FontSample",
            TranslateTable => "LocaleTable",
            TranslationsIn => "LocaleImport",
            TranslationsOut => "LocaleExport",
            Diff => "ResourceDiff",
            Gallery => "FlutterGallery",
            Flutter => "FlutterDashboard",
            Manifest => "FlutterManifest",
            Locales => "FlutterLocales",
            Duplicates => "DuplicateFiles",
            Unused => "PossiblyUnused",
            Replace => "ReplaceAll",
            Compare => "ResCompare",
            Variants => "AllVariants",
            History => "FileHistory",
            External => "ExternalText",
            Export => "ExportSelected",
            Summary => "BuildSummary",
            Dropped => "ResourcePreview",
        }
    }
}
#[derive(Default, Debug, Clone)]
pub(crate) struct Report {
    row_bytes: usize,
    rows: Vec<(String, String)>,
    partial: bool,
    more: bool,
    previews: BTreeMap<String, Vec<String>>,
    hits: BTreeMap<usize, usize>,
    thumbs: BTreeMap<String, Handle>,
    keys: BTreeMap<(String, String), String>,
    changes: Option<Changes>,
    images: Vec<Handle>,
    dims: (u32, u32),
    shares: BTreeMap<usize, f32>,
    sections: Vec<(&'static str, usize)>,
    external: Option<Arc<tempfile::TempPath>>,
    stamp: Option<(std::time::SystemTime, u64)>,
    other_apk: Option<PathBuf>,
    branches: BTreeMap<usize, usize>,
    uses: BTreeMap<String, Vec<String>>,
    access: [usize; 3],
    gaps: BTreeSet<(usize, usize)>,
    coverage: Vec<(usize, usize)>,
    table: Vec<Vec<String>>,
    cards: Vec<String>,
}
impl Work {
    pub(super) fn cell_saved(&mut self) {
        if self.mode == Some(TranslateTable)
            && let Some((i, j, value)) = self.filling.take()
        {
            let report = Arc::make_mut(&mut self.report);
            report.table[i][j] = value;
            if report.gaps.remove(&(i, j)) {
                report.coverage[j - 1].0 += 1;
                if self.missing_only {
                    self.offset = 0;
                }
            }
        }
    }
}
impl Report {
    fn full(&self) -> bool {
        self.row_bytes > 64 << 20
    }
    fn add(&mut self, p: &str, title: impl Into<String>) {
        let label = short(&title.into(), 240);
        self.row_bytes = self.row_bytes.saturating_add(p.len() + label.len() + 64);
        if !self.full() {
            self.rows.push((p.to_owned(), label))
        } else {
            self.partial = true
        }
    }
}
#[derive(Default)]
pub(super) struct Work {
    pub mode: Option<Mode>,
    preview_page: BTreeMap<usize, usize>,
    pattern: bool,
    matrix_query: String,
    pub mods: iced::keyboard::Modifiers,
    pub hover: bool,
    pub pinned: bool,
    pub zoom: u16,
    bulk: usize,
    scale: u16,
    diff_return: Option<(Arc<Report>, usize)>,
    pub collapsed: u8,
    expanded: BTreeSet<usize>,
    usage: Option<String>,
    missing_only: bool,
    filling: Option<(usize, usize, String)>,
    region: finish::Selection,
    dragging: bool,
    divider: f32,
    build_skip: BTreeSet<String>,
    pub hash: (u64, String),
    pub anchor: String,
    pub filter: u8,
    pub toast: Option<(std::time::Instant, String)>,
    excluded: BTreeSet<String>,
    progress: Arc<AtomicU64>,
    section: usize,
    report: Arc<Report>,
    find: String,
    replacement: String,
    offset: usize,
    pub selected: BTreeSet<String>,
    pub quick: bool,
    pub focus_image: Option<bool>,
    pub dropped: Option<PathBuf>,
    pub enter_flutter: bool,
    pub translation: Option<(u64, String)>,
}
#[derive(Clone, Debug)]
pub(crate) enum Cmd {
    Show(Mode),
    Reviewed(bool),
    Tree(String),
    Pulse,
    Hash(u64, String),
    Mods(iced::keyboard::Modifiers),
    Hover(bool),
    Pin,
    Range(String),
    Filter(u8),
    Exclude(String),
    Section(usize),
    Close,
    Bulk(usize),
    MatchFiles,
    DiffImage(String),
    Scale(u16),
    Layout(u8),
    Zoom(u16),
    Fold(u8),
    Branch(usize),
    Usage(String),
    Missing,
    Fill(usize, usize),
    Input(String),
    CommitCell,
    Quick,
    FocusImage,
    Pointer(iced::Point),
    Drag(bool),
    PreviewPage(usize, usize),
    Pattern(bool),
    MatrixQuery(String),
    Select(String),
    SelectVisible,
    Translate(String, String),
    Find(String),
    Value(String),
    Run,
    Apply,
    Page(usize),
    Restore(usize),
    Done(u64, R<Arc<Report>>),
}
pub(crate) fn send(c: Cmd) -> Msg {
    msg(Event::Work(c))
}
pub(super) fn show(m: Mode) -> Msg {
    send(Cmd::Show(m))
}
fn checked(stop: &Control) -> R<()> {
    stop.running()
        .then_some(())
        .ok_or_else(|| "Cancelled".into())
}
fn bytes(path: &Path, edits: &Changes, p: &str) -> R<Vec<u8>> {
    if let Some(b) = edits.get(p) {
        Ok(b.as_ref().clone())
    } else {
        assets::read(path, p)
    }
}
pub(super) mod bundle;
pub(super) fn fingerprint(path: &Path, stop: &Control) -> R<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = File::open(path).map_err(err)?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        checked(stop)?;
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
pub(super) fn font_preview(bytes: &[u8]) -> R<Detail> {
    Ok(Detail {
        png: Some(extra::sample(bytes, "PulseAPK  Aa Бб 123", "64")?),
        ..Default::default()
    })
}
mod extra;
pub(super) mod finish;
pub(super) mod locales;
use bundle::{flutter, variants};
pub(super) use bundle::{image_file, manifest};
pub(super) use extra::free;
fn export(
    path: &Path,
    edits: &Changes,
    selected: &BTreeSet<String>,
    dest: &Path,
    stop: &Control,
    progress: &AtomicU64,
) -> R<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or("Invalid path")?).map_err(err)?;
    let mut zip = zip::ZipWriter::new(temp.as_file_mut());
    let mut original = zip::ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
    let mut budget = extra::free(dest.parent().ok_or("Invalid path")?)?.saturating_sub(1 << 20);
    let mut expected = 0u64;
    for p in selected {
        checked(stop)?;
        expected = expected.saturating_add(if let Some(b) = edits.get(p) {
            b.len() as u64
        } else {
            original.by_name(p).map_err(err)?.size()
        });
    }
    if expected > budget {
        return Err(format!("ZIP: {} > {}", size(expected), size(budget)));
    }
    for p in selected {
        checked(stop)?;
        if pulse_platform::project::portable_member(p).contains(['\\', ':', '\0'])
            || p.split('/').any(|s| matches!(s, "" | "." | ".."))
        {
            return Err(format!("Invalid ZIP path: {p}"));
        }

        let opts = zip::write::SimpleFileOptions::default();
        let n = if let Some(b) = edits.get(p) {
            b.len() as u64
        } else {
            original.by_name(p).map_err(err)?.size()
        };
        let opts = if n >= 64 << 20 {
            opts.compression_method(zip::CompressionMethod::Stored)
        } else {
            opts
        };
        zip.start_file(p.as_str(), opts.large_file(n >= u32::MAX as u64))
            .map_err(err)?;
        if let Some(b) = edits.get(p) {
            for block in b.chunks(65536) {
                checked(stop)?;
                budget = budget.checked_sub(block.len() as u64).ok_or("Disk full")?;
                zip.write_all(block).map_err(err)?;
                progress.fetch_add(block.len() as u64, Ordering::Relaxed);
            }
        } else {
            use std::io::Read;
            let mut r = original.by_name(p).map_err(err)?;
            let mut block = [0; 65536];
            loop {
                checked(stop)?;
                let n = r.read(&mut block).map_err(err)?;
                if n == 0 {
                    break;
                }
                budget = budget.checked_sub(n as u64).ok_or("Disk full")?;
                zip.write_all(&block[..n]).map_err(err)?;
                progress.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
    }
    zip.finish().map_err(err)?;
    checked(stop)?;
    temp.persist_noclobber(dest).map_err(|e| err(e.error))?;
    Ok(())
}
fn editor(source: &str) -> R<tempfile::TempPath> {
    let mut f = tempfile::Builder::new()
        .prefix("PulseAPK-")
        .suffix(".txt")
        .tempfile()
        .map_err(err)?;
    f.write_all(source.as_bytes()).map_err(err)?;
    let path = f.into_temp_path();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open")
        .arg("-t")
        .arg(&path)
        .status();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("notepad.exe")
        .arg(&path)
        .spawn()
        .map(|_| ());
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let status = std::process::Command::new("xdg-open").arg(&path).status();
    #[cfg(not(target_os = "windows"))]
    if !status.map_err(err)?.success() {
        return Err("Cannot open text editor".into());
    }
    #[cfg(target_os = "windows")]
    status.map_err(err)?;
    Ok(path)
}

mod rc;
mod release;
#[derive(Clone)]
struct Request {
    page: usize,
    mode: Mode,
    path: PathBuf,
    p: String,
    digest: String,
    edits: Changes,
    lib: Arc<Output>,
    selected: BTreeSet<String>,
    find: String,
    value: String,
    external: Arc<Report>,
    source: String,
    progress: Arc<AtomicU64>,
    stop: Control,
}
impl Request {
    fn run(self, chosen: Option<PathBuf>) -> R<Report> {
        if matches!(
            self.mode,
            Optimize | Inventory | AssetTree | Links | FlutterDelta
        ) {
            return self.rc(chosen);
        }
        if matches!(
            self.mode,
            Content
                | FolderReplace
                | FillMissing
                | AssetDiff
                | TranslationDiff
                | FontInfo
                | ImageInfo
                | CopyImage
                | Densities
        ) {
            return self.inspect_resources(chosen);
        }
        if matches!(
            self.mode,
            OpenWith | SaveTree | ByteSearch | Families | Compatibility
        ) {
            return self.finish(chosen);
        }
        if matches!(
            self.mode,
            Transform | Font | TranslateTable | TranslationsIn | TranslationsOut | Diff | Gallery
        ) {
            return self.extra(chosen);
        }
        let Self {
            page: _,
            progress,
            mode,
            path,
            p,
            digest,
            edits,
            lib,
            selected,
            find,
            value,
            external,
            source,
            stop,
        } = self;
        let path = &path;
        let Output::Library(lib) = &*lib else {
            return Err("Missing library".into());
        };
        let names = lib
            .files
            .iter()
            .map(|e| e.path.clone())
            .collect::<BTreeSet<_>>();
        let mut out = Report::default();
        checked(&stop)?;
        if matches!(mode, Replace | Export | Variants | External | Dropped)
            && fingerprint(path, &stop)? != digest
        {
            return Err("APK changed".into());
        }
        checked(&stop)?;
        match mode {
            Flutter => flutter(path, &edits, &names, &stop, &mut out)?,
            Manifest => {
                let entries = manifest(path, &edits, &names, &stop)?;
                bundle::asset_tree(entries, &names, &stop, &progress, &mut out)?;
            }
            Compare => {
                let pair = if let Some(other) = chosen {
                    [bytes(path, &edits, &p)?, assets::read(&other, &p)?]
                } else {
                    [assets::read(path, &p)?, bytes(path, &edits, &p)?]
                };
                for b in pair {
                    let img = assets::image(&b)?;
                    out.add(
                        "",
                        format!(
                            "{} × {}   ·   {}",
                            img.width(),
                            img.height(),
                            size(b.len() as u64)
                        ),
                    );
                    let img = img.thumbnail(1200, 1200).to_rgba8();
                    if out.images.is_empty() {
                        out.dims = img.dimensions()
                    } else if img.dimensions() != out.dims {
                        out.dims = (0, 0)
                    }
                    out.images
                        .push(Handle::from_rgba(img.width(), img.height(), img.into_raw()))
                }
            }
            Variants => {
                let Some(f) = chosen else { return Ok(out) };
                let mut targets = BTreeSet::new();
                if p.starts_with(ROOT) {
                    let key = variants(&p);
                    targets.extend(
                        names
                            .iter()
                            .filter(|s| image_file(s) && variants(s) == key)
                            .cloned(),
                    );
                    for (k, v) in manifest(path, &edits, &names, &stop)? {
                        if k == p || v.contains(&p) {
                            targets.extend(
                                v.into_iter().filter(|s| names.contains(s) && image_file(s)),
                            )
                        }
                    }
                } else {
                    let index = inspect::Catalog::parse(&bytes(path, &edits, assets::TABLE)?)?;
                    for id in index.paths.get(&p).into_iter().flatten() {
                        targets.extend(
                            index
                                .files
                                .get(id)
                                .into_iter()
                                .flatten()
                                .filter(|s| image_file(s))
                                .cloned(),
                        )
                    }
                }
                targets.insert(p);
                let input = assets::bounded(File::open(f).map_err(err)?)?;
                let mut next = edits;
                let mut budget = 128usize << 20;
                for k in targets {
                    progress.fetch_add(1, Ordering::Relaxed);
                    checked(&stop)?;
                    let old = assets::read(path, &k)?;
                    let new = assets::png_or_jpeg(&input, &old, true)?;
                    budget = budget.checked_sub(new.len()).ok_or("128 MiB")?;
                    out.add(
                        &k,
                        format!(
                            "{k}   {} → {}",
                            size(old.len() as u64),
                            size(new.len() as u64)
                        ),
                    );
                    if new == old {
                        next.remove(&k);
                    } else {
                        next.insert(k, Arc::new(new));
                    }
                }
                out.changes = Some(next)
            }
            External => {
                if let Some(f) = &external.external {
                    if f.symlink_metadata().map_err(err)?.file_type().is_symlink() {
                        return Err("Invalid file".into());
                    }
                    out.stamp = extra::stamp(f);
                    let handle = File::open(f.as_ref()).map_err(err)?;
                    if !handle.metadata().map_err(err)?.is_file() {
                        return Err("Invalid file".into());
                    }
                    let edited = String::from_utf8(assets::bounded(handle)?).map_err(err)?;
                    if edited != source {
                        out.add(
                            &p,
                            format!(
                                "{p}  {} → {}",
                                size(source.len() as u64),
                                size(edited.len() as u64)
                            ),
                        );
                        out.changes = Some(assets::change(
                            path,
                            &p,
                            edits,
                            assets::Op::Text(edited),
                            &digest,
                        )?);
                    } else {
                        out.add("", p.clone());
                    }
                } else {
                    out.external = Some(Arc::new(editor(&source)?));
                    out.add("", p)
                }
            }
            Export => {
                if let Some(file) = chosen {
                    export(path, &edits, &selected, &file, &stop, &progress)?;
                    out.add("", file.display().to_string())
                }
            }
            Duplicates => {
                use sha2::{Digest, Sha256};
                let mut groups = BTreeMap::<u64, Vec<&str>>::new();
                for f in &lib.files {
                    if f.path.starts_with("assets/") || f.path.starts_with("res/") {
                        let n = edits.get(&f.path).map_or(f.unpacked, |b| b.len() as u64);
                        if n > 0 {
                            groups.entry(n).or_default().push(&f.path)
                        }
                    }
                }
                let mut z = zip::ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
                let mut block = vec![0; 65536];
                for (n, files) in groups.into_iter().filter(|(_, v)| v.len() > 1) {
                    let mut hashes = BTreeMap::<[u8; 32], Vec<&str>>::new();
                    for k in files {
                        progress.fetch_add(1, Ordering::Relaxed);
                        checked(&stop)?;
                        let mut h = Sha256::new();
                        if let Some(b) = edits.get(k) {
                            h.update(b.as_slice())
                        } else {
                            use std::io::Read;
                            let mut reader = z.by_name(k).map_err(err)?;
                            let mut total = 0u64;
                            loop {
                                checked(&stop)?;
                                let count = reader.read(&mut block).map_err(err)?;
                                if count == 0 {
                                    break;
                                }
                                total += count as u64;
                                if total > n {
                                    return Err(k.into());
                                }
                                h.update(&block[..count]);
                            }
                            if total != n {
                                return Err(k.into());
                            }
                        }
                        hashes.entry(h.finalize().into()).or_default().push(k);
                    }
                    for items in hashes.values().filter(|v| v.len() > 1) {
                        out.add("", format!("{} × {}", items.len(), size(n)));
                        for k in items {
                            out.add(k, *k)
                        }
                    }
                }
            }
            Unused => {
                // Only report files absent from the corresponding static resource inventory.
                // Dynamic lookups are invisible and no file is automatically removed.
                let mut used = BTreeSet::new();
                if names.contains(assets::TABLE) {
                    let table = inspect::Catalog::parse(&bytes(path, &edits, assets::TABLE)?)?;
                    used.extend(table.paths.into_keys());
                }
                let has_manifest = names.contains(BIN) || names.contains(JSON);
                for (k, v) in manifest(path, &edits, &names, &stop)? {
                    used.insert(k);
                    used.extend(v)
                }
                for k in names.iter().filter(|s| {
                    s.starts_with("res/") && names.contains(assets::TABLE)
                        || has_manifest && s.starts_with("assets/flutter_assets/assets/")
                }) {
                    if !used.contains(k) {
                        out.add(k, format!("?  {k}"))
                    }
                }
            }
            Replace | Locales => {
                let mut z = zip::ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
                let mut next = edits.clone();
                let pattern = if mode == Replace && source == "regex" {
                    Some(
                        regex::RegexBuilder::new(&find)
                            .size_limit(2 << 20)
                            .build()
                            .map_err(err)?,
                    )
                } else {
                    None
                };
                let mut budget = 256usize << 20;
                let mut count = 0;
                for f in &lib.files {
                    checked(&stop)?;
                    progress.fetch_add(1, Ordering::Relaxed);
                    let k = &f.path;
                    if !assets::editable(k)
                        || !assets::text(k)
                        || mode == Locales && !locales::candidate(k)
                    {
                        continue;
                    }
                    if f.unpacked > 128 << 20 || mode == Locales && f.unpacked > 8 << 20 {
                        out.partial = true;
                        continue;
                    }
                    if mode == Replace
                        && pattern.is_none()
                        && f.unpacked > 4 << 20
                        && !edits.contains_key(k)
                        && !extra::contains(z.by_name(k).map_err(err)?, &find, &stop)?
                    {
                        continue;
                    }
                    let data = if let Some(b) = edits.get(k) {
                        b.as_ref().clone()
                    } else {
                        assets::bounded(z.by_name(k).map_err(err)?)?
                    };
                    if data.starts_with(&[3, 0, 8, 0]) {
                        out.partial |= mode == Replace;
                        continue;
                    }
                    let Ok(s) = String::from_utf8(data) else {
                        out.partial = true;
                        continue;
                    };
                    if mode == Locales {
                        for cell in assets::fields(k, &s) {
                            if find.is_empty()
                                || cell.name.contains(&find)
                                || cell.text.contains(&find)
                            {
                                if out.full() {
                                    out.partial = true;
                                    break;
                                }
                                let title = short(
                                    &format!(
                                        "{}   ·   {}   →   {}",
                                        cell.name,
                                        k.trim_start_matches(ROOT),
                                        cell.text
                                    ),
                                    240,
                                );
                                out.keys.insert((k.clone(), title.clone()), cell.name);
                                out.add(k, title);
                            }
                        }
                        continue;
                    }
                    if find.is_empty() || pattern.is_none() && find == value {
                        continue;
                    }
                    let mut new = String::new();
                    let mut last = 0;
                    let mut hits = 0;
                    let mut previews = Vec::new();
                    let mut update = |start: usize, end: usize, val: &str| -> R<()> {
                        if hits & 1023 == 0 {
                            checked(&stop)?
                        }
                        if new.len() + start - last + val.len() > 128 << 20 {
                            return Err(format!("{k} · 128 MiB"));
                        }
                        new.push_str(&s[last..start]);
                        new.push_str(val);
                        if out.row_bytes >= 64 << 20 {
                            return Err("64 MiB".into());
                        } else {
                            out.row_bytes += 512;
                            previews.push(format!(
                                "@{start}   {} → {}",
                                short(&s[start..end], 72),
                                short(val, 72)
                            ))
                        }
                        last = end;
                        hits += 1;
                        Ok(())
                    };
                    if let Some(re) = &pattern {
                        for caps in re.captures_iter(&s) {
                            let m = caps.get(0).unwrap();
                            let mut v = String::new();
                            caps.expand(&value, &mut v);
                            update(m.start(), m.end(), &v)?
                        }
                    } else {
                        for (start, m) in s.match_indices(&find) {
                            update(start, start + m.len(), &value)?
                        }
                    }
                    if hits == 0 {
                        continue;
                    }
                    new.push_str(&s[last..]);
                    if new == s {
                        continue;
                    }
                    budget = budget.checked_sub(new.len()).ok_or("256 MiB")?;
                    out.partial |= hits > previews.len();
                    if out.full() {
                        return Err("64 MiB".into());
                    }
                    out.previews.insert(k.clone(), previews);
                    out.add(k, format!("{k}  ×{hits}"));
                    if out.full() {
                        return Err("64 MiB".into());
                    }
                    count += 1;
                    if count > 4096 {
                        return Err("Change set exceeds limit".into());
                    }
                    assets::validate(k, new.as_bytes(), s.as_bytes())
                        .map_err(|e| format!("{k}: {e}"))?;
                    if edits.contains_key(k)
                        && assets::bounded(z.by_name(k).map_err(err)?)? == new.as_bytes()
                    {
                        next.remove(k);
                    } else {
                        next.insert(k.clone(), Arc::new(new.into_bytes()));
                    }
                }
                if mode == Replace && count > 0 {
                    out.changes = Some(next)
                }
                if mode == Locales {
                    out.rows.sort_by(|a, b| a.1.cmp(&b.1))
                }
            }
            Dropped => {
                let file = chosen.ok_or("Missing file")?;
                if !file.is_file() {
                    return Err("Invalid file".into());
                }
                let op = if assets::editable(&p) {
                    assets::Op::Text(
                        String::from_utf8(assets::bounded(File::open(&file).map_err(err)?)?)
                            .map_err(err)?,
                    )
                } else {
                    assets::Op::Replace(file.clone())
                };
                let old = bytes(path, &edits, &p)?;
                if image_file(&p) {
                    let raw = assets::bounded(File::open(&file).map_err(err)?)?;
                    let img = assets::image(&raw)?;
                    let original = assets::image(&old)?;
                    let from = ::image::guess_format(&old).map_err(err)?;
                    let input = ::image::guess_format(&raw).map_err(err)?;
                    if original.color().has_alpha() != img.color().has_alpha() {
                        out.add(
                            "",
                            format!(
                                "⚠ α {} → {}",
                                original.color().has_alpha(),
                                img.color().has_alpha()
                            ),
                        )
                    }
                    let note = if from != input
                        || original.width() != img.width()
                        || original.height() != img.height()
                    {
                        "⚠"
                    } else {
                        "✓"
                    };
                    out.add(
                        "",
                        format!(
                            "{note} {} × {} {from:?} → {} × {} {input:?} → {from:?}",
                            original.width(),
                            original.height(),
                            img.width(),
                            img.height()
                        ),
                    );
                }
                let next = assets::change(path, &p, edits, op, &digest)?;
                let after = bytes(path, &next, &p)?;
                out.add(
                    "",
                    format!(
                        "{} → {p}   {} → {}",
                        file.display(),
                        size(old.len() as u64),
                        size(after.len() as u64)
                    ),
                );
                if image_file(&p) {
                    for b in [&old, &after] {
                        let img = assets::image(b)?.thumbnail(560, 400).to_rgba8();
                        out.images.push(Handle::from_rgba(
                            img.width(),
                            img.height(),
                            img.into_raw(),
                        ))
                    }
                }
                if assets::editable(&p)
                    && old.len().max(after.len()) <= 1 << 20
                    && let (Ok(x), Ok(y)) = (assets::decode(&old), assets::decode(&after))
                {
                    for change in similar::TextDiff::configure()
                        .timeout(std::time::Duration::from_millis(100))
                        .diff_lines(&x, &y)
                        .iter_all_changes()
                        .filter(|c| c.tag() != similar::ChangeTag::Equal)
                        .take(1001)
                    {
                        if out.rows.len() > 1000 {
                            out.partial = true;
                            break;
                        }
                        out.add(
                            "",
                            format!("{} {}", change.tag(), short(change.value(), 200)),
                        );
                    }
                }
                if group(4, &p) {
                    for data in [&old, &after] {
                        out.images
                            .push(extra::sample(data, "PulseAPK  Aa Бб 123", "64")?);
                    }
                    out.add("", format!("{p} · {}", size(after.len() as u64)));
                    out.rows[0].1 = format!("{p} · {}", size(old.len() as u64));
                }
                if old != after {
                    out.changes = Some(next);
                }
            }
            Summary | History | Review => (),
            Optimize | Inventory | Links | AssetTree | FlutterDelta | Timeline | Content
            | FolderReplace | FillMissing | AssetDiff | TranslationDiff | FontInfo | ImageInfo
            | CopyImage | Densities => unreachable!(),
            OpenWith | SaveTree | ByteSearch | Families | Compatibility => unreachable!(),
            Transform | Font | TranslateTable | TranslationsIn | TranslationsOut | Diff
            | Gallery => unreachable!(),
        }
        if mode == External {
            if out.external.is_none() {
                out.external = external.external.clone()
            }
            if out.stamp.is_none() {
                out.stamp = out.external.as_deref().and_then(|p| extra::stamp(p));
            }
        }
        Ok(out)
    }
}

impl State {
    pub(crate) fn set_build_exclusions(&mut self, skip: BTreeSet<String>) {
        self.work.build_skip = skip
    }
    pub(crate) fn build_summary(
        &mut self,
        input: &Path,
        output: &Path,
        signed: bool,
        smali: usize,
    ) {
        let skip = std::mem::take(&mut self.work.build_skip);
        let smali = smali.saturating_sub(skip.iter().filter(|p| p.starts_with(":smali:")).count());
        let mut report = Report::default();
        report.add("", output.display().to_string());
        report.add(
            "",
            format!(
                "APK   {} → {}   ·   Smali × {smali}   ·   {}   ·   Δ {}",
                size(input.metadata().map_or(0, |m| m.len())),
                size(output.metadata().map_or(0, |m| m.len())),
                if signed { "✓ APK signature" } else { "—" },
                self.studio
                    .changes
                    .keys()
                    .filter(|k| !skip.contains(*k))
                    .count()
            ),
        );
        if let Some(lib) = self.library() {
            for (p, b) in &self.studio.changes {
                if skip.contains(p) {
                    continue;
                }
                let old = lib
                    .files
                    .binary_search_by(|f| f.path.cmp(p))
                    .ok()
                    .map_or(0, |i| lib.files[i].unpacked);
                report.add(p, format!("{p}   {} → {}", size(old), size(b.len() as u64)))
            }
        }
        self.work.mode = Some(Summary);
        self.work.section = 0;
        self.work.offset = 0;
        self.work.report = Arc::new(report)
    }
    pub(super) fn close_tool(&mut self) {
        if self.work.mode.take().is_some() {
            self.notice.clear();
            self.cancel()
        }
        self.work.section = 0;
        self.work.filling = None;
        self.work.diff_return = None;
        self.work.expanded.clear();
        self.work.usage = None;
        self.work.missing_only = false;
        self.work.preview_page.clear();
        self.work.report = Arc::default();
        if let Some(prev) = self.work.focus_image.take() {
            self.lab.full = prev
        }
        self.work.quick = false;
        self.work.offset = 0;
    }
    fn execute(&mut self, apk: &str, mode: Mode) -> Task<Msg> {
        let Some((digest, edits)) = self.overlay() else {
            return Task::none();
        };
        self.cancel();
        self.notice.clear();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let stop = Control::default();
        self.pending = Some((id, stop.clone()));
        self.generation = id;
        self.work.progress = Arc::default();
        let req = Request {
            page: self.work.offset,
            progress: self.work.progress.clone(),
            mode,
            path: apk.into(),
            p: if mode == Compare && self.work.diff_return.is_some() {
                self.work.anchor.clone()
            } else {
                self.selected.clone()
            },
            digest,
            edits,
            lib: self.lib.clone().unwrap(),
            selected: self.work.selected.clone(),
            find: self.work.find.clone(),
            value: self.work.replacement.clone(),
            external: self.work.report.clone(),
            source: if mode == Replace && self.work.pattern {
                "regex".into()
            } else if mode == External {
                self.detail().map_or_else(String::new, |d| d.text.clone())
            } else {
                String::new()
            },
            stop,
        };
        if !matches!(mode, Gallery | Families | Content | Densities) {
            self.work.offset = 0;
        }
        let dropped = self.work.dropped.take();
        Task::perform(
            async move {
                let file = match mode {
                    FolderReplace | SaveTree => rfd::AsyncFileDialog::new().pick_folder().await,
                    OpenWith => rfd::AsyncFileDialog::new().pick_file().await,
                    TranslationsOut => {
                        rfd::AsyncFileDialog::new()
                            .set_file_name("translations.csv")
                            .add_filter("CSV", &["csv"])
                            .add_filter("JSON", &["json"])
                            .save_file()
                            .await
                    }
                    TranslationsIn => {
                        rfd::AsyncFileDialog::new()
                            .add_filter("CSV / JSON", &["csv", "json"])
                            .pick_file()
                            .await
                    }
                    FlutterDelta | TranslationDiff | AssetDiff | Diff => {
                        rfd::AsyncFileDialog::new()
                            .add_filter("APK", &["apk"])
                            .pick_file()
                            .await
                    }
                    Variants => {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                            .pick_file()
                            .await
                    }
                    Export => {
                        rfd::AsyncFileDialog::new()
                            .set_file_name("resources.zip")
                            .save_file()
                            .await
                    }
                    _ => None,
                };
                tokio::task::spawn_blocking(move || {
                    req.run(file.map(|v| v.path().to_owned()).or(dropped))
                })
                .await
                .map_err(err)?
                .map(Arc::new)
            },
            move |r| send(Cmd::Done(id, r)),
        )
    }
}
impl App {
    pub(crate) fn flutter_resources(&mut self) -> Task<Msg> {
        self.overview.visible = false;
        if self.resources.locked() {
            return self.navigate(Page::Resources);
        }
        self.resources.enter_dashboard();
        let nav = self.navigate(Page::Resources);
        if self.resources.lib.is_some() {
            self.resources.work.enter_flutter = false;
            return Task::batch([nav, self.resource_event(Event::Work(Cmd::Show(Flutter)))]);
        }
        nav
    }
    pub(super) fn resource_work_event(&mut self, c: Cmd) -> Task<Msg> {
        let original = self.tr("ResBefore");
        let s = &mut self.resources;
        if (self.running.is_some() && !matches!(c, Cmd::Done(..))) || s.locked() {
            return Task::none();
        }
        match c {
            Cmd::PreviewPage(id, n) => {
                s.work.preview_page.insert(id, n);
            }
            Cmd::Pattern(on) => {
                s.cancel();
                s.work.pattern = on;
                s.work.report = Arc::default();
                s.work.offset = 0;
            }
            Cmd::MatrixQuery(q) => {
                s.work.matrix_query = q;
                s.work.offset = 0;
            }
            Cmd::Mods(m) => s.work.mods = m,
            Cmd::Hover(v) => s.work.hover = v,
            Cmd::DiffImage(path) => {
                if s.work.mode == Some(Diff)
                    && let Some(other) = s.work.report.other_apk.clone()
                {
                    s.work.diff_return = Some((s.work.report.clone(), s.work.offset));
                    s.work.mode = Some(Compare);
                    s.work.anchor = path;
                    s.work.scale = 100;
                    s.work.divider = 0.5;
                    s.work.dropped = Some(other);
                    s.work.report = Arc::default();
                    return s.execute(&self.apk, Compare);
                }
            }
            Cmd::Scale(scale) => s.work.scale = scale.clamp(25, 500),
            Cmd::Bulk(group) => s.work.bulk = group,
            Cmd::MatchFiles => {
                if let Some(lib) = s.library() {
                    let query = s.work.find.to_lowercase();
                    let chosen = lib
                        .files
                        .iter()
                        .filter(|f| {
                            !f.path.ends_with('/')
                                && !f.path.contains("!/")
                                && group(s.work.bulk, &f.path)
                                && finish::matches_filter(
                                    &query,
                                    &f.path,
                                    s.studio
                                        .changes
                                        .get(&f.path)
                                        .map_or(f.unpacked, |v| v.len() as u64),
                                )
                        })
                        .map(|f| f.path.clone())
                        .collect();
                    s.work.selected = chosen;
                    s.work.offset = 0;
                    s.work.report = Arc::default();
                }
            }
            Cmd::Layout(n) => {
                s.studio.grid = n == 2;
                s.work.filter = 0;
                s.studio.changed_only = false;
                s.group = if n == 1 {
                    1
                } else if n == 2 {
                    2
                } else {
                    0
                };
                s.folder.clear();
                s.list();
                if n == 0 && !s.selected.is_empty() {
                    let path = s.selected.clone();
                    let start = s.tree_start(&self.apk);
                    return Task::batch([start, s.reveal_path(&path, &self.apk)]);
                }
                return s.tree_start(&self.apk);
            }
            Cmd::Zoom(n) => s.work.zoom = n,
            Cmd::Fold(bit) => s.work.collapsed ^= bit,
            Cmd::Branch(i) => {
                if !s.work.expanded.remove(&i) {
                    s.work.expanded.insert(i);
                }
            }
            Cmd::Usage(p) => {
                s.work.usage = (!p.is_empty()).then_some(p);
            }
            Cmd::Missing => {
                s.work.missing_only = !s.work.missing_only;
                s.work.offset = 0;
            }
            Cmd::Fill(i, j) => {
                if let Some(v) = s.work.report.table.get(i).and_then(|row| row.get(j)) {
                    s.work.filling = Some((
                        i,
                        j,
                        if s.work.report.gaps.contains(&(i, j)) {
                            String::new()
                        } else {
                            v.clone()
                        },
                    ));
                }
                s.notice.clear();
            }
            Cmd::Input(v) => {
                if let Some(cell) = &mut s.work.filling {
                    cell.2 = v
                }
            }
            Cmd::CommitCell => {
                if let Some((i, j, value)) = s.work.filling.clone() {
                    let report = &s.work.report;
                    if !value.trim().is_empty()
                        && report.table.get(i).is_some_and(|row| j < row.len())
                    {
                        let k = (1..report.table[0].len())
                            .find(|k| !report.gaps.contains(&(i, *k)))
                            .unwrap_or(j);
                        let op = assets::Op::Translation {
                            target: report.table[0][j].clone(),
                            reference: report.table[0]
                                [if report.gaps.contains(&(i, j)) { k } else { j }]
                            .clone(),
                            key: report.table[i][0].clone(),
                            value,
                        };
                        return s.modify(&self.apk, op, 0);
                    }
                }
            }
            Cmd::Pin => s.work.pinned = !s.work.pinned,
            Cmd::Range(p) => {
                let pos = |k: &str| s.rows.iter().position(|v| v.0 == k);
                if let Some(j) = pos(&p) {
                    let i = pos(&s.work.anchor)
                        .or_else(|| pos(&s.selected))
                        .unwrap_or(j);
                    s.work.selected.extend(
                        s.rows[i.min(j)..=i.max(j)]
                            .iter()
                            .filter(|r| !r.0.ends_with('/') && !r.0.contains("!/"))
                            .map(|r| r.0.clone()),
                    );
                }
            }
            Cmd::Filter(v) => {
                s.studio.changed_only = false;
                s.work.filter = if s.work.filter == v { 0 } else { v };
                s.studio.grid = false;
                s.filter.clear();
                if v == 1 {
                    s.group = 0;
                    s.folder.clear();
                }
                s.list();
                return s.tree_start(&self.apk);
            }
            Cmd::Exclude(p) => {
                if !s.work.excluded.remove(&p) {
                    s.work.excluded.insert(p);
                }
            }
            Cmd::Hash(id, v) => {
                if id == s.generation {
                    s.work.hash = (id, v)
                }
            }
            Cmd::Pulse => {
                if s.work.pinned
                    && s.work.hash.0 != s.generation
                    && s.pending.is_none()
                    && s.detail().is_some()
                {
                    let id = s.generation;
                    s.work.hash = (id, "…".into());
                    let path = self.apk.clone();
                    let name = s.selected.clone();
                    let edit = s.studio.changes.get(&name).cloned();
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || -> R<String> {
                                use sha2::{Digest, Sha256};
                                let mut h = Sha256::new();
                                if let Some(v) = edit {
                                    h.update(v.as_slice())
                                } else {
                                    let mut z =
                                        zip::ZipArchive::new(File::open(path).map_err(err)?)
                                            .map_err(err)?;
                                    let mut f = z.by_name(&name).map_err(err)?;
                                    std::io::copy(&mut f, &mut h).map_err(err)?;
                                }
                                Ok(format!("{:x}", h.finalize()))
                            })
                            .await
                            .map_err(err)
                            .and_then(|v| v)
                            .unwrap_or_else(|_| "—".into())
                        },
                        move |v| send(Cmd::Hash(id, v)),
                    );
                }

                if s.work
                    .toast
                    .as_ref()
                    .is_some_and(|v| v.0.elapsed().as_secs() >= 3)
                {
                    s.work.toast = None
                }
                if s.work.mode == Some(External)
                    && s.pending.is_none()
                    && let Some(p) = s.work.report.external.as_deref()
                    && extra::stamp(p) != s.work.report.stamp
                {
                    return s.execute(&self.apk, External);
                }
            }

            Cmd::Reviewed(sign) if s.work.mode == Some(Review) => {
                let excluded = s.work.excluded.clone();
                s.close_tool();
                return self.build_reviewed(sign, false, excluded);
            }
            Cmd::Reviewed(_) => (),
            Cmd::Tree(folder) => {
                s.close_tool();
                s.work.mode = Some(SaveTree);
                s.work.find = folder;
                let saved = std::mem::take(&mut s.work.selected);
                let task = s.execute(&self.apk, SaveTree);
                s.work.selected = saved;
                return task;
            }
            Cmd::Pointer(pt) => {
                let w = &mut s.work;
                w.region.cursor = pt;
                if w.dragging {
                    if matches!(w.mode, Some(Compare | Optimize | Dropped)) {
                        w.divider = pt.x
                    } else {
                        w.region.end = Some(pt)
                    }
                }
            }
            Cmd::Drag(start) => {
                let w = &mut s.work;
                if start {
                    w.dragging = true;
                    if w.mode == Some(Transform) {
                        w.region.start = Some(w.region.cursor);
                        w.region.end = None
                    } else {
                        w.divider = w.region.cursor.x
                    }
                } else if std::mem::take(&mut w.dragging)
                    && w.mode == Some(Transform)
                    && let Some(crop) = w.region.region(w.report.dims)
                {
                    w.replacement = crop;
                }
            }
            Cmd::FocusImage => {
                if s.work.focus_image.is_some() {
                    s.close_tool()
                } else if group(2, &s.selected) && s.detail().is_some() {
                    s.work.focus_image = Some(s.lab.full);
                    s.lab.full = true;
                    s.work.quick = true;
                    s.lab.preview = true;
                }
            }
            Cmd::Quick => {
                if s.work.focus_image.is_some() {
                    s.close_tool();
                    return Task::none();
                }
                if s.pending.is_none()
                    && !s.selected.is_empty()
                    && s.detail().is_some()
                    && s.work.mode.is_none()
                {
                    s.work.quick = !s.work.quick
                }
            }
            Cmd::Close => {
                let prev = s.work.diff_return.take();
                s.close_tool();
                if let Some((report, offset)) = prev {
                    s.work.mode = Some(Diff);
                    s.work.report = report;
                    s.work.offset = offset;
                }
            }
            Cmd::Translate(p, key) => {
                let task = self.resource_event(Event::Open(p, None));
                self.resources.work.translation = Some((self.resources.generation, key));
                return task;
            }
            Cmd::Select(p) => {
                s.work.anchor = p.clone();
                if !s.work.selected.remove(&p) {
                    s.work.selected.insert(p);
                }
                s.work.offset = 0;
                s.notice = format!("ZIP  ·  {}", s.work.selected.len());
            }
            Cmd::SelectVisible => {
                if !s.work.selected.is_empty() {
                    s.work.selected.clear()
                } else {
                    s.work.selected.extend(
                        s.rows
                            .iter()
                            .filter(|v| !v.0.ends_with('/') && !v.0.contains("!/"))
                            .map(|v| v.0.clone()),
                    )
                }
                s.work.offset = 0;
            }
            Cmd::Section(n) => {
                s.work.section = n;
                s.work.offset = 0;
            }
            Cmd::Page(n) => {
                s.work.offset = n;
                if let Some(mode @ (Gallery | Families | Content | Densities)) = s.work.mode {
                    return s.execute(&self.apk, mode);
                }
            }
            Cmd::Show(mode) => {
                s.work.anchor.clear();
                s.close_tool();
                s.notice.clear();
                s.work.section = 0;
                s.work.mode = Some(mode);
                s.work.divider = 0.5;
                s.work.scale = 100;
                s.work.bulk = 1;
                s.work.dragging = false;
                s.work.region = Default::default();
                s.work.excluded.clear();
                s.work.find.clear();
                s.work.matrix_query.clear();
                s.work.pattern = false;
                s.work.replacement.clear();
                if mode == Optimize {
                    s.work.find = "88".into();
                }
                if mode == Content {
                    s.work.find = s.filter.clone()
                }
                if mode == Export {
                    s.work.find = s.filter.clone();
                    if (2..=7).contains(&s.group) {
                        s.work.bulk = s.group;
                    }
                }
                if mode == SaveTree {
                    s.work.find = s.folder.clone()
                }
                if matches!(mode, Font | Families) {
                    s.work.find = "PulseAPK  Aa Бб 123".into();
                    s.work.replacement = "48".into();
                }
                match mode {
                    Review => {
                        let mut report = Report::default();
                        for (p, data) in &s.studio.changes {
                            let old = s
                                .library()
                                .and_then(|l| l.files.iter().find(|f| f.path == *p))
                                .map_or(0, |f| f.unpacked);
                            report.add(
                                p,
                                format!("{p}   {} → {}", size(old), size(data.len() as u64)),
                            );
                        }
                        if let Some((idx, edits)) = self.explorer.resource_inputs() {
                            for i in edits.keys() {
                                if let Some(c) = idx.classes.get(*i) {
                                    report
                                        .add(&format!(":smali:{i}"), format!("Smali · {}", c.name))
                                }
                            }
                        }
                        s.work.report = Arc::new(report);
                    }
                    Content | ByteSearch => (),
                    Timeline => {
                        let mut r = Report::default();
                        for label in s.studio.timeline() {
                            r.add("", label)
                        }
                        s.work.report = Arc::new(r);
                    }
                    History => {
                        let mut r = Report::default();
                        for (n, b) in s.studio.versions(&s.selected).enumerate() {
                            r.add(
                                "",
                                format!(
                                    "↶ {}   ·   {}",
                                    n + 1,
                                    b.as_ref().map_or_else(
                                        || original.to_string(),
                                        |v| size(v.len() as u64)
                                    )
                                ),
                            )
                        }
                        s.work.report = Arc::new(r);
                    }
                    Replace | Export | Summary => (),
                    _ => return s.execute(&self.apk, mode),
                }
            }
            Cmd::Restore(i) => {
                if s.work.mode == Some(Timeline)
                    && let Some(v) = s.studio.at_step(i)
                {
                    s.close_tool();
                    return s.modify(&self.apk, assets::Op::Restore(v), 0);
                }

                let entry = s.studio.versions(&s.selected).nth(i).cloned();
                if s.work.mode == Some(History)
                    && let Some(b) = entry
                {
                    let mut edits = s.studio.changes.clone();
                    if let Some(b) = b {
                        edits.insert(s.selected.clone(), b);
                    } else {
                        edits.remove(&s.selected);
                    }
                    s.close_tool();
                    return s.modify(&self.apk, assets::Op::Restore(edits), 0);
                }
            }
            Cmd::Done(id, r) => {
                if s.pending.as_ref().map(|v| v.0) != Some(id) {
                    return Task::none();
                }
                s.pending = None;
                match r {
                    Ok(v) => {
                        s.work.excluded.clear();
                        s.work.preview_page.clear();
                        s.work.report = v
                    }
                    Err(e) => {
                        if s.work.mode == Some(External) {
                            let file = s.work.report.external.clone();
                            let stamp = file.as_deref().and_then(|p| extra::stamp(p));
                            s.work.report = Arc::new(Report {
                                external: file,
                                stamp,
                                ..Default::default()
                            })
                        }
                        s.notice = e;
                    }
                }
            }
            Cmd::Find(_) | Cmd::Value(_) => {
                s.cancel();
                s.work.filling = None;
                if s.work.mode != Some(Transform) || s.work.report.changes.is_some() {
                    s.work.report = Arc::default()
                }
                s.work.offset = 0;
                if let Cmd::Find(t) = c {
                    s.work.find = t
                } else if let Cmd::Value(t) = c {
                    s.work.replacement = t
                }
            }
            Cmd::Run => {
                if let Some(mode) = s.work.mode {
                    return s.execute(&self.apk, mode);
                }
            }
            Cmd::Apply => {
                if s.work.mode == Some(External)
                    && let Some(p) = s.work.report.external.as_deref()
                    && extra::stamp(p) != s.work.report.stamp
                {
                    return s.execute(&self.apk, External);
                }
                if s.pending.is_none()
                    && let Some(mut edits) = s.work.report.changes.clone()
                {
                    for p in &s.work.excluded {
                        if let Some(v) = s.studio.changes.get(p) {
                            edits.insert(p.clone(), v.clone());
                        } else {
                            edits.remove(p);
                        }
                    }
                    if edits == s.studio.changes {
                        return Task::none();
                    }
                    s.close_tool();
                    return s.modify(&self.apk, assets::Op::Restore(edits), 0);
                }
            }
        }
        Task::none()
    }
}
mod panel;
impl State {
    pub(crate) fn end_hover(&mut self) {
        self.work.hover = false
    }
    pub(crate) fn polling(&self) -> bool {
        self.pending.is_some()
            || self.work.toast.is_some()
            || self.work.mode == Some(External)
            || self.work.mode.is_some() && self.pending.is_some()
            || self.work.pinned
                && !self.selected.is_empty()
                && self.detail().is_some()
                && self.work.hash.0 != self.generation
    }
    fn enter_dashboard(&mut self) {
        self.filter.clear();
        self.folder.clear();
        self.work.filter = 0;
        self.group = 9;
        self.studio.grid = false;
        self.studio.changed_only = false;
        self.work.enter_flutter = true;
        self.list();
    }
}

#[cfg(test)]
mod tests;
