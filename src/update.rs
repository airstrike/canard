//! Updates of the app. By itself, the app only checks whether there is a new
//! version. When the user wants to update, the app downloads the new version
//! and replaces itself, or opens the download page.

pub mod installation;
mod releases;
mod setting;
mod trust;
mod website;

use std::sync::Arc;
use std::time::Duration;

use semver::Version;
use ui::runtime::{Subscription, Task, time};

use self::installation::{Error, Installation, Obstacle, Package, Release};
use self::releases::Releases;
use self::setting::Settings;
use self::website::Website;
use crate::edition;

/// The time between two checks for a new version.
const PAUSE: Duration = Duration::from_secs(4 * 60 * 60);

/// Let Velopack do its work at the start of the app. This must be the first
/// call in `main`. It does nothing if the app wasn't installed by Velopack.
pub fn start() {
    velopack::VelopackApp::build()
        // Don't install a downloaded update automatically. It is checked again
        // first, and the user decides when to install it.
        .set_auto_apply_on_startup(false)
        .run();
}

/// Who started a check for a new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// The app itself. Failures of these checks are not shown.
    App,
    Person,
}

/// A version that is newer than the running one.
#[derive(Debug, Clone)]
pub enum Offer {
    /// The app can download it and replace itself.
    Package(Package),
    /// The user has to download it from the website.
    Page(Version),
}

impl Offer {
    /// The version number, such as "1.2.0".
    pub fn version(&self) -> String {
        match self {
            Self::Package(package) => package.version().to_owned(),
            Self::Page(version) => version.to_string(),
        }
    }
}

/// A message about updates.
#[derive(Debug, Clone)]
pub enum Message {
    /// The search for an update from an earlier run, which was downloaded and
    /// not installed, is finished.
    Waited(Result<Option<Release>, Arc<Error>>),
    /// Check for a new version.
    Check(Asker),
    /// The check for a new version is finished.
    Checked(Result<Option<Offer>, Arc<Error>>),
    /// Download the new version. The app restarts when that is finished.
    Get,
    /// The progress of the download, in percent.
    Arrived(u8),
    /// The download is finished, and was checked.
    Downloaded(Result<Release, Arc<Error>>),
    /// Turn automatic checks and the notice about new versions on or off.
    Notify(bool),
    /// Restart with the new version.
    Restart,
}

/// Why the app didn't restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The drafts couldn't be saved, and would have been lost.
    Drafts,
    /// The program that replaces the app couldn't be started.
    Launch,
}

/// The state of an update.
#[derive(Debug, Clone)]
pub enum Progress {
    /// There was no check yet.
    Unknown,
    Checking(Asker),
    /// The check for a new version failed.
    Failed,
    /// There is no newer version.
    Latest,
    /// There is a new version. `has_failed` says whether a download was tried
    /// and failed.
    Available {
        offer: Offer,
        has_failed: bool,
    },
    Downloading {
        package: Package,
        percent: u8,
    },
    /// The new version is downloaded, and will be used after a restart.
    /// `refusal` is the reason why the last restart failed, if any.
    Ready {
        release: Release,
        refusal: Option<Refusal>,
    },
    /// The app will restart as soon as no message is being sent.
    Leaving(Release),
    /// The app is quitting.
    Left,
}

/// Where new versions come from.
#[derive(Clone)]
enum Source {
    /// The app can replace itself.
    Installation(Installation),
    Website(Website),
}

/// The state of updates.
pub struct State {
    source: Result<Source, Obstacle>,
    progress: Progress,
    settings: Settings,
    /// Whether the user checked for updates since the app started. If so, a new
    /// version is shown even if notices are turned off.
    has_asked: bool,
}

impl State {
    /// Load the settings, look for an update that was already downloaded, and
    /// check for a newer one.
    pub fn start() -> (Self, Task<Message>) {
        let source = Self::find().unwrap_or_else(|error| {
            tracing::warn!("Nothing can be asked for new versions: {error}");
            Err(Obstacle::Unmanaged)
        });
        let mut state = Self::with(source, Settings::load());
        let task = match &state.source {
            Ok(Source::Installation(installation)) => {
                let waiting = installation.clone().waiting();
                Task::perform(waiting, |it| Message::Waited(it.map_err(Arc::new)))
            }
            Ok(Source::Website(_)) => state.check_automatically(),
            Err(_) => Task::none(),
        };
        (state, task)
    }

