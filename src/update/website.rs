//! Where people get new versions for whom the app can't replace itself.

use std::io;
use std::time::Duration;

use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use reqwest::{Client, Response};
use semver::Version;

use super::installation::Error;
use super::releases::RELEASES;

/// The page to download the app from.
const DOWNLOADS: &str = "https://canard.airstrike.fyi";

/// Knows which version is the newest, and where to get it. The requests say
/// nothing about whose they are.
#[derive(Clone)]
pub struct Website {
    client: Client,
    releases: String,
    current: Version,
    /// Whether this is an app that was built to be used.
    pub(super) is_released: bool,
    /// Shows a page in the browser.
    pub(super) shows: fn(&str) -> io::Result<()>,
}

impl Website {
    /// The one for the running app.
    pub fn new() -> Result<Self, Error> {
        Self::at(RELEASES, env!("CARGO_PKG_VERSION"))
    }

    /// Ask at `releases` for something newer than the `current` version.
    pub(super) fn at(releases: &str, current: &str) -> Result<Self, Error> {
        let client = Client::builder()
            .user_agent("Canard")
            .https_only(releases.starts_with("https:"))
            .redirect(Policy::none())
            .timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self {
            client,
            releases: releases.to_owned(),
            current: Version::parse(current).map_err(|_| Error::Unexpected)?,
            is_released: cfg!(not(debug_assertions)),
            shows: |address| open::that(address),
        })
    }

    /// Ask whether there is a newer version. The address of the latest release
    /// leads to the page about it, which has the version in its own address.
    /// GitHub's API says more, but only so many times an hour.
    pub async fn look(self) -> Result<Option<Version>, Error> {
        let address = format!("{}/latest", self.releases);
        let answer = self.client.head(address).send().await;
        let answer = answer.and_then(Response::error_for_status)?;
        let page = answer.headers().get(LOCATION);
        let page = page.and_then(|it| it.to_str().ok());
        let page = page.ok_or(Error::Unexpected)?;
        let tag = page
            .strip_prefix(self.releases.as_str())
            .ok_or(Error::Unexpected)?;
        let version = tag.strip_prefix("/tag/v");
        let version = version.and_then(|it| Version::parse(it).ok());
        Ok(version.filter(|it| it.pre.is_empty() && *it > self.current))
    }

    /// Show the page to download the app from.
    pub fn open(&self) {
        if let Err(error) = (self.shows)(DOWNLOADS) {
            tracing::warn!("Failed to open {DOWNLOADS}: {error}");
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Releases, the latest of which has this `tag`. An empty one stands for
    /// none at all, and nothing for a server that fails.
    pub async fn serve(tag: Option<&'static str>) -> Website {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let releases = format!("http://{}/releases", listener.local_addr().unwrap());
        let page = match tag {
            Some("") => Some(releases.clone()),
            Some(tag) => Some(format!("{releases}/tag/{tag}")),
            None => None,
        };
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut asked = [0; 1024];
                let length = stream.read(&mut asked).await.unwrap();
                let asked = String::from_utf8_lossy(&asked[..length]).to_lowercase();
                assert!(asked.starts_with("head /releases/latest "), "{asked}");
                assert!(asked.contains("user-agent: canard\r\n"), "{asked}");
                let answer = match &page {
                    Some(page) => format!("302 Found\r\nLocation: {page}"),
                    None => "503 Service Unavailable".to_owned(),
                };
                let answer =
                    format!("HTTP/1.1 {answer}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        Website::at(&releases, "1.9.0").unwrap()
    }

    async fn found(tag: &'static str) -> Option<String> {
        let found = serve(Some(tag)).await.look().await.unwrap();
        found.map(|it| it.to_string())
    }

    #[tokio::test]
    async fn only_a_proper_newer_release_is_found() {
        assert_eq!(found("v1.10.0").await.as_deref(), Some("1.10.0"));
        for tag in ["v1.9.0", "v1.8.9", "v2.0.0-beta.1", "nightly", "v2", ""] {
            assert_eq!(found(tag).await, None, "{tag}");
        }
    }

    #[tokio::test]
    async fn a_server_that_fails_is_an_error() {
        assert!(serve(None).await.look().await.is_err());
    }
}
