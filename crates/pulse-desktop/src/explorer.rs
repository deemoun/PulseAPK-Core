use super::*;
mod appearance;
pub(crate) mod archive;
pub(crate) mod browser;
mod edit;
mod extra;
mod java;
mod layout;
pub(crate) mod lines;
mod recovery;
mod render;
pub(crate) mod review;
pub(crate) mod selection;
mod session;
mod strip;
pub(crate) mod studio;
mod syntax;
mod tools;
pub(crate) mod work;
use iced::widget::text_editor;
use iced::widget::{
    column, operation, row,
    scrollable::{AbsoluteOffset, Direction},
};
use pulse_platform::project::explore::Edits;
use pulse_platform::project::explore::Index;
use pulse_workflows::reports::scanner::Location;
use std::ops::Range;

const FILES: &str = "explore-files";
const STICKY_HEIGHT: f32 = 24.;
const PANE_PADDING: f32 = 12.;
pub(crate) fn skeleton<'a>() -> Element<'a, Msg> {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let alpha = 0.115
        + 0.05
            * (START
                .get_or_init(std::time::Instant::now)
                .elapsed()
                .as_secs_f32()
                * 4.)
                .sin();
    let mut bars = column![].spacing(10);
    for n in [5, 8, 6, 4, 7] {
        bars = bars.push(row![
            container(space().height(10))
                .width(iced::Length::FillPortion(n))
                .style(move |theme: &Theme| iced::widget::container::Style {
                    background: Some(theme.palette().text.scale_alpha(alpha).into()),
                    border: iced::border::rounded(4),
                    ..Default::default()
                }),
            space().width(iced::Length::FillPortion(10 - n))
        ]);
    }
    bars.width(Fill).into()
}
fn map_viewport(height: f32) -> f32 {
    (height - STICKY_HEIGHT - 2. * PANE_PADDING).max(0.)
}

const SOURCE: &str = "explore-source";
const CLASS_HEIGHT: f32 = 51.;
// Logical pixels. Virtual scrolling and source jumps use the same row height.
const LINE: f32 = if cfg!(windows) { 24. } else { 21. };
const CODE_SIZE: f32 = if cfg!(windows) { 16. } else { 13. };
const EDIT_SIZE: f32 = CODE_SIZE;
const GUTTER_SIZE: f32 = if cfg!(windows) { 14. } else { 12. };
const CELL_WIDTH: f32 = if cfg!(windows) { 10. } else { 9. };

#[derive(Debug)]
pub(super) struct Source {
    text: String,
    rows: Vec<Range<usize>>,
    width: f32,
    tokens: syntax::Tokens,
}
impl Source {
    fn new(text: String) -> Result<Self, String> {
        let mut rows = Vec::new();
        let mut width = 0;
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            if rows.len() >= 500_000 {
                return Err("Smali line count size limit".into());
            }
            let n = line.trim_end_matches(['\r', '\n']).len();
            rows.push(start..start + n);
            start += line.len();
            width = width.max(n);
        }
        Ok(Self {
            text,
            rows,
            width: width as f32 * CELL_WIDTH + 96.,
            tokens: Default::default(),
        })
    }
    fn line(&self, i: usize) -> &str {
        &self.text[self.rows[i].clone()]
    }
}
#[derive(Debug)]
pub(super) struct Snapshot {
    draft_error: Option<String>,
    draft: Option<Arc<recovery::Draft>>,
    index: Arc<Index>,
    edits: Arc<Edits>,
    library: extra::Library,
}
#[derive(Clone, Debug)]
pub(super) enum Event {
    Lines(lines::Command),
    Studio(studio::Action),
    Rendered(
        u64,
        u64,
        usize,
        pulse_dex::JavaStyle,
        Result<Arc<pulse_dex::JavaView>, String>,
    ),
    Appearance(appearance::Action),
    Selection(selection::Action),
    SwitchView,
    Tools(tools::Action),
    Layout(layout::Change),
    Browse(browser::Action),
    Extra(extra::Action),
    Work(work::Action),
    Review(review::Action),
    Reload,
    Indexed(u64, Result<Arc<Snapshot>, String>),
    Toggle,
    Save,
    Restore,
    Complete(Option<String>),
    Edit(text_editor::Action),
    Build(bool),
    Select(usize),
    Loaded(u64, usize, Result<Arc<Source>, String>),
    Filter(String),
    Find(String),
    Next(bool),
    Copy,
    Scroll(&'static str, AbsoluteOffset, f32),
}

#[derive(Clone, Copy)]
struct Glide {
    id: &'static str,
    from: f32,
    target: f32,
    started: std::time::Instant,
}
impl Glide {
    fn sample(self, t: f32) -> f32 {
        self.target + (self.from - self.target) * (1. - t.clamp(0., 1.)).powi(3)
    }
}
impl Explorer {
    fn wheel_area<'a>(
        &self,
        id: &'static str,
        content: f32,
        child: impl Into<Element<'a, Msg>>,
    ) -> Element<'a, Msg> {
        let child = child.into();
        if self.prefs.instant_wheel {
            return child;
        }
        iced::widget::stack![child, Element::new(strip::Strip::Wheel(id, content))]
            .height(Fill)
            .width(Fill)
            .into()
    }
    pub(crate) fn gliding(&self) -> bool {
        self.glide.is_some()
    }
    pub(crate) fn wheel(&mut self, id: &'static str, delta: f32, max: f32) {
        let y = self.scroll_position(id).offset.y;
        let dest = self.glide.filter(|g| g.id == id).map_or(y, |g| g.target);
        self.glide = Some(Glide {
            id,
            from: y,
            target: (dest - delta * 60.).clamp(0., max),
            started: std::time::Instant::now(),
        });
    }
    fn scroll_position(&mut self, id: &'static str) -> &mut Position {
        match id {
            browser::SIDE => &mut self.browser.side,
            browser::SECOND => &mut self.browser.second,
            FILES => &mut self.files,
            _ => &mut self.code,
        }
    }
    pub(crate) fn glide_frame(&mut self) -> Task<Msg> {
        let Some(g) = self.glide else {
            return Task::none();
        };
        let t = g.started.elapsed().as_secs_f32() / 0.135;
        if t >= 1. {
            self.glide = None;
        }
        let pos = self.scroll_position(g.id);
        pos.offset.y = g.sample(t);
        operation::scroll_to(g.id, pos.offset)
    }
    pub(crate) fn stop_glide(&mut self) {
        self.glide = None;
    }
    pub(crate) fn exit_fullscreen(&mut self) {
        self.work.full = false;
    }
    pub(crate) fn indexing(&self) -> bool {
        self.indexing
    }
}
#[derive(Default)]
struct Position {
    offset: AbsoluteOffset,
    height: f32,
}
impl Position {
    fn visible(&self, total: usize, h: f32) -> Range<usize> {
        self.window(total, h, self.height.max(1200.))
    }
    fn window(&self, total: usize, h: f32, viewport: f32) -> Range<usize> {
        // Iced clamps scroll requests at EOF. Shift the virtual window back
        // as well, even before the first viewport notification arrives.
        let window = (viewport / h).ceil() as usize + 10;
        let start = ((self.offset.y / h) as usize)
            .saturating_sub(4)
            .min(total.saturating_sub(window));
        start..(start + window).min(total)
    }
    fn target_y(&self, row: usize, total: usize, h: f32) -> f32 {
        let requested = row.saturating_sub(4) as f32 * h;
        requested.min((total as f32 * h - self.height).max(0.))
    }
}