    /// Velopack only updates the app on macOS. "Canard Dev" is updated by the
    /// script that installs it.
    fn find() -> Result<Result<Source, Obstacle>, Error> {
        if edition::IS_DEV {
            return Ok(Err(Obstacle::Unmanaged));
        }
        Ok(if cfg!(target_os = "macos") {
            Installation::find(Releases::new()?).map(Source::Installation)
        } else {
            Ok(Source::Website(Website::new()?))
        })
    }

    fn with(source: Result<Source, Obstacle>, settings: Settings) -> Self {
        Self {
            source,
            progress: Progress::Unknown,
            settings,
            has_asked: false,
        }
    }

    /// The state of an app that can't be updated.
    #[cfg(test)]
    pub fn stuck(obstacle: Obstacle) -> Self {
        Self::with(Err(obstacle), Settings::default())
    }

    /// Why the app can't be updated. `None` if it can.
    pub fn obstacle(&self) -> Option<Obstacle> {
        self.source.as_ref().err().copied()
    }

    /// The state of the update.
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// The downloaded version that a restart would install.
    pub fn ready(&self) -> Option<&Release> {
        match &self.progress {
            Progress::Ready { release, .. } => Some(release),
            _ => None,
        }
    }

    /// Whether the app checks for new versions by itself and shows a notice.
    pub fn notifies(&self) -> bool {
        self.settings.notifies
    }

    /// Whether to show the button for a new version in the main window, not
    /// only in the settings.
    pub fn is_announced(&self) -> bool {
        self.has_asked || self.notifies()
    }

