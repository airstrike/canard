//! Text by role. Each role fixes a size, a weight and a [`Tone`]; change the
//! tone with `.style(Tone::Muted)`.

use iced::Length;
use iced::widget::text::{IntoFragment, LineHeight};
use icedcn::Weight;
pub use icedcn::widget::Text;
use icedcn::widget::text::{Ellipsis, Wrapping};

use super::Tone;
pub(super) use super::mixed::{mixed, phrase};
use crate::{Fill, theme};

/// The title of a welcome or of the sign-in screen.
pub fn display<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_DISPLAY, Weight::Bold, Tone::Title)
}

/// The title of an empty screen or a dialog.
pub fn title<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_TITLE, Weight::Semibold, Tone::Title)
}

/// The name of the open organization or channel.
pub fn heading<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_LARGE, Weight::Semibold, Tone::Title)
}

/// The name of a person or a row.
pub fn name<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_BODY, Weight::Medium, Tone::Body)
}

/// A paragraph.
pub fn body<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_BODY, Weight::Medium, Tone::Body)
        .line_height(LineHeight::Absolute(theme::LINE.into()))
}

/// Secondary text beside or below something.
pub fn small<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_BASE, Weight::Normal, Tone::Muted)
}

/// The label of a section or a form field.
pub fn label<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_LABEL, Weight::Medium, Tone::Muted)
}

/// Times, statuses and other marginal notes.
pub fn caption<'a>(content: impl IntoFragment<'a>) -> Text<'a> {
    role(content, theme::TEXT_SMALL, Weight::Normal, Tone::Muted)
}

/// Keep `text` on one line across the available width, and end it in an
/// ellipsis where it does not fit.
pub fn line(text: Text<'_>) -> Text<'_> {
    text.width(Fill)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
}

/// Break `text` within its words too, where one of them is wider than the room.
pub fn broken(text: Text<'_>) -> Text<'_> {
    text.wrapping(Wrapping::WordOrGlyph)
}

/// Keep `text` on one line at its own width, and end it in an ellipsis where
/// even that does not fit.
pub(super) fn snug(text: Text<'_>) -> Text<'_> {
    line(text).width(own())
}

/// The width of the content, or what is available where that is less. A row
/// needs it as well where text in it is to be [`snug`].
pub(super) fn own() -> Length {
    // This is `Length::Fluid(Constraint::Max)`, whose parts iced keeps private.
    Length::Fit.stack(Fill.max(0))
}

/// The first letters of a name in capitals, for up to `most` of its words.
pub(super) fn initials(name: &str, most: usize) -> String {
    let words = name.split_whitespace();
    let letters = words.filter_map(|word| word.chars().find(|it| it.is_alphanumeric()));
    letters.take(most).collect::<String>().to_uppercase()
}

/// Text of this size, weight and tone, for one role in the design.
pub(crate) fn role<'a>(
    content: impl IntoFragment<'a>,
    size: f32,
    weight: Weight,
    tone: Tone,
) -> Text<'a> {
    Text::new(content)
        .size(size)
        .line_height(LineHeight::Relative(theme::LEADING))
        .weight(weight)
        .letter_spacing(theme::TRACKING)
        .selectable(false)
        .style(tone)
}
