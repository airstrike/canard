//! Downloading files.

use crate::error::{self, Error};
use crate::zulip;

/// The largest file that is downloaded, in bytes.
const LARGEST: usize = 32 * 1024 * 1024;

/// Download a file from an address that the server gave. It can be relative to
/// the server or on another host, so the request has no credentials.
pub(crate) async fn anonymous(client: &zulip::Client, url: &str) -> error::Result<Vec<u8>> {
    let url = client
        .resolve(url)
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or(Error::Address)?;
    read(client.get_anonymous(url).send().await?).await
}

/// Read the body of a response, up to [`LARGEST`] bytes.
pub(crate) async fn read(response: reqwest::Response) -> error::Result<Vec<u8>> {
    read_up_to(LARGEST, response).await
}

/// Read the body of a response. Fails if it has more than `most` bytes.
pub(crate) async fn read_up_to(
    most: usize,
    mut response: reqwest::Response,
) -> error::Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(Error::Status(response.status()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > most {
            return Err(Error::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
