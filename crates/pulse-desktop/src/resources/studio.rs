use super::*;
use assets::{Cell, Op};
use iced::widget::column;
use iced::widget::{slider, text_editor};
use pulse_platform::project::repack::Changes;
use std::collections::BTreeMap;
use std::path::Path;
type Handle = iced::widget::image::Handle;
type Delta = BTreeMap<String, Option<Arc<Vec<u8>>>>;
fn reverse(current: &Changes, next: &Changes) -> Delta {
    current
        .keys()
        .chain(next.keys())
        .filter(|k| match (current.get(*k), next.get(*k)) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            _ => true,
        })
        .map(|k| (k.clone(), current.get(k).cloned()))
        .collect()
}
fn restore(current: &Changes, delta: &Delta) -> Changes {
    let mut map = current.clone();
    for (k, v) in delta {
        if let Some(v) = v {
            map.insert(k.clone(), v.clone());
        } else {
            map.remove(k);
        }
    }
    map
}
#[derive(Default)]
pub(super) struct Studio {
    pub changes: Changes,
    undo: Vec<Delta>,
    redo: Vec<Delta>,
    pub writing: bool,
    direction: i8,
    pub tabs: Vec<String>,
    pub expanded: BTreeSet<String>,
    pub ratio: u16,
    panel: Panel,
    pub editor: Option<text_editor::Content>,
    value: Option<Cell>,
    term: String,
    page: usize,
    pub context: Option<String>,
    pub thumbnails: BTreeMap<String, Handle>,
    pub grid: bool,
    pub root: Option<PathBuf>,
    pub audio: Option<(rodio::MixerDeviceSink, rodio::Player)>,
    pub angle: i32,
    pub mesh: Option<iced::widget::svg::Handle>,
    pub resume: Option<Draft>,
    pub changed_only: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq)]
enum Panel {
    #[default]
    Preview,
    Edit,
    Table,
    Diff,
}
#[derive(Debug, Clone)]
pub(crate) enum Action {
    Edit,
    Preview,
    Table,
    Diff,
    Text(text_editor::Action),
    Term(String),
    Select(usize),
    Page(usize),
    Channel(usize, u8),
    Apply,
    Pick(u8),
    Picked(u64, Option<Op>),
    Replace(PathBuf),
    Undo,
    Redo,
    Revert(String),
    Clear,
    Confirmed(u64),
    Changes,
    Context(String),
    Close(String),

