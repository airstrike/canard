//! What can go wrong while talking to a server.

use std::sync::Arc;

/// Crate-local result alias.
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Errors returned by the Zulip client. They can be cloned, since messages of
/// an app hold them.
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("HTTP error: {0}")]
    Http(#[source] Arc<reqwest::Error>),

    /// A server refused to hand over a file.
    #[error("the server answered {0}")]
    Status(reqwest::StatusCode),

    /// The server says why it did not do what it was asked.
    #[error("API error: {msg}")]
    Api { msg: String, code: Option<String> },

    #[error("JSON error: {0}")]
    Json(#[source] Arc<serde_json::Error>),

    /// An answer that is a success, but without what was asked for.
    #[error("the answer has no {0}")]
    Missing(&'static str),

    /// The address of a file is none that anything can be downloaded from.
    #[error("there is no address for the file")]
    Address,

    /// A file is larger than anything the app would show.
    #[error("the file is too large")]
    TooLarge,

    /// An address that leads to this computer or its network, or that is none
    /// of the web.
    #[error("the address is not public")]
    Private,

    /// A site took longer than anyone waits for a preview.
    #[error("it took too long")]
    Slow,

    /// The server has no such setting.
    #[error("the server has no {0}")]
    Unsupported(&'static str),

    #[error("event queue expired, must re-register")]
    QueueExpired,
}

impl Error {
    /// Whether no connection came about, so that the server did not hear what
    /// it was asked.
    pub fn is_unheard(&self) -> bool {
        matches!(self, Self::Http(error) if error.is_connect())
    }

    /// What went wrong, in plain words.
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
    /// The address is left out: it can say what someone reads, and with whom.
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
