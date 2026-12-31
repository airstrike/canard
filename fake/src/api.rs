//! The parts of Zulip's API that Canard uses or will use soon.

mod account;
mod caller;
mod channel;
mod event;
mod fault;
mod linkifier;
mod message;
mod page;
mod request;
mod router;
mod upload;
mod user;

pub use router::router;
