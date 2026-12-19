//! One resource workspace per shared APK.
use super::*;
use iced::widget::column;
use pulse_inspect::{deep::Control, desktop::Key};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicU64, Ordering},
};
mod chrome;
mod reader;
mod studio;
pub(crate) mod work;
pub(crate) use studio::{Action, saved_changes};
mod assets;
mod inspect;
pub(crate) use inspect::{diagnostics, validate_edits};
mod colors;
mod lab;
mod render;
mod syntax;
use reader::{Detail, Job, Output};
static NEXT: AtomicU64 = AtomicU64::new(1);
const PAGE: usize = 64;
const ROW_HEIGHT: f32 = tree_ui::HEIGHT;
type Hit = (String, String, Option<Key>);
const GROUPS: [&str; 12] = [
    "ArchiveFiles",
    "ResourceFiles",
    "ResourceImages",
    "ResourceAudio",
    "ResourceFonts",
    "XML",
    "JSON",
    "ELF",
    "CodeMarks",
    "Flutter",
    "Unity",
    "React Native",
];
fn group(g: usize, p: &str) -> bool {
    let ext = p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match g {
        2 => matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "svg" | "webp" | "gif" | "ico"
        ),
        3 => matches!(ext.as_str(), "ogg" | "mp3" | "wav" | "flac"),
        4 => matches!(ext.as_str(), "ttf" | "otf"),
        5 => ext == "xml",
        6 => matches!(ext.as_str(), "json" | "arb"),
        7 => ext == "so",
        9 => {
            p.starts_with("assets/flutter_assets/")
                || p.strip_prefix("lib/")
                    .and_then(|s| s.split_once('/'))
                    .is_some_and(|(abi, lib)| {
                        !abi.is_empty() && matches!(lib, "libapp.so" | "libflutter.so")
                    })
        }
        10 => p.starts_with("assets/bin/Data/") || ext == "unity3d" || ext == "assets",
        11 => {
            p.ends_with(".bundle")
                || p.ends_with(".hbc")
                || p.starts_with("res/drawable")
                || p.starts_with("res/raw")
                || p.starts_with("assets/")
        }
        _ => true,
    }
}
fn access(p: &str) -> &'static str {
    if p == assets::TABLE || assets::editable(p) {
        "AssetEditable"
    } else if assets::replaceable(p) && (p.starts_with("assets/") || p.starts_with("res/")) {
        "AssetReplace"
    } else {
        "AssetReadOnly"
    }
}
fn size(n: u64) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
fn short(s: &str, n: usize) -> String {
    let s = s.replace(['\n', '\r', '\t'], " ");
    if s.chars().count() <= n {
        return s;
    }
    let end = s.char_indices().rev().nth(n / 2 - 1).unwrap().0;
    format!(
        "{}…{}",
        s.chars().take(n / 2 - 1).collect::<String>(),
        &s[end..]
    )
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Saved {
    #[serde(default)]
    view: ViewPrefs,
    #[serde(default)]
    draft: Option<studio::Draft>,
    folder: String,
    group: usize,
    #[serde(default)]
    tabs: Vec<String>,
    #[serde(default)]
    pins: BTreeSet<String>,
    #[serde(default)]
    expanded: BTreeSet<String>,
    #[serde(default)]
    ratio: u16,
    #[serde(default)]
    recent: Vec<String>,
    marks: BTreeSet<String>,
    selected: String,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ViewPrefs {
    filter: String,
    offset: usize,
    zoom: u16,
    thumb: u16,
    pinned: bool,
    inspector: u16,
    grid: bool,
    detail: usize,
    text_y: f32,
    kind: u8,
    svg: u8,
}
#[derive(Default)]
pub(super) struct State {
    branches: tree_ui::Branches,
    branch_root: Option<String>,
    viewport: f32,
    inspector: u16,
    svg_bg: u8,
    text_y: f32,
    resume_view: Option<(usize, u16, usize)>,
    cursor: Option<usize>,
    work: work::Work,
    studio: studio::Studio,
    lab: lab::Lab,
    pub(crate) lookup: Option<String>,
    pub(crate) location: Option<(usize, usize)>,
    lib: Option<Arc<Output>>,
    content: Option<Arc<Output>>,
    pending: Option<(u64, Control)>,
    search_pending: bool,
    generation: u64,
    filter: String,
    folder: String,
    group: usize,
    rows: Vec<Hit>,
    offset: usize,
    selected: String,
    record: Option<usize>,
    partial: bool,
    marks: BTreeSet<String>,
    recent: Vec<String>,
    history: Vec<String>,
    notice: String,
    within: String,
    detail_page: usize,
    records: Vec<usize>,
    lines: Vec<std::ops::Range<usize>>,
    deep: bool,
}
impl Drop for State {
    fn drop(&mut self) {
        self.lab.thumb_stop.cancel();
        self.cancel()
    }
}
impl State {
    pub(crate) fn show_issues(&mut self, issues: &[(String, String)]) {
        self.cancel();
        self.close_tool();
        self.reset_detail();
        self.selected.clear();
        let mut report = inspect::Report {
            kind: 7,
            partial: issues.len() >= 2000,
            ..Default::default()
        };
        for (p, e) in issues {
            report.rows.push((p.clone(), format!("⚠ {p} · {e}"), 0));
        }
        let result = Arc::new(Output::Detail(Detail {
            report: Some(Box::new(report)),
            ..Default::default()
        }));
        self.lab.reports.insert(7, (result.clone(), 0));
        self.content = Some(result);
        self.work.filter = 3;
        self.studio.grid = false;
        self.studio.changed_only = false;
        self.filter.clear();
        self.list();
    }
    pub(crate) fn snapshot(&self) -> Saved {
        Saved {
            view: ViewPrefs {
                filter: self.filter.clone(),
                offset: self.lab.offset,
                zoom: self.lab.zoom,
                thumb: self.work.zoom,
                pinned: self.work.pinned,
                inspector: self.inspector,
                grid: self.studio.grid,
                detail: self.detail_page,
                text_y: self.text_y,
                kind: self.work.filter,
                svg: self.svg_bg,
            },
            draft: self.draft(),
            folder: self.folder.clone(),
            tabs: self.studio.tabs.clone(),
            pins: self.lab.pins.clone(),
            expanded: self.studio.expanded.clone(),
            ratio: self.studio.ratio,
            group: self.group,
            recent: self.recent.clone(),
            marks: self.marks.clone(),
            selected: self.selected.clone(),
        }
    }
    pub(crate) fn restore(&mut self, v: Saved) {
        let prefs = v.view;
        self.filter = prefs.filter;
        self.work.filter = match prefs.kind {
            1 | 2 | 4 => prefs.kind,
            _ => 0,
        };
        self.text_y = prefs.text_y.max(0.);
        self.work.zoom = if prefs.thumb == 0 {
            0
        } else {
            prefs.thumb.clamp(56, 176)
        };
        self.work.pinned = prefs.pinned;
        self.inspector = prefs.inspector.clamp(185, 380);
        self.studio.grid = prefs.grid;
        self.svg_bg = prefs.svg.min(2);
        self.resume_view = Some((prefs.offset, prefs.zoom.min(800), prefs.detail));
        self.studio.resume = v.draft;
        self.studio.tabs = v.tabs.into_iter().take(12).collect();
        self.lab.pins = v
            .pins
            .into_iter()
            .filter(|k| self.studio.tabs.contains(k))
            .collect();
        self.studio.expanded = v.expanded;
        if (20..=56).contains(&v.ratio) {
            self.studio.ratio = v.ratio;
        }
        self.recent = v.recent.into_iter().take(32).collect();
        self.marks = v.marks;
        self.group = v.group.min(GROUPS.len() - 1);
        self.selected = v.selected;
        self.folder = v.folder;
    }
    fn index_detail(&mut self) {
        self.lines.clear();
        self.records.clear();
        let Some(Output::Detail(d)) = self.content.as_deref() else {
            return;
        };
        let q = self.within.to_lowercase();
        if let Some(doc) = &d.doc {
            self.records
                .extend(doc.items.iter().enumerate().filter_map(|(i, r)| {
                    (q.is_empty()
                        || r.name.to_lowercase().contains(&q)
                        || r.kind.to_lowercase().contains(&q))
                    .then_some(i)
                }));
        } else {
            let mut pos = 0;
            for line in d.text.split_inclusive('\n') {
                let end = pos + line.len();
                if q.is_empty() || line.to_lowercase().contains(&q) {
                    self.lines.push(pos..end)
                }
                pos = end;
            }
        }
    }
    fn cancel(&mut self) {
        self.search_pending = false;
        if let Some((_, stop)) = self.pending.take() {
            stop.cancel()
        }
    }
    #[cfg(test)]
    pub(crate) fn import_loaded(&self) -> bool {
        self.library().is_some()
    }
    fn library(&self) -> Option<&reader::Library> {
        match self.lib.as_deref() {
            Some(Output::Library(l)) => Some(l),
            _ => None,
        }
    }
    fn detail(&self) -> Option<&Detail> {
        match self.content.as_deref() {
            Some(Output::Detail(d)) => Some(d),
            _ => None,
        }
    }
    fn tree_start(&mut self, apk: &str) -> Task<Msg> {
        self.lab.offset = 0;
        Task::batch([
            self.thumbs(apk),
            iced::widget::operation::scroll_to(
                "resource-tree",
                iced::widget::scrollable::AbsoluteOffset::<f32>::default(),
            ),
        ])
    }
    fn tree_mode(&self) -> bool {
        self.group == 0
            && self.filter.is_empty()
            && self.work.filter == 0
            && !self.studio.changed_only
            && !self.studio.grid
    }
    fn row_height(&self) -> f32 {
        if self.tree_mode() && !self.lab.details {
            ROW_HEIGHT
        } else {
            38.
        }
    }
    fn reveal_path(&mut self, p: &str, apk: &str) -> Task<Msg> {
        if !self.tree_mode() {
            return Task::none();
        }
        if !p.starts_with(&self.folder) {
            self.folder.clear();
            self.list();
        }
        let reveal = !self.rows.iter().any(|row| row.0 == p);
        if reveal {
            self.studio
                .expanded
                .extend(self.branches.ancestors(p).map(str::to_string));
            self.list();
        }
        let Some(i) = self.rows.iter().position(|row| row.0 == p) else {
            return Task::none();
        };
        let visible = (self.viewport / self.row_height()).floor().max(6.) as usize;
        if !reveal && i >= self.lab.offset && i < self.lab.offset + visible {
            return Task::none();
        }
        self.lab.offset = i
            .saturating_sub(visible / 2)
            .min(self.rows.len().saturating_sub(visible));
        Task::batch([
            self.thumbs(apk),
            iced::widget::operation::scroll_to(
                "resource-tree",
                iced::widget::scrollable::AbsoluteOffset {
                    x: 0.,
                    y: self.lab.offset as f32 * self.row_height(),
                },
            ),
        ])
    }
    fn list(&mut self) {
        self.cursor = None;
        self.lab.offset = 0;
        if self.search_pending {
            self.cancel()
        }
        self.partial = false;
        self.offset = 0;
        self.deep = false;
        if self.work.filter == 3 {
            self.rows = self
                .lab
                .reports
                .get(&7)
                .and_then(|(o, _)| {
                    if let Output::Detail(d) = o.as_ref() {
                        d.report.as_ref()
                    } else {
                        None
                    }
                })
                .map(|r| {
                    r.rows
                        .iter()
                        .filter(|(p, _, _)| !p.is_empty() && p.contains(&self.filter))
                        .map(|(p, label, _)| (p.clone(), label.clone(), None))
                        .collect()
                })
                .unwrap_or_default();
            return;
        }
        if self.work.filter == 4 {
            let q = self.filter.to_lowercase();
            self.rows = self
                .recent
                .iter()
                .filter(|p| p.to_lowercase().contains(&q))
                .map(|p| (p.clone(), p.rsplit('/').next().unwrap_or(p).into(), None))
                .collect();
            return;
        }
        if self.studio.changed_only || self.work.filter == 1 {
            let q = self.filter.to_lowercase();
            let mut paths = BTreeSet::new();
            for path in self
                .studio
                .changes
                .keys()
                .filter(|p| p.to_lowercase().contains(&q))
            {
                let mut open = true;
                for (i, _) in path.match_indices('/') {
                    let folder = &path[..=i];
                    paths.insert(folder.to_string());
                    if q.is_empty() && !self.studio.expanded.contains(folder) {
                        open = false;
                        break;
                    }
                }
                if open {
                    paths.insert(path.clone());
                }
            }
            self.rows = paths
                .into_iter()
                .map(|p| {
                    let label = p
                        .trim_end_matches('/')
                        .rsplit('/')
                        .next()
                        .unwrap_or(&p)
                        .to_string();
                    (p, label, None)
                })
                .collect();
            return;
        }
        if self.work.filter > 0 {
            self.rows = self
                .studio
                .changes
                .keys()
                .filter(|p| {
                    self.work.filter != 2
                        || self
                            .library()
                            .is_none_or(|l| l.restored.get(*p) != self.studio.changes.get(*p))
                })
                .filter(|p| p.to_lowercase().contains(&self.filter.to_lowercase()))
                .map(|p| (p.clone(), p.clone(), None))
                .collect();
            return;
        }
        if self.tree_mode()
            && self.branch_root.as_ref() != Some(&self.folder)
            && let Some(lib) = self.library()
        {
            self.branches =
                tree_ui::Branches::index(lib.files.iter().map(|f| f.path.as_str()), &self.folder);
            self.branch_root = Some(self.folder.clone());
        }
        let mut folders = BTreeSet::new();
        let mut rows = vec![];
        let query = self.filter.to_lowercase();
        if let Some(lib) = self.library() {
            for f in &lib.files {
                let p = &f.path;
                if work::finish::structured(&query) {
                    if group(self.group, p)
                        && (self.group != 8 || self.marks.contains(p))
                        && work::finish::matches_filter(
                            &query,
                            p,
                            self.studio
                                .changes
                                .get(p)
                                .map_or(f.unpacked, |b| b.len() as u64),
                        )
                    {
                        rows.push((
                            p.clone(),
                            p.rsplit('/').next().unwrap_or(p).to_owned(),
                            None,
                        ))
                    }
                    continue;
                }
                if self.group == 0 && query.is_empty() {
                    let Some(name) = p.strip_prefix(&self.folder) else {
                        continue;
                    };
                    let mut parent = self.folder.clone();
                    let mut show = true;
                    for dir in name.split('/').take(name.matches('/').count().min(128)) {
                        parent.push_str(dir);
                        parent.push('/');
                        if self.branches.joined(&parent) {
                            continue;
                        }
                        folders.insert(parent.clone());
                        if !self.studio.expanded.contains(&parent) {
                            show = false;
                            break;
                        }
                    }
                    if show {
                        rows.push((
                            p.clone(),
                            name[parent.len() - self.folder.len()..].into(),
                            None,
                        ));
                    }
                } else if group(self.group, p)
                    && (self.group != 9
                        || p.starts_with("assets/")
                        || lib.tech.iter().any(|tech| tech == "Flutter")
                        || lib.frameworks.contains(&"flutter"))
                    && (self.group != 11
                        || lib
                            .tech
                            .iter()
                            .any(|tech| tech == "ReactNative" || tech == "Hermes")
                        || p.ends_with(".bundle")
                        || p.ends_with(".hbc"))
                    && (self.group != 8 || self.marks.contains(p))
                    && (query.is_empty() || p.to_lowercase().contains(&query))
                {
                    rows.push((p.clone(), p.rsplit('/').next().unwrap_or(p).into(), None))
                }
            }
        }
        if self.group == 8 {
            for p in &self.marks {
                if p.contains("!/")
                    && (query.is_empty() || p.to_lowercase().contains(&query))
                    && !rows.iter().any(|r| &r.0 == p)
                {
                    rows.push((p.clone(), p.rsplit('/').next().unwrap_or(p).into(), None));
                }
            }
        }
        if self.group == 8 {
            rows.sort_by(|a, b| {
                let folder = |s: &String| s.rsplit_once('/').map(|v| v.0.to_owned());
                folder(&a.0).cmp(&folder(&b.0)).then(a.0.cmp(&b.0))
            });
        }
        self.rows = folders
            .into_iter()
            .map(|f| {
                let label = self.branches.label(&f, &self.folder).to_string();
                (f, label, None)
            })
            .chain(rows)
            .collect();
        if self.group == 0 && query.is_empty() && !self.studio.expanded.is_empty() {
            self.rows.sort_by_cached_key(|r| {
                r.0[self.folder.len()..]
                    .split_inclusive('/')
                    .map(|part| (!part.ends_with('/'), part.to_owned()))
                    .collect::<Vec<_>>()
            })
        }
    }
    fn reset_detail(&mut self) {
        self.studio.reset();
        self.lab.reset_view();
        self.content = None;
        self.lines.clear();
        self.records.clear();
        self.record = None;
        self.detail_page = 0;
        self.text_y = 0.;
        self.within.clear();
        self.notice.clear()
    }
    fn start(&mut self, apk: &str, job: Job) -> Task<Msg> {
        self.cancel();
        self.notice.clear();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.generation = id;
        self.lab.loading = if let Job::File(p, None) = &job {
            Some(p.clone())
        } else {
            None
        };
        let job = match job {
            Job::Load => self.studio.root.clone().map_or(Job::Load, Job::Resume),
            Job::File(p, key) => {
                self.studio.opened(&p, &self.lab.pins);
                if let Some(b) = self.studio.changes.get(&p) {
                    Job::Edited(p, b.clone())
                } else {
                    Job::File(p, key)
                }
            }
            Job::Hex(p) if self.studio.changes.contains_key(&p) => {
                Job::EditedHex(self.studio.changes[&p].clone())
            }
            Job::Save(p, d, None) => Job::Save(p.clone(), d, self.studio.changes.get(&p).cloned()),
            job => job,
        };
        self.search_pending = matches!(job, Job::Search(_));
        let stop = Control::default();
        self.pending = Some((id, stop.clone()));
        if let Some(p) = self.lab.loading.clone()
            && let Some(hit) = self.lab.cached(&p)
        {
            self.lab.loading = None;
            return Task::done(msg(Event::Ready(id, Ok(hit))));
        }
        let path = PathBuf::from(apk);
        let cache = self.lab.cache.clone();
        let changes = self.studio.changes.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || reader::cached(path, job, stop, cache, changes))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
                    .map(Arc::new)
            },
            move |r| msg(Event::Ready(id, r)),
        )
    }
}
#[derive(Clone, Debug)]
pub(crate) enum Event {
    Keyboard(iced::keyboard::Key),
    TextScrolled(f32),
    InspectorWidth(u16),
    SvgBg(u8),
    Work(work::Cmd),
    Studio(Action),
    Screen,
    Lab(lab::Action),
    Reload,
    Ready(u64, Result<Arc<Output>, String>),
    Cancel,
    Group(usize),
    Filter(String),
    Folder(String),
    ExpandTree(bool),
    TreeBounds(f32, f32),
    Toggle(String),
    Next(usize),
    Search,
    Open(String, Option<Key>),
    Info,
    Framework(&'static str),
    CopyText,
    Mark,
    Hex,
    Back,
    Save(bool),
    Destination(u64, String, Option<PathBuf>, Option<Arc<Vec<u8>>>),
    Within(String),
    DetailPage(usize),
    Record(usize),
    Object(i64, &'static str),
}
fn msg(e: Event) -> Msg {
    Msg::Resource(e)
}
impl App {
    pub(super) fn resource_key(&mut self, full: bool) {
        if self.resources.work.focus_image.is_some() {
            self.resources.close_tool();
            return;
        }
        if !full && (self.resources.work.mode.is_some() || self.resources.work.quick) {
            self.resources.close_tool();
            return;
        }
        let l = &mut self.resources.lab;
        if full {
            l.full = !l.full;
            l.popup = None
        } else if l.popup.take().is_none() {
            l.full = false
        }
        l.drag = None;
        l.resizing = false;
    }
    pub(super) fn ensure_resources(&mut self) -> Task<Msg> {
        if !self.apk.is_empty() && self.resources.lib.is_none() && self.resources.pending.is_none()
        {
            if self.resources.studio.ratio == 0 {
                self.resources.studio.ratio = 30;
            }
            self.resources.studio.root = self.session.as_ref().map(|dir| dir.join("resources"));
            self.resources.start(&self.apk, Job::Load)
        } else {
            Task::none()
        }
    }
    pub(super) fn resource_event(&mut self, event: Event) -> Task<Msg> {
        use Event::*;
        if matches!(event, Screen) {
            self.resource_key(true);
            return Task::none();
        }
        let s = &mut self.resources;
        if !matches!(
            event,
            Work(work::Cmd::Pulse | work::Cmd::Hash(..) | work::Cmd::Hover(_) | work::Cmd::Mods(_))
                | Ready(..)
                | Studio(Action::Thumbs(..))
                | TextScrolled(_)
                | TreeBounds(..)
                | Lab(lab::Action::Scroll(_))
        ) {
            s.lab.popup = None
        }
        if s.studio.writing && !matches!(event, Ready(..)) {
            return Task::none();
        }
        if s.studio.editor.is_some() && !matches!(event, Ready(..) | Studio(_)) {
            return Task::none();
        }
        if matches!(
            event,
            Open(..)
                | Info
                | Framework(..)
                | Group(..)
                | Folder(..)
                | Lab(lab::Action::Menu(_))
                | Studio(
                    Action::Build(..)
                        | Action::Undo
                        | Action::Redo
                        | Action::Clear
                        | Action::Revert(..)
                        | Action::Picked(..)
                )
        ) {
            s.close_tool()
        }
        match event {
            Work(c) => return self.resource_work_event(c),
            Screen => {}
            Lab(a) => return self.lab_event(a),
            Studio(a) => return self.resource_action(a),
            Reload => {
                let saved = s.snapshot();
                *s = State::default();
                s.restore(saved);
                return self.ensure_resources();
            }
            Cancel => s.cancel(),
            Ready(id, result) => {
                if s.pending.as_ref().map(|v| v.0) != Some(id) {
                    return Task::none();
                }
                s.pending = None;
                s.studio.writing = false;
                s.search_pending = false;
                match result {
                    Err(e) => s.notice = e,
                    Ok(r) => match &*r {
                        Output::Changed(c) => {
                            s.lab.invalidate();
                            s.studio.commit(c.clone());
                            s.work.cell_saved();
                            s.work.toast =
                                Some((std::time::Instant::now(), format!("✓  Δ {}", c.len())));
                            s.reset_detail();
                            s.list();
                            let task = if !s.selected.is_empty() {
                                s.start(&self.apk, Job::File(s.selected.clone(), None))
                            } else {
                                Task::none()
                            };
                            return Task::batch([task, s.thumbs(&self.apk)]);
                        }
                        Output::Library(lib) => {
                            s.studio.changes = lib.restored.clone();
                            if let Some(oldest) = lib.revisions.last() {
                                s.studio.changes = oldest.clone();
                                for rev in lib.revisions.iter().rev().skip(1).chain([&lib.restored])
                                {
                                    if &s.studio.changes != rev {
                                        s.studio.commit(rev.clone())
                                    }
                                }
                            }
                            if !lib.files.iter().any(|e| e.path.starts_with(&s.folder)) {
                                s.folder.clear()
                            }
                            let available = |p: &str| {
                                lib.files.iter().any(|e| {
                                    e.path == p
                                        || p.split_once("!/")
                                            .is_some_and(|(parent, _)| parent == e.path)
                                })
                            };
                            s.recent.retain(|p| available(p));
                            s.studio.tabs.retain(|p| available(p));
                            s.marks.retain(|p| available(p));
                            if !available(&s.selected) {
                                s.selected.clear()
                            }
                            s.lib = Some(r);
                            s.branch_root = None;
                            s.list();
                            let first = s
                                .resume_view
                                .as_ref()
                                .map_or(0, |x| x.0)
                                .min(s.rows.len().saturating_sub(1));
                            s.lab.offset = first;
                            let scroll = iced::widget::operation::scroll_to(
                                "resource-tree",
                                iced::widget::scrollable::AbsoluteOffset {
                                    x: 0.,
                                    y: first as f32 * s.row_height(),
                                },
                            );
                            if std::mem::take(&mut s.work.enter_flutter) {
                                return self
                                    .resource_work_event(work::Cmd::Show(work::Mode::Flutter));
                            }
                            if !s.selected.is_empty() {
                                let path = s.selected.clone();
                                if let Some(i) = s.rows.iter().position(|r| r.0 == path) {
                                    s.offset = i / PAGE * PAGE
                                }
                                return Task::batch([
                                    scroll,
                                    s.start(&self.apk, Job::File(path, None)),
                                    s.thumbs(&self.apk),
                                ]);
                            }
                            s.resume_view = None;
                            return Task::batch([scroll, s.thumbs(&self.apk)]);
                        }
                        Output::Detail(d) => {
                            if d.report.is_none() && !s.selected.is_empty() {
                                s.recent.retain(|p| p != &s.selected);
                                s.recent.insert(0, s.selected.clone());
                                s.recent.truncate(32);
                                if s.work.filter == 4 {
                                    s.list();
                                }
                            }
                            if let Some(report) = &d.report {
                                s.lab.reports.insert(report.kind, (r.clone(), 0));
                            }
                            if s.lab.matrix {
                                s.lab.translations = true
                            }
                            s.lab.hex |= d.binary;
                            s.lab.preview = (d.drawing.is_some() || d.source && d.png.is_some())
                                && s.lab.line.is_none()
                                && !s.lab.source_requested;
                            s.lab.links_open = d.links.len() <= 3;
                            s.lab.store(&r);
                            s.record = d.selected;
                            s.studio.mesh = d.mesh.as_ref().map(|g| studio::wireframe(g, 0));
                            s.content = Some(r);
                            s.index_detail();
                            s.resume_draft();
                            if let Some((job, name)) = s.work.translation.take()
                                && id == job
                                && let Some(i) = s
                                    .detail()
                                    .and_then(|d| d.cells.iter().position(|v| v.name == name))
                            {
                                return self.resource_action(Action::Select(i));
                            }
                            s.detail_page = s
                                .lab
                                .line
                                .unwrap_or_else(|| s.record.unwrap_or(0) / PAGE * PAGE);
                            if let Some((_, zoom, page)) = s.resume_view.take() {
                                s.lab.zoom = zoom;
                                if page < s.lines.len() {
                                    s.detail_page = page
                                }
                            }
                            if let Some(index) = s.studio.tabs.iter().position(|p| p == &s.selected)
                            {
                                let tools = s.lab.reports.len() + usize::from(s.lab.translations);
                                let x = if s.lab.matrix {
                                    0.
                                } else {
                                    (tools + index) as f32
                                        / (tools + s.studio.tabs.len() - 1).max(1) as f32
                                };
                                return Task::batch([
                                    iced::widget::operation::scroll_to(
                                        "resource-detail",
                                        iced::widget::scrollable::AbsoluteOffset {
                                            x: 0.,
                                            y: s.text_y,
                                        },
                                    ),
                                    iced::widget::operation::snap_to(
                                        "resource-tabs",
                                        iced::widget::operation::RelativeOffset { x, y: 0. },
                                    ),
                                ]);
                            }
                        }
                        Output::Matches(rows, limited) => {
                            s.rows = rows.clone();
                            s.deep = true;
                            s.partial = *limited;
                            s.offset = 0;
                            return s.tree_start(&self.apk);
                        }
                        Output::Saved(path) => s.notice = path.display().to_string(),
                    },
                }
            }
            Group(g) => {
                s.work.filter = 0;
                s.studio.changed_only = false;
                s.studio.grid = false;
                s.group = g;
                s.folder.clear();
                s.list();
                return s.tree_start(&self.apk);
            }
            TreeBounds(y, height) => {
                s.viewport = height;
                return self.lab_event(lab::Action::Scroll(y));
            }
            ExpandTree(all) => {
                if all {
                    s.studio.expanded.extend(s.branches.folders.iter().cloned())
                } else {
                    s.studio.expanded.clear()
                }
                s.list();
                return s.tree_start(&self.apk);
            }
            Toggle(k) => {
                let focus = k.clone();
                let first = s.lab.offset;
                if !s.studio.expanded.remove(&k) {
                    s.studio.expanded.insert(k);
                }
                s.list();
                s.lab.offset = first.min(s.rows.len().saturating_sub(1));
                s.cursor = s.rows.iter().position(|r| r.0 == focus);
                return s.thumbs(&self.apk);
            }
            Folder(p) => {
                s.work.filter = 0;
                s.lab.hidden = false;
                s.studio.changed_only = false;
                s.studio.grid = false;
                s.folder = p;
                s.group = 0;
                s.filter.clear();
                s.list();
                return s.tree_start(&self.apk);
            }
            TextScrolled(y) => s.text_y = y,
            InspectorWidth(n) => s.inspector = n.clamp(185, 380),
            SvgBg(n) => s.svg_bg = n,
            Keyboard(key) => {
                use iced::keyboard::{Key, key::Named};
                if s.work.mode.is_some() || s.pending.is_some() {
                    return Task::none();
                }
                if matches!(key, Key::Character(_)) {
                    return iced::widget::operation::focus("resource-filter");
                }
                if s.rows.is_empty() {
                    return Task::none();
                }
                let current = s
                    .cursor
                    .or_else(|| s.rows.iter().position(|r| r.0 == s.selected));
                let n = match key {
                    Key::Named(Named::Home) => 0,
                    Key::Named(Named::End) => s.rows.len() - 1,
                    Key::Named(k @ (Named::ArrowLeft | Named::ArrowRight)) if s.tree_mode() => {
                        let i = current.unwrap_or(0).min(s.rows.len() - 1);
                        let p = &s.rows[i].0;
                        if p.ends_with('/')
                            && (k == Named::ArrowLeft) == s.studio.expanded.contains(p)
                        {
                            let p = p.clone();
                            return self.resource_event(Toggle(p));
                        }
                        if k == Named::ArrowRight {
                            if p.ends_with('/')
                                && s.rows.get(i + 1).is_some_and(|r| r.0.starts_with(p))
                            {
                                i + 1
                            } else {
                                i
                            }
                        } else {
                            s.rows[..i]
                                .iter()
                                .rposition(|r| r.0.ends_with('/') && p.starts_with(&r.0))
                                .unwrap_or(i)
                        }
                    }
                    Key::Named(Named::ArrowDown) => {
                        current.map_or(0, |i| i + 1).min(s.rows.len() - 1)
                    }
                    Key::Named(Named::ArrowUp) => current.unwrap_or_default().saturating_sub(1),
                    Key::Named(Named::Enter) => {
                        let (p, _, k) =
                            s.rows[current.filter(|i| *i < s.rows.len()).unwrap_or(0)].clone();
                        return self.resource_event(if p.ends_with('/') {
                            Toggle(p)
                        } else {
                            Open(p, k)
                        });
                    }
                    Key::Named(Named::Delete) => {
                        if let Some(i) = current.filter(|i| *i < s.rows.len()) {
                            let p = s.rows[i].0.clone();
                            if s.group == 8 {
                                s.marks.remove(&p);
                                s.list()
                            } else if s.studio.changes.contains_key(&p) {
                                return self.resource_action(Action::Revert(p));
                            }
                        }
                        return Task::none();
                    }
                    _ => return Task::none(),
                };
                s.cursor = Some(n);
                if s.studio.grid && !(s.offset..s.offset + PAGE).contains(&n) {
                    s.offset = n / PAGE * PAGE;
                    return s.tree_start(&self.apk);
                }
                let visible = (s.viewport / s.row_height()).floor().max(6.) as usize;
                if !s.studio.grid && (n < s.lab.offset || n >= s.lab.offset + visible) {
                    s.lab.offset = if n < s.lab.offset {
                        n
                    } else {
                        (n + 1).saturating_sub(visible)
                    };
                    return iced::widget::operation::scroll_to(
                        "resource-tree",
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.,
                            y: s.lab.offset as f32 * s.row_height(),
                        },
                    );
                }
            }
            Filter(q) => {
                s.lab.hidden = false;
                s.lab.narrow_tree = true;
                s.filter = q;
                s.list();
                return s.tree_start(&self.apk);
            }
            Next(n) => {
                s.offset = n;
                return s.thumbs(&self.apk);
            }
            Search if work::finish::structured(&s.filter) => s.list(),
            Search if s.lib.is_some() && !s.filter.trim().is_empty() => {
                let q = s.filter.trim().trim_start_matches('@');
                if q.strip_prefix("0x")
                    .or_else(|| q.strip_prefix("0X"))
                    .is_some_and(|v| v.len() == 8 && v.bytes().all(|c| c.is_ascii_hexdigit()))
                    || s.filter.trim().starts_with('@') && q.contains('/')
                    || q.len() == 10 && q.parse::<u32>().is_ok()
                {
                    return self.lab_event(lab::Action::Menu(1));
                }
                return s.start(&self.apk, Job::Search(s.filter.trim().into()));
            }
            Search => s.list(),
            Info if s.lib.is_none() => {}
            Info => {
                s.cancel();
                s.selected.clear();
                s.reset_detail()
            }
            Framework(k) => {
                s.selected.clear();
                s.reset_detail();
                return s.start(&self.apk, Job::Framework(k));
            }
            Open(p, key) => {
                s.cursor = None;
                s.resume_view = None;
                if !s.selected.is_empty() && s.selected != p {
                    if s.history.len() >= 64 {
                        s.history.remove(0);
                    }
                    s.history.push(s.selected.clone())
                }
                s.work.anchor = p.clone();
                s.selected = p.clone();
                s.reset_detail();
                return Task::batch([
                    s.reveal_path(&p, &self.apk),
                    s.start(&self.apk, Job::File(p, key)),
                ]);
            }
            Back => {
                s.reset_detail();
                if let Some(p) = s.history.pop() {
                    s.selected = p.clone();
                    return Task::batch([
                        s.reveal_path(&p, &self.apk),
                        s.start(&self.apk, Job::File(p, None)),
                    ]);
                }
                s.selected.clear();
            }
            Hex => {
                s.reset_detail();
                s.lab.hex = true;
                return s.start(&self.apk, Job::Hex(s.selected.clone()));
            }
            CopyText => {
                return iced::clipboard::write(
                    s.detail().map(|d| d.text.clone()).unwrap_or_default(),
                );
            }
            Mark => {
                if !s.marks.remove(&s.selected) {
                    s.marks.insert(s.selected.clone());
                }
                if s.group == 8 {
                    s.list()
                }
            }
            Save(converted) => {
                let id = s.generation;
                let p = s.selected.clone();
                let mut name = p
                    .rsplit('/')
                    .next()
                    .filter(|n| !n.is_empty())
                    .unwrap_or("report")
                    .replace(['\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                let bytes = if converted {
                    let Some(d) = s.detail() else {
                        return Task::none();
                    };
                    if let Some(ext) = d.decoded {
                        name = format!("{}.decoded.{ext}", name.trim_end_matches(".xml"));
                        Some(Arc::new(d.text.as_bytes().to_vec()))
                    } else if let Some((ext, data)) = &d.export {
                        name.push('.');
                        name.push_str(ext);
                        Some(data.clone())
                    } else {
                        return Task::none();
                    }
                } else {
                    None
                };
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_file_name(name)
                            .save_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    move |dest| msg(Destination(id, p.clone(), dest, bytes.clone())),
                );
            }
            Destination(id, p, Some(dest), bytes) if id == s.generation && s.selected == p => {
                return s.start(&self.apk, Job::Save(p, dest, bytes));
            }
            Destination(..) => {}
            Within(q) => {
                s.within = q;
                s.index_detail();
                s.detail_page = 0;
            }
            DetailPage(i) => {
                s.detail_page = i;
                s.text_y = 0.;
                return iced::widget::operation::scroll_to(
                    "resource-detail",
                    iced::widget::scrollable::AbsoluteOffset::<f32>::default(),
                );
            }
            Record(i) => {
                s.record = Some(i);
                if !s.records.contains(&i) {
                    s.within.clear();
                    s.index_detail();
                }
                if let Some(n) = s.records.iter().position(|&r| r == i) {
                    s.detail_page = n / PAGE * PAGE
                }
            }
            Object(id, kind) => {
                let p = s.selected.clone();
                s.history.push(p.clone());
                s.reset_detail();
                return s.start(&self.apk, Job::Unity(p, id, kind));
            }
        }
        Task::none()
    }
}
fn pager(app: &App, start: usize, total: usize, detail: bool) -> Element<'static, Msg> {
    let jump = |i| {
        msg(if detail {
            Event::DetailPage(i)
        } else {
            Event::Next(i)
        })
    };
    row![
        design::tool(
            chrome::PREV,
            app.tr("ResPrevPage"),
            (start > 0).then(|| jump(start.saturating_sub(PAGE)))
        ),
        text(format!(
            "{}–{} / {}",
            (start + 1).min(total),
            (start + PAGE).min(total),
            total
        ))
        .size(12)
        .width(Fill)
        .center(),
        design::tool(
            chrome::NEXT,
            app.tr("ResNextPage"),
            (start + PAGE < total).then(|| jump(start + PAGE))
        )
    ]
    .align_y(iced::Center)
    .spacing(4)
    .into()
}
fn code(s: String) -> Element<'static, Msg> {
    text(s)
        .font(design::CODE)
        .size(13)
        .wrapping(iced::widget::text::Wrapping::Glyph)
        .into()
}
impl App {
    fn resource_build_ready(&self) -> bool {
        !self.apk.is_empty()
            && self.running.is_none()
            && self.resources.library().is_some()
            && self.resources.pending.is_none()
            && !self.resources.locked()
            && (self.resources.changed() || self.explorer.has_changes())
    }
    pub(super) fn resource_view(&self) -> Element<'_, Msg> {
        iced::widget::responsive(move |size| {
            let base = self.resource_area(size.width);
            let base = self.resource_popup(base, size);
            let s = &self.resources;
            if s.work.hover
                && s.work.mode.is_none()
                && !s.locked()
                && !s.selected.is_empty()
                && access(&s.selected) != "AssetReadOnly"
                && s.detail().is_some()
                && !(size.width < 440. && s.lab.narrow_tree)
            {
                return base;
            }
            if s.work.hover || s.work.toast.is_some() {
                let message = if s.work.hover {
                    format!("↓  APK  /  {}", short(&s.selected, 50))
                } else {
                    s.work.toast.as_ref().unwrap().1.clone()
                };
                return iced::widget::stack![
                    base,
                    container(
                        container(text(message).font(BOLD))
                            .padding(12)
                            .style(design::popup)
                    )
                    .center_x(Fill)
                    .height(Fill)
                    .align_y(if s.work.hover {
                        iced::alignment::Vertical::Center
                    } else {
                        iced::Bottom
                    })
                    .padding(24)
                ]
                .into();
            }
            base
        })
        .into()
    }
    fn resource_area(&self, width: f32) -> Element<'_, Msg> {
        let light = !design::selected(&self.settings.theme_mode)
            .extended_palette()
            .is_dark;
        use Event::*;
        let s = &self.resources;
        let busy = s.pending.is_some();
        let mut body = column![].spacing(5);
        if s.work.mode.is_none() && !s.work.quick {
            body = body.push(self.resource_toolbar(width))
        }
        if busy {
            body = body.push(text(self.tr("ResourceBusy")).size(13).style(design::muted))
        }
        if !s.notice.is_empty() {
            body = body.push(
                if let Some(message) = crate::i18n::archive_error(self.lang(), &s.notice) {
                    text(message).size(13).style(text::danger)
                } else {
                    text(short(&s.notice, 120)).size(13)
                },
            )
        }
        let Some(lib) = s.library() else {
            if busy {
                return body.push(crate::explorer::skeleton()).height(Fill).into();
            }
            return body
                .push(
                    container(
                        column![
                            text(self.tr("ResourceExplorer")).size(24).font(BOLD),
                            text("Android  ·  Flutter  ·  Unity  ·  React Native"),
                            button(self.tr("OpenApk")).on_press(Msg::Browse(Field::Apk))
                        ]
                        .spacing(14)
                        .align_x(iced::Center),
                    )
                    .center(Fill),
                )
                .height(Fill)
                .into();
        };
        if let Some(mode) = s.work.mode {
            return body.push(self.work_panel(mode)).height(Fill).into();
        }
        if !s.work.quick
            && let Some(tabs) = self.resource_tabs()
        {
            body = body.push(tabs)
        }
        if !(width < 440. && s.lab.narrow_tree)
            && let Some(panel) = self.lab_panel()
        {
            return body.push(panel).height(Fill).into();
        }
        let label = |key: &'static str| match key {
            "ELF" | "XML" | "JSON" | "Flutter" | "Unity" | "React Native" => key,
            _ => self.tr(key),
        };
        let choices: Vec<_> = GROUPS.iter().copied().map(label).collect();
        let drawer = !s.work.quick && width < 440. && s.lab.narrow_tree;
        let hidden = s.work.quick || s.lab.hidden || width < 440.;
        let tree_width =
            (width * s.studio.ratio.max(20) as f32 / 100.).clamp(164., (width - 285.).max(164.));
        let pane_width = if hidden {
            width
        } else {
            width - tree_width - 10.
        };
        let mut left = column![
            row![
                pick_list(choices.clone(), Some(choices[s.group]), move |v| msg(
                    Group(GROUPS.iter().position(|k| label(k) == v).unwrap_or(0))
                ))
                .width(Fill)
                .text_size(13)
                .padding(5),
                design::tool(
                    design::OPTIONS,
                    self.tr("BarView"),
                    Some(chrome::open(chrome::Popup::View))
                )
            ]
            .align_y(iced::Center)
        ]
        .spacing(4);
        let mut layouts = row![].spacing(3);
        for (n, key) in ["AssetTree", "ResList", "AssetGallery"].iter().enumerate() {
            let active = if s.studio.grid {
                n == 2
            } else if s.group == 0 {
                n == 0
            } else {
                n == 1
            };
            layouts = layouts.push(chrome::label(
                self.tr(key),
                work::send(work::Cmd::Layout(n as u8)),
                active,
            ));
        }
        left = left.push(layouts.wrap());
        let mut filters = row![].spacing(3);
        for (n, k) in [
            (4, "CodeRecent"),
            (1, "ChangedFiles"),
            (2, "NewEdits"),
            (3, "ProblemsPanel"),
        ] {
            let action = if n == 3 && !s.lab.reports.contains_key(&7) {
                lab::send(lab::Action::Menu(7))
            } else {
                work::send(work::Cmd::Filter(n))
            };
            filters = filters.push(chrome::label(self.tr(k), action, s.work.filter == n))
        }
        if !s.work.selected.is_empty() {
            filters = filters.push(chrome::label(
                format!("ZIP · {}", s.work.selected.len()),
                work::show(work::Mode::Export),
                true,
            ))
        }
        left = left.push(filters.wrap());
        if !s.folder.is_empty()
            && s.filter.is_empty()
            && s.work.filter == 0
            && !s.studio.changed_only
        {
            let parent = s
                .folder
                .trim_end_matches('/')
                .rsplit_once('/')
                .map_or(String::new(), |(p, _)| format!("{p}/"));
            left = left.push(
                row![
                    design::tool(
                        "M12 20V4M5 11l7-7 7 7",
                        self.tr("ResourceUp"),
                        Some(msg(Folder(parent)))
                    ),
                    text(short(&s.folder, 24)).size(13)
                ]
                .align_y(iced::Center),
            );
        }
        if s.partial {
            left = left.push(text(self.tr("ArchivePartial")).size(12))
        }
        if s.tree_mode() {
            let sticky = s
                .rows
                .get(s.lab.offset)
                .and_then(|row| row.0.trim_end_matches('/').rsplit_once('/'))
                .map_or("", |(path, _)| path);
            left = left.push(
                row![
                    text(if sticky.is_empty() {
                        format!("{} · {}", self.tr("ScanFiles"), lib.files.len())
                    } else {
                        short(sticky, ((tree_width - 84.) / 7.).max(4.) as usize)
                    })
                    .size(12)
                    .style(design::muted)
                    .width(Fill)
                    .wrapping(text::Wrapping::None),
                    design::tool(
                        "M12 4v16M4 12h16",
                        self.tr("NavExpand"),
                        Some(msg(ExpandTree(true)))
                    ),
                    design::tool(
                        "M4 12h16",
                        self.tr("NavCollapse"),
                        Some(msg(ExpandTree(false)))
                    )
                ]
                .align_y(iced::Center),
            )
        }
        let mut list = Column::new();
        let zoom = if s.work.zoom == 0 { 88 } else { s.work.zoom };
        let columns = (((if drawer { width } else { tree_width }) - 16.) / (zoom as f32 + 8.))
            .floor()
            .max(1.) as usize;
        // Grid::height applies to the entire grid. Let each row measure its tiles.
        let mut grid = iced::widget::Grid::new()
            .columns(columns)
            .spacing(4)
            .height(iced::Length::Shrink);
        if s.studio.grid {
            left = left.push(
                row![
                    text("−"),
                    iced::widget::slider(56..=176, zoom, |v| work::send(work::Cmd::Zoom(v))),
                    text("+")
                ]
                .spacing(5)
                .align_y(iced::Center),
            )
        }

        if s.rows.is_empty() {
            list = list.push(
                column![
                    text(self.tr("TreeEmpty")).size(13).style(design::muted),
                    button(text(self.tr("TreeReset")).size(13))
                        .style(design::secondary)
                        .on_press(msg(Folder(String::new())))
                ]
                .spacing(8),
            )
        }
        let height = s.row_height();
        let window = if s.studio.grid {
            PAGE
        } else {
            PAGE.max((s.viewport / height).ceil() as usize + 12)
        };
        let start = if s.studio.grid {
            s.offset
        } else {
            s.lab
                .offset
                .saturating_sub(6)
                .min(s.rows.len().saturating_sub(window))
        };
        if !s.studio.grid && start > 0 {
            list = list.push(space().height(height * start as f32))
        }
        for (p, name, key) in s.rows.iter().skip(start).take(window) {
            let dir = p.ends_with('/');
            let active = s
                .cursor
                .and_then(|i| s.rows.get(i))
                .map_or(s.selected == *p, |r| r.0 == *p);
            let depth = if s.tree_mode() {
                s.branches.ancestors(p).count()
            } else {
                0
            };
            let indent = 12 * depth.min(10);
            let room = ((tree_width - 72. - indent as f32) / 8.).max(5.) as usize;
            let mut title = column![
                text(format!(
                    "{}{}",
                    if s.studio.changes.contains_key(p)
                        || dir && s.studio.changes.keys().any(|k| k.starts_with(p))
                    {
                        "● "
                    } else {
                        ""
                    },
                    short(name, room)
                ))
                .size(13)
                .font(if dir { MEDIUM } else { design::UI })
            ]
            .spacing(2)
            .width(Fill);
            if !dir && s.group == 8 {
                title = title.push(
                    text(short(p.rsplit_once('/').map_or("/", |x| x.0), room))
                        .size(11)
                        .style(design::muted),
                )
            } else if !dir && s.group == 9 && !s.lab.details {
                title = title.push(text(self.tr(access(p))).size(11).style(design::muted))
            } else if !dir
                && s.lab.details
                && let Ok(i) = lib.files.binary_search_by(|f| f.path.cmp(p))
            {
                let f = &lib.files[i];
                title = title.push(
                    text(format!("{}  →  {}", size(f.packed), size(f.unpacked)))
                        .size(11)
                        .style(design::muted),
                )
            } else if !dir && (s.group != 0 || !s.filter.is_empty() || s.deep) {
                title = title.push(text(short(p, room + 3)).size(11).style(design::muted))
            }
            let action = if dir {
                Toggle(p.clone())
            } else if !p.contains("!/") && s.work.mods.shift() {
                Work(work::Cmd::Range(p.clone()))
            } else if !p.contains("!/") && s.work.mods.command() {
                Work(work::Cmd::Select(p.clone()))
            } else {
                Open(p.clone(), key.clone())
            };
            let marked = s.studio.changes.contains_key(p)
                || dir && s.studio.changes.keys().any(|k| k.starts_with(p));
            if s.work.selected.contains(p) {
                title = title.push(text("✓ ZIP").size(11))
            }
            let kind = (2..=7).find(|g| group(*g, p));
            let glyph = chrome::glyph(p, s.studio.expanded.contains(p), s.marks.contains(p));
            let item = button(
                row![
                    tree_ui::guides(depth),
                    s.tree_mode().then(|| text(if !dir {
                        " "
                    } else if s.studio.expanded.contains(p) {
                        "▾"
                    } else {
                        "▸"
                    })
                    .size(12)
                    .width(10)),
                    design::icon(glyph)
                        .width(16)
                        .height(16)
                        .style(move |t: &Theme, _| iced::widget::svg::Style {
                            color: Some(if marked {
                                t.palette().warning
                            } else if dir {
                                if t.extended_palette().is_dark {
                                    iced::color!(0xdca54b)
                                } else {
                                    iced::color!(0x94670b)
                                }
                            } else if active {
                                design::highlight(t)
                            } else {
                                match kind {
                                    Some(2) => t.palette().success,
                                    Some(3 | 4) => t.palette().warning,
                                    Some(5 | 6) => t.palette().primary,
                                    Some(7) => t.palette().danger,
                                    _ => {
                                        t.extended_palette().background.weak.text.scale_alpha(0.72)
                                    }
                                }
                            })
                        }),
                    title
                ]
                .spacing(6)
                .align_y(iced::Center),
            )
            .width(Fill)
            .height(height)
            .clip(true)
            .padding([0, 4])
            .on_press(msg(action.clone()))
            .style(move |t, status| tree_ui::style(t, status, active));
            if s.studio.grid {
                let preview: Element<'_, Msg> = match s.studio.thumbnails.get(p) {
                    Some(h) => iced::widget::image(h.clone())
                        .width(Fill)
                        .height(f32::from(zoom))
                        .content_fit(iced::ContentFit::Contain)
                        .into(),
                    None => container(design::icon(glyph).opacity(0.5_f32))
                        .center_x(Fill)
                        .center_y(f32::from(zoom))
                        .into(),
                };
                let available = if drawer { width } else { tree_width };
                let cell_width = (available - 13. - 4. * (columns - 1) as f32) / columns as f32;
                let room = ((cell_width - if marked { 22. } else { 10. }) / 6.5)
                    .floor()
                    .max(5.) as usize;
                let caption = if name.chars().count() > room {
                    short(
                        name.rsplit_once('.')
                            .map_or(name.as_str(), |(stem, _)| stem),
                        room,
                    )
                } else {
                    name.clone()
                };
                let tile = column![
                    preview,
                    text(if marked {
                        format!("● {caption}")
                    } else {
                        caption
                    })
                    .size(11)
                    .width(Fill)
                    .center()
                    .wrapping(text::Wrapping::None)
                ]
                .spacing(3)
                .align_x(iced::Center);
                let entry = button(tile)
                    .width(Fill)
                    .height(f32::from(zoom) + 28.)
                    .padding(4)
                    .clip(true)
                    .style(if active {
                        design::segment
                    } else {
                        design::secondary
                    })
                    .on_press(msg(action));
                grid = grid.push(
                    iced::widget::tooltip(
                        iced::widget::mouse_area(entry)
                            .on_right_press(lab::send(lab::Action::OpenMenu(p.clone()))),
                        container(text(p).size(12))
                            .max_width(450)
                            .padding(5)
                            .style(design::panel),
                        iced::widget::tooltip::Position::Right,
                    )
                    .delay(std::time::Duration::from_millis(450)),
                );
            } else {
                let item = iced::widget::mouse_area(item)
                    .on_right_press(lab::send(lab::Action::OpenMenu(p.clone())));
                list = if let Some(h) = s.studio.thumbnails.get(p) {
                    list.push(iced::widget::tooltip(
                        item,
                        column![
                            iced::widget::image(h.clone()).width(104).height(84),
                            text(p).size(12)
                        ]
                        .width(320),
                        iced::widget::tooltip::Position::Right,
                    ))
                } else {
                    list.push(
                        iced::widget::tooltip(
                            item,
                            container(text(p).size(12))
                                .max_width(450)
                                .padding(5)
                                .style(design::panel),
                            iced::widget::tooltip::Position::Right,
                        )
                        .delay(std::time::Duration::from_millis(450)),
                    )
                }
            }
        }
        if s.studio.grid && !s.rows.is_empty() {
            list = list.push(grid)
        } else if s.rows.len() > start + window {
            list = list.push(space().height((s.rows.len() - start - window) as f32 * height))
        }
        left = left.push(
            scrollable(
                container(list)
                    .padding(iced::Padding::default().right(13))
                    .width(Fill),
            )
            .id("resource-tree")
            .on_scroll(|v| msg(TreeBounds(v.absolute_offset().y, v.bounds().height)))
            .height(Fill),
        );
        if s.studio.grid && s.rows.len() > PAGE {
            left = left.push(pager(self, s.offset, s.rows.len(), false))
        }
        if drawer {
            return body.push(left).height(Fill).into();
        }
        let inspector_width = (s.inspector.max(185) as f32).min((pane_width - 410.).max(185.));
        let mut right = Column::new().spacing(8).width(Fill);
        if s.work.quick {
            right = right.push(row![
                text(short(&s.selected, 55)).width(Fill),
                design::tool(
                    design::CLOSE,
                    self.tr("CloseTab"),
                    Some(work::send(work::Cmd::Close))
                )
            ])
        } else if !s.selected.is_empty() {
            right = right.push(self.file_header(if s.work.pinned && pane_width >= 630. {
                pane_width - inspector_width
            } else {
                pane_width
            }))
        }
        if let Some(d) = s.detail()
            && d.report.is_some()
        {
            right = right.push(self.report_panel(d))
        } else if let Some(d) = s.detail()
            && let Some(panel) = self.asset_panel(d)
        {
            right = right.push(panel)
        } else if let Some(d) = s.detail() {
            if s.lab.preview
                && let Some(svg) = &d.drawing
            {
                let bg = s.svg_bg;
                let mut swatches = row![].spacing(6);
                for (i, label) in ["◩", "☀", "☾"].into_iter().enumerate() {
                    swatches =
                        swatches.push(chrome::label(label, msg(SvgBg(i as u8)), bg == i as u8))
                }
                right = right.push(swatches).push(
                    container(iced::widget::svg(svg.clone()).width(Fill).height(Fill))
                        .width(Fill)
                        .height(Fill)
                        .style(move |_| iced::widget::container::Style {
                            background: match bg {
                                1 => Some(iced::Color::WHITE.into()),
                                2 => Some(iced::Color::from_rgb8(26, 29, 36).into()),
                                _ => None,
                            },
                            ..Default::default()
                        }),
                )
            }
            if let Some(mesh) = &s.studio.mesh {
                right = right.push(studio::mesh_view(mesh.clone(), s.studio.angle))
            }
            if s.selected.is_empty()
                && let Some((ext, _)) = &d.export
            {
                right = right.push(
                    row![
                        design::tool(chrome::BACK, self.tr("ResourceInfo"), Some(msg(Info))),
                        space().width(Fill),
                        design::tool(design::DUP, self.tr("Copy"), Some(msg(CopyText))),
                        chrome::label(
                            format!("{} · .{ext}", self.tr("ResourceSave")),
                            msg(Save(true)),
                            false
                        )
                    ]
                    .align_y(iced::Center),
                )
            }
            let image_visible = d.png.is_some() && (!d.source || s.lab.preview);
            if image_visible && let Some(png) = &d.png {
                right = right.push(self.resource_picture(d, png.clone()))
            }
            if let Some(doc) = &d.doc {
                right = right.push(
                    self.clearable(self.tr("ResourceRecords"), &s.within)
                        .on_input(|v| msg(Within(v))),
                );
                let mut rows = Column::new().spacing(3);
                let count = s.records.len();
                for &i in s.records.iter().skip(s.detail_page).take(PAGE) {
                    let item = &doc.items[i];
                    let active = s.record == Some(i);
                    rows = rows.push(
                        button(
                            text(format!("{}  ·  {}", item.kind, short(&item.name, 64))).size(13),
                        )
                        .on_press(msg(Record(i)))
                        .width(Fill)
                        .style(move |t, status| {
                            if active {
                                chrome::flat(t, status, true)
                            } else {
                                chrome::flat(t, status, false)
                            }
                        }),
                    );
                }
                if !d.text.is_empty() {
                    right = right.push(text(short(&d.text, 90)).size(12))
                }
                right = right
                    .push(
                        scrollable(
                            container(rows)
                                .width(Fill)
                                .padding(iced::Padding::default().right(14)),
                        )
                        .height(Fill),
                    )
                    .push(pager(self, s.detail_page, count, true));
                if let Some(item) = s.record.and_then(|i| doc.items.get(i)) {
                    let mut details =
                        column![text(short(&item.name, 90)).font(BOLD).size(14)].spacing(5);
                    if let Some(id) = item.fields["id"]
                        .as_i64()
                        .filter(|_| item.fields.get("class").is_some())
                    {
                        details = details.push(
                            button(text(format!("{}  ›", item.kind)).size(13))
                                .on_press(msg(Object(id, item.kind))),
                        );
                    }
                    for link in item.links.iter().take(80) {
                        let action = if let Some(r) = doc.resolve(link) {
                            doc.items
                                .iter()
                                .position(|v| std::ptr::eq(v, r))
                                .map(Record)
                        } else if link.contains("!/")
                            || lib.files.binary_search_by(|e| e.path.cmp(link)).is_ok()
                        {
                            Some(Open(link.clone(), None))
                        } else {
                            None
                        };
                        details = details.push(
                            button(text(short(link, 76)).size(12))
                                .style(design::secondary)
                                .on_press_maybe(action.map(msg)),
                        );
                    }
                    let fields = serde_json::to_string_pretty(&item.fields).unwrap_or_default();
                    right = right.push(
                        scrollable(details.push(code(fields.chars().take(16384).collect())))
                            .height(Fill),
                    );
                }
            } else if !s.lab.preview
                && d.mesh.is_none()
                && (!d.text.is_empty() || !d.links.is_empty())
            {
                let mut view = Column::new().spacing(5);
                if !d.links.is_empty() && s.lab.line.is_none() {
                    view = view.push(
                        button(
                            row![
                                design::icon(if s.lab.links_open {
                                    "M6 9l6 6 6-6"
                                } else {
                                    chrome::NEXT
                                })
                                .width(14)
                                .height(14),
                                text(format!("{} ({})", self.tr("ResourceLink"), d.links.len()))
                                    .size(13)
                            ]
                            .spacing(5)
                            .align_y(iced::Center),
                        )
                        .style(|t, status| chrome::flat(t, status, false))
                        .on_press(lab::send(lab::Action::Links)),
                    );
                    if s.lab.links_open {
                        for p in d.links.iter().take(100) {
                            view = view.push(
                                button(text(short(p, 72)).size(13))
                                    .style(button::text)
                                    .on_press(msg(Open(p.clone(), None))),
                            )
                        }
                    }
                }
                if !image_visible {
                    right = right.push(
                        self.clearable(self.tr("Filter"), &s.within)
                            .on_input(|v| msg(Within(v))),
                    )
                }
                let count = s.lines.len();
                let lines = s
                    .lines
                    .iter()
                    .skip(s.detail_page)
                    .take(PAGE)
                    .enumerate()
                    .map(|(i, range)| {
                        let line =
                            short(d.text[range.clone()].trim_end_matches(['\r', '\n']), 2048);
                        if s.lab.line == Some(s.detail_page + i) && s.within.is_empty() {
                            format!("▶ {}  {line}", s.detail_page + i + 1)
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>();
                // Expand minified Flutter manifests only in the viewer. Copy, edit and export retain the original bytes.
                let formatted = if s.selected.starts_with("assets/flutter_assets/")
                    && s.selected.ends_with(".json")
                    && d.text.len() <= 256 << 10
                    && count == 1
                    && s.within.is_empty()
                    && s.lab.line.is_none()
                {
                    serde_json::from_str::<serde_json::Value>(&d.text)
                        .ok()
                        .and_then(|v| serde_json::to_string_pretty(&v).ok())
                        .filter(|v| v.len() < 512 << 10)
                } else {
                    None
                };
                view = view.push(syntax::view(
                    formatted.unwrap_or_else(|| lines.join("\n")),
                    light,
                    s.lab.cache.get().and_then(|v| v.as_ref().ok()),
                ));
                if image_visible {
                    right = right.push(text(short(&d.text, 80)).size(12))
                } else {
                    right = right.push(
                        scrollable(
                            container(view)
                                .padding(iced::Padding::default().right(14))
                                .width(Fill),
                        )
                        .id("resource-detail")
                        .on_scroll(|v| msg(TextScrolled(v.absolute_offset().y)))
                        .height(Fill),
                    );
                    if count > PAGE {
                        right = right.push(pager(self, s.detail_page, count, true))
                    }
                }
            }
        } else if !busy && s.selected.is_empty() {
            let mut actions = row![].spacing(4);
            for k in &lib.frameworks {
                actions = actions.push(chrome::label(
                    match *k {
                        "flutter" => "Flutter",
                        "unity" => "Unity",
                        _ => "Dart Kernel",
                    },
                    msg(Framework(k)),
                    false,
                ));
            }
            for (p, label) in [
                ("AndroidManifest.xml", "Manifest"),
                (assets::TABLE, self.tr("ResValues")),
            ] {
                if lib.files.iter().any(|f| f.path == p) {
                    actions = actions.push(chrome::label(label, msg(Open(p.into(), None)), false))
                }
            }
            if let Some(path) = lib.icons.iter().find(|p| group(2, p)) {
                actions = actions.push(chrome::label(
                    self.tr("ResourceIcon"),
                    msg(Open(path.clone(), None)),
                    false,
                ));
            }
            let apk = std::path::Path::new(&self.apk)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let mut summary = column![
                text(short(&apk, 56)).size(20).font(BOLD),
                text(format!(
                    "{}   ·   {}{}",
                    lib.files.len(),
                    size(lib.files.iter().map(|e| e.unpacked).sum()),
                    if lib.tech.is_empty() {
                        String::new()
                    } else {
                        format!("   ·   {}", lib.tech.join(" · "))
                    }
                ))
                .size(13)
                .style(design::muted),
                actions.wrap()
            ]
            .spacing(8);
            let mut groups = lib.summary.iter().collect::<Vec<_>>();
            groups.sort_by_key(|r| std::cmp::Reverse(r.2));
            let max = groups.first().map_or(1, |r| r.2.max(1)) as f32;
            for (name, n, bytes) in groups.into_iter().take(5) {
                summary = summary.push(
                    row![
                        text(short(name, 15)).width(112).size(13),
                        text(n.to_string()).size(12).width(48).style(design::muted),
                        iced::widget::progress_bar(0.0..=max, *bytes as f32)
                            .girth(4)
                            .style(|t: &Theme| iced::widget::progress_bar::Style {
                                background: t.palette().text.scale_alpha(0.08).into(),
                                bar: t.palette().text.scale_alpha(0.4).into(),
                                border: iced::Border::default().rounded(2)
                            }),
                        text(size(*bytes)).size(12).width(82).align_x(iced::Right)
                    ]
                    .align_y(iced::Center)
                    .spacing(6),
                )
            }
            summary = summary.push(
                row![
                    text(self.tr("ResLarge")).font(BOLD).size(15).width(Fill),
                    chrome::label(self.tr("ResSizes"), lab::send(lab::Action::Menu(4)), false)
                ]
                .align_y(iced::Center),
            );
            for &i in &lib.largest {
                let f = &lib.files[i];
                summary = summary.push(
                    button(
                        row![
                            design::icon(chrome::glyph(&f.path, false, false))
                                .width(15)
                                .height(15),
                            text(short(&f.path, 52)).size(13).width(Fill),
                            text(size(f.unpacked)).size(12).style(design::muted)
                        ]
                        .align_y(iced::Center)
                        .spacing(8),
                    )
                    .style(|t, s| chrome::flat(t, s, false))
                    .width(Fill)
                    .on_press(msg(Open(f.path.clone(), None))),
                )
            }
            right = right.push(
                scrollable(
                    container(summary)
                        .width(Fill)
                        .padding(iced::Padding::default().right(14)),
                )
                .height(Fill),
            );
        } else if !busy {
            right = right.push(button(self.tr("ResourceRaw")).on_press(msg(Hex)))
        }
        let mut workspace = row![].height(Fill);
        if !hidden {
            workspace = workspace
                .push(
                    container(left)
                        .padding([4, 5])
                        .width(tree_width)
                        .height(Fill),
                )
                .push(s.divider())
        }
        let preview = container(right).padding([4, 8]).width(Fill).height(Fill);
        if s.work.hover
            && !s.locked()
            && s.detail().is_some()
            && access(&s.selected) != "AssetReadOnly"
        {
            workspace = workspace.push(
                iced::widget::stack![
                    preview,
                    container(
                        container(
                            column![
                                text(self.tr("DropPreview")).font(BOLD),
                                text(short(&s.selected, 54)).size(13)
                            ]
                            .spacing(6)
                        )
                        .padding(18)
                        .style(design::popup)
                    )
                    .center(Fill)
                ]
                .width(Fill)
                .height(Fill),
            );
        } else {
            workspace = workspace.push(preview);
        }
        if !s.work.quick
            && s.work.pinned
            && let Some(f) = lib.files.iter().find(|f| f.path == s.selected)
        {
            let dims = s
                .detail()
                .and_then(|d| d.dimensions)
                .map_or(String::new(), |(x, y)| format!("{x} × {y}"));
            let hash = if s.work.hash.0 == s.generation {
                &s.work.hash.1
            } else {
                "…"
            };
            let data = format!(
                "{} · {}   {dims}\nZIP {} → {}\nSHA-256  {hash}",
                f.path.rsplit('.').next().unwrap_or(""),
                size(
                    s.studio
                        .changes
                        .get(&s.selected)
                        .map_or(f.unpacked, |v| v.len() as u64)
                ),
                size(f.unpacked),
                size(f.packed)
            );
            let fold = |bit: u8, key: &'static str| {
                chrome::label(
                    format!(
                        "{} {}",
                        if s.work.collapsed & bit == 0 {
                            "▾"
                        } else {
                            "▸"
                        },
                        self.tr(key)
                    ),
                    work::send(work::Cmd::Fold(bit)),
                    false,
                )
            };
            let mut props = column![
                row![
                    container(fold(1, "PropertiesDock")).width(Fill),
                    design::tool(
                        design::CLOSE,
                        self.tr("CloseTab"),
                        Some(work::send(work::Cmd::Pin))
                    )
                ],
                text(short(&f.path, 72)).size(12),
                text(self.tr(access(&f.path))).size(12)
            ]
            .spacing(6);
            if s.work.collapsed & 1 == 0 {
                props = props.push(
                    text(data)
                        .size(12)
                        .font(design::CODE)
                        .wrapping(iced::widget::text::Wrapping::Glyph),
                )
            }
            props = props.push(fold(2, "AssetUsage"));
            if s.work.collapsed & 2 == 0 {
                props = props.push(
                    row![
                        design::tool(
                            design::SEARCH,
                            self.tr("ResRefs"),
                            Some(lab::send(lab::Action::Query(s.selected.clone())))
                        ),
                        design::tool(
                            design::DECODE,
                            self.tr("ResourceSave"),
                            Some(msg(Save(false)))
                        ),
                        design::tool(
                            design::DUP,
                            self.tr("CopyPath"),
                            Some(lab::send(lab::Action::CopyPath(s.selected.clone())))
                        )
                    ]
                    .spacing(3),
                );
            }
            props = props.push(fold(4, "AssetHistory"));
            if s.work.collapsed & 4 == 0 {
                let n = s.studio.versions(&s.selected).count();
                props = props.push(
                    button(text(format!("{} ({n})", self.tr("FileHistory"))).size(12))
                        .style(design::secondary)
                        .on_press_maybe((n > 0).then(|| work::show(work::Mode::History))),
                );
            }
            if pane_width >= 630. {
                workspace = workspace.push(
                    container(
                        column![
                            iced::widget::slider(
                                185..=((pane_width - 410.).clamp(185., 380.) as u16),
                                inspector_width as u16,
                                |v| msg(InspectorWidth(v))
                            ),
                            scrollable(props).height(Fill)
                        ]
                        .spacing(6),
                    )
                    .padding(6)
                    .width(inspector_width)
                    .style(design::popup),
                )
            } else {
                body = body.push(scrollable(props).height(108))
            }
        }
        let area = body
            .push(workspace)
            .push(self.resource_status(width))
            .height(Fill);
        let area = iced::widget::mouse_area(area);
        if s.lab.resizing {
            area.on_move(move |p| lab::send(lab::Action::Move((p.x * 100. / width.max(1.)) as u16)))
                .on_release(lab::send(lab::Action::Resize(false)))
                .on_exit(lab::send(lab::Action::Resize(false)))
                .into()
        } else {
            area.into()
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
