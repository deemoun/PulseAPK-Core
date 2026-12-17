use super::*;
use iced::widget::column;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Dock {
    pub right: bool,
    pub auto_hide: bool,
    pub hidden: bool,
}
#[derive(Debug, Clone, Copy)]
pub(crate) enum Action {
    Show,
    Pin,
    Move,
    Search,
    Options,
}
pub(crate) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Studio(a))
}
impl Explorer {
    pub(crate) fn dock_hidden(&self) -> bool {
        self.dock.hidden
    }
    pub(crate) fn dock_animating(&self) -> bool {
        self.motion.is_some()
    }
    fn fraction(&self) -> f32 {
        let end = if self.dock.hidden { 0. } else { 1. };
        if let Some((start, from)) = self.motion {
            let t = (start.elapsed().as_secs_f32() / 0.16).min(1.);
            return from + (end - from) * t * t * (3. - 2. * t);
        }
        end
    }
    pub(crate) fn animate_dock(&mut self, was_hidden: bool) {
        if self.dock.hidden != was_hidden {
            self.dock.hidden = was_hidden;
            let from = self.fraction();
            self.dock.hidden = !was_hidden;
            self.motion = Some((std::time::Instant::now(), from));
        } else if self
            .motion
            .is_some_and(|(s, _)| s.elapsed().as_millis() >= 160)
        {
            self.motion = None;
        }
    }

    pub(super) fn studio(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::Show => {
                self.work.full = false;
                self.dock.hidden = !self.dock.hidden
            }
            Action::Move => self.dock.right = !self.dock.right,
            Action::Pin => self.dock.auto_hide = !self.dock.auto_hide,
            Action::Search => {
                self.work.full = false;
                self.global = !self.global;
                if self.global {
                    self.dock.hidden = false;
                    return operation::focus("global-search");
                }
            }
            Action::Options => self.options_open = !self.options_open,
        }
        Task::none()
    }
}
impl App {
    pub(super) fn dock_panel<'a>(
        &'a self,
        side: Element<'a, Msg>,
        editor: Element<'a, Msg>,
    ) -> Element<'a, Msg> {
        let e = &self.explorer;
        if e.dock.hidden && !e.dock_animating() {
            return editor;
        }
        let pin = if e.dock.auto_hide {
            design::PIN
        } else {
            design::UNPIN
        };
        let handle = iced::widget::tooltip(
            Element::new(strip::Strip::Handle(e.dock.right)),
            container(text(self.tr("MoveDock")).size(12))
                .padding(5)
                .style(design::panel),
            iced::widget::tooltip::Position::Bottom,
        );
        let header = row![
            handle,
            design::tool(design::SWAP, self.tr("MoveDock"), Some(msg(Action::Move))),
            design::tool(
                pin,
                self.tr(if e.dock.auto_hide {
                    "PinDock"
                } else {
                    "UnpinDock"
                }),
                Some(msg(Action::Pin))
            ),
            design::tool(design::CLOSE, self.tr("HideDock"), Some(msg(Action::Show)))
        ]
        .align_y(iced::Center)
        .spacing(2);
        let panel = column![container(header).style(design::toolbar).width(Fill), side]
            .spacing(6)
            .height(Fill)
            .width(e.side_width());
        let panel = container(panel)
            .clip(true)
            .width((e.panel_width() * e.fraction()).max(1.));
        let divider = Element::new(strip::Strip::Divider(e.panel_width(), e.dock.right));
        if e.dock.right {
            row![editor, divider, panel]
        } else {
            row![panel, divider, editor]
        }
        .height(Fill)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_roundtrip_and_reopen() {
        let mut app = App::new();
        let _ = app.explorer.studio(Action::Move);
        let _ = app.explorer.studio(Action::Pin);
        let _ = app.explorer.studio(Action::Show);
        let saved = serde_json::to_string(&app.explorer.dock).unwrap();
        let d: Dock = serde_json::from_str(&saved).unwrap();
        assert!(d.right && d.auto_hide && d.hidden);
        let _ = app.browse(browser::Action::Tab(browser::Tab::Classes));
        assert!(!app.explorer.dock.hidden);
        let _ = app.explorer.studio(Action::Search);
        assert!(app.explorer.global);
        let _ = app.explorer.studio(Action::Options);
        assert!(app.explorer.options_open);
    }
}
