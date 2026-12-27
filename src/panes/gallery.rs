//! The pictures in messages and the previews of links: loading them while they
//! are visible, limiting the memory they use, and showing one picture enlarged.

pub(crate) mod bitmap;
pub mod links;
mod pages;
mod selection;

use std::collections::{HashMap, VecDeque};

use canard_client::address::Url;
use canard_client::error::Error;
use canard_client::preview::{self, Preview};
use canard_client::site::{self, Page};
use canard_client::{Client, api, upload};
use ui::component::composer;
use ui::component::embed::{self, embed};
use ui::component::forum::Corners;
use ui::component::lightbox::{self, lightbox};
use ui::component::thumbnail::{self, Pixels, Room, thumbnail};
use ui::content::image;
use ui::interaction::sensor;
use ui::runtime::{Task, task};
use ui::{Element, Widget};

use self::bitmap::{LARGE, SMALL};
use self::links::Links;
use self::pages::Pages;
use crate::embeds;
use crate::panes::chat::content::links::Link;
use crate::panes::chat::{Pane, content, time};

pub use bitmap::Bitmap;
pub use selection::{Direction, Selection};

/// How many pictures load at the same time.
const MAX_LOADING: usize = 4;

/// The most memory that pictures may use, in bytes. Visible pictures are kept
/// even above the limit.
const LIMIT: usize = 96 * 1024 * 1024;

/// How far outside the window a picture starts to load, in pixels.
const AHEAD: f32 = 600.0;

/// The most link previews to show for one message.
const MAX: usize = 5;

/// The messages about pictures and link previews.
#[derive(Debug, Clone)]
pub enum Message {
    /// A picture scrolled into view, or close to it.
    Shown(Source),
    /// A picture scrolled far out of view.
    Hidden(Source),
    Loaded {
        source: Source,
        result: Result<Bitmap, Failure>,
    },
    /// Show an uploaded picture and its neighbours in the message.
    Open(Selection<upload::Path>),
    /// Show pictures already in the draft, even if uploading failed.
    Preview {
        selected: Selection<Local>,
        pane: Pane,
    },
    Step(Direction),
    /// The original file of the enlarged picture has loaded, or failed to load.
    OriginalLoaded {
        request: u64,
        result: Result<Bitmap, Failure>,
    },
    Close,
    /// Open an uploaded file in the browser.
    Browse(Selection<upload::Path>),
    /// Open the page of a link preview in the browser.
    Visit(String),
    /// The link previews from the server have loaded, or failed to load.
    Links(links::Loaded),
    /// A message with links to these pages scrolled into view, or close to it.
    Near(Vec<Url>),
    /// A message with links to these pages scrolled far out of view.
    Far(Vec<Url>),
    /// The preview of a page has loaded, or failed to load.
    Visited(pages::Visited),
}

/// The source of a picture.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    /// A file that was uploaded to the Zulip server.
    Upload(upload::Path),
    /// The picture of a link preview from the Zulip server.
    Link(preview::Picture),
    /// The picture of a link preview that the app made itself. It is loaded
    /// from the site, because the Zulip server has no copy.
    Site(site::Picture),
}

