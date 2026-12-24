//! Errors from talking to a server or a website.

use std::sync::Arc;

/// Crate-local result alias.
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Errors returned by the Zulip client. They are `Clone` because the app keeps
/// them in its messages.
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("HTTP error: {0}")]
    Http(#[source] Arc<reqwest::Error>),

    /// The response to a download has an error status.
    #[error("the server answered {0}")]
    Status(reqwest::StatusCode),

    /// The server responded with an error, and says why.
    #[error("API error: {msg}")]
    Api { msg: String, code: Option<String> },

    #[error("JSON error: {0}")]
    Json(#[source] Arc<serde_json::Error>),

    /// The response is a success, but lacks a field that is needed.
    #[error("the answer has no {0}")]
    Missing(&'static str),

    /// The address can't be resolved to an HTTP or HTTPS address.
    #[error("there is no address for the file")]
    Address,

    /// A file is larger than the limit for downloads.
    #[error("the file is too large")]
    TooLarge,

    /// The address leads to this computer or the local network, or isn't an
    /// HTTP or HTTPS address.
    #[error("the address is not public")]
    Private,

    /// A website took too long to respond to a visit for a preview.
    #[error("it took too long")]
    Slow,

    /// The server doesn't support this setting.
    #[error("the server has no {0}")]
    Unsupported(&'static str),

    #[error("event queue expired, must re-register")]
    QueueExpired,
}

impl Error {
    /// Whether the connection failed, so that the server never received the
    /// request.
    pub fn is_unreachable(&self) -> bool {
        matches!(self, Self::Http(error) if error.is_connect())
    }

    /// What went wrong, in words to show to the user.
    pub fn reason(&self) -> String {
        match self {
            Self::Http(error) if error.is_timeout() => "it took too long".into(),
            Self::Http(error) if error.is_connect() => "there was no connection".into(),
            Self::Http(_) => "the connection broke".into(),
            _ => self.to_string(),
        }
    }
}

impl From<reqwest::Error> for Error {
    /// Leaves out the address, which can reveal what someone reads and who they
    /// write to.
    fn from(err: reqwest::Error) -> Self {
        Self::Http(Arc::new(err.without_url()))
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(Arc::new(err))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn from_reqwest_error_keeps_its_source() {
        // Build a reqwest error by trying to parse an invalid URL
        let err = reqwest::Client::new().get("://bad").build().unwrap_err();
        let client_err = Error::from(err);
        assert!(matches!(client_err, Error::Http(_)));
        assert!(client_err.source().is_some());
    }

    #[test]
    fn from_serde_error_keeps_its_source() {
        let err = serde_json::from_str::<serde_json::Value>("not json").unwrap_err();
        let client_err = Error::from(err);
        assert!(matches!(client_err, Error::Json(_)));
        assert!(client_err.source().is_some());
    }

    #[tokio::test]
    async fn an_error_leaves_out_the_address() {
        let address = "http://127.0.0.1:1/api/v1/messages?narrow=secret";
        let error = Error::from(reqwest::get(address).await.unwrap_err());
        assert!(!format!("{error} {error:?}").contains("secret"));
        assert_eq!(error.reason(), "there was no connection");
        let refused = Error::Status(reqwest::StatusCode::BAD_REQUEST);
        assert_eq!(refused.reason(), "the server answered 400 Bad Request");
    }

    #[test]
    fn from_reqwest_error_stores_string() {
        // Build a reqwest error by trying to parse an invalid URL
        let err = reqwest::Client::new().get("://bad").build().unwrap_err();
        let client_err = Error::from(err);
        assert!(matches!(client_err, Error::Http(_)));
    }

    #[test]
    fn from_serde_error_stores_string() {
        let err = serde_json::from_str::<serde_json::Value>("not json").unwrap_err();
        let client_err = Error::from(err);
        assert!(matches!(client_err, Error::Json(_)));
    }

    #[test]
    fn error_is_clone() {
        let err = Error::Api {
            msg: "test".into(),
            code: None,
        };
        let _cloned = err.clone();
    }
}
