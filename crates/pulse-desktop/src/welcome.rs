use super::*;
use iced::widget::{column, row, tooltip};

impl App {
    pub(super) fn open_apk_prompt(&self) -> Element<'_, Msg> {
        button(
            row![
                design::icon(design::OPEN_FILE),
                text(self.tr("DropApk")).width(Fill),
                text(self.command_hint("OpenApk")).font(MEDIUM)
            ]
            .spacing(12)
            .align_y(iced::Center),
        )
        .width(Fill)
        .padding(15)
        .style(design::secondary)
        .on_press_maybe(
            self.running
                .is_none()
                .then_some(Msg::Shortcut(navigation::Action::Open)),
        )
        .into()
    }
    pub(super) fn welcome(&self) -> Element<'_, Msg> {
        let key = self.keys.chord("O");
        let open = Msg::Shortcut(navigation::Action::Open);
        let hero = button(
            container(
                column![
                    design::icon("M12 15V3m-5 5 5-5 5 5M4 13v6a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6")
                        .width(38)
                        .height(38),
                    text(self.tr("DropApk")).font(MEDIUM).size(19),
                    text(format!("{}   ·   {key}", self.tr("OpenApk"))).size(14)
                ]
                .spacing(10)
                .align_x(iced::Center),
            )
            .center_x(Fill)
            .padding(27),
        )
        .width(Fill)
        .padding(0)
        .style(design::secondary)
        .on_press_maybe(self.running.is_none().then_some(open));
        let mut body = column![
            hero,
            row![
                button(self.tr("OpenDecoded"))
                    .style(button::text)
                    .on_press(Msg::Shortcut(navigation::Action::Folder)),
                button(self.tr("MenuSettings"))
                    .style(button::text)
                    .on_press(Msg::Page(Tool(Job::Check))),
                button(self.tr("CommandPalette"))
                    .style(button::text)
                    .on_press(palette::open(palette::Mode::Commands)),
                button(self.tr("Shortcuts"))
                    .style(button::text)
                    .on_press(palette::open(palette::Mode::Shortcuts))
            ]
            .wrap()
        ]
        .spacing(12);
        if !self.recent_apks.is_empty() {
            let mut files = column![
                row![
                    text(self.tr("RecentApks"))
                        .font(MEDIUM)
                        .size(17)
                        .width(Fill),
                    button("•••")
                        .style(button::text)
                        .on_press(palette::open(palette::Mode::Recent))
                ]
                .align_y(iced::Center)
            ]
            .spacing(4);
            for path in &self.recent_apks {
                let file = std::path::Path::new(path);
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let folder = file.parent().unwrap_or_else(|| std::path::Path::new(""));
                let entry = button(
                    row![
                        design::icon(design::OPEN_FILE),
                        column![
                            text(explorer::short(&name, 62)).font(MEDIUM).size(15),
                            text(explorer::short(&folder.display().to_string(), 78))
                                .size(12)
                                .style(design::muted)
                        ]
                        .width(Fill),
                        text("↗")
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                )
                .width(Fill)
                .padding(9)
                .style(button::text)
                .on_press_maybe(
                    self.running
                        .is_none()
                        .then(|| Msg::Dropped(file.to_owned())),
                );
                files = files.push(tooltip(
                    entry,
                    container(text(path).size(12))
                        .padding(6)
                        .style(design::panel),
                    tooltip::Position::Top,
                ));
            }
            body = body.push(
                container(files)
                    .padding(16)
                    .width(Fill)
                    .style(design::panel),
            )
        }
        container(container(body).max_width(760).width(Fill))
            .center_x(Fill)
            .padding(10)
            .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn welcome_and_shortcut_search() {
        let mut app = App::new();
        app.recent_apks.push("тест/example.apk".into());
        let _ = app.view();
        let f1 = navigation::shortcut(
            iced::keyboard::Key::Named(iced::keyboard::key::Named::F1),
            iced::keyboard::Modifiers::default(),
        )
        .unwrap();
        let _ = app.update(f1);
        assert!(app.palette.is_some());
        let _ = app.palette_event(palette::Action::Query("F11".into()));
        let _ = app.view();
        let _ = app.palette_event(palette::Action::Cancel);
        assert!(app.palette.is_none());
    }
}
