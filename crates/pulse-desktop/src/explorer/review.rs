use super::*;
use std::time::Instant;
mod diff;
use diff::Diff;

#[derive(Default)]
pub(super) struct State {
    pub(super) version: u64,
    due: Option<Instant>,
    checking: bool,
    result: Option<Result<(), String>>,
    note: Option<String>,
    pub(super) loading: bool,
    pub(super) diff: Option<Arc<Diff>>,
    pub(super) page: usize,
    pub(super) open_on_load: bool,
}
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Check,
    Tick,
    Checked(u64, u64, Result<(), String>),
    Diff,
    Open(usize),
    Ready(u64, u64, Result<Arc<Diff>, String>),
    Page(usize),
    CopyClass,
    CopySignature,
    Revert,
    Jump,
    Problems,
    IssuePage(usize),
}
pub(crate) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Review(a))
}
impl State {
    pub(super) fn invalidate(&mut self, check: bool) {
        *self = Self {
            version: self.version.wrapping_add(1),
            due: check.then(Instant::now),
            ..Default::default()
        };
    }
    pub(super) fn error_line(&self) -> Option<usize> {
        let error = self.result.as_ref()?.as_ref().err()?;
        let (_, tail) = error.split_once("parse error at line ")?;
        tail.split_once(',')?
            .0
            .parse::<usize>()
            .ok()?
            .checked_sub(1)
    }
}

#[derive(Debug)]
struct Method<'a> {
    key: &'a str,
    lines: Range<usize>,
    bytes: Range<usize>,
}
fn methods(s: &str) -> Vec<Method<'_>> {
    let mut found = vec![];
    let mut offset = 0;
    let mut start = None;
    for (line, raw) in s.split_inclusive('\n').enumerate() {
        let value = raw.split('#').next().unwrap_or("").trim();
        if value.split_whitespace().next() == Some(".method") {
            start = value
                .split_whitespace()
                .last()
                .filter(|x| x.contains('(') && x.contains(')'))
                .map(|key| (key, line, offset));
        } else if value == ".end method"
            && let Some((key, first, at)) = start.take()
        {
            found.push(Method {
                key,
                lines: first..line + 1,
                bytes: at..offset + raw.trim_end_matches(['\r', '\n']).len(),
            })
        }
        offset += raw.len();
    }
    found
}
fn current(s: &str, row: usize) -> Option<Method<'_>> {
    methods(s).into_iter().find(|m| m.lines.contains(&row))
}
fn restore_method(original: &str, now: &str, row: usize) -> Option<(String, usize)> {
    let active = current(now, row)?;
    if methods(now).iter().filter(|m| m.key == active.key).count() != 1 {
        return None;
    }
    let mut candidates = methods(original)
        .into_iter()
        .filter(|m| m.key == active.key);
    let old = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let mut result = now.to_owned();
    result.replace_range(active.bytes, &original[old.bytes]);
    Some((result, active.lines.start))
}
fn check(s: String, version: Option<u32>) -> Result<(), String> {
    pulse_dex::BuildOptions {
        version,
        strict: false,
    }
    .assemble(&[s])
    .map(|_| ())
    .map_err(|e| e.to_string())
}
impl Explorer {
    pub(super) fn refresh_markers(&mut self) {
        self.markers.clear();
        if let (Some(a), Some(b)) = (&self.original, &self.source)
            && !Arc::ptr_eq(a, b)
        {
            self.markers = diff::Diff::new(a.clone(), b.clone()).markers()
        }
    }

