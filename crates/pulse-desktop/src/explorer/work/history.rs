use super::*;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

// Share a complete base across nearby revisions. Both slices meet at UTF-8
// boundaries; a large replacement starts a new base instead of retaining both.
struct Revision {
    base: Arc<str>,
    start: usize,
    end: usize,
    middle: String,
}
impl Revision {
    fn new(text: String, previous: Option<&Revision>) -> Self {
        if let Some(old) = previous {
            let base = &old.base;
            let same = base
                .as_bytes()
                .iter()
                .zip(text.as_bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let start = base.floor_char_boundary(same);
            let tail = base.as_bytes()[start..]
                .iter()
                .rev()
                .zip(text.as_bytes()[start..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            let end = base.ceil_char_boundary(base.len() - tail);
            let middle = &text[start..text.len() - (base.len() - end)];
            if middle.len() <= text.len() / 2 && base.len() <= text.len().saturating_mul(2) {
                return Self {
                    base: Arc::clone(base),
                    start,
                    end,
                    middle: middle.to_owned(),
                };
            }
        }
        Self {
            base: Arc::from(text),
            start: 0,
            end: 0,
            middle: String::new(),
        }
    }
    fn restore(&self) -> String {
        [
            &self.base[..self.start],
            &self.middle,
            &self.base[self.end..],
        ]
        .concat()
    }
}
struct Step {
    class: usize,
    redo: bool,
    text: Revision,
    cursor: Cursor,
}

#[derive(Default)]
pub(super) struct History {
    steps: VecDeque<Step>,
    typing: Option<(usize, Instant)>,
}

impl History {
    pub(super) fn forget(&mut self, id: usize) {
        self.steps.retain(|s| s.class != id);
        self.typing = None;
    }
    pub(super) fn pause(&mut self) {
        self.typing = None
    }
    // Keep one shared budget across tabs. Never split a single undo operation.
    fn push(&mut self, class: usize, redo: bool, editor: &text_editor::Content) {
        let prev = self
            .steps
            .iter()
            .rev()
            .find(|step| step.class == class)
            .map(|step| &step.text);
        let text = Revision::new(editor.text(), prev);
        self.steps.push_back(Step {
            class,
            redo,
            text,
            cursor: editor.cursor(),
        });
        while self.steps.len() > 1
            && (self.steps.len() > 128 || self.retained_bytes() > 64 * 1024 * 1024)
        {
            self.steps.pop_front();
        }
    }
    fn retained_bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        self.steps
            .iter()
            .map(|s| {
                s.text.middle.capacity()
                    + if seen.insert(s.text.base.as_ptr()) {
                        s.text.base.len()
                    } else {
                        0
                    }
            })
            .sum()
    }
    pub(super) fn record(&mut self, class: usize, editor: &text_editor::Content, typing: bool) {
        let merge = typing
            && self
                .typing
                .is_some_and(|(id, t)| id == class && t.elapsed() < Duration::from_millis(650));
        self.typing = typing.then(|| (class, Instant::now()));
        if !merge {
            self.steps.retain(|s| s.class != class || !s.redo);
            self.push(class, false, editor);
        }
    }
    pub(super) fn index(&self, id: usize, redo: bool) -> Option<usize> {
        self.steps
            .iter()
            .rposition(|s| s.class == id && s.redo == redo)
    }
}

impl Explorer {
    pub(in crate::explorer) fn editor_action(&mut self, action: text_editor::Action) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        self.work.reset_match();
        if action.is_edit() {
            let typing = matches!(action,text_editor::Action::Edit(text_editor::Edit::Insert(c)) if !c.is_whitespace());
            self.work
                .history
                .record(self.selected.unwrap_or_default(), editor, typing);
            self.review.invalidate(true);
            self.dirty = true;
        } else {
            self.work.history.pause();
        }
        editor.perform(action);
    }
    pub(in crate::explorer) fn replace_lines(
        &mut self,
        first: usize,
        stop: text_editor::Position,
        replacement: String,
    ) {
        let editor = self.editor.as_mut().unwrap();
        self.work
            .history
            .record(self.selected.unwrap_or_default(), editor, false);
        self.work.reset_match();
        self.review.invalidate(true);
        self.dirty = true;
        editor.move_to(text_editor::Cursor {
            position: stop,
            selection: Some(text_editor::Position {
                line: first,
                column: 0,
            }),
        });
        editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(
            Arc::new(replacement),
        )));
    }
    pub(in crate::explorer) fn travel(&mut self, redo: bool) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let id = self.selected.unwrap_or_default();
        let Some(n) = self.work.history.index(id, redo) else {
            return;
        };
        let step = self.work.history.steps.remove(n).unwrap();
        self.work.history.pause();
        self.work.history.push(id, !redo, editor);
        self.review.invalidate(true);
        let text = step.text.restore();
        self.dirty = self
            .source
            .as_ref()
            .is_none_or(|source| source.text != text);
        *editor = text_editor::Content::with_text(&text);
        editor.move_to(step.cursor);
        self.work.reset_match();
    }
}

