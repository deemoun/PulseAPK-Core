use super::*;
use iced::{
    Length, Point, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, renderer,
        text::{self as txt, Paragraph},
        widget::Tree,
    },
    mouse,
};
use regex::{Regex, RegexBuilder};

#[derive(Clone, Copy, Debug)]
pub(crate) enum OptionKey {
    Case,
    Word,
    Regex,
}
#[derive(Default)]
pub(super) struct Options {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub pattern: Option<Regex>,
    pub invalid: bool,
}
impl Options {
    pub fn compile(&mut self, query: &str) {
        self.pattern = None;
        self.invalid = false;
        if query.is_empty() {
            return;
        }
        let mut s = if self.regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        if self.word {
            s = format!(r"\b(?:{s})\b");
        }
        self.pattern = RegexBuilder::new(&s)
            .case_insensitive(!self.case)
            .size_limit(2_000_000)
            .build()
            .ok();
        self.invalid = self.pattern.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos(pub usize, pub usize);
#[derive(Clone, Debug)]
pub(crate) enum Action {
    EditorMenu(Point),
    Press(bool, Pos, usize, Point, bool),
    Move(bool, Pos),
    Blur,
    Release,
    Copy,
    RichCopy,
    Find,
    Flag(OptionKey),
    Dismiss,
}
pub(crate) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Selection(a))
}
#[derive(Default)]
pub(super) struct State {
    pub second: bool,
    pub(super) anchor: Option<Pos>,
    end: Option<Pos>,
    pub dragging: bool,
    click: Option<iced::advanced::mouse::Click>,
    pub menu: Option<Point>,
}
impl State {
    pub fn clear(&mut self) {
        *self = Self::default()
    }
    fn ordered(&self) -> Option<(Pos, Pos)> {
        let (a, b) = (self.anchor?, self.end?);
        (a != b).then_some((a.min(b), a.max(b)))
    }
    pub fn span(&self, second: bool, i: usize, len: usize) -> Option<Range<usize>> {
        let (Pos(a, x), Pos(b, y)) = self.ordered()?;
        if second != self.second || i < a || i > b {
            return None;
        }
        Some(if i == a { x.min(len) } else { 0 }..if i == b { y.min(len) } else { len })
    }
}
fn word_at(line: &str, n: usize) -> Option<Range<usize>> {
    let c = line.get(n..)?.chars().next()?;
    let word = |ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '$');
    if !word(c) {
        return None;
    }
    let start = line[..n].trim_end_matches(word).len();
    Some(start..line.len() - line[n..].trim_start_matches(word).len())
}

