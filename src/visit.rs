//! What was open last, to open it again at the next start.

use std::path::PathBuf;

use canard_model::people::People;
use serde::{Deserialize, Serialize};

use crate::app::chat::{Base, Pane, Place, Spot};
use crate::app::settings::Section;
use crate::session::Account;
use crate::storage;

const VERSION: u32 = 1;

/// How many places are kept of those that were open lately.
const RECENT: usize = 50;

/// What was open last, as it is on disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visits {
    /// The section of the settings.
    pub section: Option<Section>,
    /// The account whose organization was in view.
    account: Option<Key>,
    /// The channel that was open in each organization.
    places: Vec<(Key, Spot)>,
    /// Whether the direct messages were in view, and no organization.
    pub is_home: bool,
    /// The direct conversation that was open, and the account it belongs to.
    conversation: Option<(Key, People)>,
    /// Whether it is hidden whom such a conversation is with.
    pub hides_profile: bool,
    /// The places that were in view, the last one first.
    recent: Vec<Recent>,
}

/// A place that was in view.
#[derive(Debug, Clone, PartialEq)]
struct Recent {
    account: Key,
    place: Place,
    /// When someone came there.
    time: i64,
}

/// Tells accounts apart.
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

/// Named fields that may all be missing, so that older and newer versions
/// read each other's files.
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

/// What was open among the direct messages.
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
    topic: Option<String>,
    /// Whether the topic was beside the channel.
    #[serde(default)]
    beside: bool,
}

/// A place that was in view: a channel, one of its topics or some people.
#[derive(Debug, Serialize, Deserialize)]
struct Seen {
    #[serde(flatten)]
    account: Key,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    people: Option<People>,
    #[serde(default)]
    time: i64,
}

impl Visits {
    /// What was saved. Without a file, or with a damaged one, it is nothing.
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
                    let place = base.narrowed(visit.topic.as_deref());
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
            recent: file
                .recent
                .into_iter()
                .filter_map(|seen| {
                    let base = match (seen.channel, seen.people) {
                        (Some(id), _) => Base::Channel(id),
                        (None, people) => Base::Direct(people?),
                    };
                    Some(Recent {
                        account: seen.account,
                        place: base.narrowed(seen.topic.as_deref()),
                        time: seen.time,
                    })
                })
                .collect(),
        }
    }

    /// Write it down. It is a small file.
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
                        topic: place.name().map(str::to_owned),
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
                    topic: it.place.name().map(str::to_owned),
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

    /// Whether the organization of this account was in view.
    pub fn is_last(&self, account: &Account) -> bool {
        self.account.as_ref().is_some_and(|last| last.is(account))
    }

    /// The organization of this account is in view.
    pub fn enter(&mut self, account: &Account) {
        self.account = Some(account.into());
    }

    /// What was open for an account.
    pub fn place(&self, account: &Account) -> Option<&Spot> {
        self.places
            .iter()
            .find_map(|(key, spot)| key.is(account).then_some(spot))
    }

    /// Someone opened a place.
    pub fn open(&mut self, account: &Account, spot: Spot) {
        match self.places.iter_mut().find(|(key, _)| key.is(account)) {
            Some((_, last)) => *last = spot,
            None => self.places.push((account.into(), spot)),
        }
    }

    /// A place came into view at this time.
    pub fn see(&mut self, account: &Account, place: &Place, time: i64) {
        let is_same = |it: &Recent| it.account.is(account) && it.place == *place;
        if self.recent.first().is_some_and(is_same) {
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

    /// Where someone was with an account, and when they came there, the last
    /// place first. The number is less where they went later.
    pub fn recent(&self, account: &Account) -> impl Iterator<Item = (usize, &Place, i64)> {
        let recent = self.recent.iter().enumerate();
        recent
            .filter(|(_, it)| it.account.is(account))
            .map(|(index, it)| (index, &it.place, it.time))
    }

    /// The direct conversation that was open, if it is one of this account.
    pub fn conversation(&self, account: &Account) -> Option<&People> {
        let (key, people) = self.conversation.as_ref()?;
        key.is(account).then_some(people)
    }

    /// This direct conversation of an account is open now, or none is.
    pub fn converse(&mut self, open: Option<(&Account, &People)>) {
        self.conversation = open.map(|(account, people)| (account.into(), people.clone()));
    }

    /// Forget an account that signed out.
    pub fn forget(&mut self, account: &Account) {
        self.places.retain(|(key, _)| !key.is(account));
        self.account.take_if(|last| last.is(account));
        self.conversation.take_if(|(key, _)| key.is(account));
        self.recent.retain(|it| !it.account.is(account));
    }
}

/// Tests run side by side, and each keeps a file of its own.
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
        visits.section = Some(Section::Appearance);
        visits.save();
        let mut visits = Visits::load();
        assert_eq!(visits.place(&first), Some(&Place::channel(1).into()));
        assert_eq!(visits.place(&second), Some(&post));
        assert_eq!(visits.section, Some(Section::Appearance));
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
        visits.converse(Some((&account, &people)));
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
            visits.see(&account, place, time);
        }
        visits.see(&other, &places[0], 20);
        // Coming back moves a place, and staying there changes nothing.
        visits.see(&account, &places[0], 30);
        visits.see(&account, &places[0], 40);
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
            visits.see(&other, &Place::channel(id), id);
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
}
