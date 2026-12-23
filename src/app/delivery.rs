//! Sending a message so that it arrives exactly once, also when the answer to
//! an attempt was lost.

use std::collections::HashSet;

use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::people::People;
use serde::{Deserialize, Serialize};

use crate::app::relocation::Topic;

/// Where a message goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum To {
    Topic(Topic),
    /// To these people, the signed-in person included.
    Direct(People),
}

impl To {
    /// The topic, unless it is a direct message.
    pub fn topic(&self) -> Option<&Topic> {
        match self {
            Self::Topic(topic) => Some(topic),
            Self::Direct(_) => None,
        }
    }
}

/// What is sent, and what is known of attempts to do so.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Letter {
    pub to: To,
    pub content: String,
    /// Where it can be as well: its topic had other names, or left for a
    /// channel that is out of reach.
    pub others: Vec<Topic>,
    /// The newest message from before the first attempt, if any was known.
    pub after: Option<i64>,
    /// Whether an attempt got no answer, so that it may have arrived.
    pub is_uncertain: bool,
}

/// Why a letter is not known to have arrived.
#[derive(Debug, Clone)]
pub struct Failure {
    /// What the next attempt has to know.
    pub letter: Letter,
    pub error: Error,
}

impl Failure {
    /// What to tell the person who wrote the letter.
    pub fn reason(&self) -> String {
        match &self.error {
            Error::Api { msg, .. } => format!("Couldn't send. {msg}"),
            _ if self.letter.is_uncertain => "This may not have been sent.".into(),
            _ => "Couldn't send. Check your connection.".into(),
        }
    }
}

impl Letter {
    /// Write to a topic, or to someone.
    pub fn new(to: To, content: String) -> Self {
        Self {
            to,
            content,
            others: Vec::new(),
            after: None,
            is_uncertain: false,
        }
    }

    /// Take in what is known since an attempt that failed. Its topic can have
    /// another name by now, which stays.
    pub fn learn(&mut self, failed: Self) {
        self.after = failed.after;
        self.is_uncertain = failed.is_uncertain;
    }

    /// Send it, unless an earlier attempt turns out to have arrived. Returns
    /// the id of the message, which is none of the `others` that are
    /// accounted for.
    pub async fn deliver(
        mut self,
        client: Client,
        others: HashSet<i64>,
    ) -> Result<i64, Box<Failure>> {
        match self.attempt(&client, &others).await {
            Ok(id) => Ok(id),
            Err(error) => Err(Box::new(Failure {
                letter: self,
                error,
            })),
        }
    }

    async fn attempt(&mut self, client: &Client, others: &HashSet<i64>) -> Result<i64, Error> {
        if self.after.is_none() {
            self.after = Some(api::message::newest_own(client).await?.unwrap_or(0));
        }
        if self.is_uncertain
            && let Some(id) = self.find(client, others).await?
        {
            return Ok(id);
        }
        let content = &self.content;
        let sent = match &self.to {
            To::Topic(Topic { stream_id, name }) => {
                api::message::send(client, *stream_id, name, content).await
            }
            To::Direct(people) => api::message::send_direct(client, people, content).await,
        };
        self.is_uncertain = match &sent {
            Ok(_) | Err(Error::Api { .. }) => false,
            Err(error) => !error.is_unheard(),
        };
        sent
    }

    /// Find out whether an uncertain attempt arrived after all.
    pub async fn confirm(self, client: Client, others: HashSet<i64>) -> Result<Option<i64>, Error> {
        self.find(&client, &others).await
    }

