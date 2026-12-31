//! Whether this is Canard or "Canard Dev", the app to try changes in before a
//! release. Both can be installed and run at the same time.
//!
//! `scripts/install-dev-macos.sh` builds "Canard Dev" with `CANARD_DEV` set to
//! the commit. Every other build is Canard, `cargo run` included.

/// The commit that "Canard Dev" was built from. Canard has none.
const COMMIT: Option<&str> = option_env!("CANARD_DEV");

/// Whether this is "Canard Dev".
pub const IS_DEV: bool = COMMIT.is_some();

/// The name of the app.
pub const NAME: &str = if IS_DEV { "Canard Dev" } else { "Canard" };

/// The name of the folders for data, settings and cache. "Canard Dev" has its
/// own, so it never touches the data of the released app.
pub const FOLDER: &str = if IS_DEV { "canard-dev" } else { "canard" };

/// The id of the app for Windows and Linux. macOS uses the same one, from
/// `assets/macos/Info.plist` and `scripts/build-macos.sh`.
#[cfg(not(target_os = "macos"))]
pub const ID: &str = if IS_DEV {
    "fyi.airstrike.canard.dev"
} else {
    "fyi.airstrike.canard"
};

/// The version to show, such as "0.1.1" or "0.1.1 (dev 011e643)".
pub fn version() -> String {
    describe(env!("CARGO_PKG_VERSION"), COMMIT)
}

fn describe(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(commit) => format!("{version} (dev {commit})"),
        None => version.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_dev_build_shows_its_commit() {
        assert_eq!(describe("0.1.1", None), "0.1.1");
        assert_eq!(
            describe("0.1.1", Some("011e643, uncommitted changes")),
            "0.1.1 (dev 011e643, uncommitted changes)"
        );
    }

    // Holds for both apps: `CANARD_DEV=abc cargo test edition` tests the other.
    #[test]
    fn a_dev_build_shares_no_folder_and_is_quiet_at_first() {
        assert_eq!(FOLDER == "canard", !IS_DEV);
        assert_eq!(NAME == "Canard", !IS_DEV);
        let settings = crate::notification::setting::Settings::default();
        assert_eq!(settings.is_on, !IS_DEV);
        let (update, _) = crate::update::State::start();
        assert!(!IS_DEV || update.obstacle().is_some());
    }
}
