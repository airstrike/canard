//! The names and pictures of emoji.

use serde::Deserialize;

use crate::api::file;
use crate::error;
use crate::zulip;

/// The names of Unicode's emoji: a code, and what it is called. The first
/// name is the usual one.
pub type Names = Vec<(String, Vec<String>)>;

/// The file with the names. The order of its entries means nothing.
#[derive(Debug, Deserialize)]
struct File {
    code_to_names: std::collections::BTreeMap<String, Vec<String>>,
}

/// Download the names that the server has for Unicode's emoji, from the `url`
/// it gave. That can be on another host, which is not told who asks.
pub async fn names(client: &zulip::Client, url: &str) -> error::Result<Names> {
    let bytes = picture(client, url).await?;
    let file: File = serde_json::from_slice(&bytes)?;
    Ok(file.code_to_names.into_iter().collect())
}

/// Download the picture of an emoji. Everyone may see it.
pub async fn picture(client: &zulip::Client, url: &str) -> error::Result<Vec<u8>> {
    file::anonymous(client, url).await
}
