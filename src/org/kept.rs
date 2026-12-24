//! Files with data of an account that the server doesn't have. It can't be
//! loaded again, so it is not in the cache folder.

use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::session::Account;
use crate::{cache, directory, storage};

/// The folder for notification settings.
pub const HEARING: &str = "notifications";
/// The folder for messages that were unread when the account was added.
pub const UNREAD: &str = "unread";
/// The folder for channel layouts.
pub const CHANNELS: &str = "channels";
/// The folder for drafts and unsent messages from before a restart.
pub const UNSENT: &str = "unsent";

/// Load a file of an account. `None` if it is missing or damaged.
pub fn load<T: DeserializeOwned>(folder: &str, account: &Account) -> Option<T> {
    let text = std::fs::read_to_string(path(folder, account)).ok()?;
    let read = serde_json::from_str(&text).inspect_err(|error| {
        // The error message could contain values from the file, so only the
        // position is logged.
        let (line, column) = (error.line(), error.column());
        tracing::warn!("A file in {folder} can not be read: {line}:{column}");
    });
    read.ok()
}

/// Save a file of an account. This blocks, because the file is small.
pub fn save(folder: &str, account: &Account, kept: &impl Serialize) {
    let written = serde_json::to_vec_pretty(kept)
        .map_err(Into::into)
        .and_then(|bytes| storage::write_private(&path(folder, account), &bytes));
    if let Err(error) = written {
        tracing::warn!("A file in {folder} was not saved: {}", error.kind());
    }
}

/// Save a file with data that would otherwise be lost, and wait until it is on
/// disk.
pub fn secure(folder: &str, account: &Account, kept: &impl Serialize) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(kept)?;
    storage::write_precious(&path(folder, account), &bytes)
}

/// Delete all files of an account that signed out.
pub fn forget(account: &Account) {
    for folder in [HEARING, UNREAD, CHANNELS, UNSENT] {
        remove(folder, account);
    }
}

/// Delete a file of an account, if it exists.
pub fn remove(folder: &str, account: &Account) {
    match std::fs::remove_file(path(folder, account)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!("A file in {folder} is left: {}", error.kind());
        }
        _ => {}
    }
}

/// Tests run in parallel, so each thread uses its own files.
fn path(folder: &str, account: &Account) -> PathBuf {
    let folder = directory::config().join(folder);
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join(cache::name_for(account))
}
