use super::*;
use iced::widget::{column, image::Handle, row};
use pulse_platform::project::overview::{self, Overview};
#[derive(Default)]
pub(super) struct State {
    pub visible: bool,
    pub loading: bool,
    pub(super) checking: bool,
    pub(super) sdk_result: Option<bool>,
    pub result: Option<Result<Arc<Info>, String>>,
    pub generation: u64,
}
#[derive(Debug)]
pub(super) struct Info {
    pub data: Overview,
    pub dart: Option<String>,
    sdk: Option<PathBuf>,
    pub icon: Option<Handle>,
}
pub(super) fn dart_sdk(path: &std::path::Path, data: &Overview) -> Option<String> {
    let f = data.flutter.as_ref()?;
    if f.engine_bytes == 0 || f.engine_bytes.saturating_add(f.app_bytes) > 128 << 20 {
        return None;
    }
    let mut apk = pulse_inspect::PulseInspect::builder()
        .memory_limit_mb(192)
        .open(path)
        .ok()?;
    apk.flutter(false)
        .ok()?
        .versions
        .into_iter()
        .find(|v| v.component == "Dart SDK")
        .map(|v| v.version)
}
fn decode(bytes: Vec<u8>) -> Option<Handle> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 << 20);
    let mut reader = reader;
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(128, 128).to_rgba8();
    Some(Handle::from_rgba(img.width(), img.height(), img.into_raw()))
}
// Only run the installed SDK on explicit request. Verify a private copy
// bound to both the displayed APK digest and the extracted leaf fingerprint.
async fn sdk_check(apk: PathBuf, sha: String, leaf: String, java: String, jar: PathBuf) -> bool {
    let prepared = tokio::task::spawn_blocking(move || -> Option<_> {
        let dir = tempfile::tempdir().ok()?;
        let copy = dir.path().join("input.apk");
        std::fs::copy(apk, &copy).ok()?;
        (pulse_platform::project::repack::fingerprint(&copy).ok()? == sha).then_some((dir, copy))
    })
    .await;
    let Ok(Some((_dir, copy))) = prepared else {
        return false;
    };
    let mut command = tokio::process::Command::new(if java.is_empty() { "java" } else { &java });
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
        .kill_on_drop(true)
        .arg("-jar")
        .arg(jar)
        .args(["verify", "--print-certs"])
        .arg(copy);
    let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(60), command.output()).await else {
        return false;
    };
    out.status.success() && matches_sdk_leaf(&String::from_utf8_lossy(&out.stdout), &leaf)
}
fn matches_sdk_leaf(output: &str, leaf: &str) -> bool {
    let Some(expected) = leaf.strip_prefix("SHA-256  ") else {
        return false;
    };
    if expected.len() != 64 || !expected.bytes().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    // Android Build Tools 37 prints the scheme instead of the signer index.
    output
        .lines()
        .find_map(|line| {
            let (who, digest) = line.split_once(" certificate SHA-256 digest: ")?;
            matches!(
                who,
                "Signer #1" | "V2 Signer:" | "V3 Signer:" | "V3.0 Signer:" | "V3.1 Signer:"
            )
            .then_some(digest)
        })
        .is_some_and(|v| expected.eq_ignore_ascii_case(v.trim()))
}
impl App {
    pub(super) fn check_sdk(&mut self) -> Task<Msg> {
        let state = &mut self.overview;
        if state.checking {
            return Task::none();
        }
        let Some(Ok(info)) = &state.result else {
            return Task::none();
        };
        let (Some(jar), Some(leaf)) = (&info.sdk, &info.data.unverified_fingerprint) else {
            return Task::none();
        };
        let id = state.generation;
        state.checking = true;
        Task::perform(
            sdk_check(
                self.apk.clone().into(),
                info.data.sha.clone(),
                leaf.clone(),
                self.settings.java_path.clone(),
                jar.clone(),
            ),
            move |ok| Msg::SdkResult(id, ok),
        )
    }
    pub(super) fn finish_sdk(&mut self, id: u64, verified: bool) {
        if self.overview.generation == id && self.overview.checking {
            self.overview.checking = false;
            self.overview.sdk_result = Some(verified)
        }
    }

