//! Searching the channels of the organization, or the open direct conversation,
//! and what was found.

use canard_client::api::search::{Found, Page, Part, Scope};
use canard_client::error::Error;
use canard_client::{Client, api};
use ui::component::window::Room;
use ui::component::{Tone, search};
use ui::interaction::sensor;
use ui::runtime::Task;
use ui::{Action, Element, Widget};

use super::chat::content;
use super::chat::{Look, Place, time};
use super::relocation::Relocation;
use super::stream;
use crate::org::Org;
use crate::org::emoji::catalog::Standard;

/// What happens in a search.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show the field, which the header had no room for.
    Open(Room),
    Type(String),
    Submit,
    /// The server answered the question with this number.
    Answered {
        id: u64,
        page: Result<Page, Error>,
    },
    /// Go on, as the last result came into view or after that failed.
    More,
    /// Go to a message.
    Choose {
        place: Place,
        id: i64,
    },
    Close,
}

/// What the parent has to do.
pub enum Instruction {
    /// Go to a message in a place.
    GoTo { place: Place, id: i64 },
}

/// What is typed, and the search that is open.
#[derive(Debug, Default)]
pub struct State {
    /// Where it searches.
    scope: Scope,
    words: String,
    search: Option<Search>,
    /// Whether it is on top of the conversation in a window without room.
    is_over: bool,
    /// How many questions were asked.
    asked: u64,
}

/// What was found for some words.
#[derive(Debug)]
struct Search {
    words: String,
    found: Vec<Found>,
    /// The oldest message that was found, which may be gone by now.
    oldest: Option<i64>,
    load: Load,
    /// Whether changes were missed, so that it has to start over.
    is_stale: bool,
    /// What happened since the server was asked, as its answer can be older.
    changes: Vec<Change>,
}

/// What happened to messages.
#[derive(Debug, Clone)]
pub enum Change {
    /// They went to another topic.
    Moved(Relocation),
    /// One has another text, which the server also made HTML of.
    Edited {
        id: i64,
        content: String,
        html: Option<String>,
    },
    Deleted(Vec<i64>),
}