impl Source {
    /// The kind of picture and its host, for the log. The rest of the address
    /// is left out for privacy.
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

/// All pictures and link previews, and the enlarged picture.
#[derive(Default)]
pub struct State {
    pictures: HashMap<Source, Entry>,
    /// The pictures that are waiting to load, in the order they scrolled into
    /// view.
    queue: VecDeque<Source>,
    /// How many places were opened. It is part of the keys of the sensors, so
    /// that visible pictures are reported again in each new place.
    visit: u64,
    clock: u64,
    open: Option<Open>,
    /// The link previews from the server.
    pub links: Links,
    /// The link previews that the app makes from the pages themselves.
    pages: Pages,
}

impl State {
    /// React to a message.
    pub fn update(&mut self, message: Message, client: &Client) -> Task<Message> {
        match message {
            Message::Shown(source) => {
                let entry = self.entry(&source);
                entry.shown += 1;
                if matches!(entry.status, Status::Absent) {
                    entry.status = Status::Waiting;
                    self.queue.push_back(source);
                }
                self.load(client)
            }
            Message::Hidden(source) => {
                let entry = self.entry(&source);
                entry.shown = entry.shown.saturating_sub(1);
                let is_hidden = entry.shown == 0;
                let is_spent = is_hidden && entry.is_stale;
                if is_hidden && entry.is_pending() {
                    entry.status = Status::Absent;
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
                        entry.status = Status::Ready(bitmap);
                    }
                    // The result of a cancelled load can still arrive.
                    Err(failure) if entry.is_pending() => {
                        entry.until = match failure {
                            Failure::Nothing { until } => Some(until),
                            _ => None,
                        };
                        entry.status = Status::Failed;
                        let origin = source.origin(client);
                        tracing::warn!("A picture is shown as a link ({origin}): {failure}");
                    }
                    Err(_) => {}
                }
                self.make_room();
                self.load(client)
            }
            Message::Open(selected) => self.enlarge(selected, client),
            Message::Preview { selected, pane } => {
                self.open = Some(Open::Draft { selected, pane });
                Task::none()
            }
            Message::Step(direction) => {
                match &mut self.open {
                    Some(Open::Upload { selected, .. }) => {
                        if let Some(next) = selected.neighbour(direction) {
                            return self.enlarge(next, client);
                        }
                    }
                    Some(Open::Draft { selected, .. }) => {
                        if let Some(next) = selected.neighbour(direction) {
                            *selected = next;
                        }
                    }
                    None => {}
                }
                Task::none()
            }
            Message::OriginalLoaded { request, result } => {
                if let Some(Open::Upload { selected, original }) = &mut self.open
                    && matches!(original, Original::Loading { id, .. } if *id == request)
                {
                    *original = match result {
                        Ok(bitmap) => Original::Ready(bitmap),
                        Err(failure) => {
                            let origin = Source::Upload(selected.current().clone()).origin(client);
                            tracing::warn!("Could not enlarge a picture ({origin}): {failure}");
                            Original::Failed
                        }
                    };
                }
                Task::none()
            }
            Message::Close => match self.open.take() {
                Some(Open::Draft { pane, .. }) => composer::focus(pane.text()),
                _ => Task::none(),
            },
            Message::Browse(selected) => {
                browse(client, &selected.current().link());
                Task::none()
            }
            Message::Visit(url) => {
                browse(client, &url);
                Task::none()
            }
            Message::Links(loaded) => {
                self.links.finish(loaded);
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
                let visits = self.pages.finish(visited, time::now());
                visits.map(Message::Visited)
            }
        }
    }

    /// Replacing the selection cancels its download. The clock distinguishes
    /// late replies even if the user has already returned to the same file.
    fn enlarge(&mut self, selected: Selection<upload::Path>, client: &Client) -> Task<Message> {
        self.clock += 1;
        let request = self.clock;
        let picture = original(client.clone(), selected.current().clone());
        let (task, load) = Task::perform(picture, move |result| Message::OriginalLoaded {
            request,
            result,
        })
        .abortable();
        self.open = Some(Open::Upload {
            selected,
            original: Original::Loading {
                id: request,
                _load: load.abort_on_drop(),
            },
        });
        task
    }

    /// Load the link previews of these messages from the server.
    pub fn read_links(
        &mut self,
        ids: impl IntoIterator<Item = i64>,
        client: &Client,
    ) -> Task<Message> {
        self.links.ask(ids, client).map(Message::Links)
    }

    /// Let the failed pictures of these pages load again, if their waiting time
    /// is over.
    fn retry(&mut self, urls: &[Url], now: i64) {
        for url in urls {
            let picture = self.pages.get(url).and_then(|page| page.picture.clone());
            let entry = picture.and_then(|it| self.pictures.get_mut(&Source::Site(it)));
            if let Some(entry) = entry
                && matches!(entry.status, Status::Failed)
                && entry.until.is_some_and(|until| until <= now)
            {
                entry.status = Status::Absent;
            }
        }
    }

