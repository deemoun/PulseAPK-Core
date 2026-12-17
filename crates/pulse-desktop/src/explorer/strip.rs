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
pub(super) struct Drag(Option<f32>);
pub(super) enum Strip<'a> {
    Divider(f32),
    Split(f32, f32),
    Map(&'a Explorer),
}
impl Widget<Msg, Theme, Renderer> for Strip<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed(match self {
                Self::Divider(_) | Self::Split(..) => 12.,
                Self::Map(_) => 58.,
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
        let drag = &mut tree.state.downcast_mut::<Drag>().0;
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                *drag = Some(match self {
                    Self::Divider(w) | Self::Split(w, _) => cursor.position().unwrap().x - *w,
                    Self::Map(_) => 0.,
                });
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if drag.is_some() => (),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | iced::Event::Window(iced::window::Event::Unfocused) => {
                *drag = None;
                return;
            }
            _ => return,
        }
        if let Some(point) = cursor.position() {
            let a = match self {
                Self::Split(_, width) => {
                    Action::Ratio((point.x - drag.unwrap_or_default()) / width.max(1.))
                }
                Self::Divider(_) => Action::Width(point.x - drag.unwrap_or_default()),
                Self::Map(_) => {
                    Action::Map(((point.y - bounds.y) / bounds.height.max(1.)).clamp(0., 1.))
                }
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
                Self::Divider(_) | Self::Split(..) => mouse::Interaction::ResizingHorizontally,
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
        let Self::Map(e) = self else {
            let active = cursor.is_over(b) || tree.state.downcast_ref::<Drag>().0.is_some();
            rect(
                5.,
                0.,
                2.,
                b.height,
                if active {
                    palette.primary
                } else {
                    palette.text.scale_alpha(0.23)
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
        let h = (e.code.height.max(e.height()) * unit).clamp(1., b.height);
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