impl Change {
    fn apply(&self, found: &mut Vec<Found>, words: &str) {
        match self {
            Self::Moved(relocation) => {
                for found in found {
                    relocation.apply(&mut found.message);
                }
            }
            Self::Edited { id, content, html } => {
                for found in found.iter_mut().filter(|it| it.message.id == *id) {
                    found.edit(content, html.as_deref(), words);
                }
            }
            Self::Deleted(ids) => found.retain(|it| !ids.contains(&it.message.id)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// The question with this number waits for its answer.
    Loading(u64),
    /// There are more.
    More,
    /// They are all here.
    Done,
    Failed,
}

impl State {
    /// The messages that were found.
    #[cfg(test)]
    pub fn found(&self) -> impl Iterator<Item = &canard_model::message::Message> {
        self.search
            .iter()
            .flat_map(|it| &it.found)
            .map(|it| &it.message)
    }

    /// Whether it has the place of the members.
    pub fn is_shown(&self, room: Room) -> bool {
        match room {
            Room::Beside => self.search.is_some(),
            Room::Over => self.is_over,
        }
    }

    /// Keep what was found up to date.
    pub fn follow(&mut self, change: Change) {
        if let Some(search) = &mut self.search {
            change.apply(&mut search.found, &search.words);
            if matches!(search.load, Load::Loading(_)) {
                search.changes.push(change);
            }
        }
    }

    /// Search again after the connection was gone. What was found stays in
    /// sight meanwhile.
    pub fn resume(&mut self, client: &Client) -> Task<Message> {
        if let Some(search) = &mut self.search {
            search.is_stale = true;
            search.load = Load::More;
        }
        self.ask(Some(client))
    }

    /// Search in this `scope` from now on. What was found in another is of no
    /// use there.
    pub fn enter(&mut self, scope: Scope) {
        if self.scope != scope {
            self.close();
            self.scope = scope;
        }
    }

    /// Clear the conversation, and keep what was found for later.
    pub fn put_away(&mut self) {
        self.is_over = false;
    }

    /// Forget it. An answer that is still on its way is dropped.
    pub fn close(&mut self) {
        self.words.clear();
        self.search = None;
        self.is_over = false;
    }

    /// React to a message.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
    ) -> Action<Instruction, Message> {
        match message {
            Message::Open(room) => {
                self.is_over = room == Room::Over;
                Action::task(search::focus())
            }
            Message::Type(words) => {
                self.words = words;
                Action::none()
            }
            Message::Submit => {
                let words = self.words.trim();
                if words.is_empty() {
                    self.search = None;
                    return Action::none();
                }
                self.search = Some(Search {
                    words: words.to_owned(),
                    found: Vec::new(),
                    oldest: None,
                    load: Load::More,
                    is_stale: false,
                    changes: Vec::new(),
                });
                Action::task(self.ask(client))
            }
            Message::More => Action::task(self.ask(client)),
            Message::Answered { id, page } => {
                let search = self.search.as_mut();
                let Some(search) = search.filter(|it| it.load == Load::Loading(id)) else {
                    return Action::none();
                };
                search.load = match page {
                    Ok(mut page) => {
                        if std::mem::take(&mut search.is_stale) {
                            search.found.clear();
                        }
                        search.oldest = page.found.last().map(|it| it.message.id);
                        for change in &search.changes {
                            change.apply(&mut page.found, &search.words);
                        }
                        search.found.extend(page.found);
                        if page.has_oldest {
                            Load::Done
                        } else {
                            Load::More
                        }
                    }
                    Err(err) => {
                        tracing::error!("Failed to search: {err}");
                        Load::Failed
                    }
                };
                Action::none()
            }
            Message::Choose { place, id } => {
                self.put_away();
                Action::instruction(Instruction::GoTo { place, id })
            }
            Message::Close => {
                self.close();
                Action::none()
            }
        }
    }

    /// Ask for results, or for more of them, unless they are on their way.
    fn ask(&mut self, client: Option<&Client>) -> Task<Message> {
        let (Some(client), Some(search)) = (client, &mut self.search) else {
            return Task::none();
        };
        if !matches!(search.load, Load::More | Load::Failed) {
            return Task::none();
        }
        self.asked += 1;
        let id = self.asked;
        search.load = Load::Loading(id);
        search.changes.clear();
        let (client, scope) = (client.clone(), self.scope.clone());
        let words = search.words.clone();
        let before = search.oldest.filter(|_| !search.is_stale);
        let page = async move { api::search::search(&client, &scope, &words, before).await };
        Task::perform(page, move |page| Message::Answered { id, page })
    }
}

/// The field to search in.
pub fn field<'a>(state: &'a State, org: &Org) -> Element<'a, Message> {
    let hint = match (&state.scope, &*org.info.name) {
        (Scope::Direct(people), _) => format!("Search {}", org.title(people)),
        (Scope::Channels, "") => "Search".to_owned(),
        (Scope::Channels, name) => format!("Search {name}"),
    };
    let is_open = state.search.is_some() || state.is_over || !state.words.is_empty();
    search::field(hint, &state.words, Message::Type, Message::Submit)
        .on_close(is_open.then_some(Message::Close))
        .into()
}

/// What was found, in place of the members.
pub fn view<'a>(
    state: &'a State,
    org: &'a Org,
    look: Look<'_>,
    room: Room,
) -> Element<'a, Message> {
    let field = (room == Room::Over).then(|| field(state, org));
    let results = state.search.as_ref();
    let results = results.map_or_else(
        || search::results(Vec::new()),
        |it| results_of(&state.scope, it, org, look),
    );
    search::panel(field, results)
}

fn results_of<'a>(
    scope: &Scope,
    search: &'a Search,
    org: &'a Org,
    look: Look<'_>,
) -> Element<'a, Message> {
    let mut rows: Vec<Element<'a, Message>> = Vec::with_capacity(search.found.len() + 1);
    for found in &search.found {
        let message = &found.message;
        let (place, name_of_place) = match scope {
            Scope::Direct(people) => (Place::Direct(people.clone()), None),
            Scope::Channels => {
                // One can only go to channels that are in the sidebar.
                let is_its = |id| org.streams.iter().find(|stream| stream.id == id);
                let Some(stream) = message.stream_id.and_then(is_its) else {
                    continue;
                };
                let words = stream::path(&stream.name, '\u{203a}', &message.topic);
                (Place::topic(stream.id, &message.topic), Some(words))
            }
        };
        let sender = org.person(message.sender_id);
        let name = sender.map_or(&message.sender_full_name, |user| &user.full_name);
        let choose = Message::Choose {
            place,
            id: message.id,
        };
        let time = time::short(message.timestamp, look.now);
        let row = search::found(name, time, choose)
            .tone(sender.map_or(Tone::Body, |_| look.names.tone(message.sender_id, sender)))
            .text(
                excerpt(&found.text, &org.emoji.catalog.standard),
                look.theme,
            );
        rows.push(match name_of_place {
            Some(words) => row.place(words).into(),
            None => row.into(),
        });
    }
    match search.load {
        Load::Loading(_) => rows.push(search::searching()),
        Load::Failed => rows.push(search::problem("Couldn't load results.", Message::More)),
        Load::Done if rows.is_empty() => rows.push(search::nothing()),
        Load::Done => {}
        Load::More => {
            let more = sensor(search::searching()).key(search.oldest);
            rows.push(more.on_show(|_| Message::More).boxed());
        }
    }
    search::results(rows)
}

