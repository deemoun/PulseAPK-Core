use iced::{
    Element, Fill, Font, Subscription, Task, Theme,
    widget::{button, checkbox, column, container, row, scrollable, space, text, text_input},
};
use pulse_core::{Job, Settings};
use pulse_platform::profile;
use std::{path::PathBuf, time::Duration};
use tokio::sync::{mpsc, oneshot};

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .title("PulseAPK • Rust preview")
        .theme(|app: &App| {
            if app.settings.theme_mode == "light_mode" {
                Theme::Light
            } else {
                Theme::TokyoNight
            }
        })
        .subscription(App::subscription)
        .window_size((1020., 740.))
        .run()
}

#[derive(Clone, Copy, Debug)]
enum Field {
    Input(Job),
    Output,
    Java,
    Apktool,
    Signer,
    Adb,
}
#[derive(Clone, Debug)]
enum Msg {
    Page(Job),
    Edit(Field, String),
    Browse(Field),
    Devices(bool),
    Light(bool),
    Save,
    Install,
    Installed(Result<(PathBuf, PathBuf), String>),
    Start,
    Cancel,
    Tick,
    Done(Result<Option<PathBuf>, String>),
    Copy,
}
struct Running {
    log: mpsc::Receiver<String>,
    stop: Option<oneshot::Sender<()>>,
}
struct App {
    settings: Settings,
    page: Job,
    apk: String,
    project: String,
    unsigned: String,
    folder: String,
    status: String,
    console: String,
    running: Option<Running>,
}

impl App {
    fn new() -> Self {
        let legacy = std::env::current_exe()
            .ok()
            .map(|p| p.with_file_name("settings.json"));
        let (settings, status) = profile::root()
            .and_then(|root| profile::load(&root, legacy.as_deref()))
            .unwrap_or_else(|e| (Settings::default(), format!("Settings error: {e}")));
        Self {
            settings,
            status,
            page: Job::Decode,
            apk: String::new(),
            project: String::new(),
            unsigned: String::new(),
            folder: String::new(),
            console: String::new(),
            running: None,
        }
    }

    fn subscription(&self) -> Subscription<Msg> {
        if self.running.is_some() {
            iced::time::every(Duration::from_millis(80)).map(|_| Msg::Tick)
        } else {
            Subscription::none()
        }
    }

