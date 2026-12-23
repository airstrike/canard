//! What is happening, what went wrong, and what to do when there is nothing
//! to show.

use std::borrow::Cow;

use icedcn::Top;
use icedcn::widget::spinner::spinner;

use super::{Tone, View, button, column, container, glyph, mark, row, text};
use crate::{Center, Element, Fill, Widget, icon, layout, padding, theme};

/// The size of the mark while something is on its way.
const BUSY: f32 = 68.0;
/// The size of the mark where there is nothing else to see.
const QUIET: f32 = 84.0;

/// A box that says what went wrong.
pub fn error<'a, Message: 'a>(words: impl Into<Cow<'a, str>>) -> Element<'a, Message> {
    let words: Cow<'a, str> = words.into();
    container(
        row![
            container(glyph(icon::circle_alert()).size(16.0).tone(Tone::Danger))
                .padding(padding::top(1)),
            text::small(words).style(Tone::Danger).width(Fill),
        ]
        .spacing(10)
        .align_y(Top)
        .width(Fill),
    )
    .style(theme::container::error)
    .padding([10, 12])
    .width(Fill)
    .into()
}

/// Put what went wrong on a strip above `content`, with a button to close it.
/// The content keeps its state when the strip comes and goes.
pub fn above<'a, Message: Clone + 'static>(
    problem: Option<(&'a str, Message)>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let strip: View<'a, Message> = match problem {
        Some((words, on_close)) => container(
            row![
                glyph(icon::circle_alert()).size(16.0).tone(Tone::Danger),
                text::small(words).style(Tone::Danger).width(Fill),
                button::icon(icon::x()).on_press(on_close),
            ]
            .spacing(10)
            .align_y(Center)
            .width(Fill),
        )
        .style(theme::container::error)
        .padding([4, 12])
        .width(Fill)
        .into(),
        None => layout::space().boxed().into(),
    };
    column![strip, container(content).width(Fill).height(Fill)]
        .width(Fill)
        .height(Fill)
        .into()
}

/// A box that says what went wrong, with a button to try again.
pub fn problem<'a, Message: Clone + 'static>(
    words: impl Into<Cow<'a, str>>,
    on_retry: Message,
) -> Element<'a, Message> {
    column![error(words), button::small("Retry").on_press(on_retry)]
        .spacing(theme::MARGIN)
        .width(Fill)
        .into()
}

/// A screen that is waiting for something.
pub fn busy<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    words: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    let wait: View<'a, Message> = container(spinner().size(20.0))
        .padding(padding::top(8))
        .into();
    screen(
        mark::mark(BUSY, Tone::Title).boxed(),
        title.into(),
        Some(words.into()),
        Some(wait),
    )
}

/// A screen with nothing on it yet, and what to do about that if it is not
/// plain.
pub fn empty<'a, Message: 'a>(
    title: impl Into<Cow<'a, str>>,
    words: Option<&'a str>,
) -> Element<'a, Message> {
    screen(
        mark::mark(QUIET, Tone::Faint).boxed(),
        title.into(),
        words.map(Into::into),
        None,
    )
}

/// A screen that could not show what it is for, with a button to try again.
pub fn failed<'a, Message: Clone + 'static>(
    title: impl Into<Cow<'a, str>>,
    on_retry: Message,
) -> Element<'a, Message> {
    let retry = button::small("Retry").on_press(on_retry);
    screen(
        mark::mark(QUIET, Tone::Faint).boxed(),
        title.into(),
        None,
        Some(retry.into()),
    )
}

fn screen<'a, Message: 'a>(
    mark: Element<'a, Message>,
    title: Cow<'a, str>,
    words: Option<Cow<'a, str>>,
    below: Option<View<'a, Message>>,
) -> Element<'a, Message> {
    let words = words.map(|words| text::body(words).style(Tone::Muted).align_x(Center).into());
    let title = View::from(text::title(title));
    let words = column([title].into_iter().chain(words))
        .spacing(6)
        .align_x(Center)
        .width(Fill);
    let content = [mark.into(), words.into()].into_iter().chain(below);
    container(column(content).spacing(16).align_x(Center).width(Fill))
        .padding(24)
        .center(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator;

    #[test]
    fn a_notice_shows_its_words() {
        for notice in [
            error::<()>("Wrong password"),
            busy("Hold on", "Wrong password"),
            empty("Nothing", Some("Wrong password")),
        ] {
            let mut ui = simulator(notice);
            assert!(ui.find("Wrong password").is_ok());
        }
    }
}
