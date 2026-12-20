//! One shared APK, with a separate import dialog for archives and libraries.
mod jobs;
use jobs::{Op, Outcome};
use std::collections::BTreeSet;
mod archive;
mod catalog;
mod operations;
#[cfg(test)]
mod tests;
use super::*;
use iced::widget::{column, opaque, stack};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) const EXTENSIONS: &[&str] = &[
    "apk", "apkx", "xapk", "apks", "apkm", "aab", "aar", "jar", "obb", "dex",
];
pub(super) fn format_badge(ext: &str) -> Element<'static, Msg> {
    let color = match ext {
        "APK" => iced::Color::from_rgb8(41, 189, 147),
        "AAB" | "APKS" => iced::Color::from_rgb8(103, 159, 248),
        "DEX" | "JAR" | "AAR" => iced::Color::from_rgb8(240, 167, 62),
        _ => iced::Color::from_rgb8(169, 126, 246),
    };
    container(text(ext.to_owned()).size(12).font(BOLD))
        .padding([3, 7])
        .style(move |_| container::Style {
            background: Some(color.into()),
            text_color: Some(iced::Color::BLACK),
            border: iced::border::rounded(5),
            ..Default::default()
        })
        .into()
}
pub(super) fn bundle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| EXTENSIONS[1..].iter().any(|s| ext.eq_ignore_ascii_case(s)))
}
type Token = Arc<AtomicBool>;
type Parts = Arc<Vec<archive::Entry>>;
#[derive(Clone, Debug)]
pub(super) enum Event {
    List(Token, Result<Parts, &'static str>),
    Filter(String),
    Page(usize),
    Toggle(usize, bool),
    Run(Op),
    Finish(Token, Result<Outcome, &'static str>),
    Back,
    Confirm,
    Choose(usize),
    Done(Token, Result<Option<PathBuf>, &'static str>),
    Cancel,
}
pub(super) struct State {
    path: PathBuf,
    token: Token,
    parts: Option<Parts>,
    error: Option<&'static str>,
    filter: String,
    page: usize,
    selected: BTreeSet<usize>,
    preview: Option<(usize, bool, String)>,
    notice: Option<String>,
    confirm: Option<String>,
    origin: Option<(Arc<tempfile::TempDir>, PathBuf, Parts, String, usize)>,
    phase: Option<Op>,
    installing: bool,
    writing: bool,
}
impl Drop for State {
    fn drop(&mut self) {
        self.token.store(true, Ordering::Relaxed);
    }
}
impl App {
    pub(super) fn open_bundle(&mut self, path: PathBuf) -> Task<Msg> {
        if self.import.is_some() || self.running.is_some() {
            return Task::none();
        }
        let token = Arc::new(AtomicBool::new(false));
        self.import = Some(State {
            path: path.clone(),
            token: token.clone(),
            parts: None,
            error: None,
            filter: String::new(),
            page: 0,
            selected: BTreeSet::new(),
            preview: None,
            notice: None,
            confirm: None,
            origin: None,
            phase: None,
            installing: false,
            writing: false,
        });
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || archive::scan(&path).map(Arc::new))
                    .await
                    .unwrap_or(Err("BundleInvalid"))
            },
            move |r| Msg::Import(Event::List(token.clone(), r)),
        )
    }

