use super::*;
use explorer::work::{Action as W, msg as work};
use iced::widget::{column, opaque, operation, row, stack};
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Commands,
    Shortcuts,
    Recent,
    Classes,
    Quick,
    Edited,
    File,
    Tab(usize),
    Class(usize),
}
#[derive(Debug, Clone)]
pub(super) enum Action {
    Open(Mode),
    Query(String),
    Step(bool),
    Page(bool),
    Choose(usize),
    Accept,
    Cancel,
    Clear,
}
pub(super) struct Panel {
    mode: Mode,
    query: String,
    selected: usize,
    classes: Vec<usize>,
    start: usize,
}
pub(super) fn open(m: Mode) -> Msg {
    Msg::Palette(Action::Open(m))
}
pub(super) fn keys(event: iced::Event, _: iced::event::Status, _: iced::window::Id) -> Option<Msg> {
    use iced::keyboard::{Event, Key, key::Named};
    let iced::Event::Keyboard(Event::KeyPressed {
        key: Key::Named(k), ..
    }) = event
    else {
        return None;
    };
    Some(Msg::Palette(match k {
        Named::PageDown => Action::Page(false),
        Named::PageUp => Action::Page(true),
        Named::ArrowDown => Action::Step(false),
        Named::ArrowUp => Action::Step(true),
        Named::Enter => Action::Accept,
        Named::Escape => Action::Cancel,
        _ => return None,
    }))
}
impl App {
    pub(super) fn remember_apk(&mut self) {
        if !std::path::Path::new(&self.apk).is_file() {
            return;
        }
        self.recent_apks.retain(|s| s != &self.apk);
        self.recent_apks.insert(0, self.apk.clone());
        self.recent_apks.truncate(10)
    }
    fn quick_ids(&self, q: &str) -> Vec<usize> {
        let mut ids = self.explorer.class_ids(q);
        let files = self
            .explorer
            .archive
            .names
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                (!f.ends_with('/') && (q.is_empty() || f.to_lowercase().contains(q)))
                    .then_some(usize::MAX - i)
            });
        let mut all = Vec::new();
        let mut classes = ids.drain(..);
        let mut files = files;
        loop {
            let n = all.len();
            all.extend(classes.next());
            all.extend(files.next());
            if n == all.len() {
                break;
            }
        }
        all
    }
    fn choices(&self, p: &Panel) -> Vec<(String, Msg)> {
        let q = p.query.trim().to_lowercase();
        let mut out = vec![];
        match p.mode {
            Mode::Shortcuts => {
                let modifier = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl+"
                };
                let mut rows = vec![];
                for m in 0..5 {
                    for (key, shortcut, _) in self.commands(m) {
                        if !shortcut.is_empty() {
                            rows.push((key, shortcut))
                        }
                    }
                }
                for (key, keys) in [
                    ("BarFile", "F10"),
                    ("FullCode", "F11"),
                    ("TabCycle", "Ctrl+Tab / Ctrl+Shift+Tab"),
                    ("BackCode", "Alt+←"),
                    ("ForwardCode", "Alt+→"),
                    ("Cancel", "Esc"),
                    ("UndoEdit", "@Z"),
                    ("RedoEdit", "@Shift+Z / @Y"),
                    ("CodeZoom", "@+ / @− / @0"),
                    ("CodeDef", "@Click"),
                ] {
                    rows.push((key, keys.replace('@', modifier)));
                }
                for (key, keys) in rows {
                    let label = format!("{}    {}", self.tr(key), keys);
                    if label.to_lowercase().contains(&q) {
                        out.push((label, Msg::Blocked))
                    }
                }
            }
            Mode::Commands => {
                for m in 0..5 {
                    for (key, keys, action) in self.commands(m) {
                        if let Some(action) = action
                            && key != "CommandPalette"
                        {
                            let label = format!("{}    {}", self.tr(key), keys);
                            if label.to_lowercase().contains(&q) {
                                out.push((label, action))
                            }
                        }
                    }
                }
                if self.page == Explore && !self.overview.visible {
                    for (key, action) in self.explorer.palette_commands() {
                        let label = self.tr(key);
                        if label.to_lowercase().contains(&q) {
                            out.push((label.into(), action))
                        }
                    }
                }
            }
            Mode::Recent => {
                for path in &self.recent_apks {
                    if path.to_lowercase().contains(&q) {
                        out.push((path.clone(), Msg::Dropped(path.into())))
                    }
                }
            }
            Mode::Quick | Mode::Classes | Mode::Edited => {
                return p
                    .classes
                    .iter()
                    .skip(p.start)
                    .take(100)
                    .map(|&id| {
                        if p.mode == Mode::Quick
                            && let Some(f) = self.explorer.archive.names.get(usize::MAX - id)
                        {
                            return (
                                f.clone(),
                                Msg::Archive(explorer::archive::Action::Preview(f.clone())),
                            );
                        }
                        (
                            self.explorer.tab_name(id).to_owned(),
                            if p.mode == Mode::Edited {
                                explorer::review::msg(explorer::review::Action::Open(id))
                            } else if p.mode == Mode::Quick {
                                Msg::Archive(explorer::archive::Action::Class(id))
                            } else {
                                work(W::Separate(id))
                            },
                        )
                    })
                    .collect();
            }
            Mode::File => return self.archive_menu(),
            Mode::Class(id) => {
                out.push((
                    self.tr("Open").into(),
                    Msg::Archive(explorer::archive::Action::OpenClass(id, false)),
                ));
                out.push((
                    self.tr("NewClassTab").into(),
                    Msg::Archive(explorer::archive::Action::OpenClass(id, true)),
                ));
                out.push((
                    self.tr("CopyClassName").into(),
                    Msg::Archive(explorer::archive::Action::Copy(
                        self.explorer.tab_name(id).to_owned(),
                    )),
                ));
                out.push((
                    self.tr("CopyPath").into(),
                    Msg::Archive(explorer::archive::Action::Copy(format!(
                        "{}.smali",
                        self.explorer.tab_name(id).replace('.', "/")
                    ))),
                ));
                out.push((
                    self.tr("CodeRefs").into(),
                    Msg::Archive(explorer::archive::Action::ClassRefs(id)),
                ));
            }
            Mode::Tab(id) => {
                out.push((
                    self.tr("CopyPath").into(),
                    Msg::Archive(explorer::archive::Action::Copy(
                        self.explorer.tab_name(id).to_owned(),
                    )),
                ));
                let pin = self.explorer.pinned(id);
                for (key, a) in [
                    (if pin { "UnpinTab" } else { "PinTab" }, W::Pin(id)),
                    ("CloseTab", W::Close(id)),
                    ("CloseOthers", W::CloseGroup(id, false)),
                    ("CloseRight", W::CloseGroup(id, true)),
                ] {
                    out.push((self.tr(key).to_owned(), work(a)))
                }
            }
        }
        out
    }
    pub(super) fn palette_event(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        if let Open(mode) = a {
            if self.running.is_some() || self.work_prompt() || self.show_prompt() {
                return Task::none();
            }
            self.explorer.reset_modifier();
            self.palette = Some(Panel {
                mode,
                query: String::new(),
                selected: 0,
                start: 0,
                classes: if mode == Mode::Edited {
                    self.explorer.edited_ids("")
                } else if mode == Mode::Quick {
                    self.quick_ids("")
                } else if mode == Mode::Classes {
                    self.explorer.class_ids("")
                } else {
                    vec![]
                },
            });
            return operation::focus("palette-query");
        }
        let Some(mut p) = self.palette.take() else {
            return Task::none();
        };
        match a {
            Cancel => return Task::none(),
            Clear => {
                self.recent_apks.clear();
                return Task::none();
            }
            Query(s) => {
                if p.mode == Mode::Edited {
                    p.classes = self.explorer.edited_ids(&s.trim().to_lowercase());
                    p.start = 0;
                } else if p.mode == Mode::Quick {
                    p.classes = self.quick_ids(&s.trim().to_lowercase());
                    p.start = 0;
                } else if p.mode == Mode::Classes {
                    p.classes = self.explorer.class_ids(&s.trim().to_lowercase());
                    p.start = 0;
                }
                p.query = s;
                p.selected = 0;
            }
            Page(back) => {
                if back {
                    p.start = p.start.saturating_sub(100)
                } else if p.start + 100 < p.classes.len() {
                    p.start += 100
                }
                p.selected = 0;
            }
            Step(back) => {
                let len = self.choices(&p).len().max(1);
                p.selected = (p.selected + if back { len - 1 } else { 1 }) % len;
            }
            Choose(_) | Accept if p.mode == Mode::Shortcuts => (),
            Choose(_) | Accept => {
                let n = if let Choose(i) = a { i } else { p.selected };
                if let Some((_, action)) = self.choices(&p).into_iter().nth(n) {
                    if let Msg::Dropped(path) = &action
                        && !path.is_file()
                    {
                        self.recent_apks.retain(|s| std::path::Path::new(s) != path);
                        p.selected = 0;
                    } else {
                        return self.update(action);
                    }
                }
            }
            Open(_) => unreachable!(),
        }
        let offset = p.selected.saturating_sub(4) as f32 * 36.;
        self.palette = Some(p);
        operation::scroll_to(
            "palette-results",
            iced::widget::scrollable::AbsoluteOffset { x: 0., y: offset },
        )
    }
    pub(super) fn palette_view<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        let p = self.palette.as_ref().unwrap();
        let tab = matches!(p.mode, Mode::Class(_) | Mode::Tab(_) | Mode::File);
        let title = match p.mode {
            Mode::Shortcuts => self.tr("Shortcuts"),
            Mode::Edited => self.tr("EditedClasses"),
            Mode::Quick => self.tr("QuickOpen"),
            Mode::Classes => self.tr("NewClassTab"),
            Mode::Commands => self.tr("CommandPalette"),
            Mode::Recent => self.tr("RecentApks"),
            Mode::File => self.tr("ArchiveFiles"),
            Mode::Class(id) | Mode::Tab(id) => self.explorer.tab_name(id),
        };
        let mut body = column![
            row![
                container(text(explorer::short(title, 54)).font(BOLD).size(17))
                    .width(Fill)
                    .clip(true),
                button("×")
                    .style(button::text)
                    .on_press(Msg::Palette(Action::Cancel))
            ]
            .align_y(iced::Center)
        ]
        .spacing(9);
        if !tab {
            body = body.push(
                self.clearable(self.tr("Filter"), &p.query)
                    .id("palette-query")
                    .on_input(|s| Msg::Palette(Action::Query(s)))
                    .padding(9),
            );
        }
        if p.classes.len() > 100 {
            body = body.push(
                row![
                    button("‹")
                        .style(button::text)
                        .on_press_maybe((p.start > 0).then_some(Msg::Palette(Action::Page(true)))),
                    text(format!(
                        "{}–{} / {}",
                        p.start + 1,
                        (p.start + 100).min(p.classes.len()),
                        p.classes.len()
                    ))
                    .size(13),
                    button("›").style(button::text).on_press_maybe(
                        (p.start + 100 < p.classes.len())
                            .then_some(Msg::Palette(Action::Page(false)))
                    )
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
        }
        let items = self.choices(p);
        let mut list = column![].width(Fill);
        if items.is_empty() {
            list = list.push(text(self.tr("CodeEmpty")).style(design::muted));
        }
        for (i, (name, _)) in items.into_iter().enumerate() {
            if p.mode == Mode::Shortcuts {
                if let Some((label, key)) = name.rsplit_once("    ") {
                    list = list.push(
                        row![
                            text(label.to_owned()).size(14).width(Fill),
                            text(key.to_owned()).font(design::CODE).size(13)
                        ]
                        .padding([6, 12])
                        .height(36)
                        .align_y(iced::Center),
                    );
                }
                continue;
            }
            let b = button(
                container(
                    text(explorer::short(&name, 76))
                        .size(14)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .clip(true)
                .width(Fill),
            )
            .width(Fill)
            .height(36)
            .padding([7, 10])
            .on_press(Msg::Palette(Action::Choose(i)));
            list = list.push(if p.selected == i {
                b.style(design::secondary)
            } else {
                b.style(button::text)
            });
        }
        body =
            body.push(
                scrollable(list)
                    .id("palette-results")
                    .height(if tab { 144 } else { 288 }),
            );
        if p.mode == Mode::Recent && !self.recent_apks.is_empty() {
            body = body.push(
                button(self.tr("ClearRecent"))
                    .style(button::text)
                    .on_press(Msg::Palette(Action::Clear)),
            )
        }
        let panel = container(body)
            .width(if tab { 360 } else { 670 })
            .padding(16)
            .style(design::popup);
        let shade = container(space()).center(Fill).style(|_| container::Style {
            background: Some(iced::Color::BLACK.scale_alpha(0.48).into()),
            ..Default::default()
        });
        stack![
            base.map(|_| Msg::Blocked),
            opaque(iced::widget::mouse_area(shade).on_press(Msg::Palette(Action::Cancel))),
            container(opaque(panel)).center(Fill)
        ]
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_files_are_unique_bounded_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.session = Some(dir.path().to_owned());
        for i in (0..12).chain([7]) {
            let path = dir.path().join(format!("{i}.apk"));
            std::fs::write(&path, []).unwrap();
            app.apk = path.display().to_string();
            app.remember_apk()
        }
        assert_eq!(app.recent_apks.len(), 10);
        assert!(app.recent_apks[0].ends_with("7.apk"));
        assert!(app.recent_apks[1].ends_with("11.apk"));
        app.checkpoint().unwrap();
        std::fs::remove_file(dir.path().join("11.apk")).unwrap();
        let mut next = App::new();
        let _ = next.restore(dir.path().to_owned());
        assert_eq!(next.recent_apks.len(), 9);
        let _ = next.update(open(Mode::Recent));
        let _ = next.palette_event(Action::Choose(1));
        assert!(next.apk.ends_with("10.apk"));
    }
    #[test]
    fn palette_filter_and_keyboard() {
        let mut app = App::new();
        let _ = app.update(open(Mode::Commands));
        let _ = app.view();
        let _ = app.palette_event(Action::Query(app.tr("RecentApks").to_owned()));
        let _ = app.palette_event(Action::Accept);
        assert_eq!(app.palette.as_ref().unwrap().mode, Mode::Recent);
        let _ = app.palette_event(Action::Cancel);
        assert!(app.palette.is_none());
    }
}
