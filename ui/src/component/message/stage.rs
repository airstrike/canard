//! How far a message got on its way to the server.

use std::borrow::Cow;

use icedcn::theme::container::Style;

use super::super::button::Button;
use super::super::tooltip::{Side, tooltip};
use super::super::{Tone, View, button, row, text};
use crate::{Element, Theme, theme};

/// How far a message got. Until it is there, only the color of its text tells.
#[derive(Debug, Clone)]
pub enum Stage<'a, Message> {
    /// It is in the conversation.
    Arrived,
    Sending {
        /// Whether that takes so long that it has to be said.
        is_late: bool,
    },
    Failed(Failure<'a, Message>),
}

/// What became of a message that did not arrive.
#[derive(Debug, Clone)]
pub struct Failure<'a, Message> {
    pub reason: Cow<'a, str>,
    /// Without this it can't be sent as it is.
    pub on_retry: Option<Message>,
    /// Without this something else is being written, and has to be sent first.
    pub on_edit: Option<Message>,
    pub on_discard: Message,
}

impl<'a, Message: Clone + 'static> Stage<'a, Message> {
    /// The color of the text.
    pub(super) fn ink(&self) -> fn(&Theme) -> Style {
        match self {
            Self::Arrived => theme::container::clear,
            Self::Sending { .. } => theme::container::sending,
            Self::Failed(_) => theme::container::failed,
        }
    }

    /// What is said below the message.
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
    button::bare(text::caption(label).style(Tone::Inherit)).style(theme::button::word)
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
