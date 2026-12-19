use super::*;
use iced::widget::{column, image, mouse_area, rich_text, span};
use pulse_dex::CancellationToken;
use std::{
    collections::BTreeSet,
    io::Read,
    sync::atomic::{AtomicU64, Ordering},
};
mod actions;
mod detail;
pub(super) use actions::Saved;
use iced::keyboard::key::Named;
type Archive = zip::ZipArchive<std::fs::File>;
type Result<T> = std::result::Result<T, String>;
pub(super) const PAGE: usize = 80;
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
    Activate(String),
    CloseActive,
    Class(usize),
    OpenClass(usize, bool),
    Variant(usize),
    Menu(String, Option<String>),
    Pin(String),
    Only(String, bool),
    Preview(String),
    Block(usize),
    Format,
    Fold(usize),
    Inspect(String),
    Refs(String),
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
    TreeScroll(f32, f32),
    TreeMode,
    TreeExpand(bool),
    TreeFilter(String),
    ClassRefs(usize),
    Page(usize),
    Hex,
    Ready(u64, Result<Arc<Data>>),
}
fn msg(a: Action) -> Msg {
    Msg::Archive(a)
}
#[derive(Default)]
pub(crate) struct State {
    pub open: bool,
    pub(super) unified: bool,
    classes: std::collections::BTreeMap<String, usize>,
    last_class: Option<(usize, std::time::Instant)>,
    variant: usize,
    context: (String, Option<String>),
    pinned: BTreeSet<String>,
    temporary: Option<String>,
    last_click: Option<(String, std::time::Instant)>,
    xml: Option<detail::Xml>,
    inspector: Option<Arc<detail::Resource>>,
    resource: Option<String>,
    restore: Option<Saved>,
    cursor: Option<usize>,
    zoom: i8,
    edge: i8,
    highlight: String,
    pattern: Option<regex::Regex>,
    pub(crate) names: Vec<String>,
    expanded: BTreeSet<String>,
    rows: Vec<String>,
    tabs: Vec<String>,
    drag: Option<String>,
    pub(super) selected: String,
    query: String,
    filter: String,
    filtered: Option<Vec<usize>>,
    filtering: Option<(u64, CancellationToken)>,
    searching: bool,
    hits: Option<Vec<Hit>>,
    partial: bool,
    flat: bool,
    classes_only: bool,
    branches: tree_ui::Branches,
    viewport: Position,
    pub(super) tree_filter: String,
    pub(super) page: usize,
    hex: bool,
    summary: bool,
    preview: Option<Arc<Data>>,
    pending: Option<(u64, CancellationToken)>,
    error: Option<String>,
    pub(super) line: Option<usize>,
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
    Inspector(Arc<detail::Resource>),
    Block {
        bytes: Vec<u8>,
        part: usize,
        total: u64,
    },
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
    Block(String, usize),
    Inspect(String),
    Refs(String),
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
    read_checked(zip, name, limit, None)
}
fn read_checked(
    zip: &mut Archive,
    name: &str,
    limit: usize,
    cancel: Option<&CancellationToken>,
) -> Result<Vec<u8>> {
    let mut entry = zip.by_name(name).map_err(err)?;
    if entry.size() > limit as u64 {
        return Err(format!("{name} > {} MiB", limit >> 20));
    }
    let expected = entry.size() as usize;
    let mut bytes = Vec::with_capacity(expected);
    while bytes.len() < expected {
        if cancel.is_some_and(CancellationToken::is_cancelled) {
            return Err("Cancelled".into());
        }
        let start = bytes.len();
        bytes.resize((start + 262144).min(expected), 0);
        entry.read_exact(&mut bytes[start..]).map_err(err)?;
    }
    if entry.read(&mut [0u8]).map_err(err)? != 0 {
        return Err("ZipUnsafe".into());
    }
    Ok(bytes)
}
pub(crate) fn source(name: &str, bytes: &[u8]) -> Result<Vec<String>> {
    if name == "resources.arsc" {
        use pulse_dex::resources::{EntryValue, ResourceTable, Value};
        // Walk borrowed values once instead of copying the table and building a second list.
        let table = ResourceTable::parse(bytes).map_err(err)?;
        let mut lines = Vec::new();
        for r in table.resources() {
            for (config, value) in r.values() {
                let qualifier = if config.is_default() {
                    "default".into()
                } else {
                    config.to_string()
                };
                let text = match value {
                    EntryValue::Simple(Value::String(s)) => s,
                    v => v.to_string(),
                };
                lines.push(format!(
                    "[{qualifier}]  {:#010x}  {}/{}  =  {}",
                    r.id().0,
                    r.type_name(),
                    r.name(),
                    text.replace('\n', "\\n")
                ));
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
fn thin() -> iced::widget::scrollable::Scrollbar {
    iced::widget::scrollable::Scrollbar::new()
        .width(5)
        .scroller_width(5)
        .spacing(5)
}
fn hex(bytes: &[u8], n: usize) -> String {
    hex_base(bytes, n, 0)
}
fn hex_base(bytes: &[u8], n: usize, base: usize) -> String {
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
    format!("{:08X}  {h:47}   {a}", offset + base)
}
fn scan(path: &std::path::Path, job: ReadJob, token: CancellationToken) -> Result<Data> {
    let mut zip = Archive::new(std::fs::File::open(path).map_err(err)?).map_err(err)?;
    match job {
        ReadJob::Extract(name, dest) => actions::extract(zip, &name, &dest, token),
        ReadJob::Inspect(key) => {
            detail::inspect(&mut zip, &key).map(|r| Data::Inspector(Arc::new(r)))
        }
        ReadJob::Block(name, part) => detail::block(&mut zip, &name, part, token),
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
                return detail::block(&mut zip, &name, 0, token);
            }
            let bytes = read_checked(&mut zip, &name, MAX, Some(&token))?;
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
        ReadJob::Search(ref q) | ReadJob::Refs(ref q) => {
            let refs = matches!(job, ReadJob::Refs(_));
            let terms = if refs {
                detail::inspect(&mut zip, q)?.needles()
            } else {
                vec![q.clone()]
            };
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
                if !name.ends_with('/') && !refs && name.contains(q) {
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
                if refs && name == "resources.arsc" {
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
                    if terms.iter().any(|v| {
                        s.contains(v.as_str())
                            || (refs && v.starts_with("0x") && s.to_ascii_lowercase().contains(v))
                    }) {
                        out.push(Hit {
                            file: name.clone(),
                            line: n + 1,
                            detail: short(&s, 100),
                            code: None,
                        })
                    }
                }
            }
            if dex && refs {
                partial |=
                    detail::code_references(path, &terms, &mut groups[3], &token).unwrap_or(true)
            } else if dex {
                let out = &mut groups[3];
                let mut j = pulse_dex::Job::new(token.clone(), |_| {});
                let mut seen = std::collections::HashSet::new();
                for needle in &terms {
                    if token.is_cancelled() {
                        break;
                    }
                    let res = j.search(path, pulse_dex::Scope::Line, needle, |h| {
                        if !seen.insert((h.dex.clone(), h.class.clone(), h.line)) {
                            return Ok(());
                        }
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
        self.searching = matches!(job, ReadJob::Search(_) | ReadJob::Refs(_));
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
    pub(super) fn classes_view(&mut self, flat: bool) {
        self.unified = true;
        self.classes_only = true;
        self.flat = flat;
        self.viewport.offset = AbsoluteOffset::default();
        self.hits = None;
        self.cursor = None;
        self.rebuild();
    }
    fn rebuild(&mut self) {
        self.rows.clear();
        let mut seen = BTreeSet::new();
        let input = self.tree_filter.trim();
        let dex = input.strip_prefix("dex:");
        let q = input
            .strip_prefix('L')
            .and_then(|v| v.strip_suffix(';'))
            .unwrap_or(input)
            .to_lowercase()
            .replace('.', "/");
        if self.branches.folders.is_empty() {
            self.branches = tree_ui::Branches::index(
                self.classes
                    .keys()
                    .chain(self.names.iter())
                    .map(String::as_str),
                "",
            );
        }
        for file in self
            .classes
            .keys()
            .chain(self.names.iter().take(if self.classes_only {
                0
            } else {
                self.names.len()
            }))
        {
            if let Some(dex) = dex {
                if file.split('/').nth(1) != Some(dex) {
                    continue;
                }
            } else if !q.is_empty() && !file.to_lowercase().replace('.', "/").contains(&q) {
                continue;
            }
            if !self.flat && q.is_empty() {
                let mut visible = true;
                for dir in self.branches.ancestors(file) {
                    if seen.insert(dir) {
                        self.rows.push(dir.into())
                    }
                    if !self.expanded.contains(dir) {
                        visible = false;
                        break;
                    }
                }
                if !visible {
                    continue;
                }
            }
            if !file.ends_with('/') {
                self.rows.push(file.clone())
            }
        }
    }
    fn scroll_tree(&mut self, i: usize) -> Task<Msg> {
        let h = if self.hits.is_some() {
            48.
        } else {
            tree_ui::HEIGHT
        };
        let y = i as f32 * h;
        let height = if self.viewport.height > 0. {
            self.viewport.height
        } else {
            260.
        };
        let offset = self.viewport.offset.y;
        let total = self.hits.as_ref().map_or(self.rows.len(), Vec::len);
        self.viewport.offset.y = if y < offset {
            y
        } else if y + h > offset + height {
            y + h - height
        } else {
            offset
        }
        .min((total as f32 * h - height).max(0.));
        operation::scroll_to("archive-tree", self.viewport.offset)
    }
    pub(super) fn select(&mut self, name: String, line: usize, path: PathBuf) -> Task<Msg> {
        if self.classes_only {
            self.classes_only = false;
            self.flat = false;
            self.rebuild();
        }
        self.xml = None;
        self.inspector = None;
        let same = self.selected == name;
        if !self.tabs.contains(&name) {
            self.tabs.push(name.clone())
        }
        self.zoom = 0;
        self.clear_filter();
        if self.hits.is_none() && !self.rows.contains(&name) {
            self.tree_filter.clear();
            self.expanded
                .extend(self.branches.ancestors(&name).map(str::to_string));
            self.rebuild();
        }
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
            self.cursor.map_or_else(Task::none, |i| self.scroll_tree(i)),
            operation::snap_to("archive-tabs", operation::RelativeOffset { x, y: 0. }),
        ])
    }
}
impl Explorer {
    pub(super) fn reveal_class(&mut self, id: usize) -> Task<Msg> {
        let s = &mut self.archive;
        if s.open || !s.unified || s.hits.is_some() {
            return Task::none();
        }
        let Some(idx) = self.index.as_ref() else {
            return Task::none();
        };
        let c = &idx.classes[id];
        let f = format!(
            "\0Classes/{}/{}.smali",
            idx.dex_names[c.dex],
            c.name.replace('.', "/")
        );
        if !s.classes.contains_key(&f) {
            return Task::none();
        }
        let mut changed = !s.tree_filter.is_empty() && !s.rows.contains(&f);
        if changed {
            s.tree_filter.clear();
        }
        for folder in s.branches.ancestors(&f) {
            changed |= s.expanded.insert(folder.to_owned())
        }
        if changed {
            s.rebuild()
        }
        s.cursor = s.rows.iter().position(|v| v == &f);
        let Some(i) = s.cursor else {
            return Task::none();
        };
        s.scroll_tree(i)
    }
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
        if matches!(a, Key(_)) && self.explorer.is_editing() {
            return Task::none();
        }
        if matches!(a, Copy(_) | Resource(_) | Refs(_)) {
            self.explorer.selection.menu = None;
        }
        if matches!(
            a,
            Show | Open(..) | Preview(_) | Jump(_) | Resource(_) | Refs(_) | Code | OpenClass(..)
        ) {
            self.explorer.remember()
        }
        let changed = self.tr("DexChanged");
        let s = &mut self.explorer.archive;
        match a {
            Key(_)
                if !s.open
                    && (!s.unified && self.explorer.index.is_some()
                        || self.explorer.dock.hidden
                        || self.explorer.tools.report.is_some()) =>
            {
                return Task::none();
            }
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
            Activate(f) => {
                let now = std::time::Instant::now();
                if s.selected == f
                    && s.last_click.as_ref().is_some_and(|(last, t)| {
                        last == &f && t.elapsed() < Duration::from_millis(480)
                    })
                {
                    s.pinned.insert(f.clone());
                    if s.temporary.as_ref() == Some(&f) {
                        s.temporary = None
                    }
                }
                s.last_click = Some((f.clone(), now));
                if f != s.selected {
                    return self.archive_event(Open(f, 0));
                }
            }
            CloseActive => return self.close_archive(),
            Class(id) => {
                let now = std::time::Instant::now();
                let double = s.last_class.is_some_and(|(prev, t)| {
                    prev == id && t.elapsed() < Duration::from_millis(480)
                });
                s.last_class = Some((id, now));
                if double && !self.explorer.pinned(id) {
                    return self.work_event(work::Action::Pin(id));
                }
                return self.archive_event(OpenClass(id, false));
            }
            OpenClass(id, separate) => {
                if !self.save_editor() {
                    return Task::none();
                }
                if self.explorer.archive.open && self.explorer.selected != Some(id) {
                    self.explorer.browser.from_archive = true;
                }
                self.explorer.archive.open = false;
                self.explorer.dock.hidden = false;
                if self.explorer.selected == Some(id) {
                    return self.explorer.reveal_class(id);
                }
                if separate {
                    return self.work_event(work::Action::Separate(id));
                }
                return self.explorer_event(Event::Select(id));
            }
            Variant(n) => s.variant = n,
            Menu(f, line) => {
                s.context = (f, line);
                return self.palette_event(palette::Action::Open(palette::Mode::File));
            }
            Pin(f) => {
                if !s.pinned.remove(&f) {
                    s.pinned.insert(f.clone());
                }
                if s.temporary.as_ref() == Some(&f) {
                    s.temporary = None
                }
            }
            Only(f, right) => {
                if let Some(pos) = s.tabs.iter().position(|v| *v == f) {
                    let mut i = 0;
                    s.tabs.retain(|v| {
                        let keep = s.pinned.contains(v) || *v == f || right && i < pos;
                        i += 1;
                        keep
                    });
                    if !s.tabs.contains(&s.selected) {
                        return s.select(f, 0, path);
                    }
                }
            }
            Preview(f) => {
                s.open = true;
                s.hits = None;
                s.partial = false;
                s.query.clear();
                let now = std::time::Instant::now();
                if s.selected == f
                    && s.last_click
                        .as_ref()
                        .is_some_and(|(v, t)| v == &f && t.elapsed() < Duration::from_millis(480))
                {
                    s.last_click = None;
                    s.pinned.insert(f.clone());
                    if s.temporary.as_ref() == Some(&f) {
                        s.temporary = None;
                    }
                    return Task::none();
                }
                s.last_click = Some((f.clone(), now));
                if !s.tabs.contains(&f)
                    && let Some(old) = s.temporary.replace(f.clone())
                {
                    s.tabs.retain(|t| t != &old || s.pinned.contains(t))
                }
                return s.select(f, 0, path);
            }
            Inspect(key) => {
                s.variant = 0;
                if key.is_empty() {
                    s.inspector = None
                } else {
                    return s.load(path, ReadJob::Inspect(key));
                }
            }
            Refs(key) => {
                s.open = true;
                s.hits = None;
                s.partial = false;
                s.query = key.clone();
                s.inspector = None;
                return s.load(path, ReadJob::Refs(key));
            }
            Block(n) => {
                s.clear_filter();
                return s.load(path, ReadJob::Block(s.selected.clone(), n));
            }
            Format => {
                s.clear_filter();
                s.page = 0;
                s.line = None;
                s.error = None;
                if s.xml.take().is_none()
                    && let Some(Data::File { lines, .. }) = s.preview.as_deref()
                {
                    match detail::Xml::parse(&lines.join("\n")) {
                        Ok(xml) => s.xml = Some(xml),
                        Err(e) => s.error = Some(e),
                    }
                }
            }
            Fold(i) => {
                if let Some(xml) = &mut s.xml {
                    if !xml.collapsed.remove(&i) {
                        xml.collapsed.insert(i);
                    }
                    xml.refresh();
                    s.page = s.page.min(xml.visible.len().saturating_sub(1) / PAGE);
                }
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
                e.appearance = false;
                e.motion = None;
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
                if s.classes_only {
                    s.classes_only = false;
                    s.tree_filter.clear();
                    s.flat = false;
                    s.rebuild();
                }
                s.unified = true;
                if let Some(saved) = &mut s.restore {
                    saved.open = true
                }
                if self.apk.is_empty() {
                    return Task::none();
                }
                s.open = true;
                if s.names.is_empty() {
                    return s.load(path, ReadJob::Names);
                }
            }
            Code => {
                s.unified = true;
                self.explorer.dock.hidden = false;
                s.open = false;
                if let Some(r) = &mut s.restore {
                    r.open = false
                }
                s.drag = None;
                let reveal = self
                    .explorer
                    .selected
                    .map_or_else(Task::none, |id| self.explorer.reveal_class(id));
                return Task::batch([self.explore(), reveal]);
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
                            if let Some(idx) = &self.explorer.index {
                                s.classes = idx
                                    .classes
                                    .iter()
                                    .enumerate()
                                    .map(|(id, c)| {
                                        (
                                            format!(
                                                "\0Classes/{}/{}.smali",
                                                idx.dex_names[c.dex],
                                                c.name.replace('.', "/")
                                            ),
                                            id,
                                        )
                                    })
                                    .collect();
                            }
                            let task = s.listed(path.clone());
                            if let Some(key) = s.resource.take() {
                                return s.load(path, ReadJob::Resource(key));
                            }
                            if !s.open
                                && s.unified
                                && let Some(id) = self.explorer.selected
                            {
                                return Task::batch([task, self.explorer.reveal_class(id)]);
                            }
                            return task;
                        }
                        Data::Location(name, line) => return s.select(name.clone(), *line, path),
                        Data::Inspector(info) => {
                            s.inspector = Some(info.clone());
                        }
                        Data::Block { .. } => {
                            s.preview = Some(data);
                            s.page = 0;
                            return operation::scroll_to(
                                "archive-content",
                                AbsoluteOffset { x: 0., y: 0. },
                            );
                        }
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
                            s.viewport.offset = AbsoluteOffset::default();
                            return operation::scroll_to(
                                "archive-tree",
                                AbsoluteOffset { x: 0., y: 0. },
                            );
                        }
                    },
                }
            }
            Ready(..) => {}
            Open(name, n) => {
                s.open = true;
                s.hits = None;
                s.partial = false;
                s.query.clear();
                return s.select(name, n, path);
            }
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
                    s.open = true;
                    let task = s.select(h.file, h.line, path);
                    s.highlight = s.query.trim().into();
                    s.pattern = filter_pattern(&s.highlight);
                    s.cursor = Some(i);
                    return task;
                }
            }
            Close(name) => {
                s.pinned.remove(&name);
                if s.temporary.as_ref() == Some(&name) {
                    s.temporary = None
                }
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
                s.xml = None;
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
                s.viewport.offset = AbsoluteOffset::default();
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
            TreeScroll(y, h) => {
                s.viewport.offset.y = y;
                s.viewport.height = h;
            }
            TreeFilter(q) => {
                s.tree_filter = q;
                s.cursor = None;
                s.rebuild();
                return s.scroll_tree(0);
            }
            TreeMode | TreeExpand(_) => {
                match a {
                    TreeMode => s.flat = !s.flat,
                    TreeExpand(true) => s.expanded = s.branches.folders.clone(),
                    _ => s.expanded.clear(),
                }
                if matches!(a, TreeExpand(_)) {
                    s.tree_filter.clear()
                }
                s.rebuild();
                s.cursor = None;
                if matches!(a, TreeMode)
                    && s.tree_filter.is_empty()
                    && !s.open
                    && let Some(id) = self.explorer.selected
                {
                    return self.explorer.reveal_class(id);
                }
                if s.open
                    && matches!(a, TreeMode)
                    && !s.flat
                    && s.tree_filter.is_empty()
                    && !s.selected.is_empty()
                {
                    s.expanded
                        .extend(s.branches.ancestors(&s.selected).map(str::to_string));
                    s.rebuild()
                }
                if s.open
                    && let Some(i) = s.rows.iter().position(|p| p == &s.selected)
                {
                    s.cursor = Some(i);
                    return s.scroll_tree(i);
                }
                return s.scroll_tree(0);
            }
            ClassRefs(id) => {
                let symbol = format!("L{};", self.explorer.tab_name(id).replace('.', "/"));
                self.explorer.archive.open = false;
                let _ = self.tools_event(tools::Action::Symbol(symbol));
                return self.tools_event(tools::Action::Lookup(true));
            }
            Page(n) => {
                s.page = n;
                return operation::scroll_to("archive-content", AbsoluteOffset { x: 0., y: 0. });
            }
            Hex => {
                s.xml = None;
                s.clear_filter();
                s.hex = !s.hex;
                s.page = 0;
            }
            Summary => {
                s.xml = None;
                s.clear_filter();
                s.summary = !s.summary;
                s.hex = false;
                s.page = 0;
            }
        }
        Task::none()
    }
    pub(super) fn archive_tree(&self) -> Element<'_, Msg> {
        use Action::*;
        let e = &self.explorer;
        let s = &e.archive;
        let len = s.hits.as_ref().map_or(s.rows.len(), Vec::len);
        let height = if s.hits.is_some() {
            48.
        } else {
            tree_ui::HEIGHT
        };
        let range = s.viewport.visible(len, height);
        let mut list = column![space().height(range.start as f32 * height)].width(Fill);
        let flat = s.flat || !s.tree_filter.trim().is_empty();
        for i in range.clone() {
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
                let id = s.classes.get(f).copied();
                let folder = f.ends_with('/');
                let depth = if flat {
                    0
                } else {
                    s.branches.ancestors(f).count()
                };
                let label = if f == "\0Classes/" {
                    self.tr("Classes").to_owned()
                } else if let Some(id) = id {
                    let name = e.tab_name(id);
                    if flat {
                        name.into()
                    } else {
                        name.rsplit('.').next().unwrap_or(name).into()
                    }
                } else if flat {
                    f.clone()
                } else {
                    let name = s.branches.label(f, "");
                    if f.starts_with('\0') {
                        name.replace('/', ".")
                    } else {
                        name.into()
                    }
                };
                let (icon, color) = if let Some(c) =
                    id.and_then(|id| e.index.as_ref()?.classes.get(id))
                {
                    (
                        tree_ui::class_glyph(c),
                        if c.is_interface {
                            iced::color!(0xa387ef)
                        } else if c.is_enum {
                            iced::color!(0xe89862)
                        } else {
                            iced::color!(0x59b8a2)
                        },
                    )
                } else if folder {
                    (design::OPEN_FILE, iced::color!(0xdca54b))
                } else {
                    match f.rsplit('.').next().unwrap_or("") {
                        "xml" => (design::DECODE, iced::color!(0x40ac94)),
                        "png" | "gif" | "jpg" | "webp" => (design::REPORT, iced::color!(0xb78aee)),
                        "arsc" => (design::SETTINGS, iced::color!(0xe6ba58)),
                        "json" | "txt" | "properties" => (design::DUP, iced::color!(0x5acac7)),
                        "ttf" | "otf" => (design::INFO, iced::color!(0xec84aa)),
                        "dex" | "so" => (design::BUILD, iced::color!(0xdd795e)),
                        _ => (design::DUP, iced::color!(0x679de6)),
                    }
                };
                let edited = id.is_some_and(|id| {
                    e.edits.contains_key(&id) || e.dirty && e.selected == Some(id)
                });
                let active = s.cursor == Some(i)
                    || s.cursor.is_none()
                        && if s.open {
                            s.selected == *f
                        } else {
                            id.is_some() && e.selected == id
                        };
                let mut line = row![
                    tree_ui::guides(depth),
                    text(if !folder {
                        " "
                    } else if s.expanded.contains(f) {
                        "▾"
                    } else {
                        "▸"
                    })
                    .width(10)
                    .size(12),
                    design::icon(icon)
                        .width(15)
                        .height(15)
                        .style(move |theme: &Theme, _| iced::widget::svg::Style {
                            color: Some(if edited {
                                theme.palette().warning
                            } else if theme.extended_palette().is_dark {
                                color
                            } else {
                                iced::Color::from_rgb(
                                    color.r * 0.64,
                                    color.g * 0.64,
                                    color.b * 0.64,
                                )
                            })
                        }),
                    text(short(
                        &label,
                        ((e.panel_width() - 80. - depth.min(10) as f32 * 12.) / 7.).max(5.)
                            as usize
                    ))
                    .width(Fill)
                    .size(13)
                    .wrapping(text::Wrapping::None)
                ]
                .align_y(iced::Center)
                .spacing(3);
                if edited {
                    line = line.push(text("●").size(10).style(|t: &Theme| text::Style {
                        color: Some(t.palette().warning),
                    }))
                }
                if id.is_none() && !folder {
                    line = line.push(
                        mouse_area(text("⠿").size(13))
                            .interaction(iced::mouse::Interaction::Grab)
                            .on_press(msg(Drag(f.clone()))),
                    )
                }
                let entry = button(line)
                    .height(height)
                    .width(Fill)
                    .padding([0, 4])
                    .clip(true)
                    .style(move |t, status| tree_ui::style(t, status, active))
                    .on_press(msg(if let Some(id) = id {
                        Class(id)
                    } else if folder {
                        Folder(f.clone())
                    } else {
                        Preview(f.clone())
                    }));
                let item = mouse_area(tip(entry, f.trim_start_matches('\0')));
                list = list.push(if let Some(id) = id {
                    item.on_right_press(palette::open(palette::Mode::Class(id)))
                } else if f.starts_with('\0') {
                    item
                } else {
                    item.on_right_press(msg(Menu(f.clone(), None)))
                });
            }
        }
        list = list.push(space().height((len - range.end) as f32 * height));
        let top = (s.viewport.offset.y / height) as usize;
        let sticky = s
            .rows
            .get(top)
            .and_then(|f| f.trim_end_matches('/').rsplit_once('/'))
            .map_or("", |(p, _)| p.trim_start_matches('\0'));
        let caption = if sticky.is_empty() {
            if s.classes_only {
                format!("{} · {}", self.tr("Classes"), s.classes.len())
            } else {
                format!("{} · {}", self.tr("ScanFiles"), s.names.len())
            }
        } else if let Some((_, package)) = sticky
            .strip_prefix("Classes/")
            .and_then(|s| s.split_once('/'))
        {
            package.replace('/', ".")
        } else {
            sticky.to_string()
        };
        let side = column![
            (!s.open && s.hits.is_some())
                .then(|| button(self.tr("DeviceToolsClear")).on_press(msg(Query(String::new())))),
            s.hits
                .as_ref()
                .is_some_and(Vec::is_empty)
                .then(|| text(self.tr("CodeEmpty")).size(13)),
            s.hits.is_none().then(|| self
                .clearable(
                    self.tr(if s.classes_only {
                        "ClassFilter"
                    } else {
                        "Filter"
                    }),
                    &s.tree_filter
                )
                .style(design::input)
                .id("classes-filter")
                .padding(5)
                .on_submit_maybe(
                    s.rows
                        .first()
                        .map(|p| msg(if let Some(id) = s.classes.get(p) {
                            Class(*id)
                        } else if p.ends_with('/') {
                            Folder(p.clone())
                        } else {
                            Preview(p.clone())
                        }))
                )
                .on_input(|q| msg(TreeFilter(q)))),
            s.hits.is_none().then(|| row![
                tip(
                    text(short(
                        &caption,
                        ((e.panel_width() - 110.) / 7.).max(4.) as usize
                    ))
                    .size(12)
                    .style(design::muted)
                    .width(Fill)
                    .wrapping(text::Wrapping::None),
                    sticky
                ),
                tree_ui::controls(
                    self,
                    s.flat,
                    msg(TreeMode),
                    msg(TreeExpand(true)),
                    msg(TreeExpand(false))
                )
            ]
            .align_y(iced::Center)),
            s.partial.then(|| text(self.tr("ArchivePartial")).size(12)),
            scrollable(
                container(list)
                    .padding(iced::Padding::default().right(9))
                    .width(Fill)
            )
            .on_scroll(|v| msg(TreeScroll(v.absolute_offset().y, v.bounds().height)))
            .direction(Direction::Vertical(thin()))
            .id("archive-tree")
            .height(Fill)
        ]
        .spacing(6)
        .width(e.side_width())
        .height(Fill);
        side.into()
    }
    pub(super) fn archive_view(&self) -> Element<'_, Msg> {
        use Action::*;
        let e = &self.explorer;
        let s = &e.archive;
        let mut top = row![
            button(self.tr("ExploreSmali")).on_press(msg(Code)),
            design::tool(
                design::SEARCH,
                self.tr("QuickOpen"),
                Some(palette::open(palette::Mode::Quick))
            ),
            design::tool(
                "M20 12H4M11 5l-7 7 7 7",
                self.tr("BackCode"),
                Some(browser::msg(browser::Action::History(true)))
            ),
            design::tool(
                "M4 12h16M13 5l7 7-7 7",
                self.tr("ForwardCode"),
                Some(browser::msg(browser::Action::History(false)))
            ),
            self.clearable(self.tr("ArchiveSearch"), &s.query)
                .id("archive-query")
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
        let side = self.archive_tree();
        let mut tabs = row![].spacing(5).align_y(iced::Center);
        for f in &s.tabs {
            let tab = button(
                text(format!(
                    "{}{}",
                    if s.pinned.contains(f) {
                        "◆ "
                    } else if s.temporary.as_ref() == Some(f) {
                        "◌ "
                    } else {
                        ""
                    },
                    short(f.rsplit('/').next().unwrap_or(f), 18)
                ))
                .size(13)
                .wrapping(text::Wrapping::None),
            )
            .width(162)
            .on_press(msg(Activate(f.clone())))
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
                    mouse_area(tip(tab, f))
                        .on_right_press(msg(Menu(f.clone(), None)))
                        .on_release(msg(Drop(f.clone()))),
                    design::tool(
                        design::CLOSE,
                        if s.selected == *f {
                            self.command_hint("CloseTab")
                        } else {
                            self.tr("CloseTab").into()
                        },
                        Some(msg(Close(f.clone())))
                    )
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
            let message = match err.as_str() {
                "ZipUnsafe" => self.tr("ZipUnsafe").to_owned(),
                "FileExists" => self.tr("FileExists").to_owned(),
                "ResourceMissing" => self.tr("ResourceMissing").to_owned(),
                _ => crate::i18n::archive_error(self.lang(), err)
                    .unwrap_or_else(|| format!("{}\n{err}", self.tr("ArchiveError"))),
            };
            body = body
                .push(self.diagnostic_button(&message))
                .push(text(message).style(text::danger))
        }
        if s.pending.is_some() {
            body = body.push(text(self.tr("Reading"))).push(super::skeleton())
        }
        if let Some(info) = &s.inspector {
            let mut variants = column![].spacing(3);
            for (cfg, value, file) in info.variants.iter().skip(s.variant * PAGE).take(PAGE) {
                let target = file
                    .as_ref()
                    .map(|f| Open(f.clone(), 0))
                    .unwrap_or_else(|| Copy(value.clone()));
                variants = variants.push(
                    button(text(format!("[{cfg}]  {}", short(value, 140))).size(13))
                        .style(button::text)
                        .width(Fill)
                        .on_press(msg(target)),
                );
            }
            body = body
                .push(
                    row![
                        text(format!(
                            "{:#010x} · {} ({})",
                            info.id,
                            info.name,
                            info.variants.len()
                        ))
                        .size(13)
                        .width(Fill),
                        button("‹")
                            .on_press_maybe(s.variant.checked_sub(1).map(|n| msg(Variant(n)))),
                        button("›").on_press_maybe(
                            ((s.variant + 1) * PAGE < info.variants.len())
                                .then_some(msg(Variant(s.variant + 1)))
                        ),
                        button(self.tr("CodeRefs")).on_press(msg(Refs(info.name.clone()))),
                        button("×").on_press(msg(Inspect(String::new())))
                    ]
                    .align_y(iced::Center)
                    .spacing(4),
                )
                .push(scrollable(variants).height(128));
        }
        if let Some(Data::Block { bytes, part, total }) = s.preview.as_deref() {
            let base = part * detail::BLOCK;
            let mut content = column![].max_width(1100);
            for n in (s.page * PAGE..bytes.len().div_ceil(16)).take(PAGE) {
                let label = hex_base(bytes, n, base);
                content = content.push(
                    mouse_area(text(label.clone()).size(13).font(e.prefs.font()))
                        .on_right_press(msg(Menu(s.selected.clone(), Some(label)))),
                );
            }
            let last = ((*total - 1) / detail::BLOCK as u64) as usize;
            body = body
                .push(
                    row![
                        button("«").on_press(msg(Block(0))),
                        button("‹").on_press_maybe(part.checked_sub(1).map(|n| msg(Block(n)))),
                        text(format!("{} / {}", part + 1, last + 1)),
                        button("›").on_press_maybe((*part < last).then_some(msg(Block(part + 1)))),
                        button("»").on_press(msg(Block(last))),
                        pager(s.page, bytes.len().div_ceil(16)),
                        button(self.tr("ExtractEntry")).on_press(msg(Extract(s.selected.clone())))
                    ]
                    .spacing(5)
                    .align_y(iced::Center)
                    .wrap(),
                )
                .push(
                    scrollable(content)
                        .direction(Direction::Both {
                            horizontal: thin(),
                            vertical: thin(),
                        })
                        .id("archive-content")
                        .height(Fill)
                        .width(Fill),
                )
                .push(
                    text(format!(
                        "Hex · {total} B · 0x{:08X} · 100%",
                        base + s.page * PAGE * 16
                    ))
                    .size(12)
                    .font(e.prefs.font()),
                );
        } else if let Some(Data::File {
            bytes,
            lines,
            picture,
            manifest,
            note,
        }) = s.preview.as_deref()
        {
            let binary = s.hex || (lines.is_empty() && picture.is_none());
            let summary = s.summary && !manifest.is_empty() && !binary;
            let rows = if let Some(xml) = &s.xml {
                &xml.lines
            } else if summary {
                manifest
            } else {
                lines
            };
            let count = s.filtered.as_ref().map_or_else(
                || {
                    if let Some(xml) = &s.xml {
                        xml.visible.len()
                    } else if binary {
                        bytes.len().div_ceil(16)
                    } else {
                        rows.len()
                    }
                },
                Vec::len,
            );
            let mut bar = row![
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
            if !binary && !summary && s.selected.ends_with(".xml") {
                bar = bar.push(
                    button(self.tr(if s.xml.is_some() {
                        "CodeCompact"
                    } else {
                        "CodeFormatted"
                    }))
                    .on_press(msg(Format)),
                )
            }
            if binary || picture.is_none() {
                bar = bar.push(
                    self.clearable(self.tr("FindCode"), &s.filter)
                        .id("archive-find")
                        .on_input(|q| msg(Filter(q)))
                        .width(180),
                );
            }
            if !manifest.is_empty() {
                bar = bar.push(
                    button(if summary {
                        "XML"
                    } else {
                        "AndroidManifest.xml"
                    })
                    .on_press(msg(Summary)),
                )
            }
            body = body.push(bar.push(pager(s.page, count)).wrap());
            if let Some(n) = note {
                body = body.push(text(format!("{} · {n}", self.tr("ArchiveError"))).size(12))
            }
            if bytes.is_empty() {
                body = body.push(text(self.tr("EmptyEntry")).style(design::muted))
            } else if binary && !s.hex {
                body = body.push(text(self.tr("BinaryEntry")).size(12).style(design::muted))
            } else if count == 0 && picture.is_none() {
                body = body.push(text(self.tr("CodeEmpty")).style(design::muted))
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
                            mouse_area(
                                image(pic.clone())
                                    .width(*width as f32 * scale)
                                    .height(*height as f32 * scale),
                            )
                            .on_right_press(msg(Menu(s.selected.clone(), None))),
                        )
                        .direction(Direction::Both {
                            vertical: thin(),
                            horizontal: thin(),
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
                let light = !design::selected(&self.settings.theme_mode)
                    .extended_palette()
                    .is_dark;
                for position in (s.page * PAGE..count).take(PAGE) {
                    let n = if let Some(xml) = &s.xml {
                        xml.visible[position]
                    } else {
                        s.filtered.as_ref().map_or(position, |v| v[position])
                    };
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
                        highlight(&label, e.prefs.font(), light)
                    } else {
                        let font = row_font(&label, e.prefs.font());
                        text(label.clone())
                            .font(font)
                            .size(FONT_SIZE)
                            .wrapping(iced::widget::text::Wrapping::None)
                            .into()
                    };
                    let mut tools = row![].spacing(2);
                    if let Some(xml) = &s.xml {
                        let fold: Element<Msg> = if xml.folds.contains_key(&n) {
                            button(if xml.collapsed.contains(&n) {
                                "▸"
                            } else {
                                "▾"
                            })
                            .style(button::text)
                            .padding(1)
                            .on_press(msg(Fold(n)))
                            .width(20)
                            .into()
                        } else {
                            space().width(20).into()
                        };
                        tools = tools.push(fold)
                    }
                    if !binary {
                        let info: Element<Msg> = if let Some(key) = actions::reference(&rows[n]) {
                            button("ⓘ")
                                .width(20)
                                .padding(1)
                                .style(button::text)
                                .on_press(msg(Inspect(key)))
                                .into()
                        } else {
                            space().width(20).into()
                        };
                        tools = tools.push(info)
                    }
                    let item = mouse_area(tools.push(item)).on_right_press(msg(Menu(
                        s.selected.clone(),
                        Some(if binary { label } else { rows[n].clone() }),
                    )));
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
                            horizontal: thin(),
                            vertical: thin(),
                        })
                        .id("archive-content")
                        .spacing(6)
                        .width(Fill)
                        .height(Fill),
                )
            }
            let kind = if binary {
                "Hex"
            } else if picture.is_some() {
                "RGBA"
            } else if s.selected.ends_with(".xml") {
                "XML · UTF-8"
            } else {
                "UTF-8"
            };
            let pos = s
                .line
                .filter(|n| n / PAGE == s.page && s.filtered.is_none())
                .map_or(s.page * PAGE + 1, |n| n + 1);
            body = body.push(
                text(format!(
                    "{} B · {kind} · L{} / {} · {}%",
                    bytes.len(),
                    pos.min(count),
                    count,
                    2f32.powi(s.zoom.into()) * 100.
                ))
                .font(e.prefs.font())
                .size(12),
            );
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
fn pager(page: usize, total: usize) -> Element<'static, Msg> {
    let go = |n| msg(Action::Page(n));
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

fn highlight(line: &str, font: Font, light: bool) -> Element<'static, Msg> {
    static XML: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#""[^"]*"|<[/?!]?[\w.:-]+|[\w.:-]+=|/?>"#).unwrap()
    });
    let mut spans = vec![];
    let mut at = 0;
    for m in XML.find_iter(line) {
        spans.push(span::<(), Font>(line[at..m.start()].to_owned()));
        spans.push(
            span::<(), Font>(m.as_str().to_owned()).color(if m.as_str().starts_with('"') {
                if light {
                    iced::color!(0x006049)
                } else {
                    iced::color!(0x6ed6ae)
                }
            } else if m.as_str().ends_with('=') {
                if light {
                    iced::color!(0x894600)
                } else {
                    iced::color!(0xffc073)
                }
            } else {
                if light {
                    iced::color!(0x174a99)
                } else {
                    iced::color!(0xa6c6ff)
                }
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
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: iced::keyboard::Key::Named(k @ (ArrowLeft | ArrowRight)),
        modifiers,
        ..
    }) = &event
        && modifiers.alt()
    {
        return Some(browser::msg(browser::Action::History(*k == ArrowLeft)));
    }
    if let iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
        b @ (iced::mouse::Button::Back | iced::mouse::Button::Forward),
    )) = &event
    {
        return Some(browser::msg(browser::Action::History(
            *b == iced::mouse::Button::Back,
        )));
    }
    if status == iced::event::Status::Ignored
        && let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key:
                iced::keyboard::Key::Named(
                    k @ (ArrowDown | ArrowUp | ArrowLeft | ArrowRight | Home | End | Enter),
                ),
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
impl App {
    pub(crate) fn archive_find(&self) -> Task<Msg> {
        let s = &self.explorer.archive;
        operation::focus(
            if matches!(s.preview.as_deref(), Some(Data::File { picture: None, .. })) || s.hex {
                "archive-find"
            } else {
                "archive-query"
            },
        )
    }
    pub(crate) fn close_archive(&mut self) -> Task<Msg> {
        self.archive_event(Action::Close(self.explorer.archive.selected.clone()))
    }
    pub(crate) fn archive_menu(&self) -> Vec<(String, Msg)> {
        use Action::*;
        let s = &self.explorer.archive;
        let (f, line) = &s.context;
        let mut out = vec![];
        let mut add = |key, action| out.push((self.tr(key).to_string(), msg(action)));
        if let Some(value) = line {
            add("Copy", Copy(value.clone()));
            if let Some(key) = actions::reference(value) {
                add("GoResource", Resource(key.clone()));
                add("Inspector", Inspect(key.clone()));
                add("CodeRefs", Refs(key))
            }
        }
        if line.is_none() && !f.ends_with('/') && !f.is_empty() {
            add("NavOpenTab", Open(f.clone(), 0));
            add(
                "NavCopyName",
                Copy(f.rsplit('/').next().unwrap_or(f).to_owned()),
            );
        }
        if s.tabs.contains(f) {
            add(
                if s.pinned.contains(f) {
                    "UnpinTab"
                } else {
                    "PinTab"
                },
                Pin(f.clone()),
            );
            add("CloseTab", Close(f.clone()));
            add("CloseOthers", Only(f.clone(), false));
            add("CloseRight", Only(f.clone(), true))
        }
        add("CopyPath", Copy(f.clone()));
        add("ExtractEntry", Extract(f.clone()));
        out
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
    fn xml_keeps_mixed_content_and_nested_folds() {
        let mut xml = detail::Xml::parse(r#"<r a="&gt;"><x><b/>more</x><y><z/></y></r>"#).unwrap();
        let multiline = detail::Xml::parse("<manifest\n xmlns:x=\"x\"><x:a/></manifest>").unwrap();
        assert!(multiline.lines.iter().all(|l| !l.contains('\n')));
        assert_eq!(xml.lines[1], "  <x><b/>more</x>");
        assert_eq!(xml.visible.len(), 6);
        xml.collapsed.insert(2);
        xml.refresh();
        assert_eq!(xml.visible, [0, 1, 2, 5]);
        xml.collapsed.insert(0);
        xml.refresh();
        assert_eq!(xml.visible, [0]);
        assert!(detail::Xml::parse("<r>").is_err());
        assert_eq!(
            actions::reference("android:text=\"@string/title\"").as_deref(),
            Some("string/title")
        );
    }
    #[test]
    fn broken_archive_dex_and_resources_do_not_block_other_entries() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.apk");
        std::fs::write(&path, b"PK\x03\x04").unwrap();
        assert!(scan(&path, ReadJob::Names, Default::default()).is_err());
        assert!(Index::open(&path).is_err());
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, content) in [
            ("classes.dex", b"dex\n035\0".as_slice()),
            ("resources.arsc", b"bad"),
            ("AndroidManifest.xml", &[3, 0, 8, 0]),
            ("assets/help.txt", b"help"),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        assert!(Index::open(&path).is_err());
        assert!(
            detail::code_references(&path, &["x".into()], &mut vec![], &Default::default())
                .unwrap()
        );
        for name in ["resources.arsc", "AndroidManifest.xml"] {
            let data = scan(&path, ReadJob::File(name.into()), Default::default()).unwrap();
            assert!(matches!(data, Data::File { note: Some(_), .. }), "{name}");
        }
        assert!(
            matches!(scan(&path,ReadJob::File("assets/help.txt".into()),Default::default()).unwrap(),Data::File{lines,..} if lines==["help"])
        );
    }
    #[test]
    fn bounded_read_beyond_64_mib() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("large.apk");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for method in [
            zip::CompressionMethod::Stored,
            zip::CompressionMethod::Deflated,
        ] {
            let opts = zip::write::SimpleFileOptions::default().compression_method(method);
            zip.start_file(format!("{method:?}"), opts).unwrap();
            let block = vec![0u8; detail::BLOCK];
            let count = if method == zip::CompressionMethod::Stored {
                MAX / detail::BLOCK + 1
            } else {
                2
            };
            for _ in 0..count {
                zip.write_all(&block).unwrap()
            }
            zip.write_all(b"tail").unwrap()
        }
        zip.finish().unwrap();
        for (name, part) in [("Stored", MAX / detail::BLOCK + 1), ("Deflated", 2)] {
            let data = scan(&path, ReadJob::Block(name.into(), part), Default::default()).unwrap();
            assert!(matches!(data,Data::Block{bytes,..} if bytes==b"tail"));
            assert!(
                scan(
                    &path,
                    ReadJob::Block(name.into(), part + 1),
                    Default::default()
                )
                .is_err()
            );
        }
    }
    #[test]
    fn file_preview_and_context_actions() {
        let mut app = App::new();
        for f in ["a", "b", "b", "c", "d"] {
            let _ = app.archive_event(Action::Preview(f.into()));
        }
        let s = &app.explorer.archive;
        assert_eq!(s.tabs, ["b", "d"]);
        assert!(s.pinned.contains("b"));
        let _ = app.archive_event(Action::Menu("b".into(), Some("@color/red".into())));
        assert!(
            app.archive_menu()
                .iter()
                .any(|(_, m)| matches!(m,Msg::Archive(Action::Refs(k)) if k=="color/red"))
        );
        let _ = app.archive_event(Action::Only("b".into(), true));
        assert_eq!(app.explorer.archive.tabs, ["b"]);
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
    fn compact_packages_virtual_navigation_and_recovery() {
        let mut s = State::default();
        for id in 0..100_000 {
            s.classes.insert(
                format!("\0Classes/classes.dex/com/example/app/C{id:05}.smali"),
                id,
            );
        }
        s.rebuild();
        s.expanded = s.branches.folders.clone();
        s.rebuild();
        assert_eq!(s.rows.len(), 100_003);
        assert_eq!(s.branches.label(&s.rows[2], ""), "com/example/app");
        assert_eq!(s.branches.ancestors(&s.rows[3]).count(), 3);
        let _ = s.navigate(Named::End);
        assert_eq!(s.cursor, Some(s.rows.len() - 1));
        let range = s.viewport.visible(s.rows.len(), tree_ui::HEIGHT);
        assert!(range.len() < 64 && range.end == s.rows.len());
        let _ = s.navigate(Named::ArrowLeft);
        assert_eq!(s.cursor, Some(2));
        let _ = s.navigate(Named::Home);
        assert_eq!(s.cursor, Some(0));
        s.tree_filter = "com.example.app.C98765".into();
        s.rebuild();
        assert_eq!(s.rows.len(), 1);
        s.tree_filter.clear();
        s.flat = true;
        let json = serde_json::to_string(&s.save()).unwrap();
        s.restore = Some(serde_json::from_str(&json).unwrap());
        s.expanded.clear();
        s.flat = false;
        let _ = s.listed(PathBuf::new());
        assert!(s.flat && s.rows.len() == 100_000);
        assert!(
            s.expanded
                .contains("\0Classes/classes.dex/com/example/app/")
        );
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
    async fn compact_obfuscated_classes_follow_selection() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("navigation.apk");
        let classes = (0..490)
            .map(|i| {
                let flag = match i % 10 {
                    1 => "abstract interface",
                    3 => "abstract",
                    5 => "enum",
                    _ => "",
                };
                let letter = char::from(b'a' + (i % 10) as u8);
                format!(
                    ".class public {flag} Lcom/example/z{}/{letter};\n.super Ljava/lang/Object;\n",
                    i / 10
                )
            })
            .collect::<Vec<_>>();
        let dex = pulse_dex::assemble(&classes).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("classes.dex", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&dex).unwrap();
        zip.finish().unwrap();
        let mut app = App::new();
        app.session = None;
        let _ = app.update(Msg::Dropped(path));
        let task = app.update(Msg::Page(Explore));
        finish(&mut app, task).await;
        let idx = app.explorer.index.as_ref().unwrap();
        let id = idx
            .classes
            .iter()
            .position(|c| c.name == "com.example.z8.c")
            .unwrap();
        assert!(idx.classes.iter().any(|c| c.is_interface));
        assert!(idx.classes.iter().any(|c| c.is_enum));
        assert!(idx.classes.iter().any(|c| c.is_abstract && !c.is_interface));
        let _ = app.archive_event(Action::TreeExpand(false));
        let task = app.archive_event(Action::OpenClass(id, false));
        finish(&mut app, task).await;
        let s = &app.explorer.archive;
        assert!(s.rows[s.cursor.unwrap()].ends_with("/z8/c.smali"));
        assert!(s.viewport.offset.y > 0.);
        let _ = app.archive_event(Action::TreeMode);
        assert_eq!(app.explorer.archive.rows.len(), 490);
        let _ = app.archive_event(Action::TreeFilter("com.example.z8.c".into()));
        assert_eq!(app.explorer.archive.rows.len(), 1);
        let _ = app.archive_event(Action::TreeFilter(String::new()));
        let _ = app.archive_event(Action::TreeMode);
        let s = &mut app.explorer.archive;
        // Render the same nested layout from the top for a deterministic preview.
        let _ = s.scroll_tree(0);
        let task = app.archive_event(Action::OpenClass(2, false));
        finish(&mut app, task).await;
        let _ = app.archive_event(Action::TreeScroll(0., 400.));
        if let Some(root) = std::env::var_os("PULSE_UI_PREVIEW") {
            use iced::{Pixels, Renderer, Size};
            use iced_runtime::{
                UserInterface,
                core::{
                    mouse::Cursor,
                    renderer::{Headless, Style},
                },
            };
            let mut renderer = Renderer::new(design::UI, Pixels(16.));
            let theme = design::theme(false);
            let mut ui = UserInterface::build(
                app.archive_tree(),
                Size::new(300., 490.),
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
            let pixels = renderer.screenshot(Size::new(300, 490), 1., theme.palette().background);
            ::image::save_buffer(
                PathBuf::from(root).join("classes.png"),
                &pixels,
                300,
                490,
                ::image::ColorType::Rgba8,
            )
            .unwrap();
        }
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
        assert!(app.explorer.archive.classes.values().any(|id| *id == 0));
        assert!(
            app.explorer
                .archive
                .rows
                .iter()
                .any(|p| p.ends_with("demo/A.smali"))
        );
        let _ = app.update(palette::open(palette::Mode::Quick));
        let _ = app.update(Msg::Palette(palette::Action::Query("layout/a".into())));
        let task = app.update(Msg::Palette(palette::Action::Accept));
        finish(&mut app, task).await;
        assert_eq!(app.explorer.archive.selected, "res/layout/a.xml");
        let t = app.browse(browser::Action::History(true));
        finish(&mut app, t).await;
        assert!(!app.explorer.archive.open);
        let t = app.browse(browser::Action::History(false));
        finish(&mut app, t).await;
        assert!(app.explorer.archive.open);
        let _ = app.archive_event(Action::Format);
        assert!(app.explorer.archive.xml.is_some());
        let _ = app.archive_event(Action::Format);
        for a in [Action::Show, Action::Query("needle".into()), Action::Search] {
            let task = app.update(msg(a));
            finish(&mut app, task).await;
        }
        let mut code_hits = vec![];
        assert!(
            !detail::code_references(
                std::path::Path::new(&app.apk),
                &["needle".into(), "const-string".into()],
                &mut code_hits,
                &Default::default()
            )
            .unwrap()
        );
        assert_eq!(code_hits.len(), 1);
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
        assert!(state.unified);
        assert_eq!(state.temporary.as_deref(), Some("res/layout/a.xml"));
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
            let info = detail::inspect(&mut zip, &by_name).unwrap();
            assert_eq!(info.variants.len(), r.values().count());
            assert_eq!(info.id, r.id().0);
            assert!(info.needles().contains(&by_id));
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
        if std::env::var_os("PULSE_TEST_REFS").is_some() {
            let key = lines
                .iter()
                .find_map(|line| actions::reference(line))
                .unwrap();
            let Data::Search(hits, partial) =
                scan(&path, ReadJob::Refs(key), Default::default()).unwrap()
            else {
                panic!()
            };
            assert!(hits.iter().any(|h| h.file == "AndroidManifest.xml"));
            eprintln!("reference hits {} partial {}", hits.len(), partial);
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
