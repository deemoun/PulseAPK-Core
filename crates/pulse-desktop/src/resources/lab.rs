use super::*;
use iced::widget::{column, mouse_area};
use inspect::Mode;
use std::collections::{BTreeMap, VecDeque};
type Handle = iced::widget::image::Handle;
#[derive(Default)]
pub(super) struct Lab {
    pub cache: inspect::Cache,
    usage: usize,
    pub thumb_stop: Control,
    pub loading: Option<String>,
    previews: VecDeque<(String, Arc<Output>, usize)>,
    pub full: bool,
    pub details: bool,
    pub resizing: bool,
    pub drag: Option<String>,
    pub line: Option<usize>,
    pub zoom: u16,
    pub preview: bool,
    pub matrix: bool,
    pub hidden: bool,
    pub narrow_tree: bool,
    pub popup: Option<super::chrome::Popup>,
    pub hex: bool,
    pub links_open: bool,
    pub source_requested: bool,
    pub reports: BTreeMap<usize, (Arc<Output>, usize)>,
    pub translations: bool,
    term: String,
    replacement: String,
    locales: BTreeSet<String>,
    pub(super) page: usize,
    pub offset: usize,
    pub thumbs: VecDeque<(String, Handle)>,
    pub ticket: u64,
    pub pins: BTreeSet<String>,
}
impl Lab {
    pub fn cached(&mut self, path: &str) -> Option<Arc<Output>> {
        let i = self.previews.iter().position(|(k, ..)| k == path)?;
        let item = self.previews.remove(i)?;
        let value = item.1.clone();
        self.previews.push_back(item);
        Some(value)
    }
    pub fn store(&mut self, value: &Arc<Output>) {
        let Some(k) = self.loading.take() else { return };
        let Output::Detail(d) = value.as_ref() else {
            return;
        };
        if d.doc.is_some()
            || d.mesh.is_some()
            || d.audio.is_some()
            || d.before.is_some()
            || d.export.is_some()
            || d.png.is_some() && d.dimensions.is_none()
        {
            return;
        }
        let mut bytes = d.text.len() * 3
            + d.original.as_ref().map_or(0, String::len)
            + d.links.iter().map(String::len).sum::<usize>();
        bytes += d
            .cells
            .iter()
            .map(|c| c.name.len() + c.text.len() + c.qualifier.len() + 128)
            .sum::<usize>();
        if let Some((w, h)) = d.dimensions {
            bytes = bytes.saturating_add((w as usize).saturating_mul(h as usize).saturating_mul(8))
        }
        if bytes > 32 << 20 {
            return;
        }
        self.previews.retain(|(p, ..)| p != &k);
        self.previews.push_back((k, value.clone(), bytes));
        while self.previews.len() > 12
            || self.previews.iter().map(|v| v.2).sum::<usize>() > 64 << 20
        {
            self.previews.pop_front();
        }
    }
    pub fn invalidate(&mut self) {
        self.reports.clear();
        self.translations = false;
        self.previews.clear();
        self.loading = None;
        self.cache = Default::default();
        self.thumbs.clear();
        self.ticket += 1
    }
    pub fn reset_view(&mut self) {
        self.narrow_tree = false;
        self.links_open = false;
        self.hex = false;
        self.source_requested = false;
        self.line = None;
        self.matrix = false;
        self.page = 0;
        self.zoom = 0;
        self.preview = false;
    }
    pub fn remember(&mut self, items: &BTreeMap<String, Handle>) {
        for (p, h) in items {
            self.thumbs.retain(|(k, _)| k != p);
            self.thumbs.push_back((p.clone(), h.clone()));
        }
        while self.thumbs.len() > 192 {
            self.thumbs.pop_front();
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Popup(Option<super::chrome::Popup>),
    Hide,
    Drawer,
    ToolTab(usize, bool),
    CopyPath(String),
    OpenMenu(String),
    TabRelease(String),
    Jump(String, usize),
    Query(String),
    Resolve(String),
    Smali(usize, usize),
    Menu(usize),
    Compare(u64, Option<PathBuf>),
    Draw,
    Links,
    Source,
    Zoom(u16),
    Full,
    Drag(String),
    Drop(String),
    Pin(String),
    Resize(bool),
    Move(u16),
    Details,
    Scroll(f32),
    Term(String),
    Replacement(String),
    Locale(String),
    Apply,
    Close,
    Usage(usize),
    Page(usize),
    Cell(usize),
}
pub fn send(a: Action) -> Msg {
    msg(Event::Lab(a))
}
pub(super) fn tool(label: impl Into<String>, a: Action) -> Element<'static, Msg> {
    chrome::label(label, send(a), false)
}
pub(super) const MENU: [&str; 8] = [
    "ResourceExplorer",
    "ResResolve",
    "ResRefs",
    "ResMatrix",
    "ResSizes",
    "ResCompare",
    "ResBuild",
    "ResValidate",
];
impl App {
    pub(super) fn lab_event(&mut self, a: Action) -> Task<Msg> {
        use self::Action::*;
        if self.running.is_some() || self.resources.locked() {
            return Task::none();
        }
        if matches!(a, Menu(6) | ToolTab(6, false)) {
            if !self.resource_build_ready() || !self.save_editor() || !self.resource_build_ready() {
                if !self.resources.changed() && !self.explorer.has_changes() {
                    self.resources.notice = self.tr("NoLocalChanges").into();
                }
                return Task::none();
            }
            // Recompute instead of reopening a cached report after Smali edits.
            self.resources.close_tool();
            let mode = Mode::Build(
                self.session.clone(),
                self.explorer.resource_inputs(),
                self.settings.dex_mode,
            );
            return self.resources.analyse(&self.apk, mode);
        }
        let hint = self.tr("ResQuery").to_owned();
        let s = &mut self.resources;
        let row_height = s.row_height();
        let l = &mut s.lab;
        match a {
            Full => l.full = !l.full,
            Popup(menu) => l.popup = menu,
            Hide => l.hidden = !l.hidden,
            Drawer => l.narrow_tree = !l.narrow_tree,
            CopyPath(p) => return iced::clipboard::write(p),
            OpenMenu(p) => l.popup = Some(super::chrome::Popup::Context(p)),
            TabRelease(p) => {
                if let Some(from) = l.drag.take() {
                    if from != p {
                        l.drag = Some(from);
                        return self.lab_event(Drop(p));
                    }
                    return self.resource_event(Event::Open(p, None));
                }
            }
            ToolTab(k, close) => {
                if close {
                    if k == 3 {
                        l.translations = false;
                    }
                    l.reports.remove(&k);
                    if k == 3 && l.matrix
                        || s.detail()
                            .and_then(|d| d.report.as_ref())
                            .is_some_and(|r| r.kind == k)
                    {
                        let event = s
                            .studio
                            .tabs
                            .last()
                            .cloned()
                            .map_or(Event::Info, |p| Event::Open(p, None));
                        return self.resource_event(event);
                    }
                } else if k == 3 {
                    return self.lab_event(Menu(3));
                } else if let Some((r, page)) = l.reports.get(&k).cloned() {
                    s.cancel();
                    s.reset_detail();
                    s.selected.clear();
                    s.content = Some(r);
                    s.lab.page = page;
                }
            }
            Draw => l.preview = !l.preview,
            Links => l.links_open = !l.links_open,
            Source => {
                if l.hex {
                    let file = s.selected.clone();
                    let task = self.resource_event(Event::Open(file, None));
                    self.resources.lab.source_requested = true;
                    return task;
                }
                l.preview = false
            }
            Zoom(n) => l.zoom = n.min(800),
            Resize(on) => l.resizing = on,
            Move(n) if l.resizing => s.studio.ratio = n.clamp(20, 56),
            Move(_) => {}
            Drag(p) => l.drag = Some(p),
            Drop(p) => {
                if let Some(from) = l.drag.take()
                    && let (Some(i), Some(j)) = (
                        s.studio.tabs.iter().position(|k| k == &from),
                        s.studio.tabs.iter().position(|k| k == &p),
                    )
                {
                    let item = s.studio.tabs.remove(i);
                    s.studio.tabs.insert(j, item);
                    s.studio.tabs.sort_by_key(|v| !l.pins.contains(v))
                }
            }
            Pin(p) => {
                if !l.pins.remove(&p) {
                    l.pins.insert(p);
                }
                s.studio.tabs.sort_by_key(|v| !l.pins.contains(v))
            }
            Details => {
                l.details = !l.details;
                if s.studio.grid {
                    s.studio.grid = false;
                    return s.tree_start(&self.apk);
                }
            }
            Scroll(y) => {
                if !s.studio.grid {
                    let old = l.offset;
                    l.offset = (y / row_height) as usize;
                    if old / 12 != l.offset / 12 {
                        return s.thumbs(&self.apk);
                    }
                }
            }
            Jump(p, index) => {
                let task = self.resource_event(Event::Open(p, None));
                self.resources.lab.line = Some(index);
                return task;
            }
            Resolve(v) => return s.analyse(&self.apk, Mode::Resolve(v)),
            Smali(id, line) => return self.resource_smali(id, line),
            Query(q) if q.is_empty() => s.notice = hint,
            Query(q) => return s.analyse(&self.apk, Mode::References(q)),
            Menu(3) => {
                if s.selected != assets::TABLE || s.detail().is_none_or(|d| d.cells.is_empty()) {
                    let task = self.resource_event(Event::Open(assets::TABLE.into(), None));
                    self.resources.lab.matrix = true;
                    return task;
                }
                s.lab.translations = true;
                s.lab.matrix = true;
                s.lab.page = 0;
            }
            Menu(5) => {
                let id = s.generation;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("APK", &["apk"])
                            .pick_file()
                            .await
                            .map(|v| v.path().to_owned())
                    },
                    move |v| send(Compare(id, v)),
                );
            }
            Compare(n, Some(path)) if n == s.generation => {
                return s.analyse(&self.apk, Mode::Diff(path));
            }
            Compare(..) => {}
            Menu(n) => {
                let mut query = s.filter.trim().to_string();
                if query.is_empty() && n == 2 {
                    query = s.selected.clone()
                }
                if n == 2 && query.is_empty() {
                    s.notice = hint;
                    return Task::none();
                }
                let mode = match n {
                    1 => Mode::Resolve(query),
                    2 => Mode::References(query),
                    4 => Mode::Sizes,
                    7 => Mode::Validate,
                    _ => return self.resource_event(Event::Info),
                };
                return s.analyse(&self.apk, mode);
            }
            Term(q) => {
                l.term = q;
                l.page = 0
            }
            Replacement(v) => l.replacement = v,
            Locale(q) => {
                if !l.locales.remove(&q) {
                    l.locales.insert(q);
                }
                l.page = 0
            }
            Usage(n) => {
                l.usage = n;
                l.page = 0;
                if let Some(v) = l.reports.get_mut(&2) {
                    v.1 = 0;
                }
            }
            Page(n) => {
                l.page = n;
                if let Some(k) = s.detail().and_then(|d| d.report.as_ref()).map(|r| r.kind)
                    && let Some(saved) = s.lab.reports.get_mut(&k)
                {
                    saved.1 = n
                }
            }
            Close => {
                l.matrix = false;
                l.translations = false
            }
            Cell(i) => {
                l.matrix = false;
                return self.resource_action(super::Action::Select(i));
            }
            Apply => {
                if !l.matrix || l.term.is_empty() || l.locales.is_empty() {
                    return Task::none();
                }
                let Some(d) = s.detail() else {
                    return Task::none();
                };
                let cells = bulk(&d.cells, &s.lab);
                if !cells.is_empty() && cells.len() <= 256 {
                    return s.modify(&self.apk, assets::Op::Bulk(cells), 0);
                }
            }
        }
        Task::none()
    }
    pub(super) fn report_panel<'a>(&'a self, d: &'a Detail) -> Element<'a, Msg> {
        let r = d.report.as_ref().unwrap();
        let page = self.resources.lab.page;
        let mut groups: [Vec<usize>; 4] = Default::default();
        let mut filters = row![].spacing(4);
        let mut order = vec![];
        if r.kind == 2 {
            for (i, (p, _, _)) in r.rows.iter().enumerate() {
                let g = if r.hits.contains_key(&i) {
                    1
                } else if p.starts_with("assets/flutter_assets/") {
                    2
                } else if group(5, p) {
                    0
                } else {
                    3
                };
                groups[g].push(i);
            }
            let selected = self.resources.lab.usage;
            filters = filters.push(chrome::label(
                self.tr("ResourceFiles"),
                send(Action::Usage(0)),
                selected == 0,
            ));
            for (i, (items, name)) in groups
                .iter()
                .zip(["XML", "Smali", "Flutter", self.tr("OtherAssets")])
                .enumerate()
            {
                if !items.is_empty() {
                    filters = filters.push(chrome::label(
                        format!("{name} · {}", items.len()),
                        send(Action::Usage(i + 1)),
                        selected == i + 1,
                    ));
                }
                if selected == 0 || selected == i + 1 {
                    order.extend(items.iter().copied());
                }
            }
        } else {
            order.extend(0..r.rows.len());
        }
        let mut head = row![
            text(if r.kind == 6 {
                self.tr("ResBuild").to_owned()
            } else if r.heading.is_empty() {
                self.tr(MENU[r.kind]).to_owned()
            } else {
                short(&r.heading, 72)
            })
            .font(BOLD)
            .size(14)
            .width(Fill),
            text(r.rows.len().to_string()).size(14)
        ]
        .spacing(6);
        if let Some(q) = &r.smali {
            head = head.push(studio::chip(
                "Smali",
                super::Action::Lookup(q.clone()),
                true,
            ));
            if r.kind == 1 {
                head = head.push(tool(self.tr("ResRefs"), Action::Query(q.clone())))
            }
        }
        if page > 0 {
            head = head.push(design::tool(
                chrome::PREV,
                self.tr("ResPrevPage"),
                Some(send(Action::Page(page.saturating_sub(PAGE)))),
            ))
        }
        if page + PAGE < order.len() {
            head = head.push(design::tool(
                chrome::NEXT,
                self.tr("ResNextPage"),
                Some(send(Action::Page(page + PAGE))),
            ))
        }
        let max = r.rows.iter().map(|v| v.2).max().unwrap_or(0);
        let mut rows = column![].spacing(4);
        if r.partial {
            rows = rows.push(text(self.tr("ArchivePartial")))
        }
        for &i in order.iter().skip(page).take(PAGE) {
            let (p, title, n) = &r.rows[i];
            if r.kind == 2
                && self.resources.lab.usage == 0
                && let Some(g) = groups.iter().position(|v| v.first() == Some(&i))
            {
                rows = rows.push(
                    text(["XML", "Smali", "Flutter", self.tr("OtherAssets")][g])
                        .font(BOLD)
                        .size(13),
                );
            }
            let mut line = column![text(title).size(13)].spacing(3);
            if max > 0 {
                line = line.push(iced::widget::progress_bar(0.0..=max as f32, *n as f32).girth(5))
            }
            rows = rows.push(
                button(line)
                    .width(Fill)
                    .style(design::secondary)
                    .on_press_maybe(if let Some(&(id, line)) = r.hits.get(&i) {
                        Some(send(Action::Smali(id, line)))
                    } else {
                        (!p.is_empty()).then(|| {
                            if let Some(&index) = r.lines.get(&i) {
                                send(Action::Jump(p.clone(), index))
                            } else {
                                msg(Event::Open(p.clone(), r.records.get(&i).cloned()))
                            }
                        })
                    }),
            )
        }
        column![
            head.align_y(iced::Center),
            (r.kind == 6).then(|| text(&r.heading).size(14)),
            filters.wrap(),
            scrollable(rows).height(Fill),
            (r.kind == 6).then(|| self.build_controls(
                self.resource_build_ready() && !r.rows.is_empty(),
                super::studio::act(super::Action::Build(self.settings.sign_apk, false))
            ))
        ]
        .spacing(7)
        .height(Fill)
        .into()
    }
    pub(super) fn lab_panel(&self) -> Option<Element<'_, Msg>> {
        let s = &self.resources;
        let l = &s.lab;
        if !l.matrix {
            return None;
        }
        let d = s.detail()?;
        let mut langs = BTreeSet::new();
        let mut table = BTreeMap::new();
        for (i, c) in d.cells.iter().enumerate().filter(|(_, v)| !v.color) {
            langs.insert(&c.qualifier);
            table
                .entry((&c.name, c.id))
                .or_insert_with(BTreeMap::new)
                .insert(&c.qualifier, i);
        }
        let mut toggles = row![].spacing(4);
        for lang in &langs {
            toggles = toggles.push(tool(
                format!(
                    "{} {}",
                    if l.locales.contains(*lang) {
                        "✓"
                    } else {
                        "+"
                    },
                    lang
                ),
                Action::Locale((*lang).clone()),
            ))
        }
        let langs = langs
            .into_iter()
            .filter(|q| l.locales.is_empty() || l.locales.contains(*q))
            .collect::<Vec<_>>();
        let n = matches(&d.cells, l).count();
        let mut head = row![text(self.tr("ResMatrix")).width(200).font(BOLD)];
        for lang in &langs {
            head = head.push(text(*lang).width(180).font(BOLD))
        }
        let mut rows = column![head].spacing(3);
        let mut count = 0;
        for ((name, _), values) in table {
            if !l.term.is_empty()
                && !name.contains(&l.term)
                && !values.iter().any(|(k, &i)| {
                    (l.locales.is_empty() || l.locales.contains(*k))
                        && d.cells[i].text.contains(&l.term)
                })
            {
                continue;
            }
            count += 1;
            if count <= l.page || count > l.page + PAGE {
                continue;
            }
            let mut line = row![text(short(name, 24)).size(13).width(200)];
            for lang in &langs {
                let ix = values.get(lang);
                let value = ix.map_or_else(|| "—".into(), |i| short(&d.cells[*i].text, 44));
                line = line.push(
                    button(text(value).size(13))
                        .style(design::secondary)
                        .width(180)
                        .on_press_maybe(ix.map(|&i| send(Action::Cell(i)))),
                )
            }
            rows = rows.push(line)
        }
        let controls = row![
            self.clearable(self.tr("Filter"), &l.term)
                .on_input(|q| send(Action::Term(q))),
            self.clearable(self.tr("ReplaceText"), &l.replacement)
                .on_input(|q| send(Action::Replacement(q))),
            button(text(format!("{} ({n})", self.tr("ReplaceText"))).size(13)).on_press_maybe(
                (n > 0 && n <= 256 && !l.locales.is_empty()).then(|| send(Action::Apply))
            ),
            design::tool(
                design::CLOSE,
                self.tr("CloseTab"),
                Some(send(Action::Close))
            )
        ]
        .spacing(5);
        let mut foot = row![
            text(self.tr("ResBulkHint")).size(12).width(Fill),
            text(format!("{}/{}", l.page.min(count), count))
        ]
        .spacing(8);
        if l.page > 0 {
            foot = foot.push(design::tool(
                chrome::PREV,
                self.tr("ResPrevPage"),
                Some(send(Action::Page(l.page.saturating_sub(PAGE)))),
            ))
        }
        if l.page + PAGE < count {
            foot = foot.push(design::tool(
                chrome::NEXT,
                self.tr("ResNextPage"),
                Some(send(Action::Page(l.page + PAGE))),
            ))
        }
        Some(
            column![
                controls,
                scrollable(toggles)
                    .direction(iced::widget::scrollable::Direction::Horizontal(
                        Default::default()
                    ))
                    .height(44),
                scrollable(rows)
                    .direction(iced::widget::scrollable::Direction::Both {
                        vertical: Default::default(),
                        horizontal: Default::default()
                    })
                    .height(Fill),
                foot
            ]
            .height(Fill)
            .spacing(6)
            .into(),
        )
    }
}
fn matches<'a>(cells: &'a [assets::Cell], l: &'a Lab) -> impl Iterator<Item = &'a assets::Cell> {
    cells
        .iter()
        .filter(|c| {
            !l.term.is_empty()
                && l.term != l.replacement
                && !c.color
                && l.locales.contains(&c.qualifier)
                && c.text.contains(&l.term)
        })
        .take(257)
}
fn bulk(cells: &[assets::Cell], l: &Lab) -> Vec<assets::Cell> {
    if l.term.is_empty() || l.term == l.replacement {
        return vec![];
    }
    let mut budget = 16usize << 20;
    for c in matches(cells, l) {
        let len = c.text.len().saturating_add(
            c.text
                .matches(&l.term)
                .count()
                .saturating_mul(l.replacement.len()),
        );
        if len > budget {
            return vec![];
        }
        budget -= len
    }
    matches(cells, l)
        .map(|c| {
            let mut v = c.clone();
            v.text = c.text.replace(&l.term, &l.replacement);
            v
        })
        .collect()
}
impl State {
    pub(crate) fn full(&self) -> bool {
        self.lab.full && self.lib.is_some()
    }
    pub(crate) fn exit_full(&mut self) {
        self.lab.popup = None;
        self.lab.drag = None;
        self.lab.full = false
    }
    fn analyse(&mut self, apk: &str, mode: Mode) -> Task<Msg> {
        self.reset_detail();
        self.lab.usage = 0;
        self.selected.clear();
        self.start(apk, Job::Inspect(mode, self.studio.changes.clone()))
    }
    pub(super) fn divider(&self) -> Element<'static, Msg> {
        mouse_area(
            container(container(space().width(1).height(Fill)).style(|t: &Theme| {
                container::Style::default().background(t.palette().text.scale_alpha(0.14))
            }))
            .center_x(7),
        )
        .interaction(iced::mouse::Interaction::ResizingHorizontally)
        .on_press(send(Action::Resize(true)))
        .into()
    }
}

#[test]
fn locale_replacement_is_literal_and_scoped() {
    let mut l = Lab {
        term: "a.".into(),
        replacement: "б".into(),
        ..Default::default()
    };
    let mut cells = vec![];
    for lang in ["default", "ru", "uk"] {
        cells.push(assets::Cell {
            id: 7,
            name: "test".into(),
            qualifier: lang.into(),
            text: "a.a!".into(),
            color: false,
            range: None,
        })
    }
    assert!(bulk(&cells, &l).is_empty());
    l.locales.insert("ru".into());
    let out = bulk(&cells, &l);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].qualifier, "ru");
    assert_eq!(out[0].text, "бa!");
}
