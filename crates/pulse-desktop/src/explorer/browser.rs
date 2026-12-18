use super::*;
use iced::widget::column;
use std::collections::BTreeSet;
pub(super) const SECOND: &str = "explore-java";
pub(super) const SIDE: &str = "explore-side";
const HEIGHT: f32 = 31.;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Classes,
    Packages,
    Outline,
    Marks,
    Recent,
}
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Tab(Tab),
    Folder(String),
    Member(usize),
    Reports,
    Quality(u8),
    History(bool),
    Zoom(i8),
    Wheel(f32),
    Split,
    JavaLine(usize),
    Control(bool),
}
pub(crate) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Browse(a))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub id: usize,
    pub line: usize,
    pub java: bool,
    pub split: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Location {
    Code(Place),
    File(String, usize),
}
#[derive(Default)]
pub(super) struct Browser {
    pub tab: Tab,
    reports: bool,
    pub quality: Option<u8>,
    expanded: BTreeSet<String>,
    tree: Vec<Node>,
    pub(super) outline: Vec<(usize, String)>,
    pub side: Position,
    pub zoom: i8,
    pub ctrl: bool,
    wheel: f32,

    pub(super) from_archive: bool,
    back: Vec<Location>,
    forward: Vec<Location>,
    pub pending: Option<Place>,
    pub split: bool,
    pub other: Option<Parallel>,
    pub second: Position,
}
enum Node {
    Folder(String),
    Class(usize),
}
pub(super) struct Parallel {
    pub(super) issues: Vec<usize>,
    pub src: Source,
    pub map: pulse_dex::JavaView,
    anchors: Vec<(usize, usize)>,
    pub layout: layout::Layout,
    pub highlight: Option<usize>,
}
pub(super) fn quality(m: &pulse_dex::JavaMethodReport) -> u8 {
    if m.unsupported > 0 {
        2
    } else if m.jumps > 0 {
        1
    } else {
        0
    }
}
pub(super) fn quality_style(t: &Theme, q: u8) -> iced::widget::text::Style {
    let palette = t.extended_palette();
    let color = match q {
        0 if palette.is_dark => iced::color!(0xa9dca2),
        0 => palette.success.strong.color,
        1 => {
            if palette.is_dark {
                iced::color!(0xffd172)
            } else {
                iced::color!(0x875200)
            }
        }
        _ if palette.is_dark => iced::color!(0xffa3ad),
        _ => palette.danger.strong.color,
    };
    iced::widget::text::Style { color: Some(color) }
}
impl Parallel {
    // Folded expressions can share an anchor. Use the same nearest-anchor
    // partitions in both directions, even if a handler was moved.
    pub(super) fn linked(&self, row: usize, second: bool) -> bool {
        let Some(j) = self.highlight else {
            return false;
        };
        let at = if second { row } else { self.nearest(row) };
        self.map.smali_line(j + 1) == self.map.smali_line(at + 1)
    }

