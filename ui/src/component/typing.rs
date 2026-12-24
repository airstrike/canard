//! The typing indicator, between the messages and the composer.

use std::borrow::Cow;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Meta, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::{Background, Event, Length, Rectangle, Size, border, mouse, window};
use icedcn::Weight;

use super::{Tone, container, row, text};
use crate::{Center, Element, Fill, Renderer, Theme, Widget as _, padding, theme};

/// The height of the line. It keeps its space while nobody is typing.
pub(super) const HEIGHT: f32 = 22.0;

/// Say that `who` is typing. `what` is the rest of the sentence, in regular
/// weight.
pub fn typing<'a, Message: 'a>(
    who: impl Into<Cow<'a, str>>,
    what: &'a str,
) -> Element<'a, Message> {
    let who: Cow<'a, str> = who.into();
    let who = text::role(who, theme::TEXT_LABEL, Weight::Semibold, Tone::Body);
    let what = text::role(what, theme::TEXT_LABEL, Weight::Normal, Tone::Body);
    let words = row![text::snug(who), what].spacing(4).align_y(Center);
    container(
        row![Dots.boxed(), words]
            .spacing(theme::MARGIN)
            .align_y(Center)
            .width(Fill),
    )
    .padding(padding::horizontal(theme::GUTTER_INSET))
    .center_y(HEIGHT)
    .width(Fill)
    .into()
}

/// Three dots that grow and shrink one after the other.
struct Dots;

/// The duration of one round of the animation.
const PERIOD: Duration = Duration::from_millis(1_200);
/// The time between two frames of the animation.
const FRAME: Duration = Duration::from_millis(33);
/// The diameter of a dot at its largest. `STEP` is the distance from one dot to
/// the next.
const DOT: f32 = 6.0;
const STEP: f32 = 9.0;
const WIDTH: f32 = 2.0 * STEP + DOT;

/// When the animation started, and how long it has been running.
#[derive(Default)]
struct State {
    start: Option<Instant>,
    passed: Duration,
}

/// How large a dot is at this time, from 0 to 1.
fn swelling(index: u8, passed: Duration) -> f32 {
    let turn = passed.as_secs_f32() / PERIOD.as_secs_f32() - f32::from(index) / 6.0;
    let wave = (turn * std::f32::consts::TAU).sin();
    wave.max(0.0)
}

impl Meta for Dots {}

impl<Message> Widget<Message, Theme, Renderer> for Dots {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(WIDTH.into(), DOT.into())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, WIDTH, DOT);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            let start = *state.start.get_or_insert(*now);
            state.passed = now.saturating_duration_since(start);
            shell.request_redraw_at(*now + FRAME);
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let passed = tree.state.downcast_ref::<State>().passed;
        for index in 0..3 {
            let swelling = swelling(index, passed);
            let size = DOT * (0.75 + 0.25 * swelling);
            let inset = (DOT - size) / 2.0;
            let color = theme.neutral.foreground.alpha(0.4 + 0.6 * swelling);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: bounds.x + f32::from(index) * STEP + inset,
                        y: bounds.y + inset,
                        width: size,
                        height: size,
                    },
                    border: border::rounded(size / 2.0),
                    ..renderer::Quad::default()
                },
                Background::Color(color.into()),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dots_swell_one_after_the_other() {
        let peak = |index| {
            let steps = (0..120).map(|step| Duration::from_millis(step * 10));
            let at = |passed: &Duration| swelling(index, *passed);
            steps.max_by(|a, b| at(a).total_cmp(&at(b))).unwrap()
        };
        assert!(peak(0) < peak(1) && peak(1) < peak(2));
    }
}
