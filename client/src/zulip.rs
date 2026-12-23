//! The connection to one server, for one person.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::redirect::Policy;

use crate::address::{self, Url};
use crate::{Secret, timeout};

/// Zulip API client. Authenticates via HTTP Basic (email:api_key).
#[derive(Debug, Clone)]
pub struct Client {
    inner: reqwest::Client,
    /// Follows no redirects, so that credentials stay with this server.
    direct: reqwest::Client,
    base_url: String,
    email: String,
    api_key: Secret,
    /// What the server can do, shared by all copies. Zero before it said so.
    feature_level: Arc<AtomicU64>,
}

/// Connections that are not waited for without end.
pub(crate) fn connections(redirects: Policy) -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(redirects)
        .connect_timeout(timeout::CONNECT)
        .build()
        .expect("the system has certificates and a resolver, as every client needs")
}

/// The first feature level where a topic may have no name.
const EMPTY_TOPICS: u64 = 334;

impl Client {
    /// Talk to the server at `base_url` as this person.
    pub fn new(
        base_url: impl Into<String>,
        email: impl Into<String>,
        api_key: impl Into<Secret>,
    ) -> Self {
        Self {
            inner: connections(Policy::default()),
            direct: connections(Policy::none()),
            base_url: base_url.into(),
            email: email.into(),
            api_key: api_key.into(),
            feature_level: Arc::default(),
        }
    }

    /// The address of the server.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The address that the person signs in with.
    pub fn email(&self) -> &str {
        &self.email
    }

    /// The whole address of a link in a message or an answer.
    pub fn resolve(&self, link: &str) -> Option<Url> {
        address::resolve(&self.base_url, link)
    }

    /// Build a GET request with auth for a path of this server, which fails
    /// if the server sends it elsewhere.
    pub(crate) fn get_direct(&self, path: &str) -> reqwest::RequestBuilder {
        self.direct
            .get(format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, self.auth_header())
            .timeout(timeout::DOWNLOAD)
    }

    /// Build a GET request that does not say who asks.
    pub(crate) fn get_anonymous(&self, url: Url) -> reqwest::RequestBuilder {
        self.inner.get(url).timeout(timeout::DOWNLOAD)
    }

    /// Build a GET request that does not say who asks, and fails if the
    /// address leads elsewhere.
    pub(crate) fn get_anonymous_direct(&self, url: Url) -> reqwest::RequestBuilder {
        self.direct.get(url).timeout(timeout::DOWNLOAD)
    }

    /// Remember what the server says it can do.
    pub(crate) fn set_feature_level(&self, level: u64) {
        self.feature_level.store(level, Ordering::Relaxed);
    }

    /// Whether the server knows what came with this feature level.
    pub(crate) fn has(&self, level: u64) -> bool {
        self.feature_level.load(Ordering::Relaxed) >= level
    }

    /// How to write a topic to this server. Older ones, and those not heard
    /// from yet, have words for the topic without a name.
    pub(crate) fn topic<'a>(&self, name: &'a str) -> &'a str {
        if name.is_empty() && !self.has(EMPTY_TOPICS) {
            "(no topic)"
        } else {
            name
        }
    }

    /// Build the HTTP Basic auth header value: `Basic base64(email:api_key)`.
    pub(crate) fn auth_header(&self) -> HeaderValue {
        let credentials = format!("{}:{}", self.email, self.api_key.reveal());
        let encoded = STANDARD.encode(credentials.as_bytes());
        // base64-encoded ASCII is always valid for a header value
        let mut value = HeaderValue::from_str(&format!("Basic {encoded}"))
            .expect("base64 encoded credentials are valid header characters");
        value.set_sensitive(true);
        value
    }

    /// Build a GET request with auth to the given API path.
    pub(crate) fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .get(format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, self.auth_header())
            .timeout(timeout::ORDINARY)
    }

    /// Build a POST request with auth to the given API path.
    pub(crate) fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .post(format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, self.auth_header())
            .timeout(timeout::ORDINARY)
    }

    /// Build a PATCH request with auth to the given API path.
    pub(crate) fn patch(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .patch(format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, self.auth_header())
            .timeout(timeout::ORDINARY)
    }

    /// Build a DELETE request with auth to the given API path.
    pub(crate) fn delete(&self, path: &str) -> reqwest::RequestBuilder {
        self.inner
            .delete(format!("{}{path}", self.base_url))
            .header(AUTHORIZATION, self.auth_header())
            .timeout(timeout::ORDINARY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_header_is_valid_basic_auth() {
        let client = Client::new("https://zulip.example.com", "user@example.com", "abc123");
        let header = client.auth_header();
        let value = header.to_str().unwrap();
        assert!(value.starts_with("Basic "));

        // Decode and verify
        let encoded = value.strip_prefix("Basic ").unwrap();
        let decoded = STANDARD.decode(encoded).unwrap();
        let decoded_str = String::from_utf8(decoded).unwrap();
        assert_eq!(decoded_str, "user@example.com:abc123");
    }

    #[test]
    fn a_topic_without_a_name_is_written_as_the_server_knows_it() {
        let client = Client::new("https://zulip.example.com", "user@example.com", "key");
        let copy = client.clone();
        assert_eq!(copy.topic(""), "(no topic)");
        client.set_feature_level(EMPTY_TOPICS - 1);
        assert_eq!(copy.topic(""), "(no topic)");
        client.set_feature_level(EMPTY_TOPICS);
        assert_eq!(copy.topic(""), "");
        assert_eq!(copy.topic("boats"), "boats");
    }

    #[test]
    fn accessors_return_expected_values() {
        let client = Client::new("https://zulip.example.com", "user@example.com", "key");
        assert_eq!(client.base_url(), "https://zulip.example.com");
        assert_eq!(client.email(), "user@example.com");
    }
}
