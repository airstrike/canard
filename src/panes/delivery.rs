//! Sending a message exactly once, even if the server's answer to an earlier
//! attempt was lost.

use std::collections::HashSet;

use canard_client::error::Error;
use canard_client::{Client, api};
use canard_model::people::People;
use serde::{Deserialize, Serialize};

use crate::panes::relocation::Topic;

/// The recipient of a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum To {
    Topic(Topic),
    /// A direct message to these people, including the signed-in user.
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

/// A message to send, with the state of the attempts to send it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub to: To,
    pub content: String,
    /// Other topics where the message can be: earlier names of its topic, or a
    /// topic in a channel that the user is not subscribed to.
    pub others: Vec<Topic>,
    /// The id of the user's newest message from before the first attempt, or 0
    /// if there was none. `None` before the first attempt.
    pub after: Option<i64>,
    /// Whether an attempt got no answer, so the message may have been sent.
    pub is_uncertain: bool,
}

/// A failed or uncertain attempt to send a message.
#[derive(Debug, Clone)]
pub struct Failure {
    /// The message with its updated state, for the next attempt.
    pub request: Message,
    pub error: Error,
}

impl Failure {
    /// The error message to show to the user.
    pub fn reason(&self) -> String {
        match &self.error {
            Error::Api { msg, .. } => format!("Couldn't send. {msg}"),
            _ if self.request.is_uncertain => "This may not have been sent.".into(),
            _ => "Couldn't send. Check your connection.".into(),
        }
    }
}

impl Message {
    /// A message that was not sent yet.
    pub fn new(to: To, content: String) -> Self {
        Self {
            to,
            content,
            others: Vec::new(),
            after: None,
            is_uncertain: false,
        }
    }

    /// Copy the state of the attempts from a `failed` message. The recipient is
    /// kept, because the topic can have been renamed since.
    pub fn learn(&mut self, failed: Self) {
        self.after = failed.after;
        self.is_uncertain = failed.is_uncertain;
    }

    /// Send the message, unless an earlier attempt turns out to have arrived.
    /// Returns the id of the message. `others` are the ids of messages with the
    /// same text that are known to be different ones.
    pub async fn deliver(
        mut self,
        client: Client,
        others: HashSet<i64>,
    ) -> Result<i64, Box<Failure>> {
        match self.attempt(&client, &others).await {
            Ok(id) => Ok(id),
            Err(error) => Err(Box::new(Failure {
                request: self,
                error,
            })),
        }
    }

    async fn attempt(&mut self, client: &Client, others: &HashSet<i64>) -> Result<i64, Error> {
        if self.after.is_none() {
            self.after = Some(api::message::newest_sent(client).await?.unwrap_or(0));
        }
        if self.is_uncertain
            && let Some(id) = self.find(client, others).await?
        {
            return Ok(id);
        }
        let content = &self.content;
        let sent = match &self.to {
            To::Topic(Topic { stream_id, name }) => {
                api::message::send(client, *stream_id, name.as_str(), content).await
            }
            To::Direct(people) => api::message::send_direct(client, people, content).await,
        };
        self.is_uncertain = match &sent {
            Ok(_) | Err(Error::Api { .. }) => false,
            Err(error) => !error.is_unreachable(),
        };
        sent
    }

    /// Check whether an uncertain attempt arrived. Returns the id of the
    /// message if it did.
    pub async fn confirm(self, client: Client, others: HashSet<i64>) -> Result<Option<i64>, Error> {
        self.find(&client, &others).await
    }

