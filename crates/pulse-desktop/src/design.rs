use iced::widget::{button, container, svg};
use iced::{Border, Color, Font, Theme, color, font, theme::Palette};

pub const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..UI
};
pub const MEDIUM: Font = Font {
    weight: font::Weight::Semibold,
    ..UI
};

pub const THEMES: [&str; 7] = [
    "cyberpunk",
    "light_mode",
    "dracula",
    "nord",
    "github_dark",
    "one_dark",
    "dark_mode",
];
pub fn selected(mode: &str) -> Theme {
    match mode {
        "dracula" => Theme::Dracula,
        "nord" => Theme::Nord,
        "github_dark" => Theme::custom(
            "Midnight",
            Palette {
                background: color!(0x0d1117),
                text: color!(0xe6edf3),
                primary: color!(0x58a6ff),
                ..Palette::DARK
            },
        ),
        "one_dark" => Theme::custom(
            "Graphite",
            Palette {
                background: color!(0x282c34),
                text: color!(0xabb2bf),
                primary: color!(0xc678dd),
                ..Palette::DARK
            },
        ),
        "dark_mode" => Theme::custom(
            "Dark",
            Palette {
                background: color!(0x191c22),
                text: color!(0xe3e7ee),
                primary: color!(0x83b7ff),
                ..Palette::DARK
            },
        ),
        // The retired Darcula preference and unknown modes use the first Settings entry.
        _ => theme(mode == "light_mode"),
    }
}
pub fn theme(light: bool) -> Theme {
    let palette = if light {
        Palette {
            background: color!(0xf8f9fb),
            text: color!(0x202329),
            primary: color!(0x225fb8),
            ..Palette::LIGHT
        }
    } else {
        Palette {
            background: NIGHT,
            text: color!(0xf4f7ff),
            primary: color!(0x00d9ff),
            ..Palette::DARK
        }
    };
    Theme::custom(if light { "Light" } else { "Pulse Cyberpunk" }, palette)
}

const NIGHT: Color = color!(0x05070d);
const VIOLET: Color = color!(0xb292ff);
fn cyberpunk(t: &Theme) -> bool {
    t.palette().background == NIGHT
}

fn surface(t: &Theme, light: Color, dark: Color) -> Color {
    if t.extended_palette().is_dark {
        dark
    } else {
        light
    }
}
fn themed_surface(t: &Theme, light: Color, dark: Color, neon: Color) -> Color {
    if cyberpunk(t) {
        return neon;
    }
    if t.extended_palette().is_dark && t.palette().background != color!(0x191c22) {
        t.extended_palette().background.weak.color
    } else {
        surface(t, light, dark)
    }
}
pub fn dropdown(t: &Theme) -> iced::widget::overlay::menu::Style {
    let panel = popup(t);
    let mut menu = iced::widget::overlay::menu::default(t);
    menu.background = panel.background.unwrap_or(menu.background);
    menu.border = panel.border;
    menu.shadow = panel.shadow;
    menu
}
pub fn popup(t: &Theme) -> container::Style {
    let mut style = panel(t);
    style.border.radius = 8.into();
    style.shadow = iced::Shadow {
        color: Color::BLACK.scale_alpha(if t.extended_palette().is_dark {
            0.34
        } else {
            0.15
        }),
        offset: iced::Vector::new(0., 4.),
        blur_radius: 14.,
    };
    style
}
pub fn panel(t: &Theme) -> container::Style {
    container::Style::default()
        .background(themed_surface(
            t,
            Color::WHITE,
            color!(0x20232b),
            color!(0x0c101a),
        ))
        .border(Border::default().rounded(9).width(1).color(surface(
            t,
            color!(0xd4dae3),
            if cyberpunk(t) {
                color!(0x1c2a40)
            } else {
                color!(0x343945)
            },
        )))
}
pub fn rail(t: &Theme) -> container::Style {
    container::Style::default().background(themed_surface(
        t,
        color!(0xeff1f5),
        color!(0x22262f),
        color!(0x080b12),
    ))
}
pub fn console(t: &Theme) -> container::Style {
    panel(t)
        .background(surface(t, color!(0xf0fbff), color!(0x03060b)))
        .color(surface(t, color!(0x006e3a), color!(0x39ff88)))
}
pub fn highlight(t: &Theme) -> Color {
    if cyberpunk(t) {
        VIOLET
    } else {
        surface(t, color!(0x265eb6), t.palette().primary)
    }
}

