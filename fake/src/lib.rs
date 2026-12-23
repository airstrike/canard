//! A Zulip server that exists only in memory, for developing and testing
//! Canard without touching a real organization.
//!
//! [`Server::start`] serves one invented [`Community`] on a loopback port.
//! Tests start their own on a random port; the `fake` binary runs both.

mod api;
mod conditions;
mod control;
mod error;
mod fields;
mod organization;
mod picture;
mod reply;
mod seed;
mod server;

pub use conditions::Conditions;
pub use error::Error;
pub use seed::Community;
pub use server::Server;
