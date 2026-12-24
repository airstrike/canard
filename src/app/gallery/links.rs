//! The link previews that the server made for messages.

use std::collections::HashMap;

use canard_client::error::Error;
use canard_client::preview::{self, Preview};
use canard_client::{Client, api};
use ui::runtime::Task;

/// The previews of each message, by its id.
pub type Found = Vec<(i64, Vec<Preview>)>;

/// The answer to a request for the link previews of some messages.
#[derive(Debug, Clone)]
pub struct Loaded {
    ids: Vec<i64>,
    result: Result<Found, Error>,
}

/// The link previews from the server, by message.
#[derive(Default)]
pub struct Links {
    /// The previews of each message, by its id. `None` while they load.
    known: HashMap<i64, Option<Vec<Preview>>>,
}

impl Links {
    /// Load the previews of these messages, skipping those that were requested
    /// before.
    pub fn ask(&mut self, ids: impl IntoIterator<Item = i64>, client: &Client) -> Task<Loaded> {
        let mut unknown = Vec::new();
        for id in ids {
            self.known.entry(id).or_insert_with(|| {
                unknown.push(id);
                None
            });
        }
        if unknown.is_empty() {
            return Task::none();
        }
        let client = client.clone();
        Task::future(async move {
            let result = api::message::previews(&client, &unknown).await;
            Loaded {
                ids: unknown,
                result,
            }
        })
    }

    /// Handle an answer. If an event brought the previews of a message in the
    /// meantime, those are newer and are kept.
    pub fn settle(&mut self, Loaded { ids, result }: Loaded) {
        let found = result.unwrap_or_else(|error| {
            tracing::warn!("Failed to load the previews of links: {error}");
            Vec::new()
        });
        let is_answer = |previews: &Option<Vec<Preview>>| previews.is_none();
        for (id, previews) in found {
            if self.known.get(&id).is_some_and(is_answer) {
                self.known.insert(id, Some(once(previews)));
            }
        }
        // Messages without an answer can be requested again.
        for id in ids {
            if self.known.get(&id).is_some_and(is_answer) {
                self.known.remove(&id);
            }
        }
    }

    /// Take the previews from the HTML of a message that the server rendered
    /// again.
    pub fn learn(&mut self, id: i64, html: &str, server: &str) {
        let previews = once(preview::parse(server, html));
        self.known.insert(id, Some(previews));
    }

    /// The previews to show below a message.
    pub fn of(&self, id: i64) -> &[Preview] {
        let known = self.known.get(&id).and_then(Option::as_ref);
        known.map_or(&[], Vec::as_slice)
    }

    /// Whether the previews of a message are loading.
    pub fn is_loading(&self, id: i64) -> bool {
        matches!(self.known.get(&id), Some(None))
    }
}

/// Remove previews with the same URL.
fn once(previews: Vec<Preview>) -> Vec<Preview> {
    let mut kept: Vec<Preview> = Vec::new();
    for preview in previews {
        if !kept.iter().any(|it| it.url == preview.url) {
            kept.push(preview);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://chat.example.com";

    fn client() -> Client {
        Client::new("http://127.0.0.1:1", "a@b.example", "none")
    }

    fn page(name: &str) -> String {
        format!(
            r#"<div class="message_embed"><a class="message_embed_image" href="https://a.example/{name}"></a><div class="data-container"><div class="message_embed_title"><a href="https://a.example/{name}">{name}</a></div></div></div>"#
        )
    }

    #[test]
    fn what_was_heard_since_the_question_outlives_the_answer() {
        let mut links = Links::default();
        let _ = links.ask([1, 2, 3], &client());
        assert!(links.is_loading(1));
        links.learn(1, &page("new"), SERVER);
        let old = preview::parse(SERVER, &page("old"));
        links.settle(Loaded {
            ids: vec![1, 2, 3],
            result: Ok(vec![(1, old.clone()), (2, old)]),
        });
        assert_eq!(links.of(1)[0].title.as_deref(), Some("new"));
        assert_eq!(links.of(2)[0].title.as_deref(), Some("old"));
        assert!(!links.is_loading(3) && links.of(3).is_empty());
    }

    #[test]
    fn a_question_that_failed_can_be_asked_again() {
        let mut links = Links::default();
        assert_eq!(links.ask([1], &client()).units(), 1);
        assert_eq!(links.ask([1], &client()).units(), 0);
        links.settle(Loaded {
            ids: vec![1],
            result: Err(crate::fixture::lost()),
        });
        assert_eq!(links.ask([1], &client()).units(), 1);
    }

    #[test]
    fn a_page_shows_once() {
        let mut links = Links::default();
        let html: String = ["a", "a", "b"].map(page).concat();
        links.learn(1, &html, SERVER);
        let titles: Vec<_> = links
            .of(1)
            .iter()
            .filter_map(|it| it.title.as_deref())
            .collect();
        assert_eq!(titles, ["a", "b"]);
    }
}
