//! What linked pages say of themselves, where the server shows nothing of
//! them. Each is looked up while a message that links to it is near.

use std::collections::{HashMap, VecDeque};

use canard_client::address::Url;
use canard_client::site::Page;
use ui::runtime::{Task, task};

use crate::embeds::{Cache, Hit};

/// How many pages are looked up at the same time.
const MAX_VISITS: usize = 3;

/// What was found of a page.
#[derive(Debug, Clone)]
pub struct Visited {
    url: Url,
    /// In a box, as messages are to be small.
    hit: Hit<Box<Page>>,
}

/// How far a page is.
enum State {
    Settled,
    Waiting,
    /// Dropping this cancels the visit.
    Visiting {
        _visit: task::Handle,
    },
}

/// A page, and how many messages with it are near.
struct Entry {
    state: State,
    /// What it says. It stays while that is looked up again.
    page: Option<Box<Page>>,
    /// When to look it up again, in seconds since 1970. `None` if it is dropped
    /// once it is far away.
    until: Option<i64>,
    near: usize,
}

impl Entry {
    /// Look it up no longer. Returns whether it is still of use.
    fn stop(&mut self) -> bool {
        let is_known = matches!(self.state, State::Settled) || self.page.is_some();
        self.state = State::Settled;
        is_known && self.until.is_some()
    }
}

/// The pages that messages link to.
pub struct Pages {
    cache: Cache,
    known: HashMap<Url, Entry>,
    /// The pages that wait, in the order they came near.
    queue: VecDeque<Url>,
}

impl Default for Pages {
    fn default() -> Self {
        Self {
            cache: Cache::shared(),
            known: HashMap::new(),
            queue: VecDeque::new(),
        }
    }
}

impl Pages {
    /// Where pages and their pictures are looked up.
    pub fn cache(&self) -> &Cache {
        &self.cache
    }

    /// What a page says of itself, once that is known.
    pub fn get(&self, url: &Url) -> Option<&Page> {
        self.known.get(url)?.page.as_deref()
    }

    /// A message with links to these pages came near at the time `now`.
    pub fn approach(&mut self, urls: Vec<Url>, now: i64) -> Task<Visited> {
        for url in urls {
            let entry = self.known.entry(url.clone()).or_insert(Entry {
                state: State::Settled,
                page: None,
                until: Some(now),
                near: 0,
            });
            entry.near += 1;
            let is_old = entry.until.is_none_or(|until| until <= now);
            if is_old && matches!(entry.state, State::Settled) {
                entry.state = State::Waiting;
                self.queue.push_back(url);
            }
        }
        self.visit(now)
    }

    /// A message with links to these pages is far away. They are left alone
    /// unless another one waits for them.
    pub fn leave(&mut self, urls: &[Url], now: i64) -> Task<Visited> {
        for url in urls {
            let Some(entry) = self.known.get_mut(url) else {
                continue;
            };
            entry.near = entry.near.saturating_sub(1);
            if entry.near == 0 {
                self.queue.retain(|waiting| waiting != url);
                if !entry.stop() {
                    self.known.remove(url);
                }
            }
        }
        self.visit(now)
    }

    /// Cancel every visit.
    pub fn stop(&mut self) {
        self.queue.clear();
        self.known.retain(|_, entry| {
            entry.near = 0;
            entry.stop()
        });
    }

    /// Forget all pages, but those that are near only once they are not.
    pub fn forget(&mut self) {
        self.known.retain(|_, entry| {
            entry.until = None;
            entry.near > 0
        });
    }

    /// Take in what was found. A visit that was cancelled can still have been
    /// on its way, and doesn't count.
    pub fn settle(&mut self, Visited { url, hit }: Visited, now: i64) -> Task<Visited> {
        if let Some(entry) = self.known.get_mut(&url)
            && !matches!(entry.state, State::Settled)
        {
            *entry = Entry {
                state: State::Settled,
                page: hit.content,
                until: Some(hit.until),
                near: entry.near,
            };
        }
        self.visit(now)
    }

