//! The names and pictures of emoji.

use serde::Deserialize;

use crate::api::file;
use crate::error;
use crate::zulip;

/// The names of the Unicode emoji, as pairs of a code and its names. The first
/// name is the usual one.
pub type Names = Vec<(String, Vec<String>)>;

/// The JSON file with the names. The order of its entries has no meaning.
#[derive(Debug, Deserialize)]
struct File {
    code_to_names: std::collections::BTreeMap<String, Vec<String>>,
}

/// Download the names of the Unicode emoji from the `url` that the server gave.
/// That can be on another host, so the request has no credentials.
pub async fn names(client: &zulip::Client, url: &str) -> error::Result<Names> {
    let bytes = picture(client, url).await?;
    let file: File = serde_json::from_slice(&bytes)?;
    Ok(file.code_to_names.into_iter().collect())
}

/// Download the image of an emoji. These are public, so the request has no
/// credentials.
pub async fn picture(client: &zulip::Client, url: &str) -> error::Result<Vec<u8>> {
    file::anonymous(client, url).await
}
