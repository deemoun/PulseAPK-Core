use super::*;
use iced::widget::{column, mouse_area, opaque, row, stack};
use navigation::{Action, PAGES};

pub(super) const HEADINGS: [&str; 5] = ["BarFile", "BarEdit", "BarView", "BarTools", "BarHelp"];
const HEIGHT: f32 = 36.;
const WIDTH: f32 = 94.;

use iced::keyboard::key::Named;

impl App {
    pub(super) fn commands(&self, menu: usize) -> Vec<(&'static str, String, Option<Msg>)> {
        let modifier = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let mut commands = Vec::new();
        let mut add = |key: &'static str, keys: &str, msg: Option<Msg>| {
            let keys = self.keys.label(keys);
            let shortcut = if keys.is_empty() {
                String::new()
            } else if matches!(keys, "F3" | "F1") {
                keys.into()
            } else {
                format!("{modifier}{keys}").replace("⌘Shift+", "⇧⌘")
            };
            commands.push((key, shortcut, msg))
        };
        let shortcut = |a| Some(Msg::Shortcut(a));
        let explore = self.page == Explore && !self.overview.visible;
        use explorer::work::{Action as Code, msg as code};
        match menu {
            0 => {
                add("OpenApk", "O", shortcut(Action::Open));
                add("RecentApks", "", Some(palette::open(palette::Mode::Recent)));
                add(
                    "CommandPalette",
                    "Shift+P",
                    Some(palette::open(palette::Mode::Commands)),
                );
                if explore {
                    add(
                        "ArchiveFiles",
                        "",
                        Some(Msg::Archive(explorer::archive::Action::Show)),
                    );
                    add("QuickOpen", "P", Some(palette::open(palette::Mode::Quick)));
                    add(
                        "NewClassTab",
                        "",
                        Some(palette::open(palette::Mode::Classes)),
                    );
                }
                add(
                    "OverviewApk",
                    "",
                    (!self.apk.is_empty()).then_some(Msg::Overview),
                );
                add(
                    "CloseTab",
                    "W",
                    explore.then_some(if self.explorer.in_archive() {
                        Msg::Archive(explorer::archive::Action::CloseActive)
                    } else {
                        code(Code::CloseCurrent)
                    }),
                );
                add("OpenDecoded", "Shift+O", shortcut(Action::Folder));
                add(
                    "Save",
                    "S",
                    (explore || self.page == Tool(Job::Check))
                        .then_some(Msg::Shortcut(Action::SaveEdit)),
                );
                add("MenuSettings", ",", Some(Msg::Page(Tool(Job::Check))));
                add("BarQuit", "", Some(Msg::Close));
            }
            1 => {
                add(
                    "ClassFilter",
                    "Shift+F",
                    explore.then_some(Msg::Shortcut(Action::Find)),
                );
                add(
                    "FindCode",
                    "F",
                    explore.then_some(Msg::Shortcut(Action::Code)),
                );
                add(
                    "NextMatch",
                    "F3",
                    explore.then_some(Msg::Shortcut(Action::Next)),
                );
                if explore && self.explorer.is_editing() {
                    use explorer::lines::{self, Command::*};
                    add("DuplicateLines", "D", Some(lines::msg(Duplicate)));
                    add("CommentLines", "/", Some(lines::msg(Comment)));
                    add("MoveUpLines", "", Some(lines::msg(Up)));
                    add("MoveDownLines", "", Some(lines::msg(Down)));
                }
                add("GoLine", "G", explore.then_some(code(Code::Go)));
                add("ReplaceText", "H", explore.then_some(code(Code::Replace)));
                add(
                    "RichCopy",
                    "",
                    (explore && self.explorer.has_code() && !self.explorer.in_archive()).then_some(
                        explorer::selection::msg(explorer::selection::Action::RichCopy),
                    ),
                );
                add(
                    "CopyLog",
                    "",
                    (!self.console.is_empty()).then_some(Msg::Copy),
                );
            }
            2 => {
                for (i, (page, key, _)) in PAGES.into_iter().take(6).enumerate() {
                    if page != Tool(Job::Devices) || self.settings.is_device_tools_enabled {
                        add(key, &(i + 1).to_string(), Some(Msg::Page(page)))
                    }
                }
                add("ResourceExplorer", "0", Some(Msg::Page(Page::Resources)));
                add("ToggleRail", "", Some(Msg::Rail));
                add("Performance", "", Some(Msg::Monitor));
                if explore {
                    use explorer::studio::{self, Action as Panel};
                    for (key, cmd) in [
                        ("HideDock", Panel::Show),
                        ("CodeSearch", Panel::Search),
                        ("CodeOptions", Panel::Options),
                    ] {
                        add(key, "", Some(studio::msg(cmd)));
                    }
                }
                add("FullCode", "", explore.then_some(code(Code::Full)));
                add("ConsoleLog", "`", Some(Msg::ToggleConsole));
            }
            3 => {
                let key = match self.page {
                    Explore | Page::Resources => "Rescan",
                    Reports => "Structure",
                    Tool(Job::Devices) => "DeviceToolsRefreshDevices",
                    Tool(Job::Check) => "Check",
                    _ => "Run",
                };
                add(key, "Enter", self.run_action());
                if matches!(self.page, Reports | Tool(Job::Build)) {
                    add(
                        "DecodeHere",
                        "",
                        (!self.apk.is_empty()).then_some(Msg::PrepareProject),
                    );
                }
                if explore {
                    let enabled = self.explorer.has_changes();
                    add(
                        "MenuBuild",
                        "",
                        enabled.then_some(Msg::Explorer(explorer::Event::Build(false))),
                    );
                    add(
                        "RebuildSign",
                        "",
                        enabled.then_some(Msg::Explorer(explorer::Event::Build(true))),
                    );
                }
                if self.settings.is_device_tools_enabled {
                    add(
                        "DeviceToolsHeader",
                        "7",
                        Some(Msg::Page(Tool(Job::Devices))),
                    );
                }
                add(
                    "ResetLayout",
                    "",
                    Some(Msg::Archive(explorer::archive::Action::Reset)),
                );
                add("MenuSettings", "8", Some(Msg::Page(Tool(Job::Check))));
            }
            _ => {
                add(
                    "Shortcuts",
                    "F1",
                    Some(palette::open(palette::Mode::Shortcuts)),
                );
                add("MenuAbout", "9", Some(Msg::Page(About)));
                add(
                    "About_ProjectPage",
                    "",
                    Some(Msg::Website(Website::Project)),
                );
                add("SupportWork", "", Some(Msg::Website(Website::Support)));
            }
        }
        commands
    }
    pub(super) fn menu_key(&mut self, key: Named) -> Task<Msg> {
        let Some(menu) = self.menu else {
            return Task::none();
        };
        match key {
            Named::ArrowLeft | Named::ArrowRight => {
                let shift = if key == Named::ArrowRight {
                    1
                } else {
                    HEADINGS.len() - 1
                };
                return self.update(Msg::Menu(Some((menu + shift) % HEADINGS.len())));
            }
            Named::ArrowUp | Named::ArrowDown => {
                let items = self.commands(menu);
                let n = items.len();
                let down = key == Named::ArrowDown;
                let start = self.menu_cursor.unwrap_or(if down { n - 1 } else { 0 });
                self.menu_cursor = (1..=n)
                    .map(|step| (start + if down { step } else { n - step }) % n)
                    .find(|i| items[*i].2.is_some());
            }
            Named::Enter => {
                if let Some(i) = self.menu_cursor
                    && let Some((_, _, Some(msg))) = self.commands(menu).into_iter().nth(i)
                {
                    return self.update(msg);
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn with_menubar<'a>(&'a self, body: Element<'a, Msg>) -> Element<'a, Msg> {
        #[cfg(any(windows, target_os = "macos"))]
        if self.native.ready && self.menu.is_none() {
            return body;
        }
        let idle = self.running.is_none();
        let mut bar = row![].padding([0, 8]).align_y(iced::Center).height(HEIGHT);
        for (i, key) in HEADINGS.iter().enumerate() {
            let active = self.menu == Some(i);
            let item = button(text(self.tr(key)).size(14).center().width(Fill))
                .style(move |t, status| {
                    if active {
                        design::secondary(t, status)
                    } else {
                        button::text(t, status)
                    }
                })
                .width(WIDTH)
                .padding([6, 2])
                .on_press_maybe(idle.then_some(Msg::Menu((!active).then_some(i))));
            let mut area = mouse_area(item);
            if self.menu.is_some() && !active {
                area = area.on_enter(Msg::Menu(Some(i)))
            }
            bar = bar.push(area);
        }
        let mut blank = mouse_area(space().width(Fill).height(HEIGHT));
        if self.menu.is_some() {
            blank = blank.on_press(Msg::Menu(None))
        }
        let bar = container(bar.push(blank)).width(Fill).style(design::rail);
        let mut layers = stack![body].height(Fill).width(Fill);
        if let Some(menu) = self.menu {
            let mut list = column![].width(324).padding(5).spacing(1);
            for (i, (key, keys, action)) in self.commands(menu).into_iter().enumerate() {
                let selected = self.menu_cursor == Some(i);
                let checked = matches!(action,Some(Msg::ToggleConsole) if self.console_visible())
                    || matches!(action,Some(Msg::Page(p)) if p==self.page);
                let label = row![
                    text(if checked { "✓" } else { "" }).width(18),
                    text(self.tr(key)).width(Fill).size(14),
                    text(keys).size(12).style(design::muted)
                ]
                .align_y(iced::Center);
                list = list.push(
                    button(label)
                        .padding([7, 10])
                        .width(Fill)
                        .style(move |t, status| {
                            if selected {
                                design::secondary(t, status)
                            } else {
                                button::text(t, status)
                            }
                        })
                        .on_press_maybe(action),
                );
            }
            layers = layers
                .push(opaque(
                    mouse_area(space().width(Fill).height(Fill)).on_press(Msg::Menu(None)),
                ))
                .push(row![
                    space().width(8. + WIDTH * menu as f32),
                    opaque(container(scrollable(list)).style(design::popup))
                ]);
        }
        column![bar, layers].height(Fill).into()
    }
}
