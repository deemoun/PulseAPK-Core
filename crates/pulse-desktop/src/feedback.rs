use super::*;
use iced::widget::{row, stack};
use std::time::Instant;

pub(super) struct Toast {
    label: &'static str,
    detail: Option<String>,
    started: Instant,
}
impl Toast {
    pub fn new(label: &'static str) -> Self {
        Self {
            label,
            detail: None,
            started: Instant::now(),
        }
    }
    pub fn copied(detail: String) -> Self {
        Self {
            detail: Some(detail),
            ..Self::new("CopiedText")
        }
    }
    pub fn expired(&self) -> bool {
        self.started.elapsed() >= Duration::from_secs(3)
    }
}
pub(super) fn copy(value: String) -> Task<Msg> {
    iced::clipboard::write(value).chain(Task::done(Msg::Notice("CopiedText")))
}
impl App {
    pub(super) fn feedback<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        let mut layers = stack![base];
        if let Some(t) = &self.toast {
            let body = container(
                row![
                    design::icon("M4 12l5 5L20 6"),
                    text(t.detail.as_deref().unwrap_or_else(|| self.tr(t.label)))
                        .font(MEDIUM)
                        .size(14),
                    button("×")
                        .padding(3)
                        .style(button::text)
                        .on_press(Msg::Dismiss)
                ]
                .spacing(9)
                .align_y(iced::Center),
            )
            .padding([8, 14])
            .max_width(405)
            .style(|theme: &Theme| {
                design::panel(theme).shadow(iced::Shadow {
                    color: iced::Color::BLACK.scale_alpha(0.18),
                    blur_radius: 9.,
                    offset: iced::Vector::new(0., 2.),
                })
            });
            layers = layers.push(
                container(iced::widget::opaque(body))
                    .align_right(Fill)
                    .padding([10, 18]),
            );
        }
        layers.into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_override_and_transient_notifications() {
        let mut app = App::new();
        let _ = app.update(Msg::WindowWidth(930.));
        assert!(app.narrow_rail());
        let _ = app.update(Msg::Rail);
        assert!(!app.narrow_rail());
        let _ = app.update(Msg::WindowWidth(1280.));
        assert!(!app.rail);
        let _ = app.update(Msg::Notice("JavaExported"));
        let _ = app.view();
        let _ = app.update(Msg::Expire);
        app.toast.as_mut().unwrap().started -= Duration::from_secs(4);
        let _ = app.update(Msg::Expire);
        assert!(app.toast.is_none());
    }
}
