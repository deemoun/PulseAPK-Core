use super::*;
use iced::keyboard::{Key, key::Named};
use iced::widget::{column, row, tooltip};

#[derive(Default)]
pub(super) struct TabState {
    pub(super) console_open: Option<bool>,
    pub(super) status: String,
    pub(super) console: String,
    pub(super) filter: String,
    pub(super) reveal: Option<PathBuf>,
    pub(super) folder: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Folder,
    Console,
    SaveEdit,
    Page(Page),
    Run,
    Find,
    Code,
    Next,
    Previous,
}
pub(super) const PAGES: [(Page, &str, &str); 10] = [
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
    // Append to preserve numeric session IDs and all existing shortcuts.
    (
        Page::Resources,
        "ResourceExplorer",
        "M12 3L2 8l10 5 10-5-10-5 M2 12l10 5 10-5 M2 16l10 5 10-5",
    ),
];

pub(super) fn shortcut(key: Key<&str>, mods: iced::keyboard::Modifiers) -> Option<Msg> {
    if key == Key::Named(Named::F1) {
        return Some(palette::open(palette::Mode::Shortcuts));
    }
    if key == Key::Named(Named::F3) {
        return Some(Msg::Shortcut(if mods.shift() {
            Action::Previous
        } else {
            Action::Next
        }));
    }
    if key == Key::Named(Named::F10) {
        return Some(Msg::Menu(Some(0)));
    }
    if key == Key::Named(Named::Escape) {
        return Some(Msg::Menu(None));
    }
    if !mods.command() || mods.alt() {
        return None;
    }
    if mods.shift() && matches!(key,Key::Character(c) if c.eq_ignore_ascii_case("p")) {
        return Some(palette::open(palette::Mode::Commands));
    }
    let action = match key {
        Key::Character(s) if s.eq_ignore_ascii_case("f") => {
            if mods.shift() {
                Action::Find
            } else {
                Action::Code
            }
        }
        Key::Character(s) if mods.shift() && s.eq_ignore_ascii_case("o") => Action::Folder,
        _ if mods.shift() => return None,
        Key::Character("`") => Action::Console,
        Key::Character("s") => Action::SaveEdit,
        Key::Character("o") => Action::Open,

        Key::Character(",") => Action::Page(Tool(Job::Check)),
        Key::Named(Named::Enter) => Action::Run,
        Key::Character("0") => Action::Page(Page::Resources),
        Key::Character(s) => Action::Page(PAGES.get(s.parse::<usize>().ok()?.checked_sub(1)?)?.0),
        _ => return None,
    };
    Some(Msg::Shortcut(action))
}

