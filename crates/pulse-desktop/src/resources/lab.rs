use super::*;
use iced::widget::{column, mouse_area};
use inspect::Mode;
use std::collections::{BTreeMap, VecDeque};
type Handle = iced::widget::image::Handle;
#[derive(Default)]
pub(super) struct Lab {
    pub cache: inspect::Cache,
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
    matrix: bool,
    term: String,
    replacement: String,
    locales: BTreeSet<String>,
    page: usize,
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
        self.previews.clear();
        self.loading = None;
        self.cache = Default::default();
        self.thumbs.clear();
        self.ticket += 1
    }
    pub fn reset_view(&mut self) {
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
    Jump(String, usize),
    Query(String),
    Menu(usize),
    Compare(u64, Option<PathBuf>),
    Draw,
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
    Page(usize),
    Cell(usize),
}
pub fn send(a: Action) -> Msg {
    msg(Event::Lab(a))
}
pub(super) fn tool(label: impl Into<String>, a: Action) -> Element<'static, Msg> {
    button(text(label.into()).size(13))
        .padding([5, 8])
        .style(design::secondary)
        .on_press(send(a))
        .into()
}
const MENU: [&str; 8] = [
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
    pub(super) fn lab_menu(&self) -> Element<'_, Msg> {
        let items = MENU.map(|k| self.tr(k));
        row![
            iced::widget::pick_list(items.to_vec(), None::<&str>, move |v| send(Action::Menu(
                items.iter().position(|l| *l == v).unwrap_or_default()
            )))
            .placeholder(self.tr("ResTools"))
            .text_size(13),
            tool(
                if self.resources.lab.full {
                    "↙"
                } else {
                    "⛶"
                },
                Action::Full
            )
        ]
        .align_y(iced::Center)
        .spacing(4)
        .into()
    }
    pub(super) fn lab_event(&mut self, a: Action) -> Task<Msg> {
        use self::Action::*;
        if self.running.is_some() || self.resources.locked() {
            return Task::none();
        }
        if matches!(a, Menu(6)) && !self.save_editor() {
            return Task::none();
        }
        let hint = self.tr("ResQuery").to_owned();
        let s = &mut self.resources;
        let l = &mut s.lab;
        match a {
            Full => l.full = !l.full,
            Draw => l.preview = !l.preview,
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
                    l.offset = (y / 42.) as usize;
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
            Query(q) if q.is_empty() => s.notice = hint,
            Query(q) => return s.analyse(&self.apk, Mode::References(q)),
            Menu(3) => {
                if s.selected != assets::TABLE || s.detail().is_none_or(|d| d.cells.is_empty()) {
                    let task = self.resource_event(Event::Open(assets::TABLE.into(), None));
                    self.resources.lab.matrix = true;
                    return task;
                }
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
                    6 => Mode::Build(self.session.clone(), self.explorer.resource_inputs()),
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
            Page(n) => l.page = n,
            Close => l.matrix = false,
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
        let mut head = row![
            text(if r.heading.is_empty() {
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
                "Smali ›",
                super::Action::Lookup(q.clone()),
                true,
            ));
            if r.kind == 1 {
                head = head.push(tool(self.tr("ResRefs"), Action::Query(q.clone())))
            }
        }
        if page > 0 {
            head = head.push(tool("‹", Action::Page(page.saturating_sub(PAGE))))
        }
        if page + PAGE < r.rows.len() {
            head = head.push(tool("›", Action::Page(page + PAGE)))
        }
        let max = r.rows.iter().map(|v| v.2).max().unwrap_or(0);
        let mut rows = column![].spacing(4);
        if r.partial {
            rows = rows.push(text(self.tr("ArchivePartial")))
        }
        for (i, (p, title, n)) in r.rows.iter().enumerate().skip(page).take(PAGE) {
            let mut line = column![text(title).size(13)].spacing(3);
            if max > 0 {
                line = line.push(iced::widget::progress_bar(0.0..=max as f32, *n as f32).girth(5))
            }
            rows = rows.push(
                button(line)
                    .width(Fill)
                    .style(design::secondary)
                    .on_press_maybe((!p.is_empty()).then(|| {
                        if let Some(&index) = r.lines.get(&i) {
                            send(Action::Jump(p.clone(), index))
                        } else {
                            msg(Event::Open(p.clone(), None))
                        }
                    })),
            )
        }
        column![head.align_y(iced::Center), scrollable(rows).height(Fill)]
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
            tool("×", Action::Close)
        ]
        .spacing(5);
        let mut foot = row![
            text(self.tr("ResBulkHint")).size(12).width(Fill),
            text(format!("{}/{}", l.page.min(count), count))
        ]
        .spacing(8);
        if l.page > 0 {
            foot = foot.push(tool("‹", Action::Page(l.page.saturating_sub(PAGE))))
        }
        if l.page + PAGE < count {
            foot = foot.push(tool("›", Action::Page(l.page + PAGE)))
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
        self.lab.full = false
    }
    fn analyse(&mut self, apk: &str, mode: Mode) -> Task<Msg> {
        self.reset_detail();
        self.selected.clear();
        self.start(apk, Job::Inspect(mode, self.studio.changes.clone()))
    }
    pub(super) fn divider(&self) -> Element<'static, Msg> {
        mouse_area(container(space().width(6).height(Fill)).style(|t: &Theme| {
            container::Style::default().background(t.extended_palette().background.strong.color)
        }))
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
