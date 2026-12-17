use super::*;
use iced::widget::column;
use pulse_platform::device::{Action, Request};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Devices {
    pub(super) package: String,
    pub(super) activity: String,
    apps: Vec<String>,
    pub(super) pending: Option<Request>,
    pub recording: Option<Instant>,
}
#[derive(Debug, Clone)]
pub(super) enum Event {
    Action(Action),
    Confirm,
    Dismiss,
    Package(String),
    Activity(String),
    Completed(Action, Result<Vec<String>, String>),
    Detect,
    Detected(Result<String, String>),
    Record,
    Destination(Option<PathBuf>),
}

impl App {
    pub(super) fn reset_device(&mut self) {
        self.device.apps.clear();
        self.device.pending = None;
        self.device.package.clear();
        self.device.activity.clear();
    }

    fn submit_device(&mut self, request: Request) -> Task<Msg> {
        if request.serial != self.serial
            || !self.devices.contains(&self.serial)
            || !self.settings.is_device_tools_enabled
        {
            return Task::none();
        }
        if let Err(error) = request.command(&self.settings) {
            self.status = self.tr_error(&error);
            return Task::none();
        }
        self.reveal = None;
        let action = request.action;
        let (tx, log) = mpsc::channel(128);
        let (stop, cancel) = oneshot::channel();
        self.running = Some(Running {
            log,
            stop: Some(stop),
        });
        self.console.clear();
        self.console_filter.clear();
        self.status = format!("{} • {}", self.tr(action.key()), self.serial);
        Task::perform(request.run(self.settings.clone(), tx, cancel), move |r| {
            Msg::Device(Event::Completed(action, r))
        })
    }