/// A few lines of a message around its first match, and which parts of them
/// are matches.
fn excerpt(text: &[Part], emoji: &Standard) -> Vec<(String, bool)> {
    /// How many characters show before the match, and in all.
    const BEFORE: usize = 40;
    const MOST: usize = 180;

    let mut parts: Vec<(String, bool)> = text
        .iter()
        .map(|part| {
            (
                content::spell(&part.text, emoji).into_owned(),
                part.is_match,
            )
        })
        .collect();
    if let Some((words, false)) = parts.first_mut()
        && text.len() > 1
    {
        let count = words.chars().count();
        if count > BEFORE {
            let start: String = words.chars().skip(count - BEFORE).collect();
            // From the start of a word.
            let start = start.split_once(' ').map_or(&*start, |(_, rest)| rest);
            *words = format!("\u{2026}{start}");
        }
    }
    let mut left = MOST;
    let mut shown = Vec::new();
    for (words, is_match) in parts {
        let count = words.chars().count();
        if count > left {
            let mut words: String = words.chars().take(left).collect();
            words.truncate(words.trim_end().len());
            shown.push((words + "\u{2026}", is_match));
            break;
        }
        left -= count;
        shown.push((words, is_match));
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(text: &str, is_match: bool) -> Part {
        Part {
            text: text.to_owned(),
            is_match,
        }
    }

    fn words(parts: &[Part]) -> String {
        let parts = excerpt(parts, &Standard::default());
        parts.into_iter().map(|(words, _)| words).collect()
    }

    #[test]
    fn an_excerpt_begins_near_its_first_match() {
        assert_eq!(
            words(&[part("the ", false), part("trim", true)]),
            "the trim"
        );
        let long = "word ".repeat(40);
        let shown = words(&[part(&long, false), part("trim", true), part(&long, false)]);
        assert!(shown.starts_with("\u{2026}word "));
        assert!(shown.contains("word trimword"));
        assert!(shown.ends_with('\u{2026}'));
        assert!(shown.chars().count() < 190);
        assert_eq!(words(&[]), "");
    }

    #[test]
    fn letters_of_more_than_a_byte_are_not_cut() {
        let long = "\u{e9}".repeat(300);
        let shown = words(&[part(&long, false), part("trim", true)]);
        assert!(shown.contains("trim"));
        assert_eq!(words(&[part(&long, false)]).chars().count(), 181);
    }

    #[test]
    fn only_the_answer_to_the_newest_question_counts() {
        let client = Client::new("http://127.0.0.1:1", "a@b.example", "none");
        let mut state = State::default();
        let submit = |words: &str, state: &mut State| {
            let _ = state.update(Message::Type(words.into()), None);
            let _ = state.update(Message::Submit, Some(&client));
            state.asked
        };
        let old = submit("one", &mut state);
        let new = submit("two", &mut state);
        let answer = |id| Message::Answered {
            id,
            page: Ok(Page {
                found: Vec::new(),
                has_oldest: true,
            }),
        };
        let load = |state: &State| state.search.as_ref().map(|it| it.load);
        let _ = state.update(answer(old), None);
        assert_eq!(load(&state), Some(Load::Loading(new)));
        let _ = state.update(answer(new), None);
        assert_eq!(load(&state), Some(Load::Done));

        let late = submit("three", &mut state);
        let _ = state.update(Message::Close, None);
        let _ = state.update(answer(late), None);
        assert_eq!(load(&state), None, "a search that was closed stays closed");
    }
}