    /// Handle a message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Waited(result) => {
                match result {
                    Ok(Some(release)) => {
                        tracing::info!("Version {} is ready", release.version());
                        self.progress = Progress::Ready {
                            release,
                            refusal: None,
                        };
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!("What was downloaded is not used: {error}"),
                }
                // There can be a version that is newer than the downloaded one.
                self.check_automatically()
            }
            Message::Check(asker) => self.check(asker),
            Message::Checked(result) => {
                self.finish_check(result);
                Task::none()
            }
            Message::Get => self.get(),
            Message::Arrived(now) => {
                if let Progress::Downloading { percent, .. } = &mut self.progress {
                    *percent = now;
                }
                Task::none()
            }
            Message::Downloaded(result) => {
                let Progress::Downloading { package, .. } = &self.progress else {
                    return Task::none();
                };
                self.progress = match result {
                    // One click on the button downloads the version and
                    // restarts the app.
                    Ok(release) => Progress::Leaving(release),
                    Err(error) => {
                        tracing::warn!("Couldn't download the new version: {error}");
                        Progress::Available {
                            offer: Offer::Package(package.clone()),
                            has_failed: true,
                        }
                    }
                };
                Task::none()
            }
            Message::Notify(notifies) => {
                self.settings.notifies = notifies;
                self.settings.save();
                self.has_asked = false;
                self.check_automatically()
            }
            Message::Restart => {
                if let Some(release) = self.ready() {
                    self.progress = Progress::Leaving(release.clone());
                }
                Task::none()
            }
        }
    }

    /// Whether the app will restart as soon as possible.
    pub fn is_leaving(&self) -> bool {
        matches!(self.progress, Progress::Leaving(_))
    }

    /// Start the program that replaces the app after it has quit. Returns
    /// whether the app has to quit now.
    pub fn replace(&mut self) -> bool {
        let (Ok(Source::Installation(installation)), Progress::Leaving(release)) =
            (&self.source, &self.progress)
        else {
            return false;
        };
        match installation.replace(release) {
            Ok(()) => {
                self.progress = Progress::Left;
                true
            }
            Err(error) => {
                tracing::error!("Couldn't start the update: {error}");
                self.cancel(Refusal::Launch);
                false
            }
        }
    }

    /// Cancel the restart, and keep the reason to show it.
    pub fn cancel(&mut self, refusal: Refusal) {
        if let Progress::Leaving(release) = &self.progress {
            self.progress = Progress::Ready {
                release: release.clone(),
                refusal: Some(refusal),
            };
        }
    }

    /// Check for new versions at regular intervals.
    pub fn subscription(&self) -> Subscription<Message> {
        if self.checks_automatically() {
            time::every(PAUSE).map(|_| Message::Check(Asker::App))
        } else {
            Subscription::none()
        }
    }

    /// Whether the app checks for new versions by itself. Debug builds don't.
    fn checks_automatically(&self) -> bool {
        self.notifies()
            && match &self.source {
                Ok(Source::Installation(_)) => true,
                Ok(Source::Website(website)) => website.is_released,
                Err(_) => false,
            }
    }

    fn check_automatically(&mut self) -> Task<Message> {
        if self.checks_automatically() {
            self.check(Asker::App)
        } else {
            Task::none()
        }
    }

    /// Check for a new version, unless a download or a restart is in progress.
    /// A version that was already found is still shown during the check.
    fn check(&mut self, asker: Asker) -> Task<Message> {
        let Ok(source) = &self.source else {
            return Task::none();
        };
        self.has_asked |= asker == Asker::Person;
        match &mut self.progress {
            Progress::Downloading { .. } | Progress::Leaving(_) | Progress::Left => {
                return Task::none();
            }
            Progress::Checking(earlier) => {
                // The user is now waiting for the result, so a failure has to
                // be shown.
                if asker == Asker::Person {
                    *earlier = asker;
                }
                return Task::none();
            }
            Progress::Available { .. } | Progress::Ready { .. } => {}
            Progress::Unknown | Progress::Latest | Progress::Failed => {
                self.progress = Progress::Checking(asker);
            }
        }
        let source = source.clone();
        let check = async move {
            match source {
                Source::Installation(it) => Ok(it.fetch().await?.map(Offer::Package)),
                Source::Website(it) => Ok(it.fetch().await?.map(Offer::Page)),
            }
        };
        Task::perform(check, |found: Result<_, Error>| {
            Message::Checked(found.map_err(Arc::new))
        })
    }

    /// Handle the result of a check for a new version.
    fn finish_check(&mut self, result: Result<Option<Offer>, Arc<Error>>) {
        if let Err(error) = &result {
            tracing::warn!("Couldn't look for a new version: {error}");
        }
        let next = match (&self.progress, result) {
            (Progress::Checking(_) | Progress::Available { .. }, Ok(Some(offer))) => {
                tracing::info!("Version {} is there", offer.version());
                Progress::Available {
                    offer,
                    has_failed: false,
                }
            }
            // The downloaded version is only replaced by a newer one.
            (Progress::Ready { release, .. }, Ok(Some(offer)))
                if is_newer(&offer.version(), release.version()) =>
            {
                Progress::Available {
                    offer,
                    has_failed: false,
                }
            }
            (Progress::Checking(_) | Progress::Available { .. }, Ok(None)) => Progress::Latest,
            (Progress::Checking(Asker::App), Err(_)) => Progress::Unknown,
            (Progress::Checking(Asker::Person), Err(_)) => Progress::Failed,
            _ => return,
        };
        self.progress = next;
    }

    /// Download the available version, or open the download page.
    fn get(&mut self) -> Task<Message> {
        let Progress::Available { offer, .. } = &self.progress else {
            return Task::none();
        };
        match (&self.source, offer) {
            (Ok(Source::Installation(installation)), Offer::Package(package)) => {
                let package = package.clone();
                let download = installation.clone().download(package.clone());
                self.has_asked = true;
                self.progress = Progress::Downloading {
                    package,
                    percent: 0,
                };
                Task::sip(download, Message::Arrived, |it| {
                    Message::Downloaded(it.map_err(Arc::new))
                })
            }
            (Ok(Source::Website(website)), Offer::Page(_)) => {
                website.open();
                Task::none()
            }
            _ => Task::none(),
        }
    }
}

