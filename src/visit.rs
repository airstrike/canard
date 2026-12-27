//! Saves what is open, to open it again at the next start.

use std::path::PathBuf;

use canard_model::people::People;
use canard_model::topic::Name;
use serde::{Deserialize, Serialize};

use crate::panes::chat::{Base, Pane, Place, Spot};
use crate::panes::settings::Section;
use crate::session::Account;
use crate::storage;

const VERSION: u32 = 1;

/// The most recent places that are saved.
const RECENT: usize = 50;

/// What is open in the app, as it is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visits {
    /// The open section of the settings.
    pub section: Option<Section>,
    /// The account of the organization that was last shown.
    account: Option<Key>,
    /// The open channel of each organization.
    places: Vec<(Key, Spot)>,
    /// Whether the Direct Messages page was shown instead of an organization.
    pub is_home: bool,
    /// The open direct conversation, and its account.
    conversation: Option<(Key, People)>,
    /// Whether the profile next to a direct conversation is hidden.
    pub hides_profile: bool,
    /// The conversations that were open recently, the last one first.
    recent: Vec<Recent>,
}

/// A conversation that was open recently.
#[derive(Debug, Clone, PartialEq)]
struct Recent {
    account: Key,
    place: Place,
    /// When it was opened.
    time: i64,
}

/// Identifies an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Key {
    server: String,
    email: String,
}

impl From<&Account> for Key {
    fn from(account: &Account) -> Self {
        Self {
            server: account.server_url.clone(),
            email: account.email.clone(),
        }
    }
}

impl Key {
    fn is(&self, account: &Account) -> bool {
        self.server == account.server_url && self.email == account.email
    }
}

/// The JSON format. Every field can be missing, so that older and newer
/// versions can read each other's files.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    version: u32,
    settings: String,
    account: Option<Key>,
    places: Vec<Visit>,
    direct: Direct,
    recent: Vec<Seen>,
}

/// The state of the Direct Messages page.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Direct {
    in_view: bool,
    hides_profile: bool,
    account: Option<Key>,
    people: Option<People>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Visit {
    #[serde(flatten)]
    account: Key,
    channel: i64,
    #[serde(default)]
    topic: Option<Name>,
    /// Whether the topic was open in the pane next to the channel.
    #[serde(default)]
    beside: bool,
}

/// A recent conversation: a channel, a topic in one, or a direct conversation.
#[derive(Debug, Serialize, Deserialize)]
struct Seen {
    #[serde(flatten)]
    account: Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    topic: Option<Name>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
    #[serde(default)]
    time: i64,
}

