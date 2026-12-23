//! The pictures in messages: loading them while they are in sight, keeping a
//! limited number, and showing one of them large.

pub(crate) mod bitmap;
pub mod links;
mod pages;

use std::collections::{HashMap, VecDeque};

use canard_client::address::Url;
use canard_client::error::Error;
use canard_client::preview::{self, Preview};
use canard_client::site::{self, Page};
use canard_client::{Client, api, upload};
use ui::component::embed::{self, embed};
use ui::component::forum::Corners;
use ui::component::lightbox::{self, lightbox};
use ui::component::thumbnail::{self, Pixels, Room, thumbnail};
use ui::interaction::sensor;
use ui::runtime::{Task, task};
use ui::{Element, Widget};

use self::bitmap::{LARGE, SMALL};
use self::links::Links;
use self::pages::Pages;
use crate::app::chat::content;
use crate::app::chat::content::links::Link;
use crate::app::chat::time;
use crate::embeds;

pub use bitmap::Bitmap;

/// How many pictures load at the same time.
const MAX_LOADING: usize = 4;

/// How much memory pictures can take. Those in sight stay whatever they take.
const LIMIT: usize = 96 * 1024 * 1024;

/// How far outside the window a picture starts to load.
const AHEAD: f32 = 600.0;

/// The most previews to show of one message.
const MOST: usize = 5;

/// Where a picture comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// Someone uploaded it.
    Upload(upload::Path),
    /// It belongs to a page that a message links to.
    Link(preview::Picture),
    /// The same, but the page names it itself, and nobody has a copy.
    Site(site::Picture),
}

impl Source {
    /// What kind of picture it is and which host has it, for the log. The rest
    /// of its address is nobody's business.
    fn origin(&self, client: &Client) -> String {
        match self {
            Self::Upload(_) => {
                let home = client.resolve("/");
                let host = home.as_ref().and_then(|home| home.host_str());
                format!("an upload on {}", host.unwrap_or_default())
            }
            Self::Link(picture) => format!("a preview on {}", picture.host()),
            Self::Site(picture) => format!("the picture of a page on {}", picture.host()),
        }
    }
}

/// What happens to pictures.
#[derive(Debug, Clone)]
pub enum Message {
    /// A picture came into sight, or close to it.
    Shown(Source),
    /// A picture is far out of sight.
    Hidden(Source),
    Loaded {
        source: Source,
        result: Result<Bitmap, Failure>,
    },
    /// Show a picture large.
    Open(upload::Path),
    /// The open picture arrived as it was uploaded.
    OriginalLoaded {
        path: upload::Path,
        result: Result<Bitmap, Failure>,
    },
    Close,
    /// Open a file in the browser.
    Browse(upload::Path),
    /// Open the page that a preview is of.
    Visit(String),
    /// What the server shows of some links arrived, or not.
    Links(links::Loaded),
    /// A message with links to these pages came into sight, or close to it.
    Near(Vec<Url>),
    /// It is far out of sight.
    Far(Vec<Url>),
    /// One of the pages was visited.
    Visited(pages::Visited),
}

/// Why there is no picture.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Failure {
    #[error("it could not be downloaded: {}", .0.reason())]
    Download(#[from] Error),
    #[error("it could not be read: {0}")]
    Decode(#[from] bitmap::Error),
    /// Its site can be asked again at this time.
    #[error("its site did not give it")]
    Nothing { until: i64 },
}

/// How far a picture is.
enum State {
    /// It was not asked for, or had to make room.
    Absent,
    /// It is in line to load.
    Waiting,
    /// It is on its way. Dropping this cancels that.
    Loading {
        _load: task::Handle,
    },
    Ready(Bitmap),
    Failed,
}

/// What is known of a picture.
struct Entry {
    state: State,
    /// Kept when the picture itself is not, so that its place stays as it is.
    pixels: Option<Pixels>,
    /// When one that failed can be asked for again without going elsewhere.
    until: Option<i64>,
    /// Whether it is dropped once it is out of sight.
    is_spent: bool,
    /// How many places it is in sight at.
    shown: usize,
    /// When it was last in sight, by the clock of the gallery.
    seen: u64,
}

impl Entry {
    fn new() -> Self {
        Self {
            state: State::Absent,
            pixels: None,
            until: None,
            is_spent: false,
            shown: 0,
            seen: 0,
        }
    }

    fn is_pending(&self) -> bool {
        matches!(self.state, State::Waiting | State::Loading { .. })
    }

    /// The memory it takes.
    fn weight(&self) -> usize {
        match &self.state {
            State::Ready(bitmap) => bitmap.weight(),
            _ => 0,
        }
    }
}

/// The picture that is shown large.
struct Open {
    path: upload::Path,
    original: Option<Bitmap>,
    _load: task::Handle,
}

/// The pictures of messages, and the one that is open.
#[derive(Default)]
pub struct Gallery {
    pictures: HashMap<Source, Entry>,
    /// The pictures that wait, in the order they came into sight.
    queue: VecDeque<Source>,
    /// Counts the places that were opened. What is in sight tells so again
    /// at each.
    visit: u64,
    clock: u64,
    open: Option<Open>,
    /// Where the links in messages lead.
    pub links: Links,
    /// The same as the pages themselves tell it.
    pages: Pages,
}

/// What there is to show of the links of a message.
#[derive(Default)]
pub struct Previews<'a> {
    pub embeds: Vec<Element<'a, Message>>,
    /// Loads the rest once the message is near. It takes no room.
    pub scout: Option<Element<'a, Message>>,
    /// Whether all of them go once the links are in angle brackets.
    pub can_go: bool,
}

