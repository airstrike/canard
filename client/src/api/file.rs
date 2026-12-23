//! Downloading files.

use crate::error::{self, Error};
use crate::zulip;

/// The largest file that is downloaded.
const LARGEST: usize = 32 * 1024 * 1024;

/// Download a file from an address the server gave, which can be relative to
/// it or lead to another host. Nobody is told who asks.
pub(crate) async fn anonymous(client: &zulip::Client, url: &str) -> error::Result<Vec<u8>> {
    let url = client
        .resolve(url)
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or(Error::Address)?;
    read(client.get_anonymous(url).send().await?).await
}

/// Read a file, up to the size that is allowed.
pub(crate) async fn read(response: reqwest::Response) -> error::Result<Vec<u8>> {
    read_up_to(LARGEST, response).await
}

/// Read a file that has at most this many bytes.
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
