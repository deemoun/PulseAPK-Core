use super::*;
use iced::widget::column;

impl App {
    pub(super) fn patch_controls(&self) -> Column<'_, Msg> {
        let idle = self.running.is_none();
        let p = &self.patch;
        let supported = self.script_support == Some(true);
        let enabled = supported && self.settings.fixture_scripts;
        let scripted = p.mode != PatchMode::Version;
        let check = |label, value, available, msg: fn(bool) -> Msg| {
            checkbox(value)
                .style(design::checkbox)
                .label(self.tr(label))
                .on_toggle_maybe((idle && available).then_some(msg))
        };
        let field = |title: &'static str,
                     hint: &'static str,
                     value: &str,
                     available,
                     msg: fn(String) -> Msg| {
            column![
                text(title).size(13).font(MEDIUM),
                text_input(hint, value)
                    .style(design::input)
                    .padding(8)
                    .on_input_maybe((idle && available).then_some(msg))
            ]
            .spacing(5)
            .width(Fill)
        };
        let manifest = row![
            field(
                "versionCode",
                if p.keep_code {
                    self.tr("Unchanged")
                } else {
                    "+1"
                },
                if p.keep_code { "" } else { &p.code },
                !p.keep_code,
                Msg::PatchCode
            ),
            field(
                "versionName",
                self.tr("Unchanged"),
                &p.version,
                true,
                Msg::PatchVersion
            ),
            field(
                self.tr("PatchLabel"),
                self.tr("Unchanged"),
                &p.label,
                true,
                Msg::PatchLabel
            )
        ]
        .spacing(12);
        let mut choices = row![
            check("KeepCode", p.keep_code, true, Msg::KeepCode),
            check("DecodeResources", p.resources, true, Msg::PatchResources),
            check(
                "DecodeSources",
                p.sources || scripted,
                !scripted,
                Msg::PatchSources
            )
        ]
        .spacing(16);
        if p.sources || scripted {
            choices = choices.push(check(
                "PatchDexPreserveUnmodifiedSecondary",
                p.preserve_secondary || !p.sources,
                p.sources,
                Msg::PreserveSecondary,
            ));
        }
        let mut panel = column![
            manifest,
            choices.wrap(),
            text("Frida Gadget").size(16).font(MEDIUM),
            check("FixtureScripts", enabled, supported, Msg::FixtureScripts),
            text(self.tr(if supported {
                "FixtureGadget"
            } else if self.apk.is_empty() {
                "DropApk"
            } else if self.script_support.is_none() {
                "CheckingApk"
            } else {
                "ScriptUnavailable"
            }))
            .size(13)
            .style(design::muted),
        ]
        .spacing(10);
        let mode = |label, selected, msg| {
            button(text(self.tr(label)).size(14))
                .padding([8, 12])
                .style(move |t, status| {
                    if !enabled {
                        button::secondary(t, status)
                    } else {
                        design::nav(t, status, selected)
                    }
                })
                .on_press_maybe((idle && enabled).then_some(msg))
        };
        panel = panel.push(
            row![
                mode("NoScript", !scripted, Msg::PatchMode(PatchMode::Version)),
                mode(
                    "HelloScript",
                    p.mode == PatchMode::Hello,
                    Msg::PatchMode(PatchMode::Hello)
                ),
                mode(
                    "AttachScript",
                    matches!(p.mode, PatchMode::File(_)),
                    Msg::PickScript
                )
            ]
            .spacing(8)
            .wrap(),
        );
        if self.patch.mode == PatchMode::Hello {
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
        if let PatchMode::File(path) = &self.patch.mode {
            panel = panel.push(
                text(path.display().to_string())
                    .font(Font::MONOSPACE)
                    .size(13),
            );
        }
        if scripted {
            panel = panel.push(text(self.tr("ScriptHint")).size(13));
        }
        panel
    }

    pub(super) fn patch_preview(&self) -> Column<'_, Msg> {
        let p = &self.patch;
        let dex = if !p.sources && p.mode == PatchMode::Version {
            "KeepDex"
        } else if !p.sources || p.preserve_secondary {
            "PrimaryDex"
        } else {
            "AllDex"
        };
        let mut preview = column![
            text(self.tr("PatchPreviewHeader")).size(15).font(MEDIUM),
            text(self.tr(dex)).size(13)
        ]
        .spacing(4);
        if !self.folder.is_empty() {
            let name = if self.patch_name.trim().is_empty() {
                "patched.apk"
            } else {
                self.patch_name.trim()
            };
            if let Ok(name) = pulse_workflows::build::file_name(name) {
                let path = PathBuf::from(&self.folder);
                preview = preview.push(text(path.join(&name).display().to_string()).size(13));
                if self.settings.sign_apk {
                    let signed = format!("{}_signed.apk", name.strip_suffix(".apk").unwrap());
                    preview = preview.push(text(path.join(signed).display().to_string()).size(13));
                }
            }
        }
        preview
    }
}
