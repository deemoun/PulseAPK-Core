use super::*;
use iced::widget::{column, tooltip};
use serde::{Deserialize, Serialize};
use text_editor::{Cursor, Position as Pos};

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Tab {
    pub id: usize,
    row: usize,
    pub java: bool,
    pub split: bool,
    editing: bool,
    find: String,
}
#[derive(Default)]
pub(super) struct Workspace {
    pub tabs: Vec<Tab>,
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
    Close(usize),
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
        self.remember_tab();
        self.work.last = None;
        self.work.count = None;
        self.work.go = None;
        self.work.replace = false;
        if !self.work.tabs.iter().any(|t| t.id == id) {
            self.work.tabs.push(Tab {
                id,
                java: self.prefer_java,
                split: self.browser.split,
                ..Default::default()
            });
        }
    }
    pub(super) fn resume_tab(&mut self, id: usize) -> Option<Task<Msg>> {
        let tab = self.work.tabs.iter().find(|t| t.id == id)?;
        let (editing, line) = (tab.editing, tab.row);
        self.find = tab.find.clone();
        self.search();
        if editing && self.java.is_none() {
            self.edit(line);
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
        if matches!(action, Action::Apply(_)) {
            let count = if matches!(action, Action::Apply(true)) {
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
        if matches!(action, Action::Apply(true)) {
            let result = s.replace(&w.query, &w.with);
            if result != s {
                editor.perform(text_editor::Action::SelectAll);
                editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(result),
                )));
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
            editor.move_to(Cursor {
                position: pos(&s, b),
                selection: Some(pos(&s, a)),
            });
            if matches!(action, Action::Apply(false)) {
                editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(w.with.clone()),
                )));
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
        match a {
            Escape if e.work.go.is_some() || e.work.replace => {
                e.work.go = None;
                e.work.replace = false
            }
            Full | Escape
                if e.work.full || (matches!(a, Full) && e.has_code() && e.selected.is_some()) =>
            {
                e.work.full = !e.work.full;
                let mode = if e.work.full {
                    iced::window::Mode::Fullscreen
                } else {
                    iced::window::Mode::Windowed
                };
                return iced::window::oldest().and_then(move |id| iced::window::set_mode(id, mode));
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
                return iced::window::oldest()
                    .and_then(|id| iced::window::set_mode(id, iced::window::Mode::Windowed));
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
            Find(_) | Apply(_) => e.replace_action(a),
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
                short(name, 17)
            );
            let b = button(
                text(label)
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(137)
            .padding([6, 8])
            .on_press(Msg::Explorer(Event::Select(t.id)));
            tabs = tabs.push(
                iced::widget::row![
                    tooltip(
                        if active {
                            b
                        } else {
                            b.style(design::secondary)
                        },
                        container(text(&class.name).size(13))
                            .padding(6)
                            .style(design::panel),
                        tooltip::Position::Bottom
                    ),
                    design::tool(
                        design::CLOSE,
                        self.tr("CloseTab"),
                        Some(msg(Action::Close(t.id)))
                    )
                ]
                .align_y(iced::Center),
            )
        }
        let mut body = column![
            iced::widget::row![
                scrollable(tabs)
                    .direction(Direction::Horizontal(Default::default()))
                    .id("open-classes")
                    .width(Fill)
                    .height(40),
                design::tool(
                    design::REPLACE,
                    self.tr("ReplaceText"),
                    (e.java.is_none() && e.source.is_some()).then_some(msg(Action::Replace))
                ),
                design::tool(
                    design::LINE_ICON,
                    self.tr("GoLine"),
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
                    text_input(&format!("1 – {n}"), value)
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
                    text_input(self.tr("FindCode"), &e.work.query)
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
                    text_input(self.tr("ReplaceText"), &e.work.with)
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