    pub(super) fn import_event(&mut self, event: Event) -> Task<Msg> {
        let Some(state) = self.import.as_mut() else {
            return Task::none();
        };
        match event {
            Event::Cancel if !state.installing => self.import = None,
            Event::Filter(q) => {
                state.filter = q;
                state.page = 0;
            }
            Event::Page(n) => state.page = n,
            Event::Toggle(n, yes) => {
                state.error = None;
                state.notice = None;
                if yes {
                    state.selected.insert(n);
                } else {
                    state.selected.remove(&n);
                }
            }
            Event::Back => {
                if state.preview.is_none()
                    && let Some((_temp, path, parts, q, page)) = state.origin.take()
                {
                    state.path = path;
                    state.parts = Some(parts);
                    state.filter = q;
                    state.page = page;
                }
                state.confirm = None;
                state.preview = None;
                state.error = None;
                state.notice = None;
            }
            Event::Confirm => {
                if self.settings.is_device_tools_enabled && self.devices.contains(&self.serial) {
                    state.error = None;
                    state.confirm = Some(self.serial.clone())
                } else {
                    state.error = Some("NoDevice")
                }
            }
            Event::Run(op) if !state.writing => {
                let Some(parts) = state.parts.clone() else {
                    return Task::none();
                };
                if matches!(op, Op::Install | Op::Auto)
                    && (!self.settings.is_device_tools_enabled
                        || !self.devices.contains(&self.serial))
                {
                    state.error = Some("NoDevice");
                    state.confirm = None;
                    return Task::none();
                }
                if matches!(op, Op::Install) && state.confirm.take().as_ref() != Some(&self.serial)
                {
                    return Task::none();
                }
                state.phase = Some(op);
                state.installing = matches!(op, Op::Install);
                state.writing = true;
                state.error = None;
                state.notice = None;
                let token = state.token.clone();
                let work = jobs::Work {
                    file: state.path.clone(),
                    parts,
                    selected: state.selected.clone(),
                    serial: self.serial.clone(),
                    settings: self.settings.clone(),
                    stop: token.clone(),
                };
                return Task::perform(work.run(op), move |r| {
                    Msg::Import(Event::Finish(token.clone(), r))
                });
            }
            Event::Finish(token, result) if Arc::ptr_eq(&token, &state.token) => {
                state.phase = None;
                state.installing = false;
                state.writing = false;
                match result {
                    Ok(Outcome::Nested(tmp, path, parts)) => {
                        if let Some(prev) = state.parts.replace(parts) {
                            state.origin = Some((
                                tmp,
                                std::mem::replace(&mut state.path, path),
                                prev,
                                std::mem::take(&mut state.filter),
                                std::mem::take(&mut state.page),
                            ));
                        }
                    }
                    Ok(Outcome::Open(path)) => {
                        self.import = None;
                        return self.select_apk(path.display().to_string());
                    }
                    Ok(Outcome::Preview(n, java, text)) => state.preview = Some((n, java, text)),
                    Ok(Outcome::Saved(path)) => {
                        state.notice = Some(path.display().to_string());
                        self.reveal = path.parent().map(Path::to_owned);
                    }
                    Ok(Outcome::Selection(selected, msg)) => {
                        state.selected = selected;
                        state.notice = Some(msg);
                    }
                    Ok(Outcome::Summary(msg)) => state.notice = Some(msg),
                    Ok(Outcome::Installed) => state.notice = Some(format!("✓ {}", self.serial)),
                    Ok(Outcome::Skip) => (),
                    Err(key) => state.error = Some(key),
                }
            }
            Event::List(token, result) if Arc::ptr_eq(&token, &state.token) => match result {
                Ok(parts) => {
                    let path = state.path.display().to_string();
                    self.recent_apks.retain(|s| s != &path);
                    self.recent_apks.insert(0, path);
                    self.recent_apks.truncate(10);
                    state.parts = Some(parts)
                }
                Err(e) => state.error = Some(e),
            },
            Event::Choose(i) if !state.writing => {
                let Some(entry) = state.parts.as_ref().and_then(|v| v.get(i)).cloned() else {
                    return Task::none();
                };
                state.writing = true;
                state.error = None;
                let path = state.path.clone();
                let token = state.token.clone();
                let stop = token.clone();
                let title = self.tr("OutputFolder");
                return Task::perform(
                    async move {
                        let Some(folder) = rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .pick_folder()
                            .await
                        else {
                            return Ok(None);
                        };
                        tokio::task::spawn_blocking(move || {
                            archive::extract(&path, &entry, folder.path(), &stop).map(Some)
                        })
                        .await
                        .unwrap_or(Err("BundleInvalid"))
                    },
                    move |r| Msg::Import(Event::Done(token.clone(), r)),
                );
            }
            Event::Done(token, result) if Arc::ptr_eq(&token, &state.token) => {
                state.writing = false;
                match result {
                    Ok(Some(path)) => {
                        self.import = None;
                        return self.select_apk(path.display().to_string());
                    }
                    Ok(None) => (),
                    Err(e) => state.error = Some(e),
                }
            }
            _ => (),
        }
        Task::none()
    }

