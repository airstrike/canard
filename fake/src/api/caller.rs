//! The account that sends a request.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;

use crate::Error;
use crate::server::Shared;

/// The person whose email and API key the request has.
#[derive(Debug, Clone, Copy)]
pub struct Caller(pub i64);

impl FromRequestParts<Shared> for Caller {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, shared: &Shared) -> Result<Self, Error> {
        let encoded = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Basic "))
            .ok_or(Error::Unauthorized)?;
        let decoded = decode(encoded).ok_or(Error::Unauthorized)?;
        let (email, key) = decoded.split_once(':').ok_or(Error::Unauthorized)?;
        shared
            .read(|organization| {
                organization
                    .people
                    .iter()
                    .find(|person| {
                        person.email == email && person.api_key() == key && person.is_active()
                    })
                    .map(|person| Self(person.id))
            })
            .ok_or(Error::Unauthorized)
    }
}

/// Decode base64 text.
fn decode(encoded: &str) -> Option<String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    String::from_utf8(bytes).ok()
}
