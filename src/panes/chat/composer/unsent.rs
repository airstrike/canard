//! The drafts and edits of an account in the format for the disk. They are
//! saved so that they survive a restart of the app.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use ui::content::{image, text_editor};

use super::attachment::{self, Attachment, Pixels, Upload};
use super::draft::{Draft, Reply};
use super::edit::Edit;
use crate::panes::chat::place::Place;

/// The draft of a place.
#[derive(Serialize, Deserialize)]
pub struct Written {
    pub place: Place,
    pub text: String,
    #[serde(default)]
    pub reply: Option<Reply>,
    #[serde(default)]
    pub pictures: Vec<Picture>,
}

/// An unfinished edit of a sent message.
#[derive(Serialize, Deserialize)]
pub struct Changed {
    pub place: Place,
    pub id: i64,
    pub text: String,
    /// The text of the message on the server.
    pub original: String,
}

/// A picture in a draft.
#[derive(Serialize, Deserialize)]
pub struct Picture {
    filename: String,
    /// The picture as a PNG file in Base64. Empty if it could not be encoded,
    /// in which case only the preview is missing.
    png: String,
    state: State,
}

/// Whether the picture was uploaded.
#[derive(Serialize, Deserialize)]
enum State {
    Ready { url: String },
    Failed { reason: String },
}

impl Written {
    /// Save the draft of a place. A picture that is still uploading is saved as
    /// failed.
    pub fn new(place: &Place, draft: &Draft) -> Self {
        Self {
            place: place.clone(),
            text: draft.text.text(),
            reply: draft.reply.clone(),
            pictures: draft.attachments.iter().map(Picture::new).collect(),
        }
    }

    /// Restore the draft. Its pictures get ids starting at `next_id`.
    pub fn into_draft(self, next_id: &mut u64) -> Draft {
        let pictures = self.pictures.into_iter();
        let attachments = pictures.map(|picture| {
            let id = *next_id;
            *next_id += 1;
            picture.into_attachment(id)
        });
        Draft {
            text: text_editor::Content::with_text(self.text.trim_end()),
            attachments: attachments.collect(),
            reply: self.reply,
        }
    }
}

impl Changed {
    /// Save an edit.
    pub fn new(place: &Place, edit: &Edit) -> Self {
        Self {
            place: place.clone(),
            id: edit.id,
            text: edit.text.text(),
            original: edit.original().to_owned(),
        }
    }

    /// Restore the edit.
    pub fn into_edit(self, number: u64) -> Edit {
        let mut edit = Edit::new(number, self.id, self.original);
        edit.text = text_editor::Content::with_text(self.text.trim_end());
        edit
    }
}

impl Picture {
    fn new(attachment: &Attachment) -> Self {
        let png = match &attachment.handle {
            image::Handle::Bytes(_, bytes) => bytes.to_vec(),
            image::Handle::Rgba {
                width,
                height,
                pixels,
                ..
            } => {
                let pixels = Pixels {
                    rgba: pixels.to_vec(),
                    width: *width,
                    height: *height,
                };
                pixels.encode().unwrap_or_default()
            }
            image::Handle::Path(..) => Vec::new(),
        };
        let state = match &attachment.state {
            Upload::Ready { url } => State::Ready { url: url.clone() },
            Upload::Failed { error } => State::Failed {
                reason: error.to_string(),
            },
            Upload::Uploading => State::Failed {
                reason: attachment::Error::Disconnected.to_string(),
            },
        };
        Self {
            filename: attachment.filename.clone(),
            png: BASE64_STANDARD.encode(png),
            state,
        }
    }

    fn into_attachment(self, id: u64) -> Attachment {
        let png = BASE64_STANDARD.decode(self.png).unwrap_or_default();
        Attachment {
            id,
            filename: self.filename,
            handle: image::Handle::from_bytes(png),
            state: match self.state {
                State::Ready { url } => Upload::Ready { url },
                State::Failed { reason } => Upload::Failed {
                    error: attachment::Error::Earlier(reason),
                },
            },
        }
    }
}
