//! Choosing the server: by its address, or from the communities that are
//! listed in public.

use std::collections::HashMap;

use ui::component::{button, community, form, notice};
use ui::content::image;
use ui::runtime::{Task, task};
use ui::{Action, Element};

use canard_client::address;
use canard_client::{Error, api};

use crate::picture;

/// The name of the field.
const FIELD: &str = "server";
/// The most places that are listed at once.
const MOST: usize = 50;
/// The most logos that are downloaded at once.
const DOWNLOADS: usize = 6;
/// The largest side of a logo in pixels: as it is drawn on a 3x display.
const LOGO: u32 = 108;

/// What is typed, and what was found with it.
pub struct State {
    typed: String,
    /// The page with the communities.
    pub(super) page: String,
    communities: Communities,
    /// The logos that were asked for.
    logos: HashMap<address::Server, Logo>,
    /// Shared by the logos, most of which are on one host.
    client: reqwest::Client,
    /// Which of the choices Enter takes.
    chosen: usize,
    /// The server that is being asked how to sign in.
    asked: Option<Asked>,
    error: Option<String>,
}

/// The communities to search, which are not asked for before someone types.
enum Communities {
    Unasked,
    Loading { _request: task::Handle },
    Known(Vec<api::community::Community>),
    Failed,
}

/// The logo of a community. It is asked for only once.
enum Logo {
    /// The download ends with this.
    Loading {
        _request: task::Handle,
    },
    Loaded(image::Handle),
    Missing,
}

struct Asked {
    address: address::Server,
    /// The question ends with this.
    _request: task::Handle,
}

/// A place to go on to.
struct Choice<'a> {
    address: address::Server,
    /// What is known of it, unless it is only an address that was typed.
    community: Option<&'a api::community::Community>,
}

/// What the parent has to do.
pub enum Instruction {
    /// Sign in to this server.
    Enter(api::server::Server),
    /// Go back to where the person came from.
    Leave,
}

#[derive(Debug, Clone)]
pub enum Message {
    Typed(String),
    Listed(Result<Vec<api::community::Community>, Error>),
    /// The logo of a community arrived, or there is none to be had.
    Pictured {
        address: address::Server,
        logo: Option<image::Handle>,
    },
    /// Ask for the communities again.
    Reload,
    Up,
    Down,
    /// Take the choice that stands out.
    Submit,
    Choose(address::Server),
    /// A server answered how one can sign in, or did not.
    Answered {
        address: address::Server,
        answer: Result<api::server::Server, Error>,
    },
    /// Stop asking, or leave if nothing is being asked.
    Back,
}

/// Move the focus to the field.
pub fn focus() -> Task<Message> {
    form::focus(FIELD)
}

impl State {
    pub fn new() -> Self {
        // A test has to name a page of its own.
        let page = if cfg!(test) {
            "http://127.0.0.1:1/"
        } else {
            api::community::PAGE
        };
        Self {
            typed: String::new(),
            page: page.into(),
            communities: Communities::Unasked,
            logos: HashMap::new(),
            client: reqwest::Client::new(),
            chosen: 0,
            asked: None,
            error: None,
        }
    }

