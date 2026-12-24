//! The page to sign in to the chosen server: with a password, in the browser or
//! with an API key.

use ui::component::{button, form, notice};
use ui::content::image;
use ui::runtime::{Task, task};
use ui::{Action, Element};

use canard_client::api::server::{Password, Server};
use canard_client::{Client, Error, Secret, api, otp};

use super::browse;
use crate::{edition, picture, session};

/// The id of the field for the email address or username.
const LOGIN: &str = "login";

/// The state of the page: what was typed, and which step is shown.
pub struct State {
    server: Server,
    picture: Option<image::Handle>,
    login: String,
    password: Secret,
    key: Secret,
    error: Option<String>,
    page: Page,
    /// The running login request. Dropping the handle cancels it.
    request: Option<task::Handle>,
    /// Whether the system opens `zulip://` addresses with this app. A browser
    /// login ends with such an address, so it only works then.
    takes_links: bool,
}

/// The step that is shown.
enum Page {
    /// The login methods of the server.
    Ways,
    /// Waiting for the user to sign in with this method in the browser. The
    /// server encrypts the API key with the pad.
    Browser { method: String, pad: otp::Pad },
    /// The user copies an API key from the browser and pastes it here. `method`
    /// is the login method they chose, if any.
    Key { method: Option<String> },
}

/// An instruction for the login screen.
pub enum Instruction {
    Authenticated(session::Account),
    /// Go back to the choice of a server.
    Leave,
}

#[derive(Debug, Clone)]
pub enum Message {
    Pictured(Option<image::Handle>),
    Login(String),
    Password(Secret),
    Key(Secret),
    /// Sign in with the values of the fields.
    Submit,
    Answered(Result<session::Account, Error>),
    /// Sign in with the browser method at this position in the list.
    Browse(usize),
    /// Show the step to sign in with an API key.
    UseKey,
    /// Open the page with the API key in the browser.
    ShowKey,
    /// The browser opened the app with this `zulip://` address.
    Returned(Secret),
    Back,
}

/// Whether macOS opens `zulip://` addresses with this app. It does for the
/// packaged Canard, but not for "Canard Dev", so that they open in the released
/// app. On Linux and Windows no app is registered for them.
fn takes_links() -> bool {
    let program = std::env::current_exe();
    cfg!(target_os = "macos")
        && !edition::IS_DEV
        && program.is_ok_and(|it| {
            it.parent()
                .is_some_and(|folder| folder.ends_with("Contents/MacOS"))
        })
}

impl State {
    /// Show the login methods of a server, and load its logo. `known` is the
    /// logo from the list of communities, which can be smaller. It is shown
    /// while the other one loads.
    pub fn new(server: Server, known: Option<image::Handle>) -> (Self, Task<Message>) {
        let picture = match server.icon.clone() {
            Some(icon) => {
                let client = reqwest::Client::new();
                let picture = picture::glimpse(client, icon.into(), picture::LARGEST);
                Task::perform(picture, Message::Pictured)
            }
            None => Task::none(),
        };
        let state = Self {
            server,
            picture: known,
            login: String::new(),
            password: Secret::default(),
            key: Secret::default(),
            error: None,
            page: Page::Ways,
            request: None,
            takes_links: takes_links(),
        };
        (state, picture)
    }

    /// Move the focus to the first field.
    pub fn focus(&self) -> Task<Message> {
        form::focus(LOGIN)
    }

