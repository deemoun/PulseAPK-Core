mod dialog;
mod history;
use super::*;
use dialog::Dialog;
pub(super) use history::binding;
use iced::widget::{column, tooltip};
use serde::{Deserialize, Serialize};
use text_editor::{Cursor, Position as Pos};

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Tab {
    pub id: usize,
    #[serde(default)]
    pub pinned: bool,
    row: usize,
    #[serde(default)]
    column: usize,
    pub java: bool,
    pub split: bool,
    editing: bool,
    find: String,
}
#[derive(Default)]
pub(super) struct Workspace {
    pub tabs: Vec<Tab>,
    pub(super) separate: bool,
    history: history::History,
    dialog: Option<Dialog>,
    save_error: Option<String>,
    drag: Option<usize>,
    target: Option<usize>,
    clicked: Option<(usize, std::time::Instant)>,
    pub full: bool,
    go: Option<String>,
    replace: bool,
    query: String,
    with: String,
    last: Option<(usize, usize)>,
    count: Option<usize>,
}
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Separate(usize),
    Pin(usize),
    CloseGroup(usize, bool),
    Close(usize),
    Travel(bool),
    Resolve(bool),
    Press(usize),
    Hover(usize),
    Leave(usize),
    Drop(usize),
    CancelDrag,
    CommitAll,
    CloseCurrent,
    Next(bool),
    Full,
    Escape,
    Go,
    Number(String),
    Jump,
    Replace,
    Query(String),
    With(String),
    Find(bool),
    Apply(bool),
}
pub(crate) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Work(a))
}
fn pos(text: &str, offset: usize) -> Pos {
    let prefix = &text[..offset];
    Pos {
        line: prefix.bytes().filter(|&b| b == b'\n').count(),
        column: prefix.rsplit('\n').next().unwrap_or("").len(),
    }
}
fn next_match(
    text: &str,
    needle: &str,
    last: Option<(usize, usize)>,
    back: bool,
) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    let offset = if back {
        let start = last.map_or(text.len(), |p| p.0);
        text.get(..start)
            .and_then(|s| s.rfind(needle))
            .or_else(|| text.rfind(needle))?
    } else {
        let start = last.map_or(0, |p| p.1);
        text.get(start..)
            .and_then(|s| s.find(needle))
            .map(|i| i + start)
            .or_else(|| text.find(needle))?
    };
    Some((offset, offset + needle.len()))
}
impl Workspace {
    pub fn reset_panel(&mut self) {
        self.replace = false;
        self.go = None;
        self.reset_match()
    }
    pub fn reset_match(&mut self) {
        self.last = None;
        self.count = None
    }
}
impl Explorer {
    pub(crate) fn dragging_tab(&self) -> bool {
        self.work.drag.is_some()
    }
    pub(crate) fn has_code(&self) -> bool {
        self.index.as_ref().is_some_and(|i| !i.classes.is_empty())
    }
    pub(crate) fn fullscreen(&self) -> bool {
        self.work.full
    }
    pub(super) fn tab_state(&self) -> Option<Tab> {
        self.source.as_ref()?;
        Some(Tab {
            id: self.selected?,
            pinned: self
                .work
                .tabs
                .iter()
                .any(|t| Some(t.id) == self.selected && t.pinned),
            column: self
                .editor
                .as_ref()
                .map_or(0, |c| c.cursor().position.column),
            row: self.active_row(),
            java: self.java.is_some(),
            split: self.browser.split,
            editing: self.editor.is_some(),
            find: self.find.clone(),
        })
    }
    pub(super) fn remember_tab(&mut self) {
        if let Some(tab) = self.tab_state()
            && let Some(t) = self.work.tabs.iter_mut().find(|t| t.id == tab.id)
        {
            *t = tab
        }
    }
    pub(super) fn tab_scroll(&self, id: usize) -> Task<Msg> {
        let i = self
            .work
            .tabs
            .iter()
            .position(|t| t.id == id)
            .unwrap_or_default();
        let x = i as f32 / self.work.tabs.len().saturating_sub(1).max(1) as f32;
        operation::snap_to("open-classes", operation::RelativeOffset { x, y: 0. })
    }
    pub(super) fn open_tab(&mut self, id: usize) {
        self.work.history.pause();
        self.remember_tab();
        self.work.last = None;
        self.work.count = None;
        self.work.go = None;
        self.work.replace = false;
        if !self.work.tabs.iter().any(|t| t.id == id) {
            let fresh = Tab {
                id,
                java: self.prefer_java,
                split: self.browser.split,
                ..Default::default()
            };
            if !self.work.separate
                && let Some(tab) = self
                    .work
                    .tabs
                    .iter_mut()
                    .find(|t| Some(t.id) == self.selected && !t.pinned)
            {
                *tab = fresh;
            } else {
                self.work.tabs.push(fresh)
            }
        }
    }
    pub(super) fn resume_tab(&mut self, id: usize) -> Option<Task<Msg>> {
        let tab = self.work.tabs.iter().find(|t| t.id == id)?;
        let (editing, line, column) = (tab.editing, tab.row, tab.column);
        self.find = tab.find.clone();
        self.search();
        if editing && self.java.is_none() {
            self.edit(line);
            self.position_editor(line, column);
            return Some(Task::none());
        }
        if line == 0 && self.find.is_empty() {
            return None;
        }
        if self.matches.is_empty() {
            self.matches = vec![line.min(self.visible_source()?.rows.len().saturating_sub(1))];
            self.hit = 0
        } else {
            self.hit = self.matches.iter().position(|&n| n == line).unwrap_or(0)
        }
        Some(self.jump())
    }
    pub(super) fn end_typing(&mut self) {
        self.work.history.pause()
    }
    pub(super) fn forget_history(&mut self) {
        if let Some(id) = self.selected {
            self.work.history.forget(id)
        }
    }
    fn replace_action(&mut self, action: Action) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let w = &mut self.work;
        if w.query.is_empty() {
            return;
        }
        let s = editor.text();
        w.count = Some(s.matches(&w.query).count());
        if w.count == Some(0) {
            w.last = None;
            return;
        }
        if matches!(action, Action::Apply(true)) {
            if w.query != w.with {
                w.preview(&s, w.count.unwrap_or_default());
            }
            return;
        }
        if matches!(action, Action::Apply(false) | Action::CommitAll) {
            let count = if matches!(action, Action::CommitAll) {
                w.count.unwrap_or_default()
            } else {
                1
            };
            if s.len()
                .saturating_add(count.saturating_mul(w.with.len().saturating_sub(w.query.len())))
                > 32 * 1024 * 1024
            {
                self.tools.message = Some("Smali size limit (32 MiB)".into());
                return;
            }
        }
        if matches!(action, Action::CommitAll) {
            let result = s.replace(&w.query, &w.with);
            if result != s {
                w.history
                    .record(self.selected.unwrap_or_default(), editor, false);
                w.count = Some(result.matches(&w.query).count());
                editor.perform(text_editor::Action::SelectAll);
                editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(result),
                )));
                self.review.invalidate(true);
                self.dirty = true;
            }
            w.last = None;
            return;
        }
        let found = if matches!(action, Action::Apply(false))
            && w.last.is_some_and(|(a, b)| s.get(a..b) == Some(&w.query))
        {
            w.last
        } else {
            next_match(&s, &w.query, w.last, matches!(action, Action::Find(true)))
        };
        if let Some((a, b)) = found {
            w.history.pause();
            if matches!(action, Action::Apply(false)) && w.query != w.with {
                w.history
                    .record(self.selected.unwrap_or_default(), editor, false);
            }
            editor.move_to(Cursor {
                position: pos(&s, b),
                selection: Some(pos(&s, a)),
            });
            if matches!(action, Action::Apply(false)) && w.query != w.with {
                editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(w.with.clone()),
                )));
                self.review.invalidate(true);
                self.dirty = true;
                w.last = Some((a, a + w.with.len()));
                let updated = editor.text();
                w.count = Some(updated.matches(&w.query).count());
                if let Some((a, b)) = next_match(&updated, &w.query, w.last, false) {
                    editor.move_to(Cursor {
                        position: pos(&updated, b),
                        selection: Some(pos(&updated, a)),
                    });
                    w.last = Some((a, b))
                }
            } else {
                w.last = found
            }
        }
    }
    fn line_count(&self) -> usize {
        self.editor.as_ref().map_or_else(
            || self.visible_source().map_or(0, |s| s.rows.len()),
            |ed| ed.line_count(),
        )
    }
}
impl App {
    pub(super) fn work_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let e = &mut self.explorer;
        if e.work.dialog.is_some() {
            if !matches!(a, Escape | Resolve(_)) {
                return Task::none();
            }
            let dialog = e.work.dialog.take();
            e.work.save_error = None;
            match (dialog, a) {
                (
                    Some(pending @ (Dialog::Quit | Dialog::Close(_) | Dialog::Group(..))),
                    Resolve(save),
                ) => {
                    let close = match pending {
                        Dialog::Quit => CloseCurrent,
                        Dialog::Close(id) if Some(id) == e.selected => Close(id),
                        Dialog::Group(id, right) => CloseGroup(id, right),
                        _ => return Task::none(),
                    };
                    if save && !self.save_editor() {
                        self.explorer.work.dialog = Some(pending);
                        self.explorer.work.save_error = Some(self.status.clone());
                        return Task::none();
                    }
                    if !save
                        && let Some(dir) = self.session.as_deref()
                        && let Err(err) = self.explorer.clear_draft(dir)
                    {
                        self.explorer.work.dialog = Some(pending);
                        self.explorer.work.save_error = Some(err.to_string());
                        return Task::none();
                    }
                    self.explorer.dirty = false;
                    if matches!(pending, Dialog::Quit) {
                        return self.update(Msg::Close);
                    }
                    return self.work_event(close);
                }
                (Some(Dialog::Replace { .. }), Resolve(true)) => e.replace_action(CommitAll),
                _ => (),
            }
            return Task::none();
        }
        match a {
            Separate(id) => {
                e.work.separate = true;
                let task = self.explorer_event(Event::Select(id));
                self.explorer.work.separate = false;
                return task;
            }
            Pin(id) => {
                if let Some(tab) = e.work.tabs.iter_mut().find(|t| t.id == id) {
                    tab.pinned = !tab.pinned
                }
            }
            CloseGroup(id, right) => {
                let Some(pos) = e.work.tabs.iter().position(|t| t.id == id) else {
                    return Task::none();
                };
                let remove: Vec<_> = e
                    .work
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| t.id != id && !t.pinned && (!right || *i > pos))
                    .map(|(_, t)| t.id)
                    .collect();
                if e.selected.is_some_and(|n| remove.contains(&n)) && e.dirty {
                    e.work.dialog = Some(Dialog::Group(id, right));
                    e.browser.ctrl = false;
                    return Task::none();
                }
                for &n in &remove {
                    e.work.history.forget(n);
                }
                let active = e.selected.is_some_and(|n| remove.contains(&n));
                e.work.tabs.retain(|t| !remove.contains(&t.id));
                if active {
                    return self.explorer_event(Event::Select(id));
                }
            }
            Travel(redo) => {
                e.travel(redo);
                return operation::focus("smali-editor");
            }
            Press(id) => {
                let now = std::time::Instant::now();
                if e.work
                    .clicked
                    .is_some_and(|(i, t)| i == id && t.elapsed() < Duration::from_millis(480))
                    && let Some(tab) = e.work.tabs.iter_mut().find(|t| t.id == id)
                {
                    tab.pinned = true;
                }
                e.work.clicked = Some((id, now));
                e.work.drag = Some(id);
                e.work.target = Some(id)
            }
            Hover(id) => e.work.target = Some(id),
            Leave(id) if e.work.target == Some(id) => e.work.target = None,
            CancelDrag | Escape if e.work.drag.is_some() => {
                e.work.drag = None;
                e.work.target = None
            }
            Drop(id) => {
                e.work.target = None;
                if let Some(from) = e.work.drag.take() {
                    if from == id {
                        if e.selected != Some(id) {
                            return self.explorer_event(Event::Select(id));
                        }
                    } else if let (Some(i), Some(j)) = (
                        e.work.tabs.iter().position(|t| t.id == from),
                        e.work.tabs.iter().position(|t| t.id == id),
                    ) {
                        let tab = e.work.tabs.remove(i);
                        e.work.tabs.insert(j, tab);
                        return e.tab_scroll(from);
                    }
                }
            }
            Escape if e.work.go.is_some() || e.work.replace => {
                e.work.go = None;
                e.work.replace = false
            }
            Full | Escape
                if e.work.full || (matches!(a, Full) && e.has_code() && e.selected.is_some()) =>
            {
                e.work.full = !e.work.full;
            }
            CloseCurrent => {
                if let Some(id) = e.selected {
                    return self.work_event(Close(id));
                }
            }
            Close(id) => {
                let Some(n) = e.work.tabs.iter().position(|t| t.id == id) else {
                    return Task::none();
                };
                if e.selected == Some(id) && e.dirty {
                    e.work.dialog = Some(Dialog::Close(id));
                    e.browser.ctrl = false;
                    return Task::none();
                }
                e.work.history.forget(id);
                if e.selected != Some(id) {
                    e.work.tabs.remove(n);
                    return Task::none();
                }
                if !self.save_editor() {
                    return Task::none();
                }
                let e = &mut self.explorer;
                e.work.tabs.remove(n);
                if !e.work.tabs.is_empty() {
                    let next = e.work.tabs[n.min(e.work.tabs.len() - 1)].id;
                    return self.explorer_event(Event::Select(next));
                }
                e.review.invalidate(false);
                e.selected = None;
                e.editor = None;
                e.java = None;
                e.source = None;
                e.original = None;
                e.browser.other = None;
                e.browser.outline.clear();
                e.matches.clear();
                if !e.work.full {
                    return Task::none();
                }
                e.work.full = false;
            }
            Next(back) => {
                if let Some(i) = e.work.tabs.iter().position(|t| Some(t.id) == e.selected) {
                    let count = e.work.tabs.len();
                    let id = e.work.tabs[(i + if back { count - 1 } else { 1 }) % count].id;
                    return self.explorer_event(Event::Select(id));
                }
            }
            Go if e.source.is_some() => {
                e.work.go = Some(String::new());
                e.work.reset_match();
                return operation::focus("go-line");
            }
            Number(n) => e.work.go = Some(n),
            Jump => {
                let Some(n) = e
                    .work
                    .go
                    .as_ref()
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .filter(|&n| n > 0 && n <= e.line_count())
                else {
                    return Task::none();
                };
                e.remember();
                e.work.go = None;
                if let Some(ed) = &mut e.editor {
                    ed.move_to(Cursor {
                        position: Pos {
                            line: n - 1,
                            column: 0,
                        },
                        selection: None,
                    });
                    return operation::focus("smali-editor");
                }
                e.find.clear();
                return e.focus_line(n - 1);
            }
            Replace if e.java.is_none() && e.source.is_some() => {
                if e.editor.is_none() {
                    if !e
                        .selected
                        .is_some_and(|id| e.index.as_ref().is_some_and(|i| i.editable(id)))
                    {
                        return Task::none();
                    }
                    e.browser.other = None;
                    e.browser.split = false;
                    e.edit(e.active_row());
                }
                e.work.replace = !e.work.replace;
                if e.work.replace {
                    if !e.find.is_empty() {
                        e.work.query = e.find.clone();
                    }
                    e.work.last = None;
                    e.work.count = None;
                    return operation::focus("edit-query");
                }
            }
            Query(s) => {
                e.work.query = s;
                e.work.last = None;
                e.work.count = None
            }
            With(s) => e.work.with = s,
            Find(_) | Apply(_) => {
                e.replace_action(a);
                if e.work.dialog.is_some() {
                    e.browser.ctrl = false;
                }
            }
            _ => (),
        }
        Task::none()
    }
    pub(super) fn work_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let index = e.index.as_ref().unwrap();
        let mut tabs = iced::widget::row![].spacing(4);
        for t in &e.work.tabs {
            let Some(class) = index.classes.get(t.id) else {
                continue;
            };
            let active = e.selected == Some(t.id);
            let name = class.name.rsplit('.').next().unwrap_or_default();
            let label = format!(
                "{}{}",
                if active && e.dirty {
                    "● "
                } else if e.edits.contains_key(&t.id) {
                    "◆ "
                } else {
                    ""
                },
                format_args!(
                    "{}{}",
                    if t.pinned { "⚑ " } else { "" },
                    short(name, if t.pinned { 14 } else { 17 })
                )
            );
            let id = t.id;
            let dragging = e.work.drag == Some(id);
            let hover = e.work.target == Some(id);
            let target = hover && e.work.drag.is_some() && !dragging;
            let label = container(
                text(label)
                    .style(move |t: &Theme| {
                        if active && e.dirty {
                            iced::widget::text::Style {
                                color: Some(if t.extended_palette().is_dark {
                                    iced::color!(0xffdb92)
                                } else {
                                    iced::color!(0x774000)
                                }),
                            }
                        } else {
                            Default::default()
                        }
                    })
                    .font(if active { design::MEDIUM } else { design::UI })
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(137)
            .center_y(30)
            .padding([0, 9])
            .clip(true);
            let label = iced::widget::mouse_area(label)
                .on_press(msg(Action::Press(id)))
                .interaction(if e.work.drag.is_some() {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Pointer
                });
            let tab = container(
                iced::widget::row![
                    tooltip(
                        label,
                        container(
                            text(if active && e.dirty {
                                format!("{} · {}", self.tr("UnsavedCode"), class.name)
                            } else {
                                class.name.clone()
                            })
                            .size(13)
                        )
                        .max_width(500)
                        .padding(6)
                        .style(design::panel),
                        tooltip::Position::Bottom
                    ),
                    design::tool(
                        design::CLOSE,
                        if active {
                            self.command_hint("CloseTab")
                        } else {
                            self.tr("CloseTab").into()
                        },
                        Some(msg(Action::Close(id)))
                    )
                ]
                .align_y(iced::Center),
            )
            .style(move |theme| design::code_tab(theme, active, hover, dragging, target));
            tabs = tabs.push(
                iced::widget::mouse_area(tab)
                    .on_right_press(crate::palette::open(crate::palette::Mode::Tab(id)))
                    .on_enter(msg(Action::Hover(id)))
                    .on_exit(msg(Action::Leave(id)))
                    .on_release(msg(Action::Drop(id))),
            );
        }
        let mut history = iced::widget::row![].spacing(2);
        if e.editor.is_some() {
            for (redo, icon, label) in [
                (false, "M9 5L3 11l6 6M3 11h11a7 7 0 0 1 7 7", "UndoEdit"),
                (true, "M15 5l6 6-6 6M21 11H10a7 7 0 0 0-7 7", "RedoEdit"),
            ] {
                let enabled = e
                    .work
                    .history
                    .index(e.selected.unwrap_or_default(), redo)
                    .is_some();
                history = history.push(design::tool(
                    icon,
                    self.tr(label),
                    enabled.then_some(msg(Action::Travel(redo))),
                ));
            }
        }
        let mut body = column![
            iced::widget::row![
                archive::tab_strip(
                    scrollable(tabs.padding([3, 4]))
                        .direction(Direction::Horizontal(Default::default()))
                        .id("open-classes")
                        .width(Fill)
                        .height(44)
                        .into(),
                    e.dragging_tab()
                ),
                design::tool(
                    "M12 4v16M4 12h16",
                    self.tr("NewClassTab"),
                    Some(crate::palette::open(crate::palette::Mode::Classes))
                ),
                history,
                design::tool(
                    design::REPLACE,
                    self.command_hint("ReplaceText"),
                    (e.java.is_none() && e.source.is_some()).then_some(msg(Action::Replace))
                ),
                design::tool(
                    design::LINE_ICON,
                    self.command_hint("GoLine"),
                    e.source.is_some().then_some(msg(Action::Go))
                ),
                design::tool(
                    if e.work.full {
                        design::EXIT
                    } else {
                        design::FULL
                    },
                    self.tr("FullCode"),
                    e.selected.is_some().then_some(msg(Action::Full))
                )
            ]
            .align_y(iced::Center)
            .spacing(4)
        ]
        .spacing(5);
        if let Some(value) = &e.work.go {
            let n = e.line_count();
            let valid = value.trim().parse::<usize>().is_ok_and(|i| i > 0 && i <= n);
            body = body.push(
                iced::widget::row![
                    text(self.tr("GoLine")).size(13),
                    self.clearable(&format!("1 – {n}"), value)
                        .id("go-line")
                        .width(150)
                        .on_input(|s| msg(Action::Number(s)))
                        .on_submit(msg(Action::Jump)),
                    button("↵").on_press_maybe(valid.then_some(msg(Action::Jump))),
                    button("×").on_press(msg(Action::Escape))
                ]
                .spacing(6)
                .align_y(iced::Center),
            );
        }
        if e.work.replace && e.editor.is_some() {
            let enabled = !e.work.query.is_empty();
            body = body.push(
                iced::widget::row![
                    self.clearable(self.tr("FindCode"), &e.work.query)
                        .id("edit-query")
                        .on_input(|q| msg(Action::Query(q)))
                        .on_submit(msg(Action::Find(false))),
                    text(e.work.count.map(|n| n.to_string()).unwrap_or_default()).size(13),
                    button("↑")
                        .style(design::secondary)
                        .on_press(msg(Action::Find(true))),
                    button("↓")
                        .style(design::secondary)
                        .on_press(msg(Action::Find(false))),
                    self.clearable(self.tr("ReplaceText"), &e.work.with)
                        .on_input(|s| msg(Action::With(s)))
                        .on_submit(msg(Action::Apply(false))),
                    button(text(self.tr("ReplaceText")).size(13))
                        .on_press_maybe(enabled.then_some(msg(Action::Apply(false)))),
                    button(text(self.tr("ReplaceAll")).size(13))
                        .on_press_maybe(enabled.then_some(msg(Action::Apply(true)))),
                    button("×").on_press(msg(Action::Escape))
                ]
                .spacing(5)
                .align_y(iced::Center),
            )
        }
        body.into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replace_unicode_and_wrap() {
        let mut app = App::new();
        app.explorer.editor = Some(text_editor::Content::with_text("Привет мир\nмир мир"));
        let e = &mut app.explorer;
        e.work.query = "мир".into();
        e.work.with = "☀".into();
        e.replace_action(Action::Find(false));
        assert_eq!(
            e.editor.as_ref().unwrap().selection().as_deref(),
            Some("мир")
        );
        e.replace_action(Action::Apply(false));
        assert_eq!(e.editor.as_ref().unwrap().text(), "Привет ☀\nмир мир");
        e.replace_action(Action::Apply(true));
        assert_eq!(e.editor.as_ref().unwrap().text(), "Привет ☀\nмир мир");
        let _ = app.work_event(Action::Resolve(true));
        let e = &mut app.explorer;
        assert_eq!(e.editor.as_ref().unwrap().text(), "Привет ☀\n☀ ☀");
        assert!(e.dirty);
        assert_eq!(next_match("aaa", "a", Some((2, 3)), false), Some((0, 1)));
        assert_eq!(next_match("aaa", "a", Some((0, 1)), true), Some((2, 3)));
    }
    #[test]
    fn goto_reveals_folded_source() {
        let mut app = App::new();
        let e = &mut app.explorer;
        e.source = Some(Arc::new(
            Source::new(".method public f()V\n   .line 4\n   return-void\n.end method".into())
                .unwrap(),
        ));
        e.relayout(true);
        let _ = e.layout_event(layout::Change::All(true));
        let _ = app.work_event(Action::Number("3".into()));
        let _ = app.work_event(Action::Jump);
        assert_eq!(app.explorer.matches, [2]);
        assert!(app.explorer.layout.folded.is_empty());
        let _ = app.work_event(Action::Number("99".into()));
        let _ = app.work_event(Action::Jump);
        assert_eq!(app.explorer.matches, [2]);
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    fn editor() -> App {
        let mut app = App::new();
        let e = &mut app.explorer;
        e.source = Some(Arc::new(Source::new("hello мир".into()).unwrap()));
        e.selected = Some(3);
        e.work.tabs.push(Tab {
            id: 3,
            ..Tab::default()
        });
        e.edit(0);
        app
    }
    fn contents(app: &App) -> String {
        app.explorer.editor.as_ref().unwrap().text()
    }
    fn insert(app: &mut App, c: char) {
        app.explorer
            .editor_action(text_editor::Action::Edit(text_editor::Edit::Insert(c)));
    }
    #[test]
    fn undo_group_redo_and_branch() {
        let mut app = editor();
        insert(&mut app, 'ю');
        insert(&mut app, 'Я');
        let after = contents(&app);
        assert_ne!(after, "hello мир");
        let _ = app.work_event(Action::Travel(false));
        assert_eq!(contents(&app), "hello мир");
        assert!(!app.explorer.dirty);
        let _ = app.work_event(Action::Travel(true));
        assert_eq!(contents(&app), after);
        let _ = app.work_event(Action::Travel(false));
        insert(&mut app, 'x');
        let _ = app.work_event(Action::Travel(true));
        assert_eq!(contents(&app), "xhello мир");
    }
    #[test]
    fn preview_cancel_then_apply_and_undo() {
        let mut app = editor();
        for a in [
            Action::Query("l".into()),
            Action::With("👋".into()),
            Action::Apply(true),
        ] {
            let _ = app.work_event(a);
        }
        assert!(
            matches!(&app.explorer.work.dialog,Some(Dialog::Replace{count:2,samples}) if samples[0].0==1)
        );
        let _ = app.view();
        let _ = app.work_event(Action::Escape);
        assert_eq!(contents(&app), "hello мир");
        assert!(!app.explorer.dirty);
        let _ = app.work_event(Action::Apply(true));
        let _ = app.work_event(Action::Resolve(true));
        assert_eq!(contents(&app), "he👋👋o мир");
        let _ = app.work_event(Action::Travel(false));
        assert_eq!(contents(&app), "hello мир");
    }
    #[test]
    fn dirty_window_close_does_not_discard_on_cancel() {
        let mut app = editor();
        app.session = None;
        insert(&mut app, '!');
        let _ = app.update(Msg::Close);
        assert!(app.work_prompt() && app.explorer.dirty);
        let _ = app.work_event(Action::Escape);
        assert!(app.explorer.dirty && !app.work_prompt());
        let _ = app.update(Msg::Close);
        let _ = app.work_event(Action::Resolve(false));
        assert!(!app.explorer.dirty && !app.work_prompt());
    }
    #[test]
    fn dirty_close_cancel_failed_save_and_discard() {
        let mut app = editor();
        insert(&mut app, '!');
        let _ = app.work_event(Action::CloseCurrent);
        assert!(app.work_prompt());
        let _ = app.view();
        let _ = app.work_event(Action::Escape);
        assert!(!app.work_prompt());
        assert_eq!(contents(&app), "!hello мир");
        let _ = app.work_event(Action::Close(3));
        app.session = None;
        let _ = app.work_event(Action::Resolve(true));
        assert!(app.work_prompt());
        assert!(app.explorer.dirty);
        let _ = app.work_event(Action::Resolve(false));
        assert!(app.explorer.work.tabs.is_empty());
        assert!(app.explorer.editor.is_none());
        assert!(!app.explorer.dirty);
    }
    #[test]
    fn reorder_keeps_dirty_editor_and_cancel_does_nothing() {
        let mut app = editor();
        insert(&mut app, '!');
        for id in [4, 5] {
            app.explorer.work.tabs.push(Tab {
                id,
                ..Tab::default()
            });
        }
        for a in [
            Action::Press(3),
            Action::Hover(5),
            Action::Drop(5),
            Action::Press(5),
            Action::CancelDrag,
            Action::Drop(4),
        ] {
            let _ = app.work_event(a);
        }
        assert_eq!(
            app.explorer
                .work
                .tabs
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            [4, 5, 3]
        );
        assert_eq!(app.explorer.selected, Some(3));
        assert!(app.explorer.dirty);
        assert_eq!(contents(&app), "!hello мир");
    }
    #[test]
    fn trackpad_accumulates_and_resets() {
        let mut app = editor();
        use browser::Action::*;
        for a in [
            Control(true),
            Wheel(18.),
            Control(false),
            Control(true),
            Wheel(20.),
        ] {
            let _ = app.browse(a);
        }
        assert_eq!(app.explorer.browser.zoom, 0);
        let _ = app.browse(Wheel(12.));
        assert_eq!(app.explorer.browser.zoom, 1);
    }
}

impl Explorer {
    pub(crate) fn class_ids(&self, q: &str) -> Vec<usize> {
        let Some(index) = &self.index else {
            return vec![];
        };
        if q.is_empty() {
            return (0..index.classes.len()).collect();
        }
        let needle = q
            .strip_prefix('l')
            .and_then(|n| n.strip_suffix(';'))
            .unwrap_or(q)
            .replace('/', ".");
        let mut ranked: [Vec<usize>; 4] = Default::default();
        for (id, c) in index.classes.iter().enumerate() {
            let full = c.name.to_lowercase();
            let simple = full.rsplit('.').next().unwrap_or_default();
            let rank = if full == needle || simple == needle {
                0
            } else if simple.starts_with(&needle) {
                1
            } else if full.contains(&needle) {
                2
            } else {
                let mut chars = simple.chars();
                if needle.chars().count() < 2 || !needle.chars().all(|n| chars.any(|c| c == n)) {
                    continue;
                }
                3
            };
            ranked[rank].push(id);
        }
        ranked.into_iter().flatten().collect()
    }
    pub(crate) fn palette_commands(&self) -> Vec<(&'static str, Msg)> {
        let mut items = vec![];
        if self.index.is_some() && !self.working() {
            items.push((
                "CodeCompare",
                Msg::Explorer(Event::Tools(tools::Action::Compare)),
            ));
        }
        if self.source.is_none() {
            return items;
        }
        for (k, a) in [
            ("CopyClassName", review::Action::CopyClass),
            ("CopySignature", review::Action::CopySignature),
            ("RevertMethod", review::Action::Revert),
            ("CheckSmali", review::Action::Check),
            ("ProblemsPanel", review::Action::Problems),
            ("LocalDiff", review::Action::Diff),
        ] {
            items.push((k, review::msg(a)))
        }
        items.push(("CodeSplit", browser::msg(browser::Action::Split)));
        items.push(("CodeMap", extra::msg(extra::Action::ToggleMap)));
        items.push(("ExportJava", extra::msg(extra::Action::Export)));
        if !self.working() {
            items.push(("JavaAll", tools::msg(tools::Action::ExportAll)));
        }
        if self.java_map().is_some() {
            items.push(("JavaReports", browser::msg(browser::Action::Reports)));
            for (label, style) in [
                ("JavaReadable", pulse_dex::JavaStyle::Readable),
                ("JavaConservative", pulse_dex::JavaStyle::Conservative),
            ] {
                if self.java_style != style {
                    items.push((label, extra::msg(extra::Action::Style(style))))
                }
            }
        }
        if self.editor.is_none() {
            items.push(("FoldMethods", layout::msg(layout::Change::All(true))));
            items.push(("ExpandMethods", layout::msg(layout::Change::All(false))));
            if !self.tools.symbol.is_empty() && !self.working() {
                for (key, refs) in [("CodeDef", false), ("CodeRefs", true)] {
                    items.push((
                        key,
                        Msg::Explorer(Event::Tools(tools::Action::Lookup(refs))),
                    ));
                }
            }
        } else if let Some(id) = self.selected {
            use super::lines::Command::*;
            for (key, cmd) in [
                ("DuplicateLines", Duplicate),
                ("CommentLines", Comment),
                ("MoveUpLines", Up),
                ("MoveDownLines", Down),
            ] {
                items.push((key, super::lines::msg(cmd)))
            }
            for (key, redo) in [("UndoEdit", false), ("RedoEdit", true)] {
                if self.work.history.index(id, redo).is_some() {
                    items.push((key, msg(Action::Travel(redo))))
                }
            }
        }
        items
    }
    pub(crate) fn pinned(&self, id: usize) -> bool {
        self.work.tabs.iter().any(|t| t.id == id && t.pinned)
    }
    pub(crate) fn tab_name(&self, id: usize) -> &str {
        self.index
            .as_ref()
            .and_then(|i| i.classes.get(id))
            .map_or("", |c| &c.name)
    }
}

#[cfg(test)]
mod tab_tests {
    use super::*;
    #[test]
    fn reuse_and_pin_and_close_group() {
        let mut app = App::new();
        let e = &mut app.explorer;
        e.open_tab(1);
        e.selected = Some(1);
        e.open_tab(2);
        assert_eq!(e.work.tabs.len(), 1);
        assert_eq!(e.work.tabs[0].id, 2);
        e.selected = Some(2);
        let _ = app.work_event(Action::Pin(2));
        app.explorer.open_tab(3);
        assert_eq!(app.explorer.work.tabs.len(), 2);
        app.explorer.work.tabs.push(Tab {
            id: 4,
            ..Tab::default()
        });
        let _ = app.work_event(Action::CloseGroup(3, true));
        assert_eq!(app.explorer.work.tabs.len(), 2);
        let _ = app.work_event(Action::CloseGroup(3, false));
        assert!(app.explorer.pinned(2));
    }
}