/// What is known of a page.
#[derive(Clone, Copy)]
enum Known<'a> {
    /// What the server shows of it.
    Server(&'a Preview),
    /// What it says of itself.
    Page(&'a Url, &'a Page),
}

impl Gallery {
    /// React to a message.
    pub fn update(&mut self, message: Message, client: &Client) -> Task<Message> {
        match message {
            Message::Shown(source) => {
                let entry = self.entry(&source);
                entry.shown += 1;
                if matches!(entry.state, State::Absent) {
                    entry.state = State::Waiting;
                    self.queue.push_back(source);
                }
                self.load(client)
            }
            Message::Hidden(source) => {
                let entry = self.entry(&source);
                entry.shown = entry.shown.saturating_sub(1);
                let is_hidden = entry.shown == 0;
                let is_spent = is_hidden && entry.is_spent;
                if is_hidden && entry.is_pending() {
                    entry.state = State::Absent;
                    self.queue.retain(|waiting| *waiting != source);
                }
                if is_spent {
                    self.pictures.remove(&source);
                }
                self.load(client)
            }
            Message::Loaded { source, result } => {
                let entry = self.entry(&source);
                match result {
                    Ok(bitmap) => {
                        entry.pixels = Some(bitmap.pixels);
                        entry.state = State::Ready(bitmap);
                    }
                    // One that was cancelled can still have been on its way.
                    Err(failure) if entry.is_pending() => {
                        entry.until = match failure {
                            Failure::Nothing { until } => Some(until),
                            _ => None,
                        };
                        entry.state = State::Failed;
                        let origin = source.origin(client);
                        tracing::warn!("A picture is shown as a link ({origin}): {failure}");
                    }
                    Err(_) => {}
                }
                self.make_room();
                self.load(client)
            }
            Message::Open(path) => {
                let picture = original(client.clone(), path.clone());
                let asked = path.clone();
                let (task, load) = Task::perform(picture, move |result| Message::OriginalLoaded {
                    path: asked.clone(),
                    result,
                })
                .abortable();
                self.open = Some(Open {
                    path,
                    original: None,
                    _load: load.abort_on_drop(),
                });
                task
            }
            Message::OriginalLoaded { path, result } => {
                match (&mut self.open, result) {
                    (Some(open), Ok(bitmap)) if open.path == path => open.original = Some(bitmap),
                    (_, Ok(_)) => {}
                    (_, Err(failure)) => {
                        let origin = Source::Upload(path).origin(client);
                        tracing::warn!("A picture stays small ({origin}): {failure}");
                    }
                }
                Task::none()
            }
            Message::Close => {
                self.close();
                Task::none()
            }
            Message::Browse(path) => {
                browse(client, &path.link());
                Task::none()
            }
            Message::Visit(url) => {
                browse(client, &url);
                Task::none()
            }
            Message::Links(loaded) => {
                self.links.settle(loaded);
                Task::none()
            }
            Message::Near(urls) => {
                let now = time::now();
                self.retry(&urls, now);
                let visits = self.pages.approach(urls, now);
                visits.map(Message::Visited)
            }
            Message::Far(urls) => {
                let visits = self.pages.leave(&urls, time::now());
                visits.map(Message::Visited)
            }
            Message::Visited(visited) => {
                let visits = self.pages.settle(visited, time::now());
                visits.map(Message::Visited)
            }
        }
    }