    Grid,
    Thumbs(u64, BTreeMap<String, Handle>),
    Play,
    Rotate(i32),
    Lookup(String),
    Build(bool, bool),
    Switch(String),
    Switched(u64, String),
}
pub(super) fn act(a: Action) -> Msg {
    msg(Event::Studio(a))
}
impl Studio {
    pub fn reset(&mut self) {
        self.panel = Panel::Preview;
        self.editor = None;
        self.value = None;
        self.context = None;
        self.audio = None;
        self.term.clear();
        self.page = 0;
        self.angle = 0;
        self.mesh = None;
    }
    pub fn opened(&mut self, p: &str, pins: &BTreeSet<String>) {
        if !self.tabs.iter().any(|t| t == p) {
            if self.tabs.len() >= 12 {
                if let Some(i) = self.tabs.iter().position(|k| !pins.contains(k)) {
                    self.tabs.remove(i);
                } else {
                    return;
                }
            }
            self.tabs.push(p.into())
        }
    }
    pub fn commit(&mut self, next: Changes) {
        let prev = reverse(&self.changes, &next);
        self.changes = next;
        if self.direction == 1 {
            self.undo.pop();
            self.redo.push(prev)
        } else {
            if self.direction == 2 {
                self.redo.pop();
            } else {
                self.redo.clear()
            }
            self.undo.push(prev);
            while self.undo.len() > 24
                || self
                    .undo
                    .iter()
                    .flat_map(|c| c.values().flatten())
                    .map(|v| v.len())
                    .sum::<usize>()
                    > 384 << 20
            {
                self.undo.remove(0);
            }
        }
        self.direction = 0;
        self.thumbnails.clear()
    }
}
impl State {
    pub(crate) fn saving(&self) -> bool {
        self.studio.writing
    }
    pub(crate) fn locked(&self) -> bool {
        self.studio.writing || self.studio.editor.is_some()
    }
    pub(crate) fn changed(&self) -> bool {
        !self.studio.changes.is_empty()
    }
    pub(crate) fn overlay(&self) -> Option<(String, Changes)> {
        self.library()
            .map(|l| (l.digest.clone(), self.studio.changes.clone()))
    }
    pub(super) fn modify(&mut self, apk: &str, op: Op, direction: i8) -> Task<Msg> {
        let Some((hash, edits)) = self.overlay() else {
            return Task::none();
        };
        self.studio.writing = true;
        self.studio.direction = direction;
        self.start(
            apk,
            Job::Modify(
                self.selected.clone(),
                op,
                edits,
                hash,
                self.studio.root.clone(),
            ),
        )
    }
    pub fn thumbs(&mut self, apk: &str) -> Task<Msg> {
        let path = PathBuf::from(apk);
        self.lab.thumb_stop.cancel();
        self.lab.thumb_stop = Control::default();
        let stop = self.lab.thumb_stop.clone();
        self.lab.ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        let id = self.lab.ticket;
        let mut cached = BTreeMap::new();
        let paths = self
            .rows
            .iter()
            .skip(if self.studio.grid {
                self.offset
            } else {
                self.lab.offset.saturating_sub(6)
            })
            .take(PAGE)
            .filter(|(p, ..)| group(2, p))
            .filter_map(|(p, ..)| {
                if let Some((_, v)) = self.lab.thumbs.iter().find(|(k, _)| k == p) {
                    cached.insert(p.clone(), v.clone());
                    None
                } else {
                    Some((p.clone(), self.studio.changes.get(p).cloned()))
                }
            })
            .collect::<Vec<_>>();
        if paths.is_empty() {
            self.lab.remember(&cached);
            self.studio.thumbnails = cached;
            return Task::none();
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let mut out = cached;
                    let mut zip = std::fs::File::open(path)
                        .ok()
                        .and_then(|f| zip::ZipArchive::new(f).ok());
                    for (p, b) in paths {
                        if !stop.running() {
                            break;
                        }
                        let data = b.or_else(|| {
                            assets::bounded(zip.as_mut()?.by_name(&p).ok()?)
                                .ok()
                                .map(Arc::new)
                        });
                        if let Some(img) = data.and_then(|b| assets::image(&b).ok()) {
                            let t = img.thumbnail(104, 84).into_rgba8();
                            out.insert(p, Handle::from_rgba(t.width(), t.height(), t.into_raw()));
                        }
                    }
                    out
                })
                .await
                .unwrap_or_default()
            },
            move |v| act(Action::Thumbs(id, v)),
        )
    }
}
impl App {
    pub(crate) fn resource_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        let s = &mut self.resources;
        if self.running.is_some() || s.studio.writing {
            return Task::none();
        }
        let id = s.generation;
        let p = s.selected.clone();
        if s.studio.editor.is_some()
            && !matches!(
                a,
                Text(_) | Channel(..) | Apply | Preview | Switch(_) | Switched(..)
            )
        {
            return Task::none();
        }
        match a {
            Edit => {
                if let Some(d) = s.detail().filter(|d| d.source) {
                    s.studio.editor = Some(text_editor::Content::with_text(&d.text));
                    s.studio.panel = Panel::Edit
                }
            }
            Preview => {
                s.studio.reset();
                s.notice.clear()
            }
            Table => {
                s.studio.page = 0;
                s.studio.panel = Panel::Table
            }
            Diff => {
                s.studio.page = 0;
                s.studio.panel = Panel::Diff
            }
            Text(action) => {
                if let Some(e) = &mut s.studio.editor {
                    e.perform(action)
                }
            }
            Term(v) => {
                s.studio.term = v;
                s.studio.page = 0
            }
            Page(i) => s.studio.page = i,
            Select(i) => {
                if let Some(c) = s.detail().and_then(|d| d.cells.get(i)).cloned() {
                    s.studio.editor = Some(text_editor::Content::with_text(&c.text));
                    s.studio.value = Some(c);
                    s.studio.panel = Panel::Edit
                }
            }
            Channel(i, v) => {
                if let Some(e) = &mut s.studio.editor {
                    let n = u32::from_str_radix(e.text().trim().trim_start_matches('#'), 16)
                        .unwrap_or_default();
                    let n = (n & !(255 << (i * 8))) | (u32::from(v) << (i * 8));
                    *e = text_editor::Content::with_text(&format!("#{n:08X}"))
                }
            }
            Apply => {
                if let Some(e) = &s.studio.editor {
                    let text = e.text();
                    let op = if let Some(mut c) = s.studio.value.clone() {
                        if c.color
                            && (text.trim_start_matches('#').len() != 8
                                || u32::from_str_radix(text.trim_start_matches('#'), 16).is_err())
                        {
                            s.notice = "#AARRGGBB".into();
                            return Task::none();
                        }
                        c.text = text;
                        if p == assets::TABLE {
                            Op::Value(c)
                        } else {
                            match assets::update_field(&s.detail().unwrap().text, &c) {
                                Ok(v) => Op::Text(v),
                                Err(e) => {
                                    s.notice = e;
                                    return Task::none();
                                }
                            }
                        }
                    } else {
                        Op::Text(text)
                    };
                    return s.modify(&self.apk, op, 0);
                }
            }
            Pick(kind) => {
                return Task::perform(
                    async move {
                        let dlg = rfd::AsyncFileDialog::new();
                        let f = match kind {
                            2 => dlg.add_filter("PulseAPK", &["zip"]).pick_file().await,
                            3 => dlg.set_file_name("changes.zip").save_file().await,
                            _ => dlg.pick_file().await,
                        }?;
                        let path = f.path().to_owned();
                        Some(match kind {
                            1 => Op::Icons(path),
                            2 => Op::Import(path),
                            3 => Op::Export(path),
                            _ => Op::Replace(path),
                        })
                    },
                    move |v| act(Picked(id, v)),
                );
            }
            Picked(n, Some(op)) if n == id => return s.modify(&self.apk, op, 0),
            Picked(..) => {}
            Replace(f) if assets::replaceable(&p) => return s.modify(&self.apk, Op::Replace(f), 0),
            Replace(_) => {
                s.notice = i18n::label(
                    i18n::language(&self.settings.selected_language),
                    "ResourceReplaceHint",
                )
                .into()
            }
            Undo => {
                if let Some(map) = s.studio.undo.last().cloned() {
                    return s.modify(&self.apk, Op::Restore(restore(&s.studio.changes, &map)), 1);
                }
            }
            Redo => {
                if let Some(map) = s.studio.redo.last().cloned() {
                    return s.modify(&self.apk, Op::Restore(restore(&s.studio.changes, &map)), 2);
                }
            }
            Revert(k) => {
                let mut c = s.studio.changes.clone();
                c.remove(&k);
                return s.modify(&self.apk, Op::Restore(c), 0);
            }
            Clear | Switch(_) => {
                let name = if let Switch(v) = a { Some(v) } else { None };
                let prompt = self.tr(if name.is_some() {
                    "ResourceSwitch"
                } else {
                    "ResourceClear"
                });
                return Task::perform(
                    async move {
                        rfd::AsyncMessageDialog::new()
                            .set_title("PulseAPK")
                            .set_description(prompt)
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            .await
                    },
                    move |v| {
                        if v != rfd::MessageDialogResult::Yes {
                            return Msg::Blocked;
                        }
                        act(if let Some(n) = &name {
                            Switched(id, n.clone())
                        } else {
                            Confirmed(id)
                        })
                    },
                );
            }
            Confirmed(n) if n == id => {
                return s.modify(&self.apk, Op::Restore(Default::default()), 0);
            }
            Switched(n, v) if n == id => return self.select_confirmed(v),
            Switched(..) | Confirmed(_) => {}
            Changes => {
                s.studio.grid = false;
                s.studio.changed_only = !s.studio.changed_only;
                s.filter.clear();
                s.folder.clear();
                s.list()
            }
            Context(k) => {
                s.studio.context = if s.studio.context.as_ref() == Some(&k) {
                    None
                } else {
                    Some(k)
                }
            }
            Close(k) => {
                s.lab.pins.remove(&k);
                s.studio.tabs.retain(|t| t != &k);
                if k == p {
                    let event = s
                        .studio
                        .tabs
                        .last()
                        .cloned()
                        .map_or(Event::Info, |v| Event::Open(v, None));
                    return self.resource_event(event);
                }
            }

            Grid => {
                s.lab.details = false;
                s.studio.grid = !s.studio.grid;
                s.studio.changed_only = false;
                s.group = if s.studio.grid { 2 } else { 0 };
                s.list();
                return s.tree_start(&self.apk);
            }
            Thumbs(n, t) if n == s.lab.ticket => {
                s.lab.remember(&t);
                s.studio.thumbnails = t
            }
            Thumbs(..) => {}
            Play => {
                if let Some((_, player)) = &s.studio.audio
                    && !player.empty()
                {
                    if player.is_paused() {
                        player.play()
                    } else {
                        player.pause()
                    }
                } else if let Some(bytes) = s.detail().and_then(|d| d.audio.clone()) {
                    let play = || -> Result<_, String> {
                        let device = rodio::DeviceSinkBuilder::open_default_sink()
                            .map_err(|e| e.to_string())?;
                        let source =
                            rodio::Decoder::try_from(std::io::Cursor::new(bytes.as_ref().clone()))
                                .map_err(|e| e.to_string())?;
                        let player = rodio::Player::connect_new(device.mixer());
                        player.append(source);
                        Ok((device, player))
                    };
                    match play() {
                        Ok(v) => s.studio.audio = Some(v),
                        Err(e) => s.notice = e,
                    }
                }
            }
            Rotate(n) => {
                s.studio.angle = n;
                s.studio.mesh = s
                    .detail()
                    .and_then(|d| d.mesh.as_ref())
                    .map(|g| wireframe(g, n))
            }
            Lookup(q) => return self.resource_lookup(q),
            Build(sign, install) => return self.build_combined(sign, install),
        }
        Task::none()
    }
}
pub(crate) fn saved_changes(
    apk: &Path,
    dir: Option<&Path>,
    digest: &str,
) -> Result<Changes, String> {
    if let Some(root) = dir {
        let f = root.join("resources").join(format!("{digest}.zip"));
        if f.is_file() {
            return assets::load(apk, &f, digest);
        }
    }
    Ok(Changes::new())
}

