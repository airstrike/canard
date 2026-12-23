//! Whether a download is Canard, made by the same people as the one that runs.
//!
//! The list of releases names a hash of each download, but whoever can change
//! the one can change the other. What nobody else has is the certificate that
//! the app is signed with, so its signature is what counts.

use std::path::Path;

#[cfg(target_os = "macos")]
use velopack::bundle::BundleZip;

/// Why a download is not to be used.
#[derive(Debug, thiserror::Error)]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "each system has its own signatures")
)]
pub enum Error {
    #[error("it has a file with the name {0:?}")]
    Name(String),
    #[error("it holds version {found}, and not {expected}")]
    Version { found: String, expected: String },
    #[error("the signature of the running app can't be read: {0}")]
    Unsigned(String),
    #[error("it is not signed like the running app: {0}")]
    Signature(String),
    #[cfg(not(target_os = "macos"))]
    #[error("nothing can check signatures on this system")]
    Unsupported,
    #[error(transparent)]
    Package(#[from] velopack::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Check the package of a `version` before it replaces the running `app`.
/// It is unpacked into `folder` for that, which is not there before or after.
#[cfg(target_os = "macos")]
pub fn check(package: &Path, version: &str, app: &Path, folder: &Path) -> Result<(), Error> {
    use std::fs;

    use velopack::bundle;

    let bundle = bundle::load_bundle_from_file(package)?;
    check_names(&bundle)?;
    let unpacked = folder.join("Canard.app");
    fs::create_dir_all(&unpacked)?;
    // The same that puts it in place later unpacks it here.
    let result = bundle
        .extract_lib_contents_to_path(&unpacked, |_| {})
        .map_err(Error::from)
        .and_then(|()| signature::check(&unpacked, app))
        .and_then(|()| check_version(&unpacked, version));
    fs::remove_dir_all(folder)?;
    result
}

/// Nothing is used that can't be checked. Windows and Linux have no signed
/// packages yet.
#[cfg(not(target_os = "macos"))]
pub fn check(_: &Path, _: &str, _: &Path, _: &Path) -> Result<(), Error> {
    Err(Error::Unsupported)
}

/// Velopack writes every file to where its name says, even out of the folder.
#[cfg(target_os = "macos")]
fn check_names(bundle: &BundleZip<'_>) -> Result<(), Error> {
    let names = bundle.get_file_names()?;
    match names.into_iter().find(|name| !stays_inside(name)) {
        Some(name) => Err(Error::Name(name)),
        None => Ok(()),
    }
}

#[cfg(any(target_os = "macos", test))]
fn stays_inside(name: &str) -> bool {
    /// The one link that Velopack makes. Another could lead anywhere.
    const LINK: &str = "Contents/MacOS/sq.version.__symlink";

    // The name of a folder ends with a slash.
    let path = name.strip_suffix('/').unwrap_or(name);
    let mut parts = path.split(['/', '\\']);
    let is_link = path.ends_with("__symlink");
    parts.all(|part| !["", ".", ".."].contains(&part)) && (!is_link || path.ends_with(LINK))
}

/// An old release is signed as well, and must not pass for a new one.
#[cfg(target_os = "macos")]
fn check_version(unpacked: &Path, expected: &str) -> Result<(), Error> {
    use velopack::bundle;

    // The signature covers this file, unlike what is beside the app.
    let text = std::fs::read_to_string(unpacked.join("Contents/Resources/sq.version"))?;
    let found = bundle::read_manifest_from_string(&text)?;
    let found = found.version.to_string();
    if found == expected {
        return Ok(());
    }
    Err(Error::Version {
        found,
        expected: expected.to_owned(),
    })
}

#[cfg(target_os = "macos")]
mod signature {
    use std::path::Path;
    use std::process::{Command, Output};

    use super::Error;

    /// Check that `unpacked` is whole, and that it meets what macOS calls the
    /// designated requirement of `app`: the same identifier, signed with a
    /// Developer ID of the same team.
    pub fn check(unpacked: &Path, app: &Path) -> Result<(), Error> {
        let output = codesign(&["--display", "--requirements", "-"], app)?;
        let requirement = String::from_utf8_lossy(&output.stdout);
        let requirement = requirement
            .lines()
            .find_map(|line| line.strip_prefix("designated => "))
            // What nobody signed is only equal to itself.
            .filter(|it| output.status.success() && it.contains("certificate leaf"))
            .ok_or_else(|| Error::Unsigned(words(&output)))?;
        let requirement = format!("-R={requirement}");
        let options = ["--verify", "--deep", "--strict", &requirement];
        let output = codesign(&options, unpacked)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(Error::Signature(words(&output)))
        }
    }

    /// It is part of macOS.
    fn codesign(options: &[&str], app: &Path) -> std::io::Result<Output> {
        let mut command = Command::new("/usr/bin/codesign");
        command.args(options).arg(app).output()
    }

    fn words(output: &Output) -> String {
        String::from_utf8_lossy(&output.stderr).trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stay_in_the_app() {
        for name in [
            "Canard.nuspec",
            "lib/app/Contents/",
            "lib/app/Contents/MacOS/canard",
            "lib/app/Contents/Resources/licenses/Rust crates.txt",
            "lib/app/Contents/MacOS/sq.version.__symlink",
        ] {
            assert!(stays_inside(name), "{name}");
        }
        for name in [
            "",
            "/etc/hosts",
            "../canard",
            "lib/app/../../canard",
            "lib/app/..\\canard",
            // Velopack takes the start away, and an absolute path is left.
            "lib/app//etc/hosts",
            "lib/app/./canard",
            "lib/app/Contents/MacOS/other.__symlink",
            "lib/app/Contents__symlink",
        ] {
            assert!(!stays_inside(name), "{name}");
        }
    }
}
