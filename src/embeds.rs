//! The cache of link previews: the texts and images of linked pages. All
//! accounts share it. It is kept on disk, so that a site is only visited again
//! when its entry is old.

mod entry;
mod shelf;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use canard_client::address::Url;
use canard_client::site::{Answer, Failure, Page, Picture, Visitor};
use tokio::sync::Semaphore;
use tokio::task::{JoinSet, spawn_blocking};

use self::entry::{Age, Content, Entry};
use self::shelf::{Limit, Shelf};
use crate::app::gallery::Bitmap;
use crate::app::gallery::bitmap::{self, SMALL};

/// How many old entries are refreshed at the same time.
const MAX_REFRESHES: usize = 3;

/// The result of a lookup in the cache.
#[derive(Debug, Clone)]
pub struct Hit<T> {
    pub content: Option<T>,
    /// When to look the address up again, in seconds since 1970.
    pub until: i64,
}

/// An address in the cache.
#[derive(Debug, Clone)]
enum Address {
    Page(Url),
    Picture(Picture),
}

impl Address {
    fn page(url: &Url) -> Self {
        // Fragments aren't sent to the site, so they make no difference.
        let mut url = url.clone();
        url.set_fragment(None);
        Self::Page(url)
    }

    /// The key of this address in the cache.
    fn text(&self) -> String {
        match self {
            Self::Page(url) => format!("page {url}"),
            Self::Picture(picture) => format!("picture {}", picture.address()),
        }
    }

    /// A description for the log. It only names the host, since the full
    /// address reveals what the user reads.
    fn origin(&self) -> String {
        match self {
            Self::Page(url) => format!("a page on {}", url.host_str().unwrap_or_default()),
            Self::Picture(picture) => format!("the picture of a page on {}", picture.host()),
        }
    }
}

/// Looks up previews on disk, and visits the site if there is none or it is too
/// old. Clones are cheap and share the same cache.
#[derive(Debug, Clone)]
pub struct Cache(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    visitor: Visitor,
    shelf: Mutex<Shelf>,
    /// A lock per address, by its text. It is held during a visit, so that the
    /// same address isn't visited twice at the same time.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// The visits that refresh old entries in the background.
    refreshes: Mutex<JoinSet<()>>,
    refreshing: Semaphore,
}

impl Cache {
    /// The cache that the whole app shares.
    #[cfg(not(test))]
    pub fn shared() -> Self {
        use std::sync::LazyLock;

        static SHARED: LazyLock<Cache> =
            LazyLock::new(|| Cache::new(folder(), shelf::FILES, Visitor::default()));

        SHARED.clone()
    }

    /// Each test runs in its own thread, and must not see the files of another.
    /// The visitor only reaches this computer.
    #[cfg(test)]
    pub fn shared() -> Self {
        thread_local! {
            static SHARED: Cache = Cache::restarted();
        }

        SHARED.with(Self::clone)
    }

    /// A new cache with the files on disk, as after a restart of the app.
    #[cfg(test)]
    pub fn restarted() -> Self {
        Self::new(folder(), shelf::FILES, crate::fixture::visitor())
    }

    fn new(folder: PathBuf, limit: Limit, visitor: Visitor) -> Self {
        Self(Arc::new(Inner {
            visitor,
            shelf: Mutex::new(Shelf::new(folder, limit)),
            turns: Mutex::default(),
            refreshes: Mutex::default(),
            refreshing: Semaphore::new(MAX_REFRESHES),
        }))
    }

    /// The preview of a page.
    pub async fn page(&self, url: &Url, now: i64) -> Hit<Page> {
        let Some(entry) = self.get(Address::page(url), now).await else {
            return Hit {
                content: None,
                until: now,
            };
        };
        let is_fresh = entry.age(now) == Age::Fresh;
        Hit {
            until: if is_fresh { entry.until } else { now },
            content: match entry.content {
                Content::Page(page) => Some(page),
                _ => None,
            },
        }
    }

    /// The image of a preview, scaled down to the size that is shown.
    pub async fn picture(&self, picture: &Picture, now: i64) -> Hit<Bitmap> {
        let entry = self.get(Address::Picture(picture.clone()), now).await;
        let until = entry.as_ref().map_or(now, |entry| entry.until);
        let content = match entry.map(|entry| entry.content) {
            Some(Content::Picture(packed)) => Bitmap::unpack(packed).await.ok(),
            _ => None,
        };
        Hit { content, until }
    }

    /// The size of the cache on disk, in bytes.
    pub async fn size(&self, now: i64) -> u64 {
        let size = self.with_shelf(move |shelf| shelf.size(now)).await;
        size.unwrap_or_default()
    }

