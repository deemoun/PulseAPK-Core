use super::*;
use iced::widget::{column, image, mouse_area, rich_text, span};
use pulse_dex::CancellationToken;
use std::{
    collections::BTreeSet,
    io::Read,
    sync::atomic::{AtomicU64, Ordering},
};
mod actions;
pub(super) use actions::Saved;
use iced::keyboard::key::Named;
type Archive = zip::ZipArchive<std::fs::File>;
type Result<T> = std::result::Result<T, String>;
const PAGE: usize = 80;
const ROW_CHARS: usize = 4096;
const FONT_SIZE: f32 = 13.;
const MAX: usize = 64 << 20;
const LIMIT: usize = 5000;
static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Debug, Clone)]
pub(crate) enum Action {
    Show,
    Copy(String),
    Resource(String),
    Extract(String),
    Destination(String, String, Option<PathBuf>),
    Zoom(i8),
    Key(Named),
    Edge(i8),
    Scroll,
    Reset,
    Code,
    Jump(usize),
    Summary,
    Folder(String),
    Open(String, usize),
    Close(String),
    Drag(String),
    Drop(String),
    End,
    Filter(String),
    Filtered(u64, Result<Arc<Vec<usize>>>),
    Query(String),
    Search,
    Cancel,
    TreePage(usize),
    Page(usize),
    Hex,
    Ready(u64, Result<Arc<Data>>),
}
fn msg(a: Action) -> Msg {
    Msg::Archive(a)
}
#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    resource: Option<String>,
    restore: Option<Saved>,
    cursor: Option<usize>,
    zoom: i8,
    edge: i8,
    highlight: String,
    pattern: Option<regex::Regex>,
    names: Vec<String>,
    expanded: BTreeSet<String>,
    rows: Vec<String>,
    tabs: Vec<String>,
    drag: Option<String>,
    selected: String,
    query: String,
    filter: String,
    filtered: Option<Vec<usize>>,
    filtering: Option<(u64, CancellationToken)>,
    searching: bool,
    hits: Option<Vec<Hit>>,
    partial: bool,
    tree_page: usize,
    page: usize,
    hex: bool,
    summary: bool,
    preview: Option<Arc<Data>>,
    pending: Option<(u64, CancellationToken)>,
    error: Option<String>,
    line: Option<usize>,
}
impl Drop for State {
    fn drop(&mut self) {
        self.stop_filter();
        self.stop()
    }
}
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    file: String,
    line: usize,
    detail: String,
    code: Option<(String, String)>,
}
#[derive(Debug, Clone)]
pub(crate) enum Data {
    Export(PathBuf),
    Location(String, usize),
    Names(Vec<String>),
    Search(Vec<Hit>, bool),
    File {
        bytes: Vec<u8>,
        lines: Vec<String>,
        picture: Option<image::Handle>,
        manifest: Vec<String>,
        note: Option<String>,
    },
}
enum ReadJob {
    Extract(String, PathBuf),
    Resource(String),
    Names,
    File(String),
    Search(String),
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn read(zip: &mut Archive, name: &str, limit: usize) -> Result<Vec<u8>> {
    let mut entry = zip.by_name(name).map_err(err)?;
    if entry.size() > limit as u64 {
        return Err(format!("{name} > {} MiB", limit >> 20));
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    (&mut entry)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() > limit {
        return Err("Size limit".into());
    }
    Ok(bytes)
}
fn source(name: &str, bytes: &[u8]) -> Result<Vec<String>> {
    if name == "resources.arsc" {
        use pulse_dex::resources::{EntryValue, ResourceTable, Value};
        // Walk borrowed values once instead of copying the table and building a second list.
        let table = ResourceTable::parse(bytes).map_err(err)?;
        let mut lines = Vec::new();
        for r in table.resources().filter(|r| r.type_name() == "string") {
            for (config, v) in r.values() {
                if let EntryValue::Simple(Value::String(text)) = v {
                    let qualifier = if config.is_default() {
                        "default".into()
                    } else {
                        config.to_string()
                    };
                    lines.push(format!(
                        "[{}]  {}  =  {}",
                        qualifier,
                        r.name(),
                        text.replace('\n', "\\n")
                    ));
                }
            }
        }
        return Ok(lines);
    }
    let xml;
    let s = if name.ends_with(".xml") && bytes.starts_with(&[3, 0, 8, 0]) {
        xml = pulse_platform::project::decode_xml(bytes).map_err(err)?;
        &xml
    } else {
        if bytes.contains(&0) {
            return Ok(vec![]);
        }
        std::str::from_utf8(bytes).unwrap_or("")
    };
    if s.lines().take(500001).count() > 500000 {
        return Err("500000 lines".into());
    }
    Ok(s.lines().map(str::to_owned).collect())
}
fn manifest(lines: &[String]) -> Vec<String> {
    let xml = lines.join("\n");
    let Ok(doc) = roxmltree::Document::parse(&xml) else {
        return vec![];
    };
    let mut out = vec![];
    for tag in [
        "uses-permission",
        "uses-permission-sdk-23",
        "permission",
        "activity",
        "activity-alias",
        "service",
        "receiver",
        "provider",
    ] {
        let mut group: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name(tag))
            .filter_map(|n| {
                n.attribute(("http://schemas.android.com/apk/res/android", "name"))
                    .or_else(|| n.attribute("name"))
            })
            .collect();
        if group.is_empty() {
            continue;
        }
        group.sort_unstable();
        out.push(format!("{tag} · {}", group.len()));
        out.extend(group.into_iter().map(|v| format!("    {v}")));
    }
    out
}
fn picture(bytes: &[u8]) -> Result<image::Handle> {
    let mut reader = ::image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let data = reader.decode().map_err(err)?.into_rgba8();
    Ok(image::Handle::from_rgba(
        data.width(),
        data.height(),
        data.into_raw(),
    ))
}
fn hex(bytes: &[u8], n: usize) -> String {
    let offset = n * 16;
    let data = &bytes[offset..bytes.len().min(offset + 16)];
    let h = data
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    let a: String = data
        .iter()
        .map(|&b| {
            if (32..127).contains(&b) {
                char::from(b)
            } else {
                '.'
            }
        })
        .collect();
    format!("{offset:08X}  {h:47}   {a}")
}
fn scan(path: &std::path::Path, job: ReadJob, token: CancellationToken) -> Result<Data> {
    let mut zip = Archive::new(std::fs::File::open(path).map_err(err)?).map_err(err)?;
    match job {
        ReadJob::Extract(name, dest) => actions::extract(zip, &name, &dest, token),
        ReadJob::Resource(key) => actions::resolve(&mut zip, &key),
        ReadJob::Names => {
            let mut names: Vec<_> = zip
                .file_names()
                .map(|f| f.map(|v| v.into_owned()).map_err(err))
                .collect::<Result<_>>()?;
            names.sort();
            Ok(Data::Names(names))
        }
        ReadJob::File(name) => {
            if zip.by_name(&name).map_err(err)?.size() > MAX as u64 {
                let mut bytes = vec![];
                zip.by_name(&name)
                    .map_err(err)?
                    .take(1 << 20)
                    .read_to_end(&mut bytes)
                    .map_err(err)?;
                return Ok(Data::File {
                    bytes,
                    lines: vec![],
                    picture: None,
                    manifest: vec![],
                    note: Some(format!("{} > 64 MiB · Hex [0..1 MiB]", name)),
                });
            }
            let bytes = read(&mut zip, &name, MAX)?;
            let mut note = None;
            let mut lines = vec![];
            let mut pic = None;
            let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
                match picture(&bytes) {
                    Ok(p) => pic = Some(p),
                    Err(e) => note = Some(e),
                }
            } else {
                match source(&name, &bytes) {
                    Ok(l) => lines = l,
                    Err(e) => note = Some(e),
                }
            }
            let manifest = if name == "AndroidManifest.xml" {
                manifest(&lines)
            } else {
                vec![]
            };
            Ok(Data::File {
                bytes,
                lines,
                picture: pic,
                manifest,
                note,
            })
        }
        ReadJob::Search(q) => {
            let mut groups: [Vec<Hit>; 4] = Default::default();
            let mut partial = false;
            let mut dex = false;
            let mut budget = 192 << 20;
            for i in 0..zip.len() {
                if token.is_cancelled() {
                    return Err("Cancelled".into());
                }
                let name = zip
                    .by_index(i)
                    .map_err(err)?
                    .name()
                    .map_err(err)?
                    .into_owned();
                dex |= name.ends_with(".dex");
                if !name.ends_with('/') && name.contains(&q) {
                    if groups[0].len() >= LIMIT / 4 {
                        partial = true;
                    } else {
                        groups[0].push(Hit {
                            file: name.clone(),
                            line: 0,
                            detail: String::new(),
                            code: None,
                        })
                    }
                }
                if !(name == "resources.arsc"
                    || name.ends_with(".xml")
                    || name.starts_with("assets/")
                    || name.starts_with("res/raw")
                    || name.ends_with(".txt")
                    || name.ends_with(".json"))
                {
                    continue;
                }
                let out = if name == "resources.arsc" {
                    &mut groups[1]
                } else {
                    &mut groups[2]
                };
                if out.len() >= LIMIT / 4 {
                    partial = true;
                    continue;
                }
                let data = match read(&mut zip, &name, budget.min(MAX)) {
                    Ok(b) => b,
                    Err(_) => {
                        partial = true;
                        continue;
                    }
                };
                budget -= data.len();
                let Ok(lines) = source(&name, &data) else {
                    partial = true;
                    continue;
                };
                for (n, s) in lines.into_iter().enumerate() {
                    if out.len() >= LIMIT / 4 {
                        partial = true;
                        break;
                    }
                    if s.contains(&q) {
                        out.push(Hit {
                            file: name.clone(),
                            line: n + 1,
                            detail: short(&s, 100),
                            code: None,
                        })
                    }
                }
            }
            if dex {
                let out = &mut groups[3];
                let mut j = pulse_dex::Job::new(token.clone(), |_| {});
                let res = j.search(path, pulse_dex::Scope::Line, &q, |h| {
                    if out.len() >= LIMIT / 4 {
                        token.cancel();
                        partial = true;
                        return Ok(());
                    }
                    out.push(Hit {
                        file: h.class.clone(),
                        line: h.line,
                        detail: short(h.text.trim(), 100),
                        code: Some((h.dex.clone(), h.class.clone())),
                    });
                    Ok(())
                });
                partial |= res.is_err();
            }
            // Interleave sources so common resource names cannot bury all code matches.
            let mut sources = groups.map(Vec::into_iter);
            let mut out = Vec::new();
            loop {
                let before = out.len();
                for source in &mut sources {
                    out.extend(source.next());
                }
                if before == out.len() {
                    break;
                }
            }
            Ok(Data::Search(out, partial))
        }
    }
}

