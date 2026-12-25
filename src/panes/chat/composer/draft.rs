//! The draft of a place.

use canard_model::message;
use serde::{Deserialize, Serialize};
use ui::content::text_editor;

use super::attachment::{Attachment, Upload};
use crate::org::Org;
use crate::panes::chat::content;
use crate::panes::relocation::Relocation;

/// The message that a draft replies to.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reply {
    pub message_id: i64,
    pub sender: String,
    /// Needed because several users can have the same name.
    #[serde(default)]
    pub sender_id: Option<i64>,
    /// The link to the message.
    #[serde(default)]
    pub link: Option<String>,
    pub content: String,
}

impl Reply {
    /// A reply to a `message` of an organization.
    pub fn to(message: &message::Message, org: &Org) -> Self {
        let sender = org.name_of(message.sender_id);
        Self {
            message_id: message.id,
            sender: sender.unwrap_or(&message.sender_full_name).to_owned(),
            sender_id: Some(message.sender_id),
            link: org.address_of(message),
            content: message.content.clone(),
        }
    }

    /// The quote of the message, after the line that Zulip puts above a quote.
    fn quote(&self) -> String {
        let quoted = content::quote(&self.content);
        let sender = match self.sender_id {
            Some(id) => format!("{}|{id}", self.sender),
            None => self.sender.clone(),
        };
        let said = match &self.link {
            Some(link) => format!("[said]({link})"),
            None => "said".to_owned(),
        };
        format!("@_**{sender}** {said}:\n{quoted}\n")
    }
}

/// A message that is being written.
#[derive(Default)]
pub struct Draft {
    pub text: text_editor::Content,
    pub attachments: Vec<Attachment>,
    pub reply: Option<Reply>,
}

impl Draft {
    /// Whether there is something to send and no picture is still uploading.
    pub fn is_ready(&self) -> bool {
        !self.attachments.iter().any(Attachment::is_uploading)
            && (!self.text.text().trim().is_empty()
                || self.attachments.iter().any(Attachment::is_ready))
    }

    /// Whether the draft can be dropped without losing anything.
    pub fn is_empty(&self) -> bool {
        self.text.text().trim().is_empty() && self.attachments.is_empty() && self.reply.is_none()
    }

    /// The Markdown to send: the quote of the message it replies to, the
    /// pictures and the text.
    pub fn content(&self) -> String {
        let quote = self.reply.as_ref().map(Reply::quote);
        let links: Vec<String> = self
            .attachments
            .iter()
            .filter_map(|attachment| match &attachment.state {
                Upload::Ready { url } => Some(format!("[{}]({url})", attachment.filename)),
                _ => None,
            })
            .collect();
        let mut parts: Vec<String> = quote.into_iter().collect();
        if !links.is_empty() {
            parts.push(links.join("\n") + "\n");
        }
        parts.push(self.text.text().trim().to_owned());
        parts.join("\n").trim_end().to_owned()
    }

    /// Take out what can be sent. Failed pictures stay for the next message.
    pub fn take(&mut self) -> Self {
        let (sent, failed): (Vec<Attachment>, Vec<Attachment>) =
            std::mem::take(&mut self.attachments)
                .into_iter()
                .partition(Attachment::is_ready);
        let next = Self {
            attachments: failed,
            ..Self::default()
        };
        Self {
            attachments: sent,
            ..std::mem::replace(self, next)
        }
    }

    /// Add the content of another draft to this one.
    pub fn absorb(&mut self, other: Self) {
        let (own, added) = (self.text.text(), other.text.text());
        if own.trim().is_empty() {
            self.text = other.text;
        } else if !added.trim().is_empty() {
            let joined = format!("{}\n\n{}", own.trim_end(), added.trim());
            self.text = text_editor::Content::with_text(&joined);
        }
        self.attachments.extend(other.attachments);
        if self.reply.is_none() {
            self.reply = other.reply;
        }
    }

    /// Remove the reply if its message moved to another topic without the rest.
    /// The text stays.
    pub fn relocate(&mut self, moves: &[Relocation]) {
        let is_gone = |reply: &mut Reply| {
            let mut moves = moves.iter().filter(|it| !it.is_whole && !it.is_respelled());
            moves.any(|it| it.ids.contains(&reply.message_id))
        };
        self.reply.take_if(is_gone);
    }
}
