//! Requests to the Zulip API, one module per subject.

pub mod auth;
pub mod community;
pub mod emoji;
pub(crate) mod file;
pub mod flag;
pub mod message;
pub mod reaction;
pub mod search;
pub mod server;
pub mod setting;
pub mod stream;
pub mod typing;
pub mod upload;
pub mod user;