#[derive(Default)]
pub(super) struct Explorer {
    pub(crate) archive: archive::State,
    suggestions: Vec<String>,
    dock: studio::Dock,
    glide: Option<Glide>,
    motion: Option<(std::time::Instant, f32)>,
    problems: bool,
    issue_page: usize,
    global: bool,
    options_open: bool,
    renderer: render::Renderer,
    prefs: appearance::Prefs,
    appearance: bool,
    selection: selection::State,
    options: selection::Options,
    markers: std::collections::BTreeMap<usize, u8>,
    browser: browser::Browser,
    work: work::Workspace,
    review: review::State,
    library: extra::Library,
    library_dirty: bool,
    panel: f32,
    no_map: bool,
    ratio: f32,
    occurrence: String,
    token_column: Option<(usize, usize)>,
    layout: layout::Layout,
    tools: tools::Tools,
    java: Option<tools::Java>,
    epoch: u64,
    resume: Option<session::Bookmark>,
    original: Option<Arc<Source>>,
    draft_version: Option<u64>,
    pending_draft: Option<Arc<recovery::Draft>>,
    editor: Option<text_editor::Content>,
    dirty: bool,
    confirm: bool,
    edits: Arc<Edits>,
    index: Option<Arc<Index>>,
    indexing: bool,
    index_progress: Arc<std::sync::Mutex<(usize, usize)>>,
    index_cancel: pulse_dex::CancellationToken,
    prefer_java: bool,
    java_style: pulse_dex::JavaStyle,
    scan_target: Option<(String, Option<String>)>,
    scan_line: Option<Location>,
    error: Option<String>,
    filter: String,
    filtered: Vec<usize>,
    files: Position,
    selected: Option<usize>,
    source: Option<Arc<Source>>,
    code: Position,
    find: String,
    matches: Vec<usize>,
    hit: usize,
}
pub(super) fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.into();
    }
    let tail = s.char_indices().rev().nth(n / 2 - 1).unwrap().0;
    format!(
        "{}…{}",
        &s[..s.char_indices().nth(n / 2 - 1).unwrap().0],
        &s[tail..]
    )
}
impl Explorer {
    pub(crate) fn resource_inputs(&self) -> Option<ResourceInputs> {
        Some((self.index.clone()?, self.edits.clone()))
    }
    pub fn has_changes(&self) -> bool {
        self.dirty || !self.edits.is_empty()
    }
    pub(crate) fn unsaved(&self) -> bool {
        self.dirty || self.pending_draft.is_some()
    }
    fn show_minimap(&self, second: bool, available: f32) -> bool {
        !second
            && !self.no_map
            && (self.prefs.keep_map
                || self.layout.rows.len() as f32 * self.height() > map_viewport(available))
    }
    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }
    pub fn reset(&mut self) {
        self.index_cancel.cancel();
        let zoom = self.browser.zoom;
        *self = Self {
            prefs: self.prefs,
            epoch: self.epoch.wrapping_add(1),
            ..Default::default()
        };
        self.browser.zoom = zoom;
    }
    fn filter(&mut self) {
        if let Some(index) = &self.index {
            let typed = self.filter.trim();
            let dex = typed.strip_prefix("dex:");
            let q = typed
                .strip_prefix('L')
                .and_then(|s| s.strip_suffix(';'))
                .unwrap_or(typed)
                .replace('/', ".")
                .to_lowercase();
            self.filtered = index
                .classes
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    match dex {
                        Some(name) => index.dex_names[c.dex] == name,
                        None => q.is_empty() || c.name.to_lowercase().contains(&q),
                    }
                    .then_some(i)
                })
                .collect();
            self.files.offset = AbsoluteOffset::default();
            self.filtered_tree();
            self.browser.side.offset = AbsoluteOffset::default();
        }
    }
    fn search(&mut self) {
        self.matches.clear();
        self.hit = 0;
        self.options.compile(&self.find);
        if let (Some(pattern), Some(code)) = (&self.options.pattern, self.visible_source()) {
            self.matches = if self.find.contains('\n') {
                pattern
                    .find_iter(&code.text)
                    .map(|m| {
                        code.rows
                            .partition_point(|r| r.start <= m.start())
                            .saturating_sub(1)
                    })
                    .collect()
            } else {
                (0..code.rows.len())
                    .filter(|i| pattern.is_match(code.line(*i)))
                    .collect()
            };
        }
    }
    fn jump(&mut self) -> Task<Msg> {
        if let Some(&n) = self.matches.get(self.hit) {
            return Task::batch([self.scroll_primary(n), self.sync_java(n)]);
        }
        Task::none()
    }
    fn scroll_primary(&mut self, n: usize) -> Task<Msg> {
        self.reveal(n);
        self.code.offset = AbsoluteOffset {
            x: 0.,
            y: self.code.target_y(
                self.layout.position(n),
                self.layout.rows.len(),
                self.height(),
            ),
        };
        operation::scroll_to(SOURCE, self.code.offset)
    }
}

impl App {
    pub(super) fn explore_scan(
        &mut self,
        dex: Option<String>,
        location: Option<Location>,
    ) -> Task<Msg> {
        let Some(info) = self.report.as_ref().and_then(|r| r.details.as_ref()) else {
            return Task::none();
        };
        let Some(digest) = info.apk_digest.clone() else {
            return Task::none();
        };
        if self.page != Reports
            || self.apk.is_empty()
            || dex.as_ref().is_some_and(|d| !info.dex.contains_key(d))
            || !self.save_editor()
        {
            return Task::none();
        }
        self.explorer.reset();
        self.explorer.scan_target = Some((digest, dex));
        self.explorer.scan_line = location;
        self.navigate(Explore)
    }

