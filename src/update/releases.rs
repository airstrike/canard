//! The source of new versions: the files of the releases on GitHub.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use reqwest::{Client, Response};
use tokio::runtime::Handle;
use velopack::bundle::Manifest;
use velopack::sources::UpdateSource;
use velopack::{VelopackAsset, VelopackAssetFeed};

/// The page with the releases. For tests of the updater, a build can set
/// another address that has the same files.
pub(super) const RELEASES: &str = match option_env!("CANARD_RELEASES") {
    Some(place) => place,
    None => concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
};

/// The largest size of the list of releases, in bytes.
const LONGEST_LIST: usize = 1024 * 1024;

/// Downloads the releases of Canard. The requests contain nothing that
/// identifies the user.
pub struct Releases {
    client: Client,
}

impl Releases {
    /// Create the HTTP client.
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = Client::builder()
            .user_agent("Canard")
            .https_only(RELEASES.starts_with("https:"))
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(60))
            .build()?;
        Ok(Self { client })
    }

    async fn get(&self, path: &str) -> Result<Response, velopack::Error> {
        let answer = self.client.get(format!("{RELEASES}/{path}")).send().await;
        answer.and_then(Response::error_for_status).map_err(failed)
    }
}

/// Velopack calls this on threads that can block.
impl UpdateSource for Releases {
    fn get_release_feed(
        &self,
        channel: &str,
        app: &Manifest,
        _staged_user_id: &str,
    ) -> Result<VelopackAssetFeed, velopack::Error> {
        let list = Handle::current().block_on(async {
            let path = format!("latest/download/releases.{channel}.json");
            let mut answer = self.get(&path).await?;
            let mut list = Vec::new();
            while let Some(part) = answer.chunk().await.map_err(failed)? {
                list.extend_from_slice(&part);
                if list.len() > LONGEST_LIST {
                    return Err(invalid("the list of releases is too long"));
                }
            }
            Ok(list)
        })?;
        let mut feed: VelopackAssetFeed = serde_json::from_slice(&list)?;
        feed.Assets.retain(|asset| is_sound(asset, &app.id));
        Ok(feed)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        file: &Path,
        progress: Option<mpsc::Sender<i16>>,
    ) -> Result<(), velopack::Error> {
        // Use the address of this version, because there can be a newer release
        // than the one in the list.
        let path = format!("download/v{}/{}", asset.Version, asset.FileName);
        let mut file = File::create(file)?;
        Handle::current().block_on(async {
            let mut answer = self.get(&path).await?;
            let mut left = asset.Size;
            let mut percent = 0;
            while let Some(part) = answer.chunk().await.map_err(failed)? {
                left = left
                    .checked_sub(part.len() as u64)
                    .ok_or_else(|| invalid("it is longer than the list says"))?;
                file.write_all(&part)?;
                let next = percentage(asset.Size - left, asset.Size);
                if next != percent {
                    percent = next;
                    // The download continues even if nobody receives the
                    // progress.
                    let _ = progress.as_ref().map(|it| it.send(percent));
                }
            }
            Ok(())
        })
    }
}

/// The share of `done` in `all`, in whole percent.
fn percentage(done: u64, all: u64) -> i16 {
    let percent = done.saturating_mul(100).checked_div(all);
    percent.map_or(0, |it| it.min(100) as i16)
}

/// Whether an entry of the list is safe to use. Velopack uses the file name in
/// a path, and only checks the weaker SHA-1 hash if there is no SHA-256.
fn is_sound(asset: &VelopackAsset, id: &str) -> bool {
    let is_plain = |name: &str| {
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-._+".contains(&byte);
        !name.starts_with('.') && name.bytes().all(is_allowed)
    };
    let is_hash = |hash: &str| hash.len() == 64 && hash.bytes().all(|it| it.is_ascii_hexdigit());
    asset.Type.eq_ignore_ascii_case("Full")
        && asset.PackageId == id
        && asset.FileName.ends_with("-full.nupkg")
        && is_plain(&asset.FileName)
        && is_plain(&asset.Version)
        && is_hash(&asset.SHA256)
}

fn invalid(reason: &str) -> velopack::Error {
    velopack::Error::InvalidPackage(reason.to_owned())
}

fn failed(error: reqwest::Error) -> velopack::Error {
    velopack::Error::Other(format!("the request failed: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset() -> VelopackAsset {
        VelopackAsset {
            PackageId: "Canard".into(),
            Version: "0.2.0".into(),
            Type: "Full".into(),
            FileName: "Canard-0.2.0-macos-arm64-full.nupkg".into(),
            SHA256: "0123456789abcdefABCDEF".repeat(3)[..64].into(),
            Size: 1,
            ..VelopackAsset::default()
        }
    }

    #[test]
    fn a_release_as_it_is_packed_can_be_used() {
        assert!(is_sound(&asset(), "Canard"));
    }

    #[test]
    fn a_download_is_counted_in_whole_percents() {
        for (done, all, percent) in [(0, 300, 0), (2, 300, 0), (3, 300, 1), (300, 300, 100)] {
            assert_eq!(percentage(done, all), percent);
        }
        assert_eq!(percentage(5, 0), 0);
    }

    #[test]
    fn names_of_files_that_lead_elsewhere_are_refused() {
        for name in [
            "../../Canard-full.nupkg",
            "/tmp/Canard-full.nupkg",
            "folder/Canard-full.nupkg",
            "folder\\Canard-full.nupkg",
            "C:Canard-full.nupkg",
            "..-full.nupkg",
            "Canard%2F-full.nupkg",
            "Canard-full.exe",
            "",
        ] {
            let asset = VelopackAsset {
                FileName: name.into(),
                ..asset()
            };
            assert!(!is_sound(&asset, "Canard"), "{name}");
        }
        for version in ["../0.2.0", "0.2.0/x", "0.2.0?x"] {
            let asset = VelopackAsset {
                Version: version.into(),
                ..asset()
            };
            assert!(!is_sound(&asset, "Canard"), "{version}");
        }
    }

    #[test]
    fn a_release_without_a_strong_hash_or_of_another_app_is_refused() {
        let weak = VelopackAsset {
            SHA256: String::new(),
            SHA1: "0".repeat(40),
            ..asset()
        };
        assert!(!is_sound(&weak, "Canard"));
        assert!(!is_sound(&asset(), "Other"));
        let delta = VelopackAsset {
            Type: "Delta".into(),
            ..asset()
        };
        assert!(!is_sound(&delta, "Canard"));
    }

    #[test]
    fn releases_come_from_the_project_and_over_https() {
        assert_eq!(RELEASES, "https://github.com/airstrike/canard/releases");
    }
}