    pub(super) fn overview_task(&mut self) -> Task<Msg> {
        self.overview.visible = !self.overview.visible;
        if !self.overview.visible || self.overview.result.as_ref().is_some_and(Result::is_ok) {
            return Task::none();
        }
        self.load_overview()
    }
    pub(super) fn load_overview(&mut self) -> Task<Msg> {
        if self.apk.is_empty() || self.overview.loading {
            return Task::none();
        }
        self.overview.loading = true;
        self.overview.result = None;
        let id = self.overview.generation;
        let path = PathBuf::from(&self.apk);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let mut data = overview::read(&path).map_err(|err| err.to_string())?;
                    let icon = data.icon.take().and_then(decode);
                    let dart = dart_sdk(&path, &data);
                    let sdk = data
                        .unverified_fingerprint
                        .as_ref()
                        .and_then(|_| pulse_platform::profile::sdk_signer());
                    Ok(Arc::new(Info {
                        data,
                        icon,
                        dart,
                        sdk,
                    }))
                })
                .await
                .map_err(|err| err.to_string())?
            },
            move |result| Msg::OverviewReady(id, result),
        )
    }
    pub(super) fn overview_button(&self, tight: bool) -> Element<'_, Msg> {
        let mut label = iced::widget::row![].spacing(10).align_y(iced::Center);
        if let Some(Ok(info)) = &self.overview.result {
            if let Some(h) = &info.icon {
                label = label.push(iced::widget::image(h.clone()).width(32).height(32));
            } else {
                label = label.push(icon(design::SUMMARY))
            }
            label = label.push(
                column![
                    text(explorer::short(&info.data.label, 24))
                        .font(MEDIUM)
                        .size(14),
                    text(self.tr("OverviewApk")).size(12).style(design::muted)
                ]
                .width(Fill),
            )
        } else {
            label = label
                .push(icon(design::SUMMARY))
                .push(text(self.tr("OverviewApk")).size(14).width(Fill))
        }
        button(label.push(icon("M9 6l6 6-6 6").width(15)))
            .style(design::secondary)
            .padding(if tight { 5 } else { 9 })
            .width(Fill)
            .on_press(Msg::Overview)
            .into()
    }
    pub(super) fn overview_view(&self) -> Element<'_, Msg> {
        let mut body = column![
            row![
                icon(design::SUMMARY).width(28).height(28),
                text(self.tr("OverviewApk")).size(26).font(BOLD).width(Fill),
                button(self.tr("BackCode")).on_press(Msg::Overview)
            ]
            .align_y(iced::Center)
            .spacing(10),
            text(&self.apk).size(13).style(design::muted)
        ]
        .spacing(16);
        match &self.overview.result {
            None => {
                body = body
                    .push(text(self.tr("Reading")))
                    .push(crate::explorer::skeleton())
            }
            Some(Err(err)) => body = body.push(text(err)).push(self.diagnostic_button(err)),
            Some(Ok(info)) => {
                let d = &info.data;
                let logo: Element<'_, Msg> = match &info.icon {
                    Some(handle) => iced::widget::image(handle.clone())
                        .height(72)
                        .width(72)
                        .into(),
                    None => icon(design::SUMMARY).width(56).height(56).into(),
                };
                body = body.push(
                    container(
                        row![
                            logo,
                            column![
                                text(&d.label).font(BOLD).size(23),
                                text(&d.package).size(15),
                                text(&d.version).style(design::muted).size(14)
                            ]
                            .spacing(4)
                        ]
                        .align_y(iced::Center)
                        .spacing(18),
                    )
                    .width(Fill)
                    .style(design::panel)
                    .padding(18),
                );
                let stat = |title: &'static str, value: String| {
                    container(
                        column![
                            text(title).size(13).style(design::muted),
                            text(value).size(19).font(BOLD)
                        ]
                        .spacing(6),
                    )
                    .padding(14)
                    .style(design::panel)
                    .width(Fill)
                };
                if let Some(f) = &d.flutter {
                    let mut title = String::from("Flutter");
                    if let Some(v) = &info.dart {
                        title.push_str(&format!("  ·  Dart SDK {v}"))
                    }
                    if f.kernel {
                        title.push_str("  ·  Dart Kernel")
                    }
                    let mut parts = vec![format!("{}  {}", self.tr("FlutterAssets"), f.assets)];
                    for (name, bytes) in [
                        ("libapp.so", f.app_bytes),
                        ("libflutter.so", f.engine_bytes),
                    ] {
                        if bytes > 0 {
                            parts.push(format!("{name}  {:.2} MiB", bytes as f64 / 1048576.))
                        }
                    }
                    body = body.push(
                        container(
                            column![
                                text(title).font(BOLD).size(19),
                                text(parts.join("   ·   ")).size(14),
                                text(self.tr("FlutterDex")).style(design::muted).size(13),
                                button(self.tr("FlutterDashboard")).on_press(Msg::FlutterResources)
                            ]
                            .spacing(7),
                        )
                        .width(Fill)
                        .style(design::panel)
                        .padding(14),
                    );
                }
                body = body.push(
                    row![
                        stat("APK", format!("{:.2} MiB", d.size as f64 / 1048576.)),
                        stat("DEX", d.dex.to_string()),
                        stat(self.tr("CodeClass"), d.classes.to_string()),
                        stat(self.tr("CodeMethod"), d.methods.to_string())
                    ]
                    .spacing(8),
                );
                let unverified = d.unverified_fingerprint.as_ref().map(|v| {
                    format!(
                        "{}\n{v}",
                        self.tr(if self.overview.sdk_result == Some(true) {
                            "VerifiedSdk"
                        } else {
                            "UnverifiedCert"
                        })
                    )
                });
                let mut details = column![].spacing(12);
                for (label, value) in [
                    ("Min SDK", d.min.as_str()),
                    ("Target SDK", &d.target),
                    ("ABI", if d.abis.is_empty() { "—" } else { &d.abis }),
                    ("SHA-256", &d.sha),
                    (
                        self.tr("ApkCert"),
                        d.certificate
                            .as_deref()
                            .or(unverified.as_deref())
                            .unwrap_or(self.tr("NoApkCert")),
                    ),
                ] {
                    details = details.push(
                        row![
                            text(label).width(140).font(MEDIUM),
                            text(value.to_owned())
                                .width(Fill)
                                .size(14)
                                .wrapping(iced::widget::text::Wrapping::Glyph),
                            design::tool(
                                design::DUP,
                                self.tr("Copy"),
                                Some(Msg::CopyInfo(value.to_owned()))
                            )
                        ]
                        .align_y(iced::Center)
                        .spacing(8),
                    );
                }
                if info.sdk.is_some() && self.overview.sdk_result != Some(true) {
                    details = details.push(
                        button(self.tr(if self.overview.checking {
                            "Reading"
                        } else {
                            "VerifySdk"
                        }))
                        .style(design::secondary)
                        .on_press_maybe((!self.overview.checking).then_some(Msg::CheckSdk)),
                    );
                    if self.overview.sdk_result == Some(false) {
                        details = details.push(text(self.tr("SdkFailed")).size(13))
                    }
                }
                body = body.push(
                    container(details)
                        .width(Fill)
                        .padding(16)
                        .style(design::panel),
                );
            }
        }
        container(scrollable(body).height(Fill))
            .padding(20)
            .width(Fill)
            .height(Fill)
            .into()
    }
    pub(super) fn small_rail(&self, height: f32) -> Element<'_, Msg> {
        let idle = self.running.is_none();
        let mut items = column![
            design::tool(design::RAIL, self.tr("ToggleRail"), Some(Msg::Rail)),
            design::tool(
                design::OPEN_FILE,
                self.command_hint("OpenApk"),
                idle.then_some(Msg::Browse(Field::Apk))
            ),
            design::tool(
                design::SUMMARY,
                self.tr("OverviewApk"),
                (!self.apk.is_empty()).then_some(Msg::Overview)
            )
        ]
        .align_x(iced::Center)
        .spacing(if height < 705. { 4 } else { 10 });
        if self.page == Explore && !self.apk.is_empty() && !self.overview.visible {
            use explorer::archive::Action;
            items = items
                .push(design::tool(
                    design::BUILD,
                    self.tr("ArchiveFiles"),
                    Some(Msg::Archive(Action::Show)),
                ))
                .push(design::tool(
                    design::DECODE,
                    self.tr("ExploreSmali"),
                    Some(Msg::Archive(Action::Code)),
                ));
        }
        let mut pages = navigation::PAGES
            .into_iter()
            .enumerate()
            .collect::<Vec<_>>();
        pages[2..].rotate_right(1);
        for (i, (page, key, glyph)) in pages {
            if page == Tool(Job::Devices) && !self.settings.is_device_tools_enabled {
                continue;
            }
            let active = page == self.page && !self.overview.visible;
            items = items.push(iced::widget::tooltip(
                button(
                    icon(glyph).style(move |t: &Theme, _| iced::widget::svg::Style {
                        color: Some(if active {
                            t.palette().primary
                        } else {
                            t.palette().text
                        }),
                    }),
                )
                .style(move |t, status| design::nav(t, status, active))
                .padding(if height < 705. { 6 } else { 10 })
                .on_press_maybe(idle.then_some(Msg::Page(page))),
                container(
                    text(format!(
                        "{}   {}",
                        self.tr(key),
                        self.keys.chord(&((i + 1) % 10).to_string())
                    ))
                    .size(14),
                )
                .padding(7)
                .style(design::panel),
                iced::widget::tooltip::Position::FollowCursor,
            ));
        }
        container(scrollable(items).spacing(4))
            .padding(9)
            .width(Fill)
            .height(Fill)
            .style(design::rail)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_leaf_matches_known_formats_only() {
        let digest = "ab".repeat(32);
        let leaf = format!("SHA-256  {digest}");
        for prefix in ["Signer #1", "V2 Signer:", "V3.0 Signer:"] {
            assert!(matches_sdk_leaf(
                &format!("{prefix} certificate SHA-256 digest: {digest}"),
                &leaf
            ));
        }
        assert!(!matches_sdk_leaf(
            &format!("WARNING: certificate SHA-256 digest: {digest}"),
            &leaf
        ));
        assert!(!matches_sdk_leaf(
            &format!("Signer #1 certificate SHA-256 digest: {digest}"),
            &format!("SHA-256  {}", "cd".repeat(32))
        ));
    }
    #[test]
    fn stale_overview_does_not_replace_selection() {
        let mut app = App::new();
        let id = app.overview.generation;
        let _ = app.select_apk("different.apk".into());
        let _ = app.update(Msg::OverviewReady(id, Err("stale".into())));
        assert!(app.overview.result.is_none());
        assert!(app.overview.loading);
    }
    #[tokio::test]
    #[ignore = "requires LocalSend 1.17.0 ARM64, Android SDK and Java"]
    async fn sdk_localsend() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let data = overview::read(&path).unwrap();
        let jar = pulse_platform::profile::sdk_signer().unwrap();
        let fp = data
            .unverified_fingerprint
            .or_else(|| {
                data.certificate?
                    .lines()
                    .find(|s| s.starts_with("SHA-256  "))
                    .map(str::to_string)
            })
            .unwrap();
        assert!(
            sdk_check(
                path.clone(),
                data.sha.clone(),
                fp.clone(),
                String::new(),
                jar.clone()
            )
            .await
        );
        assert!(!sdk_check(path, String::new(), fp, String::new(), jar).await)
    }
    #[tokio::test]
    #[ignore = "requires PULSE_TEST_APK"]
    async fn overview_desktop() {
        use iced::futures::StreamExt;
        let mut app = App::new();
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let task = app.update(Msg::Dropped(path));
        let mut events = iced_runtime::task::into_stream(task).unwrap();
        while let Some(event) = events.next().await {
            if let iced_runtime::Action::Output(m) = event {
                let _ = app.update(m);
            }
        }
        let result = app.overview.result.as_ref().unwrap().as_ref().unwrap();
        assert!(result.data.classes > 0);
        if let Some(root) = std::env::var_os("PULSE_UI_PREVIEW") {
            use iced::{Pixels, Renderer, Size};
            use iced_runtime::{
                UserInterface,
                core::{
                    mouse::Cursor,
                    renderer::{Headless, Style},
                },
            };
            let mut renderer = Renderer::new(design::UI, Pixels(16.));
            let mut ui = UserInterface::build(
                app.overview_view(),
                Size::new(940., 790.),
                Default::default(),
                &mut renderer,
            );
            let theme = design::theme(false);
            ui.draw(
                &mut renderer,
                &theme,
                &Style {
                    text_color: theme.palette().text,
                },
                Cursor::Unavailable,
            );
            let pixels = renderer.screenshot(Size::new(940, 790), 1., theme.palette().background);
            ::image::save_buffer(
                PathBuf::from(root).join("overview.png"),
                &pixels,
                940,
                790,
                ::image::ColorType::Rgba8,
            )
            .unwrap();
        }
        eprintln!(
            "{} · icon={} certificate={}",
            result.data.label,
            result.icon.is_some(),
            result.data.certificate.is_some()
        );
        assert!(result.data.dex > 0);
        app.overview.visible = true;
        for (_, language) in i18n::LANGUAGES {
            let _ = app.update(Msg::Locale(language));
            let _ = app.view();
            let _ = app.update(Msg::Rail);
            let _ = app.view();
        }
    }
    #[test]
    fn sidebar_fits_with_loaded_apk_and_device_tools() {
        use iced::advanced::{layout::Limits, widget::Tree};
        let renderer = iced::Renderer::new(design::UI, 16.into());
        let mut app = App::new();
        app.settings.is_device_tools_enabled = true;
        app.page = Explore;
        app.apk = format!("{}.apk", "W".repeat(36));
        app.overview.result = Some(Ok(Arc::new(Info {
            icon: Some(Handle::from_rgba(1, 1, vec![0; 4])),
            dart: None,
            sdk: None,
            data: Overview {
                flutter: None,
                label: "W".repeat(24),
                package: String::new(),
                version: String::new(),
                min: String::new(),
                target: String::new(),
                size: 0,
                dex: 1,
                classes: 1,
                methods: 1,
                abis: String::new(),
                sha: String::new(),
                certificate: None,
                unverified_fingerprint: None,
                icon: None,
            },
        })));
        let mut errors = vec![];
        for (lang, _) in i18n::LANGUAGES {
            app.settings.selected_language = lang.into();
            for narrow in [false, true] {
                app.rail = narrow;
                for height in [540., 590., 600., 684., 730., 750., 764., 830.] {
                    let mut view = app.sidebar(height);
                    let mut tree = Tree::new(view.as_widget());
                    let node = view.as_widget_mut().layout(
                        &mut tree,
                        &renderer,
                        &Limits::new(
                            iced::Size::ZERO,
                            iced::Size::new(if narrow { 72. } else { 306. }, height),
                        ),
                    );
                    let parent = &node.children()[0];
                    let viewport = if narrow {
                        parent
                    } else {
                        &parent.children()[0]
                    };
                    let content = &viewport.children()[0];
                    if content.size().height > viewport.size().height {
                        errors.push((
                            lang,
                            narrow,
                            height,
                            content.size().height,
                            viewport.size().height,
                        ))
                    }
                }
            }
        }
        assert!(errors.is_empty(), "{errors:?}");
    }
}
