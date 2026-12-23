//! The installed app, as something that can be replaced with a new version.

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
    /// It was not made for that: it was built from source, or something else
    /// installed it and keeps it up to date.
    Unmanaged,
    /// macOS runs it from a disk image, from a copy that it made of a download,
    /// or from another disk than that of the home folder.
    Misplaced,
    /// The person may not change it where it is.
    Locked,
}

/// What went wrong with an update.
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

    /// A package that is nowhere.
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

    /// A release that nobody can install.
    #[cfg(test)]
    pub fn of(version: &str) -> Self {
        Self(VelopackAsset {
            Version: version.into(),
            ..VelopackAsset::default()
        })
    }
}

/// The app where it is installed. Its work is done on threads that may wait.
#[derive(Clone)]
pub struct Installation {
    manager: UpdateManager,
    paths: Arc<Paths>,
    trusts: Check,
}

/// Decides whether a package of a version can take the place of an app, with a
/// folder to unpack it in.
type Check = fn(&Path, &str, &Path, &Path) -> Result<(), trust::Error>;

struct Paths {
    /// The app itself, which on macOS is a folder.
    app: PathBuf,
    /// What Velopack downloads.
    downloads: PathBuf,
}

impl Installation {
    /// Find the running app, which gets its new versions from `source`.
    pub fn find(source: impl UpdateSource + 'static) -> Result<Self, Obstacle> {
        let paths = locate()?;
        let manager = UpdateManager::new(source, None, None).map_err(unmanaged)?;
        Ok(Self {
            manager,
            paths: Arc::new(paths),
            trusts: trust::check,
        })
    }

    /// An app in a folder of its own, in version 1.0.0. `updater` starts to
    /// replace it.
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

    /// The same, which takes anything for an app.
    #[cfg(test)]
    pub fn trusting(self) -> Self {
        Self {
            trusts: |_, _, _, _| Ok(()),
            ..self
        }
    }

    /// What was downloaded before and waits to be used.
    pub async fn waiting(self) -> Result<Option<Release>, Error> {
        tokio::task::spawn_blocking(move || {
            let waiting = self.manager.get_update_pending_restart();
            waiting.map(|asset| self.check(asset)).transpose()
        })
        .await?
    }

    /// Ask whether there is a newer version.
    pub async fn look(self) -> Result<Option<Package>, Error> {
        tokio::task::spawn_blocking(move || match self.manager.check_for_updates()? {
            UpdateCheck::UpdateAvailable(offer) => Ok(Some(Package(offer))),
            UpdateCheck::NoUpdateAvailable | UpdateCheck::RemoteIsEmpty => Ok(None),
        })
        .await?
    }

    /// Download a version, and check that it can be trusted. Meanwhile this
    /// tells how many percent are there.
    pub fn download(self, package: Package) -> impl Sipper<Result<Release, Error>, u8> {
        sipper(async move |mut output| {
            let (sender, receiver) = mpsc::channel();
            let release = tokio::task::spawn_blocking(move || {
                self.manager.download_updates(&package.0, Some(sender))?;
                self.check(package.0.TargetFullRelease)
            });
            // Velopack counts in a channel that only a thread can wait for.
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

    /// Have a release take the place of the app and start, as soon as the app
    /// has quit. That has to happen within a minute.
    pub fn replace(&self, release: &Release) -> Result<(), Error> {
        let (is_silent, starts) = (true, true);
        let no_arguments: [&str; 0] = [];
        let begun =
            self.manager
                .wait_exit_then_apply_updates(&release.0, is_silent, starts, no_arguments);
        Ok(begun?)
    }

    /// Check a package that was downloaded. One that is no good is deleted.
    fn check(&self, asset: VelopackAsset) -> Result<Release, Error> {
        let package = self.paths.downloads.join(&asset.FileName);
        // Two copies of the app may do this at once.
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

/// Where the app and its downloads are, if it can be replaced there.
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

/// The packages for Windows and Linux are not made by Velopack.
#[cfg(not(target_os = "macos"))]
fn locate() -> Result<Paths, Obstacle> {
    Err(Obstacle::Unmanaged)
}

/// Whether the app can change places with one from the `home` folder.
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
        // Another disk, as those of images and of downloads are.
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