    pub(super) fn explore(&mut self) -> Task<Msg> {
        let e = &mut self.explorer;
        if self.apk.is_empty() || e.indexing {
            return Task::none();
        }
        if e.index.is_some() {
            return Task::batch([
                operation::scroll_to(FILES, e.files.offset),
                operation::scroll_to(SOURCE, e.code.offset),
                operation::scroll_to(browser::SECOND, e.browser.second.offset),
                operation::scroll_to(browser::SIDE, e.browser.side.offset),
            ]);
        }
        let path = PathBuf::from(&self.apk);
        let dir = self.session.clone();
        e.indexing = true;
        let progress = e.index_progress.clone();
        let cancel = e.index_cancel.clone();
        e.error = None;
        let epoch = e.epoch;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let index = Index::open_with_progress(&path, move |done, total| {
                        if done % 64 == 0 || done == total {
                            *progress.lock().unwrap() = (done, total)
                        }
                        !cancel.is_cancelled()
                    })
                    .map_err(|e| e.to_string())?;
                    let library = if let Some(dir) = &dir {
                        session::read(&extra::Library::path(dir, &index))
                            .map_err(|e| e.to_string())?
                    } else {
                        extra::Library::default()
                    };
                    let (draft, draft_error) = match dir
                        .as_ref()
                        .map(|dir| recovery::load(dir, &index))
                        .transpose()
                    {
                        Ok(draft) => (draft.flatten(), None),
                        Err(err) => (None, Some(err.to_string())),
                    };
                    let edits = if let Some(dir) = dir {
                        session::read(&edit::changes(&dir, &index)).map_err(|e| e.to_string())?
                    } else {
                        Edits::default()
                    };
                    Ok(Arc::new(Snapshot {
                        draft_error,
                        draft,
                        index: Arc::new(index),
                        edits: Arc::new(edits),
                        library,
                    }))
                })
                .await
                .map_err(|e| e.to_string())?
            },
            move |r| Msg::Explorer(Event::Indexed(epoch, r)),
        )
    }

    pub(super) fn explorer_event(&mut self, event: Event) -> Task<Msg> {
        let draft_error_label = self.tr("DraftReadError");
        if let Event::Selection(a) = event {
            return self.selection_event(a);
        }
        if self.context_open() && matches!(event, Event::Work(work::Action::Escape)) {
            return self.selection_event(selection::Action::Dismiss);
        }
        if !matches!(
            event,
            Event::Scroll(..) | Event::Browse(browser::Action::Control(_))
        ) {
            self.explorer.selection.menu = None
        }
        if matches!(
            event,
            Event::Find(_)
                | Event::Next(_)
                | Event::Toggle
                | Event::SwitchView
                | Event::Select(_)
                | Event::Loaded(..)
                | Event::Reload
                | Event::Restore
        ) {
            self.explorer.selection.clear()
        }
        if let Event::Review(a) = event {
            return self.review_event(a);
        }
        if let Event::Tools(a) = event {
            return self.tools_event(a);
        }
        if !matches!(
            event,
            Event::Loaded(..) | Event::Indexed(..) | Event::Select(_)
        ) && self.running.is_some()
        {
            return Task::none();
        }
        if matches!(
            event,
            Event::Select(_) | Event::Reload | Event::Save | Event::Toggle | Event::SwitchView
        ) && !self.save_editor()
        {
            return Task::none();
        }
        if matches!(
            event,
            Event::Toggle
                | Event::SwitchView
                | Event::Work(work::Action::Replace | work::Action::Go)
        ) {
            self.explorer.review.diff = None;
            self.explorer.review.loading = false;
        }
        if matches!(event, Event::Work(work::Action::Escape))
            && self.explorer.review.diff.take().is_some()
        {
            return Task::none();
        }
        if matches!(event, Event::Save) {
            self.toast = Some(crate::feedback::Toast::new("Saved"));
        }
        let language = self.lang();
        let e = &mut self.explorer;
        if !matches!(event, Event::Restore | Event::Scroll(..)) {
            e.confirm = false
        }
        match event {
            Event::Studio(a) => return e.studio(a),
            Event::Appearance(a) => return self.appearance_event(a),
            Event::Work(a) => return self.work_event(a),
            Event::Extra(a) => return self.extra_event(a),
            Event::Browse(a) => return self.browse(a),
            Event::Layout(change) if e.editor.is_none() => return e.layout_event(change),
            Event::Lines(cmd) => e.edit_lines(cmd),
            Event::Complete(chosen) => {
                e.complete(chosen);
                return operation::focus("smali-editor");
            }
            Event::Edit(action) => {
                e.suggestions.clear();
                e.editor_action(action)
            }
            Event::SwitchView if e.source.is_some() => {
                e.browser.split = false;
                return e.switch_view();
            }
            Event::Toggle if e.java.is_none() => {
                if let Some(content) = e.editor.take() {
                    e.work.reset_panel();
                    let n = content.cursor().position.line;
                    e.reveal(n);
                    e.code.offset.y =
                        e.code
                            .target_y(e.layout.position(n), e.layout.rows.len(), e.height());
                    return operation::scroll_to(SOURCE, e.code.offset);
                }
                e.browser.split = false;
                e.browser.other = None;
                e.edit(
                    e.matches.get(e.hit).copied().unwrap_or_else(|| {
                        e.layout.original((e.code.offset.y / e.height()) as usize)
                    }),
                );
            }
            Event::Restore => {
                if !e.confirm {
                    e.confirm = true
                } else if self.store_edit(true) {
                    self.explorer.review.invalidate(false);
                    self.explorer.forget_history();
                    self.explorer.editor = None;
                    self.explorer.confirm = false;
                }
            }
            Event::Build(sign) => return self.build_edits(sign),
            Event::Reload if self.page == Explore => {
                e.reset();
                return self.explore();
            }
            Event::Indexed(epoch, result) if epoch == e.epoch => {
                e.indexing = false;
                if e.index_cancel.is_cancelled() {
                    e.error = Some(i18n::label(language, "Cancelled").into());
                    return Task::none();
                }
                match result {
                    Err(err) => e.error = Some(err),
                    Ok(snapshot) => {
                        e.renderer = render::Renderer::default();
                        let index = snapshot.index.clone();
                        let edits = snapshot.edits.clone();
                        e.library = snapshot.library.clone();
                        if let Some((digest, dex)) = e.scan_target.take() {
                            if digest != index.digest
                                || dex.as_ref().is_some_and(|d| !index.dex_names.contains(d))
                            {
                                e.error = Some(i18n::label(language, "DexChanged").into());
                                return Task::none();
                            }
                            if let Some(loc) = &e.scan_line {
                                let Some(id) = index.decoded_class(&loc.path) else {
                                    e.error = Some(i18n::label(language, "LineChanged").into());
                                    return Task::none();
                                };
                                e.filter = index.classes[id].name.clone();
                                e.edits = edits;
                                e.index = Some(index);
                                e.filter();
                                let task = self.explorer_event(Event::Select(id));
                                return Task::batch([
                                    task,
                                    operation::scroll_to(FILES, self.explorer.files.offset),
                                ]);
                            }
                            let Some(dex) = dex else { return Task::none() };
                            e.filter = format!("dex:{dex}");
                            e.edits = edits;
                            e.index = Some(index);
                            e.filter();
                            return Task::batch([
                                operation::scroll_to(FILES, e.files.offset),
                                operation::scroll_to(browser::SIDE, e.browser.side.offset),
                            ]);
                        }
                        e.edits = edits;
                        if index.classes.is_empty()
                            && let Some(saved) =
                                e.resume.take().filter(|r| r.digest == index.digest)
                        {
                            e.index = Some(index);
                            return e.archive.resume(saved.archive, PathBuf::from(&self.apk));
                        }
                        e.resume = e.resume.take().filter(|r| {
                            r.digest == index.digest
                                && r.selected.is_some_and(|id| id < index.classes.len())
                        });
                        if let Some(reason) = &snapshot.draft_error {
                            self.status = format!("{} · {reason}", draft_error_label);
                        }
                        e.pending_draft = snapshot.draft.clone();
                        if let Some(draft) = &e.pending_draft {
                            let r = e.resume.get_or_insert_with(|| session::Bookmark {
                                digest: index.digest.clone(),
                                ..Default::default()
                            });
                            if r.selected != Some(draft.id) {
                                r.editing = None;
                                r.folded.clear();
                                r.find.clear();
                                r.filter.clear();
                            }
                            r.selected = Some(draft.id);
                            r.java = false;
                            r.split = false;
                        }
                        if let Some(r) = &e.resume {
                            e.work.tabs = r
                                .tabs
                                .iter()
                                .filter(|t| t.id < index.classes.len())
                                .cloned()
                                .collect();
                        }
                        let first = index
                            .classes
                            .iter()
                            .position(|c| c.name.ends_with(".MainActivity"))
                            .unwrap_or(0);
                        let first = if let Some(r) = &e.resume {
                            e.filter = r.filter.clone();
                            e.find = r.find.clone();
                            r.selected.unwrap_or(first)
                        } else {
                            first
                        };
                        e.index = Some(index);
                        e.filter();
                        if let Some((id, line)) = self.resources.location.take() {
                            return self.resource_smali(id, line);
                        }
                        if let Some(q) = self.resources.lookup.take() {
                            return self.resource_lookup(q);
                        }
                        if e.resume.is_some() || !e.filtered.is_empty() {
                            e.files.offset.y = first.saturating_sub(2) as f32 * CLASS_HEIGHT;
                            if let Some(r) = &e.resume {
                                e.files.offset.y = r.list;
                            }
                            let saved = e
                                .resume
                                .as_ref()
                                .map(|r| r.archive.clone())
                                .unwrap_or_default();
                            let archive = e.archive.resume(saved, PathBuf::from(&self.apk));
                            let task = self.explorer_event(Event::Select(first));
                            return Task::batch([
                                archive,
                                task,
                                operation::scroll_to(FILES, self.explorer.files.offset),
                            ]);
                        }
                    }
                }
            }
            Event::Select(id) => {
                let Some(index) = e.index.clone() else {
                    return Task::none();
                };
                if id >= index.classes.len() || (e.selected == Some(id) && e.error.is_none()) {
                    return Task::none();
                }
                if e.browser.pending.is_some_and(|p| p.id != id) {
                    e.browser.pending = None;
                }
                if e.tools.target.is_none() {
                    e.remember()
                }
                e.review.invalidate(false);
                e.token_column = None;
                e.suggestions.clear();
                e.occurrence.clear();
                e.renderer.pending = None;
                if e.dock.auto_hide {
                    e.dock.hidden = true
                }
                e.open_tab(id);
                let scroll = Task::batch([e.tab_scroll(id), e.reveal_class(id)]);
                e.browser.other = None;
                e.browser.outline.clear();
                e.browser.second.offset = AbsoluteOffset::default();
                if e.selected.is_some() {
                    e.scan_line = None;
                }
                e.error = None;
                e.resume = e.resume.take().filter(|r| r.selected == Some(id));
                e.editor = None;
                e.original = None;
                e.java = None;
                e.tools.target = e.tools.target.take().filter(|v| v.0 == id);
                if e.tools.target.is_none() {
                    e.tools.symbol.clear();
                    e.tools.choices.clear();
                }
                e.selected = Some(id);
                let warm = e.warmup(id);
                e.source = None;
                e.code.offset = AbsoluteOffset::default();
                e.matches.clear();
                let epoch = e.epoch;
                return Task::batch([
                    scroll,
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                warm(&index);
                                index
                                    .source(id)
                                    .map_err(|e| e.to_string())
                                    .and_then(Source::new)
                                    .map(Arc::new)
                            })
                            .await
                            .map_err(|e| e.to_string())?
                        },
                        move |r| Msg::Explorer(Event::Loaded(epoch, id, r)),
                    ),
                ]);
            }
            Event::Loaded(epoch, id, result) if epoch == e.epoch && e.selected == Some(id) => {
                match result {
                    Ok(code) => {
                        e.library.opened(id);
                        e.library_dirty = true;
                        e.original = Some(code.clone());
                        e.source = if let Some(text) = e.edits.get(&id) {
                            match Source::new(text.clone()) {
                                Ok(code) => Some(Arc::new(code)),
                                Err(err) => {
                                    e.error = Some(err);
                                    return Task::none();
                                }
                            }
                        } else {
                            Some(code)
                        };
                        e.refresh_markers();
                        if let Some(r) = &e.resume {
                            e.dock = r.dock;
                            e.prefs = r.prefs;
                            e.layout.formatted = r.formatted;
                            e.java_style = if r.conservative {
                                pulse_dex::JavaStyle::Conservative
                            } else {
                                pulse_dex::JavaStyle::Readable
                            };
                            e.layout.hide = r.hide;
                            e.panel = r.panel;
                            e.no_map = r.no_map;
                            e.ratio = r.ratio;
                            e.browser.zoom = r.zoom.clamp(-3, 12);
                            e.browser.split = r.split && !r.java && r.editing.is_none();
                        }
                        if e.resume.is_none()
                            && e.tools.target.is_none()
                            && e.browser.pending.is_none()
                            && e.scan_line.is_none()
                            && let Some(tab) = e.work.tabs.iter().find(|t| t.id == id)
                        {
                            e.prefer_java = tab.java;
                            e.browser.split = tab.split;
                        }
                        e.relayout(true);
                        e.rebuild_members();
                        e.rebuild_split();
                        if let Some(p) = e.browser.pending.take().filter(|p| p.id == id) {
                            return e.visit(p);
                        }
                        if e.tools.target.is_some() {
                            return e.land(id, i18n::label(language, "LineChanged"));
                        }
                        e.search();
                        if std::mem::take(&mut e.review.open_on_load) {
                            let resume = e.resume_tab(id).unwrap_or_else(Task::none);
                            return Task::batch([resume, self.review_event(review::Action::Diff)]);
                        }
                        if let Some(loc) = e.scan_line.take() {
                            if e.source.as_ref().is_some_and(|s| {
                                loc.line <= s.rows.len() && loc.matches_source(&s.text)
                            }) {
                                e.matches = vec![loc.line - 1];
                                return e.jump();
                            }
                            e.source = None;
                            e.error = Some(i18n::label(language, "LineChanged").into());
                            return Task::none();
                        }
                        if e.prefer_java || e.resume.as_ref().is_some_and(|r| r.java) {
                            let find = e.find.clone();
                            let _ = e.switch_view();
                            e.find = find;
                            e.search();
                        }
                        if e.resume.is_none()
                            && let Some(task) = e.resume_tab(id)
                        {
                            return task;
                        }
                        if let Some(r) = e.resume.take() {
                            if !r.folded.is_empty() && r.java == e.java.is_some() {
                                e.layout.folded = r
                                    .folded
                                    .into_iter()
                                    .filter(|i| e.layout.blocks.contains_key(i))
                                    .collect();
                                e.relayout(false);
                            }
                            e.hit = r.hit.min(e.matches.len().saturating_sub(1));
                            e.code.offset = AbsoluteOffset { x: r.x, y: r.y };
                            if let Some(line) = r.editing
                                && e.java.is_none()
                            {
                                e.edit(line);
                                e.position_editor(line, r.column)
                            }
                            if let Some(draft) = e.pending_draft.take()
                                && e.recover(draft.clone())
                            {
                                if !draft.fallback
                                    && let Some(line) = r.editing
                                {
                                    e.position_editor(line, r.column)
                                }
                                self.toast = Some(crate::feedback::Toast::new("RecoveredDraft"));
                            }
                            if self.page == Explore {
                                let first =
                                    e.layout.original((e.code.offset.y / e.height()) as usize);
                                return Task::batch([
                                    operation::scroll_to(SOURCE, e.code.offset),
                                    e.sync_java(first),
                                ]);
                            }
                        }
                        if self.page == Explore {
                            return if e.matches.is_empty() {
                                operation::scroll_to(SOURCE, e.code.offset)
                            } else {
                                e.jump()
                            };
                        }
                    }
                    Err(err) => {
                        e.browser.pending = None;
                        e.error = Some(err)
                    }
                }
            }
            Event::Scroll(id, offset, height) => {
                let pos = e.scroll_position(id);
                pos.offset = offset;
                pos.height = height;
            }
            Event::Filter(s) => {
                e.filter = s;
                e.filter();
                if e.archive.unified {
                    return self
                        .archive_event(archive::Action::TreeFilter(self.explorer.filter.clone()));
                }
                return Task::batch([
                    operation::scroll_to(FILES, e.files.offset),
                    operation::scroll_to(browser::SIDE, e.browser.side.offset),
                ]);
            }
            Event::Find(s) => {
                if e.find.is_empty() && !s.is_empty() {
                    e.remember()
                }
                e.find = s;
                e.search();
                return e.jump();
            }
            Event::Next(back) if !e.matches.is_empty() && e.editor.is_none() => {
                let size = e.matches.len();
                e.remember();
                e.hit = (e.hit + if back { size - 1 } else { 1 }) % size;
                return e.jump();
            }
            Event::Copy if let Some(editor) = &e.editor => {
                return crate::feedback::copy(editor.text());
            }
            Event::Copy if let Some(src) = e.visible_source() => {
                return crate::feedback::copy(src.text.clone());
            }
            _ => (),
        }
        Task::none()
    }

    pub(crate) fn rail_grip(&self) -> Element<'_, Msg> {
        if self.narrow_rail() {
            return space().width(0).into();
        }
        Element::new(strip::Strip::Rail(self.rail_width, self.lang() == 8))
    }
    pub(super) fn explorer_view(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let action = Msg::Explorer;
        if e.archive.open {
            return self.archive_view();
        }
        let error = || match &e.error {
            Some(err) => column![
                text(err).size(14).style(text::danger),
                self.diagnostic_button(err)
            ]
            .spacing(8),
            None => column![text(self.tr("Reading")).size(14), skeleton()].spacing(10),
        };
        let Some(index) = &e.index else {
            if self.apk.is_empty() {
                return text(self.tr("DropApk")).into();
            }
            let mut body = column![error(), self.archive_button()].spacing(12);
            if e.indexing {
                let (done, total) = *e.index_progress.lock().unwrap();
                body = body.push(
                    row![
                        text(format!("{done} / {total}")),
                        iced::widget::progress_bar(0.0..=total.max(1) as f32, done as f32).girth(8),
                        button(self.tr("Cancel")).on_press_maybe(
                            (!e.index_cancel.is_cancelled())
                                .then_some(action(Event::Tools(tools::Action::Cancel)))
                        )
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                );
            } else {
                body = body.push(button(self.tr("Rescan")).on_press(action(Event::Reload)));
            }
            return body.into();
        };
        if index.classes.is_empty() {
            return column![self.archive_button(), text(self.tr("NoDex"))].into();
        }
        let range = if !e.archive.unified
            && e.browser.tab == browser::Tab::Classes
            && e.tools.report.is_none()
        {
            e.files.visible(e.filtered.len(), CLASS_HEIGHT)
        } else {
            0..0
        };
        let mut files = column![space().height(range.start as f32 * CLASS_HEIGHT)].width(Fill);
        for i in range.clone() {
            let id = e.filtered[i];
            let class = &index.classes[id];
            let (pkg, name) = class
                .name
                .rsplit_once('.')
                .unwrap_or(("", class.name.as_str()));
            let label = format!("{}  ·  {}", index.dex_names[class.dex], pkg);
            let active = e.selected == Some(id);
            let entry = button(
                row![
                    design::icon(tree_ui::class_glyph(class))
                        .width(17)
                        .height(17),
                    column![
                        text(if e.edits.contains_key(&id) || active && e.dirty {
                            format!("● {}", short(name, 22))
                        } else {
                            short(name, 25)
                        })
                        .size(14)
                        .font(MEDIUM)
                        .wrapping(iced::widget::text::Wrapping::None),
                        text(short(&label, 37))
                            .size(11)
                            .style(design::muted)
                            .wrapping(iced::widget::text::Wrapping::None)
                    ]
                    .spacing(3)
                ]
                .spacing(7)
                .align_y(iced::Center),
            )
            .height(CLASS_HEIGHT)
            .width(Fill)
            .padding([6, 9])
            .style(move |t, status| {
                if active {
                    design::nav(t, status, true)
                } else {
                    button::text(t, status)
                }
            })
            .on_press(Msg::Archive(archive::Action::Class(id)));
            files = files.push(
                iced::widget::tooltip(
                    iced::widget::mouse_area(container(entry).clip(true))
                        .on_right_press(crate::palette::open(crate::palette::Mode::Class(id))),
                    container(text(&class.name).size(13))
                        .max_width(480)
                        .padding(8)
                        .style(design::panel),
                    iced::widget::tooltip::Position::Right,
                )
                .delay(Duration::from_millis(550)),
            );
        }
        files = files.push(space().height((e.filtered.len() - range.end) as f32 * CLASS_HEIGHT));
        let left = column![
            row![
                text(format!(
                    "{} / {}  •  {} DEX",
                    e.filtered.len(),
                    index.classes.len(),
                    index.dex_names.len()
                ))
                .size(13)
                .width(Fill),
                button("↻")
                    .style(button::text)
                    .on_press(action(Event::Reload))
            ]
            .align_y(iced::Center),
            self.clearable(self.tr("ClassFilter"), &e.filter)
                .id("classes-filter")
                .style(design::input)
                .padding(8)
                .on_input(|s| Msg::Explorer(Event::Filter(s)))
                .on_submit_maybe(e.filtered.first().map(|i| action(Event::Select(*i)))),
            e.wheel_area(
                FILES,
                e.filtered.len() as f32 * CLASS_HEIGHT,
                scrollable(files)
                    .id(FILES)
                    .height(Fill)
                    .on_scroll(|v| Msg::Explorer(Event::Scroll(
                        FILES,
                        v.absolute_offset(),
                        v.bounds().height
                    )))
            )
        ]
        .spacing(10)
        .width(e.side_width());
        let left = self.code_results().unwrap_or_else(|| {
            if e.archive.unified {
                self.archive_tree()
            } else if e.browser.tab == browser::Tab::Classes {
                left.into()
            } else {
                self.side_view()
            }
        });
        let mut right = column![].spacing(6).width(iced::Length::FillPortion(7));
        if let Some(n) = e.selected {
            let segment = |label: &'static str, java: bool| {
                let active = e.java.is_some() == java;
                button(
                    text(label)
                        .size(14)
                        .font(if active { MEDIUM } else { Font::DEFAULT })
                        .center()
                        .width(Fill),
                )
                .width(62)
                .padding([5, 4])
                .style(move |theme: &Theme, status| {
                    if active {
                        let mut style = button::primary(theme, button::Status::Active);
                        style.border = iced::Border::default().rounded(6);
                        style
                    } else {
                        button::text(theme, status)
                    }
                })
                .on_press_maybe(
                    (!active && e.source.is_some()).then_some(action(Event::SwitchView)),
                )
            };
            right = right.push(
                row![
                    self.breadcrumb(n),
                    design::tool(
                        design::OPTIONS,
                        self.tr("CodeOptions"),
                        Some(studio::msg(studio::Action::Options))
                    ),
                    container(row![segment("Smali", false), segment("Java", true)].spacing(2))
                        .padding(3)
                        .style(design::panel),
                    button(self.tr(if e.editor.is_some() {
                        "ViewSmali"
                    } else {
                        "EditSmali"
                    }))
                    .on_press_maybe(
                        (e.java.is_none() && e.source.is_some() && index.editable(n))
                            .then_some(action(Event::Toggle))
                    ),
                    design::tool(
                        design::DUP,
                        self.tr("Copy"),
                        e.source.is_some().then_some(action(Event::Copy))
                    )
                ]
                .align_y(iced::Center)
                .spacing(8),
            );
        }
        if let Some(id) = e.selected
            && e.source.is_some()
            && e.editor.is_none()
            && e.options_open
        {
            right = right.push(self.extra_bar(id));
        }
        let changed = e.selected.is_some_and(|id| e.edits.contains_key(&id));
        let idle = self.running.is_none();
        if e.source.is_some() {
            if e.options_open || e.renderer.pending.is_some() {
                right = right.push(self.appearance_bar());
            }
            if !e.tools.choices.is_empty() {
                right = right.push(self.candidates())
            }
        }
        if e.java.is_some() || e.browser.other.is_some() {
            right = right.push(self.java_bar());
        }
        if e.java.is_none() && (e.editor.is_some() || changed) {
            let mut tools = row![
                button(self.tr("Save"))
                    .on_press_maybe((idle && e.dirty).then_some(action(Event::Save)))
            ]
            .spacing(8)
            .align_y(iced::Center);
            if changed || e.dirty {
                tools = tools.push(
                    button(self.tr(if e.confirm {
                        "ConfirmRestore"
                    } else {
                        "RestoreSmali"
                    }))
                    .style(button::danger)
                    .on_press(action(Event::Restore)),
                );
            }
            if e.dirty {
                tools = tools.push(text(self.tr("UnsavedSmali")).style(text::danger).size(13))
            }
            right = right.push(tools.wrap());
        }
        if let Some(d) = &e.review.diff {
            right = right.push(d.view(self, e.review.page));
        } else if let Some(content) = &e.editor {
            let mut choices = row![
                button(text(format!("{}  Ctrl+Space", self.tr("SmaliComplete"))).size(12))
                    .style(design::secondary)
                    .on_press(action(Event::Complete(None)))
            ]
            .spacing(5);
            for choice in &e.suggestions {
                choices = choices.push(
                    button(text(short(choice, 36)).font(design::CODE).size(12))
                        .style(design::secondary)
                        .on_press(action(Event::Complete(Some(choice.clone())))),
                );
            }
            right = right.push(choices.wrap());
            right = right.push(
                e.zoom_area(
                    iced::widget::stack![
                        text_editor(content)
                            .id("smali-editor")
                            .style(move |theme, status| {
                                let mut s = text_editor::default(theme, status);
                                s.background = theme
                                    .extended_palette()
                                    .background
                                    .weak
                                    .color
                                    .scale_alpha(1. - f32::from(e.prefs.fade.min(70)) / 100.)
                                    .into();
                                s
                            })
                            .key_binding(work::binding)
                            .height(Fill)
                            .font(e.prefs.font())
                            .line_height(iced::advanced::text::LineHeight::Absolute(
                                e.height().into(),
                            ))
                            .highlight_with::<syntax::Editor>(
                                (
                                    self.settings.theme_mode == "light_mode",
                                    e.review.error_line(),
                                    e.prefs.mono,
                                ),
                                syntax::format,
                            )
                            .size(EDIT_SIZE + e.browser.zoom as f32)
                            .padding(12)
                            .on_action(|a| Msg::Explorer(Event::Edit(a))),
                        Element::new(strip::Strip::EditorMenu)
                    ]
                    .height(Fill)
                    .width(Fill)
                    .into(),
                ),
            );
        } else if let Some(code) = e.visible_source() {
            if e.options_open {
                right = right.push(self.layout_bar());
            }
            let hit = e.matches.get(e.hit);
            right = right.push(
                row![
                    self.clearable(self.tr("FindCode"), &e.find)
                        .id("source-filter")
                        .padding(8)
                        .style(design::input)
                        .on_input(|s| Msg::Explorer(Event::Find(s)))
                        .on_submit(action(Event::Next(false))),
                    self.find_option(
                        "Aa",
                        "CaseSensitive",
                        selection::OptionKey::Case,
                        e.options.case
                    ),
                    self.find_option(
                        "Ab|",
                        "WholeWord",
                        selection::OptionKey::Word,
                        e.options.word
                    ),
                    self.find_option(
                        ".*",
                        "RegexSearch",
                        selection::OptionKey::Regex,
                        e.options.regex
                    ),
                    text(if e.find.is_empty() {
                        hit.map(|n| format!("L{} / {}", n + 1, code.rows.len()))
                            .unwrap_or_else(|| format!("{} L", code.rows.len()))
                    } else {
                        format!(
                            "{}/{}",
                            if hit.is_some() { e.hit + 1 } else { 0 },
                            e.matches.len()
                        )
                    })
                    .size(13),
                    archive::tip(
                        button("↑")
                            .style(design::secondary)
                            .on_press_maybe(hit.map(|_| action(Event::Next(true)))),
                        self.tr("PreviousMatch")
                    ),
                    archive::tip(
                        button("↓")
                            .style(design::secondary)
                            .on_press_maybe(hit.map(|_| action(Event::Next(false)))),
                        self.tr("NextMatchKey")
                    )
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            if e.options.invalid {
                right = right.push(text(self.tr("BadRegex")).size(13));
            }
            let theme = design::selected(&self.settings.theme_mode);
            if let Some(other) = &e.browser.other {
                right = right.push(
                    iced::widget::responsive(move |size| {
                        let total = (size.width - 12.).max(1.);
                        let ratio = if e.ratio == 0. {
                            0.5
                        } else {
                            e.ratio.clamp(0.18, 0.82)
                        };
                        let min_width = 240_f32.min(total / 2.);
                        let w = (total * ratio).clamp(min_width, total - min_width);
                        row![
                            column![
                                text("Java").size(12),
                                e.pane(
                                    &other.src,
                                    true,
                                    &theme,
                                    self.tr("CopyMethod"),
                                    size.height
                                )
                            ]
                            .width(w)
                            .height(Fill),
                            Element::new(strip::Strip::Split(w, total)),
                            column![
                                text("Smali").size(12),
                                e.pane(code, false, &theme, self.tr("CopyMethod"), size.height)
                            ]
                            .width(Fill)
                            .height(Fill)
                        ]
                        .height(Fill)
                        .into()
                    })
                    .height(Fill)
                    .width(Fill),
                );
            } else {
                right = right.push(
                    iced::widget::responsive(move |size| {
                        e.pane(code, false, &theme, self.tr("CopyMethod"), size.height)
                    })
                    .width(Fill)
                    .height(Fill),
                )
            }
        } else if e.selected.is_none() {
            right = right.push(text(self.tr("DexChoose")));
        } else {
            right = right.push(error());
        }
        if e.source.is_some() {
            right = right.push(self.review_bar())
        }
        let can_build = idle && (e.has_changes() || self.resources.changed());
        let signer = if self.settings.custom_keystore.is_some() {
            self.tr("CustomKey")
        } else if self.settings.use_uber_signer {
            "Uber APK Signer"
        } else if self.settings.use_uber_debug_key {
            self.tr("UberDebugKey")
        } else {
            self.tr("NativeSigning")
        };
        if e.work.full {
            return column![self.work_bar(), right]
                .spacing(6)
                .height(Fill)
                .into();
        }
        column![
            self.browse_bar(),
            (e.global || e.working() || e.tools.message.is_some()).then(|| self.code_toolbar()),
            self.work_bar(),
            self.dock_panel(left, right.into()),
            row![
                column![
                    button(
                        text(format!(
                            "{} • {}  ›",
                            self.tr("EditedClasses"),
                            e.edits.len() + usize::from(e.dirty && !changed)
                        ))
                        .size(14)
                    )
                    .style(button::text)
                    .padding(1)
                    .on_press_maybe(can_build.then_some(palette::open(palette::Mode::Edited))),
                    text(if !self.settings.sign_apk {
                        String::new()
                    } else if let Some(k) = &self.settings.custom_keystore {
                        format!("{signer} • {}", short(&k.alias, 26))
                    } else {
                        signer.to_string()
                    })
                    .size(12)
                    .style(design::muted)
                ]
                .width(Fill),
                self.build_controls(can_build, action(Event::Build(self.settings.sign_apk)))
            ]
            .align_y(iced::Center)
            .spacing(8)
        ]
        .spacing(6)
        .height(Fill)
        .into()
    }
}

impl Explorer {
    fn pane<'a>(
        &'a self,
        code: &'a Source,
        second: bool,
        theme: &Theme,
        copy_hint: &'static str,
        available_height: f32,
    ) -> Element<'a, Msg> {
        let e = self;
        let height = e.height();
        let zoom = e.browser.zoom as f32;
        let (layout, pos, hit, id) = if second {
            let other = e.browser.other.as_ref().unwrap();
            (
                &other.layout,
                &e.browser.second,
                other.highlight.as_ref(),
                browser::SECOND,
            )
        } else {
            (&e.layout, &e.code, e.matches.get(e.hit), SOURCE)
        };

        let owner = format!(
            "L{};",
            e.tab_name(e.selected.unwrap_or_default()).replace('.', "/")
        );
        let method = hit.and_then(|n| {
            layout
                .methods
                .range(..=*n)
                .next_back()
                .filter(|(_, end)| *n <= **end)
                .map(|(&a, &b)| a..=b)
        });
        // Use current layout bounds even before Iced sends its next scroll notification.
        let range = pos.window(layout.rows.len(), height, available_height);
        let mut lines = column![space().height(range.start as f32 * height)]
            .width((code.width * (CODE_SIZE + zoom) / CODE_SIZE).max(350.) + 110.);
        for row_index in range.clone() {
            let (i, blank) = layout.rows[row_index];
            if blank {
                lines = lines.push(space().height(height));
                continue;
            }
            let folded = layout.folded.contains(&i);
            let selected = hit == Some(&i);
            let arrow: Element<'_, Msg> =
                if !second && layout.blocks.get(&i).is_some_and(|end| *end > i) {
                    button(if folded { "▸" } else { "▾" })
                        .padding(0)
                        .width(22)
                        .style(button::text)
                        .on_press(layout::msg(layout::Change::Fold(i)))
                        .into()
                } else {
                    space().width(22).into()
                };
            let token = syntax::line(
                code.line(i),
                code.tokens.get(i, code.line(i), second || e.java.is_some()),
                selected && !e.find.is_empty(),
                folded,
                theme,
                CODE_SIZE + zoom,
                syntax::Links {
                    prefs: e.prefs,
                    selection: e.selection.span(second, i, code.line(i).len()),
                    word: &e.occurrence,
                    pattern: e.options.pattern.as_ref(),
                },
            );
            let mut bar = container(token).width(Fill).height(height).center_y(height);
            if selected && !e.find.is_empty() {
                bar = bar.style(|_: &Theme| {
                    container::Style::default().background(iced::color!(0xffda76))
                });
            } else if e.find.is_empty()
                && (selected || (hit.is_none() && !second && i == e.active_row()))
            {
                bar = bar.style(|t: &Theme| {
                    container::Style::default().background(t.palette().primary.scale_alpha(0.16))
                });
            } else if e
                .browser
                .other
                .as_ref()
                .is_some_and(|o| o.linked(i, second))
            {
                bar = bar.style(|t: &Theme| {
                    container::Style::default().background(t.palette().primary.scale_alpha(0.25))
                });
            } else if method.as_ref().is_some_and(|r| r.contains(&i)) {
                bar = bar.style(|t: &Theme| {
                    container::Style::default().background(t.palette().primary.scale_alpha(0.10))
                });
            }
            let n = if second {
                e.browser
                    .other
                    .as_ref()
                    .and_then(|o| o.map.smali_line(i + 1))
                    .and_then(|n| n.checked_sub(1))
            } else {
                Some(e.smali_row(i))
            };
            let copy: Element<'_, Msg> = if layout.methods.contains_key(&i) {
                archive::tip(
                    button(design::icon(design::DUP).width(14).height(14))
                        .padding(1)
                        .width(20)
                        .style(button::text)
                        .on_press_maybe(if second { n } else { Some(i) }.map(|n| {
                            extra::msg(extra::Action::CopyAt(n, second || e.java.is_some()))
                        })),
                    copy_hint,
                )
            } else {
                space().width(20).into()
            };
            let mark = n.and_then(|n| e.markers.get(&n)).copied();
            let marker = container(space().width(3).height(height - 2.)).style(move |t: &Theme| {
                let palette = t.palette();
                let style = container::Style::default();
                match mark {
                    Some(1) => style.background(palette.success),
                    Some(2) => style.background(palette.danger),
                    Some(_) => style.background(palette.primary),
                    None => style,
                }
            });
            lines = lines.push(
                row![
                    if e.prefs.hide_numbers {
                        Element::from(space().width(0))
                    } else if second {
                        Element::from(
                            text((i + 1).to_string())
                                .size(GUTTER_SIZE + zoom)
                                .font(design::CODE)
                                .style(design::muted)
                                .width(55),
                        )
                    } else {
                        let id = e.selected.unwrap();
                        let n = e.smali_row(i);
                        let marked = e.library.marks.contains(&(id, n));
                        let number = text(format!("{}{}", if marked { "★ " } else { "" }, i + 1))
                            .size(GUTTER_SIZE + zoom)
                            .font(design::CODE)
                            .wrapping(iced::widget::text::Wrapping::None);
                        Element::from(
                            button(if marked {
                                number.color(theme.palette().primary)
                            } else {
                                number.style(design::muted)
                            })
                            .width(66)
                            .padding(0)
                            .style(button::text)
                            .on_press(extra::msg(extra::Action::Mark(id, n))),
                        )
                    },
                    marker,
                    arrow,
                    copy,
                    {
                        let content = iced::widget::stack![
                            bar,
                            Element::new(selection::Hit {
                                font: e.prefs.font(),
                                line: code.line(i),
                                row: i,
                                second,
                                size: CODE_SIZE + zoom,
                                dragging: e.selection.dragging,
                                offset: pos.offset
                            })
                        ]
                        .width(Fill)
                        .height(height);
                        let smali_line = if second {
                            e.browser
                                .other
                                .as_ref()
                                .and_then(|o| o.map.smali_line(i + 1))
                                .and_then(|n| n.checked_sub(1))
                        } else if let Some(map) = &e.java {
                            map.map.smali_line(i + 1).and_then(|n| n.checked_sub(1))
                        } else {
                            Some(i)
                        };
                        let signature = smali_line.and_then(|n| {
                            e.source
                                .as_ref()
                                .filter(|s| n < s.rows.len())
                                .and_then(|s| tools::line_symbol(&owner, s.line(n)))
                        });
                        if let Some(signature) = signature {
                            Element::new(
                                iced::widget::tooltip(
                                    content,
                                    container(
                                        text(short(&signature, 180)).size(13).font(design::CODE),
                                    )
                                    .max_width(540)
                                    .padding(8)
                                    .style(design::panel),
                                    iced::widget::tooltip::Position::FollowCursor,
                                )
                                .gap(14)
                                .delay(std::time::Duration::from_millis(550)),
                            )
                        } else {
                            Element::new(content)
                        }
                    }
                ]
                .height(height)
                .align_y(iced::Center)
                .width(Fill),
            );
        }
        lines = lines.push(space().height((layout.rows.len() - range.end) as f32 * height));
        let pane: Element<Msg> = (container(
            e.wheel_area(
                id,
                layout.rows.len() as f32 * height,
                scrollable(lines)
                    .direction(Direction::Both {
                        vertical: Default::default(),
                        horizontal: Default::default(),
                    })
                    .id(id)
                    .height(Fill)
                    .width(Fill)
                    .on_scroll(move |v| {
                        Msg::Explorer(Event::Scroll(id, v.absolute_offset(), v.bounds().height))
                    }),
            ),
        )
        .style(move |t: &Theme| {
            if e.prefs.fade == 0 {
                design::panel(t)
            } else {
                design::panel(t).background(
                    t.extended_palette()
                        .background
                        .weak
                        .color
                        .scale_alpha(1. - f32::from(e.prefs.fade.min(70)) / 100.),
                )
            }
        })
        .padding(PANE_PADDING))
        .into();
        let first = layout.original((pos.offset.y / height) as usize);
        let method = layout
            .methods
            .range(..=first)
            .next_back()
            .filter(|(_, end)| first <= **end);
        let class = e
            .tab_name(e.selected.unwrap_or_default())
            .rsplit('.')
            .next()
            .unwrap_or_default();
        let sticky = if let Some((&start, _)) = method {
            format!(
                "{}  ›  {}",
                class,
                code.line(start).trim().trim_start_matches(".method ")
            )
        } else {
            class.to_owned()
        };
        let pane = column![
            container(
                text(short(&sticky, 125))
                    .size(12)
                    .font(design::CODE)
                    .wrapping(iced::widget::text::Wrapping::None)
            )
            .style(design::toolbar)
            .width(Fill)
            .height(STICKY_HEIGHT)
            .clip(true)
            .padding([4, 9]),
            pane
        ]
        .height(Fill)
        .into();
        if e.show_minimap(second, available_height) {
            row![e.zoom_area(pane), Element::new(strip::Strip::Map(e))]
                .spacing(4)
                .height(Fill)
                .into()
        } else {
            e.zoom_area(pane)
        }
    }
}