impl State {
    fn stop_filter(&mut self) {
        if let Some((_, cancel)) = self.filtering.take() {
            cancel.cancel()
        }
    }
    fn clear_filter(&mut self) {
        self.stop_filter();
        self.filter.clear();
        self.pattern = None;
        self.filtered = None;
        self.highlight.clear();
    }
    fn stop(&mut self) {
        if let Some((_, token)) = self.pending.take() {
            token.cancel()
        }
    }
    fn load(&mut self, path: PathBuf, job: ReadJob) -> Task<Msg> {
        self.stop();
        self.searching = matches!(job, ReadJob::Search(_));
        self.error = None;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let cancel = CancellationToken::default();
        self.pending = Some((id, cancel.clone()));
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || scan(&path, job, cancel).map(Arc::new))
                    .await
                    .map_err(err)?
            },
            move |r| msg(Action::Ready(id, r)),
        )
    }
    fn rebuild(&mut self) {
        self.rows.clear();
        let mut seen = BTreeSet::new();
        for file in &self.names {
            let mut item = file.as_str();
            for (i, _) in file.match_indices('/') {
                let folder = &file[..=i];
                if seen.insert(folder) {
                    self.rows.push(folder.to_string())
                }
                if !self.expanded.contains(folder) {
                    item = "";
                    break;
                }
            }
            if !item.is_empty() && !item.ends_with('/') {
                self.rows.push(item.to_string())
            }
        }
        self.tree_page = self.tree_page.min(self.rows.len().saturating_sub(1) / PAGE);
    }
    fn select(&mut self, name: String, line: usize, path: PathBuf) -> Task<Msg> {
        let same = self.selected == name;
        if !self.tabs.contains(&name) {
            self.tabs.push(name.clone())
        }
        self.zoom = 0;
        self.clear_filter();
        self.cursor = if self.hits.is_none() {
            self.rows.iter().position(|r| r == &name)
        } else {
            None
        };
        self.selected = name.clone();
        self.page = line.saturating_sub(1) / PAGE;
        self.line = line.checked_sub(1);
        self.hex = false;
        self.summary = name == "AndroidManifest.xml" && line == 0;
        let reuse = self.preview.is_some() && same;
        let x = self
            .tabs
            .iter()
            .position(|f| f == &name)
            .unwrap_or_default() as f32
            / self.tabs.len().saturating_sub(1).max(1) as f32;
        Task::batch([
            if reuse {
                self.stop();
                operation::scroll_to(
                    "archive-content",
                    AbsoluteOffset {
                        x: 0.,
                        y: (line.saturating_sub(1) % PAGE).saturating_sub(3) as f32 * 22.,
                    },
                )
            } else {
                self.preview = None;
                self.load(path, ReadJob::File(name))
            },
            operation::snap_to("archive-tabs", operation::RelativeOffset { x, y: 0. }),
        ])
    }
}
impl Explorer {
    pub(crate) fn archive_dragging(&self) -> bool {
        self.archive.drag.is_some()
    }
    pub(crate) fn in_archive(&self) -> bool {
        self.archive.open
    }
}
impl App {
    pub(super) fn archive_button(&self) -> Element<'_, Msg> {
        button(
            row![
                design::icon(design::OPEN_FILE).width(16).height(16),
                text(self.tr("ArchiveFiles")).size(13)
            ]
            .spacing(5)
            .align_y(iced::Center),
        )
        .style(design::secondary)
        .on_press(msg(Action::Show))
        .into()
    }
    pub(crate) fn archive_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        if !self.explorer.dragging_tab() && !self.explorer.archive_dragging() {
            self.explorer.archive.edge = 0;
        }
        let path = PathBuf::from(&self.apk);
        if matches!(a, Copy(_) | Resource(_)) {
            self.explorer.selection.menu = None;
        }
        let changed = self.tr("DexChanged");
        let s = &mut self.explorer.archive;
        match a {
            Key(k) => return s.navigate(k),
            Copy(value) => return feedback::copy(value),
            Zoom(z) => s.zoom = z.clamp(-4, 4),
            Extract(name) => {
                let apk = self.apk.clone();
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|p| p.path().to_owned())
                    },
                    move |dest| msg(Destination(apk.clone(), name.clone(), dest)),
                );
            }
            Destination(apk, name, Some(dest)) if apk == self.apk => {
                return s.load(path, ReadJob::Extract(name, dest));
            }
            Destination(..) => {}
            Resource(key) => {
                s.open = true;
                if s.names.is_empty() {
                    s.resource = Some(key);
                    return s.load(path, ReadJob::Names);
                }
                return s.load(path, ReadJob::Resource(key));
            }
            Edge(edge) => s.edge = edge,
            Scroll => {
                return operation::scroll_by(
                    if s.open {
                        "archive-tabs"
                    } else {
                        "open-classes"
                    },
                    AbsoluteOffset {
                        x: s.edge as f32 * 24.,
                        y: 0.,
                    },
                );
            }
            Reset => {
                self.rail_width = 306.;
                self.rail = false;
                self.wide_override = false;
                let e = &mut self.explorer;
                e.panel = 0.;
                e.ratio = 0.;
                e.prefs = Default::default();
                e.dock = Default::default();
                e.browser.zoom = 0;
                e.browser.split = false;
                e.browser.other = None;
                e.global = false;
                e.work.full = false;
                e.options_open = false;
                e.no_map = false;
                e.archive.zoom = 0;
                e.relayout(true);
            }
            Show => {
                if self.apk.is_empty() {
                    return Task::none();
                }
                s.open = true;
                if s.names.is_empty() {
                    return s.load(path, ReadJob::Names);
                }
            }
            Code => {
                s.open = false;
                if let Some(r) = &mut s.restore {
                    r.open = false
                }
                s.drag = None;
                return self.explore();
            }
            Folder(f) => {
                s.cursor = s.rows.iter().position(|r| r == &f);
                if !s.expanded.remove(&f) {
                    s.expanded.insert(f);
                }
                s.rebuild()
            }
            Ready(id, result) if s.pending.as_ref().is_some_and(|v| v.0 == id) => {
                s.pending = None;
                match result {
                    Err(e) => s.error = Some(e),
                    Ok(data) => match data.as_ref() {
                        Data::Names(..) => {
                            if let Data::Names(v) = Arc::unwrap_or_clone(data) {
                                s.names = v
                            }
                            let task = s.listed(path.clone());
                            if let Some(key) = s.resource.take() {
                                return s.load(path, ReadJob::Resource(key));
                            }
                            return task;
                        }
                        Data::Location(name, line) => return s.select(name.clone(), *line, path),
                        Data::Export(out) => {
                            self.status = out.display().to_string();
                            return Task::none();
                        }
                        Data::File {
                            bytes,
                            lines,
                            picture,
                            manifest,
                            ..
                        } => {
                            let total = if s.hex || (lines.is_empty() && picture.is_none()) {
                                bytes.len().div_ceil(16)
                            } else if s.summary && !manifest.is_empty() {
                                manifest.len()
                            } else {
                                lines.len()
                            };
                            s.page = s.page.min(total.saturating_sub(1) / PAGE);
                            s.preview = Some(data);
                            let row = s.line.unwrap_or_default() % PAGE;
                            return operation::scroll_to(
                                "archive-content",
                                AbsoluteOffset {
                                    x: 0.,
                                    y: row.saturating_sub(3) as f32 * 22.,
                                },
                            );
                        }
                        Data::Search(..) => {
                            if let Data::Search(hits, partial) = Arc::unwrap_or_clone(data) {
                                s.hits = Some(hits);
                                s.partial = partial;
                            }
                            s.cursor = None;
                            s.tree_page = 0;
                            return operation::scroll_to(
                                "archive-tree",
                                AbsoluteOffset { x: 0., y: 0. },
                            );
                        }
                    },
                }
            }
            Ready(..) => {}
            Open(name, n) => return s.select(name, n, path),
            Jump(i) => {
                let Some(h) = s.hits.as_ref().and_then(|h| h.get(i)).cloned() else {
                    return Task::none();
                };
                if let Some((dex, class)) = h.code {
                    let name = class
                        .strip_prefix('L')
                        .and_then(|s| s.strip_suffix(';'))
                        .unwrap_or(&class)
                        .replace('/', ".");
                    if let Some(id) = self.explorer.index.as_ref().and_then(|idx| {
                        idx.classes
                            .iter()
                            .position(|c| c.name == name && idx.dex_names[c.dex] == dex)
                    }) {
                        self.explorer.archive.open = false;
                        return self.open_location(id, h.line, h.detail, None, false);
                    } else {
                        s.error = Some(changed.to_string())
                    }
                } else {
                    let task = s.select(h.file, h.line, path);
                    s.highlight = s.query.trim().into();
                    s.pattern = filter_pattern(&s.highlight);
                    s.cursor = Some(i);
                    return task;
                }
            }
            Close(name) => {
                s.tabs.retain(|f| f != &name);
                if s.selected == name {
                    s.stop();
                    s.preview = None;
                    s.selected.clear();
                    s.clear_filter();
                    if let Some(f) = s.tabs.last().cloned() {
                        return s.select(f, 0, path);
                    }
                }
            }
            Drag(f) => {
                s.edge = 0;
                s.drag = Some(f)
            }
            End => {
                s.edge = 0;
                s.drag = None
            }
            Drop(f) => {
                s.edge = 0;
                if let Some(from) = s.drag.take() {
                    if let Some(dest) = s.tabs.iter().position(|t| t == &f) {
                        s.tabs.retain(|t| t != &from);
                        s.tabs.insert(dest.min(s.tabs.len()), from.clone());
                    } else if !s.tabs.contains(&from) {
                        s.tabs.push(from.clone())
                    }
                    return s.select(from, 0, path);
                }
            }
            Filter(q) => {
                s.stop_filter();
                s.page = 0;
                s.filtered = None;
                s.pattern = filter_pattern(&q);
                s.filter = q;
                let reset =
                    operation::scroll_to("archive-content", AbsoluteOffset { x: 0., y: 0. });
                let (Some(file), Some(pattern)) = (s.preview.clone(), s.pattern.clone()) else {
                    return reset;
                };
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let token = CancellationToken::default();
                s.filtering = Some((id, token.clone()));
                let (binary, summary) = (s.hex, s.summary);
                let filter = Task::perform(
                    async move {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        if token.is_cancelled() {
                            return Ok(vec![]);
                        }
                        tokio::task::spawn_blocking(move || {
                            actions::filter(&file, &pattern, binary, summary, token)
                        })
                        .await
                        .map_err(err)
                    },
                    move |rows| msg(Filtered(id, rows.map(Arc::new))),
                );
                return Task::batch([reset, filter]);
            }
            Filtered(id, result) => {
                if s.filtering.as_ref().is_some_and(|v| v.0 == id) {
                    s.filtering = None;
                    s.page = 0;
                    match result {
                        Ok(rows) => s.filtered = Some(Arc::unwrap_or_clone(rows)),
                        Err(e) => s.error = Some(e),
                    }
                }
            }
            Query(q) => {
                if s.filter.is_empty() {
                    s.pattern = None;
                    s.highlight.clear();
                }
                if s.searching {
                    s.stop();
                }
                s.cursor = None;
                s.hits = None;
                s.partial = false;
                s.tree_page = 0;
                s.query = q;
            }
            Search => {
                if !s.query.trim().is_empty() {
                    return s.load(path, ReadJob::Search(s.query.trim().into()));
                }
            }
            Cancel => {
                s.stop();
                s.clear_filter();
                s.resource = None
            }
            TreePage(n) => {
                s.cursor = None;
                s.tree_page = n;
                return operation::scroll_to("archive-tree", AbsoluteOffset { x: 0., y: 0. });
            }
            Page(n) => {
                s.page = n;
                return operation::scroll_to("archive-content", AbsoluteOffset { x: 0., y: 0. });
            }
            Hex => {
                s.clear_filter();
                s.hex = !s.hex;
                s.page = 0;
            }
            Summary => {
                s.clear_filter();
                s.summary = !s.summary;
                s.hex = false;
                s.page = 0;
            }
        }
        Task::none()
    }
    pub(super) fn archive_view(&self) -> Element<'_, Msg> {
        use Action::*;
        let e = &self.explorer;
        let s = &e.archive;
        let mut top = row![
            button(self.tr("ExploreSmali")).on_press(msg(Code)),
            self.clearable(self.tr("ArchiveSearch"), &s.query)
                .on_input(|q| msg(Query(q)))
                .on_submit(msg(Search))
                .width(Fill),
            button(self.tr("CodeSearch")).on_press(msg(Search))
        ]
        .spacing(7)
        .align_y(iced::Center);
        if s.pending.is_some() || s.filtering.is_some() {
            top = top.push(button(self.tr("Cancel")).on_press(msg(Cancel)))
        }
        let mut list = column![].spacing(3);
        let len = s.hits.as_ref().map_or(s.rows.len(), Vec::len);
        for i in (s.tree_page * PAGE..len).take(PAGE) {
            if let Some(h) = s.hits.as_ref().and_then(|v| v.get(i)) {
                list = list.push(
                    button(column![
                        text(format!("{} · {}", short(&h.file, 36), h.line))
                            .size(12)
                            .font(MEDIUM),
                        text(short(&h.detail, 54)).size(11)
                    ])
                    .style(if s.cursor == Some(i) {
                        design::segment
                    } else {
                        button::text
                    })
                    .width(Fill)
                    .height(48)
                    .on_press(msg(Jump(i))),
                );
            } else {
                let f = &s.rows[i];
                let folder = f.ends_with('/');
                let name = f.trim_end_matches('/').rsplit('/').next().unwrap_or(f);
                let (icon, color) = if folder {
                    (design::OPEN_FILE, iced::color!(0xdca54b))
                } else {
                    match f.rsplit('.').next().unwrap_or("") {
                        "xml" => (design::DECODE, iced::color!(0x40ac94)),
                        "png" | "gif" | "jpg" | "webp" => (design::REPORT, iced::color!(0xb78aee)),
                        "dex" | "so" => (design::BUILD, iced::color!(0xdd795e)),
                        _ => (design::DUP, iced::color!(0x679de6)),
                    }
                };
                let entry = button(
                    row![
                        space().width(
                            (f.trim_end_matches('/').matches('/').count().min(7) * 9) as f32
                        ),
                        design::icon(icon)
                            .width(16)
                            .height(16)
                            .style(move |_, _| iced::widget::svg::Style { color: Some(color) }),
                        text(format!(
                            "{}{}",
                            if folder {
                                if s.expanded.contains(f) {
                                    "▾ "
                                } else {
                                    "▸ "
                                }
                            } else {
                                ""
                            },
                            short(name, ((e.panel_width() - 128.) / 7.).max(8.) as usize)
                        ))
                        .size(13)
                        .wrapping(text::Wrapping::None)
                    ]
                    .spacing(4)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .style(
                    if s.cursor == Some(i) || s.cursor.is_none() && s.selected == *f {
                        design::segment
                    } else {
                        button::text
                    },
                )
                .on_press(msg(if folder {
                    Folder(f.clone())
                } else {
                    Open(f.clone(), 0)
                }));
                let entry: Element<Msg> = if folder {
                    entry.into()
                } else {
                    row![
                        mouse_area(container(text("⠿").size(16)).padding(4))
                            .interaction(iced::mouse::Interaction::Grab)
                            .on_press(msg(Drag(f.clone()))),
                        entry
                    ]
                    .align_y(iced::Center)
                    .into()
                };
                list = list.push(
                    row![
                        container(tip(entry, f)).width(Fill).height(32).clip(true),
                        design::tool(design::DUP, self.tr("CopyPath"), Some(msg(Copy(f.clone())))),
                        design::tool(
                            "M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5",
                            self.tr("ExtractEntry"),
                            Some(msg(Extract(f.clone())))
                        )
                    ]
                    .align_y(iced::Center),
                );
            }
        }
        let side = column![
            pager(s.tree_page, len, true),
            s.partial.then(|| text(self.tr("ArchivePartial")).size(12)),
            scrollable(list).spacing(8).id("archive-tree").height(Fill)
        ]
        .spacing(6)
        .width(e.side_width())
        .height(Fill);
        let mut tabs = row![].spacing(5).align_y(iced::Center);
        for f in &s.tabs {
            let tab = button(
                text(short(f.rsplit('/').next().unwrap_or(f), 18))
                    .size(13)
                    .wrapping(text::Wrapping::None),
            )
            .width(162)
            .on_press(msg(Open(f.clone(), 0)))
            .style(if s.selected == *f {
                design::segment
            } else {
                design::secondary
            });
            tabs = tabs.push(
                row![
                    mouse_area(container(text("⠿").size(16)).padding(5))
                        .interaction(iced::mouse::Interaction::Grab)
                        .on_press(msg(Drag(f.clone())))
                        .on_release(msg(Drop(f.clone()))),
                    mouse_area(tip(tab, f)).on_release(msg(Drop(f.clone()))),
                    button(design::icon(design::CLOSE).width(16).height(16))
                        .padding(6)
                        .style(button::text)
                        .on_press(msg(Close(f.clone())))
                ]
                .align_y(iced::Center),
            );
        }
        tabs = tabs.push(
            mouse_area(container(text("  +  ").size(18)).padding(5))
                .on_release(msg(Drop(String::new()))),
        );
        let mut body = column![
            tab_strip(
                scrollable(tabs)
                    .id("archive-tabs")
                    .direction(Direction::Horizontal(
                        iced::widget::scrollable::Scrollbar::new()
                            .width(7)
                            .scroller_width(7)
                            .spacing(5)
                    ))
                    .width(Fill)
                    .into(),
                s.drag.is_some()
            ),
            text(&s.selected).size(13).font(MEDIUM)
        ]
        .spacing(6)
        .width(Fill)
        .height(Fill);
        if let Some(err) = &s.error {
            body = body.push(text(err).style(text::danger))
        }
        if s.pending.is_some() {
            body = body.push(text(self.tr("Reading")))
        }
        if let Some(Data::File {
            bytes,
            lines,
            picture,
            manifest,
            note,
        }) = s.preview.as_deref()
        {
            let binary = s.hex || (lines.is_empty() && picture.is_none());
            let summary = s.summary && !manifest.is_empty() && !binary;
            let rows = if summary { manifest } else { lines };
            let count = s.filtered.as_ref().map_or_else(
                || {
                    if binary {
                        bytes.len().div_ceil(16)
                    } else {
                        rows.len()
                    }
                },
                Vec::len,
            );
            let mut bar = row![
                text(format!("{} B", bytes.len())).size(12),
                button(if s.hex { "↩" } else { "Hex" })
                    .style(design::secondary)
                    .on_press(msg(Hex))
            ]
            .spacing(7)
            .align_y(iced::Center);
            bar = bar
                .push(button(self.tr("ExtractEntry")).on_press(msg(Extract(s.selected.clone()))))
                .push(design::tool(
                    design::DUP,
                    self.tr("CopyPath"),
                    Some(msg(Copy(s.selected.clone()))),
                ));
            if binary || picture.is_none() {
                bar = bar.push(
                    self.clearable(self.tr("FindCode"), &s.filter)
                        .on_input(|q| msg(Filter(q)))
                        .width(235),
                );
            }
            if !manifest.is_empty() {
                bar = bar
                    .push(button(if summary { "XML" } else { "Manifest" }).on_press(msg(Summary)))
            }
            body = body.push(bar.push(pager(s.page, count, false)).wrap());
            if let Some(n) = note {
                body = body.push(text(n).size(12))
            }
            if let Some(pic) = picture.as_ref().filter(|_| !binary) {
                if let image::Handle::Rgba { width, height, .. } = pic {
                    let scale = 2f32.powi(i32::from(s.zoom));
                    let format = ::image::guess_format(bytes)
                        .map(|f| format!("{f:?}"))
                        .unwrap_or_default();
                    body = body.push(
                        row![
                            text(format!("{format}  {width} × {height} px")),
                            button("−").on_press(msg(Zoom(s.zoom - 1))),
                            button(text(format!("{}%", scale * 100.))).on_press(msg(Zoom(0))),
                            button("+").on_press(msg(Zoom(s.zoom + 1)))
                        ]
                        .align_y(iced::Center)
                        .spacing(6),
                    );
                    body = body.push(
                        scrollable(
                            image(pic.clone())
                                .width(*width as f32 * scale)
                                .height(*height as f32 * scale),
                        )
                        .direction(Direction::Both {
                            vertical: Default::default(),
                            horizontal: Default::default(),
                        })
                        .width(Fill)
                        .height(Fill),
                    );
                }
            } else {
                // A two-axis scrollable offers infinite width. With fallback fonts
                // (e.g. Japanese strings), shaping can propagate infinity into
                // row bounds. Keep a finite limit without wrapping numbered lines.
                let mut content = column![]
                    .width(iced::Shrink)
                    .max_width((ROW_CHARS + 16) as f32 * FONT_SIZE * 2.);
                for position in (s.page * PAGE..count).take(PAGE) {
                    let n = s.filtered.as_ref().map_or(position, |v| v[position]);
                    let label = if binary {
                        hex(bytes, n)
                    } else {
                        format!("{:5}   {}", n + 1, short(&rows[n], ROW_CHARS))
                    };
                    let item: Element<Msg> = if let Some(pattern) = &s.pattern
                        && pattern.is_match(&label)
                    {
                        marked(&label, pattern, e.prefs.font())
                    } else if !binary && !summary && s.selected.ends_with(".xml") {
                        highlight(&label, e.prefs.font())
                    } else {
                        let font = row_font(&label, e.prefs.font());
                        text(label)
                            .font(font)
                            .size(FONT_SIZE)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .into()
                    };
                    let mark = !binary && !summary && s.line == Some(n);
                    content = content.push(container(item).height(22).width(iced::Shrink).style(
                        move |t: &Theme| {
                            container::Style::default().background(
                                t.palette()
                                    .primary
                                    .scale_alpha(if mark { 0.24 } else { 0. }),
                            )
                        },
                    ));
                }
                body = body.push(
                    scrollable(content)
                        .direction(Direction::Both {
                            horizontal: Default::default(),
                            vertical: Default::default(),
                        })
                        .id("archive-content")
                        .spacing(6)
                        .width(Fill)
                        .height(Fill),
                )
            }
        } else if s.pending.is_none() {
            for name in ["AndroidManifest.xml", "resources.arsc"] {
                if s.names.iter().any(|f| f == name) {
                    body = body.push(button(name).on_press(msg(Open(name.into(), 0))))
                }
            }
        }
        column![
            top,
            row![
                side,
                Element::new(strip::Strip::Divider(e.panel_width(), false)),
                container(body).style(design::panel).padding(9).width(Fill)
            ]
            .height(Fill)
        ]
        .spacing(8)
        .height(Fill)
        .into()
    }
}
fn pager(page: usize, total: usize, side: bool) -> Element<'static, Msg> {
    let go = |n| {
        msg(if side {
            Action::TreePage(n)
        } else {
            Action::Page(n)
        })
    };
    row![
        button("‹").on_press_maybe((page > 0).then_some(go(page.saturating_sub(1)))),
        text(format!(
            "{}–{} / {total}",
            (page * PAGE + 1).min(total),
            ((page + 1) * PAGE).min(total)
        ))
        .size(12),
        button("›").on_press_maybe(((page + 1) * PAGE < total).then_some(go(page + 1)))
    ]
    .spacing(5)
    .align_y(iced::Center)
    .into()
}
// Some macOS monospace fallbacks produce non-finite advances for CJK
// glyphs. Use the UI font's multilingual fallback for localized rows.
fn filter_pattern(query: &str) -> Option<regex::Regex> {
    if query.is_empty() {
        return None;
    }
    regex::RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
        .ok()
}
fn marked(line: &str, pattern: &regex::Regex, font: Font) -> Element<'static, Msg> {
    let mut out = vec![];
    let mut at = 0;
    for m in pattern.find_iter(line) {
        out.push(span::<(), Font>(line[at..m.start()].to_owned()));
        out.push(
            span(m.as_str().to_owned())
                .background(iced::color!(0xffda77))
                .color(iced::Color::BLACK),
        );
        at = m.end()
    }
    out.push(span(line[at..].to_owned()));
    rich_text(out)
        .font(row_font(line, font))
        .size(FONT_SIZE)
        .wrapping(text::Wrapping::None)
        .into()
}
fn row_font(line: &str, font: Font) -> iced::Font {
    if line.chars().all(|ch| ch <= '\u{052F}') {
        font
    } else {
        design::UI
    }
}

