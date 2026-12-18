//! One resource workspace per shared APK.
use super::*;
use iced::widget::column;
use pulse_inspect::{deep::Control, desktop::Key};
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicU64, Ordering},
};
mod reader;
mod studio;
pub(crate) use studio::{Action, saved_changes};
mod assets;
mod inspect;
pub(crate) use inspect::validate_edits;
mod colors;
mod lab;
mod render;
mod syntax;
use reader::{Detail, Job, Output};
static NEXT: AtomicU64 = AtomicU64::new(1);
const PAGE: usize = 48;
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
            "png" | "jpg" | "jpeg" | "svg" | "webp" | "gif"
        ),
        3 => matches!(ext.as_str(), "ogg" | "mp3" | "wav" | "flac"),
        4 => matches!(ext.as_str(), "ttf" | "otf"),
        5 => ext == "xml",
        6 => matches!(ext.as_str(), "json" | "arb"),
        7 => ext == "so",
        9 => p.starts_with("assets/flutter_assets/"),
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
    marks: BTreeSet<String>,
    selected: String,
}
#[derive(Default)]
pub(super) struct State {
    studio: studio::Studio,
    lab: lab::Lab,
    pub(crate) lookup: Option<String>,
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
    pub(crate) fn snapshot(&self) -> Saved {
        Saved {
            draft: self.draft(),
            folder: self.folder.clone(),
            tabs: self.studio.tabs.clone(),
            pins: self.lab.pins.clone(),
            expanded: self.studio.expanded.clone(),
            ratio: self.studio.ratio,
            group: self.group,
            marks: self.marks.clone(),
            selected: self.selected.clone(),
        }
    }
    pub(crate) fn restore(&mut self, v: Saved) {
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
    fn list(&mut self) {
        self.lab.offset = 0;
        if self.search_pending {
            self.cancel()
        }
        self.partial = false;
        self.offset = 0;
        self.deep = false;
        if self.studio.changed_only {
            self.rows = self
                .studio
                .changes
                .keys()
                .filter(|p| p.to_lowercase().contains(&self.filter.to_lowercase()))
                .map(|p| (p.clone(), p.clone(), None))
                .collect();
            return;
        }
        let mut folders = BTreeSet::new();
        let mut rows = vec![];
        let query = self.filter.to_lowercase();
        if let Some(lib) = self.library() {
            for f in &lib.files {
                let p = &f.path;
                if self.group == 0 && query.is_empty() {
                    let Some(name) = p.strip_prefix(&self.folder) else {
                        continue;
                    };
                    let mut parent = self.folder.clone();
                    let mut show = true;
                    for dir in name.split('/').take(name.matches('/').count()) {
                        parent.push_str(dir);
                        parent.push('/');
                        folders.insert(parent.clone());
                        if !self.studio.expanded.contains(&parent) {
                            show = false;
                            break;
                        }
                    }
                    if show {
                        rows.push((
                            p.clone(),
                            name.rsplit('/').next().unwrap_or(name).into(),
                            None,
                        ));
                    }
                } else if group(self.group, p)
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
        self.rows = folders
            .into_iter()
            .map(|f| {
                let label = f
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_owned();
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
    Studio(Action),
    Lab(lab::Action),
    Reload,
    Ready(u64, Result<Arc<Output>, String>),
    Cancel,
    Group(usize),
    Filter(String),
    Folder(String),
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
        let s = &mut self.resources;
        if s.studio.writing && !matches!(event, Ready(..)) {
            return Task::none();
        }
        if s.studio.editor.is_some() && !matches!(event, Ready(..) | Studio(_)) {
            return Task::none();
        }
        match event {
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
                            s.studio.tabs.retain(|p| available(p));
                            s.marks.retain(|p| available(p));
                            if !available(&s.selected) {
                                s.selected.clear()
                            }
                            s.lib = Some(r);
                            s.list();
                            if !s.selected.is_empty() {
                                let path = s.selected.clone();
                                if let Some(i) = s.rows.iter().position(|r| r.0 == path) {
                                    s.offset = i / PAGE * PAGE
                                }
                                return Task::batch([
                                    s.start(&self.apk, Job::File(path, None)),
                                    s.thumbs(&self.apk),
                                ]);
                            }
                            return s.thumbs(&self.apk);
                        }
                        Output::Detail(d) => {
                            s.lab.store(&r);
                            s.record = d.selected;
                            s.studio.mesh = d.mesh.as_ref().map(|g| studio::wireframe(g, 0));
                            s.content = Some(r);
                            s.index_detail();
                            s.resume_draft();
                            s.detail_page = s
                                .lab
                                .line
                                .unwrap_or_else(|| s.record.unwrap_or(0) / PAGE * PAGE);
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
                s.studio.changed_only = false;
                s.studio.grid = false;
                s.group = g;
                s.folder.clear();
                s.list();
                return s.tree_start(&self.apk);
            }
            Toggle(k) => {
                let first = s.lab.offset;
                if !s.studio.expanded.remove(&k) {
                    s.studio.expanded.insert(k);
                }
                s.list();
                s.lab.offset = first.min(s.rows.len().saturating_sub(1));
                return s.thumbs(&self.apk);
            }
            Folder(p) => {
                s.studio.context = None;
                s.studio.changed_only = false;
                s.studio.grid = false;
                s.folder = p;
                s.group = 0;
                s.filter.clear();
                s.list();
                return s.tree_start(&self.apk);
            }
            Filter(q) => {
                s.filter = q;
                s.list();
                return s.tree_start(&self.apk);
            }
            Next(n) => {
                s.offset = n;
                return s.thumbs(&self.apk);
            }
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
                if !s.selected.is_empty() && s.selected != p {
                    if s.history.len() >= 64 {
                        s.history.remove(0);
                    }
                    s.history.push(s.selected.clone())
                }
                s.selected = p.clone();
                s.reset_detail();
                return s.start(&self.apk, Job::File(p, key));
            }
            Back => {
                s.reset_detail();
                if let Some(p) = s.history.pop() {
                    s.selected = p.clone();
                    return s.start(&self.apk, Job::File(p, None));
                }
                s.selected.clear();
            }
            Hex => {
                s.reset_detail();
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
            DetailPage(i) => s.detail_page = i,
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
fn pager(start: usize, total: usize, detail: bool) -> Element<'static, Msg> {
    let jump = |i| {
        msg(if detail {
            Event::DetailPage(i)
        } else {
            Event::Next(i)
        })
    };
    row![
        button("‹")
            .style(design::secondary)
            .on_press_maybe((start > 0).then(|| jump(start.saturating_sub(PAGE)))),
        text(format!(
            "{}–{} / {}",
            (start + 1).min(total),
            (start + PAGE).min(total),
            total
        ))
        .size(12)
        .width(Fill)
        .center(),
        button("›")
            .style(design::secondary)
            .on_press_maybe((start + PAGE < total).then(|| jump(start + PAGE)))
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
    pub(super) fn resource_view(&self) -> Element<'_, Msg> {
        iced::widget::responsive(move |size| self.resource_area(size.width)).into()
    }
    fn resource_area(&self, width: f32) -> Element<'_, Msg> {
        let light = !design::selected(&self.settings.theme_mode)
            .extended_palette()
            .is_dark;
        use Event::*;
        let s = &self.resources;
        let busy = s.pending.is_some();
        let mut top = row![
            self.clearable(self.tr("ResourceFilter"), &s.filter)
                .id("resource-filter")
                .on_input(|q| msg(Filter(q)))
                .on_submit(msg(Search))
                .width(Fill),
            design::tool(
                design::SEARCH,
                self.tr("ResourceDeep"),
                (!busy && !s.filter.trim().is_empty()).then(|| msg(Search))
            ),
            design::tool(design::SUMMARY, self.tr("ResourceInfo"), Some(msg(Info))),
            design::tool(
                "M20 12a8 8 0 1 1-2-5M18 2v6h-6",
                self.tr("Rescan"),
                Some(msg(Reload))
            )
        ]
        .spacing(6)
        .align_y(iced::Center);
        if s.library().is_some() {
            top = top.push(self.lab_menu())
        }
        if busy && !s.studio.writing {
            top = top.push(
                button(self.tr("Cancel"))
                    .style(design::secondary)
                    .on_press(msg(Cancel)),
            )
        }
        let mut body = column![top].spacing(7);
        if busy {
            body = body.push(text(self.tr("ResourceBusy")).size(13).style(design::muted))
        }
        if !s.notice.is_empty() {
            body = body.push(text(short(&s.notice, 120)).size(13))
        }
        let Some(lib) = s.library() else {
            return body.into();
        };
        body = body.push(self.asset_bar());
        if let Some(panel) = self.lab_panel() {
            return body.push(panel).height(Fill).into();
        }
        let label = |key: &'static str| match key {
            "ELF" | "XML" | "JSON" | "Flutter" | "Unity" | "React Native" => key,
            _ => self.tr(key),
        };
        let choices: Vec<_> = GROUPS.iter().copied().map(label).collect();
        let mut left = column![
            self.resource_tree_controls(),
            pick_list(choices.clone(), Some(choices[s.group]), move |v| {
                msg(Group(
                    GROUPS.iter().position(|k| label(k) == v).unwrap_or(0),
                ))
            })
            .width(Fill)
        ]
        .spacing(6);
        if !s.folder.is_empty() && s.filter.is_empty() {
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
        let mut list = Column::new();
        let mut grid = iced::widget::Grid::new().columns(2).spacing(4).height(105.);

        if s.rows.is_empty() {
            list = list.push(text(self.tr("CodeEmpty")).size(13).style(design::muted))
        }
        let start = if s.studio.grid {
            s.offset
        } else {
            s.lab
                .offset
                .saturating_sub(6)
                .min(s.rows.len().saturating_sub(PAGE))
        };
        if !s.studio.grid && start > 0 {
            list = list.push(space().height(42. * start as f32))
        }
        for (p, name, key) in s.rows.iter().skip(start).take(PAGE) {
            let dir = p.ends_with('/');
            let active = s.selected == *p;
            let mut title =
                column![
                    text(short(name, 30))
                        .size(13)
                        .font(if dir { BOLD } else { MEDIUM })
                ]
                .spacing(2)
                .width(Fill);
            if !dir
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
                title = title.push(text(short(p, 36)).size(11).style(design::muted))
            }
            let action = if dir {
                Toggle(p.clone())
            } else {
                Open(p.clone(), key.clone())
            };
            let marked = s.studio.changes.contains_key(p)
                || dir && s.studio.changes.keys().any(|k| k.starts_with(p));
            let glyph = if dir {
                if s.studio.expanded.contains(p) {
                    "▾"
                } else {
                    "▸"
                }
            } else if s.marks.contains(p) {
                "★"
            } else {
                studio::glyph(p)
            };
            let indent = if s.group == 0 && s.filter.is_empty() {
                p.trim_end_matches('/')
                    .matches('/')
                    .count()
                    .saturating_sub(s.folder.matches('/').count())
                    .min(6)
                    * 10
            } else {
                0
            };
            let item = button(
                row![
                    text(if marked {
                        format!("● {glyph}")
                    } else {
                        glyph.to_string()
                    })
                    .size(13)
                    .color(syntax::color(
                        if dir {
                            3
                        } else if group(2, p) {
                            2
                        } else {
                            4
                        },
                        light
                    )),
                    title
                ]
                .spacing(6)
                .align_y(iced::Center),
            )
            .width(Fill)
            .height(42)
            .clip(true)
            .padding(iced::Padding::from(3).left((6 + indent) as f32))
            .on_press(msg(action.clone()))
            .style(move |t, status| {
                if active {
                    design::nav(t, status, true)
                } else {
                    button::text(t, status)
                }
            });
            if s.studio.grid {
                let mut tile = column![].spacing(2).align_x(iced::Center);
                if let Some(h) = s.studio.thumbnails.get(p) {
                    tile = tile.push(iced::widget::image(h.clone()).width(Fill).height(69))
                }
                tile = tile.push(text(short(name, 13)).size(11));
                grid = grid.push(
                    button(tile)
                        .width(Fill)
                        .height(Fill)
                        .style(design::secondary)
                        .on_press(msg(action)),
                );
            } else {
                let item = iced::widget::mouse_area(item)
                    .on_right_press(studio::act(Action::Context(p.clone())));
                list = if let Some(h) = s.studio.thumbnails.get(p) {
                    list.push(iced::widget::tooltip(
                        item,
                        iced::widget::image(h.clone()).width(104).height(84),
                        iced::widget::tooltip::Position::Right,
                    ))
                } else {
                    list.push(item)
                }
            }
        }
        if s.studio.grid && !s.rows.is_empty() {
            list = list.push(grid)
        } else if s.rows.len() > start + PAGE {
            list = list.push(space().height((s.rows.len() - start - PAGE) as f32 * 42.))
        }
        left = left.push(
            scrollable(
                container(list)
                    .padding(iced::Padding::default().right(13))
                    .width(Fill),
            )
            .id("resource-tree")
            .on_scroll(|v| lab::send(lab::Action::Scroll(v.absolute_offset().y)))
            .height(Fill),
        );
        if s.studio.grid {
            left = left.push(pager(s.offset, s.rows.len(), false))
        }
        let mut right = Column::new().spacing(8).width(Fill);
        if !s.selected.is_empty() {
            let p = &s.selected;
            let marked = s.marks.contains(p);
            let mut bar = row![
                design::tool(
                    "M20 12H4M11 5l-7 7 7 7",
                    self.tr("BackCode"),
                    Some(msg(Back))
                ),
                text(short(p, 100))
                    .width(Fill)
                    .size(13)
                    .font(MEDIUM)
                    .wrapping(iced::widget::text::Wrapping::Glyph),
                design::tool(
                    if marked { design::UNPIN } else { design::PIN },
                    self.tr(if marked { "UnmarkCode" } else { "MarkCode" }),
                    Some(msg(Mark))
                ),
                design::tool(design::DUP, self.tr("Copy"), Some(Msg::CopyInfo(p.clone()))),
                design::tool(
                    design::DECODE,
                    self.tr("ResourceSave"),
                    (!busy).then(|| msg(Save(false)))
                )
            ]
            .spacing(4)
            .align_y(iced::Center);
            if let Ok(i) = lib.files.binary_search_by(|e| e.path.cmp(p)) {
                bar = bar.push(
                    text(size(lib.files[i].unpacked))
                        .size(12)
                        .style(design::muted),
                );
            }
            right = right.push(bar);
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
            let mut actions = row![].spacing(5).align_y(iced::Center);
            if !s.selected.is_empty() {
                actions = actions
                    .push(
                        button(text("Hex").size(13))
                            .on_press(msg(Hex))
                            .style(design::secondary),
                    )
                    .push(
                        button(text(self.tr("ResourcePreview")).size(13))
                            .on_press(msg(Open(s.selected.clone(), None)))
                            .style(design::secondary),
                    );
            }
            if let Some(ext) = d.decoded.or_else(|| d.export.as_ref().map(|e| e.0)) {
                actions = actions.push(
                    button(text(format!("↓ .{ext}")).size(13))
                        .on_press_maybe((!busy).then(|| msg(Save(true)))),
                );
            }
            if !d.text.is_empty() {
                actions = actions.push(design::tool(
                    design::DUP,
                    self.tr("Copy"),
                    Some(msg(CopyText)),
                ))
            }
            if d.drawing.is_some() {
                actions = actions.push(lab::tool(
                    if s.lab.preview {
                        "XML"
                    } else {
                        self.tr("ResDraw")
                    },
                    lab::Action::Draw,
                ))
            }
            if let Some((w, h)) = d.dimensions {
                let z = if s.lab.zoom == 0 { 100 } else { s.lab.zoom };
                actions = actions
                    .push(text(format!("{w}×{h}")).size(12))
                    .push(lab::tool(self.tr("ResFit"), lab::Action::Zoom(0)))
                    .push(lab::tool(
                        "−",
                        lab::Action::Zoom(z.saturating_sub(25).max(25)),
                    ))
                    .push(lab::tool("1:1", lab::Action::Zoom(100)))
                    .push(lab::tool("+", lab::Action::Zoom(z + 25)));
                if s.lab.zoom > 0 {
                    actions = actions.push(text(format!("{z}%")).size(12))
                }
            }
            right = right.push(self.asset_actions(d)).push(actions.wrap());
            if s.lab.preview
                && let Some(svg) = &d.drawing
            {
                right = right.push(iced::widget::svg(svg.clone()).width(Fill).height(Fill))
            }
            if let Some(mesh) = &s.studio.mesh {
                right = right.push(studio::mesh_view(mesh.clone(), s.studio.angle))
            }
            if let Some(png) = &d.png {
                if let Some(before) = &d.before {
                    right = right
                        .push(row![
                            text(self.tr("ResBefore")).width(Fill),
                            text(self.tr("ResAfter")).width(Fill)
                        ])
                        .push(
                            row![
                                studio::picture(before.clone(), s.lab.zoom, d.dimensions),
                                studio::picture(png.clone(), s.lab.zoom, d.dimensions)
                            ]
                            .spacing(6)
                            .height(Fill),
                        )
                } else {
                    right = right.push(studio::picture(png.clone(), s.lab.zoom, d.dimensions))
                }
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
                                design::nav(t, status, true)
                            } else {
                                button::text(t, status)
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
                    .push(pager(s.detail_page, count, true));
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
                    view = view.push(text(self.tr("ResourceLink")).font(BOLD));
                    for p in d.links.iter().take(100) {
                        view = view.push(
                            button(text(short(p, 72)).size(13))
                                .style(button::text)
                                .on_press(msg(Open(p.clone(), None))),
                        )
                    }
                }
                if d.png.is_none() {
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
                view = view.push(syntax::view(lines.join("\n"), light));
                if d.png.is_some() {
                    right = right.push(text(short(&d.text, 80)).size(12))
                } else {
                    right = right.push(
                        scrollable(
                            container(view)
                                .padding(iced::Padding::default().right(14))
                                .width(Fill),
                        )
                        .height(Fill),
                    );
                    if count > PAGE {
                        right = right.push(pager(s.detail_page, count, true))
                    }
                }
            }
        } else if !busy && s.selected.is_empty() {
            let mut actions = row![].spacing(6);
            for k in &lib.frameworks {
                actions = actions.push(
                    button(match *k {
                        "flutter" => "Flutter",
                        "unity" => "Unity",
                        _ => "Dart Kernel",
                    })
                    .on_press(msg(Framework(k))),
                )
            }
            for (p, label) in [
                ("AndroidManifest.xml", "Manifest"),
                (assets::TABLE, self.tr("ResValues")),
            ] {
                if lib.files.iter().any(|f| f.path == p) {
                    actions = actions.push(
                        button(label)
                            .style(design::secondary)
                            .on_press(msg(Open(p.into(), None))),
                    )
                }
            }
            if let Some(path) = lib.icons.iter().find(|p| group(2, p)) {
                actions = actions.push(
                    button(self.tr("ResourceIcon"))
                        .style(design::secondary)
                        .on_press(msg(Open(path.clone(), None))),
                );
            }
            let mut summary = column![
                text(self.tr("ResourceInfo")).font(BOLD).size(20),
                text(format!(
                    "{}  ·  {}",
                    lib.files.len(),
                    size(lib.files.iter().map(|e| e.unpacked).sum())
                ))
                .size(16),
                text(lib.tech.join("   ·   ")).style(design::muted),
                actions.wrap(),
                code(lib.summary.clone())
            ]
            .spacing(14);
            for &i in &lib.largest {
                let f = &lib.files[i];
                summary = summary.push(
                    button(
                        row![
                            text(short(&f.path, 52)).size(13).width(Fill),
                            text(size(f.unpacked)).size(12)
                        ]
                        .spacing(6),
                    )
                    .style(design::secondary)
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
        let area = body
            .push(
                row![
                    container(left)
                        .padding(8)
                        .width(iced::Length::FillPortion(s.studio.ratio.max(20)))
                        .height(Fill)
                        .style(design::panel),
                    s.divider(),
                    container(right)
                        .padding(12)
                        .width(iced::Length::FillPortion(100 - s.studio.ratio.max(20)))
                        .height(Fill)
                        .style(design::panel)
                ]
                .spacing(3)
                .height(Fill),
            )
            .push({
                let mut status = format!(
                    "{} / {}   ·   Δ {}",
                    s.rows.len(),
                    lib.files.len(),
                    s.studio.changes.len()
                );
                if let Ok(i) = lib.files.binary_search_by(|e| e.path.cmp(&s.selected)) {
                    let f = &lib.files[i];
                    status.push_str(&format!(
                        "   ·   {}   ·   {} → {} ZIP ({}%)",
                        short(&s.selected, 48),
                        size(f.unpacked),
                        size(f.packed),
                        f.packed.saturating_mul(100) / f.unpacked.max(1)
                    ))
                }
                text(status).size(12).font(design::CODE)
            })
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
mod tests;
