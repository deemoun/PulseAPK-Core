use super::*;
use iced::widget::{column, radio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Signing {
    Local,
    Custom,
    Shared,
    Java,
}

impl Signing {
    fn from_settings(s: &Settings) -> Self {
        if s.custom_keystore.is_some() {
            Self::Custom
        } else if s.use_uber_debug_key {
            Self::Shared
        } else if s.use_uber_signer {
            Self::Java
        } else {
            Self::Local
        }
    }

    pub(super) fn apply(self, s: &mut Settings) {
        s.use_uber_signer = self == Self::Java;
        s.use_uber_debug_key = self == Self::Shared;
        if self == Self::Custom {
            s.custom_keystore.get_or_insert_with(Default::default);
        } else {
            s.custom_keystore = None;
        }
    }
}

impl App {
    pub(super) fn settings_view<'a>(&'a self) -> Column<'a, Msg> {
        let idle = self.running.is_none();
        let s = &self.settings;
        let themes = [
            "Pulse Cyberpunk",
            self.tr("ThemeModeLight"),
            "Dracula",
            "Nord",
            "Midnight",
            "Graphite",
            self.tr("ThemeModeDark"),
        ];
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
                .menu_style(design::dropdown)
                .width(Fill)
                .padding(9)
            ]
            .spacing(6)
            .width(Fill),
            column![
                text(self.tr("ThemeLabel")).size(14),
                pick_list(
                    themes,
                    Some(
                        themes[design::THEMES
                            .iter()
                            .position(|m| *m == s.theme_mode)
                            .unwrap_or(0)]
                    ),
                    move |v| Msg::SetTheme(
                        design::THEMES[themes.iter().position(|label| *label == v).unwrap_or(0)]
                    )
                )
                .menu_style(design::dropdown)
                .width(Fill)
                .padding(9)
            ]
            .spacing(6)
            .width(Fill)
        ]
        .spacing(18);
        let hint = |key| text(self.tr(key)).size(13).style(design::muted);
        let download = |label, field, path: &'a str, caption, tool| {
            row![
                self.field(label, field, path),
                button(self.tr(caption))
                    .padding(9)
                    .style(design::secondary)
                    .on_press_maybe(idle.then_some(Msg::Install(tool)))
            ]
            .spacing(10)
            .align_y(iced::Center)
        };
        use pulse_core::DexMode;
        let modes = [
            ("Auto", DexMode::Auto),
            ("Fast", DexMode::Fast),
            ("Balanced", DexMode::Balanced),
            ("LowMemory", DexMode::LowMemory),
        ];
        let mut decode = column![
            text(self.tr("DexBuildMode")).size(14),
            row(modes.into_iter().map(|(name, mode)| radio(
                name,
                mode,
                Some(s.dex_mode),
                Msg::DexMode
            )
            .size(16)
            .text_size(14)
            .into()))
            .spacing(14)
            .wrap(),
            hint("DexModeHelp"),
            checkbox(s.use_apktool)
                .style(design::checkbox)
                .label("Apktool (Java)")
                .on_toggle_maybe(idle.then_some(Msg::Apktool)),
            hint("DecodeHelp")
        ]
        .spacing(8);
        if s.use_apktool {
            decode = decode.push(download(
                "ApktoolPath",
                Field::Apktool,
                &s.apktool_path,
                "DownloadApktoolButton",
                Download::Apktool,
            ));
        }
        let current = Signing::from_settings(s);
        let mut signing = column![hint("SigningHelp")].spacing(12);
        for (mode, label, help) in [
            (Signing::Local, self.tr("LocalKey"), "LocalHelp"),
            (Signing::Custom, self.tr("CustomKey"), "CustomHelp"),
            (Signing::Shared, self.tr("UberDebugKey"), "SharedDebug"),
            (Signing::Java, "Uber APK Signer (Java)", "JavaSignerHelp"),
        ] {
            signing = signing.push(
                column![
                    radio(label, mode, Some(current), Msg::Signing)
                        .size(17)
                        .spacing(9)
                        .text_size(15),
                    container(hint(help)).padding(iced::Padding::default().left(26))
                ]
                .spacing(3),
            );
        }
        if let Some(k) = &s.custom_keystore {
            signing = signing
                .push(self.field("StorePath", Field::Keystore, &k.path))
                .push(
                    column![
                        text(self.tr("StoreAlias")).size(13),
                        self.clearable("", &k.alias)
                            .style(design::input)
                            .padding(9)
                            .on_input_maybe(idle.then_some(Msg::Alias))
                    ]
                    .spacing(5),
                )
                .push(
                    row![
                        column![
                            text(self.tr("StorePassword")).size(13),
                            self.clearable("", k.store_password.expose())
                                .secure(true)
                                .padding(9)
                                .style(design::input)
                                .on_input_maybe(
                                    idle.then_some(|v: String| Msg::StorePassword(v.into()))
                                )
                        ]
                        .spacing(5)
                        .width(Fill),
                        column![
                            text(self.tr("KeyPassword")).size(13),
                            self.clearable("", k.key_password.expose())
                                .secure(true)
                                .padding(9)
                                .style(design::input)
                                .on_input_maybe(
                                    idle.then_some(|v: String| Msg::KeyPassword(v.into()))
                                )
                        ]
                        .spacing(5)
                        .width(Fill)
                    ]
                    .spacing(10),
                )
                .push(text(self.tr("KeyHint")).size(13).style(design::muted));
        }
        if s.use_uber_debug_key {
            signing = signing.push(hint("UberImport"));
        }
        if s.use_uber_signer || s.use_uber_debug_key {
            signing = signing.push(download(
                "UbersignPath",
                Field::Signer,
                &s.ubersign_path,
                "DownloadUbersignerButton",
                Download::Signer,
            ));
        }
        let java = column![
            hint("JavaHelp"),
            row![
                self.field("Java", Field::Java, &s.java_path),
                button(self.tr("GetJava"))
                    .padding(9)
                    .style(design::secondary)
                    .on_press(Msg::Website(Website::Java))
            ]
            .spacing(10)
            .align_y(iced::Center)
        ]
        .spacing(9);
        let mut tools = column![hint("FridaHelp")].spacing(9);
        tools = tools.push(
            checkbox(s.frida_diagnostics)
                .style(design::checkbox)
                .label(self.tr("FridaDiagnostics"))
                .on_toggle_maybe(idle.then_some(Msg::FridaDiagnostics)),
        );
        if s.frida_diagnostics {
            #[cfg(feature = "frida-local-sdk")]
            let status = format!("Frida Core {}", frida::Frida::version());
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
            hint("DeviceHelp"),
            checkbox(s.is_device_tools_enabled)
                .style(design::checkbox)
                .label(self.tr("DeviceToolsHeader"))
                .on_toggle_maybe(idle.then_some(Msg::Devices))
        ]
        .spacing(12);
        if s.is_device_tools_enabled {
            if self.script_support == Some(true) {
                devices = devices.push(
                    checkbox(s.frida_fixture_debug)
                        .style(design::checkbox)
                        .label(self.tr("FixtureDebug"))
                        .on_toggle_maybe(idle.then_some(Msg::FixtureEnabled)),
                );
            }
            devices = devices.push(
                row![
                    self.field("DeviceToolsAdbPath", Field::Adb, &s.adb_path),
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
            section("CodeAppearance", self.code_preferences()),
            section("Shortcuts", self.bindings()),
            section("DecodeHeading", decode),
            section("SigningHeading", signing),
            section("Java", java),
            section("Android Debug Bridge", devices),
            section("Frida Core SDK", tools)
        ]
        .spacing(14)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_about_render_in_every_locale() {
        let mut app = App::new();
        app.settings = Settings {
            use_apktool: true,
            is_device_tools_enabled: true,
            frida_diagnostics: true,
            ..Default::default()
        };
        for (language, _) in i18n::LANGUAGES {
            app.settings.selected_language = language.to_owned();
            app.page = Tool(Job::Check);
            for mode in [
                Signing::Local,
                Signing::Java,
                Signing::Shared,
                Signing::Custom,
                Signing::Local,
            ] {
                let _ = app.update(Msg::Signing(mode));
                assert_eq!(Signing::from_settings(&app.settings), mode);
                let _ = app.view();
            }
            app.page = About;
            let _ = app.view();
        }
    }
}
