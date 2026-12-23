//! A question before something is done that can't be taken back, or what went
//! wrong.

use canard_client::api;
use ui::Element;
use ui::component::{Tone, View, button, column, form, modal, text};
use ui::runtime::Task;

use super::Request;
use crate::app::relocation::Relocation;

/// The field for the name of a thread or a post.
const NAME: &str = "new name";
/// The longest topic name that Zulip keeps whole.
const MAX_NAME: usize = 60;

/// What happens in the dialog.
#[derive(Debug, Clone)]
pub enum Message {
    /// The new name of a topic was edited.
    Rename(String),
    /// Go on with what was asked.
    Confirm,
    /// Leave it, or go on after a failure.
    Dismiss,
}

/// What is asked, and how that goes.
#[derive(Debug, Clone)]
pub struct Dialog {
    request: Request,
    /// What was typed for it.
    name: String,
    is_sending: bool,
    error: Option<String>,
}

impl Dialog {
    /// Ask before this is done.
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

    /// Say that something was not done.
    pub fn failed(request: Request, reason: String) -> Self {
        Self {
            error: Some(reason),
            ..Self::new(request)
        }
    }

    /// Whether this was asked for, and is on its way.
    pub fn is_for(&self, request: &Request) -> bool {
        self.is_sending && self.request == *request
    }

    /// Take in what was typed.
    pub fn rename(&mut self, name: String) {
        if !self.is_sending {
            self.name = name.chars().take(MAX_NAME).collect();
        }
    }

    /// Follow a topic to where it is now. What was typed stays.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        if self.is_sending {
            return;
        }
        if let Request::Rename { place, .. } | Request::Read(Some(place)) = &mut self.request {
            let is_typed = place.name() != Some(self.name.as_str());
            place.relocate(moves);
            if !is_typed {
                self.name = place.name().unwrap_or_default().to_owned();
            }
        }
    }

    /// Take in the new name of a channel.
    pub fn rename_channel(&mut self, stream_id: i64, new: &str) {
        if let Request::Leave { id, name, .. } = &mut self.request
            && *id == stream_id
            && !self.is_sending
        {
            new.clone_into(name);
        }
    }

    /// Whether there is something to go on with.
    fn is_ready(&self) -> bool {
        !self.is_sending
            && match &self.request {
                Request::Rename { place, .. } => {
                    let name = self.name.trim();
                    // The chat of the channel is no thread.
                    !api::message::is_unnamed(name) && place.name() != Some(name)
                }
                _ => true,
            }
    }

    /// Go on. Returns what to do, unless it is on its way already.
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

/// Start with the field, if there is one.
pub fn focus() -> Task<Message> {
    form::focus(NAME)
}

/// What the dialog says, and the ways out.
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
        Request::Read(None) => {
            let words = "Are you sure you want to mark everything as read? \
                         That includes your direct messages.";
            let confirm = button::primary("Mark as Read")
                .disabled(on_confirm.is_none())
                .on_press_maybe(on_confirm);
            let actions = vec![cancel.into(), confirm.into()];
            modal::question("Mark All as Read", words, error, actions)
        }
        request => {
            let close = button::secondary("Close").on_press(Message::Dismiss);
            let words = error.unwrap_or_default();
            modal::question(request.failure(), words, None, vec![close.into()])
        }
    }
}
