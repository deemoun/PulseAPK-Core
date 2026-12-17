use super::*;
use serde::{Deserialize, Serialize};
#[derive(Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Prefs {
    pub spacing: u8,
    pub fade: u8,
    pub full: bool,
    pub collapse: bool,
    pub mono: bool,
    pub hide_numbers: bool,
    pub keep_map: bool,
    pub instant_wheel: bool,
    alternate: bool,
}
#[cfg(target_os = "macos")]
const ALT: &str = "Menlo";
#[cfg(windows)]
const ALT: &str = "Courier New";
#[cfg(not(any(windows, target_os = "macos")))]
const ALT: &str = "DejaVu Sans Mono";
impl Prefs {
    pub fn font(self) -> Font {
        if self.alternate {
            Font::with_name(ALT)
        } else {
            design::CODE
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Action {
    Panel,
    Numbers(bool),
    AutoMap(bool),
    Smooth(bool),
    Fade(u8),
    Font,
    Spacing,
    Colors,
    Imports,
    Full,
}
impl App {
    pub(super) fn appearance_event(&mut self, a: Action) -> Task<Msg> {
        let e = &mut self.explorer;
        let old = e.height();
        let p = &mut e.prefs;
        match a {
            Action::Numbers(v) => p.hide_numbers = !v,
            Action::AutoMap(v) => p.keep_map = !v,
            Action::Smooth(v) => p.instant_wheel = !v,
            Action::Panel => e.appearance = !e.appearance,
            Action::Fade(v) => p.fade = v.min(70),
            Action::Font => p.alternate = !p.alternate,
            Action::Colors => p.mono = !p.mono,
            Action::Spacing => {
                p.spacing = (p.spacing.min(2) + 1) % 3;
                let ratio = e.height() / old;
                e.code.offset.y *= ratio;
                e.browser.second.offset.y *= ratio;
                return Task::batch([
                    operation::scroll_to(SOURCE, e.code.offset),
                    operation::scroll_to(browser::SECOND, e.browser.second.offset),
                ]);
            }
            Action::Imports | Action::Full => {
                if matches!(a, Action::Imports) {
                    p.collapse = !p.collapse
                } else {
                    p.full = !p.full
                }
                return e.change_style(e.java_style);
            }
        }
        Task::none()
    }
    pub(crate) fn code_preferences(&self) -> iced::widget::Column<'_, Msg> {
        let e = &self.explorer;
        let zoom = e.browser.zoom;
        let size = CODE_SIZE as i8 + zoom;
        let toggle = |key, on, action: fn(bool) -> Action| {
            iced::widget::checkbox(on)
                .label(self.tr(key))
                .style(design::checkbox)
                .on_toggle(move |v| Msg::Explorer(Event::Appearance(action(v))))
        };
        let step = |label: &'static str, delta, ok: bool| {
            button(label)
                .style(design::secondary)
                .on_press_maybe(ok.then_some(browser::msg(browser::Action::Zoom(delta))))
        };
        iced::widget::column![
            row![
                text(self.tr("FontPixels")).width(Fill),
                step("−", -1, zoom > -3),
                text(size.to_string()).font(design::CODE),
                step("+", 1, zoom < 12),
                step(self.tr("DeviceToolsClear"), 0, zoom != 0)
            ]
            .spacing(8)
            .align_y(iced::Center),
            toggle("ShowNumbers", !e.prefs.hide_numbers, Action::Numbers),
            toggle("AutoMap", !e.prefs.keep_map, Action::AutoMap),
            toggle("SmoothWheel", !e.prefs.instant_wheel, Action::Smooth),
            iced::widget::checkbox(self.monitor.enabled)
                .label(self.tr("Performance"))
                .style(design::checkbox)
                .on_toggle(|_| Msg::Monitor),
            button(self.tr("ResetLayout"))
                .style(design::secondary)
                .on_press(Msg::Archive(archive::Action::Reset))
        ]
        .spacing(10)
    }
    pub(super) fn appearance_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let p = e.prefs;
        let item = |label: String, a, selected| {
            button(text(label).size(12))
                .padding([3, 7])
                .style(if selected {
                    button::primary
                } else {
                    design::secondary
                })
                .on_press(Msg::Explorer(Event::Appearance(a)))
        };
        let mut r = row![item(
            format!("Aa  {}", self.tr("CodeAppearance")),
            Action::Panel,
            e.appearance
        )]
        .spacing(5)
        .align_y(iced::Center);
        if e.renderer.pending.is_some() {
            r = r.push(text("Java …").size(12));
        }
        if e.appearance {
            r = r.push(item(
                if p.alternate {
                    ALT
                } else {
                    self.tr("CodeFont")
                }
                .into(),
                Action::Font,
                p.alternate,
            ));
            r = r
                .push(
                    text(format!(
                        "{} {}%",
                        self.tr("CodeOpacity"),
                        100 - p.fade.min(70)
                    ))
                    .size(12),
                )
                .push(
                    iced::widget::slider(30..=100, 100 - p.fade.min(70), |v| {
                        Msg::Explorer(Event::Appearance(Action::Fade(100 - v)))
                    })
                    .width(94),
                );
            for (label, d) in [
                ("−".into(), -1),
                (
                    ((if e.editor.is_some() {
                        EDIT_SIZE
                    } else {
                        CODE_SIZE
                    }) + e.browser.zoom as f32)
                        .to_string(),
                    0,
                ),
                ("+".into(), 1),
            ] {
                r = r.push(
                    button(text(label).size(12))
                        .padding([3, 7])
                        .style(design::secondary)
                        .on_press(browser::msg(browser::Action::Zoom(d))),
                )
            }
            r = r
                .push(item(
                    format!("{} +{}", self.tr("CodeSpacing"), p.spacing.min(2) * 3),
                    Action::Spacing,
                    p.spacing > 0,
                ))
                .push(item(self.tr("CodeMono").into(), Action::Colors, p.mono));
        }
        if e.java_map().is_some() {
            let n = e
                .java
                .as_ref()
                .map(|j| &j.source)
                .or_else(|| e.browser.other.as_ref().map(|o| &o.src))
                .unwrap()
                .text
                .lines()
                .skip_while(|s| s.starts_with("package "))
                .take_while(|s| s.starts_with("import "))
                .count();
            if n > 1 {
                r = r.push(item(
                    format!(
                        "{} {} ({n})",
                        if p.collapse { "▸" } else { "▾" },
                        self.tr("CodeImports")
                    ),
                    Action::Imports,
                    p.collapse,
                ));
            }
            if n > 0 || p.full {
                r = r.push(item(self.tr("CodeQualified").into(), Action::Full, p.full));
            }
        }
        r.wrap().into()
    }
}
// Expand explicit imports only. Preserve the JavaView line map and literal contents.
pub(super) fn expand(text: &mut String) {
    let paths: std::collections::HashMap<_, _> = text
        .lines()
        .filter_map(|l| {
            let path = l.strip_prefix("import ")?.strip_suffix(';')?;
            Some((path.rsplit_once('.')?.1, path))
        })
        .collect();
    if paths.is_empty() {
        return;
    }
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let mut pos = 0;
        if !line.starts_with("import ") && !line.starts_with("package ") {
            for (r, k) in syntax::identifiers(line, true) {
                if !(matches!(k, syntax::Kind::Type | syntax::Kind::Plain)
                    || k == syntax::Kind::Method && line[..r.start].trim_end().ends_with("new"))
                    || line[..r.start].ends_with('.')
                {
                    continue;
                }
                if let Some(path) = paths.get(&line[r.clone()]) {
                    out.push_str(&line[pos..r.start]);
                    out.push_str(path);
                    pos = r.end
                }
            }
        }
        out.push_str(&line[pos..]);
    }
    *text = out;
}
#[test]
fn qualify_preserves_mapping_and_literals() {
    let mut s = String::from(
        "package demo;\nimport a.List;\nimport b.Set;\nList x = new Set(); // List\nString y = \"Set\";\na.List z;\n",
    );
    expand(&mut s);
    assert!(s.contains("a.List x = new b.Set(); // List"), "{s}");
    assert!(s.contains("\"Set\";\na.List z;"));
    let src = Source::new(s).unwrap();
    let mut layout = layout::Layout {
        collapse: true,
        ..Default::default()
    };
    layout.build(&src, true);
    assert!(layout.rows.contains(&(3, false)));
    assert!(!layout.rows.contains(&(2, false)));
}
