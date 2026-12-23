//! Signing in.

use reqwest::redirect::Policy;
use serde::Deserialize;

use crate::{Secret, error, response, timeout, zulip};

/// What a server knows a person by.
#[derive(Debug, Clone, Deserialize)]
pub struct Credentials {
    pub email: String,
    pub api_key: Secret,
}

/// Authenticate with a Zulip server using email + password.
///
/// This is the initial authentication step -- no API key is needed yet,
/// so it does not require a [`Client`](crate::Client) instance. A server that
/// answers from elsewhere is not followed there with the password.
pub async fn fetch_api_key(
    base_url: &str,
    email: &str,
    password: &Secret,
) -> error::Result<Credentials> {
    let request = zulip::connections(Policy::none())
        .post(format!("{base_url}/api/v1/fetch_api_key"))
        .timeout(timeout::ORDINARY)
        .form(&[("username", email), ("password", password.reveal())]);
    response::read(request).await
}
