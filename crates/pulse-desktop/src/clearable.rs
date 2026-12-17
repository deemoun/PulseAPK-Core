use super::{App, Element, Fill, Msg, Theme, design};
use iced::widget::{TextInput, button, container, stack, text_input, tooltip};
use iced::{Length, Padding, Pixels};

/// A single-line field. The clear action uses the very same update as typing,
/// including the field's enabled state and secret-value conversion.
pub(super) struct Clearable<'a> {
    input: TextInput<'a, Msg>,
    populated: bool,
    clear: Option<Msg>,
    label: &'static str,
    padding: Padding,
    width: Length,
}

impl App {
    pub(super) fn clearable<'a>(&self, hint: &str, value: &str) -> Clearable<'a> {
        Clearable {
            input: text_input(hint, value),
            populated: !value.is_empty(),
            clear: None,
            label: self.tr("ClearInput"),
            padding: text_input::DEFAULT_PADDING,
            width: Fill,
        }
    }
}

impl<'a> Clearable<'a> {
    pub fn on_input(self, callback: impl Fn(String) -> Msg + 'a) -> Self {
        self.on_input_maybe(Some(callback))
    }

    pub fn on_input_maybe(mut self, callback: Option<impl Fn(String) -> Msg + 'a>) -> Self {
        self.clear = callback
            .as_ref()
            .filter(|_| self.populated)
            .map(|f| f(String::new()));
        self.input = self.input.on_input_maybe(callback);
        self
    }

    pub fn id(mut self, id: &'static str) -> Self {
        self.input = self.input.id(id);
        self
    }

    pub fn secure(mut self, secure: bool) -> Self {
        self.input = self.input.secure(secure);
        self
    }

    pub fn style(mut self, style: fn(&Theme, text_input::Status) -> text_input::Style) -> Self {
        self.input = self.input.style(style);
        self
    }

    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.input = self.input.size(size);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn on_submit(self, action: Msg) -> Self {
        self.on_submit_maybe(Some(action))
    }

    pub fn on_submit_maybe(mut self, action: Option<Msg>) -> Self {
        self.input = self.input.on_submit_maybe(action);
        self
    }
}

impl<'a> From<Clearable<'a>> for Element<'a, Msg> {
    fn from(mut field: Clearable<'a>) -> Self {
        if field.clear.is_some() {
            field.padding.right += 26.;
        }
        // Keep the input at the same position in the widget tree so toggling
        // the button never recreates the editor or loses keyboard focus.
        let mut layers = stack![field.input.padding(field.padding)].width(field.width);
        if let Some(clear) = field.clear {
            let cross = button(design::icon(design::CLOSE).width(15).height(15))
                .padding(5)
                .style(button::text)
                .on_press(clear);
            let hint = tooltip(
                cross,
                container(iced::widget::text(field.label).size(12))
                    .padding(6)
                    .style(design::panel),
                tooltip::Position::Top,
            );
            layers = layers.push(
                container(hint)
                    .padding([0, 3])
                    .align_right(Fill)
                    .center_y(Fill),
            );
        }
        layers.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_disabled_fields_offer_no_clear_action() {
        let app = App::new();
        assert!(
            app.clearable("", "")
                .on_input(Msg::ConsoleFilter)
                .clear
                .is_none()
        );
        assert!(
            app.clearable("", "text")
                .on_input_maybe(None::<fn(String) -> Msg>)
                .clear
                .is_none()
        );
    }

    #[test]
    fn clear_uses_the_normal_input_handler() {
        let mut app = App::new();
        for value in ["  ", "Поиск 🔎"] {
            let _ = app.update(Msg::ConsoleFilter(value.into()));
            let action = app
                .clearable("", &app.console_filter)
                .on_input(Msg::ConsoleFilter)
                .clear
                .unwrap();
            let _ = app.update(action);
            assert!(app.console_filter.is_empty());
        }
    }

    #[test]
    fn clearing_a_password_emits_an_empty_secret() {
        let app = App::new();
        let action = app
            .clearable("", "example")
            .secure(true)
            .on_input(|s| Msg::StorePassword(s.into()))
            .clear;
        assert!(matches!(action, Some(Msg::StorePassword(p)) if p.expose().is_empty()));
    }
}
