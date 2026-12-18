//! On-demand reports and transactional batch edits for the current APK.
use super::*;
use iced::widget::image::Handle;
use pulse_platform::project::repack::{self, Changes};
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
#[derive(Default, Debug)]
pub(crate) struct Report {
    rows: Vec<(String, String)>,
    partial: bool,
    keys: BTreeMap<(String, String), String>,
    changes: Option<Changes>,
    images: Vec<Handle>,
    shares: BTreeMap<usize, f32>,
    sections: Vec<(&'static str, usize)>,
    external: Option<tempfile::TempPath>,
}
impl Report {
    fn add(&mut self, p: &str, title: impl Into<String>) {
        if self.rows.len() < 10000 {
            self.rows.push((p.to_owned(), short(&title.into(), 240)))
        } else {
            self.partial = true
        }
    }
}
#[derive(Default)]
pub(super) struct Work {
    pub mode: Option<Mode>,
    section: usize,
    report: Arc<Report>,
    find: String,
    replacement: String,
    offset: usize,
    pub selected: BTreeSet<String>,
    pub quick: bool,
    pub dropped: Option<PathBuf>,
    pub enter_flutter: bool,
    pub translation: Option<(u64, String)>,
}
#[derive(Clone, Debug)]
pub(crate) enum Cmd {
    Show(Mode),
    Section(usize),
    Close,
    Quick,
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
mod bundle;
use bundle::{flutter, variants};
pub(super) use bundle::{image_file, manifest};
fn export(
    path: &Path,
    edits: &Changes,
    selected: &BTreeSet<String>,
    dest: &Path,
    stop: &Control,
) -> R<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(dest.parent().ok_or("Invalid path")?).map_err(err)?;
    let mut zip = zip::ZipWriter::new(temp.as_file_mut());
    let mut original = zip::ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
    let mut budget = 512usize << 20;
    for p in selected {
        checked(stop)?;
        if p.contains(['\\', ':', '\0']) || p.split('/').any(|s| matches!(s, "" | "." | "..")) {
            return Err(format!("Invalid ZIP path: {p}"));
        }

        zip.start_file(p.as_str(), zip::write::SimpleFileOptions::default())
            .map_err(err)?;
        if let Some(b) = edits.get(p) {
            budget = budget.checked_sub(b.len()).ok_or("512 MiB")?;
            zip.write_all(b).map_err(err)?;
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
                budget = budget.checked_sub(n).ok_or("512 MiB")?;
                zip.write_all(&block[..n]).map_err(err)?;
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

struct Request {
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
    stop: Control,
}
impl Request {
    fn run(self, chosen: Option<PathBuf>) -> R<Report> {
        let Self {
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
            && repack::fingerprint(path).map_err(err)? != digest
        {
            return Err("APK changed".into());
        }
        checked(&stop)?;
        match mode {
            Flutter => flutter(path, &edits, &names, &stop, &mut out)?,
            Manifest => {
                let entries = manifest(path, &edits, &names, &stop)?;
                let mut missing = 0;
                for (key, links) in entries {
                    checked(&stop)?;
                    out.add(
                        if names.contains(&key) { &key } else { "" },
                        key.trim_start_matches(ROOT),
                    );
                    for link in links {
                        let ok = names.contains(&link);
                        if !ok {
                            missing += 1
                        }
                        out.add(
                            if ok { &link } else { "" },
                            format!(
                                "   {} {}",
                                if ok { "↳" } else { "⚠" },
                                link.trim_start_matches(ROOT)
                            ),
                        );
                    }
                }
                out.rows.insert(
                    0,
                    (String::new(), format!("AssetManifest   ·   ⚠ {missing}")),
                );
            }
            Compare => {
                for b in [assets::read(path, &p)?, bytes(path, &edits, &p)?] {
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
                    let handle = File::open(f).map_err(err)?;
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
                        return Err("No changes".into());
                    }
                } else {
                    out.external = Some(editor(&source)?);
                    out.add("", p)
                }
            }
            Export => {
                if let Some(file) = chosen {
                    export(path, &edits, &selected, &file, &stop)?;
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
                let mut budget = 512u64 << 20;
                for (n, files) in groups.into_iter().filter(|(_, v)| v.len() > 1) {
                    let mut hashes = BTreeMap::<[u8; 32], Vec<&str>>::new();
                    for k in files {
                        checked(&stop)?;
                        if budget < n {
                            out.partial = true;
                            continue;
                        }
                        budget -= n;
                        let mut h = Sha256::new();
                        if let Some(b) = edits.get(k) {
                            h.update(b.as_slice())
                        } else {
                            use std::io::Read;
                            if std::io::copy(&mut z.by_name(k).map_err(err)?.take(n + 1), &mut h)
                                .map_err(err)?
                                != n
                            {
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
                let mut budget = 64usize << 20;
                let mut count = 0;
                for f in &lib.files {
                    checked(&stop)?;
                    let k = &f.path;
                    if !assets::editable(k) || !assets::text(k) || mode == Locales && !group(6, k) {
                        continue;
                    }
                    if f.unpacked > 4 << 20 {
                        out.partial = true;
                        continue;
                    }
                    let data = if let Some(b) = edits.get(k) {
                        b.as_ref().clone()
                    } else {
                        assets::bounded(z.by_name(k).map_err(err)?)?
                    };
                    let Some(left) = budget.checked_sub(data.len()) else {
                        out.partial = true;
                        break;
                    };
                    budget = left;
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
                                if out.rows.len() >= 10000 {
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
                    if find.is_empty() || find == value {
                        continue;
                    }
                    let hits = s.matches(&find).count();
                    if hits == 0 {
                        continue;
                    }
                    let extra = hits.saturating_mul(value.len().saturating_sub(find.len()));
                    budget = budget.checked_sub(extra).ok_or("64 MiB")?;
                    let new = s.replace(&find, &value);
                    let context = s.lines().find(|line| line.contains(&find)).unwrap_or("");
                    let before = short(context, 80);
                    out.add(
                        k,
                        format!(
                            "{k}  ×{hits}\n{before} → {}",
                            short(&before.replace(&find, &short(&value, 80)), 80)
                        ),
                    );
                    count += 1;
                    if count > 512 {
                        return Err("512 files".into());
                    }
                    next = assets::change(path, k, next, assets::Op::Text(new), &digest)
                        .map_err(|e| format!("{k}: {e}"))?;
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
                if old != after {
                    out.changes = Some(next);
                }
            }
            Summary | History => (),
        }
        Ok(out)
    }
}

impl State {
    pub(crate) fn build_summary(&mut self, output: &Path, signed: bool, smali: usize) {
        let mut report = Report::default();
        report.add("", output.display().to_string());
        report.add(
            "",
            format!(
                "APK   {}   ·   Smali × {smali}   ·   {}   ·   Δ {}",
                size(output.metadata().map_or(0, |m| m.len())),
                if signed { "✓ APK signature" } else { "—" },
                self.studio.changes.len()
            ),
        );
        if let Some(lib) = self.library() {
            for (p, b) in &self.studio.changes {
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
        self.work.report = Arc::default();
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
        let req = Request {
            mode,
            path: apk.into(),
            p: self.selected.clone(),
            digest,
            edits,
            lib: self.lib.clone().unwrap(),
            selected: self.work.selected.clone(),
            find: self.work.find.clone(),
            value: self.work.replacement.clone(),
            external: self.work.report.clone(),
            source: if mode == External {
                self.detail().map_or_else(String::new, |d| d.text.clone())
            } else {
                String::new()
            },
            stop,
        };
        self.work.offset = 0;
        let dropped = self.work.dropped.take();
        Task::perform(
            async move {
                let file = match mode {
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
            Cmd::Quick => {
                if !s.selected.is_empty() && s.detail().is_some() && s.work.mode.is_none() {
                    s.work.quick = !s.work.quick
                }
            }
            Cmd::Close => s.close_tool(),
            Cmd::Translate(p, key) => {
                let task = self.resource_event(Event::Open(p, None));
                self.resources.work.translation = Some((self.resources.generation, key));
                return task;
            }
            Cmd::Select(p) => {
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
            Cmd::Page(n) => s.work.offset = n,
            Cmd::Show(mode) => {
                s.close_tool();
                s.notice.clear();
                s.work.section = 0;
                s.work.mode = Some(mode);
                s.work.find.clear();
                s.work.replacement.clear();
                match mode {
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
                    Ok(v) => s.work.report = v,
                    Err(e) => s.notice = e,
                }
            }
            Cmd::Find(_) | Cmd::Value(_) => {
                s.cancel();
                s.work.report = Arc::default();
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
                if s.pending.is_none()
                    && let Some(edits) = s.work.report.changes.clone()
                {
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
    fn enter_dashboard(&mut self) {
        self.filter.clear();
        self.folder.clear();
        self.group = 9;
        self.studio.grid = false;
        self.studio.changed_only = false;
        self.work.enter_flutter = true;
        self.list();
    }
}

#[cfg(test)]
mod tests;
