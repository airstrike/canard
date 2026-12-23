//! What a message replies to.

pub mod draft;
pub mod quote;

pub use draft::{Draft, draft, editing};
pub use quote::{Piece, Quote, quote};
