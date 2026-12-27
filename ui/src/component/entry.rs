//! Single-line text fields, before their size and messages are set.

use iced::widget::Id;
use iced::widget::text::{IntoFragment, LineHeight};
use icedcn::theme::text_input::StyleFn;
use icedcn::widget::input;

use super::{Tone, container, glyph};
use crate::{Element, Fill, Theme, icon, layout, padding, theme};

/// The height of a search field.
pub(super) const SEARCH: f32 = 32.0;

/// Leave the search box at its usual height even when text gets larger.
pub(super) fn search_padding() -> f32 {
    let line = LineHeight::default().to_absolute(theme::interface(theme::TEXT_BASE));
    ((SEARCH - line.0) / 2.0).min(6.0)
}

/// A text field with its own background.
pub(super) fn field<'a, Message: Clone + 'a>(
    placeholder: impl IntoFragment<'a>,
) -> input::Input<'a, Message> {
    input::input(placeholder).style(Box::new(theme::text_input::field) as StyleFn<'a, Theme>)
}

/// A text field without a background of its own, for a box that has one.
pub(super) fn title<'a, Message: Clone + 'a>(
    placeholder: impl IntoFragment<'a>,
) -> input::Input<'a, Message> {
    input::input(placeholder).style(Box::new(theme::text_input::title) as StyleFn<'a, Theme>)
}

/// A search field with a magnifying glass, above the list that it filters.
/// Enter publishes `on_enter`.
pub(super) fn search<'a, Message: Clone + 'static>(
    name: &'static str,
    placeholder: &'a str,
    words: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_enter: Option<Message>,
) -> Element<'a, Message> {
    let field = field(placeholder)
        .id(Id::new(name))
        .value(words)
        .on_input(on_input);
    let field = match on_enter {
        Some(on_enter) => field.on_submit(on_enter),
        None => field,
    };
    let field = field
        .width(Fill)
        .text_size(theme::interface(theme::TEXT_BASE))
        .padding(padding::vertical(search_padding()).left(SEARCH).right(10));
    let sign = container(glyph(icon::search()).size(16.0).tone(Tone::Muted)).center(SEARCH);
    layout::stack![container(field).width(Fill).height(SEARCH), sign]
        .width(Fill)
        .height(SEARCH)
        .into()
}