    /// Ask what the server shows of the links in these messages.
    pub fn read_links(
        &mut self,
        ids: impl IntoIterator<Item = i64>,
        client: &Client,
    ) -> Task<Message> {
        self.links.ask(ids, client).map(Message::Links)
    }

    /// Give the pictures of these pages another chance, where it is time.
    fn retry(&mut self, urls: &[Url], now: i64) {
        for url in urls {
            let picture = self.pages.get(url).and_then(|page| page.picture.clone());
            let entry = picture.and_then(|it| self.pictures.get_mut(&Source::Site(it)));
            if let Some(entry) = entry
                && matches!(entry.state, State::Failed)
                && entry.until.is_some_and(|until| until <= now)
            {
                entry.state = State::Absent;
            }
        }
    }

    /// Stop all visits to other sites, those for pictures too.
    pub fn stay(&mut self) {
        let is_away = |source: &Source| matches!(source, Source::Site(_));
        self.pages.stop();
        self.queue.retain(|source| !is_away(source));
        for (source, entry) in &mut self.pictures {
            if is_away(source) && entry.is_pending() {
                entry.state = State::Absent;
            }
        }
    }

    /// Forget what sites said, and their pictures. What is in sight stays there
    /// for as long as it is.
    pub fn forget_sites(&mut self) {
        self.pages.forget();
        self.pictures.retain(|source, entry| {
            let is_away = matches!(source, Source::Site(_));
            entry.is_spent |= is_away;
            !is_away || entry.shown > 0
        });
    }

    /// Have a picture that did not have to be loaded.
    pub fn keep(&mut self, path: &upload::Path, bitmap: Bitmap) {
        let entry = self.entry(&Source::Upload(path.clone()));
        entry.pixels = Some(bitmap.pixels);
        entry.state = State::Ready(bitmap);
        self.make_room();
    }

    /// Whether a picture lies over the window.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Close the picture that is open.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Stop what loads for the place that was open. What did not load there
    /// gets another chance at the next.
    pub fn leave(&mut self) {
        self.visit += 1;
        self.queue.clear();
        self.pages.stop();
        self.open = None;
        self.pictures.retain(|_, entry| !entry.is_spent);
        for entry in self.pictures.values_mut() {
            entry.shown = 0;
            if !matches!(entry.state, State::Ready(_)) {
                entry.state = State::Absent;
            }
        }
    }

    /// What is known of a picture that is in sight now.
    fn entry(&mut self, source: &Source) -> &mut Entry {
        self.clock += 1;
        let entry = self
            .pictures
            .entry(source.clone())
            .or_insert_with(Entry::new);
        entry.seen = self.clock;
        entry
    }

    /// Load the pictures that wait, a few at a time.
    fn load(&mut self, client: &Client) -> Task<Message> {
        let is_loading = |entry: &&Entry| matches!(entry.state, State::Loading { .. });
        let mut loading = self.pictures.values().filter(is_loading).count();
        let mut tasks = Vec::new();
        while loading < MAX_LOADING
            && let Some(source) = self.queue.pop_front()
        {
            let Some(entry) = self.pictures.get_mut(&source) else {
                continue;
            };
            let picture = small(client.clone(), self.pages.cache().clone(), source.clone());
            let (task, load) = Task::perform(picture, move |result| Message::Loaded {
                source: source.clone(),
                result,
            })
            .abortable();
            entry.state = State::Loading {
                _load: load.abort_on_drop(),
            };
            loading += 1;
            tasks.push(task);
        }
        Task::batch(tasks)
    }

    /// Drop the pictures that were out of sight the longest while there are
    /// too many.
    fn make_room(&mut self) {
        let mut weight: usize = self.pictures.values().map(Entry::weight).sum();
        while weight > LIMIT {
            let oldest = self
                .pictures
                .values_mut()
                .filter(|entry| entry.shown == 0 && matches!(entry.state, State::Ready(_)))
                .min_by_key(|entry| entry.seen);
            let Some(oldest) = oldest else {
                return;
            };
            weight -= oldest.weight();
            oldest.state = State::Absent;
        }
    }

    /// A picture that is here.
    fn bitmap(&self, source: &Source) -> Option<&Bitmap> {
        match &self.pictures.get(source)?.state {
            State::Ready(bitmap) => Some(bitmap),
            _ => None,
        }
    }