impl App {
    pub(crate) fn resource_smali(&mut self, id: usize, line: usize) -> Task<Msg> {
        let nav = self.navigate(Explore);
        if self.explorer.index.is_none() {
            self.resources.lookup = None;
            self.resources.location = Some((id, line));
            return nav;
        }
        Task::batch([
            nav,
            self.open_location(id, line, String::new(), None, false),
        ])
    }
    pub(crate) fn resource_lookup(&mut self, q: String) -> Task<Msg> {
        let navigate = self.navigate(Explore);
        if self.explorer.index.is_none() {
            self.resources.lookup = Some(q);
            return navigate;
        }
        self.explorer.global = true;
        let _ = self.tools_event(tools::Action::Scope(pulse_dex::Scope::Line));
        let _ = self.tools_event(tools::Action::Query(q));
        Task::batch([navigate, self.tools_event(tools::Action::Search)])
    }
}
pub(crate) type ResourceInputs = (Arc<Index>, Arc<Edits>);
pub(crate) fn saved_resource_inputs(
    source: &std::path::Path,
    dir: &std::path::Path,
    digest: &str,
) -> Result<Option<ResourceInputs>, String> {
    let path = dir.join("smali").join(format!("{digest}.json"));
    if !path.is_file() {
        return Ok(None);
    }
    let edits: Edits = session::read(&path).map_err(|e| e.to_string())?;
    if edits.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        Arc::new(Index::open(source).map_err(|e| e.to_string())?),
        Arc::new(edits),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;
    #[test]
    fn wheel_accumulates_clamps_and_stops_on_navigation() {
        let mut app = App::new();
        let e = &mut app.explorer;
        e.wheel(FILES, -1., 90.);
        e.wheel(FILES, -1., 90.);
        let g = e.glide.unwrap();
        assert_eq!(g.sample(0.), 0.);
        assert!(g.sample(0.5) > 45.);
        assert_eq!(g.sample(1.5), 90.);
        e.wheel(FILES, 4., 90.);
        assert_eq!(e.glide.unwrap().target, 0.);
        let _ = app.update(Msg::Page(Page::Explore));
        assert!(!app.explorer.gliding());
    }
    #[test]
    fn automatic_minimap_and_unsaved_title() {
        let mut app = App::new();
        assert!(!app.explorer.show_minimap(false, 600.));
        app.explorer.layout.rows = (0..200).map(|i| (i, false)).collect();
        assert!(app.explorer.show_minimap(false, 600.));
        assert!(!app.explorer.show_minimap(true, 600.));
        app.explorer.no_map = true;
        assert!(!app.explorer.show_minimap(false, 600.));
        let title = app.window_title();
        app.explorer.dirty = true;
        assert_ne!(title, app.window_title());
    }
    #[test]
    fn minimap_jump_keeps_the_entire_last_screen_rendered() {
        let mut app = App::new();
        for total in [3, 76, 10000] {
            app.explorer.source = Some(Arc::new(Source::new("return;\n".repeat(total)).unwrap()));
            app.explorer.layout.rows = (0..total).map(|i| (i, false)).collect();
            for viewport in [535., 1540.] {
                for ratio in [0.93, 1., 0., 0.5, 1.] {
                    let _ = app.extra_event(extra::Action::Map(ratio, viewport));
                    let e = &app.explorer;
                    let h = e.height();
                    let max_y = (total as f32 * h - viewport).max(0.);
                    let y = e.code.offset.y;
                    assert!(y <= max_y);
                    let range = e.code.window(total, h, viewport);
                    assert!(range.len() <= (viewport / h).ceil() as usize + 10);
                    assert!(range.start as f32 * h <= y);
                    assert!(range.end == total || range.end as f32 * h >= y + viewport);
                    assert!(range.contains(&e.matches[0]));
                    if ratio == 1. {
                        assert_eq!(y, max_y);
                    }
                }
            }
        }
        let mut pending = Position::default();
        pending.offset.y = 66. * 21.;
        // A stale requested offset must still cover the viewport Iced actually displays.
        let rendered = pending.visible(76, 21.);
        let first_on_screen = ((76. * 21. - 535.) / 21_f32).floor() as usize;
        assert!(rendered.start <= first_on_screen);
        assert_eq!(rendered.end, 76);
    }

    pub(super) async fn finish(app: &mut App, task: Task<Msg>) {
        let mut queue = vec![task];
        while let Some(task) = queue.pop() {
            if let Some(mut events) = iced_runtime::task::into_stream(task) {
                while let Some(action) = events.next().await {
                    if let iced_runtime::Action::Output(msg) = action {
                        queue.push(app.update(msg));
                    }
                }
            }
        }
    }
    #[tokio::test]
    async fn build_decode_and_analyse_share_the_selected_folder() {
        use std::fs;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let source = root.join("Demo");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("AndroidManifest.xml"),r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.pulse.demo" android:versionCode="1"><application/></manifest>"#).unwrap();
        let mut app = App::new();
        app.session = Some(root.join("session"));
        app.settings = pulse_core::Settings {
            sign_apk: false,
            decode_sources: false,
            extract_to_apk_folder: false,
            use_apktool: false,
            ..Default::default()
        };
        let _ = app.update(Msg::Edit(Field::OpenFolder, source.display().to_string()));
        assert_eq!(app.page, Tool(Job::Build));
        assert_eq!(app.name, "Demo.apk");
        let _ = app.update(Msg::Edit(Field::Output, root.display().to_string()));
        let task = app.update(Msg::Start(Job::Build));
        finish(&mut app, task).await;
        let apk = root.join("Demo.apk");
        assert_eq!(PathBuf::from(&app.unsigned), apk, "{}", app.status);
        let task = app.update(Msg::Dropped(apk));
        finish(&mut app, task).await;
        let _ = app.update(Msg::Page(Tool(Job::Decode)));
        let _ = app.update(Msg::Edit(Field::Output, root.display().to_string()));
        let task = app.update(Msg::Start(Job::Decode));
        finish(&mut app, task).await;
        assert_eq!(
            PathBuf::from(&app.project),
            root.join("Demo (2)"),
            "{}",
            app.status
        );
        assert_eq!(app.name, "Demo (2).apk");
        let _ = app.update(Msg::Page(Reports));
        let task = app.update(Msg::Project);
        finish(&mut app, task).await;
        assert!(app.running.is_none());
        assert!(
            app.report.as_ref().is_some_and(|r| r.details.is_some()),
            "{}",
            app.status
        );
        let _ = app.update(Msg::Edit(Field::Project, source.display().to_string()));
        assert!(app.report.is_none());
    }

    #[tokio::test]
    #[ignore = "runs via scripts/test-rust-package.py with the packaged helper and generated APK"]
    async fn packaged_editor_roundtrip() {
        let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let tmp = tempfile::tempdir().unwrap();
        let session = tmp.path().join("session");
        let mut app = App::new();
        app.session = Some(session.clone());
        let _ = app.update(Msg::Dropped(apk.clone()));
        let task = app.update(Msg::Page(Explore));
        finish(&mut app, task).await;
        let _ = app.explorer_event(Event::Toggle);
        let original = app.explorer.source.as_ref().unwrap().text.clone();
        let changed = original.replace(".class public ", ".class public final ");
        assert_ne!(changed, original);
        let _ = app.explorer_event(Event::Edit(text_editor::Action::SelectAll));
        let _ = app.explorer_event(Event::Edit(text_editor::Action::Edit(
            text_editor::Edit::Paste(Arc::new(changed.clone())),
        )));
        assert!(app.explorer.dirty);
        let _ = app.update(Msg::Shortcut(navigation::Action::SaveEdit));
        assert!(!app.explorer.dirty);
        app.checkpoint().unwrap();
        drop(app);

        let mut app = App::new();
        let task = app.restore(session);
        finish(&mut app, task).await;
        assert_eq!(app.page, Explore);
        assert_eq!(
            app.explorer.editor.as_ref().unwrap().text().trim_end(),
            changed.trim_end()
        );
        let (tx, _rx) = mpsc::channel(64);
        let (_stop, cancel) = oneshot::channel();
        let result = edit::assemble(
            app.explorer.index.clone().unwrap(),
            app.explorer.edits.clone(),
            apk,
            Settings {
                sign_apk: false,
                ..Default::default()
            },
            tmp.path().into(),
            "edited.apk".into(),
            tx,
            cancel,
        )
        .await
        .unwrap();
        let _ = app.explorer_event(Event::Restore);
        assert_eq!(app.explorer.edits.len(), 1);
        let _ = app.explorer_event(Event::Restore);
        assert!(app.explorer.edits.is_empty());
        assert_eq!(app.explorer.source.as_ref().unwrap().text, original);

        let mut rebuilt = App::new();
        rebuilt.session = Some(tmp.path().join("fresh"));
        let _ = rebuilt.update(Msg::Dropped(result.unsigned));
        let task = rebuilt.update(Msg::Page(Explore));
        finish(&mut rebuilt, task).await;
        assert_eq!(
            rebuilt.explorer.source.as_ref().unwrap().text.trim_end(),
            changed.trim_end()
        );
    }

    #[tokio::test]
    #[ignore = "requires a multi-DEX PULSE_TEST_APK"]
    async fn scan_to_explorer() {
        let mut app = App::new();
        app.session = None;
        app.apk = std::env::var("PULSE_TEST_APK").unwrap();
        app.page = Reports;
        app.exclude = false;
        let task = app.update(Msg::ScanApk);
        finish(&mut app, task).await;
        assert!(app.report.is_some(), "{}", app.status);
        let loc = app
            .report
            .as_ref()
            .unwrap()
            .details
            .as_ref()
            .unwrap()
            .signals
            .iter()
            .flat_map(|s| s.locations.iter())
            .next()
            .unwrap()
            .clone();
        let task = app.update(Msg::ExploreLine(loc.clone()));
        finish(&mut app, task).await;
        assert_eq!(app.page, Explore);
        assert_eq!(
            app.explorer.matches,
            vec![loc.line - 1],
            "{:?}",
            app.explorer.error
        );
        assert!(loc.matches_source(&app.explorer.source.as_ref().unwrap().text));
        let _ = app.update(Msg::Page(Reports));
        let task = app.update(Msg::ExploreDex("classes2.dex".into()));
        finish(&mut app, task).await;
        assert_eq!(app.page, Explore);
        let e = &app.explorer;
        let index = e.index.as_ref().unwrap();
        assert!(!e.filtered.is_empty());
        assert!(
            e.filtered
                .iter()
                .all(|i| index.dex_names[index.classes[*i].dex] == "classes2.dex")
        );
        assert!(e.selected.is_none());
        let _ = app.update(Msg::Page(Reports));
        let report = Arc::get_mut(app.report.as_mut().unwrap()).unwrap();
        report.details.as_mut().unwrap().apk_digest = Some("stale".into());
        let task = app.update(Msg::ExploreDex("classes.dex".into()));
        finish(&mut app, task).await;
        assert!(app.explorer.index.is_none() && app.explorer.error.is_some());
    }
    #[tokio::test]
    #[ignore = "requires PulseDebugFixture and an empty output folder"]
    async fn edit_restart_build() {
        let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let out = PathBuf::from(std::env::var_os("PULSE_EDIT_OUT").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.session = Some(dir.path().to_owned());
        let _ = app.update(Msg::Dropped(apk.clone()));
        let task = app.update(Msg::Page(Explore));
        finish(&mut app, task).await;
        let _ = app.explorer_event(Event::Filter("MainActivity".into()));
        let _ = app.explorer_event(Event::Find("fixture".into()));
        let _ = app.explorer_event(Event::Toggle);
        let _ = app.view();
        let original = &app.explorer.source.as_ref().unwrap().text;
        // Exercise a real instruction as well as the UI string. The fixture starts
        // at zero and calls checkpoint on launch and after each tap.
        let instruction = "add-int/lit8 v0, p1, 1";
        assert_eq!(original.matches(instruction).count(), 1);
        assert!(original.contains("Pulse debug fixture"));
        let updated = original
            .replace("Pulse debug fixture", "Pulse editor test")
            .replace(instruction, "add-int/lit8 v0, p1, 3");
        assert_ne!(original, &updated);
        let _ = app.explorer_event(Event::Edit(text_editor::Action::SelectAll));
        let _ = app.explorer_event(Event::Edit(text_editor::Action::Edit(
            text_editor::Edit::Paste(Arc::new(updated.clone())),
        )));
        assert!(app.explorer.dirty);
        let _ = app.update(Msg::Shortcut(navigation::Action::SaveEdit));
        assert!(!app.explorer.dirty);
        let _ = app.update(Msg::Close);
        drop(app);
        let mut app = App::new();
        let task = app.restore(dir.path().to_owned());
        finish(&mut app, task).await;
        assert_eq!(app.page, Explore);
        assert_eq!(app.explorer.filter, "MainActivity");
        assert_eq!(app.explorer.find, "fixture");
        assert_eq!(
            app.explorer.editor.as_ref().unwrap().text().trim_end(),
            updated.trim_end()
        );
        let index = app.explorer.index.clone().unwrap();
        let edits = app.explorer.edits.clone();
        let (tx, _rx) = mpsc::channel(64);
        let (_stop, cancel) = oneshot::channel();
        app.settings = Settings::default();
        // Optional disposable test stores generated with keytool, never user credentials.
        if let Some(path) = std::env::var_os("PULSE_FIXTURE_STORE") {
            let path = PathBuf::from(path);
            let _ = app.update(Msg::Signing(Signing::Custom));
            let _ = app.update(Msg::Edit(Field::Keystore, path.display().to_string()));
            let _ = app.update(Msg::Alias("pulse-test".into()));
            let _ = app.update(Msg::StorePassword("wrong".to_string().into()));
            let check = |app: &App| {
                pulse_platform::signing::check_keystore(
                    app.settings.custom_keystore.as_ref().unwrap(),
                )
            };
            assert!(check(&app).is_err());
            let _ = app.update(Msg::StorePassword("fixture-only".to_string().into()));
            if path.ends_with("JKS.store") {
                assert!(check(&app).is_err());
                let _ = app.update(Msg::KeyPassword("distinct-fixture".to_string().into()));
            }
            assert_eq!(check(&app).unwrap().len(), 64);
        }
        let built = edit::assemble(
            index.clone(),
            edits.clone(),
            apk.clone(),
            app.settings.clone(),
            out.clone(),
            "edited.apk".into(),
            tx,
            cancel,
        )
        .await
        .unwrap();
        let signed = built.signed.unwrap().unwrap();
        assert!(built.unsigned.is_file());
        if app.settings.custom_keystore.is_some() {
            let (tx, _rx) = mpsc::channel(64);
            let (_stop, cancel) = oneshot::channel();
            let upgrade = pulse_workflows::patch::patch(
                app.settings.clone(),
                signed.clone(),
                out,
                "upgrade.apk".into(),
                tx,
                cancel,
            )
            .await
            .unwrap();
            assert!(upgrade.signed.unwrap().unwrap().is_file());
        }
        let result = Index::open(&signed).unwrap();
        let selected = app.explorer.selected.unwrap();
        assert!(
            result
                .source(selected)
                .unwrap()
                .contains("Pulse editor test")
        );
        assert!(
            index
                .source(selected)
                .unwrap()
                .contains("Pulse debug fixture")
        );
        assert!(
            index
                .prepare(&signed, &dir.path().join("wrong"), &edits)
                .unwrap_err()
                .to_string()
                .contains("changed")
        );
        let _ = app.explorer_event(Event::Restore);
        assert_eq!(app.explorer.edits.len(), 1);
        let _ = app.explorer_event(Event::Restore);
        assert!(app.explorer.edits.is_empty());
        assert!(
            app.explorer
                .source
                .as_ref()
                .unwrap()
                .text
                .contains("Pulse debug fixture")
        );
    }

    #[tokio::test]
    async fn patch_rechecks_selection_and_ignores_old_results() {
        let mut app = App::new();
        app.settings.fixture_scripts = true;
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("PulseDebugFixture-arm64.apk");
        std::fs::write(&fake, b"unrelated").unwrap();
        let other = std::env::var_os("PULSE_OTHER_APK")
            .map(PathBuf::from)
            .unwrap_or(fake);
        assert!(other.is_file());
        let _ = app.update(Msg::Page(Tool(Job::Patch)));
        let previous = app.script_check;
        let _ = app.update(Msg::ScriptSupport(previous, true));
        let _ = app.update(Msg::PatchMode(PatchMode::Hello));
        assert_eq!(app.patch.mode, PatchMode::Hello);
        let task = app.update(Msg::Dropped(other));
        assert_eq!(app.patch.mode, PatchMode::Version);
        finish(&mut app, task).await;
        let _ = app.update(Msg::ScriptSupport(previous, true));
        let _ = app.update(Msg::PatchMode(PatchMode::Hello));
        assert_eq!(app.script_support, Some(false));
        assert_eq!(app.patch.mode, PatchMode::Version);
        let _ = app.view();
    }

    #[tokio::test]
    #[ignore = "requires a trusted Gradle project configured with pulseDebugAssets"]
    async fn source_gui_debug_build() {
        use crate::source_debug::Event as Source;
        let mut app = App::new();
        app.settings = Settings {
            is_device_tools_enabled: true,
            ..Settings::default()
        };
        let _ = app.update(Msg::Page(Tool(Job::Patch)));
        let root = PathBuf::from(std::env::var_os("PULSE_SOURCE_TEST").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("custom.js");
        std::fs::write(&script, "console.log('Desktop QA');").unwrap();
        for event in [
            Source::Switch(true),
            Source::Root(root),
            Source::Setup(true),
            Source::Script(Some(script)),
        ] {
            let _ = app.update(Msg::Source(event));
        }
        assert!(app.run_action().is_none());
        let _ = app.view();
        let task = app.update(Msg::Source(Source::Build));
        finish(&mut app, task).await;
        assert!(
            app.source.output.is_some(),
            "{} {}",
            app.status,
            app.console
        );
        let task = app.update(Msg::Source(Source::Use));
        finish(&mut app, task).await;
        assert_eq!(app.page, Tool(Job::Devices));
        assert!(app.can_log_source());
        app.device.package.clear();
        assert!(!app.can_log_source());
    }

    #[tokio::test]
    #[ignore = "requires PULSE_PATCH_INPUTS and PULSE_PATCH_TEST_OUT"]
    async fn native_patch_profiles() {
        let mut app = App::new();
        app.settings = Settings {
            sign_apk: true,
            ..Settings::default()
        };
        let out = PathBuf::from(std::env::var_os("PULSE_PATCH_TEST_OUT").unwrap());
        let inputs = PathBuf::from(std::env::var_os("PULSE_PATCH_INPUTS").unwrap());
        let _ = app.update(Msg::Page(Tool(Job::Patch)));
        for (index, filename) in [
            "net.gsantner.markor_164.apk",
            "org.fossify.math_10.apk",
            "rkr.simplekeyboard.inputmethod_150.apk",
        ]
        .iter()
        .enumerate()
        {
            let task = app.update(Msg::Dropped(inputs.join(filename)));
            finish(&mut app, task).await;
            assert_eq!(app.script_support, Some(false));
            assert!(app.patch.label.is_empty());
            for msg in [
                Msg::Edit(Field::Output, out.display().to_string()),
                Msg::PatchName(format!("qa-{index}")),
                Msg::PatchCode("901".into()),
                Msg::PatchVersion("9.0.1".into()),
                Msg::PatchLabel("Pulse QA & Test".into()),
            ] {
                let _ = app.update(msg);
            }
            let _ = app.view();
            let task = app.update(Msg::Start(Job::Patch));
            finish(&mut app, task).await;
            assert!(
                out.join(format!("qa-{index}_signed.apk")).is_file(),
                "{} {}",
                app.status,
                app.console
            );
        }
    }

    #[tokio::test]
    #[ignore = "requires the original PulseDebugFixture, release helper and empty output folder"]
    async fn fixture_script_patch() {
        let mut app = App::new();
        app.settings = Settings::default();
        let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let out = PathBuf::from(std::env::var_os("PULSE_PATCH_OUT").unwrap());
        let _ = app.update(Msg::Dropped(apk));
        let task = app.update(Msg::Page(Tool(Job::Patch)));
        finish(&mut app, task).await;
        assert_eq!(app.script_support, Some(true));
        let _ = app.update(Msg::PatchMode(PatchMode::Hello));
        assert_eq!(app.patch.mode, PatchMode::Version);
        let _ = app.update(Msg::FixtureScripts(true));
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/tools/PulseDebugFixture/scripts/step-counter.js");
        for (name, mode) in [
            ("hello", PatchMode::Hello),
            ("custom", PatchMode::File(file)),
            ("normal", PatchMode::Version),
        ] {
            let _ = app.update(Msg::PatchMode(mode));
            let _ = app.update(Msg::Edit(Field::Output, out.display().to_string()));
            let _ = app.update(Msg::PatchName(format!("{name}.apk")));
            let _ = app.view();
            let task = app.update(Msg::Start(Job::Patch));
            finish(&mut app, task).await;
            assert!(
                out.join(format!("{name}_signed.apk")).is_file(),
                "{}",
                app.status
            );
        }
    }
    #[test]
    fn search_lines_wrap_and_reset() {
        let mut app = App::new();
        let code = Source::new("í\r\n.method\n  return-void\n.end method\n".into()).unwrap();
        assert_eq!(code.line(0), "í");
        app.explorer.source = Some(Arc::new(code));
        let _ = app.explorer_event(Event::Find("METHOD".into()));
        assert_eq!(app.explorer.matches, [1, 3]);
        let _ = app.explorer_event(Event::Next(true));
        assert_eq!(app.explorer.hit, 1);
        let _ = app.explorer_event(Event::Next(false));
        assert_eq!(app.explorer.hit, 0);
        app.explorer.reset();
        assert!(app.explorer.source.is_none());
    }
    #[tokio::test]
    #[ignore = "requires Markor and the release helper"]
    async fn real() {
        let mut app = App::new();
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let _ = app.update(Msg::Dropped(path));
        let task = app.update(Msg::Page(Explore));
        let _ = app.update(Msg::Page(About));
        finish(&mut app, task).await;
        assert_eq!(app.page, About);
        let _ = app.update(Msg::Page(Explore));
        let index = app.explorer.index.clone().unwrap();
        assert_eq!(index.dex_names.len(), 2);
        assert!(
            app.explorer
                .source
                .as_ref()
                .unwrap()
                .text
                .contains("MainActivity;")
        );
        let _ = app.explorer_event(Event::Filter("net/gsantner/markor".into()));
        let _ = app.explorer_event(Event::Find("onCreate".into()));
        assert!(!app.explorer.matches.is_empty());
        let selected = app.explorer.selected;
        let pos = app.explorer.code.offset.y;
        assert!(pos > 0.);
        for (page, _, _) in navigation::PAGES {
            let _ = app.update(Msg::Page(page));
            let _ = app.view();
        }
        let _ = app.update(Msg::Page(Explore));
        assert_eq!(app.explorer.selected, selected);
        assert_eq!(app.explorer.code.offset.y, pos);
        assert_eq!(app.explorer.filter, "net/gsantner/markor");
        assert_eq!(app.explorer.find, "onCreate");
        let other = index.classes.iter().position(|c| c.dex == 1).unwrap();
        let task = app.explorer_event(Event::Select(other));
        finish(&mut app, task).await;
        assert!(
            app.explorer
                .source
                .as_ref()
                .unwrap()
                .text
                .contains(".class")
        );
        let old = app.explorer_event(Event::Select(selected.unwrap()));
        let _ = app.update(Msg::Dropped("changed.apk".into()));
        finish(&mut app, old).await;
        assert!(app.explorer.source.is_none() && app.explorer.index.is_none());
    }
}