    pub(super) fn device_event(&mut self, event: Event) -> Task<Msg> {
        match event {
            Event::Completed(action, result) => {
                self.drain();
                self.running = None;
                match result {
                    Ok(apps) => {
                        if matches!(action, Action::Packages | Action::ThirdParty) {
                            self.device.apps = apps;
                        }
                        if action == Action::Uninstall {
                            self.device.apps.retain(|p| p != &self.device.package)
                        }
                        if action == Action::Reboot {
                            self.serial.clear();
                            self.devices.clear();
                            self.reset_device()
                        }
                        self.status =
                            format!("{} • {}", self.tr(action.key()), self.tr("Complete"));
                    }
                    Err(e) => self.status = self.tr_error(&e),
                }
            }
            Event::Detected(result) => {
                self.running = None;
                match result {
                    Ok(name) => {
                        self.device.package = name;
                        self.device.activity.clear();
                        self.status.clear();
                    }
                    Err(e) => self.status = self.tr_error(&e),
                }
            }
            Event::Destination(file) => {
                self.running = None;
                self.status.clear();
                if let Some(path) = file
                    && !self.closing
                    && self.devices.contains(&self.serial)
                {
                    let (tx, log) = mpsc::channel(32);
                    let (stop, cancel) = oneshot::channel();
                    self.running = Some(Running {
                        log,
                        stop: Some(stop),
                    });
                    self.device.recording = Some(Instant::now());
                    self.console.clear();
                    self.console_filter.clear();
                    return Task::perform(
                        pulse_platform::device::recording::capture(
                            self.settings.clone(),
                            self.serial.clone(),
                            path,
                            cancel,
                            tx,
                        ),
                        |r| Msg::Done(None, r.map(Some)),
                    );
                }
            }
            _ if self.running.is_some() || self.page != Tool(Job::Devices) => (),
            Event::Package(p) => {
                self.device.package = p;
                self.device.activity.clear()
            }
            Event::Activity(a) => self.device.activity = a,
            Event::Dismiss => self.device.pending = None,
            Event::Confirm => {
                if let Some(request) = self.device.pending.take() {
                    return self.submit_device(request);
                }
            }
            Event::Action(action) => {
                if !self.devices.contains(&self.serial) {
                    return Task::none();
                }
                let request = Request {
                    serial: self.serial.clone(),
                    action,
                    package: self.device.package.trim().into(),
                    activity: self.device.activity.trim().into(),
                    apk: self.apk.clone().into(),
                };
                if let Err(e) = request.command(&self.settings) {
                    self.status = self.tr_error(&e);
                    return Task::none();
                }
                if action.confirm() {
                    self.device.pending = Some(request)
                } else {
                    return self.submit_device(request);
                }
            }
            Event::Detect => {
                let path = PathBuf::from(&self.apk);
                let (_tx, log) = mpsc::channel(1);
                self.running = Some(Running { log, stop: None });
                self.status = self.tr("Reading").into();
                return Task::perform(
                    async move { pulse_platform::device::detect(&path).await },
                    |r| Msg::Device(Event::Detected(r)),
                );
            }
            Event::Record => {
                if !self.settings.is_device_tools_enabled || !self.devices.contains(&self.serial) {
                    return Task::none();
                }
                self.reveal = None;
                let (_tx, log) = mpsc::channel(1);
                self.running = Some(Running { log, stop: None });
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_file_name("PulseAPK.mp4")
                            .add_filter("MP4", &["mp4"])
                            .save_file()
                            .await
                            .map(|f| f.path().to_owned())
                    },
                    |path| Msg::Device(Event::Destination(path)),
                );
            }
        }
        if self.closing && self.running.is_none() {
            return iced::exit();
        }
        Task::none()
    }

    pub(super) fn devices_view(&self) -> Column<'_, Msg> {
        let idle = self.running.is_none();
        let selected = idle && !self.serial.is_empty() && self.devices.contains(&self.serial);
        let dev = &self.device;
        if let Some(live) = &self.inspector {
            return self.debugger_panel(live);
        }
        if let Some(req) = &dev.pending {
            let target = match req.action {
                Action::Install => req.apk.display().to_string(),
                Action::Reboot => String::new(),
                _ => req.package.clone(),
            };
            return column![
                text(self.tr(req.action.key())).size(21),
                text(format!("{}  •  {}", req.serial, target)),
                text(self.tr(match req.action {
                    Action::Clear | Action::Uninstall => "EraseWarning",
                    Action::Install => "InstallWarning",
                    _ => "ConfirmWarning",
                })),
                row![
                    button(self.tr("Cancel")).on_press(Msg::Device(Event::Dismiss)),
                    button(self.tr("Confirm"))
                        .style(button::danger)
                        .on_press(Msg::Device(Event::Confirm))
                ]
                .spacing(12)
            ]
            .spacing(16);
        }
        let action = |a: Action| {
            button(text(self.tr(a.key())).size(14))
                .style(button::secondary)
                .on_press_maybe(
                    (selected
                        && (!a.package_required() || !dev.package.trim().is_empty())
                        && (a != Action::Install || !self.apk.is_empty())
                        && (a != Action::Activity || !dev.activity.trim().is_empty()))
                    .then_some(Msg::Device(Event::Action(a))),
                )
        };
        let mut body = column![
            row![
                button(self.tr("DeviceToolsRefreshDevices"))
                    .on_press_maybe(idle.then_some(Msg::Start(Job::Devices))),
                pick_list(
                    self.devices.as_slice(),
                    (!self.serial.is_empty()).then_some(&self.serial),
                    Msg::Serial
                )
                .menu_style(crate::design::dropdown)
                .placeholder(self.tr("Serial"))
                .width(Fill),
                button(self.tr("Info"))
                    .on_press_maybe(selected.then_some(Msg::Start(Job::DeviceInfo)))
            ]
            .spacing(9),
            row![
                button(self.tr("DeviceToolsScreenshot"))
                    .style(button::secondary)
                    .on_press_maybe(selected.then_some(Msg::Screenshot)),
                button(self.tr("Record"))
                    .on_press_maybe(selected.then_some(Msg::Device(Event::Record))),
                action(Action::Reboot)
            ]
            .spacing(9)
        ]
        .spacing(12);
        if self.can_log_source() {
            body = body.push(
                button(self.tr("DebugLog"))
                    .on_press_maybe(selected.then_some(Msg::Source(source_debug::Event::Logs))),
            );
        }
        if self.script_support == Some(true)
            && self.settings.frida_fixture_debug
            && self.settings.is_device_tools_enabled
        {
            body = body.push(self.fixture_panel(selected));
            if self.debug.is_some() {
                return body;
            }
        }
        if dev.recording.is_some() {
            return body;
        }
        body = body
            .push(
                row![
                    button(self.tr("Detect"))
                        .style(button::secondary)
                        .on_press_maybe(
                            (idle && !self.apk.is_empty()).then_some(Msg::Device(Event::Detect))
                        ),
                    action(Action::Install)
                ]
                .spacing(9),
            )
            .push(row![action(Action::Packages), action(Action::ThirdParty)].spacing(9))
            .push(
                self.clearable("com.example.app", &dev.package)
                    .padding(8)
                    .on_input_maybe(idle.then_some(|v| Msg::Device(Event::Package(v)))),
            );
        if !dev.apps.is_empty() {
            let matches = dev
                .apps
                .iter()
                .filter(|s| s.contains(dev.package.trim()))
                .cloned()
                .collect::<Vec<_>>();
            let count = matches.len();
            body = body.push(
                pick_list(matches, None::<String>, |v| Msg::Device(Event::Package(v)))
                    .menu_style(crate::design::dropdown)
                    .placeholder(format!("{} ({count})", self.tr("Package")))
                    .width(Fill),
            );
        }
        body.push(
            row![
                action(Action::Launch),
                action(Action::Settings),
                action(Action::Path)
            ]
            .spacing(9),
        )
        .push(
            row![
                self.clearable(".MainActivity", &dev.activity)
                    .padding(8)
                    .on_input_maybe(idle.then_some(|v| Msg::Device(Event::Activity(v)))),
                action(Action::Activity)
            ]
            .spacing(9),
        )
        .push(
            row![
                action(Action::Stop),
                action(Action::Clear),
                action(Action::Uninstall)
            ]
            .spacing(9),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn package_list_tracks_successful_device_actions_only() {
        let mut app = App::new();
        app.page = Tool(Job::Devices);
        app.serial = "emulator-5554".into();
        app.devices = vec![app.serial.clone()];
        let _ = app.device_event(Event::Completed(
            Action::Packages,
            Ok(vec!["org.demo".into(), "org.keep".into()]),
        ));
        let _ = app.device_event(Event::Package("org.demo".into()));
        let _ = app.device_event(Event::Completed(Action::Uninstall, Err("offline".into())));
        assert_eq!(app.device.apps, ["org.demo", "org.keep"]);
        let _ = app.device_event(Event::Completed(Action::Uninstall, Ok(vec![])));
        assert_eq!(app.device.apps, ["org.keep"]);
        let _ = app.device_event(Event::Completed(Action::Reboot, Ok(vec![])));
        assert!(app.device.apps.is_empty() && app.device.package.is_empty());
        assert!(app.serial.is_empty() && app.devices.is_empty());
    }

    #[test]
    fn destructive_actions_require_an_explicit_confirmation() {
        let mut app = App::new();
        app.settings.is_device_tools_enabled = true;
        app.page = Tool(Job::Devices);
        app.devices = vec!["test".into()];
        app.serial = "test".into();
        app.device.package = "org.example.app".into();
        for action in [
            Action::Clear,
            Action::Uninstall,
            Action::Reboot,
            Action::Stop,
        ] {
            let _ = app.device_event(Event::Action(action));
            assert!(app.running.is_none());
            assert_eq!(app.device.pending.as_ref().unwrap().action, action);
            let _ = app.device_event(Event::Dismiss);
            assert!(app.device.pending.is_none());
        }
        let _ = app.device_event(Event::Action(Action::Clear));
        let _ = app.update(Msg::Serial("other".into()));
        let _ = app.device_event(Event::Confirm);
        assert!(app.running.is_none());
    }

    #[test]
    fn all_action_labels_are_localized() {
        for index in 0..i18n::LANGUAGES.len() {
            for action in [
                Action::Install,
                Action::Launch,
                Action::Activity,
                Action::Settings,
                Action::Stop,
                Action::Clear,
                Action::Uninstall,
                Action::Reboot,
                Action::Packages,
                Action::ThirdParty,
                Action::Path,
            ] {
                let key = action.key();
                assert!(i18n::lookup(i18n::LANGUAGES[index].0, key).is_some());
                assert!(!i18n::label(index, key).is_empty());
            }
        }
    }
}
