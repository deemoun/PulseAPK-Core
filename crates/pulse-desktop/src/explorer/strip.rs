use super::{
    Explorer, Msg, Theme,
    extra::{self, Action},
};
use iced::{
    Color, Length, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer,
        widget::{Tree, tree},
    },
    mouse,
};
#[derive(Default)]
pub(super) struct Drag(Option<f32>, Option<f32>);
pub(super) enum Strip<'a> {
    EditorMenu,
    Wheel(&'static str, f32),
    Rail(f32, bool),
    Divider(f32, bool),
    Handle(bool),
    Split(f32, f32),
    Map(&'a Explorer),
}
impl Widget<Msg, Theme, Renderer> for Strip<'_> {
    fn size(&self) -> Size<Length> {
        if matches!(self, Self::EditorMenu | Self::Wheel(..)) {
            return Size::new(Length::Fill, Length::Fill);
        }
        if matches!(self, Self::Handle(_)) {
            return Size::new(Length::Fill, Length::Fixed(28.));
        }
        Size::new(
            Length::Fixed(match self {
                Self::Rail(..) | Self::Divider(..) | Self::Handle(_) | Self::Split(..) => 12.,
                Self::Wheel(..) | Self::EditorMenu | Self::Map(_) => 58.,
            }),
            Length::Fill,
        )
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Drag::default())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = self.size();
        layout::Node::new(limits.resolve(size.width, size.height, Size::ZERO))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        // Pixel deltas already include native trackpad inertia.
        if let Self::Wheel(id, content) = self {
            if let iced::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x, y },
            }) = event
                && cursor.is_over(bounds)
                && *x == 0.
                && *y != 0.
                && *content > bounds.height
            {
                shell.publish(Msg::Wheel(id, *y, *content - bounds.height));
                shell.capture_event();
            }
            return;
        }
        if matches!(self, Self::EditorMenu | Self::Wheel(..)) {
            if matches!(
                event,
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
            ) && cursor.is_over(bounds)
                && let Some(p) = cursor.position()
            {
                shell.publish(super::selection::msg(super::selection::Action::EditorMenu(
                    p,
                )));
                shell.capture_event();
            }
            return;
        }
        let Drag(drag, last) = tree.state.downcast_mut::<Drag>();
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                *last = None;
                *drag = Some(match self {
                    Self::Rail(w, true) | Self::Divider(w, true) => {
                        cursor.position().unwrap().x + *w
                    }
                    Self::Rail(w, false) | Self::Divider(w, false) | Self::Split(w, _) => {
                        cursor.position().unwrap().x - *w
                    }
                    Self::Handle(_) => cursor.position().unwrap().x,
                    Self::Wheel(..) | Self::EditorMenu | Self::Map(_) => 0.,
                });
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if drag.is_some() => (),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if matches!(self, Self::Handle(_)) =>
            {
                if let (Self::Handle(right), Some(origin), Some(end)) =
                    (self, drag.take(), cursor.position())
                    && (end.x - origin) * if *right { -1. } else { 1. } > 72.
                {
                    shell.publish(super::studio::msg(super::studio::Action::Move));
                    shell.capture_event()
                }
                return;
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | iced::Event::Window(iced::window::Event::Unfocused) => {
                *drag = None;
                return;
            }
            _ => return,
        }
        if let Some(point) = cursor.position() {
            if matches!(self, Self::Rail(..) | Self::Divider(..) | Self::Split(..)) {
                if last.is_some_and(|x| (x - point.x).abs() < 0.75) {
                    return;
                }
                *last = Some(point.x);
            }
            if let Self::Map(e) = self {
                // Coalesce drag events that point at the same displayed row.
                let row = ((point.y - bounds.y) / bounds.height.max(1.)
                    * e.layout.rows.len() as f32)
                    .floor();
                if *last == Some(row) {
                    shell.capture_event();
                    return;
                }
                *last = Some(row);
            }
            let a = match self {
                Self::Split(_, width) => {
                    Action::Ratio((point.x - drag.unwrap_or_default()) / width.max(1.))
                }
                Self::Wheel(..) | Self::EditorMenu | Self::Handle(_) => {
                    shell.capture_event();
                    return;
                }
                Self::Rail(_, right) => {
                    shell.publish(Msg::RailWidth(
                        (point.x - drag.unwrap_or_default()) * if *right { -1. } else { 1. },
                    ));
                    shell.capture_event();
                    return;
                }
                Self::Divider(_, right) => Action::Width(
                    (point.x - drag.unwrap_or_default()) * if *right { -1. } else { 1. },
                ),
                Self::Map(_) => Action::Map(
                    ((point.y - bounds.y) / bounds.height.max(1.)).clamp(0., 1.),
                    super::map_viewport(bounds.height),
                ),
            };
            shell.publish(extra::msg(a));
            shell.capture_event()
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) || tree.state.downcast_ref::<Drag>().0.is_some() {
            match self {
                Self::Handle(_) => mouse::Interaction::Grab,
                Self::Rail(..) | Self::Divider(..) | Self::Split(..) => {
                    mouse::Interaction::ResizingHorizontally
                }
                Self::Wheel(..) | Self::EditorMenu => mouse::Interaction::None,
                Self::Map(_) => mouse::Interaction::Pointer,
            }
        } else {
            mouse::Interaction::None
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        r: &mut Renderer,
        t: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        if matches!(self, Self::EditorMenu | Self::Wheel(..)) {
            return;
        }
        let b = layout.bounds();
        let palette = t.palette();
        let mut rect = |x: f32, y: f32, w: f32, h: f32, c: Color| {
            let width = w.min(b.width - x);
            let height = h.min(b.height - y);
            if width > 0. && height > 0. {
                r.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: b.x + x,
                            y: b.y + y,
                            width,
                            height,
                        },
                        ..Default::default()
                    },
                    c,
                )
            }
        };
        if matches!(self, Self::Handle(_)) {
            let dragging = tree.state.downcast_ref::<Drag>().0.is_some();
            let color = if dragging || cursor.is_over(b) {
                palette.primary
            } else {
                palette.text.scale_alpha(0.45)
            };
            for i in 0..(b.width / 6.) as usize {
                for y in [10., 15.] {
                    rect(i as f32 * 6. + 3., y, 2., 2., color)
                }
            }
            return;
        }
        let Self::Map(e) = self else {
            let active = cursor.is_over(b) || tree.state.downcast_ref::<Drag>().0.is_some();
            rect(
                if active { 5. } else { 5.5 },
                0.,
                if active { 2. } else { 1. },
                b.height,
                if active {
                    palette.primary
                } else {
                    palette.text.scale_alpha(0.18)
                },
            );
            return;
        };
        let Some(src) = e.visible_source() else {
            return;
        };
        let count = e.layout.rows.len();
        if count == 0 || b.height < 1. {
            return;
        }
        let step = b.height / count as f32;
        // Bound drawing cost by the height of the minimap even for very large files.
        let stride = (count as f32 / b.height).ceil().max(1.) as usize;
        for n in (0..count).step_by(stride) {
            let (i, space) = e.layout.rows[n];
            if space {
                continue;
            }
            let raw = src.line(i);
            let s = raw.trim_start();
            if s.is_empty() {
                continue;
            }
            let color = if e.layout.methods.contains_key(&i) {
                palette.primary
            } else if s.starts_with('.') {
                super::design::directive(t)
            } else {
                palette.text.scale_alpha(0.46)
            };
            let x = (raw.len() - s.len()).min(30) as f32;
            rect(
                x,
                n as f32 * step,
                (s.len() as f32 * 0.8).max(2.),
                step.clamp(1., 2.),
                color,
            );
        }
        let unit = step / e.height();
        let h = (super::map_viewport(b.height).max(e.height()) * unit).clamp(1., b.height);
        rect(
            0.,
            (e.code.offset.y * unit).min(b.height - h),
            b.width,
            h,
            palette.primary.scale_alpha(0.21),
        );
        if let Some(&n) = e.matches.get(e.hit) {
            rect(
                0.,
                e.layout.position(n) as f32 * step,
                b.width,
                2.,
                palette.primary,
            )
        }
    }
}