    pub(super) fn new(
        mut map: pulse_dex::JavaView,
        formatted: bool,
        collapse: bool,
    ) -> Result<Self, String> {
        let src = Source::new(std::mem::take(&mut map.text))?;
        let mut layout = layout::Layout {
            formatted,
            collapse,
            ..Default::default()
        };
        layout.index(&src, true);
        layout.build(&src, true);
        let mut anchors: Vec<_> = (0..src.rows.len())
            .filter_map(|i| Some((map.smali_line(i + 1)?.checked_sub(1)?, i)))
            .collect();
        if !anchors.is_sorted() {
            anchors.sort_unstable();
        }
        anchors.dedup_by_key(|p| p.0);
        Ok(Self {
            issues: java::issues(&map),
            src,
            map,
            anchors,
            layout,
            highlight: None,
        })
    }
    fn nearest(&self, line: usize) -> usize {
        // Detached handlers can reorder anchors in PulseDEX 1.1.
        let i = self.anchors.partition_point(|&(smali, _)| smali < line);
        [i.saturating_sub(1), i]
            .into_iter()
            .filter_map(|pos| self.anchors.get(pos))
            .min_by_key(|&&(n, j)| (n.abs_diff(line), j))
            .map_or(0, |p| p.1)
    }
}
pub(super) fn mapped_line(map: &pulse_dex::JavaView, len: usize, line: usize) -> usize {
    map.java_line(line + 1)
        .and_then(|n| n.checked_sub(1))
        .unwrap_or_else(|| {
            (0..len)
                .min_by_key(|&i| map.smali_line(i + 1).unwrap_or(1).abs_diff(line + 1))
                .unwrap_or(0)
        })
}
fn members(src: &Source) -> Vec<(usize, String)> {
    src.text
        .lines()
        .enumerate()
        .filter_map(|(n, line)| {
            let line = line.trim_start();
            let name = if let Some(method) = line.strip_prefix(".method ") {
                method.split_whitespace().next_back()?
            } else {
                line.strip_prefix(".field ")?
                    .split('=')
                    .next()?
                    .split_whitespace()
                    .next_back()?
            };
            Some((n, name.to_string()))
        })
        .collect()
}
impl Explorer {
    pub(crate) fn reset_modifier(&mut self) {
        self.browser.ctrl = false;
    }
    pub(super) fn height(&self) -> f32 {
        LINE + self.browser.zoom as f32 * 1.5 + f32::from(self.prefs.spacing.min(2)) * 3.
    }
    pub(super) fn filtered_tree(&mut self) {
        // Expand only small result sets, so a broad query cannot open thousands of packages.
        if self.browser.tab == Tab::Packages
            && !self.filter.trim().is_empty()
            && self.filtered.len() <= 100
            && let Some(idx) = &self.index
        {
            for &id in &self.filtered {
                let name = &idx.classes[id].name;
                for (i, _) in name.match_indices('.').take(128) {
                    self.browser.expanded.insert(name[..i].to_owned());
                }
            }
        }
        self.tree();
    }
    pub(super) fn tree(&mut self) {
        let b = &mut self.browser;
        b.tree.clear();
        if b.tab != Tab::Packages {
            return;
        }
        let Some(idx) = &self.index else { return };
        let mut seen = BTreeSet::new();
        'class: for &id in &self.filtered {
            let name = &idx.classes[id].name;
            for (i, _) in name.match_indices('.') {
                let prefix = &name[..i];
                if seen.insert(prefix) {
                    b.tree.push(Node::Folder(prefix.into()))
                }
                if !b.expanded.contains(prefix) {
                    continue 'class;
                }
            }
            b.tree.push(Node::Class(id));
        }
    }
    pub(super) fn rebuild_members(&mut self) {
        self.browser.outline = self.source.as_deref().map(members).unwrap_or_default();
        if self.browser.tab == Tab::Outline {
            self.browser.side.offset = AbsoluteOffset::default();
        }
    }
    pub(super) fn rebuild_split(&mut self) {
        if self.selection.second {
            self.selection.clear()
        }
        self.browser.other = None;
        if self.browser.split && self.java.is_none() && self.source.is_some() {
            match self
                .render_java(self.java_style)
                .and_then(|map| Parallel::new(map, self.layout.formatted, self.prefs.collapse))
            {
                Ok(other) => self.browser.other = Some(other),
                Err(err) => {
                    self.browser.split = false;
                    self.tools.message = Some(err)
                }
            }
        }
    }
    pub(super) fn sync_java(&mut self, line: usize) -> Task<Msg> {
        let height = self.height();
        let Some(p) = &mut self.browser.other else {
            return Task::none();
        };
        let n = p.nearest(line);
        p.highlight = Some(n);
        self.browser.second.offset.y =
            self.browser
                .second
                .target_y(p.layout.position(n), p.layout.rows.len(), height);
        operation::scroll_to(SECOND, self.browser.second.offset)
    }
    fn place(&self) -> Option<Place> {
        self.source.as_ref()?;
        let row = self.active_row();
        Some(Place {
            id: self.selected?,
            line: self.smali_row(row),
            java: self.java.is_some(),
            split: self.browser.split,
        })
    }
    fn location(&self) -> Option<Location> {
        if self.archive.open && !self.archive.selected.is_empty() {
            return Some(Location::File(
                self.archive.selected.clone(),
                self.archive
                    .line
                    .filter(|n| n / archive::PAGE == self.archive.page)
                    .unwrap_or(self.archive.page * archive::PAGE)
                    + 1,
            ));
        }
        self.place().map(Location::Code)
    }
    pub(super) fn remember(&mut self) {
        if std::mem::take(&mut self.browser.from_archive) {
            return;
        }
        if self.browser.pending.is_none()
            && let Some(p) = self.location()
            && self.browser.back.last() != Some(&p)
        {
            if self.browser.back.len() >= 128 {
                self.browser.back.remove(0);
            }
            self.browser.back.push(p);
            self.browser.forward.clear();
        }
    }
    pub(super) fn visit(&mut self, p: Place) -> Task<Msg> {
        self.browser.pending = None;
        self.editor = None;
        self.browser.split = p.split;
        if self.java.is_some() != p.java {
            let _ = self.switch_view();
        }
        self.prefer_java = self.java.is_some();
        if self.browser.split != self.browser.other.is_some() {
            self.rebuild_split()
        }
        self.find.clear();
        let line = self
            .java
            .as_ref()
            .map(|j| mapped_line(&j.map, j.source.rows.len(), p.line))
            .unwrap_or(p.line);
        self.focus_line(line)
    }
}
impl App {
    pub(crate) fn browse(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        if matches!(a, History(_) | Member(_) | Split) && !self.save_editor() {
            return Task::none();
        }
        let e = &mut self.explorer;
        match a {
            Control(v) => {
                e.browser.ctrl = v;
                if !v {
                    e.browser.wheel = 0.;
                }
            }
            Wheel(y) => {
                e.browser.wheel += y;
                if e.browser.wheel.abs() >= 32. {
                    let delta = e.browser.wheel.signum() as i8;
                    e.browser.wheel %= 32.;
                    return self.browse(Zoom(delta));
                }
            }

            Tab(t) => {
                e.archive.unified = false;
                e.dock.hidden = false;
                e.browser.quality = None;
                e.browser.reports = false;
                e.browser.tab = t;
                e.tools.report = None;
                if matches!(t, browser::Tab::Packages | browser::Tab::Classes) && e.index.is_some()
                {
                    e.archive.classes_view(t == browser::Tab::Classes);
                    return e.selected.map_or_else(Task::none, |id| e.reveal_class(id));
                }
                e.filtered_tree();
                e.browser.side.offset = AbsoluteOffset::default();
                return operation::scroll_to(SIDE, e.browser.side.offset);
            }
            Folder(name) => {
                if !e.browser.expanded.remove(&name) {
                    e.browser.expanded.insert(name);
                }
                e.tree();
            }
            Quality(q) => {
                e.dock.hidden = false;
                e.browser.reports = true;
                e.browser.quality = Some(q);
                e.browser.tab = browser::Tab::Outline;
                e.browser.side.offset = AbsoluteOffset::default();
                e.tools.report = None;
                return operation::scroll_to(SIDE, e.browser.side.offset);
            }
            Reports => {
                e.archive.unified = false;
                e.dock.hidden = false;
                if e.browser.quality.take().is_some() {
                    e.browser.reports = false;
                }
                e.browser.reports = !(e.browser.tab == browser::Tab::Outline && e.browser.reports);
                e.browser.tab = browser::Tab::Outline;
                e.browser.side.offset = AbsoluteOffset::default();
                e.tools.report = None;
                return operation::scroll_to(SIDE, e.browser.side.offset);
            }
            Member(line) => {
                if let Some(mut p) = e.place() {
                    e.remember();
                    p.line = line;
                    return e.visit(p);
                }
            }
            History(back) => {
                let Some(current) = e.location() else {
                    return Task::none();
                };
                let b = &mut e.browser;
                let (from, to) = if back {
                    (&mut b.back, &mut b.forward)
                } else {
                    (&mut b.forward, &mut b.back)
                };
                while from.last() == Some(&current) {
                    from.pop();
                }
                if let Some(p) = from.pop() {
                    to.push(current);
                    let p = match p {
                        Location::File(f, n) => {
                            e.archive.open = true;
                            return e.archive.select(f, n, PathBuf::from(&self.apk));
                        }
                        Location::Code(p) => {
                            e.archive.open = false;
                            p
                        }
                    };
                    e.tools.report = None;
                    if Some(p.id) == e.selected {
                        return e.visit(p);
                    }
                    e.browser.pending = Some(p);
                    return self.explorer_event(Event::Select(p.id));
                }
            }
            Split => {
                if let Some(mut p) = e.place() {
                    p.java = false;
                    p.split = !p.split;
                    return e.visit(p);
                }
            }
            JavaLine(i) => {
                let Some(line) = e
                    .browser
                    .other
                    .as_ref()
                    .and_then(|p| p.map.smali_line(i + 1))
                else {
                    return Task::none();
                };
                // Keep the pane under the pointer stationary throughout a drag.
                let offset = e.browser.second.offset;
                let n = line.saturating_sub(1);
                let _ = self.tools_event(tools::Action::Pick(n));
                let e = &mut self.explorer;
                e.browser.second.offset = offset;
                let task = e.scroll_primary(n);
                if let Some(other) = &mut e.browser.other {
                    other.highlight = Some(i);
                }
                return task;
            }
            Zoom(delta) => {
                let old = e.height();
                e.browser.zoom = if delta == 0 {
                    0
                } else {
                    (e.browser.zoom + delta).clamp(-3, 12)
                };
                let ratio = e.height() / old;
                e.code.offset.y *= ratio;
                e.browser.second.offset.y *= ratio;
                return Task::batch([
                    operation::scroll_to(SOURCE, e.code.offset),
                    operation::scroll_to(SECOND, e.browser.second.offset),
                ]);
            }
        }
        Task::none()
    }
    pub(super) fn browse_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let b = &e.browser;
        let mut bar = iced::widget::row![
            self.archive_button(),
            design::tool(
                design::RAIL,
                self.tr("HideDock"),
                Some(studio::msg(studio::Action::Show))
            ),
            design::tool(
                design::SEARCH,
                self.tr("CodeSearch"),
                Some(studio::msg(studio::Action::Search))
            ),
            design::tool(
                "M20 12H4M11 5l-7 7 7 7",
                format!(
                    "{}   {}←",
                    self.tr("BackCode"),
                    if cfg!(target_os = "macos") {
                        "⌥"
                    } else {
                        "Alt+"
                    }
                ),
                (!b.back.is_empty()).then_some(msg(Action::History(true)))
            ),
            design::tool(
                "M4 12h16M13 5l7 7-7 7",
                format!(
                    "{}   {}→",
                    self.tr("ForwardCode"),
                    if cfg!(target_os = "macos") {
                        "⌥"
                    } else {
                        "Alt+"
                    }
                ),
                (!b.forward.is_empty()).then_some(msg(Action::History(false)))
            )
        ]
        .spacing(5)
        .align_y(iced::Center);
        for (tab, key) in [
            (Tab::Classes, "CodeClass"),
            (Tab::Packages, "CodePackages"),
            (Tab::Outline, "CodeOutline"),
            (Tab::Marks, "CodeMarks"),
            (Tab::Recent, "CodeRecent"),
        ] {
            let btn = button(text(self.tr(key)).size(13)).on_press(msg(Action::Tab(tab)));
            bar = bar.push(
                if tab == b.tab && e.tools.report.is_none() && !e.dock.hidden {
                    btn.style(design::segment)
                } else {
                    btn.style(design::secondary)
                },
            );
        }
        let split = button(text(self.tr("CodeSplit")).size(13))
            .on_press_maybe(e.source.is_some().then_some(msg(Action::Split)));
        container(
            bar.push(if b.split {
                split
            } else {
                split.style(design::secondary)
            })
            .wrap(),
        )
        .style(design::toolbar)
        .padding(3)
        .width(Fill)
        .into()
    }
    pub(super) fn side_view(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let b = &e.browser;
        let index = e.index.as_ref().unwrap();
        if matches!(b.tab, Tab::Marks | Tab::Recent) {
            return self.library_view(b.tab == Tab::Marks);
        }
        let outline = b.tab == Tab::Outline;
        let reports = e.java_map().filter(|_| outline && b.reports).map(|v| {
            v.method_reports()
                .iter()
                .filter(|m| b.quality.is_none_or(|q| quality(m) == q))
                .collect::<Vec<_>>()
        });
        let total = if let Some(methods) = &reports {
            methods.len()
        } else if outline {
            b.outline.len()
        } else {
            b.tree.len()
        };
        let range = b.side.visible(total, HEIGHT);
        let mut list = column![space().height(range.start as f32 * HEIGHT)].width(Fill);
        for i in range.clone() {
            let (label, event, depth) = if let Some(methods) = &reports {
                let m = &methods[i];
                (
                    format!("{} · {}  {}", m.jumps, m.unsupported, m.signature),
                    msg(Action::Member(m.smali_line.saturating_sub(1))),
                    0,
                )
            } else if outline {
                let (line, name) = &b.outline[i];
                (
                    format!("{}  {}", line + 1, name),
                    msg(Action::Member(*line)),
                    0,
                )
            } else {
                match &b.tree[i] {
                    Node::Folder(path) => (
                        format!(
                            "{} {}",
                            if b.expanded.contains(path) {
                                "▾"
                            } else {
                                "▸"
                            },
                            path.rsplit('.').next().unwrap()
                        ),
                        msg(Action::Folder(path.clone())),
                        path.matches('.').count(),
                    ),
                    Node::Class(id) => {
                        let name = &index.classes[*id].name;
                        (
                            format!(
                                "{} {}",
                                if e.selected == Some(*id) { "●" } else { " " },
                                name.rsplit('.').next().unwrap()
                            ),
                            Msg::Explorer(Event::Select(*id)),
                            name.matches('.').count(),
                        )
                    }
                }
            };
            let mut title = text(short(&label, 32));
            if let Some(methods) = &reports {
                let q = quality(methods[i]);
                title = text(format!("● {}", short(&label, 30)))
                    .style(move |theme: &Theme| quality_style(theme, q));
            }
            let glyph = if reports.is_some() || (outline && b.outline[i].1.contains('(')) {
                "M3 19V5l9 10 9-10v14"
            } else if outline {
                "M6 20V4h13M6 12h10"
            } else {
                match &b.tree[i] {
                    Node::Folder(_) => design::OPEN_FILE,
                    Node::Class(id) => tree_ui::class_glyph(&index.classes[*id]),
                }
            };
            let class_menu = match &event {
                Msg::Explorer(Event::Select(id)) => Some(*id),
                _ => None,
            };
            let button = button(
                row![
                    design::icon(glyph).width(15).height(15),
                    title.size(13).wrapping(iced::widget::text::Wrapping::None)
                ]
                .align_y(iced::Center)
                .spacing(5),
            )
            .height(HEIGHT)
            .width(Fill)
            .style(button::text)
            .on_press(event);
            let clipped = container(button).width(Fill).clip(true);
            let button: Element<Msg> = if let Some(id) = class_menu {
                iced::widget::mouse_area(clipped)
                    .on_right_press(crate::palette::open(crate::palette::Mode::Class(id)))
                    .into()
            } else {
                clipped.into()
            };
            list = list.push(iced::widget::row![
                space().width((depth.min(8) * 10) as f32),
                iced::widget::tooltip(
                    button,
                    container(text(label).size(13))
                        .max_width(480)
                        .style(design::panel)
                        .padding(6),
                    iced::widget::tooltip::Position::Right
                )
            ]);
        }
        list = list.push(space().height((total - range.end) as f32 * HEIGHT));
        let mut side = column![].spacing(6).width(e.side_width());
        if reports.is_some() {
            side = side.push(
                text(format!(
                    "{} · {}   /   {}",
                    self.tr("JavaJumps"),
                    self.tr("JavaRetained"),
                    self.tr("Methods")
                ))
                .size(12),
            );
        }
        if outline && e.dirty {
            return side
                .push(text(self.tr("UnsavedSmali")).size(13))
                .push(button(self.tr("Save")).on_press(Msg::Explorer(Event::Save)))
                .into();
        }
        if !outline {
            side = side.push(
                self.clearable(self.tr("ClassFilter"), &e.filter)
                    .id("classes-filter")
                    .style(design::input)
                    .padding(8)
                    .on_input(|q| Msg::Explorer(Event::Filter(q))),
            )
        }
        if total == 0 {
            side = side.push(text(self.tr("CodeEmpty")).size(13))
        }
        side.push(e.wheel_area(
            SIDE,
            total as f32 * HEIGHT,
            scrollable(list).height(Fill).id(SIDE).on_scroll(|v| {
                Msg::Explorer(Event::Scroll(SIDE, v.absolute_offset(), v.bounds().height))
            }),
        ))
        .into()
    }
}

