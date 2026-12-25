//! Files with data of an account that the server doesn't have. It can't be
//! loaded again, so it is not in the cache folder.

use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::session::Account;
use crate::{cache, directory, storage};

/// Declare the folders and their names on disk. The list of all folders comes
/// from the same lines, so [`forget`] can't miss one.
macro_rules! folders {
    ($($(#[$doc:meta])* $folder:ident => $name:literal,)*) => {
        /// A folder with one file for each account.
        #[derive(Debug, Clone, Copy)]
        pub enum Folder {
            $($(#[$doc])* $folder,)*
        }

        impl Folder {
            const ALL: &[Self] = &[$(Self::$folder),*];

            /// The name on disk.
            fn name(self) -> &'static str {
                match self {
                    $(Self::$folder => $name,)*
                }
            }
        }
    };
}

folders! {
    /// Notification settings.
    Alerts => "notifications",
    /// Messages that were unread when the account was added.
    Unread => "unread",
    /// Channel layouts.
    Channels => "channels",
    /// Drafts and unsent messages from before a restart.
    Unsent => "unsent",
}

/// Load a file of an account. `None` if it is missing or damaged.
pub fn load<T: DeserializeOwned>(folder: Folder, account: &Account) -> Option<T> {
    let text = std::fs::read_to_string(path(folder, account)).ok()?;
    let read = serde_json::from_str(&text).inspect_err(|error| {
        // The error message could contain values from the file, so only the
        // position is logged.
        let (line, column) = (error.line(), error.column());
        tracing::warn!(
            "A file in {} can not be read: {line}:{column}",
            folder.name()
        );
    });
    read.ok()
}

/// Save a file of an account. This blocks, because the file is small.
pub fn save(folder: Folder, account: &Account, kept: &impl Serialize) {
    let written = serde_json::to_vec_pretty(kept)
        .map_err(Into::into)
        .and_then(|bytes| storage::write_private(&path(folder, account), &bytes));
    if let Err(error) = written {
        tracing::warn!(
            "A file in {} was not saved: {}",
            folder.name(),
            error.kind()
        );
    }
}

/// Save a file with data that would otherwise be lost, and wait until it is on
/// disk.
pub fn persist(folder: Folder, account: &Account, kept: &impl Serialize) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(kept)?;
    storage::persist(&path(folder, account), &bytes)
}

/// Delete all files of an account that signed out.
pub fn forget(account: &Account) {
    for &folder in Folder::ALL {
        remove(folder, account);
    }
}

/// Delete a file of an account, if it exists.
pub fn remove(folder: Folder, account: &Account) {
    match std::fs::remove_file(path(folder, account)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!("A file in {} is left: {}", folder.name(), error.kind());
        }
        _ => {}
    }
}

/// Tests run in parallel, so each thread uses its own files.
fn path(folder: Folder, account: &Account) -> PathBuf {
    let folder = directory::config().join(folder.name());
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join(cache::name_for(account))
}
