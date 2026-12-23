//! What the pages say that messages link to, and their pictures, for all
//! accounts. It is kept on disk, so that each site is only asked now and then.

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

/// How many addresses are asked about again at the same time.
const MAX_REFRESHES: usize = 3;

/// What there is to show of an address.
#[derive(Debug, Clone)]
pub struct Hit<T> {
    pub content: Option<T>,
    /// When to look again, in seconds since 1970.
    pub until: i64,
}

/// Something on a site.
#[derive(Debug, Clone)]
enum Address {
    Page(Url),
    Picture(Picture),
}

impl Address {
    fn page(url: &Url) -> Self {
        // A site never hears of the part of a page that is meant.
        let mut url = url.clone();
        url.set_fragment(None);
        Self::Page(url)
    }

    /// What tells it from all others.
    fn text(&self) -> String {
        match self {
            Self::Page(url) => format!("page {url}"),
            Self::Picture(picture) => format!("picture {}", picture.address()),
        }
    }

    /// What it is, for the log. The rest of it is nobody's business.
    fn origin(&self) -> String {
        match self {
            Self::Page(url) => format!("a page on {}", url.host_str().unwrap_or_default()),
            Self::Picture(picture) => format!("the picture of a page on {}", picture.host()),
        }
    }
}

/// Looks things up on disk, and on their sites if they are not there or too
/// old. It is cheap to clone, and all clones are the same cache.
#[derive(Debug, Clone)]
pub struct Cache(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    visitor: Visitor,
    shelf: Mutex<Shelf>,
    /// Held by whoever asks a site about an address, by its text.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// What is asked again while the old answer is shown.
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

    /// Each test runs in its own thread, and must not find what another saved.
    /// None leaves this computer.
    #[cfg(test)]
    pub fn shared() -> Self {
        thread_local! {
            static SHARED: Cache = Cache::restarted();
        }

        SHARED.with(Self::clone)
    }

    /// The same as after a restart of the app.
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

    /// What a page says of itself.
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

    /// The picture of a page, no larger than a preview shows it.
    pub async fn picture(&self, picture: &Picture, now: i64) -> Hit<Bitmap> {
        let entry = self.get(Address::Picture(picture.clone()), now).await;
        let until = entry.as_ref().map_or(now, |entry| entry.until);
        let content = match entry.map(|entry| entry.content) {
            Some(Content::Picture(packed)) => Bitmap::unpack(packed).await.ok(),
            _ => None,
        };
        Hit { content, until }
    }

    /// The room that it takes on disk.
    pub async fn size(&self, now: i64) -> u64 {
        let size = self.with_shelf(move |shelf| shelf.size(now)).await;
        size.unwrap_or_default()
    }

    /// Forget everything. What is on its way is not kept either.
    pub async fn clear(&self) -> io::Result<()> {
        self.stop();
        let cleared = self.with_shelf(Shelf::clear).await;
        cleared.unwrap_or_else(|| Err(io::ErrorKind::Interrupted.into()))
    }

    /// Ask no site about what is known already.
    pub fn stop(&self) {
        lock(&self.0.refreshes).abort_all();
    }

    /// Wait for all that is asked again.
    #[cfg(test)]
    pub async fn settle(&self) {
        let mut refreshes = std::mem::take(&mut *lock(&self.0.refreshes));
        while refreshes.join_next().await.is_some() {}
    }

    /// What is known of an address. If that is too old, the site is asked
    /// meanwhile, and if there is nothing, it is asked first.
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

    /// Ask a site about an address in the background, unless someone does.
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

    /// Ask a site about an address, for whoever has the turn, and keep what it
    /// says. Someone else may have done so while this one waited.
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
                    news: answer
                        .news
                        .map(|page| page.map_or(Content::Nothing, Content::Page)),
                    terms: answer.terms,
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

    /// Whose turn it is to ask about an address.
    fn turn(&self, address: &Address) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = lock(&self.0.turns);
        // The others are over.
        turns.retain(|_, turn| Arc::strong_count(turn) > 1);
        turns.entry(address.text()).or_default().clone()
    }

    /// Do something with the files, away from the threads that must not wait.
    /// `None` if the app ends meanwhile.
    async fn with_shelf<T: Send + 'static>(
        &self,
        act: impl FnOnce(&mut Shelf) -> T + Send + 'static,
    ) -> Option<T> {
        let cache = self.clone();
        let done = spawn_blocking(move || act(&mut lock(&cache.0.shelf)));
        done.await.ok()
    }
}

/// Shrink a picture to what a preview shows of it.
async fn pack(answer: Answer<Vec<u8>>) -> Answer<Content> {
    let news = match answer.news {
        Some(bytes) => {
            let packed = spawn_blocking(move || bitmap::pack(bytes, SMALL)).await;
            let packed = packed.ok().and_then(Result::ok);
            Some(packed.map_or(Content::Nothing, Content::Picture))
        }
        None => None,
    };
    Answer {
        news,
        terms: answer.terms,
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

    /// The title of a page as a preview has it.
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
        // Whoever comes back looks again.
        assert_eq!(old.until, NOW + 2 * DAY);
        cache.settle().await;
        let new = title(&cache, &page, NOW + 2 * DAY).await;
        assert_eq!(new.unwrap(), "Second edition");
        assert_eq!(visits(&server), 1);
        // The same edition is not sent again, and counts for another day.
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
            // It is left alone for a while.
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
        // It asked for two hours.
        assert_eq!(visits(&server), 0);
        title(&cache, &busy, NOW + 2 * HOUR).await;
        assert_eq!(visits(&server), 1);
        title(&cache, &gone, NOW + DAY).await;
        title(&cache, &bare, NOW + DAY).await;
        assert_eq!(visits(&server), 2);
    }

    #[tokio::test]
    async fn a_site_that_was_not_reached_is_tried_again_soon_and_after_a_restart() {
        // Nobody listens there for now.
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
        // No name is known without a network.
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

    /// `PAGE=https://docs.iced.rs/ cargo test asks_a_real_site -- --ignored`
    #[tokio::test]
    #[ignore = "goes to a site on the internet"]
    async fn asks_a_real_site() {
        let page = Url::parse(&std::env::var("PAGE").unwrap()).unwrap();
        let cache = Cache::new(folder(), shelf::FILES, Visitor::default());
        let start = std::time::Instant::now();
        let hit = cache.page(&page, NOW).await;
        println!("{:?} after {:?}", hit, start.elapsed());
        // Nobody can be asked any longer.
        let restarted = Cache::restarted();
        let again = restarted.page(&page, NOW).await;
        assert_eq!(again.content, hit.content);
        assert!(again.content.is_some());
        println!("{} bytes on disk", restarted.size(NOW).await);
    }
}