    /// Look up the pages that wait, a few at a time.
    fn visit(&mut self, now: i64) -> Task<Visited> {
        let is_visiting = |entry: &&Entry| matches!(entry.state, State::Visiting { .. });
        let mut visiting = self.known.values().filter(is_visiting).count();
        let mut tasks = Vec::new();
        while visiting < MAX_VISITS
            && let Some(url) = self.queue.pop_front()
        {
            let Some(entry) = self.known.get_mut(&url) else {
                continue;
            };
            let cache = self.cache.clone();
            let (task, visit) = Task::future(async move {
                let Hit { content, until } = cache.page(&url, now).await;
                let content = content.map(Box::new);
                Visited {
                    url,
                    hit: Hit { content, until },
                }
            })
            .abortable();
            entry.state = State::Visiting {
                _visit: visit.abort_on_drop(),
            };
            visiting += 1;
            tasks.push(task);
        }
        Task::batch(tasks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use ui::testing;

    const NOW: i64 = 1_800_000_000;
    const DAY: i64 = 24 * 60 * 60;

    fn url(server: &fake::Server, path: &str) -> Url {
        fixture::elsewhere(server).join(path).unwrap()
    }

    /// Wait for the visits, and for those that follow.
    async fn settle(pages: &mut Pages, task: Task<Visited>, now: i64) {
        let mut visits = testing::finish(task).await;
        while let Some(visited) = visits.pop() {
            let task = pages.settle(visited, now);
            visits.extend(testing::finish(task).await);
        }
    }

    #[tokio::test]
    async fn a_page_is_visited_once_whether_it_says_something_or_not() {
        let (server, _client) = fixture::server().await;
        let urls = ["almanac", "gone", "bare"].map(|name| url(&server, name));
        let mut pages = Pages::default();
        server.requests();
        let task = pages.approach([urls.clone(), urls.clone()].concat(), NOW);
        settle(&mut pages, task, NOW).await;
        assert_eq!(server.requests().len(), urls.len());
        let page = pages.get(&urls[0]).unwrap();
        assert_eq!(page.title, "Tide tables, retyped");
        assert!(pages.get(&urls[1]).is_none() && pages.get(&urls[2]).is_none());
        // They come near again.
        let _ = pages.leave(&urls, NOW);
        assert_eq!(pages.approach(urls.to_vec(), NOW).units(), 0);
    }

    #[tokio::test]
    async fn a_page_that_stays_open_for_days_is_looked_up_again() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "edition");
        let mut pages = Pages::default();
        let task = pages.approach(vec![page.clone()], NOW);
        settle(&mut pages, task, NOW).await;
        server.set("edition", "2").unwrap();
        for title in ["First edition", "Second edition"] {
            let later = NOW + 2 * DAY;
            let task = pages.approach(vec![page.clone()], later);
            // The old words stay meanwhile.
            assert_eq!(pages.get(&page).unwrap().title, "First edition");
            settle(&mut pages, task, later).await;
            pages.cache().settle().await;
            assert_eq!(pages.get(&page).unwrap().title, title);
        }
    }

    #[tokio::test]
    async fn a_page_in_sight_is_forgotten_once_it_is_far_away() {
        let (server, _client) = fixture::server().await;
        let urls = ["almanac", "moved"].map(|name| url(&server, name));
        let mut pages = Pages::default();
        let task = pages.approach(urls.to_vec(), NOW);
        settle(&mut pages, task, NOW).await;
        let _ = pages.leave(&urls[1..], NOW);
        pages.forget();
        assert!(pages.get(&urls[0]).is_some() && pages.get(&urls[1]).is_none());
        let _ = pages.leave(&urls[..1], NOW);
        assert!(pages.known.is_empty());
    }

    #[tokio::test]
    async fn a_few_are_visited_at_once_and_those_far_away_not_at_all() {
        let (server, _client) = fixture::server().await;
        let urls: Vec<Url> = (0..10)
            .map(|number| url(&server, &format!("almanac?{number}")))
            .collect();
        let mut pages = Pages::default();
        let task = pages.approach(urls.clone(), NOW);
        assert_eq!(pages.queue.len(), urls.len() - MAX_VISITS);
        // Those that were let go make room for the last ones, which go too.
        let more = pages.leave(&urls, NOW);
        assert!(pages.queue.is_empty() && pages.known.is_empty());
        assert!(testing::finish(Task::batch([task, more])).await.is_empty());

        let task = pages.approach(urls, NOW);
        pages.stop();
        assert!(testing::finish(task).await.is_empty());
    }
}
