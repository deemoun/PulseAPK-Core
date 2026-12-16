use super::*;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

struct Step {
    class: usize,
    redo: bool,
    text: String,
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
        let text = editor.text();
        let mut bytes =
            self.steps.iter().map(|s| s.text.capacity()).sum::<usize>() + text.capacity();
        while (bytes > 64 * 1024 * 1024 || self.steps.len() >= 128) && !self.steps.is_empty() {
            bytes -= self.steps.pop_front().unwrap().text.capacity();
        }
        self.steps.push_back(Step {
            class,
            redo,
            text,
            cursor: editor.cursor(),
        });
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
    pub(super) fn travel(&mut self, redo: bool) {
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
        self.dirty = self
            .source
            .as_ref()
            .is_none_or(|source| source.text != step.text);
        *editor = text_editor::Content::with_text(&step.text);
        editor.move_to(step.cursor);
        self.work.reset_match();
    }
}

pub(in crate::explorer) fn binding(
    key: text_editor::KeyPress,
) -> Option<text_editor::Binding<Msg>> {
    use iced::keyboard::Key;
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