    fn snapshot_text(&self) -> Option<String> {
        self.editor
            .as_ref()
            .map(|e| e.text())
            .or_else(|| self.source.as_ref().map(|s| s.text.clone()))
    }
    fn review_row(&self) -> usize {
        self.editor.as_ref().map_or_else(
            || self.smali_row(self.active_row()),
            |e| e.cursor().position.line,
        )
    }
    pub(super) fn signature(&self) -> Option<String> {
        let name = self.tab_name(self.selected?);
        let text = self.editor.as_ref().map(|ed| ed.text());
        let s = text
            .as_deref()
            .or_else(|| self.source.as_ref().map(|s| s.text.as_str()))?;
        let row = if self.editor.is_none()
            && self.selection.menu.is_some()
            && let Some(pos) = self.selection.anchor
        {
            if self.selection.second {
                self.browser
                    .other
                    .as_ref()?
                    .map
                    .smali_line(pos.0 + 1)?
                    .saturating_sub(1)
            } else {
                self.smali_row(pos.0)
            }
        } else {
            self.review_row()
        };
        let method = current(s, row)?;
        Some(format!("L{};->{}", name.replace('.', "/"), method.key))
    }
    fn goto_smali(&mut self, n: usize) {
        if self.java.take().is_some() {
            self.relayout(true);
            self.matches.clear();
            self.hit = 0;
        }
        self.browser.other = None;
        self.browser.split = false;
        if self.editor.is_none() {
            self.edit(n)
        }
        if let Some(ed) = &mut self.editor {
            ed.move_to(text_editor::Cursor {
                position: text_editor::Position {
                    line: n.min(ed.line_count().saturating_sub(1)),
                    column: 0,
                },
                selection: None,
            });
        }
    }
    fn revert(&mut self) -> Option<bool> {
        let now = self.snapshot_text()?;
        let (new, line) = restore_method(&self.original.as_ref()?.text, &now, self.review_row())?;
        if now == new {
            return Some(false);
        }
        self.goto_smali(line);
        self.editor_action(text_editor::Action::SelectAll);
        self.editor_action(text_editor::Action::Edit(text_editor::Edit::Paste(
            Arc::new(new),
        )));
        self.goto_smali(line);
        self.dirty = self
            .source
            .as_ref()
            .is_none_or(|s| s.text != self.editor.as_ref().unwrap().text());
        Some(true)
    }
    pub(crate) fn edited_ids(&self, q: &str) -> Vec<usize> {
        let mut ids = self.edits.keys().copied().collect::<Vec<_>>();
        if self.dirty
            && let Some(id) = self.selected
            && !self.edits.contains_key(&id)
        {
            ids.push(id);
        }
        ids.retain(|&id| {
            !self.tab_name(id).is_empty() && self.tab_name(id).to_lowercase().contains(q)
        });
        ids.sort_unstable_by_key(|&id| self.tab_name(id));
        ids
    }
    pub(crate) fn check_due(&self) -> bool {
        self.review.due.is_some()
    }
}