    /// Delete everything. The results of visits that are still running are not
    /// saved.
    pub async fn clear(&self) -> io::Result<()> {
        self.stop();
        let cleared = self.with_shelf(Shelf::clear).await;
        cleared.unwrap_or_else(|| Err(io::ErrorKind::Interrupted.into()))
    }

    /// Cancel the visits that refresh old entries.
    pub fn stop(&self) {
        lock(&self.0.refreshes).abort_all();
    }

    /// Wait for all visits that refresh old entries.
    #[cfg(test)]
    pub async fn settle(&self) {
        let mut refreshes = std::mem::take(&mut *lock(&self.0.refreshes));
        while refreshes.join_next().await.is_some() {}
    }

    /// Look up an address. A stale entry is returned at once and refreshed in
    /// the background. Without a usable entry, this waits for the visit to the
    /// site.
    async fn get(&self, address: Address, now: i64) -> Option<Entry> {
        let text = address.text();
        let known = self.with_shelf(move |shelf| shelf.get(&text, now)).await?;
        match known.as_ref().map(|entry| entry.age(now)) {
            Some(Age::Fresh) => return known,
            Some(Age::Stale) => {
                self.refresh(address, now);
                return known;
            }
            Some(Age::Spent) | None => {}
        }
        let turn = self.turn(&address);
        let _turn = turn.lock().await;
        self.ask(&address, now).await
    }

    /// Refresh an address in the background, unless it is being visited
    /// already.
    fn refresh(&self, address: Address, now: i64) {
        let Ok(turn) = self.turn(&address).try_lock_owned() else {
            return;
        };
        let cache = self.clone();
        let mut refreshes = lock(&self.0.refreshes);
        while refreshes.try_join_next().is_some() {}
        refreshes.spawn(async move {
            let _turn = turn;
            let _permit = cache.0.refreshing.acquire().await;
            cache.ask(&address, now).await;
        });
    }

    /// Visit the site of an address and save the result. The caller must hold
    /// the lock of the address. If another task already refreshed the entry
    /// while the caller waited for the lock, that entry is returned.
    async fn ask(&self, address: &Address, now: i64) -> Option<Entry> {
        let text = address.text();
        let (old, generation) = self
            .with_shelf(move |shelf| (shelf.get(&text, now), shelf.generation))
            .await?;
        if old.as_ref().is_some_and(|old| old.age(now) == Age::Fresh) {
            return old;
        }
        let known = old.as_ref().map(|old| old.validator(now));
        let known = known.unwrap_or_default();
        let result = match address {
            Address::Page(url) => {
                let answer = self.0.visitor.page(url, &known).await;
                answer.map(|answer| Answer {
                    content: answer
                        .content
                        .map(|page| page.map_or(Content::Nothing, Content::Page)),
                    caching: answer.caching,
                })
            }
            Address::Picture(picture) => match self.0.visitor.picture(picture, &known).await {
                Ok(answer) => Ok(pack(answer).await),
                Err(failure) => Err(failure),
            },
        };
        if let Err(Failure { error, .. }) = &result {
            let origin = address.origin();
            tracing::debug!("There is nothing new of {origin}: {}", error.reason());
        }
        let entry = Entry::after(address.text(), old, result, now);
        let kept = entry.clone();
        self.with_shelf(move |shelf| shelf.put(kept, generation, now))
            .await;
        Some(entry)
    }

    /// The lock of an address.
    fn turn(&self, address: &Address) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = lock(&self.0.turns);
        // Remove the locks that nobody holds or waits for.
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        turns.entry(address.text()).or_default().clone()
    }

    /// Access the files on a thread for blocking work. `None` if the app is
    /// quitting.
    async fn with_shelf<T: Send + 'static>(
        &self,
        act: impl FnOnce(&mut Shelf) -> T + Send + 'static,
    ) -> Option<T> {
        let cache = self.clone();
        let done = spawn_blocking(move || act(&mut lock(&cache.0.shelf)));
        done.await.ok()
    }
}

/// Scale a downloaded image down to the size of a preview.
async fn pack(answer: Answer<Vec<u8>>) -> Answer<Content> {
    let news = match answer.content {
        Some(bytes) => {
            let packed = spawn_blocking(move || bitmap::pack(bytes, SMALL)).await;
            let packed = packed.ok().and_then(Result::ok);
            Some(packed.map_or(Content::Nothing, Content::Picture))
        }
        None => None,
    };
    Answer {
        content: news,
        caching: answer.caching,
    }
}

