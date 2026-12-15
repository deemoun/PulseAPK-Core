use super::*;
use iced::keyboard::{Key, key::Named};
use iced::widget::{column, row, tooltip};

#[derive(Default)]
pub(super) struct TabState {
    pub(super) status: String,
    pub(super) console: String,
    pub(super) filter: String,
    pub(super) reveal: Option<PathBuf>,
    pub(super) folder: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    SaveEdit,
    Page(Page),
    Run,
    Find,
    Code,
    Next,
}
#[derive(Clone, PartialEq)]
struct Item(Action, String);
impl std::fmt::Display for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.1.fmt(f)
    }
}

pub(super) const PAGES: [(Page, &str, &str); 9] = [
    (Tool(Job::Decode), "MenuDecompile", design::DECODE),
    (
        Explore,
        "ExploreSmali",
        "M8 5l-6 7 6 7 M16 5l6 7-6 7 M14 3l-4 18",
    ),
    (Tool(Job::Build), "MenuBuild", design::BUILD),
    (
        Tool(Job::Patch),
        "MenuPatch",
        "M4 4h16v16H4z M7 12h10 M12 7v10",
    ),
    (Tool(Job::Sign), "SignApk", design::SIGN),
    (Reports, "MenuAnalyser", design::REPORT),
    (Tool(Job::Devices), "DeviceToolsHeader", design::PHONE),
    (Tool(Job::Check), "MenuSettings", design::SETTINGS),
    (About, "MenuAbout", design::INFO),
];

pub(super) fn shortcut(key: Key<&str>, mods: iced::keyboard::Modifiers) -> Option<Msg> {
    if !mods.command() || mods.alt() {
        return None;
    }
    let action = match key {
        Key::Character(s) if s.eq_ignore_ascii_case("f") => {
            if mods.shift() {
                Action::Code
            } else {
                Action::Find
            }
        }
        _ if mods.shift() => return None,
        Key::Character("s") => Action::SaveEdit,
        Key::Character("o") => Action::Open,
        Key::Character("g") => Action::Next,
        Key::Character(",") => Action::Page(Tool(Job::Check)),
        Key::Named(Named::Enter) => Action::Run,
        Key::Character(s) => Action::Page(PAGES.get(s.parse::<usize>().ok()?.checked_sub(1)?)?.0),
        _ => return None,
    };
    Some(Msg::Shortcut(action))
}

