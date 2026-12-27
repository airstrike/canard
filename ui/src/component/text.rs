//! Text by role. Each role fixes a size, a weight and a [`Tone`]; change the
//! tone with `.style(Tone::Muted)`.

use iced::Length;
use iced::widget::text::{IntoFragment, LineHeight};
use icedcn::Weight;
pub use icedcn::widget::Text;
use icedcn::widget::text::{Ellipsis, Wrapping};

use super::Tone;
pub(super) use super::mixed::{mixed, phrase};
use crate::{Fill, font::typography, theme};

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
        .line_height(LineHeight::Absolute(theme::interface(theme::LINE).into()))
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

/// Allow line breaks inside a word that is wider than the available space.
pub fn broken(text: Text<'_>) -> Text<'_> {
    text.wrapping(Wrapping::WordOrGlyph)
}

/// Keep `text` on one line. It is only as wide as its content, and ends in an
/// ellipsis if that doesn't fit.
pub(super) fn snug(text: Text<'_>) -> Text<'_> {
    line(text).width(own())
}

/// As wide as the content, or the available width if that is less. A row that
/// contains a [`snug`] text needs this width too.
pub(super) fn own() -> Length {
    // This is `Length::Fluid(Constraint::Max)`, whose parts iced keeps private.
    Length::Fit.stack(Fill.max(0))
}

/// The first letters of up to `most` words of a name, in capitals.
pub(super) fn initials(name: &str, most: usize) -> String {
    let words = name.split_whitespace();
    let letters = words.filter_map(|word| word.chars().find(|it| it.is_alphanumeric()));
    letters.take(most).collect::<String>().to_uppercase()
}

/// Text with this size, weight and tone.
pub(crate) fn role<'a>(
    content: impl IntoFragment<'a>,
    size: f32,
    emphasis: Weight,
    tone: Tone,
) -> Text<'a> {
    fixed(content, theme::interface(size), weight(emphasis), tone)
}

/// Keep titles and secondary labels offset from the chosen interface weight.
pub(crate) fn weight(role: Weight) -> Weight {
    let base = typography::current().interface_weight();
    match role {
        Weight::Normal => base.weaker().ui(),
        Weight::Medium => base.ui(),
        Weight::Semibold => base.stronger().ui(),
        Weight::Bold => base.stronger().stronger().ui(),
        other => other,
    }
}

/// Text fitted to a fixed graphic, such as initials in an avatar or an emoji.
pub(super) fn fixed<'a>(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::typography::Field;

    #[test]
    fn interface_roles_keep_their_hierarchy_within_the_available_weights() {
        use Weight::{Bold, Medium, Normal, Semibold};

        let mut settings = typography::Settings::default();
        let roles = [Normal, Medium, Semibold, Bold];
        let weights = || roles.map(weight);
        assert_eq!(settings.with(weights), roles);
        settings.set(Field::MessageWeight, 700.0);
        settings.set(Field::CodeWeight, 600.0);
        assert_eq!(settings.with(weights), roles);
        for (value, expected) in [
            (400.0, [Normal, Normal, Medium, Semibold]),
            (600.0, [Medium, Semibold, Bold, Bold]),
            (700.0, [Semibold, Bold, Bold, Bold]),
        ] {
            settings.set(Field::InterfaceWeight, value);
            assert_eq!(settings.with(weights), expected);
        }
    }
}
