//! The login screen: first choose the server, then sign in to it.

pub mod entrance;
pub mod server;

use ui::interaction::operation;
use ui::runtime::{Subscription, Task, keyboard};
use ui::{Action, Element, Widget};

use canard_client::Secret;

use crate::session;

/// The state of the login screen.
pub struct Auth {
    server: Box<server::State>,
    /// The page to sign in to the chosen server. `None` while the server is
    /// being chosen.
    entrance: Option<Box<entrance::State>>,
    /// Whether the screen can be cancelled, because there is an organization to
    /// return to.
    can_leave: bool,
}

/// Signals emitted to the parent app.
pub enum Instruction {
    /// Authentication succeeded -- here are the credentials.
    Authenticated(session::Account),
    /// User cancelled adding a new account.
    Cancelled,
}

/// A message of the login screen.
#[derive(Debug, Clone)]
pub enum Message {
    Server(server::Message),
    Entrance(entrance::Message),
    TabPressed {
        shift: bool,
    },
    /// The browser opened the app with this `zulip://` address after the login.
    Returned(Secret),
}

impl Auth {
    /// Create a login screen that can't be cancelled, for when there is no
    /// account yet.
    pub fn new() -> Self {
        Self {
            server: Box::new(server::State::new()),
            entrance: None,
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
        match &self.entrance {
            Some(entrance) => entrance.focus().map(Message::Entrance),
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
                        let (entrance, picture) = entrance::State::new(server, known);
                        self.entrance = Some(Box::new(entrance));
                        let picture = picture.map(Message::Entrance);
                        Action::task(Task::batch([task, picture, self.focus()]))
                    }
                    Some(server::Instruction::Leave) if self.can_leave => {
                        Action::instruction(Instruction::Cancelled)
                    }
                    Some(server::Instruction::Leave) | None => Action::task(task),
                }
            }
            Message::Entrance(message) => {
                let Some(entrance) = &mut self.entrance else {
                    return Action::none();
                };
                let action = entrance.update(message);
                let task = action.task.map(Message::Entrance);
                match action.instruction {
                    Some(entrance::Instruction::Authenticated(account)) => {
                        Action::instruction(Instruction::Authenticated(account))
                    }
                    Some(entrance::Instruction::Leave) => {
                        self.entrance = None;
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
                self.update(Message::Entrance(entrance::Message::Returned(address)))
            }
        }
    }

    /// Draw the login screen.
    pub fn view(&self) -> Element<'_, Message> {
        match &self.entrance {
            Some(entrance) => entrance.view().map(Message::Entrance).boxed(),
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
        auth.entrance = Some(Box::new(entrance::State::waiting()));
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
    open::that(page)
        .inspect_err(|err| tracing::warn!("Failed to open the browser: {:?}", err.kind()))
        .is_ok()
}

#[cfg(test)]
mod tests;
