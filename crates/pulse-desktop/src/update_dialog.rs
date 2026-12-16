use super::{App, BOLD, Msg, Website, design};
use iced::{
    Color, Element, Fill,
    widget::{button, column, container, opaque, row, space, stack, text},
};

impl App {
    pub(super) fn show_release(&self) -> bool {
        self.release.is_some() && !self.closing && self.running.is_none() && self.menu.is_none()
    }

    pub(super) fn answer_release(&mut self, yes: bool) -> Option<Website> {
        let release = self.release.take()?;
        if yes {
            return Some(Website::Releases);
        }
        if !self
            .session
            .as_ref()
            .is_some_and(|dir| release.dismiss(dir).is_ok())
        {
            self.status = self.tr("ReleaseSaveError").into();
        }
        None
    }

    pub(super) fn with_release_dialog<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        let Some(release) = self.release.as_ref().filter(|_| self.show_release()) else {
            return stack![base].into();
        };
        let panel = container(
            column![
                text(self.tr("ReleaseTitle")).size(24).font(BOLD),
                text(format!(
                    "PulseAPK   {}   →   {}",
                    env!("CARGO_PKG_VERSION"),
                    release.number()
                ))
                .size(18),
                text(self.tr("ReleaseAsk")),
                text(self.tr("ReleaseSkip")).size(14).style(design::muted),
                row![
                    space().width(Fill),
                    button(self.tr("ReleaseNo"))
                        .padding([9, 24])
                        .style(design::secondary)
                        .on_press(Msg::ReleaseAnswer(false)),
                    button(self.tr("ReleaseYes"))
                        .padding([9, 24])
                        .on_press(Msg::ReleaseAnswer(true))
                ]
                .spacing(12)
            ]
            .spacing(16),
        )
        .padding(26)
        .width(480)
        .style(design::panel);
        let overlay = container(panel).center(Fill).style(|_| container::Style {
            background: Some(Color::from_rgba(0., 0., 0., 0.62).into()),
            ..Default::default()
        });
        stack![base.map(|_| Msg::Blocked), opaque(overlay)].into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pulse_platform::updates::Update;
    fn offer(app: &mut App, tag: &str) {
        let response = serde_json::json!({"draft":false,"prerelease":false,"tag_name":tag,"html_url":"https://example.invalid"});
        let update = Update::from_response(
            response.to_string().as_bytes(),
            "3.0.0",
            app.session.as_deref(),
        );
        let _ = app.update(Msg::ReleaseChecked(update));
    }

    #[test]
    fn no_suppresses_only_through_declined_release_and_yes_uses_fixed_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.session = Some(dir.path().into());
        offer(&mut app, "v3.1.0");
        assert!(app.show_release());
        for (locale, _) in crate::i18n::LANGUAGES {
            app.settings.selected_language = locale.into();
            let _ = app.view();
        }
        let _ = app.update(Msg::ReleaseAnswer(false));
        assert!(!app.show_release());
        offer(&mut app, "3.1.0");
        assert!(!app.show_release());
        offer(&mut app, "v3.2.0");
        assert!(matches!(app.answer_release(true), Some(Website::Releases)));
        assert!(!app.show_release());
        assert!(app.answer_release(true).is_none());
        offer(&mut app, "v3.2.0");
        assert!(app.show_release());
    }

    #[test]
    fn prompt_waits_for_idle_and_reports_persistence_errors() {
        let mut app = App::new();
        app.session = None;
        app.menu = Some(0);
        offer(&mut app, "3.1.0");
        assert!(!app.show_release());
        app.menu = None;
        let (_, log) = tokio::sync::mpsc::channel(1);
        app.running = Some(crate::Running { log, stop: None });
        assert!(!app.show_release());
        app.running = None;
        assert!(app.show_release());
        assert!(app.answer_release(false).is_none());
        assert_eq!(app.status, app.tr("ReleaseSaveError"));
    }
}
