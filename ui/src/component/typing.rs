//! The typing indicator, between the messages and the composer.

mod shade;

use std::borrow::Cow;
use std::time::{Duration, Instant};

use iced::advanced::widget::{Meta, Tree, tree};
use iced::advanced::{Layout, Renderer as _, Shell, Widget, layout, renderer};
use iced::{Background, Event, Length, Rectangle, Size, border, mouse, window};
use icedcn::Weight;

use super::{Tone, container, row, text};
use crate::interaction::opaque;
use crate::{Center, Element, Fill, Renderer, Theme, Widget as _, padding, theme};

/// The height of the line. It keeps its space while nobody is typing.
pub(super) const HEIGHT: f32 = 22.0;

/// Fade the last part of the transcript into the composer. Keep the background
/// mounted between notices so it can reverse a fade already in progress.
pub(super) fn strip<'a, Message: 'a>(typing: Option<Element<'a, Message>>) -> Element<'a, Message> {
    // No hovering or pressing a message through the shade. The scroll wheel
    // still belongs to the list, even over the notice.
    opaque(shade::Shade(typing).boxed()).into()
}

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
            let color = theme.neutral.foreground.scale_alpha(0.4 + 0.6 * swelling);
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
    use crate::component::{button, pane};
    use crate::layout::stack;
    use crate::{layout, testing};
    use icedcn::theme::container::Style;

    #[test]
    fn the_strip_hides_actions_but_lets_the_wheel_through() {
        let size = (200.0, 34.0);
        let view = |active: bool| {
            let action = button::small("Reply")
                .width(Fill)
                .interaction(mouse::Interaction::Pointer)
                .on_press(());
            let notice = active.then(|| typing("Jo", "is typing"));
            stack![action, layout::bottom(strip(notice)).width(Fill)].into()
        };
        for active in [false, true] {
            let cursor = |y| testing::interaction(view(active), size, (26.0, y));
            assert_eq!(cursor(8.0), mouse::Interaction::Pointer);
            assert_eq!(cursor(20.0), mouse::Interaction::Idle);
            let mut ui = testing::view(view(active), size);
            assert_eq!(ui.find("Jo").is_ok(), active);
            testing::click(&mut ui, 26.0, 20.0);
            assert_eq!(ui.drain().count(), 0);
            let delta = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
            let wheel = Event::Mouse(mouse::Event::WheelScrolled { delta });
            assert_eq!(ui.simulate([wheel]), [iced::event::Status::Ignored]);
            testing::click(&mut ui, 26.0, 8.0);
            assert_eq!(ui.drain().count(), 1);
        }
    }

    #[test]
    fn the_fade_meets_the_page_at_the_composer_and_fills_in_for_typing() {
        let size = (300.0, 160.0);
        let white = |_: &Theme| Style {
            background: Some(icedcn::Color::WHITE.into()),
            ..Style::default()
        };
        for (id, gradient) in [("dark", false), ("canard", true), ("comet", true)] {
            let scheme = theme::scheme::find(id).unwrap().with_gradient(gradient);
            let theme = Theme::from(&scheme);
            for scale in [1, 2] {
                let draw = |content: Element<'_, ()>| {
                    testing::picture(content, size, None, &theme, scale as f32).pixels
                };
                let page = draw(pane::ground(pane::Pane::Page, 0.0));
                let show = |active: bool| {
                    let paper = container(layout::space())
                        .width(Fill)
                        .height(Fill)
                        .style(white);
                    let notice = active.then(|| typing("Jo", "is typing"));
                    let strip = layout::bottom(strip(notice))
                        .width(Fill)
                        .padding(padding::bottom(40));
                    draw(stack![paper, strip].into())
                };
                let idle = show(false);
                let typing = show(true);
                let top = 98 * scale;
                let bottom = 120 * scale - 1;
                // A newly opened chat can already have a notice. Its text
                // must show over the opaque strip, to the right of the dots.
                assert!((top..=bottom).any(|y| {
                    (55 * scale..140 * scale).any(|x| typing[(y * 300 * scale + x) * 4] > 160)
                }));
                for x in [165 * scale, 295 * scale] {
                    let at = |y: usize| (y * 300 * scale + x) * 4;
                    let red = |y| idle[at(y)];
                    assert!(red(top) >= 250, "{id} {scale}x");
                    let middle = red((top + bottom) / 2);
                    assert!(
                        (85..195).contains(&middle),
                        "{id} {scale}x {x} {} -> {middle} -> {}",
                        red(top),
                        red(bottom)
                    );
                    for y in top..=bottom {
                        let i = at(y);
                        for channel in i..i + 3 {
                            assert!(
                                typing[channel].abs_diff(page[channel]) <= 1,
                                "{id} {scale}x {x},{y}"
                            );
                            if y == bottom {
                                assert!(
                                    idle[channel].abs_diff(page[channel]) <= 2,
                                    "{id} {scale}x {x},{y}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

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