    fn show(&mut self, page: Page) -> Action<Instruction, Message> {
        self.page = page;
        self.error = None;
        self.request = None;
        self.password = Secret::default();
        self.key = Secret::default();
        Action::task(self.focus())
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Pictured(picture) => {
                self.picture = picture.or(self.picture.take());
                Action::none()
            }
            Message::Login(login) => {
                self.login = login;
                Action::none()
            }
            Message::Password(password) => {
                self.password = password;
                Action::none()
            }
            Message::Key(key) => {
                self.key = key;
                Action::none()
            }
            Message::Submit if self.request.is_some() => Action::none(),
            Message::Submit => {
                self.error = None;
                let server_url = self.server.address.as_str().to_owned();
                let login = self.login.trim().to_owned();
                let request = match self.page {
                    Page::Ways => {
                        let password = self.password.clone();
                        Task::perform(
                            with_password(server_url, login, password),
                            Message::Answered,
                        )
                    }
                    Page::Key { .. } => {
                        let key = Secret::from(self.key.reveal().trim());
                        Task::perform(with_key(server_url, login, key), Message::Answered)
                    }
                    Page::Browser { .. } => return Action::none(),
                };
                let (request, handle) = request.abortable();
                self.request = Some(handle.abort_on_drop());
                Action::task(request)
            }
            // The response to a cancelled request can still arrive.
            Message::Answered(_) if self.request.is_none() => Action::none(),
            Message::Answered(answer) => {
                self.request = None;
                match answer {
                    Ok(account) => Action::instruction(Instruction::Authenticated(account)),
                    Err(err) => {
                        /// The most characters of an error message from the
                        /// server.
                        const MOST: usize = 200;

                        tracing::warn!("Failed to sign in: {err}");
                        self.error = Some(match err {
                            Error::Api { msg, .. } => msg.chars().take(MOST).collect(),
                            _ => "Couldn't connect. Try again.".into(),
                        });
                        Action::none()
                    }
                }
            }
            Message::Browse(position) => {
                let Some(method) = self.server.methods.get(position) else {
                    return Action::none();
                };
                let name = method.name.clone();
                if !self.takes_links {
                    return self.show(Page::Key { method: Some(name) });
                }
                let pad = otp::Pad::generate();
                if browse(method.page(&pad).reveal()) {
                    self.show(Page::Browser { method: name, pad })
                } else {
                    self.error = Some("Couldn't open your browser.".into());
                    Action::none()
                }
            }
            Message::UseKey => self.show(Page::Key { method: None }),
            Message::ShowKey => {
                self.error = (!browse(&self.server.key_page()))
                    .then(|| "Couldn't open your browser.".to_owned());
                Action::none()
            }
            Message::Returned(address) => {
                let Page::Browser { pad, .. } = &self.page else {
                    tracing::debug!("An address was opened that nobody waits for");
                    return Action::none();
                };
                // On an error, keep waiting: the browser page is still open, so
                // the user can try again there.
                match otp::parse_callback(address.reveal(), pad) {
                    Ok(callback) if callback.is_from(self.server.address.as_str()) => {
                        Action::instruction(Instruction::Authenticated(session::Account {
                            server_url: self.server.address.as_str().to_owned(),
                            email: callback.email,
                            api_key: callback.api_key,
                        }))
                    }
                    Ok(_) => {
                        self.error = Some("You signed in to a different server. Try again.".into());
                        Action::none()
                    }
                    Err(err) => {
                        tracing::warn!("The answer of the browser was not valid: {err}");
                        self.error = Some("Sign-in failed. Try again.".into());
                        Action::none()
                    }
                }
            }
            Message::Back => match self.page {
                Page::Ways if self.request.take().is_some() => Action::none(),
                Page::Ways => Action::instruction(Instruction::Leave),
                Page::Browser { .. } | Page::Key { .. } => self.show(Page::Ways),
            },
        }
    }

    /// Draw the page.
    pub fn view(&self) -> Element<'_, Message> {
        let mut parts = match &self.page {
            Page::Ways => self.ways(),
            Page::Browser { method, .. } => {
                let words = format!("Sign in with {method} in your browser. It brings you back.");
                let key = button::cancel("Use an API key").on_press(Message::UseKey);
                let error = self.error.as_deref().map(notice::error);
                let parts = [form::waiting(words)].into_iter().chain(error);
                parts.chain([key.into()]).collect()
            }
            Page::Key { method } => self.with_key(method.as_deref()),
        };
        parts.push(button::cancel("Back").on_press(Message::Back).into());
        let (name, picture) = (&self.server.name, self.picture.as_ref());
        let card = form::place_card(name, self.server.address.to_string(), picture, parts);
        form::guided(card, |key| {
            (key == form::Key::Escape).then_some(Message::Back)
        })
    }

    fn ways(&self) -> Vec<Element<'_, Message>> {
        let mut parts = Vec::new();
        if let Some(password) = self.server.password {
            let (label, example) = match password {
                Password::Email => ("Email", "you@example.com"),
                Password::Username => ("Email or username", "you"),
            };
            parts.push(self.login(label, example));
            let field =
                form::text_field("Password", "Password", self.password.reveal(), |password| {
                    Message::Password(password.into())
                });
            parts.push(field.secure().on_submit(Message::Submit).into());
            parts.extend(self.warning());
        }
        parts.extend(self.error.as_deref().map(notice::error));
        if self.server.password.is_some() {
            parts.push(self.submit());
        }
        if self.server.password.is_some() && !self.server.methods.is_empty() {
            parts.push(form::or());
        }
        let is_busy = self.request.is_some();
        for (position, method) in self.server.methods.iter().enumerate() {
            let label = format!("Continue with {}", method.name);
            let way = button::secondary(label)
                .disabled(is_busy)
                .on_press(Message::Browse(position));
            parts.push(way.into());
        }
        let key = button::cancel("Use an API key")
            .disabled(is_busy)
            .on_press(Message::UseKey);
        parts.push(key.into());
        parts
    }

    fn with_key(&self, method: Option<&str>) -> Vec<Element<'_, Message>> {
        let mut parts = Vec::new();
        if let Some(method) = method {
            parts.push(form::words(format!(
                "Your browser can't bring you back to this copy of Canard, \
                 so signing in with {method} takes a key.",
            )));
        }
        let sign_in = match method {
            Some(method) => format!("Open your browser and sign in with {method}."),
            None => "Open your browser and sign in.".into(),
        };
        let password = match self.server.password {
            Some(_) => " It asks for your password, and can set one if you have none.",
            None => "",
        };
        parts.push(form::steps([
            sign_in,
            format!("In Account & privacy, choose Manage your API key.{password}"),
            "Copy the key and paste it here.".into(),
        ]));
        let open = button::secondary("Open Browser").on_press(Message::ShowKey);
        parts.push(open.into());
        parts.push(self.login("Email", "you@example.com"));
        let field = form::text_field("API key", "API key", self.key.reveal(), |key| {
            Message::Key(key.into())
        });
        parts.push(field.secure().on_submit(Message::Submit).into());
        parts.extend(self.warning());
        parts.extend(self.error.as_deref().map(notice::error));
        parts.push(self.submit());
        parts
    }

    /// A warning that the password and key are sent without encryption, if the
    /// server doesn't use HTTPS.
    fn warning(&self) -> Option<Element<'_, Message>> {
        let is_open = !self.server.address.is_encrypted();
        is_open.then(|| {
            form::words(
                "This server has no encryption. Others on the network can read what you send.",
            )
        })
    }

    fn login(&self, label: &'static str, example: &'static str) -> Element<'_, Message> {
        form::text_field(label, example, &self.login, Message::Login)
            .name(LOGIN)
            .on_submit(Message::Submit)
            .into()
    }

    fn submit(&self) -> Element<'_, Message> {
        let is_busy = self.request.is_some();
        button::primary(if is_busy { "Signing in..." } else { "Sign In" })
            .disabled(is_busy)
            .on_press(Message::Submit)
            .into()
    }

    /// The page while the user signs in with GitHub in the browser.
    #[cfg(test)]
    pub fn waiting() -> Self {
        let address = canard_client::address::Server::parse("iced.zulipchat.com").unwrap();
        let server = Server {
            address,
            name: "Iced".into(),
            icon: None,
            password: Some(Password::Email),
            methods: Vec::new(),
        };
        let (mut state, _) = Self::new(server, None);
        state.page = Page::Browser {
            method: "GitHub".into(),
            pad: [0; 32].into(),
        };
        state
    }

    /// The username and password that were typed.
    #[cfg(test)]
    pub fn typed(&self) -> (&str, &str) {
        (&self.login, self.password.reveal())
    }

    /// Pretend that the system opens `zulip://` addresses with the app.
    #[cfg(test)]
    pub fn take_links(&mut self) {
        self.takes_links = true;
    }
}

async fn with_password(
    server_url: String,
    login: String,
    password: Secret,
) -> Result<session::Account, Error> {
    let known = api::auth::fetch_api_key(&server_url, &login, &password).await?;
    Ok(session::Account {
        server_url,
        email: known.email,
        api_key: known.api_key,
    })
}

/// Check an API key by requesting the profile of its user.
async fn with_key(
    server_url: String,
    email: String,
    api_key: Secret,
) -> Result<session::Account, Error> {
    let client = Client::new(&server_url, &email, api_key.clone());
    let me = api::user::get_me(&client).await?;
    Ok(session::Account {
        server_url,
        // The address in the form that the server has it.
        email: me.delivery_email.unwrap_or(email),
        api_key,
    })
}
