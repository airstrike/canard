//! The page to choose a server: type its address, or search the public
//! communities.

use std::collections::HashMap;

use ui::component::{button, community, form, notice};
use ui::content::image;
use ui::runtime::{Task, task};
use ui::{Action, Element};

use canard_client::address;
use canard_client::{Error, api};

use crate::logo;

/// The id of the search field.
const FIELD: &str = "server";
/// The most choices that are listed at once.
const MAX: usize = 50;
/// The most logos that are downloaded at the same time.
const DOWNLOADS: usize = 6;
/// The largest side of a logo in pixels, enough for the list on a 3x display.
const LOGO: u32 = 108;

/// The state of the page: the typed text and the search results.
pub struct State {
    typed: String,
    /// The address of the page that lists the communities.
    pub(super) page: String,
    communities: Communities,
    /// The logos by server, including those that are loading or missing.
    logos: HashMap<address::Server, Logo>,
    /// The HTTP client for logos. It is shared because most of them are on the
    /// same host, so connections are reused.
    client: reqwest::Client,
    /// The position of the selected choice, which Enter opens.
    chosen: usize,
    /// The server whose login methods are being requested.
    request: Option<Request>,
    error: Option<String>,
}

/// The public communities. They are only loaded when the user starts typing.
enum Communities {
    Unknown,
    Loading { _request: task::Handle },
    Known(Vec<api::community::Community>),
    Failed,
}

/// The logo of a community. It is requested only once, even if that fails.
enum Logo {
    /// The running download. Dropping the handle cancels it.
    Loading {
        _request: task::Handle,
    },
    Loaded(image::Handle),
    Missing,
}

struct Request {
    address: address::Server,
    /// The running request. Dropping the handle cancels it.
    _request: task::Handle,
}

/// A server in the list of choices.
struct Choice<'a> {
    address: address::Server,
    /// The community with this address. `None` for a typed address that is not
    /// in the list.
    community: Option<&'a api::community::Community>,
}

/// An instruction for the login screen.
pub enum Instruction {
    /// Continue to the login page of this server.
    Enter(api::server::Server),
    /// Close the login screen.
    Leave,
}

#[derive(Debug, Clone)]
pub enum Message {
    Typed(String),
    Listed(Result<Vec<api::community::Community>, Error>),
    /// The download of a logo finished. `None` if it failed.
    Logo {
        address: address::Server,
        logo: Option<image::Handle>,
    },
    /// Try to load the communities again.
    Reload,
    Up,
    Down,
    /// Continue with the selected choice.
    Submit,
    Choose(address::Server),
    /// The request for the login methods of a server finished.
    Answered {
        address: address::Server,
        answer: Result<api::server::Server, Error>,
    },
    /// Cancel the running request, or close the login screen if there is none.
    Back,
}

/// Focus the search field.
pub fn focus() -> Task<Message> {
    form::focus(FIELD)
}

impl State {
    pub fn new() -> Self {
        // Tests must not contact zulip.com. They set the address of a fake
        // server.
        let page = if cfg!(test) {
            "http://127.0.0.1:1/"
        } else {
            api::community::PAGE
        };
        Self {
            typed: String::new(),
            page: page.into(),
            communities: Communities::Unknown,
            logos: HashMap::new(),
            client: reqwest::Client::new(),
            chosen: 0,
            request: None,
            error: None,
        }
    }

    /// The servers to choose from: the typed text if it is an address, followed
    /// by the communities that match it.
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
        typed.into_iter().chain(found).take(MAX).collect()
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

    /// Load logos for the matching communities, best matches first, with at
    /// most [`DOWNLOADS`] at the same time.
    fn load_logos(&mut self) -> Task<Message> {
        let is_loading = |logo: &&Logo| matches!(logo, Logo::Loading { .. });
        let loading = self.logos.values().filter(is_loading).count();
        let choices = self.choices().into_iter();
        let missing = choices.filter(|it| !self.logos.contains_key(&it.address));
        let icons = missing.filter_map(|it| Some((it.address, it.community?.icon.clone()?)));
        let next: Vec<_> = icons.take(DOWNLOADS.saturating_sub(loading)).collect();
        Task::batch(next.into_iter().map(|(address, icon)| {
            let logo = logo::preview(self.client.clone(), icon.into(), LOGO);
            let place = address.clone();
            let request = async move {
                Message::Logo {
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

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Typed(typed) => {
                self.typed = typed;
                self.request = None;
                self.error = None;
                self.chosen = 0;
                let is_first = matches!(self.communities, Communities::Unknown);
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
            Message::Logo { address, logo } => {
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
            Message::Choose(_) if self.request.is_some() => Action::none(),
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
                        answer: api::server::fetch(&server).await,
                        address: server,
                    }
                };
                let (request, handle) = Task::future(request).abortable();
                self.request = Some(Request {
                    address,
                    _request: handle.abort_on_drop(),
                });
                Action::task(request)
            }
            Message::Answered { address, answer } => {
                // The response of a cancelled request can still arrive.
                if self
                    .request
                    .take_if(|request| request.address == address)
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
                if self.request.take().is_some() {
                    Action::none()
                } else {
                    Action::instruction(Instruction::Leave)
                }
            }
        }
    }

    /// The server whose login methods are being requested.
    #[cfg(test)]
    pub fn requested(&self) -> Option<address::Server> {
        self.request.as_ref().map(|request| request.address.clone())
    }

    /// Draw the page.
    pub fn view(&self, can_leave: bool) -> Element<'_, Message> {
        let choices = self.choices();
        let has_choices = !choices.is_empty();
        let is_asking = self.request.is_some();
        let note = match &self.communities {
            _ if self.typed.trim().is_empty() => {
                community::Note::Words("Public communities show up here as you type.")
            }
            Communities::Loading { .. } | Communities::Unknown => community::Note::Searching,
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