pub(crate) fn keys(
    event: iced::Event,
    status: iced::event::Status,
    _: iced::window::Id,
) -> Option<Msg> {
    use iced::keyboard::{Event, Key, key::Named};
    match event {
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
            btn @ (iced::mouse::Button::Back | iced::mouse::Button::Forward),
        )) => Some(msg(Action::History(btn == iced::mouse::Button::Back))),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(selection::msg(selection::Action::Release))
        }
        iced::Event::Window(iced::window::Event::Unfocused) => {
            Some(selection::msg(selection::Action::Blur))
        }
        iced::Event::Keyboard(Event::ModifiersChanged(m)) => {
            Some(msg(Action::Control(m.command() || m.control())))
        }
        iced::Event::Keyboard(Event::KeyPressed { key, modifiers, .. }) => {
            let ctrl = modifiers.command() || modifiers.control();
            let shortcut = match key.as_ref() {
                Key::Named(
                    k @ (Named::Home
                    | Named::End
                    | Named::ArrowDown
                    | Named::ArrowUp
                    | Named::ArrowLeft
                    | Named::ArrowRight
                    | Named::Enter),
                ) if status == iced::event::Status::Ignored && modifiers.is_empty() => {
                    return Some(Msg::Archive(archive::Action::Key(k)));
                }
                Key::Named(Named::F11) => Some(work::Action::Full),
                Key::Named(Named::Escape) => Some(work::Action::Escape),
                Key::Named(Named::Tab) if modifiers.control() => {
                    Some(work::Action::Next(modifiers.shift()))
                }
                Key::Character("c") if ctrl && status == iced::event::Status::Ignored => {
                    return Some(selection::msg(selection::Action::Copy));
                }
                _ => None,
            };
            if let Some(a) = shortcut {
                return Some(work::msg(a));
            }
            let a = match key.as_ref() {
                Key::Named(Named::ArrowLeft) if modifiers.alt() => Action::History(true),
                Key::Named(Named::ArrowRight) if modifiers.alt() => Action::History(false),
                _ if !modifiers.command() && !modifiers.control() => return None,
                Key::Character("+" | "=") => Action::Zoom(1),
                Key::Character("-" | "_") => Action::Zoom(-1),
                Key::Character("0") => Action::Zoom(0),
                _ => return None,
            };
            Some(msg(a))
        }
        _ => None,
    }
}
impl Explorer {
    pub(super) fn zoom_area<'a>(&self, pane: Element<'a, Msg>) -> Element<'a, Msg> {
        let base = iced::widget::stack![pane].width(Fill).height(Fill);
        if !self.browser.ctrl {
            return base.into();
        }
        // Intercept the wheel before the editor or scrollable advances its viewport.
        let wheel = iced::widget::mouse_area(space().width(Fill).height(Fill)).on_scroll(|d| {
            use iced::mouse::ScrollDelta::*;
            let y = match d {
                Lines { y, .. } => y,
                Pixels { y, .. } => return msg(Action::Wheel(y)),
            };
            if y == 0. {
                Msg::Blocked
            } else {
                msg(Action::Zoom(if y > 0. { 1 } else { -1 }))
            }
        });
        base.push(wheel).into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outline_keeps_overloads_fields_and_constructors() {
        let s=Source::new(".field private count:I = 3\n.method constructor <init>()V\n.method public f(I)V\n.method public f()Z\n".into()).unwrap();
        assert_eq!(
            members(&s),
            vec![
                (0, "count:I".into()),
                (1, "<init>()V".into()),
                (2, "f(I)V".into()),
                (3, "f()Z".into())
            ]
        );
    }
    #[test]
    fn bounded_zoom_preserves_top_row() {
        let mut app = App::new();
        app.explorer.code.offset.y = LINE * 137.;
        for _ in 0..25 {
            let _ = app.browse(Action::Zoom(1));
        }
        assert_eq!(app.explorer.browser.zoom, 12);
        let _ = app.browse(Action::Zoom(0));
        assert!((app.explorer.code.offset.y - LINE * 137.).abs() < 0.01);
    }
}
