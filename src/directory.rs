//! The folders for the app's files: a `canard` folder in the standard places of
//! the platform, such as `~/Library/Application Support/canard/...` on macOS.
//! "Canard Dev" uses `canard-dev` instead.
//!
//! Falls back to relative `./data` / `./config` / `./cache` when
//! `BaseDirs::new()` returns `None`.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[cfg(not(test))]
use crate::edition;

#[cfg(not(test))]
static BASE: LazyLock<Option<directories::BaseDirs>> = LazyLock::new(directories::BaseDirs::new);

/// Tests use a temporary folder, so that they don't read or change the real
/// data of whoever runs them.
#[cfg(test)]
fn under(_: impl FnOnce(&directories::BaseDirs) -> &Path, fallback: &'static str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("canard-tests-{}", std::process::id()))
        .join(fallback)
}

#[cfg(not(test))]
fn under(pick: impl FnOnce(&directories::BaseDirs) -> &Path, fallback: &'static str) -> PathBuf {
    match BASE.as_ref() {
        Some(b) => pick(b).join(edition::FOLDER),
        None if edition::IS_DEV => Path::new(edition::FOLDER).join(fallback),
        None => PathBuf::from(fallback),
    }
}

static DATA: LazyLock<PathBuf> = LazyLock::new(|| under(directories::BaseDirs::data_dir, "./data"));
static CONFIG: LazyLock<PathBuf> =
    LazyLock::new(|| under(directories::BaseDirs::config_dir, "./config"));
static CACHE: LazyLock<PathBuf> =
    LazyLock::new(|| under(directories::BaseDirs::cache_dir, "./cache"));

#[cfg(not(test))]
static DOWNLOADS: LazyLock<PathBuf> = LazyLock::new(|| {
    let folders = directories::UserDirs::new();
    let downloads = folders.and_then(|it| it.download_dir().map(Path::to_path_buf));
    downloads.unwrap_or_else(|| PathBuf::from("./downloads"))
});
#[cfg(test)]
static DOWNLOADS: LazyLock<PathBuf> =
    LazyLock::new(|| under(directories::BaseDirs::home_dir, "./downloads"));

/// The folder for accounts.
pub fn data() -> &'static Path {
    &DATA
}

/// The folder for settings.
pub fn config() -> &'static Path {
    &CONFIG
}

/// The user's Downloads folder, for files that they save.
pub fn downloads() -> &'static Path {
    &DOWNLOADS
}

/// The folder for data that can be loaded again.
pub fn cache() -> &'static Path {
    &CACHE
}