pub(super) fn chip(label: impl Into<String>, a: Action, on: bool) -> Element<'static, Msg> {
    button(text(label.into()).size(13))
        .padding([5, 8])
        .style(design::secondary)
        .on_press_maybe(on.then(|| act(a)))
        .into()
}
pub fn glyph(p: &str) -> &'static str {
    if group(2, p) {
        "▧"
    } else if group(3, p) {
        "♫"
    } else if group(4, p) {
        "Aa"
    } else if group(5, p) {
        "<>"
    } else if group(6, p) {
        "{}"
    } else if group(7, p) {
        "ELF"
    } else if p.ends_with(".dex") {
        "DEX"
    } else if p == assets::TABLE {
        "▦"
    } else {
        "≡"
    }
}
impl App {
    pub(super) fn asset_bar(&self) -> Element<'_, Msg> {
        use Action::*;
        let s = &self.resources;
        let t = &s.studio;
        let idle = self.running.is_none() && !s.locked() && s.pending.is_none();
        let build = idle && (s.changed() || self.explorer.has_changes());
        let mut bar = row![
            chip(
                format!("{}  {}", self.tr("LocalDiff"), t.changes.len()),
                Changes,
                idle
            ),
            chip(
                format!("↶ {}", self.tr("UndoEdit")),
                Undo,
                idle && !t.undo.is_empty()
            ),
            chip(
                format!("↷ {}", self.tr("RedoEdit")),
                Redo,
                idle && !t.redo.is_empty()
            ),
            chip(self.tr("ResImport"), Pick(2), idle),
            chip(self.tr("ResExport"), Pick(3), idle && s.changed()),
            chip(self.tr("MenuBuild"), Build(false, false), build),
            chip(self.tr("RebuildSign"), Build(true, false), build)
        ]
        .spacing(4);
        if self.settings.is_device_tools_enabled {
            bar = bar.push(chip(
                format!("{} {}", self.tr("ResInstall"), self.serial),
                Build(true, true),
                build && self.devices.contains(&self.serial),
            ))
        }
        if t.changed_only {
            bar = bar.push(chip(self.tr("ResourceClear"), Clear, idle && s.changed()))
        }
        let mut area = column![bar.wrap()].spacing(4);
        if !t.tabs.is_empty() {
            let mut tabs = row![].spacing(5);
            for path in &t.tabs {
                let active = path == &s.selected;
                let name = short(path.rsplit('/').next().unwrap_or(path), 19);
                let name = if t.changes.contains_key(path) {
                    format!("● {name}")
                } else {
                    name
                };
                tabs = tabs.push(
                    iced::widget::mouse_area(
                        row![
                            iced::widget::mouse_area(text("⠿").size(17))
                                .interaction(iced::mouse::Interaction::Grab)
                                .on_press(lab::send(lab::Action::Drag(path.clone()))),
                            lab::tool(
                                if s.lab.pins.contains(path) {
                                    "◆"
                                } else {
                                    "◇"
                                },
                                lab::Action::Pin(path.clone())
                            ),
                            button(text(name).size(13))
                                .padding([5, 7])
                                .style(move |theme, status| design::nav(theme, status, active))
                                .on_press(msg(Event::Open(path.clone(), None))),
                            button(text("×").size(15))
                                .padding([3, 5])
                                .style(button::text)
                                .on_press(act(Close(path.clone())))
                        ]
                        .align_y(iced::Center),
                    )
                    .on_release(lab::send(lab::Action::Drop(path.clone()))),
                )
            }
            area = area.push(
                scrollable(container(tabs).padding(iced::Padding::default().bottom(14)))
                    .direction(iced::widget::scrollable::Direction::Horizontal(
                        Default::default(),
                    ))
                    .height(44),
            );
        }
        area.into()
    }
    pub(super) fn asset_actions(&self, d: &Detail) -> Element<'_, Msg> {
        use Action::*;
        let s = &self.resources;
        let p = &s.selected;
        let idle = s.pending.is_none();
        let mut bar = row![].spacing(4);
        if d.source && assets::editable(p) {
            bar = bar.push(chip(self.tr("EditSmali"), Edit, idle))
        }
        if !d.cells.is_empty() {
            bar = bar.push(chip(
                if p == "AndroidManifest.xml" {
                    "Manifest"
                } else if p.ends_with(".arb") {
                    "ARB"
                } else {
                    self.tr("ResValues")
                },
                Table,
                idle,
            ))
        }
        if assets::replaceable(p) {
            bar = bar.push(chip(self.tr("ReplaceText"), Pick(0), idle));
            if p.starts_with("res/") && group(2, p) && !d.ids.is_empty() {
                bar = bar.push(chip(self.tr("ResDensities"), Pick(1), idle))
            }
        }
        if d.original.is_some() {
            bar = bar.push(chip(self.tr("LocalDiff"), Diff, idle))
        }
        if s.studio.changes.contains_key(p) {
            bar = bar.push(chip(self.tr("ResRevert"), Revert(p.clone()), idle))
        }
        if d.audio.is_some() {
            bar = bar.push(chip("▶ / Ⅱ", Play, idle))
        }
        if !p.is_empty() {
            let q = d
                .ids
                .first()
                .map(|n| format!("0x{n:08x}"))
                .unwrap_or_else(|| p.trim_start_matches("assets/").into());
            bar = bar.push(lab::tool(self.tr("ResRefs"), lab::Action::Query(q.clone())));
            bar = bar.push(chip(format!("Smali › {}", short(&q, 20)), Lookup(q), idle))
        }
        bar.wrap().into()
    }
    pub(super) fn asset_panel<'a>(&'a self, d: &'a Detail) -> Option<Element<'a, Msg>> {
        use Action::*;
        let s = &self.resources;
        let t = &s.studio;
        let mut body = column![].height(Fill).spacing(6);
        match t.panel {
            Panel::Preview => return None,
            Panel::Edit => {
                let editor = t.editor.as_ref()?;
                if let Some(c) = &t.value {
                    body = body.push(
                        text(format!(
                            "{}   ·   {}   ·   0x{:08x}",
                            c.name, c.qualifier, c.id
                        ))
                        .font(BOLD),
                    );
                    if c.color {
                        let n = u32::from_str_radix(editor.text().trim_start_matches('#'), 16)
                            .unwrap_or_default();
                        let [a, r, g, b] = n.to_be_bytes();
                        let color = iced::Color::from_rgba8(r, g, b, f32::from(a) / 255.);
                        body = body.push(
                            container(space().width(Fill).height(40))
                                .style(move |_| container::Style::default().background(color)),
                        );
                        for (i, v) in [b, g, r, a].into_iter().enumerate().rev() {
                            body = body.push(
                                row![
                                    text(["B", "G", "R", "A"][i]).size(13),
                                    slider(0..=255u16, v as u16, move |v| act(Channel(i, v as u8))),
                                    text(v.to_string()).size(13)
                                ]
                                .spacing(6),
                            )
                        }
                    }
                }
                body = body.push(
                    text_editor(editor)
                        .highlight_with::<syntax::Editor>(
                            self.settings.theme_mode == "light_mode",
                            syntax::format,
                        )
                        .font(design::CODE)
                        .size(14)
                        .height(Fill)
                        .on_action(|a| act(Text(a))),
                );
                body = body.push(
                    row![
                        chip(self.tr("Save"), Apply, !t.writing),
                        chip(self.tr("Cancel"), Preview, !t.writing)
                    ]
                    .spacing(8),
                )
            }
            Panel::Table => {
                let q = t.term.to_lowercase();
                let mut results = column![].spacing(3);
                let mut count = 0;
                for (i, c) in d.cells.iter().enumerate() {
                    if !q.is_empty()
                        && !c.name.to_lowercase().contains(&q)
                        && !c.qualifier.to_lowercase().contains(&q)
                        && !c.text.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    count += 1;
                    if count <= t.page || count > t.page + PAGE {
                        continue;
                    }
                    let id = format!("0x{:08x}", c.id);
                    results = results.push(
                        row![
                            button(
                                row![
                                    text(short(&c.name, 35))
                                        .width(iced::Length::FillPortion(3))
                                        .size(13),
                                    text(&c.qualifier)
                                        .width(iced::Length::FillPortion(2))
                                        .size(13),
                                    text(short(&c.text, 80))
                                        .width(iced::Length::FillPortion(4))
                                        .size(13)
                                ]
                                .spacing(7)
                            )
                            .style(design::secondary)
                            .width(Fill)
                            .on_press(act(Select(i))),
                            lab::tool(
                                "↗",
                                lab::Action::Query(if c.id == 0 {
                                    c.text.clone()
                                } else {
                                    id.clone()
                                })
                            ),
                            chip(
                                "Smali",
                                Lookup(if c.id == 0 { c.text.clone() } else { id }),
                                !c.text.is_empty() || c.id != 0
                            )
                        ]
                        .spacing(4),
                    );
                }
                body = body
                    .push(
                        row![
                            self.clearable(self.tr("Filter"), &t.term)
                                .on_input(|v| act(Term(v))),
                            chip(self.tr("ResourcePreview"), Preview, true)
                        ]
                        .spacing(5),
                    )
                    .push(scrollable(results).height(Fill))
                    .push(
                        row![
                            chip("‹", Page(t.page.saturating_sub(PAGE)), t.page > 0),
                            text(format!(
                                "{}–{} / {count}",
                                (t.page + 1).min(count),
                                (t.page + PAGE).min(count)
                            ))
                            .size(13),
                            chip("›", Page(t.page + PAGE), t.page + PAGE < count)
                        ]
                        .spacing(8),
                    )
            }
            Panel::Diff => {
                let old = d.original.as_ref()?;
                let mut rows = column![].spacing(3);
                let mut before = old.lines();
                let mut after = d.text.lines();
                let mut count = 0;
                loop {
                    let (a, b) = (before.next(), after.next());
                    if a.is_none() && b.is_none() {
                        break;
                    }
                    if a == b {
                        continue;
                    }
                    count += 1;
                    if count <= t.page || count > t.page + PAGE {
                        continue;
                    }
                    rows = rows.push(
                        row![
                            text(short(a.unwrap_or_default(), 2048))
                                .width(Fill)
                                .size(13)
                                .style(text::danger),
                            text(short(b.unwrap_or_default(), 2048))
                                .width(Fill)
                                .size(13)
                                .style(text::success)
                        ]
                        .spacing(12),
                    );
                }
                body = body
                    .push(row![
                        text(self.tr("ResBefore")).width(Fill),
                        text(self.tr("ResAfter")).width(Fill)
                    ])
                    .push(scrollable(rows).height(Fill))
                    .push(
                        row![
                            chip("‹", Page(t.page.saturating_sub(PAGE)), t.page > 0),
                            text(count.to_string()),
                            chip("›", Page(t.page + PAGE), t.page + PAGE < count),
                            chip(self.tr("ResourcePreview"), Preview, true)
                        ]
                        .spacing(6),
                    )
            }
        }
        Some(body.into())
    }
    pub(super) fn resource_tree_controls(&self) -> Element<'_, Msg> {
        use Action::*;
        let s = &self.resources;
        let mut controls = column![
            row![
                chip(if s.studio.grid { "☰" } else { "▦" }, Grid, true),
                lab::tool(self.tr("ResDetails"), lab::Action::Details)
            ]
            .spacing(8)
            .align_y(iced::Center)
        ]
        .spacing(4);
        if let Some(p) = &s.studio.context {
            let mut menu = row![
                button(text(self.tr("ResourcePreview")).size(13))
                    .style(design::secondary)
                    .on_press(msg(if p.ends_with('/') {
                        Event::Folder(p.clone())
                    } else {
                        Event::Open(p.clone(), None)
                    }))
            ]
            .spacing(4);
            if !p.ends_with('/') && &s.selected == p {
                menu = menu.push(
                    button(text(self.tr("ResourceSave")).size(13))
                        .style(design::secondary)
                        .on_press(msg(Event::Save(false))),
                );
                if assets::replaceable(p) {
                    menu = menu.push(chip(self.tr("ReplaceText"), Pick(0), true))
                }
            }
            if s.studio.changes.contains_key(p) {
                menu = menu.push(chip(self.tr("ResRevert"), Revert(p.clone()), true))
            }
            menu = menu.push(
                button(text(self.tr("Copy")).size(13))
                    .style(button::text)
                    .on_press(Msg::CopyInfo(p.clone())),
            );
            controls = controls.push(text(short(p, 30)).size(12)).push(menu.wrap());
        }
        let mut crumbs = row![
            button(text("APK").size(12))
                .style(button::text)
                .padding(3)
                .on_press(msg(Event::Folder(String::new())))
        ]
        .spacing(3);
        let mut path = String::new();
        for part in s
            .selected
            .rsplit_once('/')
            .map_or(s.folder.trim_end_matches('/'), |v| v.0)
            .split('/')
            .filter(|x| !x.is_empty())
            .take(8)
        {
            path.push_str(part);
            path.push('/');
            crumbs = crumbs.push(
                button(text(format!("› {}", short(part, 16))).size(12))
                    .style(button::text)
                    .padding(3)
                    .on_press(msg(Event::Folder(path.clone()))),
            )
        }
        controls.push(crumbs.wrap()).into()
    }
}
pub fn picture(handle: Handle, zoom: u16, dimensions: Option<(u32, u32)>) -> Element<'static, Msg> {
    static TILE: std::sync::OnceLock<Handle> = std::sync::OnceLock::new();
    let tile = TILE
        .get_or_init(|| {
            let mut tile = ::image::RgbaImage::new(840, 600);
            for (x, y, p) in tile.enumerate_pixels_mut() {
                let n = if (x / 14 + y / 14) % 2 == 0 { 69 } else { 93 };
                *p = ::image::Rgba([n, n, n, 255]);
            }
            Handle::from_rgba(840, 600, tile.into_raw())
        })
        .clone();
    let image: Element<'static, Msg> = if let Some((w, h)) = dimensions
        && zoom > 0
    {
        let z = zoom as f32 / 100.;
        scrollable(
            iced::widget::image(handle)
                .width(w as f32 * z)
                .height(h as f32 * z),
        )
        .direction(iced::widget::scrollable::Direction::Both {
            vertical: Default::default(),
            horizontal: Default::default(),
        })
        .width(Fill)
        .height(Fill)
        .into()
    } else {
        iced::widget::image::viewer(handle)
            .width(Fill)
            .height(Fill)
            .into()
    };
    iced::widget::stack![
        iced::widget::image(tile)
            .content_fit(iced::ContentFit::Fill)
            .width(Fill)
            .height(Fill),
        image
    ]
    .width(Fill)
    .height(Fill)
    .into()
}
pub fn wireframe(g: &pulse_inspect::deep::Geometry, angle: i32) -> iced::widget::svg::Handle {
    use std::fmt::Write;
    let (sn, cs) = (angle as f32).to_radians().sin_cos();
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let points = g
        .positions
        .iter()
        .map(|&[x, y, z]| {
            let p = [x * cs - z * sn, y * 0.9 - (x * sn + z * cs) * 0.4];
            for i in 0..2 {
                bounds[i] = bounds[i].min(p[i]);
                bounds[i + 2] = bounds[i + 2].max(p[i])
            }
            p
        })
        .collect::<Vec<_>>();
    let scale = 450.
        / (bounds[2] - bounds[0])
            .max(bounds[3] - bounds[1])
            .max(0.0001);
    let mut svg = String::from(
        r#"<svg viewBox="0 0 500 500" xmlns="http://www.w3.org/2000/svg"><path fill="none" stroke="turquoise" stroke-width="0.6" d=""#,
    );
    for tri in g.indices.as_chunks::<3>().0.iter().take(16000) {
        svg.push('M');
        for &idx in tri {
            if let Some([x, y]) = points.get(idx as usize) {
                let _ = write!(
                    svg,
                    "{:.1},{:.1} ",
                    25. + (x - bounds[0]) * scale,
                    475. - (y - bounds[1]) * scale
                );
            }
        }
        svg.push('Z')
    }
    svg.push_str("\"/></svg>");
    iced::widget::svg::Handle::from_memory(svg.into_bytes())
}
pub fn mesh_view(handle: iced::widget::svg::Handle, angle: i32) -> Element<'static, Msg> {
    column![
        iced::widget::svg(handle).width(Fill).height(Fill),
        slider(-180..=180, angle, |v| act(Action::Rotate(v)))
    ]
    .height(Fill)
    .into()
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Draft {
    digest: String,
    path: String,
    cell: Option<(u32, String, String)>,
    text: String,
}
impl State {
    pub(super) fn draft(&self) -> Option<Draft> {
        if let Some(v) = &self.studio.resume {
            return Some(v.clone());
        }
        let editor = self.studio.editor.as_ref()?;
        let text = editor.text();
        let current = if let Some(c) = self.studio.value.as_ref() {
            &c.text
        } else {
            &self.detail()?.text
        };
        if current == &text {
            return None;
        }
        Some(Draft {
            digest: self.library()?.digest.clone(),
            path: self.selected.clone(),
            cell: self
                .studio
                .value
                .as_ref()
                .map(|c| (c.id, c.name.clone(), c.qualifier.clone())),
            text,
        })
    }
    pub(super) fn resume_draft(&mut self) {
        let Some(d) = self.studio.resume.take() else {
            return;
        };
        if self.selected != d.path || self.library().is_none_or(|l| l.digest != d.digest) {
            return;
        }
        let Some(detail) = self.detail() else { return };
        if let Some((id, name, q)) = d.cell {
            let Some(cell) = detail
                .cells
                .iter()
                .find(|c| c.id == id && c.name == name && c.qualifier == q)
                .cloned()
            else {
                return;
            };
            self.studio.value = Some(cell);
        } else if !detail.source {
            return;
        }
        self.studio.panel = Panel::Edit;
        self.studio.editor = Some(text_editor::Content::with_text(&d.text));
    }
}

#[test]
fn undo_delta_keeps_only_changed_paths() {
    let a = Arc::new(vec![1]);
    let b = Arc::new(vec![2]);
    let before = Changes::from([("a".into(), a.clone()), ("b".into(), b.clone())]);
    let after = Changes::from([("a".into(), a), ("c".into(), b)]);
    let delta = reverse(&before, &after);
    assert_eq!(delta.len(), 2);
    assert_eq!(restore(&after, &delta), before);
}