impl Explorer {
    pub(super) fn pane_source(&self, second: bool) -> Option<&Source> {
        if second {
            self.browser.other.as_ref().map(|s| &s.src)
        } else {
            self.visible_source()
        }
    }
    pub(crate) fn has_selection(&self) -> bool {
        self.selection.ordered().is_some()
    }
    pub(super) fn selected_text(&self) -> Option<String> {
        if let Some(ed) = &self.editor {
            return ed.selection();
        }
        let (Pos(a, x), Pos(b, y)) = self.selection.ordered()?;
        let code = self.pane_source(self.selection.second)?;
        let i = code.rows.get(a)?.start.checked_add(x)?;
        let j = code.rows.get(b)?.start.checked_add(y)?;
        code.text.get(i..j).map(str::to_owned)
    }
}
impl App {
    pub(crate) fn context_open(&self) -> bool {
        self.page == Explore && self.explorer.selection.menu.is_some()
    }
    pub(super) fn selection_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let e = &mut self.explorer;
        if !matches!(a, Release) {
            e.selection.menu = None;
        }
        match a {
            EditorMenu(point) => {
                if e.editor.is_some() {
                    e.selection.menu = Some(point)
                }
            }
            Press(second, pos, at, point, right) => {
                let Pos(i, x) = pos;
                let Some(src) = e.pane_source(second).filter(|s| i < s.rows.len()) else {
                    return Task::none();
                };
                let line = src.line(i);
                if right
                    && e.selection
                        .span(second, i, line.len())
                        .is_some_and(|r| r.contains(&at))
                {
                    e.selection.menu = Some(point);
                    e.selection.dragging = false;
                    return Task::none();
                }
                let click = iced::advanced::mouse::Click::new(
                    point,
                    mouse::Button::Left,
                    e.selection.click,
                );
                let token = syntax::token_at(line, second || e.java.is_some(), at);
                let word = word_at(line, at);
                let len = line.len();
                let mut state = State {
                    second,
                    anchor: Some(pos),
                    end: Some(pos),
                    dragging: !right,
                    menu: right.then_some(point),
                    click: (!right).then_some(click),
                };
                if !right && click.kind() != iced::advanced::mouse::click::Kind::Single {
                    let r = if click.kind() == iced::advanced::mouse::click::Kind::Triple {
                        0..len
                    } else {
                        word.unwrap_or(x..x)
                    };
                    state.anchor = Some(Pos(i, r.start));
                    state.end = Some(Pos(i, r.end));
                    state.dragging = false;
                }
                let ctrl = e.browser.ctrl;
                let follow = !right
                    && click.kind() == iced::advanced::mouse::click::Kind::Double
                    && token.is_some();
                e.browser.ctrl = !right && (ctrl || follow);
                let task = if let Some(range) = token {
                    self.tools_event(tools::Action::Token(i, second, range))
                } else if second {
                    self.browse(browser::Action::JavaLine(i))
                } else {
                    self.tools_event(tools::Action::Pick(i))
                };
                self.explorer.browser.ctrl = ctrl;
                if !self.explorer.tools.choices.is_empty() {
                    state.menu = None;
                }
                if follow && !self.explorer.tools.symbol.is_empty() {
                    state.dragging = false;
                    state.anchor = None;
                    state.end = None;
                }
                self.explorer.selection = state;
                return task;
            }
            Move(second, p) if e.selection.dragging && second == e.selection.second => {
                e.selection.end = Some(p)
            }

            Release => e.selection.dragging = false,
            Blur => {
                e.browser.ctrl = false;
                e.selection.dragging = false;
            }
            RichCopy => {
                let java = e.editor.is_none() && (e.java.is_some() || e.selection.second);
                if let Some(value) = e
                    .selected_text()
                    .filter(|s| !s.is_empty())
                    .or_else(|| e.editor.as_ref().map(|ed| ed.text()))
                    .or_else(|| {
                        e.pane_source(e.selection.second)
                            .map(|src| src.text.clone())
                    })
                {
                    return syntax::copy_highlighted(
                        value,
                        java,
                        &design::selected(&self.settings.theme_mode),
                    );
                }
            }
            Copy => {
                if let Some(value) = e.selected_text() {
                    return crate::feedback::copy(value);
                }
            }
            Find => {
                let selected = e.selected_text().filter(|s| !s.is_empty());
                let second = e.selection.second;
                let mut tasks = vec![];
                if e.is_editing() {
                    if !self.save_editor() {
                        return Task::none();
                    }
                    tasks.push(self.explorer_event(Event::Toggle));
                } else if second && e.browser.other.is_some() {
                    tasks.push(self.explorer_event(Event::SwitchView))
                }
                if let Some(s) = selected {
                    let q = if self.explorer.options.regex {
                        regex::escape(&s)
                    } else {
                        s
                    };
                    tasks.push(self.explorer_event(Event::Find(q)));
                }
                tasks.push(operation::focus("source-filter"));
                return Task::batch(tasks);
            }
            Flag(f) => {
                match f {
                    OptionKey::Case => e.options.case ^= true,
                    OptionKey::Word => e.options.word ^= true,
                    OptionKey::Regex => e.options.regex ^= true,
                }
                e.search();
                return e.jump();
            }
            _ => (),
        }
        Task::none()
    }
    pub(crate) fn code_context<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        use iced::widget::{mouse_area, opaque, stack};
        let Some(point) = self.explorer.selection.menu else {
            return base;
        };
        let view = iced::widget::responsive(move |size| {
            let e = &self.explorer;
            let mut list = iced::widget::column![].spacing(2);
            let method = e.current_method().is_some();
            let symbol = !e.tools.symbol.is_empty();
            let mut commands = if e.editor.is_some() {
                use lines::Command::*;
                vec![
                    (
                        self.tr("UndoEdit").to_owned(),
                        work::msg(work::Action::Travel(false)),
                        true,
                    ),
                    (
                        self.tr("RedoEdit").to_owned(),
                        work::msg(work::Action::Travel(true)),
                        true,
                    ),
                    (
                        self.tr("DuplicateLines").to_owned(),
                        lines::msg(Duplicate),
                        true,
                    ),
                    (
                        self.tr("CommentLines").to_owned(),
                        lines::msg(Comment),
                        true,
                    ),
                    (
                        format!("{}    Alt+↑", self.tr("MoveUpLines")),
                        lines::msg(Up),
                        true,
                    ),
                    (
                        format!("{}    Alt+↓", self.tr("MoveDownLines")),
                        lines::msg(Down),
                        true,
                    ),
                    (
                        self.tr("ReplaceText").to_owned(),
                        work::msg(work::Action::Replace),
                        true,
                    ),
                    (
                        self.tr("GoLine").to_owned(),
                        work::msg(work::Action::Go),
                        true,
                    ),
                    (
                        self.tr("CheckSmali").to_owned(),
                        review::msg(review::Action::Check),
                        true,
                    ),
                    (
                        self.tr("LocalDiff").to_owned(),
                        review::msg(review::Action::Diff),
                        true,
                    ),
                ]
            } else {
                vec![
                    (
                        self.tr("CodeOptions").to_owned(),
                        studio::msg(studio::Action::Options),
                        true,
                    ),
                    (
                        self.tr("ExportJava").to_owned(),
                        extra::msg(extra::Action::Export),
                        true,
                    ),
                    (
                        self.tr("CodeSplit").to_owned(),
                        browser::msg(browser::Action::Split),
                        true,
                    ),
                    (
                        self.tr("Copy").to_owned(),
                        msg(Action::Copy),
                        e.has_selection(),
                    ),
                    (self.tr("FindCode").to_owned(), msg(Action::Find), true),
                    (
                        format!("{} Smali", self.tr("CopyAs")),
                        extra::msg(extra::Action::CopyMethod(false)),
                        method,
                    ),
                    (
                        format!("{} Java", self.tr("CopyAs")),
                        extra::msg(extra::Action::CopyMethod(true)),
                        method,
                    ),
                    (
                        self.tr("CopySignature").to_owned(),
                        review::msg(review::Action::CopySignature),
                        method,
                    ),
                    (
                        self.tr("CodeDef").to_owned(),
                        Msg::Explorer(Event::Tools(tools::Action::Lookup(false))),
                        symbol,
                    ),
                    (
                        self.tr("CodeRefs").to_owned(),
                        Msg::Explorer(Event::Tools(tools::Action::Lookup(true))),
                        symbol,
                    ),
                ]
            };
            if let Some(id) = e.selected {
                let path = e.signature().unwrap_or_else(|| e.tab_name(id).to_string());
                commands.insert(
                    0,
                    (
                        self.tr("CopyPath").to_owned(),
                        Msg::Archive(archive::Action::Copy(path)),
                        true,
                    ),
                );
            }
            if let Some(key) = e.resource_key() {
                commands.insert(
                    0,
                    (
                        self.tr("CodeRefs").to_string() + " · " + &key,
                        Msg::Archive(archive::Action::Refs(key.clone())),
                        true,
                    ),
                );
                commands.insert(
                    0,
                    (
                        self.tr("GoResource").to_owned(),
                        Msg::Archive(archive::Action::Resource(key)),
                        true,
                    ),
                );
            }
            commands.insert(0, (self.tr("RichCopy").into(), msg(Action::RichCopy), true));
            for (label, action, enabled) in commands {
                let modifier = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl+"
                };
                let label = if let Some((_, key)) = [
                    ("Copy", "C"),
                    ("DuplicateLines", "D"),
                    ("CommentLines", "/"),
                    ("ReplaceText", "H"),
                    ("GoLine", "G"),
                    ("CodeDef", "Click"),
                ]
                .iter()
                .find(|(name, _)| self.tr(name) == label)
                {
                    format!("{label}     {modifier}{}", self.keys.label(key))
                } else {
                    label
                };
                list = list.push(
                    button(text(label).size(13))
                        .width(Fill)
                        .style(button::text)
                        .padding([6, 10])
                        .on_press_maybe(enabled.then_some(action)),
                );
            }
            let menu = opaque(
                container(
                    scrollable(list)
                        .height(iced::Length::Fixed(350f32.min((size.height - 10.).max(1.)))),
                )
                .width(276)
                .padding(5)
                .style(design::popup),
            );
            let pad = iced::Padding::default()
                .top(point.y.clamp(0., (size.height - 360.).max(0.)))
                .left(point.x.clamp(0., (size.width - 280.).max(0.)));
            stack![
                opaque(
                    mouse_area(space().width(Fill).height(Fill))
                        .on_press(msg(Action::Dismiss))
                        .on_right_press(msg(Action::Dismiss))
                ),
                container(menu).padding(pad)
            ]
            .into()
        })
        .width(Fill)
        .height(Fill);
        stack![base.map(|_| Msg::Blocked), view].into()
    }
}