    /// Cancel everything that loads from other sites, including pictures.
    pub fn cancel(&mut self) {
        let is_away = |source: &Source| matches!(source, Source::Site(_));
        self.pages.stop();
        self.queue.retain(|source| !is_away(source));
        for (source, entry) in &mut self.pictures {
            if is_away(source) && entry.is_pending() {
                entry.status = Status::Absent;
            }
        }
    }

    /// Drop the previews of websites and their pictures. Visible ones stay
    /// until they scroll out of view.
    pub fn forget_sites(&mut self) {
        self.pages.forget();
        self.pictures.retain(|source, entry| {
            let is_away = matches!(source, Source::Site(_));
            entry.is_stale |= is_away;
            !is_away || entry.shown > 0
        });
    }

    /// Add a picture that is in memory already, such as one the user just
    /// uploaded.
    pub fn keep(&mut self, path: &upload::Path, bitmap: Bitmap) {
        let entry = self.entry(&Source::Upload(path.clone()));
        entry.pixels = Some(bitmap.pixels);
        entry.status = Status::Ready(bitmap);
        self.make_room();
    }

    /// Whether a picture is shown enlarged.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Close the enlarged picture.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Cancel what is loading for the place that is closed. Pictures that did
    /// not load can load again in the next place.
    pub fn leave(&mut self) {
        self.visit += 1;
        self.queue.clear();
        self.pages.stop();
        self.open = None;
        self.pictures.retain(|_, entry| !entry.is_stale);
        for entry in self.pictures.values_mut() {
            entry.shown = 0;
            if !matches!(entry.status, Status::Ready(_)) {
                entry.status = Status::Absent;
            }
        }
    }

    /// The state of a picture that was just visible, created if needed.
    fn entry(&mut self, source: &Source) -> &mut Entry {
        self.clock += 1;
        let entry = self
            .pictures
            .entry(source.clone())
            .or_insert_with(Entry::new);
        entry.seen = self.clock;
        entry
    }

