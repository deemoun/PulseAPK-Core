use super::*;
use iced::widget::column;
use pulse_core::DexMode;
use pulse_platform::project::audit::Stats;
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Record {
    name: String,
    summary: String,
    signed: bool,
    mode: String,
    unix_seconds: u64,
}
#[derive(Default)]
pub(super) struct Panel {
    pub stage: String,
    path: Option<PathBuf>,
    signed: bool,
    source: String,
    summary: String,
    error: Option<PathBuf>,
    report: String,
    page: Option<Page>,
}
#[derive(Clone, Debug)]
pub(super) enum Action {
    History,
    Clear,
    Export,
    Saved(Result<(), String>),
    Purge,
    Check,
    Checked(Result<Stats, String>),
    Folder,
    Open,
    Install,
    Compare,
    Compared(Result<String, String>),
    Location,
    Close,
}
fn msg(a: Action) -> Msg {
    Msg::BuildAction(a)
}
fn location(root: &str, error: &str) -> Option<PathBuf> {
    if root.is_empty() {
        return None;
    }
    let base = PathBuf::from(root).canonicalize().ok()?;
    for (start, _) in error.match_indices(root) {
        let text = &error[start..];
        for (i, _) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')))
            .filter(|(_, c)| matches!(c, ':' | '\n' | ' ' | '"' | '\r'))
        {
            let file = PathBuf::from(&text[..i]);
            if matches!(
                file.extension().and_then(|s| s.to_str()),
                Some("xml" | "smali" | "json" | "yml")
            ) && let Ok(full) = file.canonicalize()
                && full.starts_with(&base)
                && full.is_file()
            {
                return Some(full);
            }
        }
    }
    None
}
#[test]
fn locate_only_files_inside_build_root() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("my project");
    std::fs::create_dir(&dir).unwrap();
    let root = dir.to_str().unwrap();
    let file = dir.join("some file.xml");
    std::fs::write(&file, "").unwrap();
    std::fs::write(temp.path().join("outside.xml"), "").unwrap();
    assert_eq!(
        location(root, &format!("{root}: invalid {}:24", file.display())),
        Some(file.canonicalize().unwrap())
    );
    assert!(location(root, &format!("{root}/../outside.xml:24")).is_none());
}
impl App {
    pub(super) fn mode_selector(&self) -> Element<'static, Msg> {
        let modes = ["Fast", "Balanced", "LowMemory", "Auto"];
        let index = match self.settings.dex_mode {
            DexMode::Auto => 3,
            DexMode::Fast => 0,
            DexMode::Balanced => 1,
            DexMode::LowMemory => 2,
        };
        pick_list(modes, Some(modes[index]), |v| {
            Msg::DexMode(match v {
                "Auto" => DexMode::Auto,
                "Fast" => DexMode::Fast,
                "LowMemory" => DexMode::LowMemory,
                _ => DexMode::Balanced,
            })
        })
        .menu_style(design::dropdown)
        .padding(7)
        .into()
    }
    fn stats_line(&self, s: &Stats) -> String {
        format!(
            "{} DEX · {} {} · {} {} · {:.2} MiB",
            s.dex,
            s.classes,
            self.tr("Classes"),
            s.methods,
            self.tr("Methods"),
            s.bytes as f64 / 1048576.
        )
    }
    pub(super) fn record_build(
        &mut self,
        result: &Result<pulse_workflows::build::BuildResult, String>,
        elapsed: std::time::Duration,
    ) {
        let mut panel = Panel {
            page: Some(self.page),

            ..Default::default()
        };
        match result {
            Ok(r) => {
                let signed = r.signed.as_ref().ok().and_then(Option::as_ref);
                let path = signed.unwrap_or(&r.unsigned);
                let mut stats = r.stats.clone();
                if let Ok(meta) = path.metadata() {
                    stats.bytes = meta.len();
                }
                panel.summary = format!(
                    "✓ {} · {:.2} s",
                    self.stats_line(&stats),
                    elapsed.as_secs_f64()
                );
                if let Some(Ok(info)) = &self.overview.result
                    && !stats.package.is_empty()
                    && stats.package == info.data.package
                {
                    panel.source = self.apk.clone();
                    panel.summary.push_str(&format!(
                        " · Δ {:+.2} MiB",
                        (stats.bytes as f64 - info.data.size as f64) / 1048576.
                    ))
                }
                panel.path = Some(path.clone());
                panel.signed = signed.is_some();
            }
            Err(e) => panel.error = location(&self.project, e),
        }
        let record = Record {
            name: panel
                .path
                .as_deref()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.name.clone()),
            summary: match result {
                Ok(r) if r.signed.is_err() => {
                    format!("{} · {}", panel.summary, self.tr("SigningFailed"))
                }
                Ok(_) => panel.summary.clone(),
                Err(e) => format!(
                    "✗ {:.2} s · {}",
                    elapsed.as_secs_f64(),
                    self.tr_error(e).chars().take(256).collect::<String>()
                ),
            },
            signed: panel.signed,
            mode: if self.page == Tool(Job::Build) && self.engine(Job::Build) == Some("Apktool") {
                "Apktool".into()
            } else {
                format!("{:?}", self.settings.dex_mode)
            },
            unix_seconds: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        self.build_history.insert(0, record);
        self.build_history.truncate(12);
        self.build_panel = panel;
    }
    pub(super) fn build_action(&mut self, action: Action) -> Task<Msg> {
        use Action::*;
        match action {
            Saved(result) => {
                if let Err(e) = result {
                    self.status = e
                }
            }
            Checked(result) => {
                self.finish_running();
                self.build_panel.page = Some(self.page);
                match result {
                    Ok(s) => self.status = format!("✓ {}", self.stats_line(&s)),
                    Err(e) => {
                        self.build_panel.error = location(&self.project, &e);
                        self.status = e
                    }
                }
            }
            Compared(result) => {
                self.finish_running();
                match result {
                    Ok(lines) => self.build_panel.report = lines,
                    Err(e) => self.status = e,
                }
            }
            _ if self.running.is_some() => (),
            History => self.history_open = !self.history_open,
            Clear => {
                self.build_history.clear();
                self.history_open = false;
            }
            Purge => pulse_platform::project::audit::clear_cache(),
            Export => {
                let records = self.build_history.clone();
                let report = self.build_panel.report.clone();
                return Task::perform(
                    async move {
                        let Some(dest) = rfd::AsyncFileDialog::new()
                            .set_file_name("pulseapk-builds.json")
                            .save_file()
                            .await
                        else {
                            return Ok(());
                        };
                        let data = serde_json::to_vec_pretty(
                            &serde_json::json!({"builds":records,"dex_diff":report}),
                        )
                        .map_err(|e| e.to_string())?;
                        tokio::fs::write(dest.path(), data)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    |result| msg(Saved(result)),
                );
            }
            Check => {
                let (tx, log) = mpsc::channel(128);
                let (stop, mut cancel) = oneshot::channel();
                self.running = Some(Running::new(log, Some(stop)));
                self.build_panel = Default::default();
                self.status = self.tr("ValidateBuild").into();
                let root = PathBuf::from(&self.project);
                let mode = self.settings.dex_mode;
                return Task::perform(
                    async move {
                        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
                        let file = temp.path().join("validate.apk");
                        pulse_platform::project::run_with_mode(
                            root,
                            file.clone(),
                            None,
                            mode,
                            &tx,
                            &mut cancel,
                        )
                        .await?;
                        tokio::task::spawn_blocking(move || {
                            let _guard = temp;
                            pulse_platform::project::audit::verify(&file, false)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    |r| msg(Checked(r)),
                );
            }
            Close => self.build_panel = Default::default(),
            Location => {
                if let Some(file) = &self.build_panel.error
                    && let Err(e) = pulse_platform::show_source(file)
                {
                    self.status = e.to_string()
                }
            }
            Folder => {
                if let Some(dir) = self.build_panel.path.as_deref().and_then(|p| p.parent())
                    && let Err(e) = pulse_platform::show_folder(dir)
                {
                    self.status = e.to_string();
                }
            }
            Open => {
                if let Some(file) = &self.build_panel.path {
                    return self.select_apk(file.display().to_string());
                }
            }
            Install => {
                if let Some(path) = self.build_panel.path.clone()
                    && self.build_panel.signed
                    && self.settings.is_device_tools_enabled
                    && self.devices.contains(&self.serial)
                {
                    let task = self.navigate(Tool(Job::Devices));
                    self.device.pending = Some(pulse_platform::device::Request {
                        apk: path,
                        serial: self.serial.clone(),
                        action: pulse_platform::device::Action::Install,
                        package: String::new(),
                        activity: String::new(),
                    });
                    return task;
                }
            }
            Compare => {
                if let Some(path) = self.build_panel.path.clone() {
                    let before = PathBuf::from(&self.build_panel.source);
                    let (tx, log) = mpsc::channel(32);
                    let (stop, mut cancel) = oneshot::channel();
                    self.running = Some(Running::new(log, Some(stop)));
                    self.build_panel.stage = "DEX Diff".into();
                    return Task::perform(
                        async move {
                            let token = pulse_dex::CancellationToken::default();
                            let monitor = token.clone();
                            let work = tokio::task::spawn_blocking(move || {
                                use std::fmt::Write;
                                let mut job = pulse_dex::Job::new(token, |_| {});
                                let changes = job.diff(before, path).map_err(|e| e.to_string())?;
                                let mut lines = format!("DEX Diff · Δ {}\n", changes.len());
                                for c in changes {
                                    writeln!(lines, "{:?}  {}", c.change, c.class).unwrap();
                                    for (name, kind) in c.methods {
                                        writeln!(lines, "    {kind:?}  {name}").unwrap();
                                    }
                                    if lines.len() > 512 * 1024 {
                                        lines.push('…');
                                        break;
                                    }
                                }
                                Ok(lines)
                            });
                            let _tx = tx;
                            tokio::select! {_= &mut cancel=>{monitor.cancel();Err("Cancelled".into())},r=work=>r.map_err(|e|e.to_string())?}
                        },
                        |r| msg(Compared(r)),
                    );
                }
            }
        }
        Task::none()
    }
    pub(super) fn build_tools(&self) -> Element<'_, Msg> {
        use Action::*;
        let bytes = pulse_platform::project::audit::cache_bytes();
        let active = self.running.is_none();
        let mut body = column![
            row![
                button(
                    text(format!(
                        "{} · {}",
                        self.tr("AssetHistory"),
                        self.build_history.len()
                    ))
                    .size(13)
                )
                .style(design::secondary)
                .on_press_maybe((active && !self.build_history.is_empty()).then_some(msg(History))),
                button(
                    text(format!(
                        "{} · {:.1} MiB",
                        self.tr("ClearDexCache"),
                        bytes as f64 / 1048576.
                    ))
                    .size(13)
                )
                .style(design::secondary)
                .on_press_maybe((active && bytes > 0).then_some(msg(Purge)))
            ]
            .spacing(6)
            .wrap()
        ]
        .spacing(6);
        if self.history_open && !self.build_history.is_empty() {
            let rows = iced::widget::column(self.build_history.iter().map(|r| {
                let sign = if r.signed { "✓" } else { "–" };
                text(format!(
                    "{} · {} · {} {sign}\n{}",
                    r.name,
                    r.mode,
                    self.tr("SignApk"),
                    r.summary
                ))
                .size(13)
                .into()
            }))
            .spacing(8);
            body = body.push(
                container(
                    column![
                        scrollable(rows).height(125),
                        row![
                            button(self.tr("BuildReport"))
                                .on_press_maybe(active.then_some(msg(Export))),
                            button(self.tr("ClearRecent"))
                                .style(design::secondary)
                                .on_press_maybe(active.then_some(msg(Clear)))
                        ]
                        .spacing(6)
                        .wrap()
                    ]
                    .spacing(8),
                )
                .style(design::panel)
                .padding(10)
                .width(Fill),
            )
        }
        body.into()
    }
    pub(super) fn build_card(&self) -> Option<Element<'_, Msg>> {
        use Action::*;
        let p = &self.build_panel;
        if let Some(job) = &self.running {
            return (!p.stage.is_empty()).then(|| {
                text(format!(
                    "{} · {:.1} s",
                    p.stage,
                    job.started.elapsed().as_secs_f32()
                ))
                .size(13)
                .into()
            });
        }
        if p.page != Some(self.page) {
            return None;
        }
        if let Some(file) = &p.error {
            return Some(
                button(text(format!("↗ {}", file.display())))
                    .on_press(msg(Location))
                    .into(),
            );
        }
        p.path.as_ref()?;
        let actions = row![
            button(self.tr("FolderResult"))
                .style(design::secondary)
                .on_press(msg(Folder)),
            button(self.tr("OpenResult")).on_press(msg(Open)),
            button("DEX Diff")
                .style(design::secondary)
                .on_press_maybe((!p.source.is_empty()).then_some(msg(Compare))),
            button(text(if self.serial.is_empty() {
                self.tr("InstallApp").to_owned()
            } else {
                format!("{} · {}", self.tr("InstallApp"), self.serial)
            }))
            .style(design::secondary)
            .on_press_maybe(
                (p.signed
                    && self.settings.is_device_tools_enabled
                    && self.devices.contains(&self.serial))
                .then_some(msg(Install))
            ),
            button("×").style(design::secondary).on_press(msg(Close))
        ]
        .spacing(6)
        .wrap();
        let mut card = column![
            text(&p.summary).size(13).style(iced::widget::text::success),
            actions
        ]
        .spacing(6);
        if !p.report.is_empty() {
            card = card.push(
                container(scrollable(text(&p.report).font(Font::MONOSPACE).size(13)))
                    .max_height(160),
            )
        }
        Some(
            container(card)
                .padding(8)
                .width(Fill)
                .style(design::panel)
                .into(),
        )
    }
}

#[test]
fn history_is_bounded_and_keeps_failure_diagnostics() {
    let mut app = App::new();
    app.session = None;
    app.page = Tool(Job::Build);
    for i in 0..14 {
        app.name = format!("test{i}.apk");
        app.record_build(
            &Err("Cancelled".into()),
            std::time::Duration::from_millis(500),
        );
    }
    assert_eq!(app.build_history.len(), 12);
    assert_eq!(app.build_history[0].name, "test13.apk");
    assert!(app.build_history[0].summary.contains("0.50"));
    let _ = app.build_action(Action::Clear);
    assert!(app.build_history.is_empty());
}
