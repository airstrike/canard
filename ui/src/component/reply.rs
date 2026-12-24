//! Replies: the bar above the composer, and the quote above a message.

pub mod draft;
pub mod quote;

pub use draft::{Draft, draft, editing};
pub use quote::{Piece, Quote, quote};
