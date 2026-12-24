//! Signing in.

use reqwest::redirect::Policy;
use serde::Deserialize;

use crate::{Secret, error, response, timeout, zulip};

/// The email and API key that authenticate every request of an account.
#[derive(Debug, Clone, Deserialize)]
pub struct Credentials {
    pub email: String,
    pub api_key: Secret,
}

/// Authenticate with a Zulip server using email + password.
///
/// This is the initial authentication step -- no API key is needed yet, so it
/// does not require a [`Client`](crate::Client) instance. It follows no
/// redirects, so that the password only goes to this server.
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
