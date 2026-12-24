//! Errors of visits to websites.

use std::time::Duration;

use crate::error::Error;

/// Why a visit failed, and how long the site asks to wait before the next
/// request.
#[derive(Debug, Clone, thiserror::Error)]
#[error("{error}")]
pub struct Failure {
    pub error: Error,
    pub delay: Option<Duration>,
}

impl Failure {
    /// Whether no site responded at all, which can also mean that this computer
    /// is offline.
    pub fn is_unreachable(&self) -> bool {
        match &self.error {
            Error::Http(error) => error.is_connect() || error.is_timeout(),
            Error::Slow => true,
            _ => false,
        }
    }

    /// Whether a later visit may succeed: the connection failed, or the site
    /// had an internal error or got too many requests.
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
            delay: None,
        }
    }
}
