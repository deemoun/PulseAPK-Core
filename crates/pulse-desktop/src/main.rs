#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod bindings;
mod build_ui;
mod clearable;
mod debugger;
mod design;
mod devices;
mod explorer;
mod feedback;
mod fixture;
mod menubar;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod navigation;
mod overview_ui;
mod palette;
mod patch_ui;
mod performance;
mod resources;
mod scan_details;
mod settings_ui;
mod source_debug;
mod welcome;
use design::{BOLD, MEDIUM, icon};
use settings_ui::Signing;
mod i18n;
mod import;
mod startup_dialog;
mod table;
mod tree_ui;
use iced::widget::{Column, pick_list};
use pulse_workflows::{patch::Mode as PatchMode, reports::Report};
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Tool(Job),
    Reports,
    Explore,
    Resources,
    About,
}
use Page::{About, Explore, Reports, Tool};
use iced::{
    Element, Fill, Font, Subscription, Task, Theme,
    widget::{button, checkbox, column, container, row, scrollable, space, text},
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

// Exercise the linked engine in the shipped binary without starting a GUI,
// network access or a device. Only create new files in the caller's directory.
fn check_embedded_dex() -> Result<(), Box<dyn std::error::Error>> {
    for (class, file) in [("Example", "classes.dex"), ("Other", "classes2.dex")] {
        let descriptor = format!("Lorg/pulse/ci/{class};");
        let source = format!(".class public {descriptor}\n.super Ljava/lang/Object;\n");
        let bytes = pulse_dex::assemble(&[source])?;
        if pulse_dex::DexFile::index(&bytes)? != [descriptor.as_str()]
            || !pulse_dex::DexFile::from_bytes(&bytes)?
                .smali_at(0)?
                .contains(&descriptor)
        {
            return Err("Unexpected DEX class".into());
        }
        use std::io::Write;
        std::fs::File::create_new(file)?.write_all(&bytes)?;
    }
    Ok(())
}

fn main() -> iced::Result {
    if std::env::args_os().skip(1).eq(["--check-embedded-dex"]) {
        if let Err(error) = check_embedded_dex() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    iced::application(
        || {
            #[cfg(target_os = "macos")]
            set_dock_icon();
            App::boot()
        },
        App::update,
        App::view,
    )
    .title(App::window_title)
    .theme(|app: &App| design::selected(&app.settings.theme_mode))
    .default_font(design::UI)
    .subscription(App::subscription)
    .exit_on_close_request(false)
    .window(window_settings())
    .window_size((1296., 800.))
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
    #[cfg(any(windows, target_os = "macos"))]
    NativeInit(iced::window::Id),
    #[cfg(any(windows, target_os = "macos"))]
    NativeCommand(String),
    #[cfg(any(windows, target_os = "macos"))]
    NativeReady(bool),
    CopyNotice(String),
    WindowWidth(f32),
    Notice(&'static str),
    Expire,
    Dismiss,
    ReleaseChecked(Option<pulse_platform::updates::Update>),
    PromptAnswer(bool),
    Blocked,
    Import(import::Event),

    Menu(Option<usize>),
    Resource(resources::Event),
    Archive(explorer::archive::Action),
    Palette(palette::Action),
    MenuKey(iced::keyboard::key::Named),
    ToggleConsole,
    Website(Website),
    OpenLicense,
    Close,
    Checkpoint,
    Rail,
    RailWidth(f32),
    CheckSdk,
    SdkResult(u64, bool),
    FlutterResources,
    Overview,
    OverviewReady(u64, Result<Arc<overview_ui::Info>, String>),
    CopyInfo(String),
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
    Source(source_debug::Event),
    PatchName(String),
    PatchCode(String),
    KeepCode(bool),
    PatchVersion(String),
    PatchLabel(String),
    PatchResources(bool),
    PatchSources(bool),
    PreserveSecondary(bool),
    FixtureScripts(bool),
    ScriptSupport(u64, bool),
    PatchMode(PatchMode),
    PickScript,
    CopySample,
    Signing(Signing),
    Alias(String),
    StorePassword(pulse_core::Password),
    KeyPassword(pulse_core::Password),

    Apktool(bool),
    DexMode(pulse_core::DexMode),
    Name(String),
    Reveal,
    BuildAction(build_ui::Action),
    BuildIssues(Arc<Vec<(String, String)>>),
    Built(Result<pulse_workflows::build::BuildResult, String>),
    Sources(bool),
    Resources(bool),
    Project,
    ScanApk,
    ScanFolder,
    FindFolder,
    SearchText(String),
    SearchCase(bool),
    SearchExtension(String),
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
    ExploreDex(String),
    ExploreLine(pulse_workflows::reports::scanner::Location),
    ToggleSignal(usize),
    SignalOffset(usize),
    CopyLocation(String),
    Dropped(PathBuf),
    Edit(Field, String),
    Browse(Field),
    Devices(bool),
    SetTheme(&'static str),
    Save,
    Install(Download),
    Installed(Download, Result<PathBuf, String>),
    PrepareProject,
    Start(Job),
    Cancel,
    Bound(usize),
    Remap(usize, &'static str),
    Wheel(&'static str, f32, f32),
    Monitor,
    Tick,
    Done(Option<Job>, Result<Option<PathBuf>, String>),
    ConsoleFilter(String),
    Copy,
}
struct Running {
    started: std::time::Instant,
    log: mpsc::Receiver<String>,
    stop: Option<oneshot::Sender<()>>,
}
impl Running {
    fn new(log: mpsc::Receiver<String>, stop: Option<oneshot::Sender<()>>) -> Self {
        Self {
            log,
            stop,
            started: std::time::Instant::now(),
        }
    }
}
struct App {
    toast: Option<feedback::Toast>,
    compact: bool,
    wide_override: bool,
    rail: bool,
    rail_width: f32,
    overview: overview_ui::State,
    prompt: Option<startup_dialog::Prompt>,
    import: Option<import::State>,
    palette: Option<palette::Panel>,
    recent_apks: Vec<String>,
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
    search: pulse_workflows::reports::search::Search,
    table: table::Table,
    exclude: bool,
    apk: String,
    resources: resources::State,
    explorer: explorer::Explorer,
    tabs: Vec<(Page, navigation::TabState)>,
    project: String,
    source: source_debug::Source,
    patch_name: String,
    script_check: u64,
    script_support: Option<bool>,
    patch: pulse_workflows::patch::Options,
    name: String,
    build_history: Vec<build_ui::Record>,
    history_open: bool,
    build_panel: build_ui::Panel,
    reveal: Option<PathBuf>,
    unsigned: String,
    folder: String,
    status: String,
    console: String,
    menu: Option<usize>,
    #[cfg(any(windows, target_os = "macos"))]
    native: native::State,
    menu_cursor: Option<usize>,
    console_open: Option<bool>,
    console_filter: String,
    keys: bindings::Keys,
    monitor: performance::Monitor,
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
            toast: None,
            palette: None,
            recent_apks: vec![],
            session: None,
            compact: false,
            wide_override: false,
            rail: false,
            rail_width: 306.,
            overview: Default::default(),
            prompt: None,
            import: None,
            last_session: vec![],
            page: Tool(Job::Decode),
            closing: false,
            devices: Vec::new(),
            device: Default::default(),
            debug: None,
            inspector: None,
            serial: String::new(),
            report: None,
            search: Default::default(),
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
            resources: Default::default(),
            explorer: Default::default(),
            tabs: Vec::new(),
            project: String::new(),
            source: Default::default(),
            patch_name: "patched.apk".into(),
            script_check: 0,
            script_support: None,
            patch: Default::default(),
            name: "rebuilt.apk".into(),
            build_history: vec![],
            history_open: false,
            build_panel: Default::default(),
            reveal: None,
            unsigned: String::new(),
            folder: String::new(),
            console: String::new(),
            menu: None,
            #[cfg(any(windows, target_os = "macos"))]
            native: Default::default(),
            menu_cursor: None,
            console_open: None,
            console_filter: String::new(),
            keys: Default::default(),
            monitor: Default::default(),
            running: None,
        }
    }

    fn engine(&self, job: Job) -> Option<&'static str> {
        Some(match job {
            Job::Decode if self.settings.use_apktool => "Apktool",
            Job::Build => {
                let path = std::path::Path::new(&self.project);
                if self.project.is_empty() {
                    return None;
                }
                use pulse_platform::project::{BuildEngine, build_engine};
                match build_engine(path, self.settings.use_apktool)? {
                    BuildEngine::InApp => "In-App",
                    BuildEngine::Apktool => "Apktool",
                    BuildEngine::Imported if path.join("resources.arsc").is_file() => "In-App",
                    BuildEngine::Imported => "In-App + AAPT2",
                }
            }
            Job::Sign
                if self.settings.use_uber_signer && self.settings.custom_keystore.is_none() =>
            {
                "Uber APK Signer"
            }
            Job::Patch | Job::Sign | Job::Decode => "In-App",
            _ => return None,
        })
    }

    fn engine_badge(name: &'static str) -> Element<'static, Msg> {
        container(text(name).font(MEDIUM).size(12))
            .padding([4, 9])
            .style(|t: &Theme| {
                let palette = &t.extended_palette().primary.weak;
                container::Style::default()
                    .background(palette.color)
                    .color(palette.text)
                    .border(iced::Border::default().rounded(12))
            })
            .into()
    }

    fn build_controls(&self, ready: bool, build: Msg) -> Element<'_, Msg> {
        iced::widget::row![
            checkbox(self.settings.sign_apk)
                .style(design::checkbox)
                .label(self.tr("SignApk"))
                .on_toggle_maybe(ready.then_some(Msg::SignBuild)),
            Self::engine_badge("In-App"),
            button(self.tr("MenuBuild")).on_press_maybe(ready.then_some(build))
        ]
        .align_y(iced::Center)
        .spacing(10)
        .wrap()
        .into()
    }
    fn subscription(&self) -> Subscription<Msg> {
        let events = if self.import.is_some() {
            iced::event::listen_with(|ev, _, _| match ev {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                }) => Some(Msg::Import(import::Event::Cancel)),
                _ => None,
            })
        } else if self.palette.is_some() {
            iced::event::listen_with(palette::keys)
        } else if self.work_prompt() {
            iced::event::listen_with(|ev, _, _| match ev {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                }) => Some(explorer::work::msg(explorer::work::Action::Escape)),
                _ => None,
            })
        } else if self.show_prompt() {
            Subscription::none()
        } else if self.running.is_some() {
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
                }) => bindings::shortcut(key.as_ref(), modifiers),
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
            if self.explorer.dock_animating() || self.explorer.gliding() {
                iced::window::frames().map(|_| Msg::Tick)
            } else {
                Subscription::none()
            },
            events,
            if self.page == Page::Resources && self.resources.polling() {
                iced::time::every(std::time::Duration::from_millis(350))
                    .map(|_| resources::work::send(resources::work::Cmd::Pulse))
            } else {
                Subscription::none()
            },
            if self.page == Page::Resources
                && self.menu.is_none()
                && self.import.is_none()
                && !self.show_prompt()
                && self.palette.is_none()
                && self.running.is_none()
            {
                iced::event::listen_with(|ev, status, _| match ev {
                    iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                        Some(resources::work::send(resources::work::Cmd::Mods(m)))
                    }
                    iced::Event::Window(iced::window::Event::FileHovered(_)) => {
                        Some(resources::work::send(resources::work::Cmd::Hover(true)))
                    }
                    iced::Event::Window(iced::window::Event::FilesHoveredLeft) => {
                        Some(resources::work::send(resources::work::Cmd::Hover(false)))
                    }
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key,
                        modifiers,
                        ..
                    }) if status == iced::event::Status::Ignored
                        && ((modifiers.command()
                            && matches!(&key,iced::keyboard::Key::Character(t) if t.eq_ignore_ascii_case("f")))
                            || (modifiers.is_empty()
                                && matches!(
                                    key,
                                    iced::keyboard::Key::Named(
                                        iced::keyboard::key::Named::ArrowDown
                                            | iced::keyboard::key::Named::ArrowUp
                                            | iced::keyboard::key::Named::ArrowLeft
                                            | iced::keyboard::key::Named::ArrowRight
                                            | iced::keyboard::key::Named::Home
                                            | iced::keyboard::key::Named::End
                                            | iced::keyboard::key::Named::Enter
                                            | iced::keyboard::key::Named::Delete
                                    )
                                ))) =>
                    {
                        Some(Msg::Resource(resources::Event::Keyboard(key)))
                    }
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Space),
                        repeat: false,
                        modifiers,
                        ..
                    }) if modifiers.is_empty() && status == iced::event::Status::Ignored => {
                        Some(resources::work::send(resources::work::Cmd::Quick))
                    }
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::F11),
                        repeat: false,
                        ..
                    }) => Some(Msg::Resource(resources::Event::Screen)),
                    _ => None,
                })
            } else {
                Subscription::none()
            },
            iced::event::listen_with(|ev, _, _| match ev {
                iced::Event::Window(iced::window::Event::Resized(size)) => {
                    Some(Msg::WindowWidth(size.width))
                }
                _ => None,
            }),
            #[cfg(any(windows, target_os = "macos"))]
            iced::window::open_events().map(Msg::NativeInit),
            #[cfg(any(windows, target_os = "macos"))]
            Subscription::run(native::events),
            menu_keys,
            if self.toast.is_some() {
                iced::time::every(Duration::from_millis(300)).map(|_| Msg::Expire)
            } else {
                Subscription::none()
            },
            if self.page == Explore && self.explorer.check_due() && self.running.is_none() {
                iced::time::every(Duration::from_millis(250))
                    .map(|_| explorer::review::msg(explorer::review::Action::Tick))
            } else {
                Subscription::none()
            },
            if self.explorer.edge_scroll() {
                iced::time::every(Duration::from_millis(40))
                    .map(|_| Msg::Archive(explorer::archive::Action::Scroll))
            } else {
                Subscription::none()
            },
            if self.explorer.archive_dragging() {
                iced::event::listen_with(|event, _, _| match event {
                    iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                        iced::mouse::Button::Left,
                    ))
                    | iced::Event::Window(iced::window::Event::Unfocused) => {
                        Some(Msg::Archive(explorer::archive::Action::End))
                    }
                    _ => None,
                })
            } else {
                Subscription::none()
            },
            if self.explorer.dragging_tab() {
                iced::event::listen_with(|event, _, _| match event {
                    iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                        iced::mouse::Button::Left,
                    ))
                    | iced::Event::Window(iced::window::Event::Unfocused) => {
                        Some(explorer::work::msg(explorer::work::Action::CancelDrag))
                    }
                    _ => None,
                })
            } else {
                Subscription::none()
            },
            if self.page == Explore
                && !self.overview.visible
                && self.menu.is_none()
                && self.import.is_none()
                && !self.show_prompt()
                && !self.work_prompt()
                && self.palette.is_none()
                && self.running.is_none()
            {
                if self.explorer.in_archive() {
                    iced::event::listen_with(explorer::archive::keys)
                } else {
                    iced::event::listen_with(explorer::browser::keys)
                }
            } else {
                Subscription::none()
            },
            if self.explorer.working() {
                iced::time::every(Duration::from_millis(120)).map(|_| Msg::Tick)
            } else {
                Subscription::none()
            },
            iced::time::every(Duration::from_secs(if self.explorer.is_editing() {
                1
            } else {
                3
            }))
            .map(|_| Msg::Checkpoint),
            iced::event::listen_with(|ev, _, _| {
                matches!(ev, iced::Event::Window(iced::window::Event::Unfocused))
                    .then_some(Msg::Checkpoint)
            }),
            iced::window::close_requests().map(|_| Msg::Close),
        ])
    }

    fn drain(&mut self) {
        if let Some(job) = self.running.as_mut() {
            while let Ok(chunk) = job.log.try_recv() {
                if chunk.starts_with("• ") {
                    self.build_panel.stage = chunk.trim().chars().take(86).collect();
                }
                self.console.push_str(&chunk)
            }
            let cut = self
                .console
                .floor_char_boundary(self.console.len().saturating_sub(32000));
            self.console.drain(..cut);
        }
    }

    fn finish_running(&mut self) {
        self.drain();
        self.build_panel.stage.clear();
        if let Some(job) = self.running.take() {
            let elapsed = job.started.elapsed();
            let time = if elapsed.as_secs() == 0 {
                format!("{} ms", elapsed.as_millis())
            } else {
                format!("{:.2} s", elapsed.as_secs_f64())
            };
            self.console
                .push_str(&format!("\n{} · {time}\n", self.tr("Elapsed")));
        }
    }

    fn console_visible(&self) -> bool {
        self.console_open.unwrap_or_else(|| {
            !self.console.trim().is_empty()
                && !matches!(self.page, Explore | Page::Resources | About | Reports)
        })
    }

    fn select_folder(&mut self, value: String) {
        if self.project != value {
            self.name = pulse_workflows::build::suggested_name(std::path::Path::new(&value));
            self.project = value;
            self.report = None;
        }
    }

    fn diagnostic_button(&self, reason: &str) -> Element<'static, Msg> {
        button(self.tr("CopyDetails"))
            .style(design::secondary)
            .on_press(Msg::CopyInfo(format!(
                "PulseAPK {} · {} {}\n{}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH,
                reason
            )))
            .into()
    }
    fn window_title(&self) -> String {
        if self.explorer.unsaved() {
            format!("● {} — {}", self.tr("AppTitle"), self.tr("UnsavedCode"))
        } else {
            self.tr("AppTitle").into()
        }
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let hidden = self.explorer.dock_hidden();
        if matches!(
            &msg,
            Msg::Page(_) | Msg::Dropped(_) | Msg::Archive(_) | Msg::Explorer(_)
        ) && !matches!(&msg, Msg::Explorer(explorer::Event::Scroll(..)))
        {
            self.explorer.stop_glide();
        }
        let was_full = self.explorer.fullscreen() || self.resources.full();
        let frame = matches!(msg, Msg::Tick);
        let task = self.handle(msg);
        if self.page != Page::Explore || self.overview.visible {
            self.explorer.exit_fullscreen();
        }
        if self.page != Page::Resources || self.overview.visible {
            self.resources.exit_full()
        }
        let full = self.explorer.fullscreen() || self.resources.full();
        let task = if full != was_full {
            Task::batch([
                task,
                iced::window::oldest().and_then(move |id| {
                    iced::window::set_mode(
                        id,
                        if full {
                            iced::window::Mode::Fullscreen
                        } else {
                            iced::window::Mode::Windowed
                        },
                    )
                }),
            ])
        } else {
            task
        };
        let task = if frame && self.explorer.gliding() {
            Task::batch([task, self.explorer.glide_frame()])
        } else {
            task
        };
        self.explorer.animate_dock(hidden);
        self.monitor.update(
            self.running.is_some()
                || self.explorer.working()
                || self.explorer.reading()
                || self.overview.loading
                || self.explorer.indexing(),
        );
        #[cfg(any(windows, target_os = "macos"))]
        let task = Task::batch([task, self.sync_native()]);
        task
    }
    fn handle(&mut self, msg: Msg) -> Task<Msg> {
        #[cfg(any(windows, target_os = "macos"))]
        match &msg {
            Msg::NativeInit(id) => {
                self.native.window = Some(*id);
                return Task::none();
            }
            Msg::NativeReady(ok) => {
                self.native.ready = *ok;
                return Task::none();
            }
            Msg::NativeCommand(_) if self.import.is_some() => return Task::none(),
            Msg::NativeCommand(k) => {
                return self
                    .native_command(k)
                    .map_or_else(Task::none, |m| self.handle(m));
            }
            _ => {}
        }
        if !matches!(
            &msg,
            Msg::Tick
                | Msg::SdkResult(..)
                | Msg::OverviewReady(..)
                | Msg::ReleaseChecked(_)
                | Msg::ScriptSupport(..)
                | Msg::Expire
                | Msg::Notice(_)
                | Msg::Dismiss
                | Msg::Checkpoint
                | Msg::Explorer(
                    explorer::Event::Review(
                        explorer::review::Action::Tick
                            | explorer::review::Action::Checked(..)
                            | explorer::review::Action::Ready(..)
                    ) | explorer::Event::Scroll(..)
                        | explorer::Event::Loaded(..)
                        | explorer::Event::Indexed(..)
                )
                | Msg::MenuKey(_)
                | Msg::Menu(_)
        ) {
            self.menu = None;
        }
        match msg {
            #[cfg(any(windows, target_os = "macos"))]
            Msg::NativeInit(_) | Msg::NativeCommand(_) | Msg::NativeReady(_) => unreachable!(),
            Msg::Palette(a) => return self.palette_event(a),
            Msg::CopyNotice(label) => {
                self.toast = Some(feedback::Toast::copied(label));
                return Task::none();
            }
            Msg::Notice(label) => {
                self.toast = Some(feedback::Toast::new(label));
                return Task::none();
            }
            Msg::Dismiss => {
                self.toast = None;
                return Task::none();
            }
            Msg::Expire => {
                if self.toast.as_ref().is_some_and(feedback::Toast::expired) {
                    self.toast = None;
                }
                return Task::none();
            }
            Msg::Blocked => return Task::none(),
            Msg::Import(e) => return self.import_event(e),
            Msg::ReleaseChecked(update) => {
                self.choose_prompt(update);
                return Task::none();
            }
            Msg::PromptAnswer(yes) => {
                if let Some(site) = self.answer_prompt(yes) {
                    return self.update(Msg::Website(site));
                }
                return Task::none();
            }
            Msg::Checkpoint => {
                if let Err(e) = self.checkpoint() {
                    self.status = e.to_string()
                }
                return Task::none();
            }
            Msg::Close if self.import.is_some() => return self.import_event(import::Event::Cancel),
            Msg::Close if self.resources.saving() => {
                self.status = self.tr("ResourceBusy").into();
                return Task::none();
            }
            Msg::Close if self.work_prompt() || self.confirm_quit() => return Task::none(),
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
            Msg::Source(event) => return self.source_event(event),
            Msg::Debugger(event) => return self.debugger_event(event),
            Msg::Fixture(event) => return self.fixture_event(event),
            Msg::Device(event) => return self.device_event(event),
            Msg::Bound(k) => return self.bound(k),
            Msg::Remap(i, k) => self.remap(i, k),
            Msg::Wheel(id, delta, max) => self.explorer.wheel(id, delta, max),
            Msg::Monitor => self.monitor.toggle(),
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
                if self.page == Page::Resources && self.menu.is_none() && menu.is_none() {
                    self.resource_key(false)
                }
                self.menu_cursor = None;
                self.menu = menu;
                if menu.is_some() {
                    return iced::widget::operation::focus("menu-bar");
                }
            }
            Msg::ToggleConsole => self.console_open = Some(!self.console_visible()),
            Msg::ConsoleFilter(value) => self.console_filter = value,
            Msg::Copy => return crate::feedback::copy(self.visible_log()),
            Msg::Cancel => {
                if let Some(stop) = self.running.as_mut().and_then(|r| r.stop.take()) {
                    let _ = stop.send(());
                    self.status = self.tr("Cancelling").into()
                }
            }
            Msg::Installed(tool, result) => {
                self.finish_running();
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
            Msg::BuildIssues(issues) => {
                self.finish_running();
                self.status = format!("{} · {}", self.tr("ProblemsPanel"), issues.len());
                self.resources.show_issues(&issues);
                self.page = Page::Resources;
            }
            Msg::BuildAction(action) => return self.build_action(action),
            Msg::Built(result) => {
                let elapsed = self
                    .running
                    .as_ref()
                    .map(|r| r.started.elapsed())
                    .unwrap_or_default();
                self.finish_running();
                self.record_build(&result, elapsed);
                self.status = match result {
                    Ok(result) => {
                        if self.page == Page::Resources {
                            let signed = result.signed.as_ref().ok().and_then(|v| v.as_ref());
                            self.resources.build_summary(
                                std::path::Path::new(&self.apk),
                                signed.unwrap_or(&result.unsigned),
                                signed.is_some(),
                                self.explorer.resource_inputs().map_or(0, |(_, e)| e.len()),
                            );
                        }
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
                self.finish_running();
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
                        {
                            self.toast = Some(feedback::Toast::new("Saved"));
                            format!("{} • {value}", self.tr("Saved"))
                        }
                    }
                    Ok(None) if job.is_none() => String::new(),
                    Ok(None) => self.tr("Complete").into(),
                    Err(e) => self.tr_error(&e),
                };
                self.console.push_str(&format!("\n{}\n", self.status));
            }
            Msg::Loaded(result) => {
                self.finish_running();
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
            Msg::Resource(event) => return self.resource_event(event),
            Msg::Archive(a) => return self.archive_event(a),
            Msg::Explorer(event) => return self.dispatch_explorer(event),
            _ if self.running.is_some() => (),
            Msg::Shortcut(action) => return self.shortcut(action),
            Msg::ExtractBeside(value) => self.settings.extract_to_apk_folder = value,
            Msg::Signing(mode) => mode.apply(&mut self.settings),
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
            Msg::DexMode(mode) => self.settings.dex_mode = mode,
            Msg::Apktool(value) => self.settings.use_apktool = value,
            Msg::SignBuild(value) => self.settings.sign_apk = value,
            Msg::FixtureEnabled(on) => self.settings.frida_fixture_debug = on,
            Msg::FridaDiagnostics(value) => self.settings.frida_diagnostics = value,
            Msg::ScriptSupport(id, supported) => {
                if id == self.script_check {
                    self.script_support = Some(supported);
                    if !supported {
                        self.patch.mode = PatchMode::Version;
                    }
                }
            }
            Msg::FixtureScripts(on) => {
                if on && self.script_support != Some(true) {
                    return Task::none();
                }
                self.settings.fixture_scripts = on;
                if !on {
                    self.patch.mode = PatchMode::Version
                }
            }
            Msg::PatchMode(mode) => {
                if (self.script_support == Some(true) && self.settings.fixture_scripts)
                    || mode == PatchMode::Version
                {
                    self.patch.mode = mode
                }
            }
            Msg::CopySample => {
                return crate::feedback::copy(pulse_workflows::patch::SAMPLE.to_owned());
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
            Msg::PatchCode(v) => self.patch.code = v,
            Msg::KeepCode(v) => self.patch.keep_code = v,
            Msg::PatchVersion(v) => self.patch.version = v,
            Msg::PatchLabel(v) => self.patch.label = v,
            Msg::PatchResources(v) => self.patch.resources = v,
            Msg::PatchSources(v) => self.patch.sources = v,
            Msg::PreserveSecondary(v) => self.patch.preserve_secondary = v,
            Msg::PatchName(value) => self.patch_name = value,
            Msg::Website(Website::FridaReleases) if !self.settings.frida_diagnostics => (),
            Msg::Name(value) => self.name = value,
            Msg::OpenLicense => {
                if let Err(e) = pulse_platform::open_license() {
                    self.status = self.tr_error(&e.to_string());
                }
            }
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
            Msg::WindowWidth(width) => {
                let compact = width < 1100.;
                if self.compact != compact {
                    self.wide_override = false;
                    self.compact = compact;
                }
                return Task::none();
            }
            Msg::RailWidth(w) => self.rail_width = w.clamp(270., 430.),
            Msg::Rail if self.compact => self.wide_override = !self.wide_override,
            Msg::Rail => self.rail = !self.rail,
            Msg::CheckSdk => return self.check_sdk(),
            Msg::SdkResult(id, ok) => self.finish_sdk(id, ok),
            Msg::FlutterResources => return self.flutter_resources(),
            Msg::Overview => return self.overview_task(),
            Msg::CopyInfo(value) => return crate::feedback::copy(value),
            Msg::OverviewReady(id, result) => {
                if id == self.overview.generation {
                    self.overview.loading = false;
                    self.overview.result = Some(result)
                }
            }
            Msg::Page(page) => return self.navigate(page),
            Msg::Dropped(path) => {
                self.resources.end_hover();
                if path.is_dir() {
                    self.select_folder(path.display().to_string());
                    if self.page != Reports {
                        return self.navigate(Tool(Job::Build));
                    }
                } else if import::bundle(&path)
                    || path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
                {
                    return self.select_apk(path.display().to_string());
                } else if self.page == Page::Resources {
                    return self.resource_action(resources::Action::Replace(path));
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
                self.running = Some(Running::new(log, Some(stop)));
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
            Msg::SignalOffset(start) => self.table.signal_offset = start,
            Msg::ExploreDex(dex) => return self.explore_scan(Some(dex), None),
            Msg::ExploreLine(location) => return self.explore_scan(None, Some(location)),
            Msg::ToggleSignal(index) => self.table.toggle_signal(index),
            Msg::CopyLocation(path) => return crate::feedback::copy(path),
            Msg::Offset(start) => self.table.offset = start,
            Msg::Exclude(value) => self.exclude = value,
            Msg::SearchText(t) => self.search.query = t,
            Msg::SearchCase(c) => self.search.match_case = c,
            Msg::SearchExtension(e) => self.search.extension = e,
            Msg::FindFolder
            | Msg::ScanApk
            | Msg::ScanFolder
            | Msg::Project
            | Msg::Review
            | Msg::OpenReport => {
                let apk = matches!(msg, Msg::ScanApk).then(|| PathBuf::from(&self.apk));
                let scan = matches!(msg, Msg::ScanFolder);
                let search = matches!(msg, Msg::FindFolder).then(|| self.search.clone());
                if !matches!(msg, Msg::OpenReport) {
                    self.report = None;
                }
                self.reveal = None;
                let structure = matches!(msg, Msg::Project);
                let exclude = self.exclude;
                let open = matches!(msg, Msg::OpenReport);
                let project = PathBuf::from(&self.project);
                let (scan_log, log) = mpsc::channel(1);
                let (stop, mut cancel) = oneshot::channel();
                self.running = Some(Running::new(log, Some(stop)));
                self.status = if scan || apk.is_some() {
                    format!("{}…", self.tr("ScanTitle"))
                } else {
                    self.tr("Reading").into()
                };
                return Task::perform(
                    async move {
                        if let Some(apk) = apk {
                            return Report::scan_apk(apk, exclude, scan_log, cancel)
                                .await
                                .map(|r| Some(Arc::new(r)));
                        }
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
                            } else if let Some(search) = search {
                                search.run(&path, exclude, &mut cancelled)
                            } else if scan {
                                Report::scan(&path, exclude, &mut cancelled)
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
                self.running = Some(Running::new(log, None));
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
            Msg::SetTheme(mode) => self.settings.theme_mode = mode.into(),
            Msg::Save => {
                self.status =
                    match profile::root().and_then(|root| profile::save(&root, &self.settings)) {
                        Ok(()) => {
                            self.toast = Some(feedback::Toast::new("SettingsSaved"));
                            self.tr("SettingsSaved").into()
                        }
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
                            Field::Apk => picker
                                .add_filter(
                                    "APK · APKX · XAPK · APKS · APKM · AAB · AAR · DEX · JAR · OBB",
                                    import::EXTENSIONS,
                                )
                                .pick_file()
                                .await,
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
                self.running = Some(Running::new(log, Some(stop)));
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
                self.running = Some(Running::new(log, Some(stop)));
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
                self.running = Some(Running::new(log, Some(stop)));
                self.console.clear();
                self.console_filter.clear();
                self.status = self.tr("Running").into();
                self.reveal = None;
                self.build_panel = Default::default();
                if job == Job::Patch {
                    return Task::perform(
                        pulse_workflows::patch::patch_with_options(
                            self.settings.clone(),
                            self.patch.clone(),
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
            Field::Java => "java (PATH)".into(),
            Field::Adb => "adb (PATH)".into(),
            Field::Signer => "uber-apk-signer-1.3.0.jar".into(),
            Field::Apktool => "apktool.jar".into(),
            Field::Keystore => "*.jks, *.p12, *.pfx".into(),
            _ => "…".to_owned(),
        };
        row![
            text(self.tr(label)).width(128).size(14),
            self.clearable(&hint, value)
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
                row![
                    Self::engine_badge(self.engine(Job::Decode).unwrap()),
                    button(self.tr("DecodeHere"))
                        .style(button::text)
                        .on_press_maybe(self.running.is_none().then_some(Msg::PrepareProject))
                ]
                .align_y(iced::Center)
                .spacing(8),
            );
        }
        fields
    }
    fn report_view(&self) -> Column<'_, Msg> {
        let idle = self.running.is_none();
        let folder = idle && !self.project.is_empty();
        let mut body = column![].spacing(10);
        if self.apk.is_empty() && !folder && self.report.is_none() {
            body = body.push(self.open_apk_prompt());
        }
        body = body.push(
            column![
                text(self.tr("ScanHint")).size(14),
                self.field("DecodedFolder", Field::Project, &self.project),
                checkbox(self.exclude)
                    .style(design::checkbox)
                    .label(self.tr("Exclude"))
                    .on_toggle_maybe(idle.then_some(Msg::Exclude)),
                row![
                    button(self.tr("ScanApk"))
                        .on_press_maybe((idle && !self.apk.is_empty()).then_some(Msg::ScanApk)),
                    button(self.tr("ScanFolder")).on_press_maybe(folder.then_some(Msg::ScanFolder)),
                    button(text(format!("{} JSON", self.tr("Open"))))
                        .style(design::secondary)
                        .on_press_maybe(idle.then_some(Msg::OpenReport))
                ]
                .spacing(10),
                row![
                    button(self.tr("Structure"))
                        .style(design::secondary)
                        .on_press_maybe(folder.then_some(Msg::Project)),
                    button(self.tr("Resources"))
                        .style(design::secondary)
                        .on_press_maybe(folder.then_some(Msg::Review))
                ]
                .spacing(10)
            ]
            .spacing(10),
        );
        if !self.project.is_empty() {
            body = body.push(
                row![
                    self.clearable(self.tr("SearchFolder"), &self.search.query)
                        .on_input(Msg::SearchText),
                    self.clearable(".xml", &self.search.extension)
                        .on_input(Msg::SearchExtension)
                        .width(94),
                    checkbox(self.search.match_case)
                        .label(self.tr("SearchCase"))
                        .on_toggle(Msg::SearchCase),
                    button(self.tr("SearchFolder"))
                        .style(design::secondary)
                        .on_press_maybe(
                            (folder && !self.search.query.trim().is_empty())
                                .then_some(Msg::FindFolder)
                        )
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
        }
        let Some(report) = &self.report else {
            let mut checks = column![text(self.tr("ScanTitle")).font(BOLD)].spacing(8);
            for category in [
                "root_check",
                "emulator_check",
                "hardcoded_creds",
                "sql_query",
                "http_url",
            ] {
                checks =
                    checks.push(text(format!("•  {}", i18n::term(self.lang(), category))).size(15));
            }
            return body.push(
                container(checks)
                    .style(design::panel)
                    .width(Fill)
                    .padding(14),
            );
        };
        let table = &self.table;
        body = body.push(text(i18n::overview(self.lang(), report)).size(15));
        if let Some(info) = &report.details {
            if !info.signals.is_empty() {
                let mut rows = column![
                    row![
                        text(self.tr("Category")).width(iced::FillPortion(3)),
                        text(self.tr("ScanPriority")).width(Fill),
                        text(self.tr("ScanRules")).width(Fill),
                        text(self.tr("ScanFiles")).width(Fill),
                        text(self.tr("ScanLines")).width(iced::FillPortion(2))
                    ]
                    .spacing(8)
                ]
                .spacing(8);
                for (index, signal) in info.signals.iter().enumerate() {
                    let active = table.signal == Some(index);
                    let cells = row![
                        text(format!(
                            "{}  {}",
                            if active { "▾" } else { "›" },
                            i18n::term(self.lang(), &signal.category)
                        ))
                        .width(iced::FillPortion(3)),
                        text(i18n::term(self.lang(), &signal.priority)).width(Fill),
                        text(signal.patterns.to_string()).width(Fill),
                        text(signal.files.to_string()).width(Fill),
                        text(signal.lines.to_string())
                            .font(if signal.lines > 0 { BOLD } else { MEDIUM })
                            .width(iced::FillPortion(2))
                    ]
                    .spacing(8)
                    .align_y(iced::Center);
                    rows = rows.push(
                        button(cells)
                            .width(Fill)
                            .padding([8, 10])
                            .style(move |theme, status| design::nav(theme, status, active))
                            .on_press(Msg::ToggleSignal(index)),
                    );
                    if active {
                        rows = rows.push(self.scan_details(signal));
                    }
                }
                body = body.push(container(rows).padding(14).style(design::panel));
            }
            if !info.permissions.is_empty() {
                body = body
                    .push(
                        text(format!(
                            "{} · {}",
                            self.tr("ScanPermissions"),
                            info.permissions.len()
                        ))
                        .font(MEDIUM),
                    )
                    .push(scrollable(text(info.permissions.join("\n")).size(14)).height(90));
            }
        }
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
                    .menu_style(design::dropdown)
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
                    .menu_style(design::dropdown)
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
                    self.clearable(self.tr("Filter"), &table.query)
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
    fn narrow_rail(&self) -> bool {
        if self.compact {
            !self.wide_override
        } else {
            self.rail
        }
    }
    fn sidebar(&self, height: f32) -> Element<'_, Msg> {
        if self.narrow_rail() {
            return self.small_rail(height);
        }
        let idle = self.running.is_none();
        let theme = design::selected(&self.settings.theme_mode);
        let accent = theme.palette().primary;
        // Height here excludes the menu. Allow for the APK overview and all ten tools.
        let (gap, pad): (u16, u16) = if height >= 830. {
            (8, 8)
        } else if height >= 750. {
            (5, 7)
        } else if height >= 630. {
            (4, 5)
        } else {
            (2, 2)
        };
        let tight = height < 750.;
        let mut nav = column![
            column![
                row![
                    text("PulseAPK")
                        .font(BOLD)
                        .size(if tight { 22 } else { 28 })
                        .color(accent)
                        .width(Fill)
                        .center(),
                    design::tool(design::RAIL, self.tr("ToggleRail"), Some(Msg::Rail))
                ]
                .align_y(iced::Center),
                (!tight).then(|| text(self.tr("RailSubtitle"))
                    .font(MEDIUM)
                    .size(12)
                    .color(design::highlight(&theme))),
            ]
            .spacing(4)
            .width(Fill)
            .align_x(iced::Center)
            .padding([gap - 1, 0]),
            container(space().width(Fill).height(1))
                .style(move |_| container::Style::default().background(accent)),
            space().height(2)
        ]
        .spacing(f32::from(gap));
        nav = nav.push(self.apk_picker(tight)).push(space().height(4));
        if !self.apk.is_empty() {
            nav = nav.push(self.overview_button(tight))
        }
        let mut pages = navigation::PAGES;
        pages[2..].rotate_right(1);
        for (page, key, glyph) in pages {
            if page == Tool(Job::Devices) && !self.settings.is_device_tools_enabled {
                continue;
            }
            let active = page == self.page
                || (page == Tool(Job::Devices) && self.page == Tool(Job::DeviceInfo));
            let name = self.tr(key);
            nav = nav.push(
                button(
                    row![
                        container(space().width(if active { 5 } else { 3 }).height(23)).style(
                            move |t: &Theme| container::Style::default().background(if active {
                                design::highlight(t)
                            } else {
                                iced::Color::TRANSPARENT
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
                .padding([pad, 9])
                .width(Fill)
                .style(move |t, status| design::nav(t, status, active))
                .on_press_maybe(idle.then_some(Msg::Page(page))),
            );
        }
        container(
            column![
                scrollable(nav).spacing(6).height(Fill),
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
                .spacing(f32::from(gap))
            ]
            .spacing(f32::from(gap)),
        )
        .style(design::rail)
        .padding([if tight { 6 } else { 12 }, 16])
        .width(Fill)
        .height(Fill)
        .into()
    }
    fn view(&self) -> Element<'_, Msg> {
        let idle = self.running.is_none();
        let theme = design::selected(&self.settings.theme_mode);
        let accent = theme.palette().primary;
        if self.page == Page::Resources && self.resources.full() && !self.overview.visible {
            return self.with_startup_dialog(
                container(self.resource_view())
                    .padding(10)
                    .width(Fill)
                    .height(Fill)
                    .into(),
            );
        }
        if self.page == Explore
            && self.explorer.fullscreen()
            && !self.overview.visible
            && self.explorer.has_code()
        {
            return self.with_startup_dialog(
                container(self.explorer_view())
                    .padding(10)
                    .width(Fill)
                    .height(Fill)
                    .into(),
            );
        }
        let pages = navigation::PAGES;
        let mut title = "";
        for (page, key, _) in pages {
            if page == Tool(Job::Devices) && !self.settings.is_device_tools_enabled {
                continue;
            }
            let active = page == self.page
                || (page == Tool(Job::Devices) && self.page == Tool(Job::DeviceInfo));
            if active {
                title = self.tr(match page {
                    Tool(Job::Decode) => "DecompileHeader",
                    Tool(Job::Build) => "MenuBuild",
                    Tool(Job::Check) => "SettingsHeader",
                    Reports => "AnalyserHeader",
                    _ => key,
                });
            }
        }
        let welcome = self.apk.is_empty()
            && matches!(self.page, Tool(Job::Decode) | Explore | Page::Resources)
            && self.running.is_none();
        let heading = row![
            text(if welcome { self.tr("Welcome") } else { title })
                .size(if self.page == Explore { 21 } else { 27 })
                .font(BOLD)
                .width(Fill),
            self.monitor.enabled.then(|| iced::widget::tooltip(
                text(
                    self.monitor.label(
                        self.overview
                            .result
                            .as_ref()
                            .and_then(|v| v.as_ref().ok())
                            .map(|i| (i.data.size, i.data.classes)),
                        self.tr("CodeClass")
                    )
                )
                .size(13)
                .font(design::CODE),
                container(text(self.tr("Performance")))
                    .padding(7)
                    .style(design::panel),
                iced::widget::tooltip::Position::Bottom
            ))
        ]
        .spacing(10)
        .align_y(iced::Center);
        let mut body = column![heading]
            .spacing(if self.page == Explore { 7 } else { 18 })
            .padding(iced::Padding::default().right(10));
        if self.page == Tool(Job::Patch) {
            body = body.push(self.patch_tabs());
        }
        let s = &self.settings;
        match self.page {
            _ if welcome => body = body.push(self.welcome()),
            About => {
                body = body.push(
                    container(
                        column![
                            row![
                                text("PulseAPK")
                                    .font(BOLD)
                                    .size(28)
                                    .color(accent)
                                    .width(Fill)
                                    .center(),
                                design::tool(design::RAIL, self.tr("ToggleRail"), Some(Msg::Rail))
                            ]
                            .align_y(iced::Center),
                            text(self.tr("About_Subtitle")),
                            text(format!("PulseDEX {}  •  GPL-3.0-only", pulse_dex::VERSION)),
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
                                    .on_press(Msg::Website(Website::Developer)),
                                button(self.tr("OpenLicense"))
                                    .style(design::secondary)
                                    .on_press(Msg::OpenLicense)
                            ]
                            .spacing(10)
                            .wrap()
                        ]
                        .spacing(12),
                    )
                    .width(Fill)
                    .padding(20)
                    .style(design::panel),
                );
            }
            Page::Resources => body = body.push(self.resource_view()),
            Explore => body = body.push(self.explorer_view()),
            Reports => body = body.push(self.report_view()),
            Tool(Job::Check) => body = body.push(self.settings_view()),
            Tool(Job::Devices | Job::DeviceInfo) => body = body.push(self.devices_view()),
            Tool(Job::Patch) if self.source.active => body = body.push(self.source_panel()),
            Tool(job) => {
                if job == Job::Build {
                    body = body.push(self.project_input());
                }
                if job != Job::Build
                    && self.apk.is_empty()
                    && (job != Job::Sign || self.unsigned.is_empty())
                {
                    body = body.push(self.open_apk_prompt());
                } else if job != Job::Build {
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
                    if let Some(engine) = self.engine(job) {
                        source = source.push(Self::engine_badge(engine));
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
                                    self.clearable(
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
                        if job == Job::Patch {
                            body = body.push(self.patch_preview());
                        }
                        if s.sign_apk {
                            body = body.push(self.sign_controls())
                        }
                        if job == Job::Build {
                            body = body.push(self.build_tools());
                            let engine = self.engine(Job::Build);
                            let disabled = !s.use_apktool
                                && !self.project.is_empty()
                                && std::path::Path::new(&self.project)
                                    .join("apktool.yml")
                                    .is_file();
                            let mut actions = row![].align_y(iced::Center).spacing(10);
                            if let Some(name) = engine {
                                actions = actions.push(Self::engine_badge(name));
                            }
                            if engine.is_some() && engine != Some("Apktool") {
                                actions =
                                    actions.push(self.mode_selector()).push(
                                        button(self.tr("ValidateBuild"))
                                            .style(design::secondary)
                                            .on_press_maybe(idle.then_some(Msg::BuildAction(
                                                build_ui::Action::Check,
                                            ))),
                                    );
                            }
                            if disabled {
                                actions = actions.push(text(self.tr("ApktoolOff")).size(13));
                            }
                            body = body.push(
                                actions
                                    .push(
                                        button(text(self.tr("MenuBuild")).font(MEDIUM).size(15))
                                            .padding([11, 24])
                                            .on_press_maybe(
                                                (idle && engine.is_some())
                                                    .then_some(Msg::Start(Job::Build)),
                                            ),
                                    )
                                    .wrap(),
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
                                    self.clearable(self.tr("OutputFolder"), &self.folder)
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
        let mut content = if matches!(self.page, Explore | Page::Resources) && !welcome {
            column![body.height(Fill)]
        } else {
            column![scrollable(body).height(Fill)]
        }
        .spacing(12);
        if let Some(panel) = self.build_card() {
            content = content.push(panel);
        }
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
            if idle && self.reveal.is_none() {
                status = status.push(self.diagnostic_button(&self.status));
            }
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
                    text(self.tr("SettingsHelp"))
                        .size(13)
                        .style(design::muted)
                        .width(Fill),
                ]
                .align_y(iced::Center)
                .spacing(12),
            );
        }
        if self.console_visible() {
            let output = column![
                row![
                    icon(design::TERMINAL),
                    text(self.tr("ConsoleLog")).font(MEDIUM).size(15),
                    space().width(Fill),
                    self.clearable(self.tr("Filter"), &self.console_filter)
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
                        .font(design::CODE)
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
        let sidebar = iced::widget::responsive(|size| self.sidebar(size.height))
            .width(if self.narrow_rail() {
                72.
            } else {
                self.rail_width
            })
            .height(Fill);
        let main: Element<Msg> = if self.overview.visible {
            self.overview_view()
        } else {
            content
                .padding(if self.compact {
                    8
                } else if self.page == Explore {
                    14
                } else {
                    28
                })
                .width(Fill)
                .into()
        };
        let body = if self.lang() == 8 {
            row![main, self.rail_grip(), sidebar]
        } else {
            row![sidebar, self.rail_grip(), main]
        };
        self.with_startup_dialog(self.with_menubar(body.height(Fill).into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_languages_keeps_the_selection_on_every_page() {
        let mut app = App::new();
        app.settings = Settings {
            is_device_tools_enabled: true,
            ..Default::default()
        };
        app.apk = "Example.apk".into();
        app.project = "Example".into();
        for (i, (_, name)) in i18n::LANGUAGES.iter().enumerate() {
            let _ = app.update(Msg::Locale(name));
            assert_eq!(app.lang(), i);
            for (page, title, _) in navigation::PAGES {
                app.page = page;
                assert!(!app.tr(title).is_empty());
                let _ = app.view();
            }
            assert_eq!(app.apk, "Example.apk");
            assert_eq!(app.project, "Example");
        }
    }

    #[test]
    fn layout_all_pages_in_all_languages() {
        use iced::{
            Pixels, Renderer, Size,
            advanced::{
                layout::{Limits, Node},
                widget::Tree,
            },
        };
        fn check(node: &Node) {
            let b = node.bounds();
            assert!(
                b.width >= 0.
                    && b.height >= 0.
                    && [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                "{b:?}"
            );
            for child in node.children() {
                check(child)
            }
        }
        let renderer = Renderer::new(design::UI, Pixels(16.));
        let mut app = App::new();
        app.session = None;
        app.settings.is_device_tools_enabled = true;
        for (locale, _) in i18n::LANGUAGES {
            app.settings.selected_language = locale.into();
            for (width, height, rail) in [
                (1024., 600., false),
                (1280., 800., true),
                (1600., 900., false),
            ] {
                let _ = app.update(Msg::WindowWidth(width));
                app.rail = rail;
                let size = Size::new(width, height);
                for apk in [
                    String::new(),
                    format!("{}.apk", "ДлинноеИмя文件".repeat(24)),
                ] {
                    app.apk = apk;
                    for (page, ..) in navigation::PAGES {
                        app.page = page;
                        let mut view = app.view();
                        let mut tree = Tree::new(view.as_widget());
                        let layout = view.as_widget_mut().layout(
                            &mut tree,
                            &renderer,
                            &Limits::new(Size::ZERO, size),
                        );
                        check(&layout);
                        assert!(
                            layout.size().width <= width + 1.
                                && layout.size().height <= height + 1.,
                            "{locale} {page:?} {:?}",
                            layout.size()
                        );
                    }
                }
            }
        }
    }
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
        let _ = app.update(Msg::Signing(Signing::Java));
        let _ = app.update(Msg::Signing(Signing::Custom));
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
        let _ = app.update(Msg::Signing(Signing::Shared));
        assert!(app.settings.custom_keystore.is_none());
    }

    #[test]
    fn shared_key_is_opt_in_and_exclusive() {
        let mut app = App::new();
        app.settings = Settings::default();
        assert!(!app.settings.use_uber_debug_key);
        let _ = app.update(Msg::Signing(Signing::Shared));
        assert!(app.settings.use_uber_debug_key && !app.settings.use_uber_signer);
        let _ = app.update(Msg::Signing(Signing::Java));
        assert!(app.settings.use_uber_signer && !app.settings.use_uber_debug_key);
        let _ = app.update(Msg::Signing(Signing::Local));
        assert!(!app.settings.use_uber_signer && !app.settings.use_uber_debug_key);
    }

    #[test]
    fn elapsed_is_recorded_once_even_on_cancellation() {
        let mut app = App::new();
        app.settings.selected_language = "en-US".into();
        app.console.clear();
        let (tx, log) = mpsc::channel(4);
        tx.try_send("tool output".into()).unwrap();
        let mut job = Running::new(log, None);
        job.started -= Duration::from_secs(2);
        app.running = Some(job);
        let _ = app.update(Msg::Done(Some(Job::Decode), Err("Cancelled".into())));
        app.finish_running();
        assert!(app.console.contains("tool output"));
        assert!(
            app.console
                .lines()
                .any(|line| line.starts_with("Elapsed · ") && line.ends_with(" s"))
        );
        assert_eq!(app.console.matches("Elapsed").count(), 1);
    }

    #[test]
    fn engine_labels_follow_decompiler_folder_and_signer_independently() {
        let mut app = App::new();
        app.settings = Settings::default();
        app.project.clear();
        assert_eq!(app.engine(Job::Build), None);
        assert_eq!(app.engine(Job::Decode), Some("In-App"));
        let _ = app.update(Msg::Apktool(true));
        assert_eq!(app.engine(Job::Decode), Some("Apktool"));
        assert_eq!(app.engine(Job::Patch), Some("In-App"));
        assert_eq!(app.engine(Job::Sign), Some("In-App"));
        let dir = tempfile::tempdir().unwrap();
        app.project = dir.path().display().to_string();
        std::fs::write(dir.path().join("AndroidManifest.xml"), "").unwrap();
        assert_eq!(app.engine(Job::Build), Some("In-App"));
        std::fs::write(dir.path().join("apktool.yml"), "").unwrap();
        assert_eq!(app.engine(Job::Build), Some("Apktool"));
        let _ = app.update(Msg::Apktool(false));
        assert_eq!(app.engine(Job::Build), Some("In-App + AAPT2"));
        std::fs::write(dir.path().join("resources.arsc"), []).unwrap();
        assert_eq!(app.engine(Job::Build), Some("In-App"));
        std::fs::remove_file(dir.path().join("AndroidManifest.xml")).unwrap();
        assert_eq!(app.engine(Job::Build), None);
        let _ = app.update(Msg::Signing(Signing::Java));
        assert_eq!(app.engine(Job::Sign), Some("Uber APK Signer"));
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
        app.running = Some(Running::new(log, Some(stop)));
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
