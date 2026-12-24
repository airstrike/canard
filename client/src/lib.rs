//! A client for Zulip servers: API requests and the event queue. It also
//! fetches link previews from websites.

pub mod address;
pub mod api;
pub mod error;
pub mod event_queue;
pub mod link;
pub mod otp;
pub mod presence;
pub mod preview;
mod response;
mod secret;
pub mod site;
mod timeout;
pub mod upload;
mod wording;
pub mod zulip;

pub use error::Error;
pub use secret::Secret;
pub use zulip::Client;