impl Visits {
    /// Load the saved state. It is empty if the file is missing or damaged.
    pub fn load() -> Self {
        let path = path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let file: File = serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("{} can not be read: {error}", path.display());
            File::default()
        });
        Self {
            section: Section::find(&file.settings),
            account: file.account,
            places: file
                .places
                .into_iter()
                .map(|visit| {
                    let base = Base::Channel(visit.channel);
                    let place = base.narrowed(visit.topic.as_ref());
                    let pane = if visit.beside {
                        Pane::Beside
                    } else {
                        Pane::Main
                    };
                    (visit.account, Spot { place, pane })
                })
                .collect(),
            is_home: file.direct.in_view,
            conversation: file.direct.account.zip(file.direct.people),
            hides_profile: file.direct.hides_profile,
            recent: merged(file.recent.into_iter().filter_map(|seen| {
                let base = match (seen.channel, seen.people) {
                    (Some(id), _) => Base::Channel(id),
                    (None, people) => Base::Direct(people?),
                };
                Some(Recent {
                    account: seen.account,
                    place: base.narrowed(seen.topic.as_ref()),
                    time: seen.time,
                })
            })),
        }
    }

    /// Save the state. This blocks, because the file is small.
    pub fn save(&self) {
        let file = File {
            version: VERSION,
            settings: self.section.map_or("", Section::id).to_owned(),
            account: self.account.clone(),
            places: self
                .places
                .iter()
                .filter_map(|(account, Spot { place, pane })| {
                    Some(Visit {
                        account: account.clone(),
                        channel: place.stream_id()?,
                        topic: place.name().cloned(),
                        beside: *pane == Pane::Beside,
                    })
                })
                .collect(),
            direct: Direct {
                in_view: self.is_home,
                hides_profile: self.hides_profile,
                account: self.conversation.as_ref().map(|(key, _)| key.clone()),
                people: self.conversation.as_ref().map(|(_, it)| it.clone()),
            },
            recent: self
                .recent
                .iter()
                .map(|it| Seen {
                    account: it.account.clone(),
                    channel: it.place.stream_id(),
                    topic: it.place.name().cloned(),
                    people: it.place.base().people().cloned(),
                    time: it.time,
                })
                .collect(),
        };
        let written = serde_json::to_vec_pretty(&file)
            .map_err(Into::into)
            .and_then(|bytes| storage::write_private(&path(), &bytes));
        if let Err(error) = written {
            tracing::warn!("What is open was not saved: {error}");
        }
    }

    /// Whether the saved file would be the same. Unlike `==`, this also compares
    /// the upper and lower case of topics.
    pub fn is_saved_like(&self, other: &Self) -> bool {
        self == other && self.topics().eq(other.topics())
    }

    /// The topics of all places, as they are spelled.
    fn topics(&self) -> impl Iterator<Item = Option<&str>> {
        let places = self.places.iter().map(|(_, spot)| &spot.place);
        let places = places.chain(self.recent.iter().map(|it| &it.place));
        places.map(|place| place.name().map(Name::as_str))
    }

    /// Whether the organization of this account was the last one that was
    /// shown.
    pub fn is_last(&self, account: &Account) -> bool {
        self.account.as_ref().is_some_and(|last| last.is(account))
    }

    /// The organization of this account is shown now.
    pub fn enter(&mut self, account: &Account) {
        self.account = Some(account.into());
    }

    /// The channel that was open for an account.
    pub fn place(&self, account: &Account) -> Option<&Spot> {
        self.places
            .iter()
            .find_map(|(key, spot)| key.is(account).then_some(spot))
    }

    /// The user opened a channel.
    pub fn open(&mut self, account: &Account, spot: Spot) {
        match self.places.iter_mut().find(|(key, _)| key.is(account)) {
            Some((_, last)) => *last = spot,
            None => self.places.push((account.into(), spot)),
        }
    }

    /// A conversation is shown since `time`.
    pub fn record(&mut self, account: &Account, place: &Place, time: i64) {
        let is_same = |it: &Recent| it.account.is(account) && it.place == *place;
        if let Some(first) = self.recent.first_mut().filter(|it| is_same(it)) {
            // The topic can have new upper and lower case.
            first.place.clone_from(place);
            return;
        }
        self.recent.retain(|it| !is_same(it));
        self.recent.truncate(RECENT - 1);
        let recent = Recent {
            account: account.into(),
            place: place.clone(),
            time,
        };
        self.recent.insert(0, recent);
    }

    /// The recent conversations of an account with the time when they were
    /// opened, the last one first. The number is the position among the
    /// conversations of all accounts.
    pub fn recent(&self, account: &Account) -> impl Iterator<Item = (usize, &Place, i64)> {
        let recent = self.recent.iter().enumerate();
        recent
            .filter(|(_, it)| it.account.is(account))
            .map(|(index, it)| (index, &it.place, it.time))
    }

    /// The open direct conversation, if it belongs to this account.
    pub fn conversation(&self, account: &Account) -> Option<&People> {
        let (key, people) = self.conversation.as_ref()?;
        key.is(account).then_some(people)
    }

    /// Set the open direct conversation and its account, or none.
    pub fn set_direct(&mut self, open: Option<(&Account, &People)>) {
        self.conversation = open.map(|(account, people)| (account.into(), people.clone()));
    }

    /// Remove everything about an account that signed out.
    pub fn forget(&mut self, account: &Account) {
        self.places.retain(|(key, _)| !key.is(account));
        self.account.take_if(|last| last.is(account));
        self.conversation.take_if(|(key, _)| key.is(account));
        self.recent.retain(|it| !it.account.is(account));
    }
}

/// The recent places without duplicates. Files from earlier versions can have a
/// topic twice, in different upper and lower case. The first one is the newest.
fn merged(saved: impl Iterator<Item = Recent>) -> Vec<Recent> {
    let mut recent: Vec<Recent> = Vec::new();
    for seen in saved {
        let is_same = |it: &Recent| it.account == seen.account && it.place == seen.place;
        if !recent.iter().any(is_same) {
            recent.push(seen);
        }
    }
    recent
}