    /// Look for the message that an uncertain attempt left on the server: in
    /// its topic, or else where it was moved from there, or in the same direct
    /// conversation. The same words elsewhere are another message.
    async fn find(&self, client: &Client, others: &HashSet<i64>) -> Result<Option<i64>, Error> {
        let Some(after) = self.after else {
            return Ok(None);
        };
        let mut found = api::message::find_own(client, &self.content, after).await?;
        found.retain(|it| !others.contains(&it.id));
        let topic = match &self.to {
            To::Topic(topic) => topic,
            To::Direct(people) => {
                let own = found.iter().find(|it| it.is_with(people));
                return Ok(own.map(|it| it.id));
            }
        };
        let is_in = |it: &&api::message::Own| it.is_in(topic.stream_id, &topic.name);
        let can_be_in = |it: &&api::message::Own| {
            let mut topics = self.others.iter().chain([topic]);
            topics.any(|topic| it.was_in(topic.stream_id, &topic.name))
        };
        let own = found.iter().find(is_in);
        let own = own.or_else(|| found.iter().find(can_be_in));
        Ok(own.map(|it| it.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    const GENERAL: i64 = 2;

    fn boats() -> To {
        To::Topic(Topic::new(GENERAL, "boats"))
    }

    async fn count(client: &Client, content: &str) -> usize {
        let narrow = api::message::topic_narrow(client, GENERAL, "boats");
        let page = api::message::get(client, api::message::Range::newest(&narrow, 50)).await;
        let messages = page.unwrap().messages;
        messages.iter().filter(|it| it.content == content).count()
    }

    #[tokio::test]
    async fn a_letter_whose_answer_was_lost_is_not_sent_twice() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let letter = Letter::new(boats(), "ahoy".into());
        let failure = letter
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(failure.letter.is_uncertain);
        let again = failure.letter.clone();
        let id = again.deliver(client.clone(), HashSet::new()).await.unwrap();
        assert_eq!(count(&client, "ahoy").await, 1);
        // The same words sent since then do not stand for it.
        failure
            .letter
            .deliver(client.clone(), HashSet::from([id]))
            .await
            .unwrap();
        assert_eq!(count(&client, "ahoy").await, 2);
    }

    #[tokio::test]
    async fn a_letter_to_the_general_chat_of_an_older_server_is_not_sent_twice() {
        let (server, client) = fixture::server().await;
        server.set("old", "true").unwrap();
        server.set("sends", "lost").unwrap();
        let letter = Letter::new(To::Topic(Topic::new(GENERAL, "")), "ahoy".into());
        let failure = letter
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(failure.letter.is_uncertain);
        let again = failure.letter.deliver(client.clone(), HashSet::new()).await;
        assert!(again.is_ok());
        let narrow = api::message::channel_narrow(GENERAL);
        let page = api::message::get(&client, api::message::Range::newest(&narrow, 50)).await;
        let messages = page.unwrap().messages;
        assert_eq!(messages.iter().filter(|it| it.content == "ahoy").count(), 1);
    }

    #[tokio::test]
    async fn a_letter_without_a_connection_was_certainly_not_sent() {
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut letter = Letter::new(boats(), "ahoy".into());
        letter.after = Some(0);
        let failure = letter.deliver(nowhere, HashSet::new()).await.unwrap_err();
        assert!(!failure.letter.is_uncertain);
        assert_eq!(failure.reason(), "Couldn't send. Check your connection.");
    }

    #[tokio::test]
    async fn the_same_words_in_another_topic_do_not_stand_for_a_letter() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let letter = Letter::new(boats(), "ahoy".into());
        let sent = letter.deliver(client.clone(), HashSet::new()).await;
        let letter = sent.unwrap_err().letter;
        assert!(letter.is_uncertain);
        // It did not arrive after all, and another device says the same.
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        api::message::delete(&client, own).await.unwrap();
        let other = api::message::send(&client, GENERAL, "lunch", "ahoy").await;
        let other = other.unwrap();
        let found = letter.clone().confirm(client.clone(), HashSet::new()).await;
        assert_eq!(found.unwrap(), None);
        // Not even if it came from a third topic.
        api::message::rename_topic(&client, other, "dinner")
            .await
            .unwrap();
        let id = letter
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap();
        assert_ne!(id, other);
        assert_eq!(count(&client, "ahoy").await, 1);
    }

    #[tokio::test]
    async fn a_letter_is_found_first_in_its_own_topic() {
        let (server, client) = fixture::server().await;
        let after = api::message::newest_own(&client).await.unwrap();
        // This one was in the topic once, and is older.
        let moved = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        let moved = moved.unwrap();
        api::message::rename_topic(&client, moved, "ships")
            .await
            .unwrap();
        server.set("sends", "lost").unwrap();
        let mut letter = Letter::new(boats(), "ahoy".into());
        letter.after = after.or(Some(0));
        let sent = letter.deliver(client.clone(), HashSet::new()).await;
        let letter = sent.unwrap_err().letter;
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        let confirm = |others| letter.clone().confirm(client.clone(), others);
        assert_eq!(confirm(HashSet::new()).await.unwrap(), Some(own));
        // What was renamed is as good if there is no other.
        let found = confirm(HashSet::from([own])).await;
        assert_eq!(found.unwrap(), Some(moved));
    }

    #[tokio::test]
    async fn a_letter_that_was_refused_is_sent_again() {
        let (server, client) = fixture::server().await;
        server.set("sends", "once").unwrap();
        let letter = Letter::new(boats(), "ahoy".into());
        let failure = letter
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(!failure.letter.is_uncertain);
        let again = failure.letter.deliver(client.clone(), HashSet::new()).await;
        assert!(again.is_ok());
        assert_eq!(count(&client, "ahoy").await, 1);
    }
}
