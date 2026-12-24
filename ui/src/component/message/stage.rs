//! Shows whether a message was sent.

use std::borrow::Cow;

use icedcn::theme::container::Style;

use super::super::button::Button;
use super::super::tooltip::{Side, tooltip};
use super::super::{Tone, View, button, row, text};
use crate::{Element, Theme, theme};

/// Whether a message was sent. While it is being sent, only its dimmed text
/// shows that, and later also a note.
#[derive(Debug, Clone)]
pub enum Stage<'a, Message> {
    /// The server has it.
    Arrived,
    Sending {
        /// Whether sending takes so long that a "Sending..." note shows.
        is_late: bool,
    },
    Failed(Failure<'a, Message>),
}

/// Why a message couldn't be sent, and what the user can do about it.
#[derive(Debug, Clone)]
pub struct Failure<'a, Message> {
    pub reason: Cow<'a, str>,
    /// Without this the message can't be sent again unchanged, and there is no
    /// button to retry.
    pub on_retry: Option<Message>,
    /// Without this the Edit button is disabled, since the user has to finish
    /// another message first.
    pub on_edit: Option<Message>,
    pub on_discard: Message,
}

impl<'a, Message: Clone + 'static> Stage<'a, Message> {
    /// The style for the color of the message's text.
    pub(super) fn style(&self) -> fn(&Theme) -> Style {
        match self {
            Self::Arrived => theme::container::clear,
            Self::Sending { .. } => theme::container::sending,
            Self::Failed(_) => theme::container::failed,
        }
    }

    /// The note below the message: "Sending...", or the error with its buttons.
    pub(super) fn note(self) -> Option<View<'a, Message>> {
        match self {
            Self::Arrived | Self::Sending { is_late: false } => None,
            Self::Sending { is_late: true } => Some(text::caption("Sending...").into()),
            Self::Failed(failure) => {
                let reason = text::caption(failure.reason).style(Tone::Danger);
                let retry = failure.on_retry;
                let retry = retry.map(|it| action("Retry").on_press(it).into());
                let discard = action("Discard").on_press(failure.on_discard);
                let actions = retry
                    .into_iter()
                    .chain([edit(failure.on_edit), discard.into()]);
                let words = [Element::from(reason)].into_iter().chain(actions);
                Some(row(words).spacing(theme::MARGIN).wrap().into())
            }
        }
    }
}

fn action<'a, Message: 'a>(label: &'a str) -> Button<'a, Message> {
    button::bare(text::caption(label).style(Tone::Inherit)).style(theme::button::text)
}

fn edit<'a, Message: Clone + 'static>(on_edit: Option<Message>) -> Element<'a, Message> {
    let button = action("Edit");
    match on_edit {
        Some(on_edit) => button.on_press(on_edit).into(),
        None => tooltip(
            button.disabled(true),
            Side::Top,
            "Finish your current message first",
        ),
    }
}