/// Tests run in parallel, so each thread uses its own file.
fn path() -> PathBuf {
    let folder = crate::directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("last-visit.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;

    #[cfg(unix)]
    #[test]
    fn only_their_owner_can_read_what_was_open() {
        use std::os::unix::fs::PermissionsExt;

        Visits::default().save();
        let mode = std::fs::metadata(path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    fn read(text: &str) -> Visits {
        let path = path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        Visits::load()
    }

    #[test]
    fn a_missing_or_damaged_file_is_as_if_nothing_was_open() {
        assert_eq!(Visits::load(), Visits::default());
        for text in ["", "{", "[]", "{}", r#"{"places": 3}"#, "\u{0}\u{1}"] {
            assert_eq!(read(text), Visits::default(), "{text}");
        }
        let newer = read(r#"{"settings": "a later section", "more": 1}"#);
        assert_eq!(newer, Visits::default());
    }

    #[test]
    fn the_old_appearance_page_maps_to_theme_and_each_new_page_keeps_its_own_id() {
        let mut visits = read(r#"{"settings":"appearance"}"#);
        assert_eq!(visits.section, Some(Section::Theme));
        for (page, id) in [
            (Section::Theme, "theme"),
            (Section::Fonts, "fonts"),
            (Section::App, "app"),
        ] {
            visits.section = Some(page);
            visits.save();
            let file: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path()).unwrap()).unwrap();
            assert_eq!(file["settings"], id);
            assert_eq!(Visits::load().section, Some(page));
        }
    }

    #[test]
    fn each_account_has_its_place_after_a_restart() {
        let (first, second) = (
            fixture::account(),
            Account {
                email: "imke@harbor.example".into(),
                ..fixture::account()
            },
        );
        let post = Spot {
            place: Place::topic(2, ""),
            pane: Pane::Beside,
        };
        let mut visits = Visits::default();
        visits.open(&first, Place::channel(1).into());
        visits.open(&second, post.clone());
        visits.enter(&second);
        visits.section = Some(Section::Fonts);
        visits.save();
        let mut visits = Visits::load();
        assert_eq!(visits.place(&first), Some(&Place::channel(1).into()));
        assert_eq!(visits.place(&second), Some(&post));
        assert_eq!(visits.section, Some(Section::Fonts));
        assert!(visits.is_last(&second) && !visits.is_last(&first));
        visits.forget(&second);
        assert_eq!(visits.place(&second), None);
        assert!(!visits.is_last(&second));
    }

    #[test]
    fn a_direct_conversation_is_found_again() {
        let account = fixture::account();
        let people = People::new([1, 3]);
        let mut visits = Visits::default();
        visits.set_direct(Some((&account, &people)));
        visits.is_home = true;
        visits.hides_profile = true;
        visits.save();
        let mut visits = Visits::load();
        assert_eq!(visits.conversation(&account), Some(&people));
        assert!(visits.is_home && visits.hides_profile);
        visits.forget(&account);
        assert_eq!(visits.conversation(&account), None);
    }

    #[test]
    fn the_last_places_are_known_after_a_restart() {
        let account = fixture::account();
        let other = Account {
            email: "imke@harbor.example".into(),
            ..fixture::account()
        };
        let places = [
            Place::channel(1),
            Place::topic(2, ""),
            Place::Direct(People::new([1, 3])),
        ];
        let mut visits = Visits::default();
        for (place, time) in places.iter().zip(10..) {
            visits.record(&account, place, time);
        }
        visits.record(&other, &places[0], 20);
        // Returning to a conversation moves it to the front. Staying in it
        // changes nothing.
        visits.record(&account, &places[0], 30);
        visits.record(&account, &places[0], 40);
        visits.save();
        let mut visits = Visits::load();
        let recent: Vec<_> = visits.recent(&account).collect();
        let expected = [
            (0, &places[0], 30),
            (2, &places[2], 12),
            (3, &places[1], 11),
        ];
        assert_eq!(recent, expected);
        visits.forget(&account);
        assert_eq!(visits.recent(&account).count(), 0);
        assert_eq!(visits.recent(&other).count(), 1);

        for id in 0..200 {
            visits.record(&other, &Place::channel(id), id);
        }
        assert_eq!(visits.recent(&other).count(), RECENT);
    }

    #[test]
    fn a_place_of_an_older_version_fills_the_window() {
        let account = fixture::account();
        let (server, email) = (&account.server_url, &account.email);
        let visits = read(&format!(
            r#"{{"places": [{{"server": "{server}", "email": "{email}", "channel": 2, "topic": "a"}}]}}"#
        ));
        assert_eq!(visits.place(&account), Some(&Place::topic(2, "a").into()));
    }
    #[test]
    fn a_topic_that_was_saved_in_two_spellings_is_one_recent_place() {
        let account = fixture::account();
        let (server, email) = (&account.server_url, &account.email);
        let seen = |topic: &str, time: i64| {
            format!(
                r#"{{"server": "{server}", "email": "{email}", "channel": 2, "topic": "{topic}", "time": {time}}}"#
            )
        };
        let saved = [seen("Boats", 30), seen("lunch", 20), seen("boats", 10)];
        let visits = read(&format!(r#"{{"recent": [{}]}}"#, saved.join(",")));
        let recent: Vec<_> = visits
            .recent(&account)
            .map(|(_, place, time)| (place.name().unwrap().as_str(), time))
            .collect();
        assert_eq!(recent, [("Boats", 30), ("lunch", 20)]);
    }
}