fn folder() -> PathBuf {
    let folder = crate::directory::cache().join("previews");
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    const NOW: i64 = 1_800_000_000;
    const HOUR: i64 = 60 * 60;
    const DAY: i64 = 24 * HOUR;

    fn url(server: &fake::Server, path: &str) -> Url {
        fixture::elsewhere(server).join(path).unwrap()
    }

    /// The title in the preview of a page.
    async fn title(cache: &Cache, url: &Url, now: i64) -> Option<String> {
        cache.page(url, now).await.content.map(|page| page.title)
    }

    fn visits(server: &fake::Server) -> usize {
        server.requests().len()
    }

    #[tokio::test]
    async fn an_address_is_asked_once_for_everyone_and_after_a_restart() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "almanac");
        let section = url(&server, "almanac#tables");
        server.requests();
        let cache = Cache::shared();
        let other = Cache::shared();
        let (one, two, three) = tokio::join!(
            cache.page(&page, NOW),
            other.page(&page, NOW),
            other.page(&section, NOW),
        );
        for hit in [&one, &two, &three] {
            assert_eq!(hit.content.as_ref().unwrap().title, "Tide tables, retyped");
            assert_eq!(hit.until, NOW + DAY);
        }
        let picture = one.content.unwrap().picture.unwrap();
        let (one, two) = tokio::join!(cache.picture(&picture, NOW), other.picture(&picture, NOW));
        assert_eq!(one.content.unwrap().pixels, two.content.unwrap().pixels);
        assert_eq!(visits(&server), 2);

        let restarted = Cache::restarted();
        assert!(title(&restarted, &page, NOW + DAY - 1).await.is_some());
        let picture = restarted.picture(&picture, NOW + DAY - 1).await;
        assert_eq!(picture.content.unwrap().pixels, (800, 420));
        assert_eq!(visits(&server), 0);
        assert!(restarted.size(NOW).await > 1000);
    }

    #[tokio::test]
    async fn someone_who_gives_up_leaves_the_visit_to_the_next() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "almanac");
        let cache = Cache::shared();
        let first = tokio::spawn({
            let (cache, page) = (cache.clone(), page.clone());
            async move { cache.page(&page, NOW).await }
        });
        tokio::task::yield_now().await;
        first.abort();
        assert!(title(&cache, &page, NOW).await.is_some());
    }

    #[tokio::test]
    async fn an_old_preview_shows_at_once_and_is_asked_about_meanwhile() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "edition");
        let cache = Cache::shared();
        assert_eq!(title(&cache, &page, NOW).await.unwrap(), "First edition");
        server.set("edition", "2").unwrap();
        server.requests();
        let old = cache.page(&page, NOW + 2 * DAY).await;
        assert_eq!(old.content.unwrap().title, "First edition");
        // The entry was stale, so a later lookup should check again right away.
        assert_eq!(old.until, NOW + 2 * DAY);
        cache.settle().await;
        let new = title(&cache, &page, NOW + 2 * DAY).await;
        assert_eq!(new.unwrap(), "Second edition");
        assert_eq!(visits(&server), 1);
        // The site answers that the page is unchanged, which keeps the entry
        // fresh for another day.
        cache.page(&page, NOW + 4 * DAY).await;
        cache.settle().await;
        let same = cache.page(&page, NOW + 4 * DAY).await;
        assert_eq!(same.content.unwrap().title, "Second edition");
        assert_eq!(same.until, NOW + 5 * DAY);
        assert_eq!(
            server.requests(),
            ["GET /pages/edition", "unchanged /pages/edition"]
        );
    }

    #[tokio::test]
    async fn an_old_preview_stays_while_its_site_has_trouble() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "edition");
        let cache = Cache::shared();
        cache.page(&page, NOW).await;
        server.set("pages", "fail").unwrap();
        server.requests();
        for (now, count) in [
            (NOW + 2 * DAY, 1),
            // The site isn't visited again within an hour of a failure.
            (NOW + 2 * DAY + HOUR - 1, 0),
            (NOW + 2 * DAY + HOUR, 1),
        ] {
            assert!(title(&cache, &page, now).await.is_some());
            cache.settle().await;
            assert_eq!(visits(&server), count);
        }
        assert_eq!(title(&cache, &page, NOW + 30 * DAY).await, None);
        assert_eq!(visits(&server), 1);
    }

    #[tokio::test]
    async fn failures_are_remembered_after_a_restart() {
        let (server, _client) = fixture::server().await;
        let gone = url(&server, "gone");
        let busy = url(&server, "busy");
        let bare = url(&server, "bare");
        for page in [&gone, &busy, &bare] {
            assert_eq!(title(&Cache::shared(), page, NOW).await, None);
        }
        server.requests();
        let cache = Cache::restarted();
        for page in [&gone, &busy, &bare] {
            assert_eq!(title(&cache, page, NOW + HOUR).await, None);
        }
        // The site at `busy` asked to wait two hours.
        assert_eq!(visits(&server), 0);
        title(&cache, &busy, NOW + 2 * HOUR).await;
        assert_eq!(visits(&server), 1);
        title(&cache, &gone, NOW + DAY).await;
        title(&cache, &bare, NOW + DAY).await;
        assert_eq!(visits(&server), 2);
    }

    #[tokio::test]
    async fn a_site_that_was_not_reached_is_tried_again_soon_and_after_a_restart() {
        // A port that nothing listens on yet.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let page = Url::parse(&format!("http://pages.example:{port}/pages/almanac")).unwrap();
        let cache = Cache::shared();
        let lost = cache.page(&page, NOW).await;
        assert!(lost.content.is_none());
        assert_eq!(lost.until, NOW + 300);
        assert_eq!(cache.size(NOW).await, 0);

        let server = fake::Server::start(fake::Community::Tidepool, port).await;
        let server = server.unwrap();
        assert_eq!(title(&cache, &page, NOW + 299).await, None);
        assert_eq!(visits(&server), 0);
        assert!(title(&Cache::restarted(), &page, NOW).await.is_some());
        assert!(title(&cache, &page, NOW + 300).await.is_some());
    }

    #[tokio::test]
    async fn an_old_preview_is_left_as_it_is_while_there_is_no_network() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "almanac");
        title(&Cache::shared(), &page, NOW).await;
        let later = NOW + 2 * DAY;
        // A visitor that can't look up any host name, as without a network.
        let offline = Cache::new(folder(), shelf::FILES, Visitor::within(&[]));
        for until in [later, later + 300] {
            let hit = offline.page(&page, later).await;
            assert!(hit.content.is_some());
            assert_eq!(hit.until, until);
            offline.settle().await;
        }
        server.requests();
        let cache = Cache::restarted();
        assert!(title(&cache, &page, later).await.is_some());
        cache.settle().await;
        assert_eq!(visits(&server), 1);
    }

    #[tokio::test]
    async fn a_page_that_wants_to_be_on_no_disk_is_asked_again_after_a_restart() {
        let (server, _client) = fixture::server().await;
        let page = url(&server, "secret");
        let cache = Cache::shared();
        for _ in 0..2 {
            assert_eq!(title(&cache, &page, NOW).await.unwrap(), "For your eyes");
        }
        assert_eq!(cache.size(NOW).await, 0);
        server.requests();
        assert!(title(&Cache::restarted(), &page, NOW).await.is_some());
        assert_eq!(visits(&server), 1);
    }

    #[tokio::test]
    async fn nothing_is_left_once_it_is_cleared() {
        let (server, _client) = fixture::server().await;
        let cache = Cache::shared();
        let pages = ["almanac", "secret"].map(|name| url(&server, name));
        for page in &pages {
            cache.page(page, NOW).await;
        }
        assert!(cache.size(NOW).await > 0);
        cache.clear().await.unwrap();
        assert_eq!(cache.size(NOW).await, 0);
        assert!(!folder().exists());
        server.requests();
        for page in &pages {
            assert!(title(&cache, page, NOW).await.is_some());
        }
        assert_eq!(visits(&server), 2);
        cache.clear().await.unwrap();
        cache.clear().await.unwrap();
    }

    #[tokio::test]
    async fn a_page_that_sends_its_visitors_on_is_known_by_its_own_address() {
        let (server, _client) = fixture::server().await;
        let cache = Cache::shared();
        let moved = url(&server, "moved");
        for _ in 0..2 {
            let found = title(&cache, &moved, NOW).await;
            assert_eq!(found.unwrap(), "Tide tables, retyped");
        }
        assert_eq!(title(&cache, &url(&server, "circle"), NOW).await, None);
        let requests = server.requests();
        assert_eq!(requests[..2], ["GET /pages/moved", "GET /pages/almanac"]);
        assert_eq!(requests.len(), 2 + 6);
    }

    /// Run with `PAGE=https://docs.iced.rs/ cargo test asks_a_real_site --
    /// --ignored`.
    #[tokio::test]
    #[ignore = "goes to a site on the internet"]
    async fn asks_a_real_site() {
        let page = Url::parse(&std::env::var("PAGE").unwrap()).unwrap();
        let cache = Cache::new(folder(), shelf::FILES, Visitor::default());
        let start = std::time::Instant::now();
        let hit = cache.page(&page, NOW).await;
        println!("{:?} after {:?}", hit, start.elapsed());
        // This cache can't visit the site, so the result comes from disk.
        let restarted = Cache::restarted();
        let again = restarted.page(&page, NOW).await;
        assert_eq!(again.content, hit.content);
        assert!(again.content.is_some());
        println!("{} bytes on disk", restarted.size(NOW).await);
    }
}