pub fn nav(t: &Theme, status: button::Status, active: bool) -> button::Style {
    let mut style = button::text(t, status);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let palette = t.palette();
    if cyberpunk(t) {
        let (bg, edge, fg) = if active {
            (color!(0x20104a), color!(0x7a2cff), palette.text)
        } else if hovered {
            (color!(0x17132f), VIOLET, VIOLET)
        } else {
            (
                color!(0x0a2636),
                palette.primary.scale_alpha(0.68),
                palette.primary,
            )
        };
        style.background = Some(bg.into());
        style.text_color = fg;
        style.border = Border::default().rounded(8).width(1).color(edge);
        return style;
    }
    style.background = if active {
        Some(palette.primary.scale_alpha(0.16).into())
    } else if hovered {
        Some(palette.text.scale_alpha(0.07).into())
    } else {
        None
    };
    style.text_color = if active { highlight(t) } else { palette.text };
    style.border = Border::default().rounded(6);
    style
}
pub fn support(t: &Theme, status: button::Status) -> button::Style {
    let mut style = nav(t, status, false);
    style.text_color = highlight(t);
    style.border.color = highlight(t);
    style
}

pub const DECODE: &str = "M4 15v5h16v-5 M12 3v12 M7 10l5 5 5-5";
pub const BUILD: &str = "M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5 M12 12v10 M8 4.3l9 5";
pub const SIGN: &str = "M3 21l5-1L21 7l-4-4L4 16z M14 6l4 4 M12 21h9";
pub const REPORT: &str = "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6 M7 11v1 M10 8v4 M13 10v2";
pub const PHONE: &str = "M7 2h10q2 0 2 2v16q0 2-2 2H7q-2 0-2-2V4q0-2 2-2 M11 18h2";
pub const SETTINGS: &str = "M3 7h3m5 0h10 M3 17h10m5 0h3 M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0 M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0";
pub const INFO: &str = "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 11v5 M12 7.5v.5";
pub const TERMINAL: &str = "M4 6l6 6-6 6 M12 18h8";

pub fn icon<'a>(d: &'static str) -> svg::Svg<'a> {
    let bytes = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{d}" stroke="black" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.75"/></svg>"#
    );
    svg(svg::Handle::from_memory(bytes.into_bytes()))
        .width(19)
        .height(19)
        .style(|t: &Theme, _| svg::Style {
            color: Some(t.palette().text),
        })
}

// The generic monospace family can resolve to thin Courier New on Windows.
pub const CODE: Font = if cfg!(windows) {
    Font::with_name("Consolas")
} else {
    Font::MONOSPACE
};

pub fn directive(t: &Theme) -> Color {
    if cfg!(windows) && t.extended_palette().is_dark {
        color!(0xd0baff)
    } else {
        highlight(t)
    }
}

#[cfg(target_os = "macos")]
pub const UI: Font = Font::with_name("Helvetica Neue");
#[cfg(target_os = "windows")]
pub const UI: Font = Font::with_name("Segoe UI");
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub const UI: Font = Font::DEFAULT;

pub fn secondary(t: &Theme, status: button::Status) -> button::Style {
    let mut style = button::secondary(t, status);
    if cyberpunk(t) {
        let (bg, edge, fg) = match status {
            button::Status::Hovered | button::Status::Pressed => {
                (color!(0x123348), t.palette().primary, t.palette().primary)
            }
            button::Status::Active => (color!(0x101b2a), color!(0x2b415b), t.palette().text),
            button::Status::Disabled => (color!(0x10141f), color!(0x202938), color!(0x828da2)),
        };
        style.background = Some(bg.into());
        style.text_color = fg;
        style.border = Border::default().rounded(6).width(1).color(edge);
        return style;
    }
    let (bg, fg) = match status {
        button::Status::Hovered | button::Status::Pressed => (
            surface(t, color!(0xcbd6dd), color!(0x494d53)),
            t.palette().text,
        ),
        button::Status::Active => (
            surface(t, color!(0xe9edf4), color!(0x303641)),
            t.palette().text,
        ),
        button::Status::Disabled => (
            surface(t, color!(0xeef1f4), color!(0x27292c)),
            t.extended_palette().secondary.base.color,
        ),
    };
    style.background = Some(bg.into());
    style.text_color = fg;
    style.border =
        Border::default()
            .rounded(6)
            .width(1)
            .color(surface(t, color!(0xd2d8e1), color!(0x454e5b)));
    style
}

pub fn input(
    t: &Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    use iced::widget::text_input;
    let mut style = text_input::default(t, status);
    style.border.radius = 6.into();
    if status == text_input::Status::Active {
        style.border.color = surface(t, color!(0xcad1d9), color!(0x46494f));
    }
    style.placeholder = surface(t, color!(0x606976), color!(0x9ba2ac));
    style
}
pub fn muted(t: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(surface(t, color!(0x54616d), color!(0xaab1bb))),
    }
}

pub fn checkbox(
    t: &Theme,
    status: iced::widget::checkbox::Status,
) -> iced::widget::checkbox::Style {
    use iced::widget::checkbox;
    let mut style = checkbox::primary(t, status);
    if matches!(status, checkbox::Status::Active { is_checked: false }) {
        style.border.color = surface(t, color!(0x687c90), color!(0x7489a6));
    }
    style
}

