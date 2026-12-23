//! Why a visit came to nothing.

use std::time::Duration;

use crate::error::Error;

/// What went wrong, and how long the site wants to be left alone.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{error}")]
pub struct Failure {
    pub error: Error,
    pub rest: Option<Duration>,
}

impl Failure {
    /// Whether no site was heard from at all, which can be for lack of a
    /// network here.
    pub fn is_unheard(&self) -> bool {
        match &self.error {
            Error::Http(error) => error.is_connect() || error.is_timeout(),
            Error::Slow => true,
            _ => false,
        }
    }

    /// Whether it can go better soon: the site has trouble, or it was not
    /// reached.
    pub fn is_passing(&self) -> bool {
        match &self.error {
            Error::Http(_) | Error::Slow => true,
            Error::Status(status) => status.is_server_error() || status.as_u16() == 429,
            _ => false,
        }
    }
}

impl<E: Into<Error>> From<E> for Failure {
    fn from(error: E) -> Self {
        Self {
            error: error.into(),
            rest: None,
        }
    }
}
