//! Cover scrolling messages behind the typing indicator.

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Meta, Operation, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::animation::Interpolable;
use iced::gradient::Linear;
use iced::{Background, Color, Event, Gradient, Length, Rectangle, Size, mouse, touch, window};
use icedcn::widget::animation::Fade;

use super::HEIGHT;
use crate::theme::backdrop;
use crate::{Fill, Renderer, Theme};

const DURATION: Duration = Duration::from_millis(160);

pub(super) struct Shade<W>(pub(super) Option<W>);

impl<W> Shade<W> {
    fn advance(&self, fade: &mut Fade, now: Instant) -> bool {
        fade.show(self.0.is_some(), now);
        fade.advance(now)
    }
}

impl<W> Meta for Shade<W> {}

impl<Message, W: Widget<Message, Theme, Renderer>> Widget<Message, Theme, Renderer> for Shade<W> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Fade>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(if self.0.is_some() {
            Fade::shown(DURATION)
        } else {
            Fade::new(DURATION)
        })
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.0));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Fill, HEIGHT.into())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Fill, HEIGHT);
        let limits = layout::Limits::new(Size::ZERO, tree.size);
        self.0.layout(&mut tree.children[0], renderer, &limits);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.0
            .operate(&mut tree.children[0], layout, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        match event {
            Event::Window(window::Event::RedrawRequested(now))
                if self.advance(tree.state.downcast_mut::<Fade>(), *now) =>
            {
                shell.request_redraw();
            }
            Event::Touch(touch::Event::FingerPressed { position, .. })
                if layout.bounds().contains(*position) =>
            {
                shell.capture_event();
            }
            _ => {}
        }
        self.0.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        let opacity = tree.state.downcast_ref::<Fade>().opacity();
        let page = backdrop::under(theme, backdrop::page_overlay(theme)).into();
        let window = renderer::Quad {
            bounds: *viewport,
            ..renderer::Quad::default()
        };
        if opacity >= 1.0 || bounds.height <= 1.0 {
            renderer.with_layer(bounds, |r| r.fill_quad(window, page));
        } else if let Some([top, bottom]) = ends(&page, bounds, *viewport) {
            let half_pixel = 0.5 / bounds.height;
            let shade = Linear::new(PI)
                .add_stop(half_pixel, top.scale_alpha(opacity))
                .add_stop(1.0 - half_pixel, bottom);
            renderer.fill_quad(renderer::Quad { bounds, ..window }, shade);
        } else {
            // A diagonal page changes color across the line as well as down
            // it. Clip the original window gradient to each row of the fade.
            for row in 0..bounds.height.ceil() as u32 {
                let y = row as f32;
                let line = Rectangle {
                    y: bounds.y + y,
                    height: (bounds.height - y).min(1.0),
                    ..bounds
                };
                let alpha = opacity + (1.0 - opacity) * (y / (bounds.height - 1.0)).min(1.0);
                renderer.with_layer(line, |r| {
                    r.fill_quad(window, page.clone().scale_alpha(alpha))
                });
            }
        }
        // Let the last message recede before the notice appears in its place.
        if let Some(notice) = &self.0
            && opacity > 0.6
        {
            let faded;
            let theme = if opacity < 1.0 {
                faded = theme.faded((opacity - 0.6) / 0.4);
                &faded
            } else {
                theme
            };
            // Use a sibling layer so the renderer cannot batch this text
            // into the parent below the clipped page gradient.
            renderer.with_layer(bounds, |renderer| {
                notice.draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    cursor,
                    viewport,
                );
            });
        }
    }
}

/// Sample the page where the strip actually falls, including above a multiline draft.
fn ends(page: &Background, bounds: Rectangle, window: Rectangle) -> Option<[Color; 2]> {
    match page {
        Background::Color(color) => Some([*color; 2]),
        Background::Gradient(Gradient::Linear(paint)) if paint.angle == PI => {
            let at = |y: f32| {
                let offset = (y - window.y) / window.height;
                let [a, b] = paint
                    .stops
                    .as_slice()
                    .array_windows::<2>()
                    .find(|[_, b]| offset <= b.offset)?;
                let part = (offset - a.offset) / (b.offset - a.offset);
                Some(a.color.interpolated(b.color, part))
            };
            Some([at(bounds.y)?, at(bounds.y + bounds.height)?])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_can_reverse_mid_fade_and_both_ends_stop_requesting_frames() {
        let idle = Shade::<()>(None);
        let typing = Shade(Some(()));
        let mut fade = Fade::new(DURATION);
        let start = Instant::now() + Duration::from_secs(60);
        assert!(!idle.advance(&mut fade, start));
        assert!(typing.advance(&mut fade, start));
        assert_eq!(fade.opacity(), 0.0);

        let turn = start + DURATION / 3;
        assert!(typing.advance(&mut fade, turn));
        let partial = fade.opacity();
        assert!(partial > 0.0 && partial < 1.0);
        assert!(idle.advance(&mut fade, turn));
        assert!((fade.opacity() - partial).abs() < 1e-5);
        assert!(idle.advance(&mut fade, turn + DURATION / 2));
        assert!(fade.opacity() < partial);
        assert!(!idle.advance(&mut fade, turn + DURATION));
        assert_eq!(fade.opacity(), 0.0);
        assert!(typing.advance(&mut fade, turn + DURATION));
        assert!(!typing.advance(&mut fade, turn + DURATION * 2));
        assert_eq!(fade.opacity(), 1.0);
    }
}
