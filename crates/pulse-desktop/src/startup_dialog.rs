use super::{App, BOLD, Msg, Website, design};
use iced::{
    Color, Element, Fill,
    widget::{button, column, container, opaque, row, space, stack, text},
};

use pulse_platform::updates::Update;
use std::{fs, path::Path};

const SUPPORT_MARKER: &str = "support-prompt-answered";

#[derive(Debug)]
pub(super) enum Prompt {
    Release(Update),
    Support,
}

impl App {
    // The startup check resolves once, including when GitHub is offline.
    // Offer only one dialog per launch, with releases taking priority.
    pub(super) fn choose_prompt(&mut self, update: Option<Update>) {
        self.prompt = match update {
            Some(release) => Some(Prompt::Release(release)),
            None if self
                .session
                .as_ref()
                .is_some_and(|dir| matches!(dir.join(SUPPORT_MARKER).try_exists(), Ok(false))) =>
            {
                Some(Prompt::Support)
            }
            None => None,
        };
    }

    pub(super) fn show_prompt(&self) -> bool {
        self.prompt.is_some() && !self.closing && self.running.is_none() && self.menu.is_none()
    }

    pub(super) fn answer_prompt(&mut self, yes: bool) -> Option<Website> {
        let prompt = self.prompt.take()?;
        if yes && matches!(prompt, Prompt::Release(_)) {
            return Some(Website::Releases);
        }
        let save = |dir: &Path| match &prompt {
            Prompt::Release(release) => release.dismiss(dir),
            Prompt::Support => {
                fs::create_dir_all(dir)?;
                fs::write(dir.join(SUPPORT_MARKER), b"")
            }
        };
        if !self.session.as_deref().is_some_and(|dir| save(dir).is_ok()) {
            self.status = self.tr("ReleaseSaveError").into();
        }
        yes.then_some(Website::Support)
    }

    pub(super) fn with_startup_dialog<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        if let Some(state) = &self.import {
            return self.import_overlay(state, base);
        }
        let base = self.feedback(base);
        if self.context_open() {
            return self.code_context(base);
        }
        if self.palette.is_some() {
            return self.palette_view(base);
        }
        if self.work_prompt() {
            return self.work_dialog(base);
        }
        let Some(prompt) = self.prompt.as_ref().filter(|_| self.show_prompt()) else {
            return stack![base].into();
        };
        let content = match prompt {
            Prompt::Release(release) => column![
                text(self.tr("ReleaseTitle")).size(24).font(BOLD),
                text(format!(
                    "PulseAPK   {}   →   {}",
                    env!("CARGO_PKG_VERSION"),
                    release.number()
                ))
                .size(18),
                text(self.tr("ReleaseAsk")),
                text(self.tr("ReleaseSkip")).size(14).style(design::muted)
            ],
            Prompt::Support => column![
                text(self.tr("DonateTitle")).size(24).font(BOLD),
                text(self.tr("DonateIntro")),
                text(self.tr("DonateAsk")).font(super::MEDIUM),
                text(self.tr("DonateHint")).size(14).style(design::muted)
            ],
        };
        let actions = row![
            space().width(Fill),
            button(self.tr("ReleaseNo"))
                .padding([9, 24])
                .style(design::secondary)
                .on_press(Msg::PromptAnswer(false)),
            button(self.tr("ReleaseYes"))
                .padding([9, 24])
                .on_press(Msg::PromptAnswer(true))
        ]
        .spacing(12);
        let panel = container(content.push(actions).spacing(16))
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

    #[test]
    fn support_answers_are_permanent_and_do_not_hide_updates() {
        for yes in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = App::new();
            app.session = Some(dir.path().into());
            let _ = app.update(Msg::ReleaseChecked(None));
            assert!(matches!(app.prompt, Some(Prompt::Support)));
            for (locale, _) in crate::i18n::LANGUAGES {
                app.settings.selected_language = locale.into();
                let _ = app.view();
            }
            let site = app.answer_prompt(yes);
            assert!(matches!(
                (yes, site),
                (true, Some(Website::Support)) | (false, None)
            ));
            assert!(app.answer_prompt(true).is_none());
            let mut next = App::new();
            next.session = app.session.clone();
            let _ = next.update(Msg::ReleaseChecked(None));
            assert!(!next.show_prompt());
            offer(&mut next, "v4.0.0");
            assert!(matches!(next.prompt, Some(Prompt::Release(_))));
        }
    }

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
        assert!(app.show_prompt());
        for (locale, _) in crate::i18n::LANGUAGES {
            app.settings.selected_language = locale.into();
            let _ = app.view();
        }
        let _ = app.update(Msg::PromptAnswer(false));
        assert!(!app.show_prompt());
        offer(&mut app, "3.1.0");
        assert!(matches!(app.prompt, Some(Prompt::Support)));
        assert!(app.answer_prompt(false).is_none());
        offer(&mut app, "v3.2.0");
        assert!(matches!(app.answer_prompt(true), Some(Website::Releases)));
        assert!(!app.show_prompt());
        assert!(app.answer_prompt(true).is_none());
        offer(&mut app, "v3.2.0");
        assert!(app.show_prompt());
    }

    #[test]
    fn prompt_waits_for_idle_and_reports_persistence_errors() {
        let mut app = App::new();
        app.session = None;
        app.menu = Some(0);
        offer(&mut app, "3.1.0");
        assert!(!app.show_prompt());
        app.menu = None;
        let (_, log) = tokio::sync::mpsc::channel(1);
        app.running = Some(crate::Running::new(log, None));
        assert!(!app.show_prompt());
        app.running = None;
        assert!(app.show_prompt());
        assert!(app.answer_prompt(false).is_none());
        assert_eq!(app.status, app.tr("ReleaseSaveError"));
    }
}
