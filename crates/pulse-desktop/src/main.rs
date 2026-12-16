#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod debugger;
mod design;
mod devices;
mod explorer;
mod fixture;
mod menubar;
mod navigation;
use design::{BOLD, MEDIUM, icon};
mod i18n;
mod table;
use iced::widget::{Column, pick_list};
use pulse_workflows::{patch::Mode as PatchMode, reports::Report};
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Tool(Job),
    Reports,
    Explore,
    About,
}
use Page::{About, Explore, Reports, Tool};
use iced::{
    Element, Fill, Font, Subscription, Task, Theme,
    widget::{button, checkbox, column, container, row, scrollable, space, text, text_input},
};
use pulse_core::{Job, Settings};
use pulse_platform::{Website, profile, tools::Tool as Download};
use std::{path::PathBuf, time::Duration};
use tokio::sync::{mpsc, oneshot};

fn window_settings() -> iced::window::Settings {
    let pixels = include_bytes!(concat!(env!("OUT_DIR"), "/window.rgba"));
    iced::window::Settings {
        icon: Some(iced::window::icon::from_rgba(pixels.to_vec(), 256, 256).unwrap()),
        #[cfg(target_os = "linux")]
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: "pulseapk".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

// AppKit uses a process-wide Dock icon. Cargo launches outside an app bundle.
#[cfg(target_os = "macos")]
fn set_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let mtm = MainThreadMarker::new().expect("AppKit requires the main thread");
    let data = NSData::with_bytes(include_bytes!("../../../Resources/PulseAPK.icns"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        let app = NSApplication::sharedApplication(mtm);
        // SAFETY: The image is initialized and AppKit is running on the main thread.
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

fn main() -> iced::Result {
    iced::application(
        || {
            #[cfg(target_os = "macos")]
            set_dock_icon();
            App::boot()
        },
        App::update,
        App::view,
    )
    .title(|app: &App| app.tr("AppTitle").to_owned())
    .theme(|app: &App| design::theme(app.settings.theme_mode == "light_mode"))
    .default_font(design::UI)
    .subscription(App::subscription)
    .exit_on_close_request(false)
    .window(window_settings())
    .window_size((1280., 800.))
    .run()
}

#[derive(Clone, Copy, Debug)]
enum Field {
    OpenFolder,
    Project,
    Apk,
    Output,
    Java,
    Apktool,
    Signer,
    Keystore,
    Adb,
}
#[derive(Clone, Debug)]
enum Msg {
    Menu(Option<usize>),
    MenuKey(iced::keyboard::key::Named),
    ToggleConsole,
    Website(Website),
    Close,
    Checkpoint,
    Page(Page),
    Explorer(explorer::Event),
    Shortcut(navigation::Action),
    Locale(&'static str),
    Serial(String),
    Screenshot,
    Device(devices::Event),
    ExtractBeside(bool),
    SignBuild(bool),
    FridaDiagnostics(bool),
    FixtureEnabled(bool),
    Fixture(fixture::Event),
    Debugger(debugger::Event),
    PatchName(String),
    FixtureScripts(bool),
    ScriptSupport(u64, bool),
    PatchMode(PatchMode),
    PickScript,
    CopySample,
    CustomKey(bool),
    Alias(String),
    StorePassword(pulse_core::Password),
    KeyPassword(pulse_core::Password),
    UberSigner(bool),
    UberDebugKey(bool),
    Apktool(bool),
    Name(String),
    Reveal,
    Built(Result<pulse_workflows::build::BuildResult, String>),
    Sources(bool),
    Resources(bool),
    Project,
    Exclude(bool),
    Level(String),
    Category(String),
    ResetFilters,
    Review,
    OpenReport,
    Loaded(Result<Option<Arc<Report>>, String>),
    Export(bool),
    Filter(String),
    Offset(usize),
    Dropped(PathBuf),
    Edit(Field, String),
    Browse(Field),
    Devices(bool),
    Light(bool),
    Save,
    Install(Download),
    Installed(Download, Result<PathBuf, String>),
    PrepareProject,
    Start(Job),
    Cancel,
    Tick,
    Done(Option<Job>, Result<Option<PathBuf>, String>),
    ConsoleFilter(String),
    Copy,
}
struct Running {
    log: mpsc::Receiver<String>,
    stop: Option<oneshot::Sender<()>>,
}
struct App {
    session: Option<PathBuf>,
    last_session: Vec<u8>,
    settings: Settings,
    page: Page,
    closing: bool,
    devices: Vec<String>,
    device: devices::Devices,
    debug: Option<fixture::Live>,
    inspector: Option<debugger::Live>,
    serial: String,
    report: Option<Arc<Report>>,
    table: table::Table,
    exclude: bool,
    apk: String,
    explorer: explorer::Explorer,
    tabs: Vec<(Page, navigation::TabState)>,
    project: String,
    patch_name: String,
    script_check: u64,
    script_support: Option<bool>,
    patch_mode: PatchMode,
    name: String,
    reveal: Option<PathBuf>,
    unsigned: String,
    folder: String,
    status: String,
    console: String,
    menu: Option<usize>,
    menu_cursor: Option<usize>,
    console_open: Option<bool>,
    console_filter: String,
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
        let lang = i18n::language(&settings.selected_language);
        let status = if status.starts_with("Loaded ") {
            i18n::label(lang, "Loaded").into()
        } else if status.starts_with("Settings error:") {
            i18n::error(lang, &status)
        } else {
            i18n::label(lang, "Default").into()
        };
        Self {
            settings,
            status,
            session: None,
            last_session: vec![],
            page: Tool(Job::Decode),
            closing: false,
            devices: Vec::new(),
            device: Default::default(),
            debug: None,
            inspector: None,
            serial: String::new(),
            report: None,
            table: Default::default(),
            exclude: true,
            apk: std::env::args_os()
                .nth(1)
                .map(PathBuf::from)
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
                })
                .and_then(|p| p.canonicalize().ok())
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            explorer: Default::default(),
            tabs: Vec::new(),
            project: String::new(),
            patch_name: "patched.apk".into(),
            script_check: 0,
            script_support: None,
            patch_mode: PatchMode::Version,
            name: "rebuilt.apk".into(),
            reveal: None,
            unsigned: String::new(),
            folder: String::new(),
            console: String::new(),
            menu: None,
            menu_cursor: None,
            console_open: None,
            console_filter: String::new(),
            running: None,
        }
    }

    fn subscription(&self) -> Subscription<Msg> {
        let events = if self.running.is_some() {
            iced::time::every(Duration::from_millis(80)).map(|_| Msg::Tick)
        } else {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Msg::Dropped(path))
                }
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    repeat: false,
                    ..
                }) => navigation::shortcut(key.as_ref(), modifiers),
                _ => None,
            })
        };
        let menu_keys = if self.menu.is_some() {
            iced::event::listen_with(|event, _, _| {
                use iced::keyboard::{Key, key::Named};
                match event {
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key:
                            Key::Named(
                                key @ (Named::ArrowUp
                                | Named::ArrowDown
                                | Named::ArrowLeft
                                | Named::ArrowRight
                                | Named::Enter),
                            ),
                        modifiers,
                        ..
                    }) if !modifiers.command() => Some(Msg::MenuKey(key)),
                    iced::Event::Window(iced::window::Event::Unfocused) => Some(Msg::Menu(None)),
                    _ => None,
                }
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            events,
            menu_keys,
            iced::time::every(Duration::from_secs(3)).map(|_| Msg::Checkpoint),
            iced::window::close_requests().map(|_| Msg::Close),
        ])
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

    fn console_visible(&self) -> bool {
        self.console_open.unwrap_or_else(|| {
            !self.console.trim().is_empty() && !matches!(self.page, Explore | About | Reports)
        })
    }

    fn select_folder(&mut self, value: String) {
        if self.project != value {
            self.name = pulse_workflows::build::suggested_name(std::path::Path::new(&value));
            self.project = value;
            self.report = None;
        }
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if !matches!(
            &msg,
            Msg::Tick
                | Msg::ScriptSupport(..)
                | Msg::Checkpoint
                | Msg::Explorer(
                    explorer::Event::Scroll(..)
                        | explorer::Event::Loaded(..)
                        | explorer::Event::Indexed(..)
                )
                | Msg::MenuKey(_)
                | Msg::Menu(_)
        ) {
            self.menu = None;
        }
        match msg {
            Msg::Checkpoint => {
                if let Err(e) = self.checkpoint() {
                    self.status = e.to_string()
                }
                return Task::none();
            }
            Msg::Close => {
                if !self.save_editor() {
                    return Task::none();
                }
                if let Err(e) = self.checkpoint() {
                    self.status = e.to_string();
                }
                if self.running.is_none() {
                    return iced::exit();
                }
                self.closing = true;
                return self.update(Msg::Cancel);
            }
            Msg::Debugger(event) => return self.debugger_event(event),
            Msg::Fixture(event) => return self.fixture_event(event),
            Msg::Device(event) => return self.device_event(event),
            Msg::Tick => {
                self.drain();
                if self.debug.is_some() && self.running.as_ref().is_some_and(|r| r.stop.is_some()) {
                    self.status = self
                        .debug
                        .as_ref()
                        .and_then(|live| *live.frames.borrow())
                        .map(|frame| {
                            format!(
                                "{} • PID {} • {}",
                                self.serial,
                                frame.pid,
                                self.tr(if frame.playing {
                                    "Running"
                                } else {
                                    "FixturePaused"
                                })
                            )
                        })
                        .unwrap_or_else(|| self.tr("FixtureConnecting").to_owned());
                }
                if let Some(start) = self.device.recording {
                    let seconds = start.elapsed().as_secs();
                    self.status = if seconds >= pulse_platform::device::recording::SECONDS
                        || self.running.as_ref().is_some_and(|r| r.stop.is_none())
                    {
                        self.tr("Saving").into()
                    } else {
                        format!(
                            "● {}  {:02}:{:02} / 03:00  •  {}",
                            self.tr("Recording"),
                            seconds / 60,
                            seconds % 60,
                            self.serial
                        )
                    };
                }
            }
            Msg::MenuKey(key) => return self.menu_key(key),
            Msg::Menu(menu) => {
                self.menu_cursor = None;
                self.menu = menu;
                if menu.is_some() {
                    return iced::widget::operation::focus("menu-bar");
                }
            }
            Msg::ToggleConsole => self.console_open = Some(!self.console_visible()),
            Msg::ConsoleFilter(value) => self.console_filter = value,
            Msg::Copy => return iced::clipboard::write(self.visible_log()),
            Msg::Cancel => {
                if let Some(stop) = self.running.as_mut().and_then(|r| r.stop.take()) {
                    let _ = stop.send(());
                    self.status = self.tr("Cancelling").into()
                }
            }
            Msg::Installed(tool, result) => {
                self.drain();
                self.running = None;
                self.status = match result {
                    Ok(path) => {
                        let target = match tool {
                            Download::Frida => &mut self.settings.frida_sdk_path,
                            Download::Apktool => &mut self.settings.apktool_path,
                            Download::Signer => &mut self.settings.ubersign_path,
                        };
                        *target = path.display().to_string();
                        self.tr("Verified").into()
                    }
                    Err(e) => self.tr_error(&e),
                }
            }
            Msg::Built(result) => {
                self.drain();
                self.running = None;
                self.status = match result {
                    Ok(result) => {
                        self.unsigned = result.unsigned.display().to_string();
                        if self.page == Explore
                            && let Some(parent) = result.unsigned.parent()
                        {
                            self.folder = parent.display().to_string();
                        }
                        self.reveal = result.unsigned.parent().map(|p| p.to_owned());
                        match result.signed {
                            Ok(Some(path)) => {
                                format!(
                                    "{} • {}\n{} • {}",
                                    self.tr("Built"),
                                    self.unsigned,
                                    self.tr("Signed"),
                                    path.display()
                                )
                            }
                            Ok(None) => format!("{} • {}", self.tr("Built"), self.unsigned),
                            Err(e) => format!(
                                "{} • {} • {}",
                                self.tr("SigningFailed"),
                                self.unsigned,
                                self.tr_error(&e)
                            ),
                        }
                    }
                    Err(e) => self.tr_error(&e),
                };
                self.console.push_str(&format!("\n{}\n", self.status));
            }
            Msg::Done(job, result) => {
                self.debug = None;
                self.inspector = None;
                self.device.recording = None;
                self.drain();
                if job == Some(Job::Devices) {
                    self.reset_device();
                    self.devices = if result.is_ok() {
                        pulse_workflows::online_serials(&self.console)
                    } else {
                        vec![]
                    };
                    if !self.devices.contains(&self.serial) {
                        self.serial.clear()
                    }
                    if self.devices.len() == 1 {
                        self.serial = self.devices[0].clone()
                    }
                }
                self.running = None;
                self.status = match result {
                    Ok(Some(path)) => {
                        self.reveal = if path.is_dir() {
                            Some(path.clone())
                        } else {
                            path.parent().map(|p| p.to_owned())
                        };
                        let value = path.display().to_string();
                        if job == Some(Job::Decode) {
                            self.select_folder(value.clone());
                        }
                        format!("{} • {value}", self.tr("Saved"))
                    }
                    Ok(None) if job.is_none() => String::new(),
                    Ok(None) => self.tr("Complete").into(),
                    Err(e) => self.tr_error(&e),
                };
                self.console.push_str(&format!("\n{}\n", self.status));
            }
            Msg::Loaded(result) => {
                self.running = None;
                match result {
                    Ok(Some(report)) => {
                        self.table = table::Table::new(&report);
                        self.report = Some(report);
                        self.status.clear()
                    }
                    Ok(None) => self.status.clear(),
                    Err(e) => self.status = self.tr_error(&e),
                }
            }
            Msg::Explorer(event) => return self.explorer_event(event),
            _ if self.running.is_some() => (),
            Msg::Shortcut(action) => return self.shortcut(action),
            Msg::ExtractBeside(value) => self.settings.extract_to_apk_folder = value,
            Msg::CustomKey(on) => {
                if on {
                    self.settings.use_uber_signer = false;
                    self.settings.use_uber_debug_key = false;
                    self.settings
                        .custom_keystore
                        .get_or_insert_with(Default::default);
                } else {
                    self.settings.custom_keystore = None
                }
            }
            Msg::Alias(value) => {
                if let Some(k) = &mut self.settings.custom_keystore {
                    k.alias = value
                }
            }
            Msg::StorePassword(value) => {
                if let Some(k) = &mut self.settings.custom_keystore {
                    k.store_password = value
                }
            }
            Msg::KeyPassword(value) => {
                if let Some(k) = &mut self.settings.custom_keystore {
                    k.key_password = value
                }
            }
            Msg::UberSigner(value) => {
                self.settings.use_uber_signer = value;
                if value {
                    self.settings.custom_keystore = None;
                    self.settings.use_uber_debug_key = false;
                }
            }
            Msg::UberDebugKey(value) => {
                self.settings.use_uber_debug_key = value;
                if value {
                    self.settings.custom_keystore = None;
                    self.settings.use_uber_signer = false;
                }
            }
            Msg::Apktool(value) => self.settings.use_apktool = value,
            Msg::SignBuild(value) => self.settings.sign_apk = value,
            Msg::FixtureEnabled(on) => self.settings.frida_fixture_debug = on,
            Msg::FridaDiagnostics(value) => self.settings.frida_diagnostics = value,
            Msg::ScriptSupport(id, supported) => {
                if id == self.script_check {
                    self.script_support = Some(supported);
                    if !supported {
                        self.patch_mode = PatchMode::Version;
                    }
                }
            }
            Msg::FixtureScripts(on) => {
                if on && self.script_support != Some(true) {
                    return Task::none();
                }
                self.settings.fixture_scripts = on;
                if !on {
                    self.patch_mode = PatchMode::Version
                }
            }
            Msg::PatchMode(mode) => {
                if (self.script_support == Some(true) && self.settings.fixture_scripts)
                    || mode == PatchMode::Version
                {
                    self.patch_mode = mode
                }
            }
            Msg::CopySample => {
                return iced::clipboard::write(pulse_workflows::patch::SAMPLE.to_owned());
            }
            Msg::PickScript => {
                if self.script_support == Some(true) && self.settings.fixture_scripts {
                    return Task::perform(
                        async {
                            rfd::AsyncFileDialog::new()
                                .add_filter("JavaScript", &["js"])
                                .pick_file()
                                .await
                                .map(|file| file.path().to_owned())
                        },
                        |file| file.map_or(Msg::Tick, |p| Msg::PatchMode(PatchMode::File(p))),
                    );
                }
            }
            Msg::PatchName(value) => self.patch_name = value,
            Msg::Website(Website::FridaReleases) if !self.settings.frida_diagnostics => (),
            Msg::Name(value) => self.name = value,
            Msg::Website(site) => {
                if let Err(e) = site.open() {
                    self.status = self.tr_error(&e.to_string());
                }
            }
            Msg::Reveal => {
                if let Some(dir) = &self.reveal
                    && let Err(e) = pulse_platform::show_folder(dir)
                {
                    self.status = self.tr_error(&e.to_string());
                }
            }
            Msg::Page(page) => return self.navigate(page),
            Msg::Dropped(path) => {
                if path.is_dir() {
                    self.select_folder(path.display().to_string());
                    if self.page != Reports {
                        return self.navigate(Tool(Job::Build));
                    }
                } else if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
                {
                    return self.select_apk(path.display().to_string());
                }
            }
            Msg::Screenshot => {
                if !self.settings.is_device_tools_enabled || !self.devices.contains(&self.serial) {
                    return Task::none();
                }
                let serial = self.serial.clone();
                let prefs = self.settings.clone();
                let (_tx, log) = mpsc::channel(1);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.reveal = None;
                self.status = format!("{} • {}", self.tr("DeviceToolsScreenshot"), serial);
                return Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_file_name("PulseAPK.png")
                            .add_filter("PNG", &["png"])
                            .save_file()
                            .await;
                        let Some(file) = file else { return Ok(None) };
                        pulse_platform::screenshot::capture(
                            prefs,
                            serial,
                            file.path().to_owned(),
                            cancel,
                        )
                        .await
                        .map(Some)
                    },
                    |result| Msg::Done(None, result),
                );
            }
            Msg::Serial(value) => {
                self.reset_device();
                self.serial = value
            }
            Msg::Sources(on) => self.settings.decode_sources = on,
            Msg::Resources(on) => self.settings.decode_resources = on,
            Msg::Locale(name) => {
                if let Some((code, _)) = i18n::LANGUAGES.iter().find(|(_, n)| *n == name) {
                    self.settings.selected_language = (*code).into();
                    if let Some(report) = &self.report {
                        self.table.filter(report, self.lang());
                    }
                    self.status.clear()
                }
            }
            Msg::Filter(_) | Msg::Level(_) | Msg::Category(_) | Msg::ResetFilters => {
                if let Some(report) = &self.report {
                    match msg {
                        Msg::Filter(q) => self.table.query = q,
                        Msg::Level(l) => self.table.level = Some(l),
                        Msg::Category(c) => self.table.category = Some(c),
                        _ => self.table = table::Table::new(report),
                    }
                    self.table.filter(report, self.lang())
                }
            }
            Msg::Offset(start) => self.table.offset = start,
            Msg::Exclude(value) => self.exclude = value,
            Msg::Project | Msg::Review | Msg::OpenReport => {
                self.reveal = None;
                let structure = matches!(msg, Msg::Project);
                let exclude = self.exclude;
                let open = matches!(msg, Msg::OpenReport);
                let project = PathBuf::from(&self.project);
                let (_tx, log) = mpsc::channel(1);
                let (stop, mut cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.status = self.tr("Reading").into();
                return Task::perform(
                    async move {
                        let path = if open {
                            let file = rfd::AsyncFileDialog::new()
                                .add_filter("JSON", &["json"])
                                .pick_file()
                                .await;
                            let Some(file) = file else { return Ok(None) };
                            file.path().to_owned()
                        } else {
                            project
                        };
                        tokio::task::spawn_blocking(move || {
                            let mut cancelled = || {
                                !matches!(
                                    cancel.try_recv(),
                                    Err(oneshot::error::TryRecvError::Empty)
                                )
                            };
                            let report = if open {
                                Report::open(&path)
                            } else if structure {
                                Report::project(&path, exclude, &mut cancelled)
                            } else {
                                Report::resources(&path, &mut cancelled)
                            };
                            if cancelled() {
                                return Err("Cancelled".to_owned());
                            }
                            report.map(|r| Some(Arc::new(r))).map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Msg::Loaded,
                );
            }
            Msg::Export(plain) => {
                let language = self.lang();
                self.reveal = None;
                let Some(report) = self.report.clone() else {
                    return Task::none();
                };
                let (_tx, log) = mpsc::channel(1);
                self.running = Some(Running { log, stop: None });
                self.status = self.tr("Saving").into();
                return Task::perform(
                    async move {
                        let ext = if plain { "txt" } else { "json" };
                        let pick = rfd::AsyncFileDialog::new()
                            .set_file_name(format!("report.{ext}"))
                            .add_filter(ext, &[ext])
                            .save_file()
                            .await;
                        let Some(file) = pick else { return Ok(None) };
                        let path = file.path().to_owned();
                        tokio::task::spawn_blocking(move || {
                            report
                                .export_with(
                                    &path,
                                    plain,
                                    |r| i18n::summary(language, r),
                                    |f| i18n::finding(language, f),
                                )
                                .map(|_| Some(path))
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    |result| Msg::Done(None, result),
                );
            }

            Msg::Devices(on) => {
                self.settings.is_device_tools_enabled = on;
                if !on {
                    self.devices.clear();
                    self.serial.clear();
                    self.reset_device();
                }
            }
            Msg::Light(on) => {
                self.settings.theme_mode = if on { "light_mode" } else { "dark_mode" }.into()
            }
            Msg::Save => {
                self.status =
                    match profile::root().and_then(|root| profile::save(&root, &self.settings)) {
                        Ok(()) => self.tr("SettingsSaved").into(),
                        Err(e) => self.tr_error(&e.to_string()),
                    }
            }
            Msg::Edit(field, value) => match field {
                Field::Apk => return self.select_apk(value),
                Field::Project => self.select_folder(value),
                Field::OpenFolder => {
                    self.select_folder(value);
                    return self.navigate(Tool(Job::Build));
                }
                Field::Output => self.folder = value,
                Field::Java => self.settings.java_path = value,
                Field::Apktool => self.settings.apktool_path = value,
                Field::Signer => self.settings.ubersign_path = value,
                Field::Keystore => {
                    if let Some(k) = &mut self.settings.custom_keystore
                        && k.path != value
                    {
                        *k = pulse_core::CustomKeystore {
                            path: value,
                            ..Default::default()
                        };
                    }
                }
                Field::Adb => {
                    self.settings.adb_path = value;
                    self.serial.clear();
                    self.devices.clear();
                }
            },
            Msg::Browse(field) => {
                return Task::perform(
                    async move {
                        let picker = rfd::AsyncFileDialog::new();
                        let handle = match field {
                            Field::OpenFolder | Field::Project | Field::Output => {
                                picker.pick_folder().await
                            }
                            Field::Apk => picker.add_filter("APK", &["apk"]).pick_file().await,
                            _ => picker.pick_file().await,
                        };
                        handle.map(|h| h.path().display().to_string())
                    },
                    move |v| v.map_or(Msg::Tick, |v| Msg::Edit(field, v)),
                );
            }
            Msg::Install(tool) => {
                let enabled = match tool {
                    Download::Frida => self.settings.frida_diagnostics,
                    Download::Apktool => self.settings.use_apktool,
                    Download::Signer => {
                        self.settings.use_uber_signer || self.settings.use_uber_debug_key
                    }
                };
                if !enabled || self.running.is_some() || self.page != Tool(Job::Check) {
                    return Task::none();
                }
                let (tx, log) = mpsc::channel(8);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.console_filter.clear();
                self.status = format!(
                    "{}…",
                    self.tr(match tool {
                        Download::Frida => "InstallFrida",
                        Download::Apktool => "DownloadApktoolButton",
                        Download::Signer => "DownloadUbersignerButton",
                    })
                );
                return Task::perform(
                    async move {
                        let root = profile::root().map_err(|e| e.to_string())?;
                        tokio::select! {
                            _=cancel=>Err("Cancelled".into()),
                            result=pulse_platform::tools::install_one(&root,tool,&tx)=>result.map_err(|e|e.to_string())
                        }
                    },
                    move |result| Msg::Installed(tool, result),
                );
            }
            Msg::PrepareProject => {
                if self.apk.is_empty() || !matches!(self.page, Reports | Tool(Job::Build)) {
                    return Task::none();
                }
                let mut settings = self.settings.clone();
                settings.extract_to_apk_folder = false;
                let apk = PathBuf::from(&self.apk);
                let (tx, log) = mpsc::channel(128);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                let prompt = self.tr("OutputFolder");
                return Task::perform(
                    async move {
                        let mut cancel = cancel;
                        let pick = rfd::AsyncFileDialog::new().set_title(prompt).pick_folder();
                        let folder = tokio::select! {
                            _=&mut cancel=>return Err("Cancelled".into()),
                            path=pick=>path.ok_or("Cancelled")?.path().to_path_buf()
                        };
                        pulse_workflows::run(settings, Job::Decode, apk, folder, tx, cancel).await
                    },
                    |r| Msg::Done(Some(Job::Decode), r),
                );
            }
            Msg::Start(job) => {
                let (tx, log) = mpsc::channel(128);
                let (stop, cancel) = oneshot::channel();
                self.running = Some(Running {
                    log,
                    stop: Some(stop),
                });
                self.console.clear();
                self.console_filter.clear();
                self.status = self.tr("Running").into();
                self.reveal = None;
                if job == Job::Patch {
                    return Task::perform(
                        pulse_workflows::patch::patch_with_mode(
                            self.settings.clone(),
                            self.patch_mode.clone(),
                            self.apk.clone().into(),
                            self.folder.clone().into(),
                            self.patch_name.clone(),
                            tx,
                            cancel,
                        ),
                        Msg::Built,
                    );
                }
                if job == Job::Build {
                    return Task::perform(
                        pulse_workflows::build::build(
                            self.settings.clone(),
                            self.project.clone().into(),
                            self.folder.clone().into(),
                            self.name.clone(),
                            tx,
                            cancel,
                        ),
                        Msg::Built,
                    );
                }
                return Task::perform(
                    pulse_workflows::run(
                        self.settings.clone(),
                        job,
                        self.input(job).into(),
                        self.folder.clone().into(),
                        tx,
                        cancel,
                    ),
                    move |result| Msg::Done(Some(job), result),
                );
            }
        }
        if self.closing && self.running.is_none() {
            return iced::exit();
        }
        Task::none()
    }

    fn input(&self, job: Job) -> &str {
        match job {
            Job::Decode | Job::Patch | Job::Sign => &self.apk,
            Job::Build => &self.project,

            Job::DeviceInfo => &self.serial,
            _ => "",
        }
    }
    fn tr_error(&self, error: &str) -> String {
        i18n::error(self.lang(), error)
    }

    fn lang(&self) -> usize {
        i18n::language(&self.settings.selected_language)
    }
    fn tr(&self, key: &'static str) -> &'static str {
        i18n::label(self.lang(), key)
    }
    fn field<'a>(&self, label: &'static str, field: Field, value: &'a str) -> Element<'a, Msg> {
        let enabled = self.running.is_none();
        let hint = match field {
            Field::Output if self.page == Tool(Job::Build) && !self.project.is_empty() => {
                pulse_workflows::build::default_destination(std::path::Path::new(&self.project))
                    .display()
                    .to_string()
            }
            Field::Project => self.tr("DropProject").to_owned(),
            _ => "…".to_owned(),
        };
        row![
            text(self.tr(label)).width(128).size(14),
            text_input(&hint, value)
                .style(design::input)
                .padding(9)
                .on_input_maybe(enabled.then_some(move |v| Msg::Edit(field, v))),
            button(self.tr("Browse"))
                .style(design::secondary)
                .on_press_maybe(enabled.then_some(Msg::Browse(field)))
        ]
        .align_y(iced::Center)
        .spacing(10)
        .into()
    }
    fn project_input(&self) -> Column<'_, Msg> {
        let mut fields =
            column![self.field("DecodedFolder", Field::Project, &self.project)].spacing(8);
        if !self.apk.is_empty() && self.project.is_empty() {
            fields = fields.push(
                button(self.tr("DecodeHere"))
                    .style(button::text)
                    .on_press_maybe(self.running.is_none().then_some(Msg::PrepareProject)),
            );
        }
        fields
    }
    fn report_view(&self) -> Column<'_, Msg> {
        let idle = self.running.is_none();
        let mut body = column![
            self.project_input(),
            text(self.tr("ReportHint")).size(14),
            row![
                button(self.tr("Structure")).on_press_maybe(idle.then_some(Msg::Project)),
                button(self.tr("Resources"))
                    .style(design::secondary)
                    .on_press_maybe(idle.then_some(Msg::Review)),
                button(text(format!("{} JSON", self.tr("Open"))))
                    .style(design::secondary)
                    .on_press_maybe(idle.then_some(Msg::OpenReport))
            ]
            .spacing(10),
            checkbox(self.exclude)
                .style(design::checkbox)
                .label(self.tr("Exclude"))
                .on_toggle_maybe(idle.then_some(Msg::Exclude))
        ]
        .spacing(12);
        let Some(report) = &self.report else {
            return body;
        };
        let table = &self.table;
        body = body.push(text(i18n::summary(self.lang(), report)).size(15));
        if report.findings.is_empty() {
            return body.push(
                row![
                    button("↓ JSON").on_press_maybe(idle.then_some(Msg::Export(false))),
                    button("↓ TXT").on_press_maybe(idle.then_some(Msg::Export(true)))
                ]
                .spacing(10),
            );
        }
        body = body
            .push(
                row![
                    pick_list(
                        table
                            .levels
                            .iter()
                            .map(|s| i18n::term(self.lang(), s))
                            .collect::<Vec<_>>(),
                        table.level.as_ref().map(|s| i18n::term(self.lang(), s)),
                        |s| Msg::Level(
                            table
                                .levels
                                .iter()
                                .find(|k| i18n::term(self.lang(), k) == s)
                                .cloned()
                                .unwrap_or(s)
                        )
                    )
                    .placeholder(self.tr("Severity"))
                    .width(Fill),
                    pick_list(
                        table
                            .categories
                            .iter()
                            .map(|s| i18n::term(self.lang(), s))
                            .collect::<Vec<_>>(),
                        table.category.as_ref().map(|s| i18n::term(self.lang(), s)),
                        |s| Msg::Category(
                            table
                                .categories
                                .iter()
                                .find(|k| i18n::term(self.lang(), k) == s)
                                .cloned()
                                .unwrap_or(s)
                        )
                    )
                    .placeholder(self.tr("Category"))
                    .width(Fill),
                    button(self.tr("DeviceToolsClear"))
                        .style(design::secondary)
                        .on_press(Msg::ResetFilters)
                ]
                .spacing(10),
            )
            .push(
                row![
                    text_input(self.tr("Filter"), &table.query)
                        .style(design::input)
                        .on_input(Msg::Filter)
                        .padding(8),
                    button("↓ JSON").on_press_maybe(idle.then_some(Msg::Export(false))),
                    button("↓ TXT").on_press_maybe(idle.then_some(Msg::Export(true)))
                ]
                .spacing(10),
            );
        const LIMIT: usize = 40;
        let start = table.offset.min(table.rows.len());
        let end = (start + LIMIT).min(table.rows.len());
        let total = table.rows.len();
        let mut results = column![].spacing(6);
        for &idx in &table.rows[start..end] {
            results =
                results.push(text(i18n::finding(self.lang(), &report.findings[idx])).size(14));
        }
        body.push(
            row![
                button("‹").on_press_maybe(
                    (start > 0).then_some(Msg::Offset(start.saturating_sub(LIMIT)))
                ),
                text(if total == 0 {
                    "0".into()
                } else {
                    format!("{} – {end} / {total}", start + 1)
                }),
                button("›").on_press_maybe((end < total).then_some(Msg::Offset(end)))
            ]
            .spacing(12)
            .align_y(iced::Center),
        )
        .push(results)
    }
    fn visible_log(&self) -> String {
        if self.console_filter.is_empty() {
            return self.console.clone();
        }
        let query = self.console_filter.to_lowercase();
        self.console
            .lines()
            .filter(|l| l.to_lowercase().contains(&query))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn patch_controls(&self) -> Column<'_, Msg> {
        let idle = self.running.is_none();
        if self.script_support != Some(true) {
            let panel = column![text(self.tr("PatchVersionHint")).size(14)].spacing(6);
            return if self.script_support == Some(false) && !self.apk.is_empty() {
                panel.push(text(self.tr("ScriptUnavailable")).size(13))
            } else {
                panel
            };
        }
        let mut panel = column![
            checkbox(self.settings.fixture_scripts)
                .style(design::checkbox)
                .label(self.tr("FixtureScripts"))
                .on_toggle_maybe(idle.then_some(Msg::FixtureScripts)),
            text(self.tr("FixtureGadget")).size(13)
        ]
        .spacing(9);
        if self.settings.fixture_scripts {
            let mode = |label, selected, msg| {
                button(text(self.tr(label)).size(14))
                    .padding([8, 12])
                    .style(move |t, status| design::nav(t, status, selected))
                    .on_press_maybe(idle.then_some(msg))
            };
            panel = panel.push(
                row![
                    mode(
                        "VersionOnly",
                        self.patch_mode == PatchMode::Version,
                        Msg::PatchMode(PatchMode::Version)
                    ),
                    mode(
                        "HelloScript",
                        self.patch_mode == PatchMode::Hello,
                        Msg::PatchMode(PatchMode::Hello)
                    ),
                    mode(
                        "AttachScript",
                        matches!(self.patch_mode, PatchMode::File(_)),
                        Msg::PickScript
                    )
                ]
                .spacing(8)
                .wrap(),
            );
        }
        if self.patch_mode == PatchMode::Hello {
            panel = panel.push(
                container(
                    row![
                        text(pulse_workflows::patch::SAMPLE.trim())
                            .font(Font::MONOSPACE)
                            .size(13)
                            .width(Fill),
                        button(self.tr("Copy"))
                            .style(button::text)
                            .on_press(Msg::CopySample)
                    ]
                    .align_y(iced::Center),
                )
                .padding(10)
                .style(design::console),
            );
        }
        if let PatchMode::File(path) = &self.patch_mode {
            panel = panel.push(
                text(path.display().to_string())
                    .font(Font::MONOSPACE)
                    .size(13),
            );
        }
        panel.push(
            text(self.tr(if self.patch_mode == PatchMode::Version {
                "PatchVersionHint"
            } else {
                "ScriptHint"
            }))
            .size(14),
        )
    }

    fn sign_controls(&self) -> Column<'_, Msg> {
        if let Some(k) = &self.settings.custom_keystore {
            return column![
                text(format!("{} • {}", self.tr("CustomKey"), k.alias)).font(MEDIUM),
                button(self.tr("MenuSettings"))
                    .style(design::secondary)
                    .on_press(Msg::Page(Tool(Job::Check)))
            ]
            .spacing(7);
        }
        if self.settings.use_uber_debug_key {
            return column![
                text(self.tr("UberDebugKey")).font(MEDIUM),
                text(self.tr("SharedDebug")).size(14),
            ]
            .spacing(7);
        }
        let legacy = self.settings.use_uber_signer;
        column![
            text(if legacy {
                "Uber APK Signer"
            } else {
                self.tr("NativeSigning")
            })
            .font(MEDIUM),
            text(self.tr(if legacy { "DebugHint" } else { "NativeHint" })).size(14)
        ]
        .spacing(7)
    }
    fn settings_view<'a>(&'a self) -> Column<'a, Msg> {
        let idle = self.running.is_none();
        let s = &self.settings;
        let themes = [self.tr("ThemeModeDark"), self.tr("ThemeModeLight")];
        let section = |key, fields: Column<'a, Msg>| {
            container(column![text(self.tr(key)).font(BOLD).size(18), fields].spacing(14))
                .width(Fill)
                .padding(17)
                .style(design::panel)
        };
        let appearance = row![
            column![
                text(self.tr("LanguageLabel")).size(14),
                pick_list(
                    i18n::LANGUAGES.map(|(_, name)| name),
                    Some(i18n::LANGUAGES[self.lang()].1),
                    Msg::Locale
                )
                .width(Fill)
                .padding(9)
            ]
            .spacing(6)
            .width(Fill),
            column![
                text(self.tr("ThemeLabel")).size(14),
                pick_list(
                    themes,
                    Some(themes[usize::from(s.theme_mode == "light_mode")]),
                    move |v| Msg::Light(v == themes[1])
                )
                .width(Fill)
                .padding(9)
            ]
            .spacing(6)
            .width(Fill)
        ]
        .spacing(18);
        let mut tools = column![
            text(self.tr("ToolHint")).size(14).style(design::muted),
            checkbox(s.use_apktool)
                .style(design::checkbox)
                .label("Apktool")
                .on_toggle_maybe(idle.then_some(Msg::Apktool)),
            checkbox(s.use_uber_signer)
                .style(design::checkbox)
                .label("Uber APK Signer (Java)")
                .on_toggle_maybe(idle.then_some(Msg::UberSigner))
        ]
        .spacing(12);
        tools = tools.push(
            checkbox(s.custom_keystore.is_some())
                .style(design::checkbox)
                .label(self.tr("CustomKey"))
                .on_toggle_maybe(idle.then_some(Msg::CustomKey)),
        );
        if let Some(k) = &s.custom_keystore {
            tools = tools
                .push(self.field("StorePath", Field::Keystore, &k.path))
                .push(
                    text_input(self.tr("StoreAlias"), &k.alias)
                        .style(design::input)
                        .padding(9)
                        .on_input_maybe(idle.then_some(Msg::Alias)),
                )
                .push(
                    row![
                        text_input(self.tr("StorePassword"), k.store_password.expose())
                            .secure(true)
                            .padding(9)
                            .style(design::input)
                            .on_input_maybe(
                                idle.then_some(|v: String| Msg::StorePassword(v.into()))
                            ),
                        text_input(self.tr("KeyPassword"), k.key_password.expose())
                            .secure(true)
                            .padding(9)
                            .style(design::input)
                            .on_input_maybe(idle.then_some(|v: String| Msg::KeyPassword(v.into())))
                    ]
                    .spacing(10),
                )
                .push(text(self.tr("KeyHint")).size(13).style(design::muted));
        } else if !s.use_uber_signer {
            tools = tools.push(
                checkbox(s.use_uber_debug_key)
                    .style(design::checkbox)
                    .label(self.tr("UberDebugKey"))
                    .on_toggle_maybe(idle.then_some(Msg::UberDebugKey)),
            );
            if s.use_uber_debug_key {
                tools = tools
                    .push(text(self.tr("SharedDebug")).size(14))
                    .push(text(self.tr("UberImport")).size(14).style(design::muted));
            }
        }
        if s.use_apktool || s.use_uber_signer {
            tools = tools.push(
                row![
                    self.field("Java", Field::Java, &s.java_path),
                    button(self.tr("GetJava"))
                        .padding(9)
                        .style(design::secondary)
                        .on_press(Msg::Website(Website::Java))
                ]
                .spacing(10)
                .align_y(iced::Center),
            );
        }
        for (show, label, field, path, download, jar) in [
            (
                s.use_apktool,
                "ApktoolPath",
                Field::Apktool,
                &s.apktool_path,
                "DownloadApktoolButton",
                Download::Apktool,
            ),
            (
                s.use_uber_signer || s.use_uber_debug_key,
                "UbersignPath",
                Field::Signer,
                &s.ubersign_path,
                "DownloadUbersignerButton",
                Download::Signer,
            ),
        ] {
            if show {
                tools = tools.push(
                    row![
                        self.field(label, field, path),
                        button(self.tr(download))
                            .padding(9)
                            .style(design::secondary)
                            .on_press_maybe(idle.then_some(Msg::Install(jar)))
                    ]
                    .spacing(10)
                    .align_y(iced::Center),
                );
            }
        }
        tools = tools.push(
            checkbox(s.frida_diagnostics)
                .style(design::checkbox)
                .label(self.tr("FridaDiagnostics"))
                .on_toggle_maybe(idle.then_some(Msg::FridaDiagnostics)),
        );
        if s.frida_diagnostics {
            #[cfg(feature = "frida-local-sdk")]
            let status = format!("Frida Core {} · frida-rust", frida::Frida::version());
            #[cfg(not(feature = "frida-local-sdk"))]
            let status = self.tr("FridaUnlinked").to_owned();
            tools = tools.push(
                row![
                    text(status).size(14).width(Fill),
                    button(self.tr("InstallFrida"))
                        .padding(9)
                        .on_press_maybe(idle.then_some(Msg::Install(Download::Frida))),
                    button(self.tr("GetFrida"))
                        .style(design::secondary)
                        .padding(9)
                        .on_press_maybe(idle.then_some(Msg::Website(Website::FridaReleases)))
                ]
                .align_y(iced::Center)
                .spacing(10),
            );
            if !s.frida_sdk_path.is_empty() {
                tools = tools.push(text(&s.frida_sdk_path).size(13).style(design::muted));
            }
        }
        let mut devices = column![
            checkbox(s.is_device_tools_enabled)
                .style(design::checkbox)
                .label(self.tr("DeviceToolsHeader"))
                .on_toggle_maybe(idle.then_some(Msg::Devices))
        ]
        .spacing(12);
        if s.is_device_tools_enabled {
            devices = devices.push(
                checkbox(s.frida_fixture_debug)
                    .style(design::checkbox)
                    .label(self.tr("FixtureDebug"))
                    .on_toggle_maybe(idle.then_some(Msg::FixtureEnabled)),
            );
            devices = devices.push(
                row![
                    self.field("ADB", Field::Adb, &s.adb_path),
                    button(self.tr("GetAdb"))
                        .padding(9)
                        .style(design::secondary)
                        .on_press(Msg::Website(Website::PlatformTools))
                ]
                .align_y(iced::Center)
                .spacing(10),
            );
        }
        column![
            section("Appearance", column![appearance]),
            section("Toolchain", tools),
            section("Android Debug Bridge", devices)
        ]
        .spacing(14)
    }

    fn view(&self) -> Element<'_, Msg> {
        let idle = self.running.is_none();
        let theme = design::theme(self.settings.theme_mode == "light_mode");
        let accent = theme.palette().primary;
        let mut nav = column![
            column![
                text("PulseAPK").font(BOLD).size(30).color(accent),
                text("APK REVERSE LAB")
                    .font(MEDIUM)
                    .size(12)
                    .color(design::highlight(&theme)),
            ]
            .spacing(4)
            .width(Fill)
            .align_x(iced::Center)
            .padding([8, 0]),
            container(space().width(Fill).height(1))
                .style(move |_| container::Style::default().background(accent)),
            space().height(2)
        ]
        .spacing(9);
        nav = nav.push(self.apk_picker()).push(space().height(4));
        let pages = navigation::PAGES;
        let mut title = "";
        for (page, key, glyph) in pages {
            if page == Tool(Job::Devices) && !self.settings.is_device_tools_enabled {
                continue;
            }
            let active = page == self.page
                || (page == Tool(Job::Devices) && self.page == Tool(Job::DeviceInfo));
            let name = self.tr(key);
            if active {
                title = self.tr(match page {
                    Tool(Job::Decode) => "DecompileHeader",
                    Tool(Job::Build) => "MenuBuild",
                    Tool(Job::Check) => "SettingsHeader",
                    Reports => "AnalyserHeader",
                    _ => key,
                });
            }
            nav = nav.push(
                button(
                    row![
                        container(space().width(if active { 5 } else { 3 }).height(23)).style(
                            move |t: &Theme| container::Style::default().background(if active {
                                design::highlight(t)
                            } else {
                                accent
                            })
                        ),
                        icon(glyph).style(move |t: &Theme, _| iced::widget::svg::Style {
                            color: Some(design::nav(t, button::Status::Active, active).text_color)
                        }),
                        text(name)
                            .size(15)
                            .font(if active { MEDIUM } else { Font::DEFAULT })
                            .width(Fill)
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                )
                .padding([10, 9])
                .width(Fill)
                .style(move |t, status| design::nav(t, status, active))
                .on_press_maybe(idle.then_some(Msg::Page(page))),
            );
        }
        let heading = row![text(title).size(27).font(BOLD).width(Fill)]
            .spacing(10)
            .align_y(iced::Center);
        let mut body = column![heading]
            .spacing(18)
            .padding(iced::Padding::default().right(10));
        let s = &self.settings;
        match self.page {
            About => {
                body = body
                    .push(
                        container(
                            column![
                                text("PulseAPK").font(BOLD).size(30).color(accent),
                                text(self.tr("About_Subtitle")),
                                text(
                                    self.tr("About_Version")
                                        .replace("{0}", env!("CARGO_PKG_VERSION"))
                                ),
                                text(format!(
                                    "{} Dmitry Yarygin  •  2026",
                                    self.tr("About_DevelopedBy")
                                )),
                                row![
                                    button(self.tr("About_ProjectPage"))
                                        .on_press(Msg::Website(Website::Project)),
                                    button(self.tr("About_DeveloperPage"))
                                        .style(design::secondary)
                                        .on_press(Msg::Website(Website::Developer))
                                ]
                                .spacing(10)
                                .wrap()
                            ]
                            .spacing(12),
                        )
                        .width(Fill)
                        .padding(20)
                        .style(design::panel),
                    )
                    .push(text(include_str!("../../../NOTICE")).size(15))
                    .push(text(include_str!("../../../LICENSE.md")).size(13));
            }
            Explore => body = body.push(self.explorer_view()),
            Reports => body = body.push(self.report_view()),
            Tool(Job::Check) => body = body.push(self.settings_view()),
            Tool(Job::Devices | Job::DeviceInfo) => body = body.push(self.devices_view()),
            Tool(job) => {
                if job == Job::Build {
                    body = body.push(self.project_input());
                }
                if job != Job::Build {
                    let mut source = row![
                        text(if self.apk.is_empty() {
                            self.tr("DropApk")
                        } else {
                            &self.apk
                        })
                        .size(14)
                        .width(Fill)
                    ]
                    .spacing(10)
                    .align_y(iced::Center);
                    if job == Job::Sign && !self.unsigned.is_empty() && self.unsigned != self.apk {
                        source = source.push(
                            button(self.tr("UseBuilt"))
                                .style(design::secondary)
                                .on_press_maybe(
                                    idle.then(|| Msg::Edit(Field::Apk, self.unsigned.clone())),
                                ),
                        );
                    }
                    source = source.push(
                        button(text(self.tr("Run")).size(15).font(MEDIUM))
                            .padding([11, 24])
                            .on_press_maybe(
                                (idle && !self.input(job).is_empty()).then_some(Msg::Start(job)),
                            ),
                    );
                    body = body.push(container(source).padding(14).style(design::panel));
                }
                if job != Job::Decode {
                    body = body.push(self.field("OutputFolder", Field::Output, &self.folder));
                }
                match job {
                    Job::Build | Job::Patch => {
                        if job == Job::Patch {
                            body = body.push(self.patch_controls());
                        }
                        body = body
                            .push(
                                row![
                                    text(self.tr("ApkName")).width(128).size(14),
                                    text_input(
                                        if job == Job::Patch {
                                            "patched.apk"
                                        } else {
                                            "rebuilt.apk"
                                        },
                                        if job == Job::Patch {
                                            &self.patch_name
                                        } else {
                                            &self.name
                                        }
                                    )
                                    .style(design::input)
                                    .on_input_maybe(idle.then_some(if job == Job::Patch {
                                        Msg::PatchName
                                    } else {
                                        Msg::Name
                                    }))
                                    .padding(9)
                                ]
                                .spacing(10)
                                .align_y(iced::Center),
                            )
                            .push(
                                checkbox(s.sign_apk)
                                    .style(design::checkbox)
                                    .label(self.tr("SignApk"))
                                    .on_toggle_maybe(idle.then_some(Msg::SignBuild)),
                            );
                        if s.sign_apk {
                            body = body.push(self.sign_controls())
                        }
                        if job == Job::Build {
                            body = body.push(
                                button(text(self.tr("MenuBuild")).font(MEDIUM).size(15))
                                    .padding([11, 24])
                                    .on_press_maybe(
                                        (idle && !self.project.is_empty())
                                            .then_some(Msg::Start(Job::Build)),
                                    ),
                            );
                        }
                    }
                    Job::Decode => {
                        let options = column![
                            checkbox(s.decode_resources)
                                .style(design::checkbox)
                                .label(self.tr("DecodeResources"))
                                .on_toggle_maybe(idle.then_some(Msg::Resources)),
                            checkbox(s.decode_sources)
                                .style(design::checkbox)
                                .label(self.tr("DecodeSources"))
                                .on_toggle_maybe(idle.then_some(Msg::Sources)),
                            checkbox(s.extract_to_apk_folder)
                                .style(design::checkbox)
                                .label(self.tr("ExtractToApkFolder"))
                                .on_toggle_maybe(idle.then_some(Msg::ExtractBeside)),
                            text(if s.use_apktool {
                                "Apktool"
                            } else {
                                self.tr("NativeApk")
                            })
                            .size(14)
                            .style(design::muted)
                        ]
                        .spacing(16)
                        .width(Fill);
                        let mut destination =
                            column![text(self.tr("OutputFolder")).font(MEDIUM).size(15)]
                                .spacing(10)
                                .width(Fill);
                        if !s.extract_to_apk_folder {
                            destination = destination.push(
                                row![
                                    text_input(self.tr("OutputFolder"), &self.folder)
                                        .style(design::input)
                                        .padding(10)
                                        .on_input_maybe(
                                            idle.then_some(|v| Msg::Edit(Field::Output, v))
                                        ),
                                    button(self.tr("Browse"))
                                        .padding([10, 14])
                                        .style(design::secondary)
                                        .on_press_maybe(idle.then_some(Msg::Browse(Field::Output)))
                                ]
                                .spacing(8),
                            );
                        } else {
                            destination =
                                destination.push(text(self.tr("ExtractToApkFolder")).size(14));
                        }
                        destination = destination
                            .push(text(self.tr("DecodeHint")).size(13).style(design::muted));
                        body = body.push(row![options, destination].spacing(24).padding([8, 4]));
                    }
                    Job::Sign => body = body.push(self.sign_controls()),
                    _ => (),
                }
                if job == Job::Sign {
                    body = body.push(text(self.tr("OutputHint")).size(13))
                }
            }
        }
        let mut content = if self.page == Explore {
            column![body.height(Fill)]
        } else {
            column![scrollable(body).height(Fill)]
        }
        .spacing(12);
        if self.running.as_ref().is_some_and(|j| j.stop.is_some()) {
            content = content.push(
                button(
                    self.tr(if self.debug.is_some() || self.inspector.is_some() {
                        "FixtureDisconnect"
                    } else if self.device.recording.is_some() {
                        "StopRecord"
                    } else {
                        "Cancel"
                    }),
                )
                .style(button::danger)
                .on_press(Msg::Cancel),
            )
        }
        if !self.status.is_empty() {
            let mut status = row![text(&self.status).width(Fill).size(14)]
                .spacing(8)
                .align_y(iced::Center);
            if idle && self.reveal.is_some() {
                status = status.push(
                    button(self.tr("Open"))
                        .style(design::secondary)
                        .on_press(Msg::Reveal),
                );
            }
            if idle
                && self.page == Tool(Job::Decode)
                && self
                    .reveal
                    .as_ref()
                    .is_some_and(|p| p == std::path::Path::new(&self.project))
            {
                status =
                    status.push(button(self.tr("MenuBuild")).on_press(Msg::Page(Tool(Job::Build))));
            }
            content = content.push(status)
        }
        if self.page == Tool(Job::Check) {
            content = content.push(
                row![
                    button(self.tr("Save"))
                        .padding([10, 22])
                        .on_press_maybe(idle.then_some(Msg::Save)),
                    button(self.tr("Check"))
                        .padding([10, 16])
                        .style(design::secondary)
                        .on_press_maybe(idle.then_some(Msg::Start(Job::Check))),
                ]
                .spacing(10),
            );
        }
        if self.console_visible() {
            let output = column![
                row![
                    icon(design::TERMINAL),
                    text(self.tr("ConsoleLog")).font(MEDIUM).size(15),
                    space().width(Fill),
                    text_input(self.tr("Filter"), &self.console_filter)
                        .style(design::input)
                        .on_input(Msg::ConsoleFilter)
                        .width(180)
                        .size(14),
                    button(self.tr("Copy"))
                        .style(button::text)
                        .on_press(Msg::Copy),
                    button("−").style(button::text).on_press(Msg::ToggleConsole)
                ]
                .spacing(9)
                .align_y(iced::Center),
                container(
                    scrollable(
                        (if self.console.is_empty() {
                            text(self.tr("AwaitLog")).style(design::muted)
                        } else {
                            text(self.visible_log())
                        })
                        .font(Font::MONOSPACE)
                        .size(13)
                        .width(Fill)
                    )
                    .anchor_bottom()
                    .height(Fill)
                )
                .padding(12)
                .style(design::console)
            ]
            .spacing(8);
            content = content.push(container(output).padding(14).style(design::panel).height(
                if self.inspector.is_some() {
                    168
                } else if self.page == Tool(Job::Check) {
                    130
                } else {
                    213
                },
            ))
        }
        let sidebar = container(
            column![
                scrollable(nav).height(Fill),
                column![
                    text(concat!("v", env!("CARGO_PKG_VERSION")))
                        .size(13)
                        .font(MEDIUM)
                        .style(design::muted),
                    button(
                        text(self.tr("SupportWork"))
                            .size(14)
                            .font(MEDIUM)
                            .width(Fill)
                            .center()
                    )
                    .style(design::support)
                    .padding(9)
                    .width(Fill)
                    .on_press(Msg::Website(Website::Support))
                ]
                .align_x(iced::Center)
                .spacing(12)
            ]
            .spacing(12),
        )
        .style(design::rail)
        .padding(16)
        .width(290)
        .height(Fill);
        let main = content.padding(28).width(Fill);
        let body = if self.lang() == 8 {
            row![main, sidebar]
        } else {
            row![sidebar, main]
        };
        self.with_menubar(body.height(Fill).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_name_and_console_follow_tab() {
        let mut app = App::new();
        app.settings.is_device_tools_enabled = true;
        for (page, ..) in navigation::PAGES {
            let _ = app.update(Msg::Page(page));
            assert!(!app.console_visible());
        }
        let _ = app.update(Msg::Page(Tool(Job::Decode)));
        let _ = app.update(Msg::Done(Some(Job::Decode), Ok(Some("Example.1".into()))));
        assert!(app.console_visible());
        let _ = app.update(Msg::Page(Tool(Job::Build)));
        assert!(!app.console_visible());
        assert!(app.folder.is_empty());
        assert_eq!(app.name, "Example.1.apk");
        let _ = app.update(Msg::Name("custom.apk".into()));
        let _ = app.update(Msg::Page(Reports));
        let _ = app.update(Msg::Page(Tool(Job::Build)));
        assert_eq!(app.name, "custom.apk");
        let _ = app.update(Msg::Edit(Field::Project, "Next folder".into()));
        assert_eq!(app.name, "Next folder.apk");
        let _ = app.update(Msg::ToggleConsole);
        assert!(app.console_visible());
        for menu in 0..5 {
            let _ = app.update(Msg::Menu(Some(menu)));
            let _ = app.view();
        }
        use iced::keyboard::key::Named;
        let _ = app.update(Msg::Menu(Some(1)));
        let _ = app.update(Msg::MenuKey(Named::ArrowRight));
        assert_eq!(app.menu, Some(2));
        let _ = app.update(Msg::MenuKey(Named::ArrowDown));
        let _ = app.update(Msg::MenuKey(Named::ArrowDown));
        let _ = app.update(Msg::MenuKey(Named::Enter));
        assert_eq!(app.page, Explore);
        assert!(app.menu.is_none() && !app.console_visible());
    }

    #[test]
    fn patch_and_diagnostics_are_independent() {
        let mut app = App::new();
        app.settings = Settings::default();
        assert!(!app.settings.frida_diagnostics);
        let _ = app.update(Msg::Page(Tool(Job::Patch)));
        let _ = app.update(Msg::Dropped("sample.apk".into()));
        let _ = app.update(Msg::PatchName("sample-patched.apk".into()));
        assert_eq!(app.page, Tool(Job::Patch));
        assert_eq!(app.input(Job::Patch), "sample.apk");
        assert_eq!(app.name, "rebuilt.apk");
        let _ = app.view();
        let _ = app.update(Msg::Page(Tool(Job::Check)));
        let _ = app.update(Msg::FridaDiagnostics(true));
        assert!(app.settings.frida_diagnostics && app.running.is_none());
        let _ = app.update(Msg::Install(Download::Frida));
        assert!(app.running.is_some());
        let _ = app.update(Msg::Installed(Download::Frida, Ok("sdk".into())));
        assert_eq!(app.settings.frida_sdk_path, "sdk");
        assert!(app.settings.ubersign_path.is_empty() && app.settings.apktool_path.is_empty());
        let _ = app.view();
        #[cfg(feature = "frida-local-sdk")]
        {
            let version = frida::Frida::version();
            assert!(!version.is_empty());
            println!("Frida Core {version}");
        }
        let _ = app.update(Msg::FridaDiagnostics(false));
        assert!(!app.settings.frida_diagnostics);
    }
    #[test]
    fn custom_signing_is_exclusive_and_changing_path_clears_secrets() {
        let mut app = App::new();
        app.settings = Settings::default();
        app.page = Tool(Job::Check);
        let _ = app.update(Msg::UberSigner(true));
        let _ = app.update(Msg::CustomKey(true));
        assert!(!app.settings.use_uber_signer && !app.settings.use_uber_debug_key);
        let _ = app.update(Msg::Edit(Field::Keystore, "one.jks".into()));
        let _ = app.update(Msg::Alias("first".into()));
        let _ = app.update(Msg::StorePassword("password".to_string().into()));
        let _ = app.update(Msg::KeyPassword("private".to_string().into()));
        let _ = app.view();
        let _ = app.update(Msg::Edit(Field::Keystore, "two.p12".into()));
        let k = app.settings.custom_keystore.as_ref().unwrap();
        assert!(
            k.alias.is_empty()
                && k.store_password.expose().is_empty()
                && k.key_password.expose().is_empty()
        );
        let _ = app.update(Msg::UberDebugKey(true));
        assert!(app.settings.custom_keystore.is_none());
    }

    #[test]
    fn shared_key_is_opt_in_and_exclusive() {
        let mut app = App::new();
        app.settings = Settings::default();
        assert!(!app.settings.use_uber_debug_key);
        let _ = app.update(Msg::UberDebugKey(true));
        assert!(app.settings.use_uber_debug_key && !app.settings.use_uber_signer);
        let _ = app.update(Msg::UberSigner(true));
        assert!(app.settings.use_uber_signer && !app.settings.use_uber_debug_key);
        let _ = app.update(Msg::UberSigner(false));
        assert!(!app.settings.use_uber_signer && !app.settings.use_uber_debug_key);
    }

    #[test]
    fn download_requires_an_explicit_opt_in() {
        let mut app = App::new();
        app.page = Tool(Job::Check);
        app.settings = Settings::default();
        for tool in [Download::Apktool, Download::Signer, Download::Frida] {
            let _ = app.update(Msg::Install(tool));
            assert!(app.running.is_none());
        }
    }
    #[test]
    fn individual_download_preserves_other_tool() {
        let mut app = App::new();
        app.settings.ubersign_path = "custom-signer".into();
        let _ = app.update(Msg::Installed(Download::Apktool, Ok("tool.jar".into())));
        assert_eq!(app.settings.apktool_path, "tool.jar");
        assert_eq!(app.settings.ubersign_path, "custom-signer");
    }

    #[test]
    fn close_waits_for_cleanup() {
        let mut app = App::new();
        let (_tx, log) = mpsc::channel(1);
        let (stop, mut cancel) = oneshot::channel();
        app.running = Some(Running {
            log,
            stop: Some(stop),
        });
        let _ = app.update(Msg::Close);
        assert!(app.closing && app.running.is_some());
        assert_eq!(cancel.try_recv(), Ok(()));
        let _ = app.update(Msg::Done(Some(Job::Decode), Err("Cancelled".into())));
        assert!(app.running.is_none());
    }
    #[test]
    fn device_list_drops_old_selection() {
        let mut app = App::new();
        app.serial = "old".to_owned();
        app.console = "old offline\nnew device\nother device".into();
        let _ = app.update(Msg::Done(Some(Job::Devices), Ok(None)));
        assert!(app.serial.is_empty());
        assert_eq!(app.devices.len(), 2);
        app.console = "new device".into();
        let _ = app.update(Msg::Done(Some(Job::Devices), Ok(None)));
        assert_eq!(app.serial, "new");
    }
}
