//! Faults that the server produces on purpose.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures::stream;

use crate::Error;
use crate::conditions::Outcome;
use crate::server::Shared;

/// Apply the [`Conditions`](crate::Conditions) before a request is answered.
pub async fn misbehave(State(shared): State<Shared>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let method = request.method().clone();
    tracing::debug!("{method} {path}");
    shared.note(format!("{method} {path}"));

    let is_poll = path == "/api/v1/events" && method == Method::GET;
    let delay = shared.conditions().borrow().delay;
    if !is_poll && !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
    if shared.conditions().borrow().offline {
        return broken();
    }

    let mut is_picture = false;
    let mut outcome = Outcome::Succeed;
    shared.conditions().send_if_modified(|conditions| {
        let before = conditions.clone();
        let is_message = path.starts_with("/api/v1/messages");
        is_picture = [
            "/external_content/",
            "/user_uploads/thumbnail/",
            "/static/communities/",
        ]
        .iter()
        .any(|folder| path.starts_with(folder));
        outcome = if is_picture {
            conditions.pictures.take()
        } else if path.starts_with("/pages/") {
            conditions.pages.take()
        } else if path == "/communities/" {
            conditions.communities.take()
        } else if path == "/api/v1/user_uploads" {
            conditions.uploads.take()
        } else if path == "/api/v1/messages" && method == Method::POST {
            conditions.sends.take()
        } else if method == Method::GET && (is_message || path.ends_with("/topics")) {
            conditions.loads.take()
        } else if is_message
            || path.starts_with("/api/v1/mark_")
            || path == "/api/v1/settings"
            || path == "/api/v1/users/me/subscriptions/properties"
        {
            conditions.changes.take()
        } else {
            Outcome::Succeed
        };
        *conditions != before
    });
    match outcome {
        Outcome::Succeed => next.run(request).await,
        Outcome::LoseAnswer => {
            next.run(request).await;
            broken()
        }
        // What Camo, Zulip's image proxy, responds when the address no longer
        // leads to an image.
        Outcome::FailOnce | Outcome::Fail if is_picture => {
            Error::bad("Unsupported content-type returned").into_response()
        }
        Outcome::FailOnce | Outcome::Fail => Error::Simulated.into_response(),
    }
}

/// A response that breaks off, as when the connection is lost.
pub fn broken() -> Response {
    let lost = std::io::Error::from(std::io::ErrorKind::ConnectionReset);
    Response::new(Body::from_stream(stream::iter([Err::<Vec<u8>, _>(lost)])))
}
