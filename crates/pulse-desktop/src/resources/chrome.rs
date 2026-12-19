//! Compact workspace controls. Popups share commands with the inline toolbar.
use super::*;
use iced::widget::{column, hover, mouse_area, opaque, stack, tooltip};
use lab::{Action as L, send};
use studio::act;
#[derive(Clone, Debug)]
pub(crate) enum Popup {
    Tools,
    Build,
    More,
    File,
    Context(String),
    View,
}
pub(super) fn open(menu: Popup) -> Msg {
    send(L::Popup(Some(menu)))
}
const DOTS: &str = "M5 12h.1 M12 12h.1 M19 12h.1 M5 11v2 M12 11v2 M19 11v2";
const DOWN: &str = "M6 9l6 6 6-6";
pub(super) const PREV: &str = "M15 6l-6 6 6 6";
pub(super) const NEXT: &str = "M9 6l6 6-6 6";
pub(super) const BACK: &str = "M20 12H4m7-7-7 7 7 7";
const UNDO: &str = "M9 4L3 10l6 6M4 10h10q7 0 7 10";
const REDO: &str = "M15 4l6 6-6 6M20 10H10q-7 0-7 10";
const RELOAD: &str = "M20 12a8 8 0 1 1-2-5M18 2v6h-6";
const GRID: &str = "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z";
const PICTURE: &str = "M3 4h18v16H3zM3 18l6-6 4 4 3-3 5 5M15 8h1v1h-1z";
const BOOKMARK: &str = "M6 3h12v18l-6-4-6 4z";
const FILE: &str = "M5 2h9l5 5v15H5z M14 2v6h5M9 12h6M9 16h5";
const LIST: &str = "M4 5h16M4 12h16M4 19h16";
pub(super) fn glyph(p: &str, expanded: bool, marked: bool) -> &'static str {
    if p.ends_with('/') {
        if expanded {
            design::OPEN_FILE
        } else {
            "M3 5h7l2 3h9v12H3z"
        }
    } else if marked {
        BOOKMARK
    } else if group(2, p) {
        PICTURE
    } else if group(3, p) {
        "M10 17V5l10-2v12M10 17a3 3 0 1 1-3-3h3M20 15a3 3 0 1 1-3-3h3"
    } else if group(4, p) {
        "M4 8V4h16v4M12 4v16M8 20h8"
    } else if group(5, p) || group(6, p) {
        "M7 7l-5 5 5 5M17 7l5 5-5 5M14 3l-4 18"
    } else if group(7, p) || p.ends_with(".dex") {
        design::BUILD
    } else if p == assets::TABLE {
        GRID
    } else {
        FILE
    }
}
pub(super) fn flat(t: &Theme, status: button::Status, active: bool) -> button::Style {
    let mut s = button::text(t, status);
    s.text_color = if active {
        design::highlight(t)
    } else {
        t.palette().text
    };
    if active || matches!(status, button::Status::Hovered | button::Status::Pressed) {
        s.background = Some(
            if active {
                t.palette().primary.scale_alpha(0.14)
            } else {
                t.palette().text.scale_alpha(0.075)
            }
            .into(),
        );
    }
    if status == button::Status::Disabled {
        s.text_color = s.text_color.scale_alpha(0.45)
    }
    s.border = iced::Border::default().rounded(4);
    s
}
pub(super) fn label(name: impl Into<String>, message: Msg, active: bool) -> Element<'static, Msg> {
    button(text(name.into()).size(13))
        .padding([5, 7])
        .style(move |t, s| flat(t, s, active))
        .on_press(message)
        .into()
}
fn small(d: &'static str) -> iced::widget::svg::Svg<'static> {
    design::icon(d).width(15).height(15)
}
fn menu_button(title: &'static str, p: Popup) -> Element<'static, Msg> {
    button(
        row![text(title).size(13), small(DOWN)]
            .align_y(iced::Center)
            .spacing(3),
    )
    .style(|t, s| flat(t, s, false))
    .padding([6, 7])
    .on_press(open(p))
    .into()
}
fn tab<'a>(
    base: Element<'a, Msg>,
    active: bool,
    close: Msg,
    hint: &'static str,
) -> Element<'a, Msg> {
    let x = design::tool(design::CLOSE, hint, Some(close));
    let content: Element<'a, Msg> = if active {
        row![base, x].align_y(iced::Center).into()
    } else {
        hover(
            row![base, space().width(29).height(29)].align_y(iced::Center),
            container(x).align_right(Fill),
        )
    };
    container(content)
        .style(move |t| design::code_tab(t, active, false, false, false))
        .padding([1, 3])
        .into()
}
impl App {
    pub(super) fn resource_toolbar(&self, width: f32) -> Element<'_, Msg> {
        let s = &self.resources;
        let busy = s.pending.is_some();
        let idle = !s.locked();
        let mut bar = row![design::tool(
            design::RAIL,
            self.tr("ToggleRail"),
            idle.then(|| send(if width < 440. { L::Drawer } else { L::Hide }))
        )]
        .align_y(iced::Center)
        .spacing(4);
        if width >= 960. && idle {
            bar = bar.push(label(self.tr("ResourceExplorer"), msg(Event::Info), false))
        }
        bar = bar.push(tooltip(
            container(
                self.clearable(self.tr("ResourceFilter"), &s.filter)
                    .style(design::input)
                    .id("resource-filter")
                    .on_input_maybe(idle.then_some(|q| msg(Event::Filter(q))))
                    .on_submit(msg(Event::Search))
                    .width(Fill),
            )
            .width(Fill),
            container(text("ext:png   path:assets/   size:>100kb").size(12))
                .padding(6)
                .style(design::popup),
            tooltip::Position::Bottom,
        ));
        if busy && !s.studio.writing {
            bar = bar.push(design::tool(
                design::CLOSE,
                self.tr("Cancel"),
                Some(msg(Event::Cancel)),
            ))
        } else if width >= 475. {
            bar = bar.push(design::tool(
                design::SEARCH,
                format!("{} · Enter", self.tr("ResourceDeep")),
                (idle && !s.filter.trim().is_empty()).then(|| msg(Event::Search)),
            ))
        }
        if s.library().is_some() && idle {
            if width >= 820. && !busy {
                bar = bar.push(design::tool(
                    design::LINE_ICON,
                    self.tr("ResContent"),
                    Some(work::show(work::Mode::Content)),
                ));
            }
            if width >= 900. && !busy && !s.selected.is_empty() && s.detail().is_some() {
                bar = bar.push(design::tool(
                    PICTURE,
                    format!("{} · Space", self.tr("ResourcePreview")),
                    Some(work::send(work::Cmd::Quick)),
                ));
            }
            if width >= 1000. && (s.studio.can_undo() || s.studio.can_redo()) {
                bar = bar.push(design::tool(
                    LIST,
                    self.tr("ResTimeline"),
                    Some(work::show(work::Mode::Timeline)),
                ));

                bar = bar
                    .push(design::tool(
                        UNDO,
                        self.tr("UndoEdit"),
                        (idle && s.studio.can_undo()).then(|| act(Action::Undo)),
                    ))
                    .push(design::tool(
                        REDO,
                        self.tr("RedoEdit"),
                        (idle && s.studio.can_redo()).then(|| act(Action::Redo)),
                    ))
            }
            if width >= 650. {
                bar = bar.push(label(
                    format!("{}  {}", self.tr("ResChanges"), s.studio.changes.len()),
                    act(Action::Changes),
                    s.studio.changed_only,
                ))
            }
            if width >= 750. {
                bar = bar.push(menu_button(self.tr("BarTools"), Popup::Tools))
            } else if width >= 415. {
                bar = bar.push(design::tool(
                    design::OPTIONS,
                    self.tr("ResTools"),
                    Some(open(Popup::Tools)),
                ))
            }
            if width >= 735. {
                bar = bar.push(menu_button(self.tr("MenuBuild"), Popup::Build))
            } else if width >= 415. {
                bar = bar.push(design::tool(
                    design::BUILD,
                    self.tr("MenuBuild"),
                    Some(open(Popup::Build)),
                ))
            }
            if width >= 530. {
                bar = bar.push(design::tool(
                    if s.lab.full {
                        design::EXIT
                    } else {
                        design::FULL
                    },
                    format!("{} · F11", self.tr("ResScreen")),
                    Some(send(L::Full)),
                ))
            }
            bar = bar.push(design::tool(
                DOTS,
                self.tr("ResMore"),
                idle.then(|| open(Popup::More)),
            ));
        }
        bar.into()
    }
    pub(super) fn resource_tabs(&self) -> Option<Element<'_, Msg>> {
        let s = &self.resources;
        let l = &s.lab;
        if s.studio.tabs.is_empty() && l.reports.is_empty() && !l.translations {
            return None;
        }
        let mut tabs = row![].spacing(4);
        let close = self.tr("CloseTab");
        for k in l.reports.keys().copied().chain(l.translations.then_some(3)) {
            let active = if k == 3 {
                l.matrix
            } else {
                s.detail()
                    .and_then(|d| d.report.as_ref())
                    .is_some_and(|r| r.kind == k)
            };
            tabs = tabs.push(tab(
                label(self.tr(lab::MENU[k]), send(L::ToolTab(k, false)), active),
                active,
                send(L::ToolTab(k, true)),
                close,
            ))
        }
        for path in &s.studio.tabs {
            let active = path == &s.selected && !l.matrix;
            let name = short(path.rsplit('/').next().unwrap_or(path), 21);
            let kind = (2..=7).find(|n| group(*n, path));
            let mut content = row![
                small(if l.pins.contains(path) {
                    design::PIN
                } else {
                    glyph(path, false, false)
                })
                .style(move |theme: &Theme, _| iced::widget::svg::Style {
                    color: Some(match kind {
                        Some(2 | 3) => theme.palette().success,
                        Some(4 | 5) => theme.palette().primary,
                        Some(6) => theme.palette().warning,
                        Some(7) => theme.palette().danger,
                        _ => theme.palette().text,
                    })
                })
            ]
            .align_y(iced::Center)
            .spacing(5);
            if s.studio.changes.contains_key(path) {
                content = content.push(container(space().width(8).height(8)).style(|t: &Theme| {
                    container::Style::default()
                        .background(t.palette().primary)
                        .border(iced::Border::default().rounded(4))
                }))
            }
            let body = mouse_area(
                container(content.push(text(name).size(13).font(if active {
                    BOLD
                } else {
                    MEDIUM
                })))
                .padding([6, 5]),
            )
            .interaction(iced::mouse::Interaction::Grab)
            .on_press(send(L::Drag(path.clone())))
            .on_middle_press(act(Action::Close(path.clone())))
            .on_right_press(send(L::OpenMenu(path.clone())));
            let base = tooltip(
                body,
                container(text(path).size(12))
                    .padding(5)
                    .style(design::panel),
                tooltip::Position::Bottom,
            );
            tabs = tabs.push(
                mouse_area(tab(
                    base.into(),
                    active,
                    act(Action::Close(path.clone())),
                    close,
                ))
                .on_release(send(L::TabRelease(path.clone()))),
            )
        }
        Some(
            scrollable(container(tabs).padding(iced::Padding::default().bottom(9)))
                .id("resource-tabs")
                .direction(iced::widget::scrollable::Direction::Horizontal(
                    iced::widget::scrollable::Scrollbar::new()
                        .width(4)
                        .scroller_width(4),
                ))
                .height(41)
                .into(),
        )
    }
    pub(super) fn file_header(&self, width: f32) -> Element<'_, Msg> {
        let s = &self.resources;
        let p = &s.selected;
        let l = &s.lab;
        let mut bar = row![].spacing(3).align_y(iced::Center);
        if !s.history.is_empty() && width > 405. {
            bar = bar.push(design::tool(
                BACK,
                self.tr("BackCode"),
                Some(msg(Event::Back)),
            ))
        }
        let mut crumbs = row![].align_y(iced::Center).spacing(2);
        let mut path = String::new();
        let mut parts = p.split('/').collect::<Vec<_>>();
        if p.starts_with("assets/flutter_assets/") {
            parts.drain(0..2);
            path = "assets/flutter_assets/".into();
            if width > 680. {
                crumbs = crumbs
                    .push(label("Flutter", msg(Event::Folder(path.clone())), false))
                    .push(small(NEXT))
            }
        }
        let count = if width >= 850. {
            4
        } else if width >= 620. || (415.0..515.0).contains(&width) {
            3
        } else if width >= 350. {
            2
        } else {
            1
        };
        if parts.len() > count && width >= 350. {
            crumbs = crumbs.push(label("/", msg(Event::Folder(String::new())), false));
        }
        for (i, name) in parts.iter().enumerate() {
            path.push_str(name);
            if i + 1 == parts.len() {
                crumbs = crumbs.push(
                    text(short(name, if width < 620. { 12 } else { 23 }))
                        .size(13)
                        .font(MEDIUM),
                );
                break;
            }
            path.push('/');
            if parts.len() - i <= count && !path.contains("!/") {
                crumbs = crumbs
                    .push(label(
                        short(name, if width < 620. { 7 } else { 12 }),
                        msg(Event::Folder(path.clone())),
                        false,
                    ))
                    .push(small(NEXT))
            }
        }
        bar = bar.push(tooltip(
            container(crumbs)
                .width(Fill)
                .height(30)
                .align_y(iced::Center)
                .clip(true),
            container(text(format!("{p} · {}", self.tr(access(p)))).size(12))
                .padding(5)
                .style(design::panel),
            tooltip::Position::Bottom,
        ));
        let Some(d) = s.detail().filter(|_| s.studio.plain()) else {
            return bar.into();
        };
        if width >= 630. {
            if d.drawing.is_some() || d.png.is_some() || l.hex || !d.source {
                bar = bar.push(label(
                    self.tr("ResourcePreview"),
                    if (d.drawing.is_some() || d.source && d.png.is_some()) && !l.preview {
                        send(L::Draw)
                    } else {
                        msg(Event::Open(p.clone(), None))
                    },
                    !l.hex && (l.preview || !d.source),
                ))
            }
            if d.source || l.hex && assets::editable(p) {
                bar = bar.push(label(
                    self.tr("ResSource"),
                    send(L::Source),
                    !l.preview && !l.hex,
                ))
            }
            bar = bar.push(label("Hex", msg(Event::Hex), l.hex));
        }
        if width >= 435. && group(2, p) {
            bar = bar.push(design::tool(
                design::FULL,
                self.tr("ResScreen"),
                Some(work::send(work::Cmd::FocusImage)),
            ));
        }
        if width >= 810. {
            bar = bar.push(design::tool(
                design::PIN,
                self.tr("PropertiesDock"),
                Some(work::send(work::Cmd::Pin)),
            ));
            bar = bar.push(design::tool(
                design::SEARCH,
                self.tr("ResRefs"),
                Some(send(L::Query(p.clone()))),
            ));
        }
        if width >= 400. {
            if work::image_file(p) {
                if width >= 750. {
                    bar = bar
                        .push(design::tool(
                            design::DUP,
                            self.tr("ResCopyImage"),
                            Some(work::show(work::Mode::CopyImage)),
                        ))
                        .push(design::tool(
                            PICTURE,
                            self.tr("ResCompareScales"),
                            Some(work::show(work::Mode::Densities)),
                        ))
                }
                bar = bar.push(label(
                    self.tr("EditSmali"),
                    work::show(work::Mode::Transform),
                    false,
                ))
            } else if group(4, p) {
                bar = bar.push(label("Aa", work::show(work::Mode::Font), false))
            } else if l.hex {
                bar = bar.push(label("HEX", work::show(work::Mode::ByteSearch), false))
            } else if d.source {
                if d.cells.iter().any(|c| c.color) {
                    bar = bar.push(design::tool(
                        GRID,
                        self.tr("ResValues"),
                        Some(act(Action::Table)),
                    ))
                }
                bar = bar.push(label(self.tr("EditSmali"), act(Action::Edit), false))
            } else if !d.cells.is_empty() {
                bar = bar.push(label(self.tr("ResValues"), act(Action::Table), false))
            } else if assets::replaceable(p) {
                bar = bar.push(label(self.tr("ReplaceText"), act(Action::Pick(0)), false))
            }
            if d.audio.is_some() {
                bar = bar.push(design::tool(
                    "M5 4l10 8-10 8z M19 5v14",
                    self.tr("ResPlay"),
                    Some(act(Action::Play)),
                ))
            }
        }
        if width >= 690. {
            bar = bar.push(design::tool(
                design::DECODE,
                self.tr("ResourceSave"),
                Some(msg(Event::Save(false))),
            ))
        }
        bar.push(design::tool(
            DOTS,
            self.tr("ResMore"),
            Some(open(Popup::File)),
        ))
        .into()
    }
    pub(super) fn resource_picture(
        &self,
        d: &Detail,
        png: iced::widget::image::Handle,
    ) -> Element<'static, Msg> {
        let zoom = self.resources.lab.zoom;
        let pic = studio::picture(png, zoom, d.dimensions);
        let base: Element<'static, Msg> = if let Some(before) = &d.before {
            column![
                row![
                    text(self.tr("ResBefore")).width(Fill),
                    text(self.tr("ResAfter")).width(Fill)
                ],
                row![studio::picture(before.clone(), zoom, d.dimensions), pic]
                    .spacing(5)
                    .height(Fill)
            ]
            .height(Fill)
            .into()
        } else {
            pic
        };
        if d.dimensions.is_none() {
            return base;
        }
        let z = if zoom == 0 { 100 } else { zoom };
        let tools = container(
            row![
                design::tool(
                    "M5 12h14",
                    self.tr("ResZoom"),
                    Some(send(L::Zoom(z.saturating_sub(25).max(25))))
                ),
                text(if zoom == 0 {
                    self.tr("ResFit").to_string()
                } else {
                    format!("{z}%")
                })
                .size(12),
                design::tool(
                    "M5 12h14M12 5v14",
                    self.tr("ResZoom"),
                    Some(send(L::Zoom(z + 25)))
                ),
                label("1:1", send(L::Zoom(100)), zoom == 100),
                design::tool(design::FULL, self.tr("ResFit"), Some(send(L::Zoom(0))))
            ]
            .align_y(iced::Center),
        )
        .padding(3)
        .style(design::popup);
        let base = mouse_area(base).on_scroll(move |delta| studio::wheel(z, delta));
        hover(
            base,
            container(opaque(tools))
                .center_x(Fill)
                .height(Fill)
                .align_y(iced::Bottom)
                .padding(13),
        )
    }
    pub(super) fn resource_status(&self, width: f32) -> Element<'_, Msg> {
        let s = &self.resources;
        let lib = s.library().unwrap();
        let mut parts = vec![];
        if let Ok(i) = lib.files.binary_search_by(|f| f.path.cmp(&s.selected)) {
            let f = &lib.files[i];
            if let Some((_, ext)) = f.path.rsplit_once('.') {
                parts.push(short(ext, 10).to_uppercase())
            }
            if let Some((w, h)) = s.detail().and_then(|d| d.dimensions) {
                parts.push(format!("{w} × {h}"));
                if width > 460. {
                    parts.push(if s.lab.zoom == 0 {
                        self.tr("ResFit").into()
                    } else {
                        format!("{}%", s.lab.zoom)
                    })
                }
            }
            if let Some(data) = s.studio.changes.get(&s.selected) {
                parts.push(format!(
                    "● {} → {}",
                    size(f.unpacked),
                    size(data.len() as u64)
                ));
            } else {
                parts.push(size(f.unpacked));
            }
            parts.push(self.tr(access(&s.selected)).into());
            if width > 510. {
                parts.push(format!(
                    "ZIP {} ({}%)",
                    size(f.packed),
                    f.packed.saturating_mul(100) / f.unpacked.max(1)
                ))
            }
        }
        let status = format!("{} / {}", s.rows.len(), lib.files.len());
        row![
            text(parts.join("   ·   "))
                .size(12)
                .style(design::muted)
                .width(Fill),
            text(status).size(12).style(design::muted)
        ]
        .padding([2, 6])
        .into()
    }
    pub(super) fn resource_popup<'a>(
        &'a self,
        base: Element<'a, Msg>,
        size: iced::Size,
    ) -> Element<'a, Msg> {
        let s = &self.resources;
        let t = &s.studio;
        let l = &s.lab;
        let Some(popup) = &l.popup else { return base };
        let mut items = column![].spacing(1).width(Fill);
        let mut entries: Vec<(&'static str, String, Option<Msg>)> = vec![];
        let mut add =
            |icon, key, message| entries.push((icon, self.tr(key).to_string(), Some(message)));
        use Popup::*;
        match popup {
            View => {
                add(
                    LIST,
                    "ResList",
                    if l.details {
                        send(L::Details)
                    } else if t.grid {
                        act(Action::Grid)
                    } else {
                        send(L::Popup(None))
                    },
                );
                add(
                    GRID,
                    "ResGrid",
                    if t.grid {
                        send(L::Popup(None))
                    } else {
                        act(Action::Grid)
                    },
                );
                add(
                    design::OPTIONS,
                    "ResDetails",
                    if l.details {
                        send(L::Popup(None))
                    } else {
                        send(L::Details)
                    },
                );
                add(
                    design::OPEN_FILE,
                    "ResourceFiles",
                    msg(Event::Folder(String::new())),
                );
            }
            Tools => {
                let path = &s.selected;
                for mode in [
                    work::Mode::Optimize,
                    work::Mode::CopyImage,
                    work::Mode::ImageInfo,
                    work::Mode::Densities,
                    work::Mode::FontInfo,
                    work::Mode::FillMissing,
                ] {
                    if match mode {
                        work::Mode::FontInfo => path.ends_with(".ttf") || path.ends_with(".otf"),
                        work::Mode::FillMissing => work::locales::candidate(path),
                        _ => work::bundle::image_file(path),
                    } {
                        add(FILE, mode.title(), work::show(mode))
                    }
                }

                for (k, key) in lab::MENU.iter().enumerate().skip(1) {
                    add(
                        [
                            FILE,
                            design::SEARCH,
                            design::REPLACE,
                            GRID,
                            design::REPORT,
                            design::SWAP,
                            design::BUILD,
                            design::LINE_ICON,
                        ][k],
                        key,
                        send(L::Menu(k)),
                    )
                }
                if s.library().is_some_and(|l| {
                    l.frameworks.contains(&"flutter") || l.tech.iter().any(|v| v == "Flutter")
                }) {
                    add(
                        design::SUMMARY,
                        "FlutterDashboard",
                        work::show(work::Mode::Flutter),
                    );
                    add(FILE, "FlutterManifest", work::show(work::Mode::Manifest));
                    for mode in [
                        work::Mode::AssetTree,
                        work::Mode::FlutterDelta,
                        work::Mode::AssetDiff,
                        work::Mode::TranslationDiff,
                    ] {
                        add(LIST, mode.title(), work::show(mode))
                    }
                }
                for mode in [
                    work::Mode::Inventory,
                    work::Mode::Diff,
                    work::Mode::Gallery,
                    work::Mode::Locales,
                    work::Mode::Replace,
                    work::Mode::Export,
                    work::Mode::SaveTree,
                    work::Mode::Duplicates,
                    work::Mode::Unused,
                    work::Mode::Content,
                    work::Mode::FolderReplace,
                    work::Mode::Timeline,
                ] {
                    add(LIST, mode.title(), work::show(mode))
                }
                if !s.selected.is_empty() {
                    add(LIST, "RcLinks", work::show(work::Mode::Links))
                }
                add(design::OPEN_FILE, "ResImport", act(Action::Pick(2)));
                if s.changed() {
                    add(design::DECODE, "ResExport", act(Action::Pick(3)))
                }
            }
            Build => {
                let ready = self.resource_build_ready();
                if s.changed() {
                    add(UNDO, "ResetResources", act(Action::Clear))
                }
                if ready {
                    add(LIST, "ReviewChanges", work::show(work::Mode::Review))
                }
                if !s.changed() && !self.explorer.has_changes() {
                    entries.push((design::INFO, self.tr("NoLocalChanges").into(), None));
                }
                entries.push((
                    design::REPORT,
                    self.tr("ResBuild").into(),
                    ready.then(|| send(L::Menu(6))),
                ));
                entries.push((
                    design::SIGN,
                    format!(
                        "{} {}",
                        if self.settings.sign_apk { "☑" } else { "☐" },
                        self.tr("SignApk")
                    ),
                    ready.then_some(Msg::SignBuild(!self.settings.sign_apk)),
                ));
                entries.push((
                    design::BUILD,
                    format!("{} · In-App", self.tr("MenuBuild")),
                    ready.then(|| act(Action::Build(self.settings.sign_apk, false))),
                ));
                if self.settings.is_device_tools_enabled {
                    entries.push((
                        design::PHONE,
                        format!("{}  {}", self.tr("ResInstall"), self.serial),
                        (ready && self.devices.contains(&self.serial))
                            .then(|| act(Action::Build(true, true))),
                    ))
                }
            }
            More => {
                add(design::SUMMARY, "ResourceInfo", msg(Event::Info));
                add(RELOAD, "Rescan", msg(Event::Reload));
                if size.width < 415. {
                    add(design::OPTIONS, "BarTools", open(Tools));
                    add(design::BUILD, "MenuBuild", open(Build))
                }
                if size.width < 650. {
                    add(LIST, "ResChanges", act(Action::Changes))
                }
                if size.width < 530. {
                    add(design::FULL, "ResScreen", send(L::Full))
                }
                if size.width < 1000. {
                    if t.can_undo() {
                        add(UNDO, "UndoEdit", act(Action::Undo))
                    }
                    if t.can_redo() {
                        add(REDO, "RedoEdit", act(Action::Redo))
                    }
                }
                if s.changed() {
                    add(design::CLOSE, "ResetResources", act(Action::Clear))
                }
            }
            Context(p) if p.ends_with('/') => {
                add(
                    design::DECODE,
                    "ExportTree",
                    work::send(work::Cmd::Tree(p.clone())),
                );
                add(
                    design::OPEN_FILE,
                    "ResourcePreview",
                    msg(Event::Folder(p.clone())),
                );
                add(design::DUP, "CopyPath", send(L::CopyPath(p.clone())));
            }
            Context(p) if p != &s.selected => {
                add(
                    design::OPEN_FILE,
                    "NavOpenTab",
                    msg(Event::Open(p.clone(), None)),
                );
                add(
                    design::DUP,
                    "NavCopyName",
                    send(L::CopyPath(p.rsplit('/').next().unwrap_or(p).into())),
                );
                add(design::DUP, "CopyPath", send(L::CopyPath(p.clone())));
                add(
                    design::SEARCH,
                    "ResRefs",
                    send(L::Query(p.trim_start_matches("assets/").into())),
                );
            }
            File | Context(_) => {
                let p = &s.selected;
                let pane = if l.hidden {
                    size.width
                } else {
                    size.width
                        - (size.width * t.ratio.max(20) as f32 / 100.)
                            .clamp(164., (size.width - 285.).max(164.))
                        - 10.
                };
                let context = matches!(popup, Context(_));
                if context {
                    add(
                        design::DUP,
                        "NavCopyName",
                        send(L::CopyPath(p.rsplit('/').next().unwrap_or(p).into())),
                    )
                }
                if let Some(d) = s.detail() {
                    if !d.text.is_empty() {
                        add(design::DUP, "Copy", msg(Event::CopyText))
                    }
                    if context {
                        add(design::SEARCH, "RcLinks", work::show(work::Mode::Links));
                        if work::image_file(p) {
                            for mode in [
                                work::Mode::ImageInfo,
                                work::Mode::Optimize,
                                work::Mode::CopyImage,
                            ] {
                                add(PICTURE, mode.title(), work::show(mode))
                            }
                        }
                        if work::locales::candidate(p) {
                            add(GRID, "LocaleTable", work::show(work::Mode::TranslateTable))
                        }
                    }
                    if group(2, p) && (context || pane < 435.) {
                        add(design::FULL, "ResScreen", work::send(work::Cmd::FocusImage))
                    }
                    if pane < 630. || context {
                        if l.hex {
                            add(
                                PICTURE,
                                "ResourcePreview",
                                msg(Event::Open(p.clone(), None)),
                            );
                        }
                        if l.hex && assets::editable(p) {
                            add(FILE, "ResSource", send(L::Source))
                        }
                        if d.drawing.is_some() || d.source && d.png.is_some() {
                            add(
                                FILE,
                                if l.preview { "ResSource" } else { "ResDraw" },
                                send(L::Draw),
                            )
                        }
                        if !l.hex {
                            add(design::TERMINAL, "ResourceRaw", msg(Event::Hex));
                        }
                    }
                    if d.source && (context || pane < 355.) {
                        add(design::SIGN, "EditSmali", act(Action::Edit))
                    }
                    if !d.cells.is_empty() {
                        add(GRID, "ResValues", act(Action::Table))
                    }
                    if d.audio.is_some() && (context || pane < 355.) {
                        add(PICTURE, "ResPlay", act(Action::Play))
                    }
                    if assets::replaceable(p) {
                        add(design::REPLACE, "ReplaceText", act(Action::Pick(0)));
                    }
                    if d.original.is_some() {
                        add(design::SWAP, "LocalDiff", act(Action::Diff))
                    }
                    if t.changes.contains_key(p) {
                        add(UNDO, "ResRevert", act(Action::Revert(p.clone())))
                    }
                    if !p.contains("!/") {
                        add(PICTURE, "ResourcePreview", work::send(work::Cmd::Quick));
                        add(
                            BOOKMARK,
                            "SelectExport",
                            work::send(work::Cmd::Select(p.clone())),
                        );
                        add(
                            design::OPEN_FILE,
                            "OpenWithApp",
                            work::show(work::Mode::OpenWith),
                        );
                        add(
                            design::SEARCH,
                            "ByteSearch",
                            work::show(work::Mode::ByteSearch),
                        );
                        add(BOOKMARK, "PropertiesDock", work::send(work::Cmd::Pin));
                        if work::image_file(p) {
                            add(PICTURE, "TransformImage", work::show(work::Mode::Transform))
                        }
                        if group(4, p) {
                            add(FILE, "FontSample", work::show(work::Mode::Font))
                        }
                        if d.source && !l.hex && assets::editable(p) {
                            add(FILE, "ExternalText", work::show(work::Mode::External))
                        }
                        if t.versions(p).next().is_some() {
                            add(UNDO, "FileHistory", work::show(work::Mode::History))
                        }
                        if group(2, p) && t.changes.contains_key(p) && !p.ends_with(".svg") {
                            add(PICTURE, "LocalDiff", work::show(work::Mode::Compare))
                        }
                        if work::image_file(p)
                            && (p.starts_with("res/") || p.starts_with("assets/flutter_assets/"))
                        {
                            add(GRID, "AllVariants", work::show(work::Mode::Variants))
                        }
                    }
                    let q = d
                        .ids
                        .first()
                        .map(|id| format!("0x{id:08x}"))
                        .unwrap_or_else(|| p.trim_start_matches("assets/").into());
                    add(design::SEARCH, "ResRefs", send(L::Query(q.clone())));
                    if context || pane < 690. {
                        add(design::DECODE, "ResourceSave", msg(Event::Save(false)));
                    }
                    add(design::DUP, "CopyPath", send(L::CopyPath(p.clone())));
                    add(
                        BOOKMARK,
                        if s.marks.contains(p) {
                            "UnmarkCode"
                        } else {
                            "MarkCode"
                        },
                        msg(Event::Mark),
                    );
                    add(
                        if l.pins.contains(p) {
                            design::UNPIN
                        } else {
                            design::PIN
                        },
                        if l.pins.contains(p) {
                            "UnpinTab"
                        } else {
                            "PinTab"
                        },
                        send(L::Pin(p.clone())),
                    );
                    add(design::CLOSE, "CloseTab", act(Action::Close(p.clone())));
                    entries.push((
                        design::TERMINAL,
                        format!("Smali · {}", short(&q, 18)),
                        Some(act(Action::Lookup(q))),
                    ));
                    if let Some(ext) = d.decoded.or_else(|| d.export.as_ref().map(|e| e.0)) {
                        entries.push((
                            design::DECODE,
                            format!("{} · .{ext}", self.tr("ResourceSave")),
                            Some(msg(Event::Save(true))),
                        ))
                    }
                } else {
                    add(design::DUP, "CopyPath", send(L::CopyPath(p.clone())));
                    add(design::TERMINAL, "ResourceRaw", msg(Event::Hex));
                }
            }
        }
        let w = 260f32.min(size.width);
        let (x, y) = match popup {
            Context(p) => {
                let row = s
                    .rows
                    .iter()
                    .position(|v| v.0 == *p)
                    .unwrap_or(l.offset)
                    .saturating_sub(l.offset);
                let y = (130. + row as f32 * s.row_height())
                    .min((size.height - entries.len() as f32 * 32. - 18.).max(5.));
                (90., y)
            }
            View => (6., 75.),
            File => (size.width - w - 5., 110.),
            Tools => (size.width - w - 100., 39.),
            _ => (size.width - w - 4., 39.),
        };
        let h = (entries.len() as f32 * 32. + 14.).min((size.height - y - 5.).max(40.));
        for (icon, title, m) in entries {
            if matches!(popup, Context(_) | File | Tools)
                && [
                    "ResScreen",
                    "EditSmali",
                    "ResourceSave",
                    "ResourceDiff",
                    "ResImport",
                    "FileHistory",
                    "ResChanges",
                ]
                .iter()
                .any(|k| title == self.tr(k))
            {
                items = items.push(iced::widget::rule::horizontal(1))
            }
            let icon = small(icon).opacity(if m.is_some() { 1.0_f32 } else { 0.45 });
            items = items.push(
                button(
                    row![icon, text(title).size(13).width(Fill)]
                        .spacing(10)
                        .align_y(iced::Center),
                )
                .style(|t, s| flat(t, s, false))
                .width(Fill)
                .padding([7, 8])
                .on_press_maybe(m),
            )
        }
        let window = opaque(
            container(scrollable(items).height(Fill))
                .padding(5)
                .width(w)
                .height(h)
                .style(design::popup),
        );
        let dismiss = send(L::Popup(None));
        stack![
            base,
            opaque(
                mouse_area(space().width(Fill).height(Fill))
                    .on_press(dismiss.clone())
                    .on_right_press(dismiss)
            ),
            iced::widget::pin(window)
                .position(iced::Point::new(x.max(0.), y))
                .width(Fill)
                .height(Fill)
        ]
        .into()
    }
}
