//! What can go wrong with a request, as Zulip reports it.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// A request the server refuses.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The request itself is wrong. Carries the words Zulip would use.
    #[error("{0}")]
    BadRequest(String),
    /// A parameter is absent.
    #[error("Missing '{0}' argument")]
    Missing(&'static str),
    /// The credentials are absent or wrong.
    #[error("Invalid API key")]
    Unauthorized,
    /// The email and password do not match an account.
    #[error("Your username or password is incorrect")]
    WrongPassword,
    /// Signing in with a password is disabled.
    #[error("Password authentication is disabled in this organization")]
    NoPasswords,
    /// The event queue has expired or never existed.
    #[error("Bad event queue ID: {0}")]
    NoQueue(String),
    /// This address doesn't exist.
    #[error("Not found")]
    NotFound,
    /// A fault that was requested through [`Conditions`](crate::Conditions).
    #[error("Internal server error")]
    Simulated,
}

impl Error {
    /// A [`BadRequest`](Error::BadRequest) with these words.
    pub fn bad(words: impl Into<String>) -> Self {
        Self::BadRequest(words.into())
    }

    fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::Missing(_) => "REQUEST_VARIABLE_MISSING",
            Self::Unauthorized => "INVALID_API_KEY",
            Self::WrongPassword => "AUTHENTICATION_FAILED",
            Self::NoPasswords => "PASSWORD_AUTH_DISABLED",
            Self::NoQueue(_) => "BAD_EVENT_QUEUE_ID",
            Self::NotFound => "NOT_FOUND",
            Self::Simulated => "INTERNAL_SERVER_ERROR",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) | Self::Missing(_) | Self::NoQueue(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized | Self::WrongPassword | Self::NoPasswords => {
                StatusCode::UNAUTHORIZED
            }
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Simulated => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let mut body = json!({
            "result": "error",
            "msg": self.to_string(),
            "code": self.code(),
        });
        match &self {
            Self::Missing(name) => body["var_name"] = json!(name),
            Self::NoQueue(id) => body["queue_id"] = json!(id),
            _ => {}
        }
        (self.status(), axum::Json(body)).into_response()
    }
}