    fn drain(&mut self) {
        if let Some(job) = self.running.as_mut() {
            while let Ok(chunk) = job.log.try_recv() {
                self.console.push_str(&chunk)
            }
            let cut = self
                .console
                .floor_char_boundary(self.console.len().saturating_sub(32000));
            self.console.drain(..cut);
        }
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick => self.drain(),
            Msg::Copy => return iced::clipboard::write(self.console.clone()),
            Msg::Cancel => {
                if let Some(stop) = self.running.as_mut().and_then(|r| r.stop.take()) {
                    let _ = stop.send(());
                    self.status = "Cancelling…".into()
                }
            }
            Msg::Installed(result) => {
                self.drain();
                self.running = None;
                self.status = match result {
                    Ok((apktool, signer)) => {
                        self.settings.apktool_path = apktool.display().to_string();
                        self.settings.ubersign_path = signer.display().to_string();
                        "Verified both tools. Save settings to keep these paths.".into()
                    }
                    Err(e) => e,
                }
            }
            Msg::Done(result) => {
                self.drain();
                self.running = None;
                self.status = match result {
                    Ok(Some(path)) => {
                        let value = path.display().to_string();
                        match self.page {
                            Job::Decode => self.project = value.clone(),
                            Job::Build => self.unsigned = value.clone(),
                            _ => (),
                        }
                        format!("Saved to {value}")
                    }
                    Ok(None) => "Complete. See the console for details.".into(),
                    Err(e) => e,
                };
                self.console.push_str(&format!("\n{}\n", self.status));
            }
            _ if self.running.is_some() => (),
            Msg::Page(page) => self.page = page,
            Msg::Devices(on) => self.settings.is_device_tools_enabled = on,
            Msg::Light(on) => {
                self.settings.theme_mode = if on { "light_mode" } else { "dark_mode" }.into()
            }
            Msg::Save => {
                self.status =
                    match profile::root().and_then(|root| profile::save(&root, &self.settings)) {
                        Ok(()) => "Preview settings saved.".into(),
                        Err(e) => e.to_string(),
                    }
            }
            Msg::Edit(field, value) => match field {
                Field::Input(Job::Decode) => self.apk = value,
                Field::Input(Job::Build) => self.project = value,
                Field::Input(Job::Sign) => self.unsigned = value,
                Field::Input(_) => (),
                Field::Output => self.folder = value,
                Field::Java => self.settings.java_path = value,
                Field::Apktool => self.settings.apktool_path = value,
                Field::Signer => self.settings.ubersign_path = value,
                Field::Adb => self.settings.adb_path = value,
            },
            Msg::Browse(field) => {
                return Task::perform(
                    async move {
                        let picker = rfd::AsyncFileDialog::new();
                        let handle = match field {
                            Field::Input(Job::Build) | Field::Output => picker.pick_folder().await,
                            Field::Input(_) => {
                                picker
                                    .add_filter("Android package", &["apk"])
                                    .pick_file()
                                    .await
                            }
                            _ => picker.pick_file().await,
                        };
                        handle.map(|h| h.path().display().to_string())
                    },
                    move |v| v.map_or(Msg::Tick, |v| Msg::Edit(field, v)),
                );
            }
            Msg::Install => {
                let (tx, log) = mpsc::channel(8);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.status = "Fetching Apktool and Uber APK Signer…".into();
                return Task::perform(
                    async move {
                        let root = profile::root().map_err(|e| e.to_string())?;
                        tokio::select! {
                            _=cancel=>Err("Cancelled".into()),
                            result=pulse_platform::tools::install(&root,tx)=>result.map_err(|e|e.to_string())
                        }
                    },
                    Msg::Installed,
                );
            }
            Msg::Start => {
                let (tx, log) = mpsc::channel(128);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.status = "Running…".into();
                return Task::perform(
                    pulse_workflows::run(
                        self.settings.clone(),
                        self.page,
                        self.input().into(),
                        self.folder.clone().into(),
                        tx,
                        cancel,
                    ),
                    Msg::Done,
                );
            }
        }
        Task::none()
    }

    fn input(&self) -> &str {
        match self.page {
            Job::Decode => &self.apk,
            Job::Build => &self.project,
            Job::Sign => &self.unsigned,
            _ => "",
        }
    }

    fn field<'a>(&self, label: &'static str, field: Field, value: &'a str) -> Element<'a, Msg> {
        let enabled = self.running.is_none();
        row![
            text(label).width(112).size(14),
            text_input("Choose a path", value)
                .padding(9)
                .on_input_maybe(enabled.then_some(move |v| Msg::Edit(field, v))),
            button("Browse…")
                .style(button::secondary)
                .on_press_maybe(enabled.then_some(Msg::Browse(field)))
        ]
        .align_y(iced::Center)
        .spacing(10)
        .into()
    }

    fn view(&self) -> Element<'_, Msg> {
        let idle = self.running.is_none();
        let mut nav = column![
            text("PulseAPK").size(27),
            text("RUST PREVIEW").size(11).font(Font::MONOSPACE),
            space().height(25)
        ]
        .spacing(8);
        for (page, name) in [
            (Job::Decode, "Decompile"),
            (Job::Build, "Build APK"),
            (Job::Sign, "Sign APK"),
            (Job::Devices, "Device Tools"),
            (Job::Check, "Settings"),
        ] {
            if page == Job::Devices && !self.settings.is_device_tools_enabled {
                continue;
            }
            nav = nav.push(
                button(text(name).size(15))
                    .padding(11)
                    .width(Fill)
                    .style(if page == self.page {
                        button::primary
                    } else {
                        button::text
                    })
                    .on_press_maybe(idle.then_some(Msg::Page(page))),
            );
        }
        let (title, hint, action) = match self.page {
            Job::Decode => (
                "Decompile",
                "Extract an APK into a new project folder. Build APK will use the result.",
                "Decompile",
            ),
            Job::Build => (
                "Build APK",
                "Rebuild an Apktool project. Sign APK will use the unsigned result.",
                "Build APK",
            ),
            Job::Sign => (
                "Sign APK",
                "Align and sign an unsigned APK with the default debug key for local testing.",
                "Debug sign",
            ),
            Job::Devices => (
                "Device Tools",
                "List attached devices and emulators using ADB.",
                "Refresh devices",
            ),
            Job::Check => (
                "Settings",
                "Select trusted JARs or executables. Blank paths use commands on PATH.",
                "Check tools",
            ),
        };
        let mut body = column![text(title).size(30), text(hint).size(15)].spacing(14);
        if self.page == Job::Check {
            let s = &self.settings;
            body = body
                .push(self.field("Java", Field::Java, &s.java_path))
                .push(self.field("Apktool", Field::Apktool, &s.apktool_path))
                .push(self.field("APK Signer", Field::Signer, &s.ubersign_path))
                .push(self.field("ADB", Field::Adb, &s.adb_path))
                .push(
                    row![
                        checkbox(s.is_device_tools_enabled)
                            .label("Device Tools")
                            .on_toggle_maybe(idle.then_some(Msg::Devices)),
                        checkbox(s.theme_mode == "light_mode")
                            .label("Light theme")
                            .on_toggle_maybe(idle.then_some(Msg::Light))
                    ]
                    .spacing(24),
                );
        } else if self.page != Job::Devices {
            body = body
                .push(self.field(
                    if self.page == Job::Build {
                        "Project"
                    } else {
                        "Input APK"
                    },
                    Field::Input(self.page),
                    self.input(),
                ))
                .push(self.field("Output folder", Field::Output, &self.folder))
                .push(
                    text("Each run creates a separate PulseAPK folder inside the destination.")
                        .size(13),
                );
        }
        let mut actions = row![].spacing(12);
        if idle {
            actions = actions.push(button(text(action)).padding([10, 20]).on_press(Msg::Start));
            if self.page == Job::Check {
                actions = actions
                    .push(
                        button("Save settings")
                            .padding([10, 20])
                            .style(button::secondary)
                            .on_press(Msg::Save),
                    )
                    .push(
                        button("Download both JARs")
                            .padding([10, 16])
                            .style(button::secondary)
                            .on_press(Msg::Install),
                    )
            }
        } else {
            actions = actions.push(button("Cancel").style(button::danger).on_press(Msg::Cancel))
        }
        body = body.push(actions).push(text(&self.status).size(14));
        let output = column![
            row![
                text("Console").size(16),
                space().width(Fill),
                button("Copy log").style(button::text).on_press(Msg::Copy)
            ]
            .align_y(iced::Center),
            scrollable(
                text(&self.console)
                    .font(Font::MONOSPACE)
                    .size(13)
                    .width(Fill)
            )
            .anchor_bottom()
            .height(Fill)
        ]
        .spacing(8);
        row![
            container(nav)
                .style(container::rounded_box)
                .padding(20)
                .width(204)
                .height(Fill),
            column![
                scrollable(body).height(iced::Length::FillPortion(2)),
                container(output)
                    .padding(14)
                    .style(container::rounded_box)
                    .height(Fill)
            ]
            .padding(24)
            .spacing(16)
        ]
        .into()
    }
}