pub(in crate::explorer) fn binding(
    key: text_editor::KeyPress,
) -> Option<text_editor::Binding<Msg>> {
    use iced::keyboard::{Key, key::Named};
    if matches!(key.status, text_editor::Status::Focused { .. }) {
        use crate::explorer::lines::{self, Command::*};
        if key.modifiers.control()
            && matches!(
                key.key.as_ref(),
                Key::Named(Named::Space) | Key::Character(" ")
            )
        {
            return Some(text_editor::Binding::Custom(Msg::Explorer(
                Event::Complete(None),
            )));
        }
        let cmd = match key.key.as_ref() {
            Key::Named(Named::Enter) if key.modifiers.is_empty() => Some(Newline),
            Key::Named(Named::ArrowUp) if key.modifiers.alt() && !key.modifiers.command() => {
                Some(Up)
            }
            Key::Named(Named::ArrowDown) if key.modifiers.alt() && !key.modifiers.command() => {
                Some(Down)
            }
            Key::Character("/") if key.modifiers.command() => Some(Comment),
            Key::Character("d" | "D") if key.modifiers.command() => Some(Duplicate),
            _ => None,
        };
        if let Some(cmd) = cmd {
            return Some(text_editor::Binding::Custom(lines::msg(cmd)));
        }
    }
    if matches!(key.status, text_editor::Status::Focused { .. })
        && key.modifiers.command()
        && !key.modifiers.alt()
        && let Key::Character(c) = key.key.as_ref()
    {
        if c.eq_ignore_ascii_case("z") {
            return Some(text_editor::Binding::Custom(msg(Action::Travel(
                key.modifiers.shift(),
            ))));
        }
        if c.eq_ignore_ascii_case("y") {
            return Some(text_editor::Binding::Custom(msg(Action::Travel(true))));
        }
    }
    text_editor::Binding::from_key_press(key)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_revision_boundaries() {
        let first = Revision::new("abcd☁️efgh🚀".to_string(), None);
        for s in [
            "abcd☀️efgh🚀",
            "Zabcd☁️efgh🚀",
            "abcd☁️efgh",
            "abcd☁️efgh🚀!",
            "",
            "a",
            "abcd☁️efgh🚀",
        ] {
            let r = Revision::new(s.to_owned(), Some(&first));
            assert_eq!(r.restore(), s);
        }
    }
    #[test]
    fn small_edits_share_large_class_storage() {
        let original = "a".repeat(1024 * 1024);
        let mut h = History::default();
        for i in 0..32 {
            let text = format!("{original}{i:02}");
            let prev = h.steps.back().map(|s| &s.text);
            let r = Revision::new(text.clone(), prev);
            assert_eq!(r.restore(), text);
            h.steps.push_back(Step {
                class: 1,
                redo: false,
                text: r,
                cursor: Cursor {
                    position: text_editor::Position { line: 0, column: 0 },
                    selection: None,
                },
            });
        }
        let previous = 32 * (original.len() + 2);
        eprintln!(
            "32 revisions, full text bytes {previous}, shared text bytes {}",
            h.retained_bytes()
        );
        assert!(h.retained_bytes() < previous / 30);
    }
}