    /// Load the pictures that are waiting, up to [`MAX_LOADING`] at a time.
    fn load(&mut self, client: &Client) -> Task<Message> {
        let is_loading = |entry: &&Entry| matches!(entry.status, Status::Loading { .. });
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
            entry.status = Status::Loading {
                _load: load.abort_on_drop(),
            };
            loading += 1;
            tasks.push(task);
        }
        Task::batch(tasks)
    }

    /// Drop the pictures that have been out of view the longest, until the
    /// memory limit is met.
    fn make_room(&mut self) {
        let mut weight: usize = self.pictures.values().map(Entry::weight).sum();
        while weight > LIMIT {
            let oldest = self
                .pictures
                .values_mut()
                .filter(|entry| entry.shown == 0 && matches!(entry.status, Status::Ready(_)))
                .min_by_key(|entry| entry.seen);
            let Some(oldest) = oldest else {
                return;
            };
            weight -= oldest.weight();
            oldest.status = Status::Absent;
        }
    }

    /// A picture, if it is loaded.
    fn bitmap(&self, source: &Source) -> Option<&Bitmap> {
        match &self.pictures.get(source)?.status {
            Status::Ready(bitmap) => Some(bitmap),
            _ => None,
        }
    }

    /// An uploaded picture, if it is loaded.
    pub(super) fn uploaded(&self, path: &upload::Path) -> Option<&Bitmap> {
        self.bitmap(&Source::Upload(path.clone()))
    }

    /// Whether a picture failed to load.
    pub fn is_missing(&self, source: &Source) -> bool {
        let entry = self.pictures.get(source);
        entry.is_some_and(|entry| matches!(entry.status, Status::Failed))
    }

    /// The uploaded pictures of a message, or `None` if it has none.
    pub fn view<'a>(&'a self, pictures: &'a [content::Picture]) -> Option<Element<'a, Message>> {
        let room = match pictures {
            [] => return None,
            [_] => Room::Alone,
            _ => Room::Shared,
        };
        let pictures = pictures
            .iter()
            .enumerate()
            .map(|(index, picture)| {
                let path = &picture.path;
                let source = Source::Upload(path.clone());
                let entry = self.pictures.get(&source);
                // Snapshot the order only when a thumbnail is clicked.
                let select = move || {
                    let paths = pictures.iter().map(|it| it.path.clone()).collect();
                    Selection::at(paths, index).expect("the clicked picture is in this message")
                };
                let picture = match entry.map(|entry| &entry.status) {
                    Some(Status::Ready(bitmap)) => {
                        thumbnail(&bitmap.handle, bitmap.pixels, room, ())
                            .map(move |()| Message::Open(select()))
                            .boxed()
                    }
                    Some(Status::Failed) => thumbnail::missing(picture.name.clone(), ())
                        .map(move |()| Message::Browse(select()))
                        .boxed(),
                    _ => thumbnail::placeholder(entry.and_then(|entry| entry.pixels), room),
                };
                self.watched(&source, picture)
            })
            .collect();
        Some(thumbnail::gallery(pictures))
    }

    /// The previews of the `links` of a message. Previews from the server are
    /// preferred. Other pages are loaded by the app itself only if `visits` is
    /// set.
    pub fn view_links<'a>(&'a self, id: i64, links: &'a [Link], visits: bool) -> Previews<'a> {
        let server = self.links.of(id);
        let mut known = Vec::new();
        let mut pages = Vec::new();
        for link in links.iter().filter(|link| !link.is_refused()) {
            if let Some(preview) = server.iter().find(|it| link.is_to(&it.url)) {
                known.push(Known::Server(preview));
            } else if visits && link.is_page() && pages.len() < MAX {
                pages.push(link.url.clone());
                let page = self.pages.get(&link.url);
                known.extend(page.map(|page| Known::Page(&link.url, page)));
            }
        }
        // The server also makes previews of links that the app does not
        // recognize.
        let is_found = |preview: &&Preview| links.iter().any(|link| link.is_to(&preview.url));
        let mut others = server.iter().filter(|it| !is_found(it)).peekable();
        let is_removable = others.peek().is_none();
        known.extend(others.map(Known::Server));
        let embeds = known.into_iter().filter_map(|it| self.view_link(it));

        // While the server's previews are still loading, don't load the pages.
        let has_scout = !pages.is_empty() && !self.links.is_loading(id);
        Previews {
            embeds: embeds.take(MAX).collect(),
            sensor: has_scout.then(|| self.sensor(pages)),
            is_removable,
        }
    }

    /// The invisible element that reports when a message with links to these
    /// pages is close to the visible area.
    fn sensor<'a>(&self, urls: Vec<Url>) -> Element<'a, Message> {
        let near = urls.clone();
        sensor(embed::sensor())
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

    /// The square picture on a card in a list of posts. `None` if it failed to
    /// load.
    pub fn card(&self, source: &Source, side: f32) -> Option<Element<'_, Message>> {
        if self.is_missing(source) {
            return None;
        }
        let picture = self.bitmap(source).map(|bitmap| &bitmap.handle);
        Some(self.watched(source, thumbnail::square(picture, side)))
    }

    /// A picture on the cover of a post in a gallery, cropped to fill its area.
    pub fn tile(&self, source: &Source, corners: Corners) -> Element<'_, Message> {
        let picture = self.bitmap(source).map(|bitmap| &bitmap.handle);
        self.watched(source, thumbnail::tile(picture, corners))
    }

    /// Wrap `picture` so that it loads while it is visible or close to it.
    fn watched<'a>(&self, source: &Source, picture: Element<'a, Message>) -> Element<'a, Message> {
        let shown = source.clone();
        sensor(picture)
            .key((self.visit, source.clone()))
            .anticipate(AHEAD)
            .on_show(move |_| Message::Shown(shown.clone()))
            .on_hide(Message::Hidden(source.clone()))
            .boxed()
    }

    /// Show the enlarged picture on top of `base`. Until the original has
    /// loaded, the thumbnail is shown.
    pub fn over<'a, Parent: Clone + 'static>(
        &'a self,
        base: Element<'a, Parent>,
        on_event: impl Fn(Message) -> Parent,
    ) -> Element<'a, Parent> {
        let mut actions = lightbox::Actions {
            previous: None,
            next: None,
            browse: None,
        };
        let picture = self.open.as_ref().map(|open| {
            let (picture, previous, next) = match open {
                Open::Draft { selected, .. } => {
                    let local = selected.current();
                    let picture = lightbox::Picture::Image {
                        handle: &local.handle,
                        pixels: local.pixels,
                    };
                    (picture, selected.has_previous(), selected.has_next())
                }
                Open::Upload { selected, original } => {
                    actions.browse = Some(on_event(Message::Browse(selected.clone())));
                    let bitmap = match original {
                        Original::Ready(bitmap) => Some(bitmap),
                        _ => self.uploaded(selected.current()),
                    };
                    let picture = match bitmap {
                        Some(bitmap) => lightbox::Picture::Image {
                            handle: &bitmap.handle,
                            pixels: bitmap.pixels,
                        },
                        None if matches!(original, Original::Failed) => lightbox::Picture::Failed,
                        None => lightbox::Picture::Loading,
                    };
                    (picture, selected.has_previous(), selected.has_next())
                }
            };
            actions.previous = previous.then(|| on_event(Message::Step(Direction::Previous)));
            actions.next = next.then(|| on_event(Message::Step(Direction::Next)));
            picture
        });
        lightbox(base, picture, on_event(Message::Close), actions)
    }
}

