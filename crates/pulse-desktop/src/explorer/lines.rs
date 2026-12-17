use super::*;
use text_editor::{Action as EditAction, Cursor, Edit, Position};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Command {
    Duplicate,
    Comment,
    Up,
    Down,
    Newline,
}
pub(crate) fn msg(action: Command) -> Msg {
    Msg::Explorer(Event::Lines(action))
}
impl Explorer {
    pub(super) fn edit_lines(&mut self, cmd: Command) {
        let Some(editor) = &self.editor else { return };
        let cursor = editor.cursor();
        let pos = cursor.position;
        let other = cursor.selection.unwrap_or(pos);
        let start = pos.line.min(other.line);
        let mut end = pos.line.max(other.line);
        let content = |i| editor.line(i).unwrap().text.into_owned();
        if matches!(cmd, Command::Newline) {
            let line = content(start);
            let column = if pos.line == other.line {
                pos.column.min(other.column)
            } else if start == pos.line {
                pos.column
            } else {
                other.column
            };
            let indent = (line.len() - line.trim_start().len()).min(column);
            self.editor_action(EditAction::Edit(Edit::Paste(Arc::new(format!(
                "\n{}",
                &line[..indent]
            )))));
            return;
        }
        // A selection ending at column zero does not include the following line.
        if end > start && [pos, other].iter().any(|p| p.line == end && p.column == 0) {
            end -= 1;
        }
        let mut block: Vec<_> = (start..=end).map(content).collect();
        let mut first = start;
        let mut last = end;
        let mut selected = start;
        match cmd {
            Command::Duplicate => {
                selected = end + 1;
                block.extend_from_within(..);
            }
            Command::Comment => {
                let remove = block
                    .iter()
                    .filter(|s| !s.trim().is_empty())
                    .all(|s| s.trim_start().starts_with('#'));
                for line in &mut block {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let indent = line.len() - line.trim_start().len();
                    if remove {
                        let n = if line[indent..].starts_with("# ") {
                            2
                        } else {
                            1
                        };
                        line.replace_range(indent..indent + n, "")
                    } else {
                        line.insert_str(indent, "# ")
                    }
                }
            }
            Command::Up if start > 0 => {
                first -= 1;
                selected -= 1;
                block.push(content(first));
            }
            Command::Down if end + 1 < editor.line_count() => {
                last += 1;
                selected += 1;
                block.insert(0, content(last));
            }
            _ => return,
        }
        let replacement = block.join("\n");
        if replacement == (first..=last).map(content).collect::<Vec<_>>().join("\n") {
            return;
        }
        let stop = Position {
            line: last,
            column: content(last).len(),
        };
        self.replace_lines(first, stop, replacement);
        let editor = self.editor.as_mut().unwrap();
        let line = selected + (end - start);
        let raw = editor.line(line).unwrap();
        let multi = cursor.selection.is_some();
        let column = if multi {
            raw.text.len()
        } else {
            raw.text.floor_char_boundary(pos.column.min(raw.text.len()))
        };
        drop(raw);
        editor.move_to(Cursor {
            position: Position { line, column },
            selection: multi.then_some(Position {
                line: selected,
                column: 0,
            }),
        });
    }
}
impl Explorer {
    pub(super) fn complete(&mut self, chosen: Option<String>) {
        self.suggestions.clear();
        let Some(ed) = &self.editor else { return };
        let cursor = ed.cursor();
        if cursor.selection.is_some() {
            return;
        }
        let Some(line) = ed.line(cursor.position.line) else {
            return;
        };
        let Some(left) = line.text.get(..cursor.position.column) else {
            return;
        };
        if left.trim_start().starts_with('#') || left.matches('"').count() % 2 != 0 {
            return;
        }
        let prefix = left
            .rsplit([' ', '\t', ',', '{', '}'])
            .next()
            .unwrap_or_default();
        let member = prefix.split_once("->");
        let mut options = std::collections::BTreeSet::new();
        let mut add = |s: &str| {
            if s.starts_with(prefix) && s != prefix && s.len() < 512 {
                options.insert(s.to_string());
            }
        };
        if member.is_none() {
            for s in ".class .super .method .end .field .locals .registers .line .param .annotation .catch .implements const const/4 const/16 const-string const-class move move-object move-result move-result-wide move-result-object move-exception new-instance new-array array-length return return-object return-void return-wide throw invoke-virtual invoke-static invoke-direct invoke-super invoke-interface if-eq if-ne if-eqz if-nez goto check-cast instance-of iget iget-object iput iput-object sget sget-object sput sput-object add-int sub-int mul-int div-int".split_whitespace(){add(s)}
            for register in 0..=15 {
                add(&format!("v{register}"));
                add(&format!("p{register}"))
            }
        }
        let owner = self
            .selected
            .map(|id| format!("L{};", self.tab_name(id).replace('.', "/")))
            .unwrap_or_default();
        for i in 0..ed.line_count() {
            let Some(row) = ed.line(i) else { continue };
            let text = row.text.trim();
            if let Some(sig) = text
                .strip_prefix(".method ")
                .and_then(|s| s.split_whitespace().last())
            {
                if member.is_some() {
                    add(&format!("{owner}->{sig}"))
                } else {
                    add(sig)
                }
            }
            if let Some((_, sig)) = text.split_once("}, ")
                && sig.contains("->")
            {
                add(sig)
            }
            if text.starts_with(':') {
                add(text)
            }
        }
        if let Some(s) =
            chosen.or_else(|| (options.len() == 1).then(|| options.first().unwrap().clone()))
        {
            if options.contains(&s) {
                let rest = s[prefix.len()..].to_owned();
                self.editor_action(EditAction::Edit(Edit::Paste(Arc::new(rest))));
            }
        } else {
            self.suggestions = options.into_iter().take(8).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> Explorer {
        let mut e = Explorer {
            selected: Some(0),
            editor: Some(text_editor::Content::with_text(
                "a\n    const-string v1, \"é\"\n    return-void\nz",
            )),
            ..Default::default()
        };
        e.editor.as_mut().unwrap().move_to(Cursor {
            position: Position { line: 1, column: 4 },
            selection: None,
        });
        e
    }
    #[test]
    fn completes_opcode_register_and_declared_method() {
        for (token, completion) in [
            ("invoke-v", "invoke-virtual"),
            ("v1", "v12"),
            ("exam", "example()V"),
        ] {
            let mut e = setup();
            let editor =
                text_editor::Content::with_text(&format!(".method public example()V\n{token}"));
            e.editor = Some(editor);
            e.editor.as_mut().unwrap().move_to(Cursor {
                position: Position {
                    line: 1,
                    column: token.len(),
                },
                selection: None,
            });
            e.complete(Some(completion.into()));
            assert_eq!(e.editor.as_ref().unwrap().line(1).unwrap().text, completion);
        }
    }
    #[test]
    fn move_duplicate_comment_and_undo() {
        let mut e = setup();
        let original = e.editor.as_ref().unwrap().text();
        e.edit_lines(Command::Down);
        e.edit_lines(Command::Up);
        assert_eq!(e.editor.as_ref().unwrap().text(), original);
        e.edit_lines(Command::Duplicate);
        assert_eq!(
            e.editor
                .as_ref()
                .unwrap()
                .text()
                .matches("const-string")
                .count(),
            2
        );
        e.travel(false);
        assert_eq!(e.editor.as_ref().unwrap().text(), original);
        e.edit_lines(Command::Comment);
        assert!(
            e.editor
                .as_ref()
                .unwrap()
                .text()
                .contains("    # const-string")
        );
        e.edit_lines(Command::Comment);
        assert_eq!(e.editor.as_ref().unwrap().text(), original)
    }
    #[test]
    fn selection_and_indent() {
        let mut e = setup();
        e.edit_lines(Command::Newline);
        assert!(
            e.editor
                .as_ref()
                .unwrap()
                .text()
                .contains("    \n    const-string")
        );
        e.editor.as_mut().unwrap().move_to(Cursor {
            position: Position { line: 4, column: 0 },
            selection: Some(Position { line: 2, column: 0 }),
        });
        e.edit_lines(Command::Comment);
        assert_eq!(e.editor.as_ref().unwrap().text().matches("# ").count(), 2)
    }
}
