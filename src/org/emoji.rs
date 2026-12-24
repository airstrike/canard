//! The emoji of an organization: the standard ones that the server has names
//! for, and custom ones with images. Both are saved on disk, so they are
//! available right after the start.

pub mod catalog;
mod disk;

use std::collections::HashMap;
use std::sync::Arc;

use canard_client::Client;
use canard_model::emoji::{self, Custom, Emoji, Kind};
use tokio::sync::Semaphore;
use ui::component::emoji::Symbol;
use ui::content::image;
use ui::runtime::{Task, task};

pub use catalog::Catalog;
pub use disk::forget;

/// The most images that are downloaded at the same time.
const DOWNLOADS: usize = 6;

/// The name and image of the emoji that comes with every Zulip server.
const EXTRA: (&str, &str) = (
    "zulip",
    "/static/generated/emoji/images/emoji/unicode/zulip.png",
);

/// Names or images were loaded.
#[derive(Debug, Clone)]
pub enum Message {
    /// The names of the standard emoji, with the address that they came from.
    /// `None` if they couldn't be loaded.
    Named(Option<(String, catalog::Standard)>),
    /// The image of an emoji was loaded. `None` if that failed.
    Drawn {
        code: String,
        picture: Option<image::Handle>,
    },
}

/// The state of the image of an emoji.
#[derive(Debug, Clone)]
enum Drawing {
    Wanted,
    Loading,
    Loaded(image::Handle),
}

/// The emoji of an organization, and their images.
#[derive(Default)]
pub struct State {
    pub catalog: Catalog,
    /// All custom emoji, including deactivated ones.
    custom: Vec<Custom>,
    /// The images by emoji code.
    drawings: HashMap<String, Drawing>,
    /// The address that the names came from.
    source: Option<String>,
    /// The running downloads. Dropping these cancels them.
    loads: Vec<task::Handle>,
}

impl State {
    /// Start with the custom emoji from the cache.
    pub fn new(custom: Vec<Custom>) -> Self {
        let mut state = Self::default();
        state.set_custom(custom);
        state
    }

    /// The custom emoji, for the cache.
    pub fn custom(&self) -> &[Custom] {
        &self.custom
    }

    /// Load what is saved on disk. The names are available this way even if the
    /// server can't be reached.
    pub fn restore(&mut self, client: &Client) -> Task<Message> {
        let server = client.base_url().to_owned();
        let names = Task::perform(disk::names(server), Message::Named);
        Task::batch([names, self.load(client)])
    }

    /// Use the emoji that the server sends when a connection starts.
    pub fn connect(
        &mut self,
        names_url: Option<String>,
        custom: Vec<Custom>,
        client: &Client,
    ) -> Task<Message> {
        self.set_custom(custom);
        let names = names_url
            .filter(|url| self.source.as_ref() != Some(url))
            .map(|url| {
                let names = disk::refresh(client.clone(), url);
                let (names, load) = Task::perform(names, Message::Named).abortable();
                self.loads.push(load.abort_on_drop());
                names
            });
        Task::batch(names.into_iter().chain([self.load(client)]))
    }

    /// Use the new list of custom emoji, after the organization changed it.
    pub fn change(&mut self, custom: Vec<Custom>, client: &Client) -> Task<Message> {
        self.set_custom(custom);
        self.load(client)
    }

    /// Store names or an image that were loaded.
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Named(Some((source, standard))) => {
                self.source = Some(source);
                self.catalog.standard = Arc::new(standard);
            }
            Message::Named(None) => {}
            Message::Drawn { code, picture } => {
                let drawing = picture.map_or(Drawing::Wanted, Drawing::Loaded);
                self.drawings.insert(code, drawing);
            }
        }
    }

    fn set_custom(&mut self, custom: Vec<Custom>) {
        let extra = Emoji {
            name: EXTRA.0.to_owned(),
            code: EXTRA.0.to_owned(),
            kind: Kind::Extra,
        };
        self.catalog.set_drawn(&custom, extra);
        self.custom = custom;
    }

    /// Load the images that are missing.
    fn load(&mut self, client: &Client) -> Task<Message> {
        let gate = Arc::new(Semaphore::new(DOWNLOADS));
        // Load the images of active emoji first.
        let (old, new): (Vec<_>, Vec<_>) = self.custom.iter().partition(|it| it.deactivated);
        let pictures = new.into_iter().chain(old).map(|custom| {
            let url = custom.still_url.as_ref().unwrap_or(&custom.source_url);
            (custom.id.as_str(), url.as_str())
        });
        let mut tasks = Vec::new();
        for (code, url) in pictures.chain([EXTRA]) {
            if matches!(
                self.drawings.get(code),
                Some(Drawing::Loading | Drawing::Loaded(_))
            ) {
                continue;
            }
            self.drawings.insert(code.to_owned(), Drawing::Loading);
            let (client, gate) = (client.clone(), Arc::clone(&gate));
            let (code, url) = (code.to_owned(), url.to_owned());
            tasks.push(Task::future(async move {
                let _permit = gate.acquire().await;
                let picture = disk::picture(&client, &url).await;
                Message::Drawn { code, picture }
            }));
        }
        if tasks.is_empty() {
            return Task::none();
        }
        let (pictures, load) = Task::batch(tasks).abortable();
        self.loads.push(load.abort_on_drop());
        pictures
    }

    /// The image of a custom emoji, if it is loaded.
    fn picture(&self, emoji: &Emoji) -> Option<&image::Handle> {
        match self.drawings.get(&emoji.code)? {
            Drawing::Loaded(handle) if emoji.kind != Kind::Unicode => Some(handle),
            _ => None,
        }
    }

    /// Whether an emoji can be shown and offered: it has characters, or it is
    /// an active custom one with an image.
    pub fn can_show(&self, emoji: &Emoji) -> bool {
        match emoji.kind {
            Kind::Unicode => emoji::characters(&emoji.code).is_some(),
            _ => self.picture(emoji).is_some() && self.catalog.is_offered(emoji),
        }
    }

    /// How an emoji is drawn: as an image, as characters, or as its name.
    pub fn symbol(&self, emoji: &Emoji) -> Symbol<'static> {
        let picture = self.picture(emoji).cloned().map(Symbol::Picture);
        picture
            .or_else(|| self.catalog.characters(emoji).map(Symbol::Characters))
            .unwrap_or_else(|| Symbol::Name(emoji.name.clone().into()))
    }
}