/// Open a link from a message in the browser, if it is a web or email address.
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

/// Load a picture at the size for a message: the thumbnail that the server
/// made, or else the original file.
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
            // Older servers have no thumbnails, so this is only logged for
            // debugging.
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

/// Why a picture could not be loaded.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Failure {
    #[error("it could not be downloaded: {}", .0.reason())]
    Download(#[from] Error),
    #[error("it could not be read: {0}")]
    Decode(#[from] bitmap::Error),
    /// The site did not send the picture. It can be asked again at this time.
    #[error("its site did not give it")]
    Nothing { until: i64 },
}

/// Whether a picture has loaded.
enum Status {
    /// Not requested, or dropped to free memory.
    Absent,
    /// In the queue to load.
    Waiting,
    /// Being loaded. Dropping the handle cancels that.
    Loading {
        _load: task::Handle,
    },
    Ready(Bitmap),
    Failed,
}

/// The state of a picture.
struct Entry {
    status: Status,
    /// The size of the picture. It is kept when the picture is dropped, so that
    /// the placeholder has the same size.
    pixels: Option<Pixels>,
    /// When a failed picture may be requested again while the same place stays
    /// open, in seconds since 1970.
    until: Option<i64>,
    /// Whether to remove the picture once it is out of view, because the
    /// website previews were cleared.
    is_stale: bool,
    /// In how many places the picture is visible.
    shown: usize,
    /// When it was last visible, as a value of the gallery's `clock`.
    seen: u64,
}

impl Entry {
    fn new() -> Self {
        Self {
            status: Status::Absent,
            pixels: None,
            until: None,
            is_stale: false,
            shown: 0,
            seen: 0,
        }
    }

    fn is_pending(&self) -> bool {
        matches!(self.status, Status::Waiting | Status::Loading { .. })
    }

    /// The memory it uses, in bytes.
    fn weight(&self) -> usize {
        match &self.status {
            Status::Ready(bitmap) => bitmap.weight(),
            _ => 0,
        }
    }
}

/// A draft picture at its original size.
#[derive(Debug, Clone)]
pub struct Local {
    pub handle: image::Handle,
    pub pixels: Pixels,
}

/// Drafts use their local image handles and never need a download.
enum Open {
    Draft {
        selected: Selection<Local>,
        pane: Pane,
    },
    Upload {
        selected: Selection<upload::Path>,
        original: Original,
    },
}

enum Original {
    Loading { id: u64, _load: task::Handle },
    Ready(Bitmap),
    Failed,
}

/// The link previews to show below a message.
#[derive(Default)]
pub struct Previews<'a> {
    pub embeds: Vec<Element<'a, Message>>,
    /// An invisible element that loads the missing previews when the message is
    /// close to the visible area. It takes up no space.
    pub sensor: Option<Element<'a, Message>>,
    /// Whether all previews can be removed by putting the links in angle
    /// brackets.
    pub is_removable: bool,
}