impl App {
    pub(super) fn review_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let e = &mut self.explorer;
        let epoch = e.epoch;
        let rev = e.review.version;
        match a {
            Problems => {
                e.problems = !e.problems;
                e.issue_page = 0;
                if e.problems && e.review.result.is_none() {
                    return self.review_event(Check);
                }
            }
            IssuePage(page) => e.issue_page = page,
            Tick if e
                .review
                .due
                .is_none_or(|t| t.elapsed() < Duration::from_millis(700)) => {}
            Tick | Check => {
                e.review.due = None;
                if e.review.checking {
                    return Task::none();
                }
                let Some(text) = e.snapshot_text() else {
                    return Task::none();
                };
                let version = e
                    .index
                    .as_ref()
                    .and_then(|index| index.version(e.selected?));
                e.review.checking = true;
                e.review.note = None;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || check(text, version))
                            .await
                            .unwrap_or_else(|err| Err(err.to_string()))
                    },
                    move |r| msg(Checked(epoch, rev, r)),
                );
            }
            Checked(ep, v, r) if (ep, v) == (epoch, rev) => {
                e.review.checking = false;
                e.review.result = Some(r);
            }
            Open(id) => {
                if e.selected == Some(id) {
                    if e.review.diff.is_none() && !e.review.loading {
                        return self.review_event(Diff);
                    }
                } else {
                    let task = self.explorer_event(Event::Select(id));
                    let e = &mut self.explorer;
                    e.review.open_on_load = e.selected == Some(id);
                    return task;
                }
            }
            Diff if e.review.diff.is_some() || e.review.loading => {
                e.review.diff = None;
                e.review.loading = false;
            }
            Diff => {
                let (Some(before), Some(saved)) = (e.original.clone(), e.source.clone()) else {
                    return Task::none();
                };
                let edited = e.editor.as_ref().filter(|_| e.dirty).map(|ed| ed.text());
                e.review.loading = true;
                e.review.page = 0;
                e.review.note = None;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let after = if let Some(text) = edited {
                                Arc::new(Source::new(text)?)
                            } else {
                                saved
                            };
                            Ok::<_, String>(Arc::new(diff::Diff::new(before, after)))
                        })
                        .await
                        .unwrap_or_else(|err| Err(err.to_string()))
                    },
                    move |r| msg(Ready(epoch, rev, r)),
                );
            }
            Ready(ep, v, r) if (ep, v) == (epoch, rev) && e.review.loading => {
                e.review.loading = false;
                match r {
                    Ok(d) => e.review.diff = Some(d),
                    Err(err) => e.review.note = Some(err),
                }
            }
            Page(n) => {
                e.review.page = n;
                return operation::scroll_to("local-changes", AbsoluteOffset::<f32>::default());
            }
            CopyClass if let Some(id) = e.selected => {
                return crate::feedback::copy(e.tab_name(id).to_owned());
            }
            CopySignature => {
                if let Some(sig) = e.signature() {
                    return crate::feedback::copy(sig);
                }
                self.explorer.review.note = Some(self.tr("NoMethodHere").into())
            }
            Revert => {
                if !e
                    .selected
                    .is_some_and(|id| e.index.as_ref().is_some_and(|i| i.editable(id)))
                {
                    return Task::none();
                }
                match e.revert() {
                    Some(true) => return operation::focus("smali-editor"),
                    Some(false) => {
                        self.explorer.review.note = Some(self.tr("NoLocalChanges").into())
                    }
                    None => self.explorer.review.note = Some(self.tr("MethodMissing").into()),
                }
            }
            Jump if let Some(n) = e.review.error_line() => {
                e.review.diff = None;
                e.goto_smali(n);
                return operation::focus("smali-editor");
            }
            _ => (),
        }
        Task::none()
    }
    pub(super) fn review_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let Some(id) = e.selected else {
            return space().height(0).into();
        };
        let Some(index) = &e.index else {
            return space().height(0).into();
        };
        let dex = &index.dex_names[index.classes[id].dex];
        let (line, column) = if let Some(ed) = &e.editor {
            let p = ed.cursor().position;
            let col = ed.line(p.line).map_or(0, |l| {
                l.text
                    .get(..p.column)
                    .map_or(p.column, |s| s.chars().count())
            });
            (p.line + 1, col + 1)
        } else {
            let row = e.active_row();
            let col = e
                .token_column
                .filter(|(n, _)| *n == row)
                .map_or(1, |(_, col)| col);
            (row + 1, col)
        };
        let base = if e.editor.is_some() {
            EDIT_SIZE
        } else {
            CODE_SIZE
        };
        let zoom = ((base + e.browser.zoom as f32) * 100. / base).round();
        let changed = e.edits.contains_key(&id) || e.dirty;
        let tool = |icon, key, a| design::tool(icon, self.tr(key), Some(msg(a)));
        let pos = self
            .tr("CodePosition")
            .replace("{0}", &line.to_string())
            .replace("{1}", &column.to_string());
        let version = index.version(id).unwrap_or_default();
        let size = e.visible_source().map_or(0, |s| s.text.len());
        let status = format!("{dex} ({version:03}) · {size} B · UTF-8 · {pos} · {zoom}%");
        let issues = e.issue_indices();
        let count = issues.len() + usize::from(matches!(e.review.result, Some(Err(_))));
        let job = e.job_status(self.tr("Reading")).or_else(|| {
            (e.review.checking || e.review.loading || self.running.is_some())
                .then(|| self.tr("Reading").to_string())
        });
        let mut bar = iced::widget::row![
            text(status).size(12).font(design::CODE),
            space().width(Fill),
            job.map(|v| text(format!("◷ {v}")).size(12)),
            button(text(format!("{}  {count}", self.tr("ProblemsPanel"))).size(12))
                .style(if e.problems {
                    design::segment
                } else {
                    design::secondary
                })
                .on_press(msg(Action::Problems)),
            tool(design::DUP, "CopyClassName", Action::CopyClass),
            tool(
                "M8 4H3v16h5M16 4h5v16h-5M10 8l4 4-4 4",
                "CopySignature",
                Action::CopySignature
            ),
            design::tool(
                "M4 11l5 5L20 5M4 21h16",
                self.tr("CheckSmali"),
                (!e.review.checking).then_some(msg(Action::Check))
            ),
            design::tool(
                "M4 10l5-5M4 10l5 5M4 10h10a6 6 0 0 1 0 12",
                self.tr("RevertMethod"),
                (changed && index.editable(id)).then_some(msg(Action::Revert))
            ),
            button(text(self.tr("LocalDiff")).size(12))
                .style(design::secondary)
                .on_press(msg(Action::Diff))
        ]
        .spacing(5)
        .align_y(iced::Center);
        if e.work.full {
            bar = bar.push(
                text(format!(
                    "Δ {}",
                    e.edits.len() + usize::from(e.dirty && !e.edits.contains_key(&id))
                ))
                .size(12),
            );
        }
        let mut body = iced::widget::column![bar.wrap()].spacing(3);
        if let Some(note) = &e.review.note {
            body = body.push(text(note).size(13))
        }
        if e.problems {
            let mut rows = iced::widget::column![].spacing(3);
            if let Some(Err(err)) = &e.review.result {
                rows = rows.push(
                    button(text(short(err, 480)).style(text::danger).size(13))
                        .style(button::text)
                        .on_press_maybe(e.review.error_line().map(|_| msg(Action::Jump))),
                );
            }
            if let Some(view) = e.java_map() {
                let reports = view.method_reports();
                let entries = issues.len();
                let last = entries.saturating_sub(1) / 40;
                let page = e.issue_page.min(last);
                if last > 0 {
                    rows = rows.push(
                        row![
                            button("‹").on_press_maybe(
                                (page > 0)
                                    .then_some(msg(Action::IssuePage(page.saturating_sub(1))))
                            ),
                            text(format!("{} / {}", page + 1, last + 1)),
                            button("›").on_press_maybe(
                                (page < last).then_some(msg(Action::IssuePage(page + 1)))
                            )
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                }
                for &index in issues.iter().skip(page * 40).take(40) {
                    let m = &reports[index];
                    let info = format!(
                        "Java · L{}  {} · {} {} · {} {}",
                        m.smali_line,
                        short(&m.signature, 72),
                        self.tr("JavaRetained"),
                        m.unsupported,
                        self.tr("JavaJumps"),
                        m.jumps
                    );
                    rows = rows.push(button(text(info).size(12)).style(button::text).on_press(
                        browser::msg(browser::Action::Member(m.smali_line.saturating_sub(1))),
                    ));
                }
            }
            if count == 0 && !e.review.checking {
                rows = rows.push(text(self.tr("NoProblems")).size(12));
            }
            body = body.push(container(scrollable(rows).width(Fill)).max_height(136));
        } else if let Some(result) = &e.review.result {
            body = match result {
                Ok(()) => body.push(text(self.tr("SmaliValid")).style(text::success).size(12)),
                Err(err) => body.push(
                    button(text(short(err, 240)).style(text::danger).size(13))
                        .padding(2)
                        .style(button::text)
                        .on_press_maybe(e.review.error_line().map(|_| msg(Action::Jump))),
                ),
            }
        }
        container(body)
            .width(Fill)
            .padding([3, 7])
            .style(design::panel)
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: &str = ".class public Ldemo/Test;\n.super Ljava/lang/Object;\n.method public static run()V\n    .locals 0\n    return-void\n.end method\n.method public static run(I)V\n    .locals 0\n    return-void\n.end method\n";
    #[test]
    fn exact_overloads_and_undo() {
        let before = ORIGINAL.replace(".locals 0", ".locals 1");
        let mut app = App::new();
        let e = &mut app.explorer;
        e.original = Some(Arc::new(Source::new(ORIGINAL.into()).unwrap()));
        e.source = Some(Arc::new(Source::new(before.clone()).unwrap()));
        e.selected = Some(0);
        e.edit(7);
        assert_eq!(e.revert(), Some(true));
        assert_eq!(
            e.snapshot_text().unwrap(),
            ORIGINAL.replacen(".locals 0", ".locals 1", 1)
        );
        assert!(e.dirty);
        let _ = app.work_event(work::Action::Travel(false));
        assert_eq!(app.explorer.snapshot_text().unwrap(), before);
        assert!(!app.explorer.dirty);
    }
    #[test]
    fn ambiguous_and_new_methods_are_untouched() {
        for text in [
            ORIGINAL.replace("run(I)", "run()"),
            ORIGINAL.replace("run(I)", "newMethod(I)"),
            ORIGINAL.trim_end_matches(".end method\n").to_string(),
        ] {
            assert!(restore_method(ORIGINAL, &text, 7).is_none());
        }
        assert!(restore_method(ORIGINAL, ORIGINAL, 1).is_none());
    }
    #[test]
    fn assembler_and_error_location() {
        for version in [35, 37, 38, 39] {
            check(ORIGINAL.to_owned(), Some(version)).unwrap();
        }
        assert!(check(ORIGINAL.to_owned(), Some(36)).is_err());
        let bad = ORIGINAL.replace("return-void", "not-a-valid-opcode v2");
        let result = check(bad, Some(39));
        assert!(result.is_err());
        let state = State {
            result: Some(result),
            ..State::default()
        };
        assert!(state.error_line().is_some(), "{:?}", state.result);
    }
    #[tokio::test]
    async fn stale_report_and_unsaved_diff() {
        let mut app = App::new();
        let s = Arc::new(Source::new(ORIGINAL.into()).unwrap());
        app.explorer.original = Some(s.clone());
        app.explorer.source = Some(s);
        app.explorer.edit(0);
        let old = app.review_event(Action::Check);
        app.explorer
            .editor_action(text_editor::Action::Edit(text_editor::Edit::Insert('!')));
        super::super::tests::finish(&mut app, old).await;
        assert!(app.explorer.review.result.is_none());
        let task = app.review_event(Action::Diff);
        super::super::tests::finish(&mut app, task).await;
        assert!(app.explorer.review.diff.is_some());
        let task = app.review_event(Action::Check);
        super::super::tests::finish(&mut app, task).await;
        assert!(app.explorer.review.result.unwrap().is_err());
    }
}
