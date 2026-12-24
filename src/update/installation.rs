//! The installed app, which can be replaced with a new version.

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use sipper::{Sipper, sipper};
use velopack::sources::UpdateSource;
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, VelopackAsset};

use super::trust;

/// Why the app can't replace itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "each system has its own obstacles")
)]
pub enum Obstacle {
    /// The app wasn't installed by Velopack: it was built from source, or
    /// something else installed it and updates it.
    Unmanaged,
    /// macOS runs it from a disk image, from a temporary copy of a download, or
    /// from another disk than the one with the home folder.
    Misplaced,
    /// The user has no permission to change it at its location.
    Locked,
}

/// Why an update failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Velopack(#[from] velopack::Error),
    #[error("the download is not to be used: {0}")]
    Untrusted(#[from] trust::Error),
    #[error("the request failed: {0:?}")]
    Request(#[from] reqwest::Error),
    #[error("the answer makes no sense")]
    Unexpected,
    #[error("the work was interrupted: {0}")]
    Interrupted(#[from] tokio::task::JoinError),
}

/// A version that can be downloaded.
#[derive(Debug, Clone)]
pub struct Package(Box<UpdateInfo>);

impl Package {
    /// Its version, such as 1.2.3.
    pub fn version(&self) -> &str {
        &self.0.TargetFullRelease.Version
    }

    /// A package that doesn't exist.
    #[cfg(test)]
    pub fn of(version: &str) -> Self {
        Self(Box::new(UpdateInfo {
            TargetFullRelease: Release::of(version).0,
            ..UpdateInfo::default()
        }))
    }
}

/// A version that was downloaded and checked.
#[derive(Debug, Clone)]
pub struct Release(VelopackAsset);

impl Release {
    /// Its version, such as 1.2.3.
    pub fn version(&self) -> &str {
        &self.0.Version
    }

    /// A release that can't be installed.
    #[cfg(test)]
    pub fn of(version: &str) -> Self {
        Self(VelopackAsset {
            Version: version.into(),
            ..VelopackAsset::default()
        })
    }
}

/// The installed app. Its methods run their work on threads that can block.
#[derive(Clone)]
pub struct Installation {
    manager: UpdateManager,
    paths: Arc<Paths>,
    trusts: Check,
}

/// Checks whether a package can be trusted to replace the app. The arguments
/// are the package, its version, the app, and a temporary folder to unpack the
/// package in.
type Check = fn(&Path, &str, &Path, &Path) -> Result<(), trust::Error>;

struct Paths {
    /// The app. On macOS, this is a folder.
    app: PathBuf,
    /// The folder that Velopack downloads to.
    downloads: PathBuf,
}

impl Installation {
    /// Find the running app. `source` provides its new versions.
    pub fn find(source: impl UpdateSource + 'static) -> Result<Self, Obstacle> {
        let paths = locate()?;
        let manager = UpdateManager::new(source, None, None).map_err(unmanaged)?;
        Ok(Self {
            manager,
            paths: Arc::new(paths),
            trusts: trust::check,
        })
    }

    /// A fake app with version 1.0.0 in its own folder. `updater` is the
    /// program that is started to replace it.
    #[cfg(test)]
    pub fn of(source: impl UpdateSource + 'static, updater: &str) -> Self {
        let folder = format!("installed-{:?}", std::thread::current().id());
        let folder = crate::directory::data().join(folder);
        let (app, downloads) = (folder.join("Canard.app"), folder.join("packages"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();
        let manifest = app.join("sq.version");
        let about = "<package><metadata><id>Canard</id><version>1.0.0</version>\
                     <channel>macos-arm64</channel><mainExe>canard</mainExe>\
                     </metadata></package>";
        std::fs::write(&manifest, about).unwrap();
        let place = velopack::locator::VelopackLocatorConfig {
            RootAppDir: app.clone(),
            UpdateExePath: updater.into(),
            PackagesDir: downloads.clone(),
            ManifestPath: manifest,
            CurrentBinaryDir: app.clone(),
            IsPortable: false,
        };
        Self {
            manager: UpdateManager::new(source, None, Some(place)).unwrap(),
            paths: Arc::new(Paths { app, downloads }),
            trusts: trust::check,
        }
    }

    /// The same app, but it accepts every package.
    #[cfg(test)]
    pub fn trusting(self) -> Self {
        Self {
            trusts: |_, _, _, _| Ok(()),
            ..self
        }
    }

    /// An update that was downloaded earlier and not installed yet.
    pub async fn waiting(self) -> Result<Option<Release>, Error> {
        tokio::task::spawn_blocking(move || {
            let waiting = self.manager.get_update_pending_restart();
            waiting.map(|asset| self.check(asset)).transpose()
        })
        .await?
    }

    /// Check for a newer version.
    pub async fn fetch(self) -> Result<Option<Package>, Error> {
        tokio::task::spawn_blocking(move || match self.manager.check_for_updates()? {
            UpdateCheck::UpdateAvailable(offer) => Ok(Some(Package(offer))),
            UpdateCheck::NoUpdateAvailable | UpdateCheck::RemoteIsEmpty => Ok(None),
        })
        .await?
    }

    /// Download a version, and check whether it can be trusted. The stream
    /// returns the progress in percent.
    pub fn download(self, package: Package) -> impl Sipper<Result<Release, Error>, u8> {
        sipper(async move |mut output| {
            let (sender, receiver) = mpsc::channel();
            let release = tokio::task::spawn_blocking(move || {
                self.manager.download_updates(&package.0, Some(sender))?;
                self.check(package.0.TargetFullRelease)
            });
            // Velopack reports progress through a channel that blocks, so
            // another thread forwards it.
            let (relay, mut percents) = tokio::sync::mpsc::unbounded_channel();
            tokio::task::spawn_blocking(move || {
                for percent in receiver {
                    let _ = relay.send(percent.clamp(0, 100) as u8);
                }
            });
            while let Some(percent) = percents.recv().await {
                output.send(percent).await;
            }
            release.await?
        })
    }

    /// Start the program that replaces the app with a release and starts it
    /// again. It waits up to a minute for the app to quit.
    pub fn replace(&self, release: &Release) -> Result<(), Error> {
        let (is_silent, starts) = (true, true);
        let no_arguments: [&str; 0] = [];
        let begun =
            self.manager
                .wait_exit_then_apply_updates(&release.0, is_silent, starts, no_arguments);
        Ok(begun?)
    }

    /// Check a downloaded package, and delete it if it can't be trusted.
    fn check(&self, asset: VelopackAsset) -> Result<Release, Error> {
        let package = self.paths.downloads.join(&asset.FileName);
        // Two instances of the app may do this at the same time.
        let folder = format!("check-{}", std::process::id());
        let folder = self.paths.downloads.with_file_name(folder);
        match (self.trusts)(&package, &asset.Version, &self.paths.app, &folder) {
            Ok(()) => Ok(Release(asset)),
            Err(error) => {
                if let Err(error) = std::fs::remove_file(&package) {
                    tracing::warn!("A download that is no good was not deleted: {error}");
                }
                Err(error.into())
            }
        }
    }
}

fn unmanaged(error: velopack::Error) -> Obstacle {
    tracing::debug!("Canard can't update itself: {error}");
    Obstacle::Unmanaged
}

/// The paths of the app and its downloads, or why it can't be replaced.
#[cfg(target_os = "macos")]
fn locate() -> Result<Paths, Obstacle> {
    use velopack::locator::{LocationContext, auto_locate_app_manifest};

    let found = auto_locate_app_manifest(LocationContext::FromCurrentExe).map_err(unmanaged)?;
    let app = found.get_root_dir();
    let base = directories::BaseDirs::new().ok_or(Obstacle::Locked)?;
    may_replace(&app, base.home_dir()).inspect_err(|obstacle| {
        tracing::info!("Canard can't update itself here: {obstacle:?}");
    })?;
    Ok(Paths {
        downloads: found.get_packages_dir(),
        app,
    })
}

/// On Windows and Linux, the app isn't packaged with Velopack.
#[cfg(not(target_os = "macos"))]
fn locate() -> Result<Paths, Obstacle> {
    Err(Obstacle::Unmanaged)
}

/// Whether the app can be swapped with one that was unpacked in the `home`
/// folder.
#[cfg(target_os = "macos")]
fn may_replace(app: &Path, home: &Path) -> Result<(), Obstacle> {
    use std::os::unix::fs::MetadataExt;

    use rustix::fs::{Access, access};

    let disk = |path: &Path| std::fs::metadata(path).map(|it| it.dev()).ok();
    if disk(app) != disk(home) {
        return Err(Obstacle::Misplaced);
    }
    let folder = app.parent().ok_or(Obstacle::Misplaced)?;
    for path in [folder, app] {
        access(path, Access::WRITE_OK).map_err(|_| Obstacle::Locked)?;
    }
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn an_app_that_can_not_be_replaced_says_why() {
        let home = crate::directory::data().join("replaceable");
        let app = home.join("Canard.app");
        fs::create_dir_all(&app).unwrap();
        assert_eq!(may_replace(&app, &home), Ok(()));
        // `/dev` is on another disk, like disk images and downloads.
        assert_eq!(
            may_replace(Path::new("/dev"), &home),
            Err(Obstacle::Misplaced)
        );
        for path in [&app, &home] {
            let allow = |mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
            allow(0o555);
            assert_eq!(may_replace(&app, &home), Err(Obstacle::Locked));
            allow(0o755);
        }
    }

    #[test]
    fn a_program_that_was_just_built_is_not_replaced() {
        assert_eq!(locate().map(drop), Err(Obstacle::Unmanaged));
    }
}
