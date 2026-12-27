//! The dialog that confirms an action that can't be undone, asks for a new
//! name, or reports a failure.

use canard_client::api;
use canard_model::topic::Name;
use ui::Element;
use ui::component::{Tone, View, button, column, form, modal, text};
use ui::runtime::Task;

use super::Request;
use crate::panes::relocation::Relocation;

/// The id of the text field for the name of a thread or a post.
const NAME: &str = "new name";
/// The longest topic name that Zulip doesn't cut off.
const MAX_NAME: usize = 60;

/// The messages of the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    /// The text of the name field changed.
    Rename(String),
    /// The button that confirms the action was pressed.
    Confirm,
    /// Cancel, or close the dialog after a failure.
    Dismiss,
}

/// The open dialog and the state of its request.
#[derive(Debug, Clone)]
pub struct Dialog {
    request: Request,
    /// The text of the name field.
    name: String,
    is_sending: bool,
    error: Option<String>,
}

impl Dialog {
    /// A dialog that confirms a request.
    pub fn new(request: Request) -> Self {
        let name = match &request {
            Request::Rename { name, .. } => name.clone(),
            _ => String::new(),
        };
        Self {
            request,
            name,
            is_sending: false,
            error: None,
        }
    }

    /// A dialog that reports a failed request.
    pub fn failed(request: Request, reason: String) -> Self {
        Self {
            error: Some(reason),
            ..Self::new(request)
        }
    }

    /// Whether the dialog is waiting for the result of this request.
    pub fn is_for(&self, request: &Request) -> bool {
        self.is_sending && self.request == *request
    }

    /// Set the text of the name field.
    pub fn rename(&mut self, name: String) {
        if !self.is_sending {
            self.name = name.chars().take(MAX_NAME).collect();
        }
    }

    /// Apply moves of topics. The text of the name field is kept if the user
    /// changed it.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        if self.is_sending {
            return;
        }
        if let Request::Rename { place, .. } | Request::Read(place) = &mut self.request {
            let is_typed = place.name().map(Name::as_str) != Some(&self.name);
            place.relocate(moves);
            if !is_typed {
                self.name = place.name().map(Name::to_string).unwrap_or_default();
            }
        }
    }

    /// Apply the new name of a channel.
    pub fn rename_channel(&mut self, stream_id: i64, new: &str) {
        if let Request::Leave { id, name, .. } = &mut self.request
            && *id == stream_id
            && !self.is_sending
        {
            new.clone_into(name);
        }
    }

    /// Whether the action can be confirmed.
    fn is_ready(&self) -> bool {
        !self.is_sending
            && match &self.request {
                Request::Rename { place, .. } => {
                    let name = self.name.trim();
                    // The topic with an empty name is the channel's own chat,
                    // not a thread.
                    !api::message::is_unnamed(name) && place.name().map(Name::as_str) != Some(name)
                }
                _ => true,
            }
    }

    /// Confirm the action. Returns the request to send, or `None` if it can't
    /// be sent or is being sent already.
    pub fn confirm(&mut self) -> Option<Request> {
        if !self.is_ready() {
            return None;
        }
        if let Request::Rename { name, .. } = &mut self.request {
            self.name.trim().clone_into(name);
        }
        self.is_sending = true;
        self.error = None;
        Some(self.request.clone())
    }
}

/// The dialog with its text and buttons.
pub fn view(dialog: &Dialog) -> Element<'_, Message> {
    let on_confirm = dialog.is_ready().then_some(Message::Confirm);
    let cancel = button::secondary("Cancel").on_press(Message::Dismiss);
    let danger = |label| {
        button::danger(label)
            .disabled(on_confirm.is_none())
            .on_press_maybe(on_confirm.clone())
    };
    let error = dialog.error.as_deref();
    match &dialog.request {
        Request::Delete(_) => {
            let words = "Are you sure you want to delete this message?";
            let actions = vec![cancel.into(), danger("Delete").into()];
            modal::question("Delete Message", words, error, actions)
        }
        Request::Strip(_) => {
            let words = "This will remove all embeds on this message for everyone.";
            let hint = "Hold shift when clearing embeds to skip this modal.";
            let hint = text::body(hint).style(Tone::Muted);
            let words = [text::body(words), hint].map(View::from);
            let words = column(words).spacing(12);
            let actions = vec![cancel.into(), danger("Remove All Embeds").into()];
            modal::form("Are you sure?", words, error, actions)
        }
        Request::Leave {
            name, is_private, ..
        } => {
            let words = if *is_private {
                format!(
                    "Are you sure you want to leave {name}? \
                     You won't be able to rejoin unless you are added again."
                )
            } else {
                format!("Are you sure you want to leave {name}?")
            };
            let actions = vec![cancel.into(), danger("Leave Channel").into()];
            modal::question("Leave Channel", words, error, actions)
        }
        Request::Rename { is_post, .. } => {
            let (title, label) = if *is_post {
                ("Edit Post", "Post Title")
            } else {
                ("Edit Thread", "Thread Name")
            };
            let field = form::text_field(label, "", &dialog.name, Message::Rename)
                .name(NAME)
                .on_submit(Message::Confirm);
            let save = button::primary("Save")
                .disabled(on_confirm.is_none())
                .on_press_maybe(on_confirm);
            modal::form(title, field, error, vec![cancel.into(), save.into()])
        }
        Request::ReadChannels => {
            let words = "Mark all channels on this server as read? \
                         Your direct messages will stay unchanged.";
            let confirm = button::primary("Mark as Read")
                .disabled(on_confirm.is_none())
                .on_press_maybe(on_confirm);
            let actions = vec![cancel.into(), confirm.into()];
            modal::question("Mark All Channels as Read", words, error, actions)
        }
        request => {
            let close = button::secondary("Close").on_press(Message::Dismiss);
            let words = error.unwrap_or_default();
            modal::question(request.failure(), words, None, vec![close.into()])
        }
    }
}

/// Focus the name field, if the dialog has one.
pub fn focus() -> Task<Message> {
    form::focus(NAME)
}