    /// An uploaded picture that is here.
    pub(super) fn uploaded(&self, path: &upload::Path) -> Option<&Bitmap> {
        self.bitmap(&Source::Upload(path.clone()))
    }

    /// Whether a picture can't be shown.
    pub fn is_missing(&self, source: &Source) -> bool {
        let entry = self.pictures.get(source);
        entry.is_some_and(|entry| matches!(entry.state, State::Failed))
    }

    /// The pictures of a message, or `None` if it has none.
    pub fn view<'a>(&'a self, pictures: &[content::Picture]) -> Option<Element<'a, Message>> {
        let room = match pictures {
            [] => return None,
            [_] => Room::Alone,
            _ => Room::Shared,
        };
        let pictures = pictures
            .iter()
            .map(|picture| {
                let path = &picture.path;
                let source = Source::Upload(path.clone());
                let entry = self.pictures.get(&source);
                let picture = match entry.map(|entry| &entry.state) {
                    Some(State::Ready(bitmap)) => thumbnail(
                        &bitmap.handle,
                        bitmap.pixels,
                        room,
                        Message::Open(path.clone()),
                    ),
                    Some(State::Failed) => {
                        thumbnail::missing(picture.name.clone(), Message::Browse(path.clone()))
                    }
                    _ => thumbnail::placeholder(entry.and_then(|entry| entry.pixels), room),
                };
                self.watched(&source, picture)
            })
            .collect();
        Some(thumbnail::gallery(pictures))
    }

    /// Where the `links` of a message lead. What the server shows of them goes
    /// before what the sites say, which are visited only if one `visits` them.
    pub fn view_links<'a>(&'a self, id: i64, links: &'a [Link], visits: bool) -> Previews<'a> {
        let server = self.links.of(id);
        let mut known = Vec::new();
        let mut pages = Vec::new();
        for link in links.iter().filter(|link| !link.is_refused()) {
            if let Some(preview) = server.iter().find(|it| link.is_to(&it.url)) {
                known.push(Known::Server(preview));
            } else if visits && link.is_page() && pages.len() < MOST {
                pages.push(link.url.clone());
                let page = self.pages.get(&link.url);
                known.extend(page.map(|page| Known::Page(&link.url, page)));
            }
        }
        // Servers also find links that are not marked as such.
        let is_found = |preview: &&Preview| links.iter().any(|link| link.is_to(&preview.url));
        let mut others = server.iter().filter(|it| !is_found(it)).peekable();
        let can_go = others.peek().is_none();
        known.extend(others.map(Known::Server));
        let embeds = known.into_iter().filter_map(|it| self.view_link(it));

        // While the server can still answer, nobody has to go there.
        let has_scout = !pages.is_empty() && !self.links.is_loading(id);
        Previews {
            embeds: embeds.take(MOST).collect(),
            scout: has_scout.then(|| self.scout(pages)),
            can_go,
        }
    }

    /// Tell when a message with links to these pages is near.
    fn scout<'a>(&self, urls: Vec<Url>) -> Element<'a, Message> {
        let near = urls.clone();
        sensor(embed::scout())
            .key((self.visit, urls.clone()))
            .anticipate(AHEAD)
            .on_show(move |_| Message::Near(near.clone()))
            .on_hide(Message::Far(urls))
            .boxed()
    }

    fn view_link<'a>(&'a self, known: Known<'a>) -> Option<Element<'a, Message>> {
        let (url, title, site, description, picture) = match known {
            Known::Server(it) => (
                it.url.as_str(),
                it.title.as_deref(),
                None,
                it.description.as_deref(),
                it.picture.clone().map(Source::Link),
            ),
            Known::Page(url, page) => (
                url.as_str(),
                Some(page.title.as_str()),
                page.site.as_deref(),
                page.description.as_deref(),
                page.picture.clone().map(Source::Site),
            ),
        };
        let visit = Message::Visit(url.to_owned());
        let picture = picture.filter(|source| !self.is_missing(source));
        let picture = picture.map(|source| {
            let picture = match self.bitmap(&source) {
                Some(bitmap) => {
                    thumbnail(&bitmap.handle, bitmap.pixels, Room::Alone, visit.clone())
                }
                None => {
                    let entry = self.pictures.get(&source);
                    thumbnail::placeholder(entry.and_then(|it| it.pixels), Room::Alone)
                }
            };
            self.watched(&source, picture)
        });
        let Some(title) = title else {
            return picture;
        };
        let embed = embed(title, visit).site(site).description(description);
        Some(embed.picture(picture).into())
    }

    /// The picture on a card of a forum, or `None` if it can't be shown.
    pub fn card(&self, source: &Source, side: f32) -> Option<Element<'_, Message>> {
        if self.is_missing(source) {
            return None;
        }
        let picture = self.bitmap(source).map(|bitmap| &bitmap.handle);
        Some(self.watched(source, thumbnail::square(picture, side)))
    }

    /// A picture on a cover, cut to fill its part of it.
    pub fn tile(&self, source: &Source, corners: Corners) -> Element<'_, Message> {
        let picture = self.bitmap(source).map(|bitmap| &bitmap.handle);
        self.watched(source, thumbnail::tile(picture, corners))
    }

    /// Load `picture` while it is in sight or close to it.
    fn watched<'a>(&self, source: &Source, picture: Element<'a, Message>) -> Element<'a, Message> {
        let shown = source.clone();
        sensor(picture)
            .key((self.visit, source.clone()))
            .anticipate(AHEAD)
            .on_show(move |_| Message::Shown(shown.clone()))
            .on_hide(Message::Hidden(source.clone()))
            .boxed()
    }

    /// Lay the open picture over `base`: its thumbnail, and then all of it.
    pub fn over<'a, Parent: Clone + 'static>(
        &'a self,
        base: Element<'a, Parent>,
        on_event: impl Fn(Message) -> Parent,
    ) -> Element<'a, Parent> {
        let picture = self.open.as_ref().and_then(|open| {
            let bitmap = open
                .original
                .as_ref()
                .or_else(|| self.uploaded(&open.path))?;
            Some(lightbox::Picture {
                handle: &bitmap.handle,
                pixels: bitmap.pixels,
            })
        });
        let browse = match &self.open {
            Some(open) => Message::Browse(open.path.clone()),
            None => Message::Close,
        };
        lightbox(base, picture, on_event(Message::Close), on_event(browse))
    }
}