pub(super) struct Hit<'a> {
    pub font: Font,
    pub line: &'a str,
    pub row: usize,
    pub second: bool,
    pub size: f32,
    pub dragging: bool,
    pub offset: AbsoluteOffset,
}
impl Hit<'_> {
    fn at(&self, x: f32, bounds: Size) -> (usize, usize) {
        type P = <Renderer as txt::Renderer>::Paragraph;
        let paragraph = P::with_text(txt::Text {
            content: self.line,
            bounds,
            size: self.size.into(),
            font: self.font,
            line_height: Default::default(),
            align_x: txt::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: txt::Shaping::Advanced,
            wrapping: txt::Wrapping::None,
        });
        let index = |x: f32| {
            self.line.floor_char_boundary(
                paragraph
                    .hit_test(Point::new(x.max(0.), self.size * 0.5))
                    .map_or(self.line.len(), |hit| hit.cursor())
                    .min(self.line.len()),
            )
        };
        (index(x), index(x - self.size * 0.28))
    }
}
impl Widget<Msg, Theme, Renderer> for Hit<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(
        &mut self,
        _: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let Some(p) = cursor.position_over(b).filter(|p| viewport.contains(*p)) else {
            return;
        };
        let press = match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(
                btn @ (mouse::Button::Left | mouse::Button::Right),
            )) => Some(*btn == mouse::Button::Right),
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if self.dragging => None,
            _ => return,
        };
        let (column, at) = self.at(p.x - b.x, b.size());
        let pos = Pos(self.row, column);
        let point = Point::new(p.x - self.offset.x, p.y - self.offset.y);
        shell.publish(msg(if let Some(right) = press {
            Action::Press(self.second, pos, at, point, right)
        } else {
            Action::Move(self.second, pos)
        }));
        shell.capture_event();
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}
impl App {
    pub(super) fn find_option(
        &self,
        label: &'static str,
        key: &'static str,
        option: OptionKey,
        on: bool,
    ) -> Element<'_, Msg> {
        iced::widget::tooltip(
            button(text(label).size(13))
                .padding(6)
                .style(if on {
                    button::primary
                } else {
                    design::secondary
                })
                .on_press(msg(Action::Flag(option))),
            text(self.tr(key)).size(13),
            iced::widget::tooltip::Position::Bottom,
        )
        .style(design::panel)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_drag_and_double_click_find() {
        let mut app = App::new();
        app.page = Explore;
        app.explorer.source = Some(Arc::new(
            Source::new("x имя\nabc_def end\nимя".into()).unwrap(),
        ));
        let click = |p: Pos, right| Action::Press(false, p, p.1, Point::new(50., 20.), right);
        let _ = app.selection_event(click(Pos(1, 3), false));
        let _ = app.selection_event(Action::Move(false, Pos(0, 2)));
        let _ = app.selection_event(Action::Release);
        assert_eq!(app.explorer.selected_text().as_deref(), Some("имя\nabc"));
        let _ = app.selection_event(click(Pos(0, 4), true));
        assert!(app.context_open());
        assert_eq!(app.explorer.selected_text().as_deref(), Some("имя\nabc"));
        let _ = app.explorer_event(Event::Work(work::Action::Escape));
        assert!(!app.context_open());
        app.explorer.selection.clear();
        for _ in 0..2 {
            let _ = app.selection_event(click(Pos(0, 4), false));
            let _ = app.selection_event(Action::Release);
        }
        assert_eq!(app.explorer.selected_text().as_deref(), Some("имя"));
        let _ = app.selection_event(Action::Find);
        assert_eq!(app.explorer.find, "имя");
        assert_eq!(app.explorer.matches, [0, 2]);
        let _ = app.explorer_event(Event::Find("имя\nabc".into()));
        assert_eq!(app.explorer.matches, [0]);
    }
    #[test]
    fn search_flags_and_invalid_pattern() {
        let mut e = Explorer {
            source: Some(Arc::new(
                Source::new("foo\nFoo\nfood\nfoo1".into()).unwrap(),
            )),
            find: "foo".into(),
            ..Default::default()
        };
        e.search();
        assert_eq!(e.matches, [0, 1, 2, 3]);
        e.options.word = true;
        e.search();
        assert_eq!(e.matches, [0, 1]);
        e.options.case = true;
        e.search();
        assert_eq!(e.matches, [0]);
        e.options.regex = true;
        e.find = r"foo\d".into();
        e.search();
        assert_eq!(e.matches, [3]);
        e.find = "[".into();
        e.search();
        assert!(e.options.invalid && e.matches.is_empty());
    }
}
