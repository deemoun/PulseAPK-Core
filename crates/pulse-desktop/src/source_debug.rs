use super::*;
use iced::widget::column;
use pulse_platform::source_debug::{self as backend, Output};

#[derive(Default)]
pub(super) struct Source {
    pub active: bool,
    root: Option<PathBuf>,
    script: Option<PathBuf>,
    pub output: Option<Output>,
    setup: bool,
}

#[derive(Debug, Clone)]
pub(super) enum Event {
    Switch(bool),
    Browse,
    Root(PathBuf),
    Pick,
    Script(Option<PathBuf>),
    Setup(bool),
    Copy,
    Build,
    Built(Result<Output, String>),
    Use,
    Logs,
}

impl App {
    pub(super) fn source_event(&mut self, event: Event) -> Task<Msg> {
        use Event::*;
        if let Built(result) = event {
            self.source.output = result.as_ref().ok().cloned();
            return self.update(Msg::Done(None, result.map(|o| Some(o.apk))));
        }
        if matches!(event, Logs) {
            if self.page == Tool(Job::Devices)
                && self.running.is_none()
                && self.can_log_source()
                && self.devices.contains(&self.serial)
            {
                let (tx, log) = mpsc::channel(128);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.console_filter.clear();
                self.console_open = Some(true);
                self.status = self.tr("DebugLog").into();
                return Task::perform(
                    pulse_platform::device::debug_log(
                        self.settings.clone(),
                        self.serial.clone(),
                        self.device.package.clone(),
                        tx,
                        cancel,
                    ),
                    |r| Msg::Done(None, r.map(|_| None)),
                );
            }
            return Task::none();
        }
        if self.running.is_some() || self.page != Tool(Job::Patch) {
            return Task::none();
        }
        match event {
            Switch(active) => self.source.active = active,
            _ if !self.source.active => (),
            Browse => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_folder()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    |p| p.map_or(Msg::Tick, |v| Msg::Source(Root(v))),
                );
            }
            Root(path) => {
                if self.source.root.as_ref().is_some_and(|old| old != &path) {
                    self.source.script = None;
                }
                self.source.root = Some(path);
                self.source.output = None;
            }
            Pick => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("JavaScript", &["js"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    |p| p.map_or(Msg::Tick, |v| Msg::Source(Script(Some(v)))),
                );
            }
            Script(path) => {
                self.source.script = path;
                self.source.output = None;
            }
            Setup(on) => self.source.setup = on,
            Copy => return iced::clipboard::write(backend::SETUP.into()),
            Build => {
                let Some(root) = self.source.root.clone() else {
                    return Task::none();
                };
                let (tx, log) = mpsc::channel(128);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.console_filter.clear();
                self.reveal = None;
                self.status = self.tr("Running").into();
                self.source.output = None;
                return Task::perform(
                    backend::build(
                        root,
                        self.source.script.clone(),
                        self.settings.clone(),
                        tx,
                        cancel,
                    ),
                    |r| Msg::Source(Built(r)),
                );
            }
            Use => {
                if let Some(out) = self.source.output.clone() {
                    let value = out.apk.display().to_string();
                    let check = self.select_apk(value.clone());
                    if self.apk == value {
                        self.device.package = out.package;
                        if self.settings.is_device_tools_enabled {
                            return Task::batch([check, self.navigate(Tool(Job::Devices))]);
                        }
                        self.source.active = false;
                        return check;
                    }
                }
            }
            Built(_) | Logs => unreachable!(),
        }
        Task::none()
    }

    pub(super) fn can_log_source(&self) -> bool {
        self.settings.is_device_tools_enabled
            && self.source.output.as_ref().is_some_and(|o| {
                o.apk == std::path::Path::new(&self.apk) && o.package == self.device.package
            })
    }

    pub(super) fn patch_tabs(&self) -> Element<'_, Msg> {
        let tab = |active: bool, label| {
            button(text(self.tr(label)).size(15))
                .padding([9, 14])
                .style(move |t, status| design::nav(t, status, self.source.active == active))
                .on_press_maybe(
                    self.running
                        .is_none()
                        .then_some(Msg::Source(Event::Switch(active))),
                )
        };
        row![tab(false, "MenuPatch"), tab(true, "SourceDebug")]
            .spacing(9)
            .wrap()
            .into()
    }

    pub(super) fn source_panel(&self) -> Column<'_, Msg> {
        use Event::*;
        let s = &self.source;
        let idle = self.running.is_none();
        let action = |key, ev| {
            button(self.tr(key))
                .style(design::secondary)
                .padding(9)
                .on_press_maybe(idle.then_some(Msg::Source(ev)))
        };
        let mut body = column![
            text(self.tr("DebugIntro")).size(14),
            row![
                text(
                    s.root
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| self.tr("DebugRoot").into())
                )
                .width(Fill)
                .size(14),
                action("Browse", Browse)
            ]
            .spacing(10)
            .align_y(iced::Center),
            checkbox(s.setup)
                .label(self.tr("DebugSetup"))
                .style(design::checkbox)
                .on_toggle(|v| Msg::Source(Setup(v)))
        ]
        .spacing(12);
        if s.setup {
            body = body.push(
                container(
                    column![
                        text(backend::SETUP.trim()).font(Font::MONOSPACE).size(13),
                        action("Copy", Copy)
                    ]
                    .spacing(8),
                )
                .padding(12)
                .style(design::console),
            );
        }
        body = body
            .push(text(self.tr("PatchScriptProfile")).font(MEDIUM))
            .push(
                row![
                    action("HelloScript", Script(None)),
                    action("AttachScript", Pick)
                ]
                .spacing(9)
                .wrap(),
            )
            .push(
                container(
                    text(
                        s.script
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| backend::HELLO.trim().into()),
                    )
                    .size(13)
                    .font(Font::MONOSPACE),
                )
                .padding(12)
                .width(Fill)
                .style(design::console),
            )
            .push(text(self.tr("DebugTrust")).size(13).style(design::muted))
            .push(
                button(text(self.tr("BuildDebug")).font(MEDIUM))
                    .padding([10, 18])
                    .on_press_maybe((idle && s.root.is_some()).then_some(Msg::Source(Build))),
            );
        if let Some(out) = &s.output {
            let abis = if out.abis.is_empty() {
                self.tr("NoNativeLibs").to_owned()
            } else {
                out.abis.join(", ")
            };
            body = body
                .push(text(format!("{}  ·  {abis}", out.package)).font(MEDIUM))
                .push(action(
                    if self.settings.is_device_tools_enabled {
                        "DeviceToolsHeader"
                    } else {
                        "UseBuilt"
                    },
                    Use,
                ));
        }
        body
    }
}
