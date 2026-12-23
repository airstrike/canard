//! Where one line is written, before it has its size and its message.

use iced::widget::Id;
use iced::widget::text::IntoFragment;
use icedcn::theme::text_input::StyleFn;
use icedcn::widget::input;

use super::{Tone, container, glyph};
use crate::{Element, Fill, Theme, Widget, icon, layout, padding, theme};

/// The height of a field to search in.
pub(super) const SEARCH: f32 = 32.0;

/// A field with a surface of its own.
pub(super) fn field<'a, Message: Clone + 'a>(
    placeholder: impl IntoFragment<'a>,
) -> input::Input<'a, Message> {
    input::input(placeholder).style(Box::new(theme::text_input::field) as StyleFn<'a, Theme>)
}

/// A field on the surface of the box around it.
pub(super) fn title<'a, Message: Clone + 'a>(
    placeholder: impl IntoFragment<'a>,
) -> input::Input<'a, Message> {
    input::input(placeholder).style(Box::new(theme::text_input::title) as StyleFn<'a, Theme>)
}

/// A field with a magnifier, to search for something in a list below it.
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
        .text_size(theme::TEXT_BASE)
        .padding(padding::vertical(6).left(SEARCH).right(10));
    let sign = container(glyph(icon::search()).size(16.0).tone(Tone::Muted)).center(SEARCH);
    layout::stack![
        Element::from(container(field).width(Fill).height(SEARCH)),
        Element::from(sign)
    ]
    .width(Fill)
    .height(SEARCH)
    .boxed()
}