fn highlight(line: &str, font: Font) -> Element<'static, Msg> {
    static XML: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#""[^"]*"|<[/?!]?[\w.:-]+|[\w.:-]+=|/?>"#).unwrap()
    });
    let mut spans = vec![];
    let mut at = 0;
    for m in XML.find_iter(line) {
        spans.push(span::<(), Font>(line[at..m.start()].to_owned()));
        spans.push(
            span::<(), Font>(m.as_str().to_owned()).color(if m.as_str().starts_with('"') {
                iced::color!(0x43ac88)
            } else if m.as_str().ends_with('=') {
                iced::color!(0xce8c42)
            } else {
                iced::color!(0x799be5)
            }),
        );
        at = m.end()
    }
    spans.push(span::<(), Font>(line[at..].to_owned()));
    rich_text(spans)
        .size(FONT_SIZE)
        .font(row_font(line, font))
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

pub(super) fn tip<'a>(child: impl Into<Element<'a, Msg>>, label: &'a str) -> Element<'a, Msg> {
    iced::widget::tooltip(
        child,
        container(text(label).size(13))
            .max_width(500)
            .padding(6)
            .style(design::panel),
        iced::widget::tooltip::Position::Bottom,
    )
    .delay(Duration::from_millis(450))
    .into()
}
pub(super) fn tab_strip<'a>(tabs: Element<'a, Msg>, drag: bool) -> Element<'a, Msg> {
    if !drag {
        return iced::widget::stack![tabs].into();
    }
    let overlay = iced::widget::responsive(|size| {
        mouse_area(space().width(Fill).height(Fill))
            .on_move(move |p| {
                msg(Action::Edge(if p.x < 36. {
                    -1
                } else if p.x > size.width - 36. {
                    1
                } else {
                    0
                }))
            })
            .on_exit(msg(Action::Edge(0)))
            .into()
    });
    iced::widget::stack![tabs, overlay].into()
}
pub(crate) fn keys(
    event: iced::Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Msg> {
    use Named::*;
    if status == iced::event::Status::Ignored
        && let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key:
                iced::keyboard::Key::Named(k @ (ArrowDown | ArrowUp | ArrowLeft | ArrowRight | Enter)),
            modifiers,
            ..
        }) = event
        && modifiers.is_empty()
    {
        Some(msg(Action::Key(k)))
    } else {
        None
    }
}
impl Explorer {
    pub(crate) fn reading(&self) -> bool {
        self.archive.pending.is_some()
            || self.archive.filtering.is_some()
            || self.renderer.pending.is_some()
            || self.review.loading
    }
    pub(crate) fn edge_scroll(&self) -> bool {
        self.archive.edge != 0 && (self.archive_dragging() || self.dragging_tab())
    }
    pub(super) fn resource_key(&self) -> Option<String> {
        self.selected_text()
            .and_then(|s| actions::reference(&s))
            .or_else(|| {
                if let Some(ed) = &self.editor {
                    return actions::reference(&ed.line(ed.cursor().position.line)?.text);
                }
                let i = self.selection.anchor?.0;
                let source = self.pane_source(self.selection.second)?;
                source.rows.get(i)?;
                actions::reference(source.line(i))
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer::tests::finish;
    #[test]
    fn multilingual_archive_rows_lay_out_and_render() {
        use iced::{
            Pixels, Renderer, Size,
            advanced::{
                layout::{Limits, Node},
                widget::Tree,
            },
        };
        fn check(node: &Node) {
            let b = node.bounds();
            assert!(
                [b.x, b.y, b.width, b.height].iter().all(|n| n.is_finite()),
                "bad archive geometry: {b:?}"
            );
            for child in node.children() {
                check(child)
            }
        }
        let mut renderer = Renderer::new(design::UI, Pixels(16.));
        let mut app = App::new();
        for file in ["resources.arsc", "res/layout/main.xml"] {
            let a = &mut app.explorer.archive;
            a.selected = file.into();
            a.tabs = vec![file.into()];
            a.preview = Some(Arc::new(Data::File {
                bytes: vec![],
                lines: vec![
                    "[ja]  action_bar_up_description  =  前に戻る".into(),
                    "[ar]  title = مرحبًا بالعالم".into(),
                    "[he]  name = שלום".into(),
                    "[en]  count = 42".into(),
                    "<string name=\"label\">前に戻る</string>".into(),
                    "x".repeat(6000),
                ],
                manifest: vec![],
                picture: None,
                note: None,
            }));
            for width in [560., 960., 1296.] {
                let mut view = app.archive_view();
                let mut tree = Tree::new(view.as_widget());
                let layout = view.as_widget_mut().layout(
                    &mut tree,
                    &renderer,
                    &Limits::new(Size::ZERO, Size::new(width, 660.)),
                );
                check(&layout);
                if width == 960. {
                    use iced_runtime::{
                        UserInterface,
                        core::{
                            mouse::Cursor,
                            renderer::{Headless, Style},
                        },
                    };
                    let theme = design::theme(false);
                    let mut ui = UserInterface::build(
                        view,
                        Size::new(width, 660.),
                        Default::default(),
                        &mut renderer,
                    );
                    ui.draw(
                        &mut renderer,
                        &theme,
                        &Style {
                            text_color: theme.palette().text,
                        },
                        Cursor::Unavailable,
                    );
                    let _ =
                        renderer.screenshot(Size::new(960, 660), 1., theme.palette().background);
                }
            }
        }
    }
    #[test]
    fn reorders_files_and_rejects_stale_results() {
        let mut app = App::new();
        app.explorer.archive.tabs = vec!["a".into(), "b".into(), "c".into()];
        let _ = app.archive_event(Action::Drag("c".into()));
        let _ = app.archive_event(Action::Drop("a".into()));
        let s = &app.explorer.archive;
        assert_eq!(s.tabs, ["c", "a", "b"]);
        let id = s.pending.as_ref().unwrap().0;
        let _ = app.archive_event(Action::Cancel);
        let _ = app.archive_event(Action::Ready(id, Err("stale".into())));
        assert!(app.explorer.archive.error.is_none());
    }
    #[test]
    fn resource_spellings() {
        for s in ["R.string.title", "Lapp/R$string;->title:I"] {
            assert_eq!(actions::reference(s).as_deref(), Some("string/title"))
        }
        assert_eq!(
            actions::reference("a(R.layout.main)").as_deref(),
            Some("layout/main")
        );
        assert_eq!(
            actions::reference("const v3, 0x7F000001").as_deref(),
            Some("0x7f000001")
        );
        assert_eq!(actions::reference("0x7f0"), None)
    }
    #[test]
    fn extract_tree_never_overwrites_or_escapes() {
        use std::{fs, io::Write};
        let tmp = tempfile::tempdir().unwrap();
        let apk = tmp.path().join("test.apk");
        let mut zip = zip::ZipWriter::new(fs::File::create(&apk).unwrap());
        for name in [
            "files/ok.txt",
            "files/deep/other.txt",
            "evil/../../escaped.txt",
            "bad/..\\escape",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"raw").unwrap();
        }
        zip.finish().unwrap();
        let extract = |name: &str| {
            actions::extract(
                Archive::new(fs::File::open(&apk).unwrap()).unwrap(),
                name,
                tmp.path(),
                Default::default(),
            )
        };
        let Data::Export(dir) = extract("files/").unwrap() else {
            panic!()
        };
        assert_eq!(fs::read(dir.join("deep/other.txt")).unwrap(), b"raw");
        assert!(extract("evil/").is_err() && extract("bad/").is_err());
        assert!(!tmp.path().join("escaped.txt").exists());
        extract("files/ok.txt").unwrap();
        fs::write(tmp.path().join("ok.txt"), b"user").unwrap();
        assert!(extract("files/ok.txt").is_err());
        assert_eq!(fs::read(tmp.path().join("ok.txt")).unwrap(), b"user")
    }
    #[tokio::test]
    async fn keyboard_tree_and_zoom() {
        let mut app = App::new();
        let s = &mut app.explorer.archive;
        s.names = vec!["a/b".into(), "c".into()];
        s.rebuild();
        for key in [Named::ArrowDown, Named::ArrowRight, Named::ArrowDown] {
            let task = app.archive_event(Action::Key(key));
            finish(&mut app, task).await;
        }
        assert_eq!(app.explorer.archive.cursor, Some(1));
        let _ = app.archive_event(Action::Key(Named::ArrowLeft));
        assert_eq!(app.explorer.archive.cursor, Some(0));
        let _ = app.archive_event(Action::Zoom(100));
        assert_eq!(app.explorer.archive.zoom, 4);
        let _ = app.archive_event(Action::Reset);
        assert_eq!(app.explorer.archive.zoom, 0);
    }
    #[test]
    fn hex_tree_and_manifest() {
        assert_eq!(
            hex(b"\x00A~\xFF", 0).split_whitespace().last(),
            Some(".A~.")
        );
        assert!(hex(&[3; 18], 1).starts_with("00000010  03 03"));
        let mut state = State::default();
        state.names = vec!["assets/a".into(), "assets/b".into(), "res/raw/data".into()];
        state.rebuild();
        assert_eq!(state.rows, ["assets/", "res/"]);
        state.expanded.insert("assets/".into());
        state.rebuild();
        assert_eq!(state.rows.len(), 4);
        let meta = manifest(&[
            "<manifest><activity name='Main'/><service name='Test'/></manifest>".into(),
        ]);
        assert_eq!(
            meta,
            ["activity · 1", "    Main", "service · 1", "    Test"]
        );
    }
    #[tokio::test]
    async fn archive_hits_open_xml_and_original_code() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("app.apk");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let dex=pulse_dex::assemble(&[".class public Ldemo/A;\n.super Ljava/lang/Object;\n.method public static example()V\n    .locals 1\n    const-string v0, \"needle\"\n    return-void\n.end method\n".to_string()]).unwrap();
        for (name, data) in [
            ("classes.dex", dex.as_slice()),
            ("res/layout/a.xml", b"<view>\nneedle\n</view>".as_slice()),
            ("assets/needle", b"x".as_slice()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
        let mut app = App::new();
        app.session = None;
        let _ = app.update(Msg::Dropped(path));
        let task = app.update(Msg::Page(Explore));
        finish(&mut app, task).await;
        for a in [Action::Show, Action::Query("needle".into()), Action::Search] {
            let task = app.update(msg(a));
            finish(&mut app, task).await;
        }
        let hits = app.explorer.archive.hits.as_ref().unwrap();
        assert_eq!(hits.len(), 3);
        let xml = hits.iter().position(|h| h.file.ends_with(".xml")).unwrap();
        let code = hits.iter().position(|h| h.code.is_some()).unwrap();
        let t = app.update(msg(Action::Jump(xml)));
        finish(&mut app, t).await;
        assert_eq!(app.explorer.archive.line, Some(1));
        let _ = app.archive_view();
        assert_eq!(app.explorer.archive.highlight, "needle");
        let first = app.update(msg(Action::Filter("view".into())));
        let second = app.update(msg(Action::Filter("NEEDLE".into())));
        finish(&mut app, second).await;
        finish(&mut app, first).await;
        assert_eq!(
            app.explorer.archive.filtered.as_deref(),
            Some([1].as_slice())
        );
        let _ = app.update(msg(Action::Hex));
        let hex = app.update(msg(Action::Filter("3C 76".into())));
        finish(&mut app, hex).await;
        assert_eq!(
            app.explorer.archive.filtered.as_deref(),
            Some([0].as_slice())
        );
        let _ = app.update(msg(Action::Hex));
        assert!(app.explorer.archive.filtered.is_none());
        app.session = Some(tmp.path().into());
        app.checkpoint().unwrap();
        let mut restored = App::new();
        let task = restored.restore(tmp.path().into());
        finish(&mut restored, task).await;
        let state = &restored.explorer.archive;
        assert!(state.open && state.preview.is_some());
        assert_eq!(state.tabs, ["res/layout/a.xml"]);
        let t = app.update(msg(Action::Jump(code)));
        finish(&mut app, t).await;
        assert!(!app.explorer.archive.open);
        let e = &app.explorer;
        assert!(
            e.source
                .as_ref()
                .unwrap()
                .line(e.matches[e.hit])
                .contains("needle")
        );
    }
    #[test]
    #[ignore = "requires PULSE_TEST_APK"]
    fn real_archive() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let read =
            |name: &str| scan(&path, ReadJob::File(name.into()), Default::default()).unwrap();
        let Data::Names(names) = scan(&path, ReadJob::Names, Default::default()).unwrap() else {
            unreachable!()
        };
        let Data::File {
            manifest, lines, ..
        } = read("AndroidManifest.xml")
        else {
            unreachable!()
        };
        assert!(!manifest.is_empty() && lines.iter().any(|s| s.contains("manifest")));
        let Data::File {
            lines: strings,
            note,
            ..
        } = read("resources.arsc")
        else {
            unreachable!()
        };
        assert!(!strings.is_empty(), "{note:?}");
        let mut zip = Archive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let data = super::read(&mut zip, "resources.arsc", MAX).unwrap();
        let table = pulse_dex::resources::ResourceTable::parse(&data).unwrap();
        for ty in ["string", "layout"] {
            let r = table
                .resources()
                .find(|r| {
                    r.type_name() == ty
                        && r.values().any(|(_, v)| {
                            matches!(
                                v,
                                pulse_dex::resources::EntryValue::Simple(
                                    pulse_dex::resources::Value::String(_)
                                )
                            )
                        })
                })
                .unwrap();
            let by_name = format!("{ty}/{}", r.name());
            let by_id = format!("{:#010x}", r.id().0);
            let location = |data| match data {
                Data::Location(f, n) => (f, n),
                _ => panic!(),
            };
            let loc = location(actions::resolve(&mut zip, &by_id).unwrap());
            assert_eq!(loc, location(actions::resolve(&mut zip, &by_name).unwrap()));
            if ty == "string" {
                assert!(strings[loc.1 - 1].contains(r.name().as_ref()))
            } else {
                assert!(names.contains(&loc.0))
            }
        }
        let png = names.iter().find(|n| n.ends_with(".png")).unwrap();
        assert!(matches!(
            read(png),
            Data::File {
                picture: Some(_),
                ..
            }
        ));
        let xml = names
            .iter()
            .find(|n| n.starts_with("res/") && n.ends_with(".xml"))
            .unwrap();
        assert!(matches!(read(xml),Data::File{lines,..} if !lines.is_empty()));
        eprintln!(
            "files {} manifest {} strings {}",
            names.len(),
            manifest.len(),
            strings.len()
        );
    }
}
