//! The settings page about the signed-in user and the server.

use canard_model::user::User;
use ui::component::{button, settings};

use super::{Row, row};
use crate::org;

/// The messages of the page.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show the whole email address, or mask it again.
    ShowEmail(bool),
    OpenInBrowser,
    SignOut,
}

/// What the parent has to do.
pub enum Instruction {
    /// Show the server in the browser.
    OpenInBrowser,
    /// Ask whether to sign out.
    AskSignOut,
}

/// The state of the page.
#[derive(Default)]
pub struct State {
    shows_email: bool,
}

impl State {
    /// React to a message.
    pub fn update(&mut self, message: Message) -> Option<Instruction> {
        match message {
            Message::ShowEmail(shows) => {
                self.shows_email = shows;
                None
            }
            Message::OpenInBrowser => Some(Instruction::OpenInBrowser),
            Message::SignOut => Some(Instruction::AskSignOut),
        }
    }
}

/// The rows of the page.
pub(super) fn rows<'a>(state: &State, org: &'a org::Org, user: &'a User) -> Vec<Row<'a, Message>> {
    let server = org.account.server_url.as_str();
    let email = if user.email.is_empty() {
        &org.account.email
    } else {
        &user.email
    };
    let (shown, action) = if state.shows_email {
        (email.clone(), "Hide")
    } else {
        (masked(email), "Reveal")
    };
    vec![
        row(
            format!("name {}", user.full_name),
            settings::setting("Name").description(&user.full_name),
        ),
        row(
            format!("organization {}", org.info.name),
            settings::setting("Organization").description(&org.info.name),
        ),
        row(
            format!("server address open in browser {server}"),
            settings::setting("Server")
                .description(server)
                .control(button::small("Open in Browser").on_press(Message::OpenInBrowser)),
        ),
        row(
            "email address",
            settings::setting("Email")
                .description(shown)
                .control(button::small(action).on_press(Message::ShowEmail(!state.shows_email))),
        ),
        row(
            "sign out log out leave",
            settings::setting("Sign Out")
                .description(format!("Signs you out of {}.", org.name()))
                .control(button::small_danger("Sign Out").on_press(Message::SignOut)),
        ),
    ]
}

/// An email address with the part before the @ hidden.
fn masked(email: &str) -> String {
    let dots = "\u{2022}".repeat(8);
    match email.split_once('@') {
        Some((_, host)) => format!("{dots}@{host}"),
        None => dots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_masked_email_keeps_only_its_host() {
        let dots = "\u{2022}".repeat(8);
        assert_eq!(
            masked("ada@harbor.example"),
            format!("{dots}@harbor.example")
        );
        assert_eq!(masked("ada"), dots);
    }
}
