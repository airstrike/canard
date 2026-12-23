//! Changing a message that was sent.

use canard_client::error::Error;
use canard_client::{Client, api};
use ui::content::text_editor::{Action, Content, Motion};
use ui::runtime::Task;

/// A message whose words are being changed.
pub struct Edit {
    /// Tells it from others of the same message.
    pub number: u64,
    /// The message.
    pub id: i64,
    pub text: Content,
    /// What it says so far.
    original: String,
    /// The words that are on their way.
    saving: Option<String>,
    /// Whether the message was deleted. The words stay, to be copied.
    is_gone: bool,
    /// Whether something else was to be written before this is done.
    is_in_the_way: bool,
    error: Option<String>,
}

impl Edit {
    /// Start with the words that the message has.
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

    /// Take in what was typed. Words that are on their way stay as they are.
    pub fn perform(&mut self, action: Action) {
        self.is_in_the_way = false;
        self.text.perform(action);
    }

    /// Say that this has to be finished before something else is written.
    pub fn block(&mut self) {
        self.is_in_the_way = true;
    }

    /// What is wrong, if anything is.
    pub fn error(&self) -> Option<&str> {
        let waits = self
            .is_in_the_way
            .then_some("Finish your current message first.");
        self.error.as_deref().or(waits)
    }

    /// Whether the message would say the same.
    pub fn is_unchanged(&self) -> bool {
        self.text.text().trim() == self.original.trim()
    }

    /// What the message says so far.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// Whether its words are on their way.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Whether nothing is lost without it.
    pub fn is_settled(&self) -> bool {
        self.saving.is_none() && self.is_unchanged()
    }

    /// Whether there is something to save. A message can't be empty.
    pub fn is_ready(&self) -> bool {
        self.saving.is_none() && !self.is_gone && !self.text.text().trim().is_empty()
    }

    /// Give the message its new words.
    pub fn save(&mut self, client: &Client) -> Task<Result<(), Error>> {
        let content = self.text.text().trim().to_owned();
        self.saving = Some(content.clone());
        self.is_in_the_way = false;
        self.error = None;
        let (client, id) = (client.clone(), self.id);
        Task::future(async move { api::message::edit(&client, id, &content).await })
    }

    /// Take in that it was saved. Returns whether that is all: more can have
    /// been typed since then.
    pub fn settle(&mut self) -> bool {
        if let Some(saved) = self.saving.take() {
            self.original = saved;
        }
        self.is_unchanged()
    }

    /// Take in that the message was deleted.
    pub fn lose(&mut self) {
        self.is_gone = true;
        self.saving = None;
        self.error = Some("This message was deleted.".into());
    }

    /// Say why it was not saved.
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