/// Open a link from a message in the browser.
pub fn browse(client: &Client, link: &str) {
    let url = client
        .resolve(link)
        .filter(|url| matches!(url.scheme(), "http" | "https" | "mailto"));
    match url {
        Some(url) => {
            if let Err(error) = open::that(url.as_str()) {
                tracing::warn!("Failed to open a link: {error}");
            }
        }
        None => tracing::warn!("A link leads nowhere"),
    }
}

/// Load a picture for a message: the thumbnail that the server made, or else
/// the picture itself.
async fn small(client: Client, cache: embeds::Cache, source: Source) -> Result<Bitmap, Failure> {
    let path = match source {
        Source::Upload(path) => path,
        Source::Link(picture) => {
            let bytes = api::upload::external(&client, &picture).await?;
            return Ok(Bitmap::decode(bytes, SMALL).await?);
        }
        Source::Site(picture) => {
            let embeds::Hit { content, until } = cache.picture(&picture, time::now()).await;
            return content.ok_or(Failure::Nothing { until });
        }
    };
    let thumbnail: Result<Bitmap, Failure> = async {
        let bytes = api::upload::thumbnail(&client, &path).await?;
        Ok(Bitmap::decode(bytes, SMALL).await?)
    }
    .await;
    match thumbnail {
        Ok(bitmap) => Ok(bitmap),
        Err(failure) => {
            // Older servers have none, so this is no reason to worry.
            let origin = Source::Upload(path.clone()).origin(&client);
            tracing::debug!("The original stands in for a thumbnail ({origin}): {failure}");
            let bytes = api::upload::original(&client, &path).await?;
            Ok(Bitmap::decode(bytes, SMALL).await?)
        }
    }
}