impl App {
    pub(super) fn run_action(&self) -> Option<Msg> {
        match self.page {
            Tool(Job::Devices) if self.settings.is_device_tools_enabled => {
                Some(Msg::Start(Job::Devices))
            }
            Tool(Job::Patch) if self.source.active => None,
            Tool(Job::Build) if !self.project.is_empty() => Some(Msg::Start(Job::Build)),
            Tool(job @ (Job::Decode | Job::Patch | Job::Sign)) if !self.apk.is_empty() => {
                Some(Msg::Start(job))
            }
            Tool(Job::Check) => Some(Msg::Start(Job::Check)),
            Reports if !self.apk.is_empty() => Some(Msg::ScanApk),
            Reports if !self.project.is_empty() => Some(Msg::ScanFolder),
            Page::Resources if !self.apk.is_empty() => {
                Some(Msg::Resource(resources::Event::Reload))
            }
            Explore if !self.apk.is_empty() => Some(Msg::Explorer(explorer::Event::Reload)),
            _ => None,
        }
    }
    pub(super) fn shortcut(&mut self, action: Action) -> Task<Msg> {
        let msg = match action {
            Action::SaveEdit if self.page == Explore => Msg::Explorer(explorer::Event::Save),
            Action::Folder => Msg::Browse(Field::OpenFolder),
            Action::Console => Msg::ToggleConsole,
            Action::SaveEdit if self.page == Tool(Job::Check) => Msg::Save,
            Action::Open => Msg::Browse(Field::Apk),
            Action::Page(page) => Msg::Page(page),
            Action::Run => match self.run_action() {
                Some(m) => m,
                None => return Task::none(),
            },
            Action::Code if self.page == Explore => {
                return self.explorer_event(explorer::Event::Selection(
                    explorer::selection::Action::Find,
                ));
            }
            Action::Find | Action::Code if self.page == Page::Resources => {
                return iced::widget::operation::focus("resource-filter");
            }
            Action::Find if self.page == Explore => {
                let _ = self.browse(explorer::browser::Action::Tab(
                    explorer::browser::Tab::Classes,
                ));
                return iced::widget::operation::focus("classes-filter");
            }
            Action::Previous if self.page == Explore => Msg::Explorer(explorer::Event::Next(true)),
            Action::Next if self.page == Explore => Msg::Explorer(explorer::Event::Next(false)),
            _ => return Task::none(),
        };
        self.update(msg)
    }
    pub(super) fn navigate(&mut self, page: Page) -> Task<Msg> {
        self.overview.visible = false;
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
                folder: if page == Tool(Job::Build) {
                    String::new()
                } else {
                    self.folder.clone()
                },
                ..Default::default()
            });
        self.tabs.push((
            self.page,
            TabState {
                console_open: std::mem::replace(&mut self.console_open, next.console_open),
                status: std::mem::replace(&mut self.status, next.status),
                console: std::mem::replace(&mut self.console, next.console),
                filter: std::mem::replace(&mut self.console_filter, next.filter),
                reveal: std::mem::replace(&mut self.reveal, next.reveal),
                folder: std::mem::replace(&mut self.folder, next.folder),
            },
        ));
        self.explorer.reset_modifier();
        self.page = page;
        if page == Page::Resources {
            return self.ensure_resources();
        }
        if page == Tool(Job::Patch) && self.script_support.is_none() {
            return self.check_script_support();
        }
        if page == Explore {
            return self.explore();
        }
        Task::none()
    }

    fn check_script_support(&mut self) -> Task<Msg> {
        if self.apk.is_empty() {
            return Task::none();
        }
        let path = PathBuf::from(&self.apk);
        let id = self.script_check;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || pulse_workflows::patch::supports_scripts(&path))
                    .await
                    .unwrap_or(false)
            },
            move |supported| Msg::ScriptSupport(id, supported),
        )
    }

    pub(super) fn select_apk(&mut self, value: String) -> Task<Msg> {
        if crate::import::bundle(std::path::Path::new(&value)) {
            return self.open_bundle(value.into());
        }
        if self.apk != value && (self.resources.changed() || self.resources.locked()) {
            return self.resource_action(resources::Action::Switch(value));
        }
        self.select_confirmed(value)
    }
    pub(crate) fn select_confirmed(&mut self, value: String) -> Task<Msg> {
        self.build_panel = Default::default();
        if value != self.apk {
            if !self.save_editor() {
                return Task::none();
            }
            if let Err(err) = self.save_library() {
                self.status = err.to_string();
            }
            self.overview = overview_ui::State {
                generation: self.overview.generation.wrapping_add(1),
                ..Default::default()
            };
            self.resources = Default::default();
            self.apk = value;
            self.report = None;
            self.patch = Default::default();
            self.device.package.clear();
            self.device.activity.clear();
            self.device.pending = None;
            self.explorer.reset();
        }
        self.remember_apk();
        self.patch.mode = PatchMode::Version;
        self.script_check += 1;
        self.script_support = None;
        let summary = self.load_overview();
        let page = if self.page == Tool(Job::Patch) {
            self.check_script_support()
        } else if self.page == Page::Resources {
            self.ensure_resources()
        } else if self.page == Explore {
            self.explore()
        } else {
            Task::none()
        };
        Task::batch([summary, page])
    }
    pub(super) fn apk_picker(&self, tight: bool) -> Element<'_, Msg> {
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
        let mut details = row![].spacing(6).align_y(iced::Center);
        if !name.is_empty()
            && let Some(Ok(info)) = &self.overview.result
        {
            details = details
                .push(import::format_badge("APK"))
                .push(
                    text(explorer::short(hint, 15))
                        .size(12)
                        .width(Fill)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .push(text(format!("{:.1} MiB", info.data.size as f64 / 1048576.)).size(12));
        } else {
            details = details.push(text(explorer::short(hint, 34)).size(13));
        }
        let picker = column![
            row![
                icon(design::OPEN_FILE),
                text(self.tr("OpenApk")).size(15).font(MEDIUM),
                space().width(Fill),
                text(self.keys.chord("O")).size(12)
            ]
            .spacing(9)
            .align_y(iced::Center),
            details
        ]
        .spacing(5);
        let open = button(picker)
            .width(Fill)
            .padding(if tight { 6 } else { 12 })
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
    fn analyser_shortcut_prefers_shared_apk_then_folder() {
        let mut app = App::new();
        app.page = Reports;
        app.project = "decoded".into();
        app.apk.clear();
        assert!(matches!(app.run_action(), Some(Msg::ScanFolder)));
        app.apk = "selected.apk".into();
        assert!(matches!(app.run_action(), Some(Msg::ScanApk)));
        app.apk.clear();
        app.project.clear();
        assert!(app.run_action().is_none());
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
        app.running = Some(Running::new(log, None));
        let _ = app.update(key("2"));
        assert_eq!(app.page, Tool(Job::Build));
    }
}