    /// What Enter and the pointer can take: an address that was typed, and
    /// the communities that match.
    fn choices(&self) -> Vec<Choice<'_>> {
        let found = match &self.communities {
            Communities::Known(known) => api::community::search(known, &self.typed),
            _ => Vec::new(),
        };
        let typed = address::Server::parse(&self.typed)
            .filter(|address| found.iter().all(|it| it.address != *address));
        let typed = typed.map(|address| Choice {
            address,
            community: None,
        });
        let found = found.into_iter().map(|community| Choice {
            address: community.address.clone(),
            community: Some(community),
        });
        typed.into_iter().chain(found).take(MOST).collect()
    }

    fn load(&mut self) -> Task<Message> {
        let page = self.page.clone();
        let request = async move { api::community::list(&page).await };
        let (request, handle) = Task::perform(request, Message::Listed).abortable();
        self.communities = Communities::Loading {
            _request: handle.abort_on_drop(),
        };
        request
    }

    /// Load the next logos of the communities that match, the best first.
    fn load_logos(&mut self) -> Task<Message> {
        let is_loading = |logo: &&Logo| matches!(logo, Logo::Loading { .. });
        let loading = self.logos.values().filter(is_loading).count();
        let choices = self.choices().into_iter();
        let missing = choices.filter(|it| !self.logos.contains_key(&it.address));
        let icons = missing.filter_map(|it| Some((it.address, it.community?.icon.clone()?)));
        let next: Vec<_> = icons.take(DOWNLOADS.saturating_sub(loading)).collect();
        Task::batch(next.into_iter().map(|(address, icon)| {
            let logo = picture::glimpse(self.client.clone(), icon.into(), LOGO);
            let place = address.clone();
            let request = async move {
                Message::Pictured {
                    address: place,
                    logo: logo.await,
                }
            };
            let (request, handle) = Task::future(request).abortable();
            let _request = handle.abort_on_drop();
            self.logos.insert(address, Logo::Loading { _request });
            request
        }))
    }

    /// The logo of a community, once it is loaded.
    pub fn logo(&self, address: &address::Server) -> Option<&image::Handle> {
        match self.logos.get(address)? {
            Logo::Loaded(logo) => Some(logo),
            Logo::Loading { .. } | Logo::Missing => None,
        }
    }

    fn step(&mut self, chosen: usize) -> Action<Instruction, Message> {
        let last = self.choices().len().saturating_sub(1);
        self.chosen = chosen.min(last);
        Action::task(community::reveal(self.chosen))
    }

    /// React to a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Typed(typed) => {
                self.typed = typed;
                self.asked = None;
                self.error = None;
                self.chosen = 0;
                let is_first = matches!(self.communities, Communities::Unasked);
                let list = if is_first && !self.typed.trim().is_empty() {
                    self.load()
                } else {
                    Task::none()
                };
                let logos = self.load_logos();
                Action::task(Task::batch([list, logos, community::reveal(0)]))
            }
            Message::Reload => Action::task(self.load()),
            Message::Listed(result) => {
                self.communities = match result {
                    Ok(known) => Communities::Known(known),
                    Err(err) => {
                        tracing::warn!("Failed to load the communities: {err}");
                        Communities::Failed
                    }
                };
                Action::task(self.load_logos())
            }
            Message::Pictured { address, logo } => {
                let logo = logo.map_or(Logo::Missing, Logo::Loaded);
                self.logos.insert(address, logo);
                Action::task(self.load_logos())
            }
            Message::Up => self.step(self.chosen.saturating_sub(1)),
            Message::Down => self.step(self.chosen + 1),
            Message::Submit => {
                let chosen = self.choices().into_iter().nth(self.chosen);
                match chosen {
                    Some(choice) => self.update(Message::Choose(choice.address)),
                    None => Action::none(),
                }
            }
            Message::Choose(_) if self.asked.is_some() => Action::none(),
            Message::Choose(address) => {
                self.error = None;
                self.chosen = self
                    .choices()
                    .iter()
                    .position(|it| it.address == address)
                    .unwrap_or(self.chosen);
                let server = address.clone();
                let request = async move {
                    Message::Answered {
                        answer: api::server::look(&server).await,
                        address: server,
                    }
                };
                let (request, handle) = Task::future(request).abortable();
                self.asked = Some(Asked {
                    address,
                    _request: handle.abort_on_drop(),
                });
                Action::task(request)
            }
            Message::Answered { address, answer } => {
                // The answer of one that is not asked any more can still come.
                if self
                    .asked
                    .take_if(|asked| asked.address == address)
                    .is_none()
                {
                    return Action::none();
                }
                match answer {
                    Ok(server) => Action::instruction(Instruction::Enter(server)),
                    Err(err) => {
                        tracing::warn!("A server did not say how to sign in: {err}");
                        self.error = Some(match err {
                            Error::Http(_) => {
                                format!("Couldn't reach {address}. Check the address.")
                            }
                            Error::Api { .. } => format!("{address} didn't let you in."),
                            _ => format!("There is no Zulip server at {address}."),
                        });
                        Action::task(focus())
                    }
                }
            }
            Message::Back => {
                if self.asked.take().is_some() {
                    Action::none()
                } else {
                    Action::instruction(Instruction::Leave)
                }
            }
        }
    }

    /// The server that is being asked how to sign in.
    #[cfg(test)]
    pub fn asked(&self) -> Option<address::Server> {
        self.asked.as_ref().map(|asked| asked.address.clone())
    }

    /// Draw the card.
    pub fn view(&self, can_leave: bool) -> Element<'_, Message> {
        let choices = self.choices();
        let has_choices = !choices.is_empty();
        let is_asking = self.asked.is_some();
        let note = match &self.communities {
            _ if self.typed.trim().is_empty() => {
                community::Note::Words("Public communities show up here as you type.")
            }
            Communities::Loading { .. } | Communities::Unasked => community::Note::Searching,
            Communities::Failed => community::Note::Problem(
                "Couldn't load the public communities. You can still type an address.",
                Message::Reload,
            ),
            Communities::Known(_) if !has_choices => {
                community::Note::Words("No community found. Type the address of your server.")
            }
            Communities::Known(_) => community::Note::None,
        };
        let rows = choices.into_iter().enumerate().map(|(position, choice)| {
            let address = choice.address.to_string();
            let row = match choice.community {
                Some(community) if community.description.is_empty() => {
                    community::choice(community.name.as_str(), address)
                }
                Some(community) => community::choice(
                    community.name.as_str(),
                    format!("{address} \u{b7} {}", community.description),
                ),
                None => community::choice(address, "Go to this address"),
            };
            row.picture(self.logo(&choice.address))
                .active(position == self.chosen)
                .on_press((!is_asking).then_some(Message::Choose(choice.address)))
        });
        let mut parts: Vec<Element<'_, Message>> = vec![
            form::text_field(
                "Server",
                "Name or address, like chat.example.com",
                &self.typed,
                Message::Typed,
            )
            .name(FIELD)
            .on_submit(Message::Submit)
            .into(),
            community::list(rows, note),
        ];
        parts.extend(self.error.as_deref().map(notice::error));
        parts.push(
            button::primary(if is_asking {
                "Connecting..."
            } else {
                "Continue"
            })
            .disabled(is_asking || !has_choices)
            .on_press(Message::Submit)
            .into(),
        );
        if can_leave || is_asking {
            parts.push(button::cancel("Cancel").on_press(Message::Back).into());
        }
        let card = form::card("Sign in to Zulip", Some("First, find your server."), parts);
        form::guided(card, |key| {
            Some(match key {
                form::Key::Escape => Message::Back,
                form::Key::Up => Message::Up,
                form::Key::Down => Message::Down,
            })
        })
    }
}