    pub(super) fn import_overlay<'a>(
        &'a self,
        state: &'a State,
        base: Element<'a, Msg>,
    ) -> Element<'a, Msg> {
        let name = state.path.file_name().unwrap_or_default().to_string_lossy();
        let format = state
            .path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_uppercase();
        let mut content = column![
            row![
                format_badge(&format),
                text(explorer::short(&name, 46)).size(19).font(BOLD)
            ]
            .spacing(8)
            .align_y(iced::Center)
        ]
        .spacing(12);
        if let Some(key) = state.error {
            content = content.push(text(self.tr(key)).style(iced::widget::text::danger));
        }
        if let Some(msg) = &state.notice {
            content = content.push(
                container(scrollable(text(msg.as_str()).size(13).style(
                    if msg.starts_with('✓') {
                        iced::widget::text::success
                    } else {
                        iced::widget::text::default
                    },
                )))
                .max_height(112)
                .padding(6)
                .style(design::panel),
            );
        }
        if state.writing || state.parts.is_none() && state.error.is_none() {
            let phase = match state.phase {
                Some(Op::Install) => "InstallApp",
                Some(Op::Auto) => "DeviceMatch",
                Some(Op::Merge) => "SplitMerge",
                Some(Op::Signed) => "MergeSigned",
                Some(Op::Universal) => "ExportUniversal",
                Some(Op::Repack) => "RepackArchive",
                Some(Op::Overview) => "OverviewApk",
                _ => "Reading",
            };
            content = content.push(
                container(text(format!("• {} …", self.tr(phase))).size(14))
                    .padding(8)
                    .style(design::panel),
            );
        } else if let Some(parts) = &state.parts {
            let is_dex = catalog::ext(&state.path, "dex");
            let catalog = catalog::is_catalog(&state.path);
            let run = |op| Msg::Import(Event::Run(op));
            if let Some(serial) = &state.confirm {
                let entries = state
                    .selected
                    .iter()
                    .filter_map(|&n| parts.get(n))
                    .chain(parts.iter().filter(|e| {
                        catalog::ext(&state.path, "xapk") && catalog::ext(Path::new(&e.name), "obb")
                    }))
                    .map(|e| e.name.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                content = content
                    .push(text(format!("{} · {serial}", self.tr("InstallApp"))).font(MEDIUM))
                    .push(container(scrollable(text(entries))).max_height(230))
                    .push(
                        row![
                            button(self.tr("BackCode")).on_press(Msg::Import(Event::Back)),
                            button(self.tr("Confirm")).on_press(run(Op::Install))
                        ]
                        .spacing(10),
                    );
            } else if let Some((n, java, preview)) = &state.preview {
                let mut bar = row![
                    button(self.tr("BackCode")).on_press(Msg::Import(Event::Back)),
                    button(self.tr("ResourceSave")).on_press(run(Op::Export(*n, *java)))
                ]
                .spacing(6);
                if is_dex {
                    bar = bar.push(
                        button(if *java { "Smali" } else { "Java" })
                            .on_press(run(Op::Preview(*n, !*java))),
                    )
                }
                content = content
                    .push(bar)
                    .push(text(explorer::short(&parts[*n].name, 70)).size(14))
                    .push(
                        container(scrollable(
                            text(if preview.chars().nth(32000).is_some() {
                                format!("{}\n…", preview.chars().take(32000).collect::<String>())
                            } else {
                                preview.clone()
                            })
                            .font(Font::MONOSPACE)
                            .size(13),
                        ))
                        .max_height(310),
                    );
            } else {
                if state.origin.is_some() {
                    content = content
                        .push(button(self.tr("BackCode")).on_press(Msg::Import(Event::Back)));
                }
                if !catalog {
                    let size = parts.iter().map(|e| e.size as f64).sum::<f64>() / 1048576.;
                    content = content.push(
                        text(format!("{} · {:.1} MiB", self.tr("BundleHint"), size)).size(13),
                    );
                    let count = state.selected.len();
                    let mut bar = row![
                        text(format!("✓ {count}")),
                        button(self.tr("OverviewApk"))
                            .style(design::secondary)
                            .on_press(run(Op::Overview)),
                        button(self.tr("MergeSigned"))
                            .on_press_maybe((count >= 2).then_some(run(Op::Signed))),
                        button(self.tr("ExportUniversal"))
                            .style(design::secondary)
                            .on_press_maybe((count > 0).then_some(run(Op::Universal))),
                        button(self.tr("SplitMerge"))
                            .style(design::secondary)
                            .on_press_maybe((count >= 2).then_some(run(Op::Merge))),
                        button(self.tr("DeviceMatch"))
                            .style(design::secondary)
                            .on_press(run(Op::Auto)),
                        button(self.tr("InstallApp"))
                            .style(design::secondary)
                            .on_press_maybe((count >= 1).then_some(Msg::Import(Event::Confirm)))
                    ]
                    .spacing(7)
                    .align_y(iced::Center);
                    if parts.iter().any(|e| e.index.is_some()) {
                        bar = bar.push(
                            button(text(format!("{} {format}", self.tr("RepackArchive"))))
                                .style(design::secondary)
                                .on_press_maybe((count == 1).then_some(run(Op::Repack))),
                        )
                    }
                    content = content.push(bar.wrap());
                } else if catalog::ext(&state.path, "aab") {
                    content =
                        content.push(button(self.tr("UniversalApk")).on_press(run(Op::Universal)));
                }
                let q = state.filter.trim().to_lowercase();
                let matches = parts
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| q.is_empty() || e.name.to_lowercase().contains(&q));
                let total = matches.clone().count();
                const ROWS: usize = 80;
                let page = state.page.min(total.saturating_sub(1) / ROWS);
                let mut bar = row![
                    self.clearable(self.tr("Filter"), &state.filter)
                        .on_input(|q| Msg::Import(Event::Filter(q))),
                    text(format!("{} / {}", total, parts.len())).size(13)
                ]
                .spacing(10)
                .align_y(iced::Center);
                if total > ROWS {
                    bar =
                        bar.push(button("‹").on_press_maybe(
                            (page > 0).then(|| Msg::Import(Event::Page(page - 1))),
                        ))
                        .push(text((page + 1).to_string()))
                        .push(
                            button("›").on_press_maybe(
                                ((page + 1) * ROWS < total)
                                    .then_some(Msg::Import(Event::Page(page + 1))),
                            ),
                        );
                }
                content = content.push(bar);
                let mut list = Column::new().spacing(4);
                if total == 0 {
                    list = list.push(text(self.tr("TreeEmpty")).size(14));
                }
                for (n, e) in matches.skip(page * ROWS).take(ROWS) {
                    let mut line = row![text(e.name.as_str()).width(Fill)]
                        .spacing(10)
                        .align_y(iced::Center);
                    if !is_dex {
                        line = line
                            .push(text(format!("{:.2} MiB", e.size as f64 / 1048576.)).size(13));
                    }
                    let member = Path::new(&e.name);
                    let browsable = catalog || catalog::ext(member, "obb");
                    let select = if state.origin.is_none()
                        && !is_dex
                        && ["dex", "jar", "obb"]
                            .iter()
                            .any(|x| catalog::ext(member, x))
                    {
                        run(Op::Nested(n))
                    } else if browsable {
                        run(Op::Preview(n, false))
                    } else {
                        Msg::Import(Event::Choose(n))
                    };
                    let mut item = row![].spacing(9).align_y(iced::Center);
                    if !browsable {
                        item = item.push(
                            checkbox(state.selected.contains(&n))
                                .on_toggle(move |v| Msg::Import(Event::Toggle(n, v))),
                        )
                    }
                    item = item.push(
                        button(line)
                            .width(Fill)
                            .padding([6, 9])
                            .style(design::secondary)
                            .on_press(select),
                    );
                    if browsable {
                        item = item.push(
                            button(self.tr("ResourceSave")).on_press(run(Op::Export(n, false))),
                        )
                    }
                    list = list.push(item);
                }
                content =
                    content.push(container(scrollable(list.padding([0, 14]))).max_height(246));
            }
        }
        let panel = container(content.push(row![
                space().width(Fill),
                button(self.tr("Cancel"))
                    .on_press_maybe((!state.installing).then_some(Msg::Import(Event::Cancel)))
            ]))
        .width(800)
        .padding(16)
        .style(design::panel);
        let overlay = container(scrollable(container(panel).center_x(Fill)))
            .center(Fill)
            .style(|_| container::Style {
                background: Some(iced::Color::from_rgba(0., 0., 0., 0.65).into()),
                ..Default::default()
            });
        stack![base.map(|_| Msg::Blocked), opaque(overlay)].into()
    }
}
