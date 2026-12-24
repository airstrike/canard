//! The edit of a sent message.

use canard_client::error::Error;
use canard_client::{Client, api};
use ui::content::text_editor::{Action, Content, Motion};
use ui::runtime::Task;

/// An unfinished edit of a message.
pub struct Edit {
    /// Tells this edit from other edits of the same message.
    pub number: u64,
    /// The id of the message.
    pub id: i64,
    pub text: Content,
    /// The current text of the message on the server.
    original: String,
    /// The text that is being saved.
    saving: Option<String>,
    /// Whether the message was deleted. The edited text stays, so it can be
    /// copied.
    is_gone: bool,
    /// Whether the user tried to start another edit or reply, so that an error
    /// shows.
    is_in_the_way: bool,
    error: Option<String>,
}

impl Edit {
    /// Start with the current text of the message.
    pub fn new(number: u64, id: i64, original: String) -> Self {
        let mut text = Content::with_text(&original);
        text.perform(Action::Move(Motion::DocumentEnd));
        Self {
            number,
            id,
            text,
            original,
            saving: None,
            is_gone: false,
            is_in_the_way: false,
            error: None,
        }
    }

    /// Apply an action to the text. A save in progress keeps the text it
    /// started with.
    pub fn perform(&mut self, action: Action) {
        self.is_in_the_way = false;
        self.text.perform(action);
    }

    /// Show the error that this edit has to be finished first.
    pub fn block(&mut self) {
        self.is_in_the_way = true;
    }

    /// The error to show below the composer, if there is one.
    pub fn error(&self) -> Option<&str> {
        let waits = self
            .is_in_the_way
            .then_some("Finish your current message first.");
        self.error.as_deref().or(waits)
    }

    /// Whether the text is the same as on the server.
    pub fn is_unchanged(&self) -> bool {
        self.text.text().trim() == self.original.trim()
    }

    /// The current text of the message on the server.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Whether the edit is being saved.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Whether the edit can be dropped without losing text.
    pub fn is_settled(&self) -> bool {
        self.saving.is_none() && self.is_unchanged()
    }

    /// Whether the edit can be saved. A message can't be empty.
    pub fn is_ready(&self) -> bool {
        self.saving.is_none() && !self.is_gone && !self.text.text().trim().is_empty()
    }

    /// Save the text to the server.
    pub fn save(&mut self, client: &Client) -> Task<Result<(), Error>> {
        let content = self.text.text().trim().to_owned();
        self.saving = Some(content.clone());
        self.is_in_the_way = false;
        self.error = None;
        let (client, id) = (client.clone(), self.id);
        Task::future(async move { api::message::edit(&client, id, &content).await })
    }

    /// The edit was saved. Returns whether it is finished: the user can have
    /// typed more in the meantime.
    pub fn settle(&mut self) -> bool {
        if let Some(saved) = self.saving.take() {
            self.original = saved;
        }
        self.is_unchanged()
    }

    /// The message was deleted.
    pub fn lose(&mut self) {
        self.is_gone = true;
        self.saving = None;
        self.error = Some("This message was deleted.".into());
    }

    /// Saving failed. Show the reason.
    pub fn fail(&mut self, error: &Error) {
        if self.is_gone {
            return;
        }
        self.saving = None;
        self.error = Some(match error {
            Error::Api { msg, .. } => format!("Couldn't save. {msg}"),
            _ => "Couldn't save. Check your connection.".into(),
        });
    }
}