impl App {
    pub(super) fn menu(&self) -> Element<'_, Msg> {
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let mut items = vec![];
        let mut add = |cmd, key, keys: &str| {
            items.push(Item(cmd, format!("{}    {modifier}{keys}", self.tr(key))))
        };
        add(Action::Open, "OpenApk", "O");
        if self.run_action().is_some() {
            let key = match self.page {
                Explore => "Rescan",
                Reports => "Structure",
                Tool(Job::Devices) => "DeviceToolsRefreshDevices",
                Tool(Job::Check) => "Check",
                _ => "Run",
            };
            add(Action::Run, key, "Enter");
        }
        if self.page == Explore {
            add(Action::SaveEdit, "Save", "S");
            add(Action::Find, "ClassFilter", "F");
            add(Action::Code, "FindCode", "Shift+F");
            add(Action::Next, "NextMatch", "G");
        }
        for (i, (page, key, _)) in PAGES.iter().enumerate() {
            if *page != Tool(Job::Devices) || self.settings.is_device_tools_enabled {
                add(Action::Page(*page), key, &(i + 1).to_string());
            }
        }
        pick_list(items, None::<Item>, |item| Msg::Shortcut(item.0))
            .placeholder(self.tr("ActionsMenu"))
            .style(|t: &Theme, s| pick_list::Style {
                placeholder_color: t.palette().text,
                ..pick_list::default(t, s)
            })
            .width(238)
            .text_size(14)
            .padding(9)
            .into()
    }

    fn run_action(&self) -> Option<Msg> {
        match self.page {
            Tool(Job::Devices) if self.settings.is_device_tools_enabled => {
                Some(Msg::Start(Job::Devices))
            }
            Tool(Job::Build) if !self.project.is_empty() => Some(Msg::Start(Job::Build)),
            Tool(job @ (Job::Decode | Job::Patch | Job::Sign)) if !self.apk.is_empty() => {
                Some(Msg::Start(job))
            }
            Tool(Job::Check) => Some(Msg::Start(Job::Check)),
            Reports if !self.project.is_empty() => Some(Msg::Project),
            Explore if !self.apk.is_empty() => Some(Msg::Explorer(explorer::Event::Reload)),
            _ => None,
        }
    }
    pub(super) fn shortcut(&mut self, action: Action) -> Task<Msg> {
        let msg = match action {
            Action::SaveEdit if self.page == Explore => Msg::Explorer(explorer::Event::Save),
            Action::Open => Msg::Browse(Field::Apk),
            Action::Page(page) => Msg::Page(page),
            Action::Run => match self.run_action() {
                Some(m) => m,
                None => return Task::none(),
            },
            Action::Find | Action::Code if self.page == Explore => {
                if action == Action::Code && self.explorer.is_editing() {
                    if !self.save_editor() {
                        return Task::none();
                    }
                    let task = self.explorer_event(explorer::Event::Toggle);
                    return Task::batch([task, iced::widget::operation::focus("source-filter")]);
                }
                return iced::widget::operation::focus(if action == Action::Find {
                    "classes-filter"
                } else {
                    "source-filter"
                });
            }
            Action::Next if self.page == Explore => Msg::Explorer(explorer::Event::Next(false)),
            _ => return Task::none(),
        };
        self.update(msg)
    }
    pub(super) fn navigate(&mut self, page: Page) -> Task<Msg> {
        if page == self.page
            || (page == Tool(Job::Devices) && !self.settings.is_device_tools_enabled)
        {
            return Task::none();
        }
        self.device.pending = None;
        let next = self
            .tabs
            .iter()
            .position(|(p, _)| *p == page)
            .map(|i| self.tabs.swap_remove(i).1)
            .unwrap_or_else(|| TabState {
                folder: self.folder.clone(),
                ..Default::default()
            });
        self.tabs.push((
            self.page,
            TabState {
                status: std::mem::replace(&mut self.status, next.status),
                console: std::mem::replace(&mut self.console, next.console),
                filter: std::mem::replace(&mut self.console_filter, next.filter),
                reveal: std::mem::replace(&mut self.reveal, next.reveal),
                folder: std::mem::replace(&mut self.folder, next.folder),
            },
        ));
        self.page = page;
        if page == Explore {
            return self.explore();
        }
        Task::none()
    }

    pub(super) fn select_apk(&mut self, value: String) -> Task<Msg> {
        if value != self.apk {
            if !self.save_editor() {
                return Task::none();
            }
            self.apk = value;
            self.device.package.clear();
            self.device.activity.clear();
            self.device.pending = None;
            self.explorer.reset();
        }
        if self.page == Explore {
            return self.explore();
        }
        Task::none()
    }
    pub(super) fn apk_picker(&self) -> Element<'_, Msg> {
        let idle = self.running.is_none();
        let name = std::path::Path::new(&self.apk)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let hint = if name.is_empty() {
            self.tr("DropApk")
        } else {
            name
        };
        let open = button(
            column![
                row![
                    icon(design::DECODE),
                    text(self.tr("OpenApk")).size(15).font(MEDIUM),
                    space().width(Fill),
                    text(if cfg!(target_os = "macos") {
                        "⌘O"
                    } else {
                        "Ctrl+O"
                    })
                    .size(12)
                ]
                .spacing(9)
                .align_y(iced::Center),
                text(explorer::short(hint, 34)).size(13)
            ]
            .spacing(7),
        )
        .width(Fill)
        .padding(12)
        .style(design::secondary)
        .on_press_maybe(idle.then_some(Msg::Browse(Field::Apk)));
        if name.is_empty() {
            open.into()
        } else {
            tooltip(
                open,
                container(text(&self.apk).size(13))
                    .style(design::panel)
                    .padding(10),
                tooltip::Position::Bottom,
            )
            .into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_apk_and_tab_state() {
        let mut app = App::new();
        app.settings = Settings::default();
        let _ = app.update(Msg::Dropped("example.apk".into()));
        app.project = "chosen project".into();
        app.console = "first".into();
        app.status = "complete".into();
        app.folder = "output one".into();
        app.reveal = Some("last result".into());
        let _ = app.update(Msg::Page(Tool(Job::Sign)));
        assert_eq!(app.input(Job::Sign), "example.apk");
        app.folder = "output two".into();
        app.console = "second".into();
        let _ = app.update(Msg::Page(Tool(Job::Decode)));
        assert_eq!(app.folder, "output one");
        assert_eq!(app.console, "first");
        assert_eq!(app.status, "complete");
        assert_eq!(app.reveal, Some("last result".into()));
        app.settings.is_device_tools_enabled = true;
        let _ = app.update(Msg::Page(Tool(Job::Devices)));
        app.device.package = "old.package".into();
        let _ = app.update(Msg::Dropped("new.apk".into()));
        assert_eq!(app.page, Tool(Job::Devices));
        assert!(app.device.package.is_empty());
        for job in [Job::Decode, Job::Patch, Job::Sign] {
            assert_eq!(app.input(job), "new.apk");
        }
        assert_eq!(app.input(Job::Build), "chosen project");
        let _ = app.update(Msg::Page(Tool(Job::Sign)));
        assert_eq!(app.folder, "output two");
        assert_eq!(app.console, "second");
    }
    #[test]
    fn shortcuts_respect_device_and_running_guards() {
        use iced::keyboard::Modifiers;
        let mut app = App::new();
        app.settings = Settings::default();
        assert!(shortcut(Key::Character("o"), Modifiers::default()).is_none());
        let key = |s| shortcut(Key::Character(s), Modifiers::COMMAND).unwrap();
        let _ = app.update(key("7"));
        assert_eq!(app.page, Tool(Job::Decode));
        let _ = app.update(key("3"));
        assert_eq!(app.page, Tool(Job::Build));
        let (_, log) = mpsc::channel(1);
        app.running = Some(Running { stop: None, log });
        let _ = app.update(key("2"));
        assert_eq!(app.page, Tool(Job::Build));
    }
}