/// A link preview, by its source.
#[derive(Clone, Copy)]
enum Known<'a> {
    /// From the server.
    Server(&'a Preview),
    /// From the page itself.
    Page(&'a Url, &'a Page),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use ui::runtime::keyboard::key::Named;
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

    /// Apply a message, and then all messages that its tasks publish.
    async fn finish(gallery: &mut State, client: &Client, message: Message) {
        let mut messages = vec![message];
        while let Some(message) = messages.pop() {
            let task = gallery.update(message, client);
            messages.extend(testing::finish(task).await);
        }
    }

    /// The messages that a view of these pictures publishes when it is drawn.
    fn seen(gallery: &State, pictures: &[content::Picture]) -> Vec<Message> {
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
        let mut gallery = State::default();
        let shown = seen(&gallery, &pictures);
        assert_eq!(shown.len(), names.len());
        for message in shown {
            finish(&mut gallery, &client, message).await;
        }
        let is_there = names.map(|name| gallery.uploaded(&path(&client, name)).is_some());
        assert_eq!(is_there, [true, true, true, false, false]);

        let mut ui = testing::view(gallery.view(&pictures).unwrap(), (800.0, 600.0));
        assert_eq!(testing::words(&mut ui), ["torn.png", "gone.png"]);
        ui.click("gone.png").unwrap();
        let browsed = ui
            .into_messages()
            .any(|message| matches!(message, Message::Browse(file) if file.current() == &pictures[4].path));
        assert!(browsed);
    }

    #[tokio::test]
    async fn the_original_stands_in_for_a_thumbnail_that_is_refused() {
        let (server, client) = fixture::server().await;
        server.set("pictures", "fail").unwrap();
        let harbour = path(&client, "harbour.png");
        let refused = api::upload::thumbnail(&client, &harbour).await;
        assert!(matches!(refused, Err(Error::Status(status)) if status == 400));
        let mut gallery = State::default();
        let shown = Message::Shown(Source::Upload(harbour.clone()));
        finish(&mut gallery, &client, shown).await;
        assert!(gallery.uploaded(&harbour).is_some());
    }

    #[tokio::test]
    async fn a_failed_preview_keeps_its_text_and_logs_only_the_host() {
        let (server, client) = fixture::server().await;
        server.set("pictures", "fail").unwrap();
        let html = r#"<div class="message_embed"><a class="message_embed_image" href="https://a.example/x" style='background-image: url("/external_content/f00d/harbour.png?a=1")'></a><div class="data-container"><div class="message_embed_title"><a href="https://a.example/x">A page</a></div></div></div>"#;
        let previews = preview::parse(client.base_url(), html);
        let source = Source::Link(previews[0].picture.clone().unwrap());
        let failure = small(client.clone(), embeds::Cache::shared(), source.clone())
            .await
            .unwrap_err();
        let text = format!("{}: {failure}", source.origin(&client));
        assert_eq!(
            text,
            "a preview on 127.0.0.1: it could not be downloaded: \
             the server answered 400 Bad Request"
        );
        let upload = Source::Upload(path(&client, "harbour.png"));
        assert_eq!(upload.origin(&client), "an upload on 127.0.0.1");

        let mut gallery = State::default();
        finish(&mut gallery, &client, Message::Shown(source.clone())).await;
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
        let page = fixture::external(&server).join("almanac").unwrap();
        let mut gallery = State::default();
        finish(&mut gallery, &client, Message::Near(vec![page.clone()])).await;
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
        finish(&mut gallery, &client, Message::Shown(source.clone())).await;
        assert!(gallery.bitmap(&source).is_some());
    }

    #[tokio::test]
    async fn what_loads_for_a_place_is_cancelled_with_it() {
        let (_server, client) = fixture::server().await;
        let harbour = path(&client, "harbour.png");
        let mut gallery = State::default();
        let task = gallery.update(Message::Shown(Source::Upload(harbour.clone())), &client);
        gallery.leave();
        assert!(testing::finish(task).await.is_empty());
        // The picture loads again in the next place, and also after it scrolled
        // out of view.
        for message in seen(&gallery, &[picture(&client, "harbour.png")]) {
            let task = gallery.update(message, &client);
            let _ = gallery.update(Message::Hidden(Source::Upload(harbour.clone())), &client);
            assert!(testing::finish(task).await.is_empty());
        }
        finish(
            &mut gallery,
            &client,
            Message::Shown(Source::Upload(harbour.clone())),
        )
        .await;
        assert!(gallery.uploaded(&harbour).is_some());
    }

    #[test]
    fn few_pictures_load_at_once_and_the_oldest_out_of_view_are_dropped() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut gallery = State::default();
        for number in 0..10 {
            let shown = Message::Shown(Source::Upload(path(&client, &format!("{number}.png"))));
            let _ = gallery.update(shown, &client);
        }
        assert_eq!(gallery.queue.len(), 10 - MAX_LOADING);

        let mut gallery = State::default();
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
        // Its placeholder has the size of the picture.
        assert_eq!(
            gallery.pictures[&Source::Upload(second)].pixels,
            Some((800, 600))
        );
        let last = path(&client, &format!("{}.png", count - 1));
        assert!(gallery.uploaded(&last).is_some());
    }

    fn viewer(gallery: &State) -> testing::View<'_, Message> {
        let base = ui::component::text::body("behind").into();
        let mut ui = testing::view(gallery.over(base, |message| message), (900.0, 700.0));
        testing::wait(&mut ui);
        ui
    }

    fn press(gallery: &State, key: Named) -> Option<Message> {
        let mut ui = viewer(gallery);
        let _ = ui.tap_key(key);
        ui.into_messages().next()
    }

    #[tokio::test]
    async fn arrows_start_at_the_clicked_picture_and_stop_at_the_ends_of_the_message() {
        let (_server, client) = fixture::server().await;
        let pictures = ["dot.png", "harbour.png"].map(|name| picture(&client, name));
        let mut gallery = State::default();
        for picture in &pictures {
            gallery.keep(&picture.path, bitmap(120, 80));
        }
        gallery.keep(&path(&client, "ladder.png"), bitmap(120, 80));
        let mut ui = testing::view(gallery.view(&pictures).unwrap(), (800.0, 600.0));
        testing::click(&mut ui, 180.0, 45.0);
        let open = ui.into_messages().find(|it| matches!(it, Message::Open(_)));
        finish(&mut gallery, &client, open.unwrap()).await;

        let shown = |gallery: &State| {
            let mut ui = viewer(gallery);
            ui.click("Open in Browser").unwrap();
            let Some(Message::Browse(selected)) = ui.into_messages().next() else {
                panic!("the browser button should open the image on screen");
            };
            selected.current().clone()
        };
        assert_eq!(shown(&gallery), pictures[1].path);
        assert!(press(&gallery, Named::ArrowRight).is_none());
        let left = press(&gallery, Named::ArrowLeft).unwrap();
        finish(&mut gallery, &client, left).await;
        assert_eq!(shown(&gallery), pictures[0].path);
        assert!(press(&gallery, Named::ArrowLeft).is_none());
        let right = press(&gallery, Named::ArrowRight).unwrap();
        finish(&mut gallery, &client, right).await;
        assert_eq!(shown(&gallery), pictures[1].path);
    }

    #[tokio::test]
    async fn a_missing_picture_can_be_left_while_loading_and_after_failure() {
        let (_server, client) = fixture::server().await;
        let paths = ["dot.png", "gone.png"].map(|name| path(&client, name));
        let selected = Selection::at(paths.into(), 0).unwrap();
        let mut gallery = State::default();
        let first = gallery.update(Message::Open(selected), &client);
        let stale = testing::first(first).await.unwrap();
        let right = press(&gallery, Named::ArrowRight).unwrap();
        let second = gallery.update(right, &client);
        assert!(press(&gallery, Named::ArrowLeft).is_some());
        let second_reply = testing::first(second).await.unwrap();
        let _ = gallery.update(second_reply, &client);
        assert!(viewer(&gallery).find("Couldn't load image").is_ok());
        let left = press(&gallery, Named::ArrowLeft).unwrap();
        let newest = gallery.update(left, &client);
        let _ = gallery.update(stale, &client);
        assert!(matches!(
            gallery.open,
            Some(Open::Upload {
                original: Original::Loading { .. },
                ..
            })
        ));
        let _ = gallery.update(Message::Close, &client);
        assert!(testing::finish(newest).await.is_empty());
    }

    #[tokio::test]
    async fn drafts_navigate_locally_without_a_browser_action_or_a_download() {
        let client = fixture::nowhere();
        let pictures = [10, 20].map(|width| Local {
            handle: bitmap(width, 20).handle,
            pixels: (width, 20),
        });
        let mut gallery = State::default();
        let preview = Message::Preview {
            selected: Selection::at(pictures.into(), 1).unwrap(),
            pane: Pane::Beside,
        };
        let task = gallery.update(preview, &client);
        assert!(testing::finish(task).await.is_empty());
        assert!(viewer(&gallery).find("Open in Browser").is_err());
        assert!(press(&gallery, Named::ArrowRight).is_none());
        let left = press(&gallery, Named::ArrowLeft).unwrap();
        let task = gallery.update(left, &client);
        assert!(testing::finish(task).await.is_empty());
        let Some(Open::Draft { selected, pane }) = &gallery.open else {
            panic!("a draft image should still be open");
        };
        assert_eq!(selected.current().pixels, (10, 20));
        assert_eq!(*pane, Pane::Beside);
        gallery.leave();
        assert!(!gallery.is_open());
    }

    #[tokio::test]
    async fn a_picture_opens_large_and_closes_again() {
        const WINDOW: (f32, f32) = (900.0, 700.0);

        let (_server, client) = fixture::server().await;
        let harbour = path(&client, "harbour.png");
        let mut gallery = State::default();
        gallery.keep(&harbour, bitmap(800, 500));
        let pictures = [picture(&client, "harbour.png")];
        let mut ui = testing::view(gallery.view(&pictures).unwrap(), WINDOW);
        testing::click(&mut ui, 100.0, 100.0);
        let open = ui.into_messages().find(|it| matches!(it, Message::Open(_)));
        finish(&mut gallery, &client, open.unwrap()).await;
        let Some(Open::Upload {
            original: Original::Ready(bitmap),
            ..
        }) = &gallery.open
        else {
            panic!("the full image should have loaded");
        };
        assert_eq!(bitmap.pixels, (1200, 750));

        let closes = |act: fn(&mut testing::View<'_, Message>)| {
            let mut ui = viewer(&gallery);
            act(&mut ui);
            ui.into_messages().any(|it| matches!(it, Message::Close))
        };
        assert!(!closes(|_| {}));
        assert!(closes(|ui| {
            let _ = ui.tap_key(Named::Escape);
        }));
        assert!(closes(|ui| testing::click(ui, 10.0, 650.0)));
        assert!(closes(|ui| testing::click(ui, 880.0, 20.0)));
        assert!(!closes(|ui| testing::click(ui, 450.0, 300.0)));
        finish(&mut gallery, &client, Message::Close).await;
        assert!(gallery.open.is_none());
    }
}