#[cfg(test)]
impl State {
    /// Set an image as if it had been loaded.
    pub fn draw(&mut self, code: &str, picture: image::Handle) {
        self.update(Message::Drawn {
            code: code.to_owned(),
            picture: Some(picture),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom(id: &str, name: &str, deactivated: bool) -> Custom {
        Custom {
            id: id.into(),
            name: name.into(),
            source_url: format!("/{id}.png"),
            still_url: None,
            deactivated,
        }
    }

    fn picture() -> image::Handle {
        image::Handle::from_rgba(1, 1, vec![255; 4])
    }

    #[test]
    fn a_drawn_emoji_shows_its_name_before_it_has_its_picture() {
        let mut state = State::new(vec![custom("7", "duck", false), custom("8", "old", true)]);
        let emoji = |name: &str, code: &str| Emoji {
            name: name.into(),
            code: code.into(),
            kind: Kind::Custom,
        };
        let (duck, old) = (emoji("duck", "7"), emoji("old", "8"));
        assert_eq!(state.symbol(&duck), Symbol::Name("duck".into()));
        assert!(!state.can_show(&duck));
        for code in ["7", "8"] {
            state.draw(code, picture());
        }
        assert!(matches!(state.symbol(&duck), Symbol::Picture(_)));
        assert!(state.can_show(&duck));
        // Existing reactions still show the image of a deactivated emoji.
        assert!(matches!(state.symbol(&old), Symbol::Picture(_)));
        assert!(!state.can_show(&old));
    }

    #[test]
    fn a_picture_that_failed_to_load_is_requested_again() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut state = State::new(vec![custom("7", "duck", false)]);
        // The custom emoji and the one that comes with Zulip.
        assert_eq!(state.load(&client).units(), 2);
        assert_eq!(state.load(&client).units(), 0);
        state.update(Message::Drawn {
            code: "7".into(),
            picture: None,
        });
        assert_eq!(state.load(&client).units(), 1);
    }

    /// Run a task, and handle its messages.
    async fn finish(state: &mut State, task: Task<Message>) {
        for message in ui::testing::finish(task).await {
            state.update(message);
        }
    }

    #[tokio::test]
    async fn the_emoji_of_a_server_are_there_again_without_it() {
        let server = fake::Server::start(fake::Community::Tidepool, 0);
        let server = server.await.unwrap();
        let client = Client::new(server.url(), "wren@tidepool.test", "none");
        let tide = Custom {
            source_url: "/user_avatars/2/emoji/images/2.png".into(),
            ..custom("2", "tide", false)
        };
        let emoji = Emoji {
            name: "tide".into(),
            code: "2".into(),
            kind: Kind::Custom,
        };
        let names = Some("/static/emoji.json".to_owned());
        let mut state = State::default();
        let task = state.connect(names.clone(), vec![tide.clone()], &client);
        finish(&mut state, task).await;
        assert!(state.can_show(&emoji));
        let count = state.catalog.standard().count();
        assert!(count > 1_500, "{count}");
        // Everything is loaded, so there are no requests.
        assert_eq!(state.connect(names, vec![tide.clone()], &client).units(), 0);

        drop(server);
        let mut state = State::new(vec![tide]);
        let task = state.restore(&client);
        finish(&mut state, task).await;
        assert!(state.can_show(&emoji));
        assert_eq!(state.catalog.standard().count(), count);
    }
}