/// Whether one version is newer than another.
fn is_newer(version: &str, than: &str) -> bool {
    match (Version::parse(version), Version::parse(than)) {
        (Ok(version), Ok(than)) => version > than,
        _ => false,
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::Cell;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::Sender;

    use ui::testing;
    use velopack::bundle::Manifest;
    use velopack::sources::UpdateSource;
    use velopack::{VelopackAsset, VelopackAssetFeed};

    use super::*;

    /// A fake source of releases. The downloaded file is not a real app.
    #[derive(Clone)]
    pub enum Fake {
        Offline,
        Offers(&'static str),
        /// Like `Offers`, and counts the downloads.
        Counts(&'static str, Arc<AtomicUsize>),
    }

    impl UpdateSource for Fake {
        fn get_release_feed(
            &self,
            _channel: &str,
            _app: &Manifest,
            _user: &str,
        ) -> Result<VelopackAssetFeed, velopack::Error> {
            match self {
                Self::Offline => Err(velopack::Error::NotSupported("offline".into())),
                Self::Offers(version) | Self::Counts(version, _) => Ok(VelopackAssetFeed {
                    Assets: vec![VelopackAsset {
                        PackageId: "Canard".into(),
                        Version: (*version).into(),
                        Type: "Full".into(),
                        FileName: "Canard-full.nupkg".into(),
                        Size: 6,
                        SHA1: "9db656b7b5e9b0b72d0dd02679a5ac4546509347".into(),
                        ..VelopackAsset::default()
                    }],
                }),
            }
        }

        fn download_release_entry(
            &self,
            _asset: &VelopackAsset,
            file: &Path,
            progress: Option<Sender<i16>>,
        ) -> Result<(), velopack::Error> {
            if let Self::Counts(_, downloads) = self {
                downloads.fetch_add(1, Ordering::Relaxed);
            }
            let progress = progress.unwrap();
            for percent in [20, 60, 100] {
                progress.send(percent).unwrap();
            }
            std::fs::write(file, "no app")?;
            Ok(())
        }
    }

    /// A program that starts and does nothing.
    const UPDATER: &str = if cfg!(windows) {
        r"C:\Windows\System32\whoami.exe"
    } else {
        "/usr/bin/true"
    };

    fn from(installation: Installation) -> State {
        State::with(Ok(Source::Installation(installation)), Settings::default())
    }

    pub fn installed(source: Fake) -> State {
        from(Installation::of(source, UPDATER))
    }

    /// The state of an app that can only be updated through the website.
    pub fn abroad() -> State {
        let website = Website::at("http://127.0.0.1:1", "1.0.0").unwrap();
        State::with(Ok(Source::Website(website)), Settings::default())
    }

    /// Let the app find a new version.
    pub fn offer(state: &mut State) {
        let offer = match state.source {
            Ok(Source::Website(_)) => Offer::Page(Version::new(1, 1, 0)),
            _ => Offer::Package(Package::of("1.1.0")),
        };
        let _ = state.check(Asker::App);
        let _ = state.update(Message::Checked(Ok(Some(offer))));
    }

    /// Let the app download a new version up to this percentage.
    pub fn arrive(state: &mut State, percent: u8) {
        offer(state);
        let _ = state.update(Message::Get);
        let _ = state.update(Message::Arrived(percent));
    }

    /// Let the app have a downloaded version that is ready to install.
    pub fn prepare(state: &mut State) {
        let _ = state.update(Message::Waited(Ok(Some(Release::of("1.1.0")))));
    }

    /// Handle a message and everything that follows from it.
    async fn finish(state: &mut State, message: Message) {
        let mut next = vec![message];
        while let Some(message) = next.pop() {
            next.extend(testing::finish(state.update(message)).await);
        }
    }

    fn offered(state: &State) -> Option<String> {
        match state.progress() {
            Progress::Available { offer, .. } => Some(offer.version()),
            _ => None,
        }
    }

    #[tokio::test]
    async fn no_newer_version_is_the_latest() {
        for version in ["1.0.0", "0.9.0"] {
            let mut state = installed(Fake::Offers(version));
            finish(&mut state, Message::Waited(Ok(None))).await;
            assert!(matches!(state.progress(), Progress::Latest));
        }
    }

    #[tokio::test]
    async fn a_failure_shows_only_if_the_user_started_the_check() {
        let mut state = installed(Fake::Offline);
        finish(&mut state, Message::Check(Asker::App)).await;
        assert!(matches!(state.progress(), Progress::Unknown));
        finish(&mut state, Message::Check(Asker::Person)).await;
        assert!(matches!(state.progress(), Progress::Failed));

        // The user asks while a check by the app is running.
        let _ = state.update(Message::Check(Asker::App));
        let _ = state.update(Message::Check(Asker::Person));
        let error = Arc::new(velopack::Error::NotSupported("offline".into()).into());
        let _ = state.update(Message::Checked(Err(error)));
        assert!(matches!(state.progress(), Progress::Failed));
    }

    #[tokio::test]
    async fn nothing_is_downloaded_before_the_person_wants_it() {
        let downloads = Arc::new(AtomicUsize::new(0));
        let fake = Fake::Counts("1.1.0", downloads.clone());
        let mut state = from(Installation::of(fake, UPDATER).trusting());
        finish(&mut state, Message::Waited(Ok(None))).await;
        finish(&mut state, Message::Check(Asker::App)).await;
        finish(&mut state, Message::Check(Asker::Person)).await;
        assert_eq!(offered(&state).as_deref(), Some("1.1.0"));
        assert_eq!(downloads.load(Ordering::Relaxed), 0);

        // One click downloads the version and restarts the app.
        let messages = testing::finish(state.update(Message::Get)).await;
        assert_eq!(downloads.load(Ordering::Relaxed), 1);
        let percents = messages.iter().map_while(|it| match it {
            Message::Arrived(percent) => Some(*percent),
            _ => None,
        });
        assert_eq!(percents.collect::<Vec<_>>(), [20, 60, 100]);
        assert_eq!(messages.len(), 4);
        for message in messages {
            assert!(!state.is_leaving());
            let _ = state.update(message);
        }
        assert!(state.is_leaving());
        assert!(state.replace());
    }

    #[tokio::test]
    async fn a_download_that_is_no_app_is_deleted_and_can_be_tried_again() {
        let downloads = Arc::new(AtomicUsize::new(0));
        let mut state = installed(Fake::Counts("1.1.0", downloads.clone()));
        finish(&mut state, Message::Check(Asker::App)).await;
        for attempt in 1..=2 {
            finish(&mut state, Message::Get).await;
            assert_eq!(downloads.load(Ordering::Relaxed), attempt);
            let Progress::Available { has_failed, .. } = state.progress() else {
                panic!("it is there to be had");
            };
            assert!(has_failed);
        }
        let Ok(Source::Installation(installation)) = state.source else {
            panic!("an installed app");
        };
        assert!(installation.waiting().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn only_something_newer_is_offered_over_what_was_downloaded() {
        for (version, is_better) in [("1.1.0", false), ("1.2.0", true)] {
            let mut state = installed(Fake::Offers(version));
            let waiting = Message::Waited(Ok(Some(Release::of("1.1.0"))));
            finish(&mut state, waiting).await;
            assert_eq!(state.ready().is_none(), is_better, "{version}");
            assert_eq!(offered(&state).is_some(), is_better, "{version}");
        }
    }

    #[tokio::test]
    async fn nothing_is_checked_automatically_if_that_is_off() {
        let mut state = installed(Fake::Offers("1.1.0"));
        finish(&mut state, Message::Notify(false)).await;
        assert!(!Settings::load().notifies);
        finish(&mut state, Message::Waited(Ok(None))).await;
        assert!(matches!(state.progress(), Progress::Unknown));
        assert!(!state.is_announced());
        finish(&mut state, Message::Check(Asker::Person)).await;
        assert!(offered(&state).is_some() && state.is_announced());
        finish(&mut state, Message::Notify(true)).await;
        assert!(Settings::load().notifies);
    }

    thread_local! {
        static SHOWN: Cell<usize> = const { Cell::new(0) };
    }

    #[tokio::test]
    async fn where_the_app_can_not_replace_itself_a_page_is_shown() {
        let mut website = website::tests::serve(Some("v1.10.0")).await;
        website.shows = |_| {
            SHOWN.set(SHOWN.get() + 1);
            Ok(())
        };
        let source = |website| State::with(Ok(Source::Website(website)), Settings::default());
        // A debug build doesn't check by itself, but does when the user asks.
        website.is_released = false;
        let mut state = source(website.clone());
        assert_eq!(testing::finish(state.check_automatically()).await.len(), 0);
        finish(&mut state, Message::Check(Asker::Person)).await;
        assert_eq!(offered(&state).as_deref(), Some("1.10.0"));

        website.is_released = true;
        let mut state = source(website);
        let found = testing::finish(state.check_automatically()).await;
        assert_eq!(found.len(), 1);
        for message in found {
            finish(&mut state, message).await;
        }
        assert_eq!(SHOWN.get(), 0);
        finish(&mut state, Message::Get).await;
        assert_eq!(SHOWN.get(), 1);
        assert_eq!(offered(&state).as_deref(), Some("1.10.0"));
    }

    #[test]
    fn the_app_is_replaced_once_and_only_when_asked() {
        let mut state = installed(Fake::Offline);
        prepare(&mut state);
        assert!(!state.replace());
        let _ = state.update(Message::Restart);
        assert!(state.is_leaving());
        assert!(state.replace());
        assert!(!state.is_leaving() && !state.replace());
    }

    #[test]
    fn a_restart_that_fails_can_be_tried_again() {
        // The file exists, but is not a program.
        let mut state = from(Installation::of(Fake::Offline, "Cargo.toml"));
        prepare(&mut state);
        let _ = state.update(Message::Restart);
        assert!(!state.replace());
        assert!(!state.is_leaving());
        assert_eq!(state.ready().map(Release::version), Some("1.1.0"));
    }

    #[test]
    fn an_app_that_can_not_be_updated_sends_no_requests() {
        let mut state = State::stuck(Obstacle::Misplaced);
        let _ = state.update(Message::Check(Asker::Person));
        assert!(matches!(state.progress(), Progress::Unknown));
    }
}