    /// Look for the message of an uncertain attempt on the server: in its
    /// topic, or else where it was moved from there, or in the same direct
    /// conversation. A message with the same text elsewhere is a different one.
    async fn find(&self, client: &Client, others: &HashSet<i64>) -> Result<Option<i64>, Error> {
        let Some(after) = self.after else {
            return Ok(None);
        };
        let mut found = api::message::find_sent(client, &self.content, after).await?;
        found.retain(|it| !others.contains(&it.id));
        let topic = match &self.to {
            To::Topic(topic) => topic,
            To::Direct(people) => {
                let own = found.iter().find(|it| it.is_with(people));
                return Ok(own.map(|it| it.id));
            }
        };
        let is_in = |it: &&api::message::Sent| it.is_in(topic.stream_id, &topic.name);
        let can_be_in = |it: &&api::message::Sent| {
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
    async fn a_message_whose_response_was_lost_is_not_sent_twice() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let request = Message::new(boats(), "ahoy".into());
        let failure = request
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(failure.request.is_uncertain);
        let again = failure.request.clone();
        let id = again.deliver(client.clone(), HashSet::new()).await.unwrap();
        assert_eq!(count(&client, "ahoy").await, 1);
        // A message with the same text that was sent since then is a different
        // one.
        failure
            .request
            .deliver(client.clone(), HashSet::from([id]))
            .await
            .unwrap();
        assert_eq!(count(&client, "ahoy").await, 2);
    }

    #[tokio::test]
    async fn a_message_to_the_general_chat_of_an_older_server_is_not_sent_twice() {
        let (server, client) = fixture::server().await;
        server.set("old", "true").unwrap();
        server.set("sends", "lost").unwrap();
        let request = Message::new(To::Topic(Topic::new(GENERAL, "")), "ahoy".into());
        let failure = request
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(failure.request.is_uncertain);
        let again = failure
            .request
            .deliver(client.clone(), HashSet::new())
            .await;
        assert!(again.is_ok());
        let narrow = api::message::channel_narrow(GENERAL);
        let page = api::message::get(&client, api::message::Range::newest(&narrow, 50)).await;
        let messages = page.unwrap().messages;
        assert_eq!(messages.iter().filter(|it| it.content == "ahoy").count(), 1);
    }

    #[tokio::test]
    async fn a_message_without_a_connection_was_certainly_not_sent() {
        let nowhere = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut request = Message::new(boats(), "ahoy".into());
        request.after = Some(0);
        let failure = request.deliver(nowhere, HashSet::new()).await.unwrap_err();
        assert!(!failure.request.is_uncertain);
        assert_eq!(failure.reason(), "Couldn't send. Check your connection.");
    }

    #[tokio::test]
    async fn the_same_text_in_another_topic_is_not_taken_for_the_message() {
        let (server, client) = fixture::server().await;
        server.set("sends", "lost").unwrap();
        let request = Message::new(boats(), "ahoy".into());
        let sent = request.deliver(client.clone(), HashSet::new()).await;
        let request = sent.unwrap_err().request;
        assert!(request.is_uncertain);
        // The message did not arrive, and the user sent the same text from
        // another device.
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        api::message::delete(&client, own).await.unwrap();
        let other = api::message::send(&client, GENERAL, "lunch", "ahoy").await;
        let other = other.unwrap();
        let found = request
            .clone()
            .confirm(client.clone(), HashSet::new())
            .await;
        assert_eq!(found.unwrap(), None);
        // Not even if that message was moved from a third topic.
        api::message::rename_topic(&client, other, "dinner")
            .await
            .unwrap();
        let id = request
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap();
        assert_ne!(id, other);
        assert_eq!(count(&client, "ahoy").await, 1);
    }

    #[tokio::test]
    async fn a_message_is_found_first_in_its_own_topic() {
        let (server, client) = fixture::server().await;
        let after = api::message::newest_sent(&client).await.unwrap();
        // This older message was in the topic, and was moved to another one.
        let moved = api::message::send(&client, GENERAL, "boats", "ahoy").await;
        let moved = moved.unwrap();
        api::message::rename_topic(&client, moved, "ships")
            .await
            .unwrap();
        server.set("sends", "lost").unwrap();
        let mut request = Message::new(boats(), "ahoy".into());
        request.after = after.or(Some(0));
        let sent = request.deliver(client.clone(), HashSet::new()).await;
        let request = sent.unwrap_err().request;
        let own = api::message::newest_of_topic(&client, GENERAL, "boats").await;
        let own = own.unwrap().unwrap().id;
        let confirm = |others| request.clone().confirm(client.clone(), others);
        assert_eq!(confirm(HashSet::new()).await.unwrap(), Some(own));
        // The moved message counts if there is no other.
        let found = confirm(HashSet::from([own])).await;
        assert_eq!(found.unwrap(), Some(moved));
    }

    #[tokio::test]
    async fn a_message_that_was_refused_is_sent_again() {
        let (server, client) = fixture::server().await;
        server.set("sends", "once").unwrap();
        let request = Message::new(boats(), "ahoy".into());
        let failure = request
            .deliver(client.clone(), HashSet::new())
            .await
            .unwrap_err();
        assert!(!failure.request.is_uncertain);
        let again = failure
            .request
            .deliver(client.clone(), HashSet::new())
            .await;
        assert!(again.is_ok());
        assert_eq!(count(&client, "ahoy").await, 1);
    }
}