pub const CLOSE: &str = "M6 6l12 12M18 6L6 18";
pub const FULL: &str = "M3 9V3h6M15 3h6v6M3 15v6h6M15 21h6v-6";
pub const EXIT: &str = "M3 9h6V3M15 3v6h6M3 15h6v6M15 21v-6h6";
pub const LINE_ICON: &str = "M4 5h16M4 19h16M12 12h8M3 12h6M6 9l3 3-3 3";
pub const REPLACE: &str = "M4 7h15M16 4l3 3-3 3M20 17H5M8 14l-3 3 3 3";
pub const RAIL: &str = "M4 3h16a1 1 0 011 1v16a1 1 0 01-1 1H4a1 1 0 01-1-1V4a1 1 0 011-1M9 3v18";
pub const OPEN_FILE: &str = "M3 18V5h7l2 3h9v3M3 19l3-8h16l-3 8z";
pub const SUMMARY: &str = "M12 2L2 7v10l10 5 10-5V7L12 2zM2 7l10 5 10-5M12 12v10M7 5l10 5";
pub fn tool(
    d: &'static str,
    label: impl Into<String>,
    action: Option<super::Msg>,
) -> iced::Element<'static, super::Msg> {
    iced::widget::tooltip(
        button(icon(d))
            .padding(5)
            .style(button::text)
            .on_press_maybe(action),
        container(iced::widget::text(label.into()).size(13))
            .style(panel)
            .padding(7),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}
pub const DUP: &str = "M8 8h13v13H8zM16 5V3H3v13h2";

pub fn code_tab(
    t: &Theme,
    active: bool,
    hover: bool,
    dragging: bool,
    target: bool,
) -> container::Style {
    let accent = t.palette().primary;
    let mut style = container::Style::default()
        .background(if active {
            surface(t, Color::WHITE, color!(0x323c4e))
        } else if hover || target {
            surface(t, color!(0xe9f0fa), color!(0x151d2b))
        } else {
            surface(t, color!(0xf2f5fa), color!(0x22262f))
        })
        .border(
            Border::default()
                .rounded(7)
                .width(if target { 2. } else { 1. })
                .color(if target {
                    accent
                } else if active {
                    accent.scale_alpha(0.48)
                } else {
                    t.palette().text.scale_alpha(0.12)
                }),
        )
        .color(t.palette().text.scale_alpha(if dragging {
            0.52
        } else if hover || active {
            1.
        } else {
            0.76
        }));
    if active {
        style = style.shadow(iced::Shadow {
            color: Color::BLACK.scale_alpha(if t.extended_palette().is_dark {
                0.38
            } else {
                0.13
            }),
            offset: iced::Vector::new(0., 2.),
            blur_radius: 4.,
        });
    }
    style
}

pub const PIN: &str = "M7 3h10l-2 8 4 4H5l4-4zM12 15v6";
pub const UNPIN: &str = "M3 3l18 18M10 3h7l-2 7M8 8l1 3-4 4h10M12 15v6";
pub const SWAP: &str = "M4 7h16l-4-4M20 17H4l4 4";
pub const SEARCH: &str = "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6";
pub const OPTIONS: &str = "M3 7h4M11 7h10M7 5h4v4H7zM3 17h10M17 17h4M13 15h4v4h-4z";
pub fn toolbar(t: &Theme) -> container::Style {
    container::Style::default()
        .background(surface(t, color!(0xeff2f6), color!(0x252931)))
        .border(Border::default().rounded(5))
}
pub fn segment(t: &Theme, status: button::Status) -> button::Style {
    let mut style = secondary(t, status);
    style.background = Some(surface(t, color!(0xdceaff), color!(0x324969)).into());
    style.text_color = surface(t, color!(0x124c99), color!(0xe1edff));
    style.border = Border::default()
        .rounded(5)
        .width(1)
        .color(t.palette().primary.scale_alpha(0.5));
    style
}

#[test]
fn themes_have_distinct_backgrounds_and_safe_fallback() {
    for (i, name) in THEMES.iter().enumerate() {
        let t = selected(name);
        assert_eq!(t.extended_palette().is_dark, i != 1);
        for old in &THEMES[..i] {
            assert_ne!(t.palette().background, selected(old).palette().background);
        }
    }
    assert_eq!(
        selected("unknown").palette().background,
        theme(false).palette().background
    );
}

#[test]
fn cyberpunk_is_default_and_replaces_the_retired_theme() {
    let settings = pulse_core::Settings::default();
    assert_eq!(settings.theme_mode, THEMES[0]);
    for mode in [THEMES[0], "darcula", "unknown"] {
        let theme = selected(mode);
        assert_eq!(theme.palette().primary, color!(0x00d9ff));
        assert_eq!(highlight(&theme), VIOLET);
        assert_eq!(theme.palette().background, NIGHT);
        assert_ne!(
            nav(&theme, button::Status::Active, true).background,
            nav(&theme, button::Status::Active, false).background
        );
    }
    assert_eq!(selected("dark_mode").palette().background, color!(0x191c22));
}