async fn original(client: Client, path: upload::Path) -> Result<Bitmap, Failure> {
    let bytes = api::upload::original(&client, &path).await?;
    Ok(Bitmap::decode(bytes, LARGE).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use ui::testing;

    fn path(client: &Client, name: &str) -> upload::Path {
        let link = format!("/user_uploads/2/seed/{name}");
        upload::Path::parse(client.base_url(), &link).unwrap()
    }

    fn picture(client: &Client, name: &str) -> content::Picture {
        content::Picture {
            name: name.into(),
            path: path(client, name),
        }
    }

    fn bitmap(width: u32, height: u32) -> Bitmap {
        Bitmap::small(::image::DynamicImage::new_rgb8(width, height))
    }

    /// Apply a message, and then all that its tasks publish.
    async fn settle(gallery: &mut Gallery, client: &Client, message: Message) {
        let mut messages = vec![message];
        while let Some(message) = messages.pop() {
            let task = gallery.update(message, client);
            messages.extend(testing::finish(task).await);
        }
    }

    /// What a view of these pictures publishes when it is drawn.
    fn seen(gallery: &Gallery, pictures: &[content::Picture]) -> Vec<Message> {
        let mut ui = testing::view(gallery.view(pictures).unwrap(), (800.0, 600.0));
        testing::redraw(&mut ui);
        ui.into_messages().collect()
    }

    #[tokio::test]
    async fn pictures_in_sight_load_and_the_others_become_links() {
        let (_server, client) = fixture::server().await;
        let names = [
            "harbour.png",
            "ladder.png",
            "dot.png",
            "torn.png",
            "gone.png",
        ];
        let pictures = names.map(|name| picture(&client, name));
        let mut gallery = Gallery::default();
        let shown = seen(&gallery, &pictures);
        assert_eq!(shown.len(), names.len());
        for message in shown {
            settle(&mut gallery, &client, message).await;
        }
        let is_there = names.map(|name| gallery.uploaded(&path(&client, name)).is_some());
        assert_eq!(is_there, [true, true, true, false, false]);

        let mut ui = testing::view(gallery.view(&pictures).unwrap(), (800.0, 600.0));
        assert_eq!(testing::words(&mut ui), ["torn.png", "gone.png"]);
        ui.click("gone.png").unwrap();
        let browsed = ui
            .into_messages()
            .any(|message| matches!(message, Message::Browse(file) if file == pictures[4].path));
        assert!(browsed);
    }

    #[tokio::test]
    async fn the_original_stands_in_for_a_thumbnail_that_is_refused() {
        let (server, client) = fixture::server().await;
        server.set("pictures", "fail").unwrap();
        let harbour = path(&client, "harbour.png");
        let refused = api::upload::thumbnail(&client, &harbour).await;
        assert!(matches!(refused, Err(Error::Status(status)) if status == 400));
        let mut gallery = Gallery::default();
        let shown = Message::Shown(Source::Upload(harbour.clone()));
        settle(&mut gallery, &client, shown).await;
        assert!(gallery.uploaded(&harbour).is_some());
    }

    #[tokio::test]
    async fn a_refused_preview_leaves_its_words_and_tells_only_its_host() {
        let (server, client) = fixture::server().await;
        server.set("pictures", "fail").unwrap();
        let html = r#"<div class="message_embed"><a class="message_embed_image" href="https://a.example/x" style='background-image: url("/external_content/f00d/harbour.png?a=1")'></a><div class="data-container"><div class="message_embed_title"><a href="https://a.example/x">A page</a></div></div></div>"#;
        let previews = preview::parse(client.base_url(), html);
        let source = Source::Link(previews[0].picture.clone().unwrap());
        let failure = small(client.clone(), embeds::Cache::shared(), source.clone())
            .await
            .unwrap_err();
        let told = format!("{}: {failure}", source.origin(&client));
        assert_eq!(
            told,
            "a preview on 127.0.0.1: it could not be downloaded: \
             the server answered 400 Bad Request"
        );
        let upload = Source::Upload(path(&client, "harbour.png"));
        assert_eq!(upload.origin(&client), "an upload on 127.0.0.1");

        let mut gallery = Gallery::default();
        settle(&mut gallery, &client, Message::Shown(source.clone())).await;
        assert!(gallery.is_missing(&source));
        let mut ui = testing::view(
            gallery.view_link(Known::Server(&previews[0])).unwrap(),
            (600.0, 400.0),
        );
        assert_eq!(testing::words(&mut ui), ["A page"]);
    }

    #[tokio::test]
    async fn a_picture_of_a_page_that_failed_gets_another_chance_in_time() {
        let (server, client) = fixture::server().await;
        let page = fixture::elsewhere(&server).join("almanac").unwrap();
        let mut gallery = Gallery::default();
        settle(&mut gallery, &client, Message::Near(vec![page.clone()])).await;
        let picture = gallery.pages.get(&page).unwrap().picture.clone().unwrap();
        let source = Source::Site(picture);
        let _ = gallery.update(Message::Shown(source.clone()), &client);
        let failed = Message::Loaded {
            source: source.clone(),
            result: Err(Failure::Nothing { until: 100 }),
        };
        let _ = gallery.update(failed, &client);
        gallery.retry(std::slice::from_ref(&page), 99);
        assert!(gallery.is_missing(&source));
        gallery.retry(&[page], 100);
        assert!(!gallery.is_missing(&source));
        settle(&mut gallery, &client, Message::Shown(source.clone())).await;
        assert!(gallery.bitmap(&source).is_some());
    }

    #[tokio::test]
    async fn what_loads_for_a_place_is_cancelled_with_it() {
        let (_server, client) = fixture::server().await;
        let harbour = path(&client, "harbour.png");
        let mut gallery = Gallery::default();
        let task = gallery.update(Message::Shown(Source::Upload(harbour.clone())), &client);
        gallery.leave();
        assert!(testing::finish(task).await.is_empty());
        // It asks again at the next place, and also after it was scrolled by.
        for message in seen(&gallery, &[picture(&client, "harbour.png")]) {
            let task = gallery.update(message, &client);
            let _ = gallery.update(Message::Hidden(Source::Upload(harbour.clone())), &client);
            assert!(testing::finish(task).await.is_empty());
        }
        settle(
            &mut gallery,
            &client,
            Message::Shown(Source::Upload(harbour.clone())),
        )
        .await;
        assert!(gallery.uploaded(&harbour).is_some());
    }

    #[test]
    fn only_so_many_load_at_once_and_the_oldest_out_of_sight_make_room() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut gallery = Gallery::default();
        for number in 0..10 {
            let shown = Message::Shown(Source::Upload(path(&client, &format!("{number}.png"))));
            let _ = gallery.update(shown, &client);
        }
        assert_eq!(gallery.queue.len(), 10 - MAX_LOADING);

        let mut gallery = Gallery::default();
        let count = LIMIT / bitmap(800, 600).weight() + 3;
        let first = path(&client, "0.png");
        let _ = gallery.update(Message::Shown(Source::Upload(first.clone())), &client);
        for number in 0..count {
            let path = path(&client, &format!("{number}.png"));
            gallery.keep(&path, bitmap(800, 600));
        }
        assert!(gallery.uploaded(&first).is_some(), "it is in sight");
        let second = path(&client, "1.png");
        assert!(gallery.uploaded(&second).is_none());
        // Its place stays as large as it was.
        assert_eq!(
            gallery.pictures[&Source::Upload(second)].pixels,
            Some((800, 600))
        );
        let last = path(&client, &format!("{}.png", count - 1));
        assert!(gallery.uploaded(&last).is_some());
    }

    #[tokio::test]
    async fn a_picture_opens_large_and_closes_again() {
        const WINDOW: (f32, f32) = (900.0, 700.0);

        let (_server, client) = fixture::server().await;
        let harbour = path(&client, "harbour.png");
        let mut gallery = Gallery::default();
        gallery.keep(&harbour, bitmap(800, 500));
        let pictures = [picture(&client, "harbour.png")];
        let mut ui = testing::view(gallery.view(&pictures).unwrap(), WINDOW);
        testing::click(&mut ui, 100.0, 100.0);
        let open = ui.into_messages().find(|it| matches!(it, Message::Open(_)));
        settle(&mut gallery, &client, open.unwrap()).await;
        let original = gallery
            .open
            .as_ref()
            .and_then(|open| open.original.as_ref());
        assert_eq!(original.unwrap().pixels, (1200, 750));

        let closes = |act: fn(&mut testing::View<'_, Message>)| {
            let base = ui::component::text::body("behind").into();
            let mut ui = testing::view(gallery.over(base, |message| message), WINDOW);
            testing::settle(&mut ui);
            act(&mut ui);
            ui.into_messages().any(|it| matches!(it, Message::Close))
        };
        assert!(!closes(|_| {}));
        assert!(closes(|ui| {
            use ui::runtime::keyboard::key::Named;
            let _ = ui.tap_key(Named::Escape);
        }));
        assert!(closes(|ui| testing::click(ui, 10.0, 650.0)));
        assert!(closes(|ui| testing::click(ui, 880.0, 20.0)));
        assert!(!closes(|ui| testing::click(ui, 450.0, 300.0)));
        settle(&mut gallery, &client, Message::Close).await;
        assert!(gallery.open.is_none());
    }
}
