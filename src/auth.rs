//! The login screen: first choose the server, then sign in to it.

pub mod login;
pub mod server;

use ui::interaction::operation;
use ui::runtime::{Subscription, Task, keyboard};
use ui::{Action, Element, Widget};

use canard_client::Secret;

use crate::session;

/// A message of the login screen.
#[derive(Debug, Clone)]
pub enum Message {
    Server(server::Message),
    Login(login::Message),
    TabPressed {
        shift: bool,
    },
    /// The browser opened the app with this `zulip://` address after the login.
    Returned(Secret),
}

/// Signals emitted to the parent app.
pub enum Instruction {
    /// Authentication succeeded -- here are the credentials.
    Authenticated(session::Account),
    /// User cancelled adding a new account.
    Cancelled,
}

/// The state of the login screen.
pub struct Auth {
    server: Box<server::State>,
    /// The page to sign in to the chosen server. `None` while the server is
    /// being chosen.
    login: Option<Box<login::State>>,
    /// Whether the screen can be cancelled, because there is an organization to
    /// return to.
    can_leave: bool,
}

impl Auth {
    /// Create a login screen that can't be cancelled, for when there is no
    /// account yet.
    pub fn new() -> Self {
        Self {
            server: Box::new(server::State::new()),
            login: None,
            can_leave: false,
        }
    }

    /// Create an auth screen with a cancel button (for adding a second org).
    pub fn with_cancel() -> Self {
        Self {
            can_leave: true,
            ..Self::new()
        }
    }

    /// Move the focus to the first field.
    pub fn focus(&self) -> Task<Message> {
        match &self.login {
            Some(login) => login.focus().map(Message::Login),
            None => server::focus().map(Message::Server),
        }
    }

    /// Listen to the Tab key, which moves the focus between the fields.
    pub fn subscription(&self) -> Subscription<Message> {
        keyboard::listen().filter_map(|event| {
            let keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Tab),
                modifiers,
                ..
            } = event
            else {
                return None;
            };

            Some(Message::TabPressed {
                shift: modifiers.shift(),
            })
        })
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Action<Instruction, Message> {
        match message {
            Message::Server(message) => {
                let action = self.server.update(message);
                let task = action.task.map(Message::Server);
                match action.instruction {
                    Some(server::Instruction::Enter(server)) => {
                        let known = self.server.logo(&server.address).cloned();
                        let (login, logo) = login::State::new(server, known);
                        self.login = Some(Box::new(login));
                        let logo = logo.map(Message::Login);
                        Action::task(Task::batch([task, logo, self.focus()]))
                    }
                    Some(server::Instruction::Leave) if self.can_leave => {
                        Action::instruction(Instruction::Cancelled)
                    }
                    Some(server::Instruction::Leave) | None => Action::task(task),
                }
            }
            Message::Login(message) => {
                let Some(login) = &mut self.login else {
                    return Action::none();
                };
                let action = login.update(message);
                let task = action.task.map(Message::Login);
                match action.instruction {
                    Some(login::Instruction::Authenticated(account)) => {
                        Action::instruction(Instruction::Authenticated(account))
                    }
                    Some(login::Instruction::Leave) => {
                        self.login = None;
                        Action::task(self.focus())
                    }
                    None => Action::task(task),
                }
            }
            Message::TabPressed { shift } => Action::task(if shift {
                operation::focus_previous()
            } else {
                operation::focus_next()
            }),
            Message::Returned(address) => {
                self.update(Message::Login(login::Message::Returned(address)))
            }
        }
    }

    /// Draw the login screen.
    pub fn view(&self) -> Element<'_, Message> {
        match &self.login {
            Some(login) => login.view().map(Message::Login).boxed(),
            None => self
                .server
                .view(self.can_leave)
                .map(Message::Server)
                .boxed(),
        }
    }

    /// The screen while the user signs in with GitHub in the browser.
    #[cfg(test)]
    pub fn waiting() -> Self {
        let mut auth = Self::new();
        auth.login = Some(Box::new(login::State::waiting()));
        auth
    }

    /// A login screen that loads the public communities from a fake server.
    #[cfg(test)]
    pub fn beside(server: &fake::Server) -> Self {
        let mut auth = Self::with_cancel();
        auth.server.page = format!("{}/communities/", server.url());
        auth
    }
}

/// Open a page in the browser. Returns whether that worked. The address can
/// contain a secret, so it is not logged.
fn browse(page: &str) -> bool {
    // Tests don't open a real browser.
    if cfg!(test) {
        return true;
    }
    open::that_detached(page)
        .inspect_err(|err| tracing::warn!("Failed to open the browser: {:?}", err.kind()))
        .is_ok()
}

#[cfg(test)]
mod tests;
