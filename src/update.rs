//! New versions of the app. The app only looks for them. When the person wants
//! one, it is downloaded and takes the place of the app, or a page is shown to
//! get it from.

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

/// How long after one look for a new version the next one comes.
const PAUSE: Duration = Duration::from_secs(4 * 60 * 60);

/// Have Velopack do what it has to when the app starts. It must come first in
/// `main`. Where Velopack did not install the app, this does nothing.
pub fn start() {
    velopack::VelopackApp::build()
        // What was downloaded is checked again first, and the person decides.
        .set_auto_apply_on_startup(false)
        .run();
}

/// Who wants to know whether there is a new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asker {
    /// The app itself. If that fails, nobody has to know.
    App,
    Person,
}

/// A newer version than the running one.
#[derive(Debug, Clone)]
pub enum Offer {
    /// The app can download it and start again as this one.
    Package(Package),
    /// The person has to get it from the website.
    Page(Version),
}

impl Offer {
    /// The version, as in "1.2.0".
    pub fn version(&self) -> String {
        match self {
            Self::Package(package) => package.version().to_owned(),
            Self::Page(version) => version.to_string(),
        }
    }
}

/// What happens with updates.
#[derive(Debug, Clone)]
pub enum Message {
    /// It is known what waits from the last time.
    Waited(Result<Option<Release>, Arc<Error>>),
    /// See whether there is a new version.
    Look(Asker),
    /// It is known whether there is one.
    Looked(Result<Option<Offer>, Arc<Error>>),
    /// Get the new version. The app starts again once it is downloaded.
    Get,
    /// So many percent of it are there.
    Arrived(u8),
    /// It was downloaded and checked, or not.
    Downloaded(Result<Release, Arc<Error>>),
    /// Whether the app is to look by itself, and say what it finds.
    Notify(bool),
    /// Start again, as the new version.
    Restart,
}

/// Why the app did not start again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// What is written and not sent would have been lost.
    Drafts,
    /// Nothing could be started that replaces the app.
    Launch,
}

/// How far an update is.
#[derive(Debug, Clone)]
pub enum Progress {
    /// Nothing is known.
    Unknown,
    Looking(Asker),
    /// The look for a new version failed.
    Failed,
    /// There was no newer version.
    Latest,
    /// It is there for the person to get. They may have tried, and the
    /// download failed.
    Available {
        offer: Offer,
        has_failed: bool,
    },
    Downloading {
        package: Package,
        percent: u8,
    },
    /// It waits for the person to start the app again. If they tried that, it
    /// says why the app still runs.
    Ready {
        release: Release,
        refusal: Option<Refusal>,
    },
    /// The app is to start again, once nothing is on its way any more.
    Leaving(Release),
    /// The app quits.
    Left,
}

/// Where new versions come from.
#[derive(Clone)]
enum Source {
    /// The app can replace itself.
    Installation(Installation),
    Website(Website),
}

/// Whether the app can be updated, and how far that is.
pub struct State {
    source: Result<Source, Obstacle>,
    progress: Progress,
    settings: Settings,
    /// Whether the person asked for new versions since the app started. Then
    /// they are told of one even if they are not to be notified.
    has_asked: bool,
}

impl State {
    /// Start with what was downloaded before, and look for something new.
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
            Ok(Source::Website(_)) => state.look_alone(),
            Err(_) => Task::none(),
        };
        (state, task)
    }

    /// Velopack only updates the app on macOS. "Canard Dev" is updated with the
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

    /// Why the app can't be updated, if it can't.
    pub fn obstacle(&self) -> Option<Obstacle> {
        self.source.as_ref().err().copied()
    }

    /// How far an update is.
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// The version that the app can be started as.
    pub fn ready(&self) -> Option<&Release> {
        match &self.progress {
            Progress::Ready { release, .. } => Some(release),
            _ => None,
        }
    }

    /// Whether the app looks for new versions by itself, and says so.
    pub fn notifies(&self) -> bool {
        self.settings.notifies
    }

    /// Whether the person is to see a new version wherever they are in the app.
    pub fn is_announced(&self) -> bool {
        self.has_asked || self.notifies()
    }

    /// React to a message.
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
                // There may be something newer than that.
                self.look_alone()
            }
            Message::Look(asker) => self.look(asker),
            Message::Looked(result) => {
                self.hear(result);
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
                    // The person wanted both with one press.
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
                self.look_alone()
            }
            Message::Restart => {
                if let Some(release) = self.ready() {
                    self.progress = Progress::Leaving(release.clone());
                }
                Task::none()
            }
        }
    }

    /// Whether the app is to start again as soon as it can.
    pub fn is_leaving(&self) -> bool {
        matches!(self.progress, Progress::Leaving(_))
    }

    /// Have the new version take the place of the app once that has quit.
    /// Returns whether it has to quit now.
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
                self.stay(Refusal::Launch);
                false
            }
        }
    }

    /// Do not start again after all.
    pub fn stay(&mut self, refusal: Refusal) {
        if let Progress::Leaving(release) = &self.progress {
            self.progress = Progress::Ready {
                release: release.clone(),
                refusal: Some(refusal),
            };
        }
    }

    /// Hear when it is time to look again.
    pub fn subscription(&self) -> Subscription<Message> {
        if self.looks_alone() {
            time::every(PAUSE).map(|_| Message::Look(Asker::App))
        } else {
            Subscription::none()
        }
    }

    /// Whether the app looks without being asked. What someone builds to work
    /// on it does not.
    fn looks_alone(&self) -> bool {
        self.notifies()
            && match &self.source {
                Ok(Source::Installation(_)) => true,
                Ok(Source::Website(website)) => website.is_released,
                Err(_) => false,
            }
    }

    fn look_alone(&mut self) -> Task<Message> {
        if self.looks_alone() {
            self.look(Asker::App)
        } else {
            Task::none()
        }
    }

    /// Look for a new version, unless one is on its way. What was found before
    /// stays in the meantime.
    fn look(&mut self, asker: Asker) -> Task<Message> {
        let Ok(source) = &self.source else {
            return Task::none();
        };
        self.has_asked |= asker == Asker::Person;
        match &mut self.progress {
            Progress::Downloading { .. } | Progress::Leaving(_) | Progress::Left => {
                return Task::none();
            }
            Progress::Looking(earlier) => {
                // Now a person waits for it.
                if asker == Asker::Person {
                    *earlier = asker;
                }
                return Task::none();
            }
            Progress::Available { .. } | Progress::Ready { .. } => {}
            Progress::Unknown | Progress::Latest | Progress::Failed => {
                self.progress = Progress::Looking(asker);
            }
        }
        let source = source.clone();
        let look = async move {
            match source {
                Source::Installation(it) => Ok(it.look().await?.map(Offer::Package)),
                Source::Website(it) => Ok(it.look().await?.map(Offer::Page)),
            }
        };
        Task::perform(look, |found: Result<_, Error>| {
            Message::Looked(found.map_err(Arc::new))
        })
    }

    /// Take in what a look for a new version found.
    fn hear(&mut self, result: Result<Option<Offer>, Arc<Error>>) {
        if let Err(error) = &result {
            tracing::warn!("Couldn't look for a new version: {error}");
        }
        let next = match (&self.progress, result) {
            (Progress::Looking(_) | Progress::Available { .. }, Ok(Some(offer))) => {
                tracing::info!("Version {} is there", offer.version());
                Progress::Available {
                    offer,
                    has_failed: false,
                }
            }
            // Only something newer is better than what is downloaded.
            (Progress::Ready { release, .. }, Ok(Some(offer)))
                if is_newer(&offer.version(), release.version()) =>
            {
                Progress::Available {
                    offer,
                    has_failed: false,
                }
            }
            (Progress::Looking(_) | Progress::Available { .. }, Ok(None)) => Progress::Latest,
            (Progress::Looking(Asker::App), Err(_)) => Progress::Unknown,
            (Progress::Looking(Asker::Person), Err(_)) => Progress::Failed,
            _ => return,
        };
        self.progress = next;
    }

    /// Download what is available, or show where to get it.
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

/// Whether one version comes after another.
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

    /// Releases without a server. What is downloaded is no app.
    #[derive(Clone)]
    pub enum Fake {
        Offline,
        Offers(&'static str),
        /// The same, which counts how often it is downloaded.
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

    /// A program that starts, and does nothing.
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

    /// The state where nothing but the website has new versions.
    pub fn abroad() -> State {
        let website = Website::at("http://127.0.0.1:1", "1.0.0").unwrap();
        State::with(Ok(Source::Website(website)), Settings::default())
    }

    /// Have the app find a new version.
    pub fn offer(state: &mut State) {
        let offer = match state.source {
            Ok(Source::Website(_)) => Offer::Page(Version::new(1, 1, 0)),
            _ => Offer::Package(Package::of("1.1.0")),
        };
        let _ = state.look(Asker::App);
        let _ = state.update(Message::Looked(Ok(Some(offer))));
    }

    /// Have so many percent of a new version there.
    pub fn arrive(state: &mut State, percent: u8) {
        offer(state);
        let _ = state.update(Message::Get);
        let _ = state.update(Message::Arrived(percent));
    }

    /// Have a new version ready to be used.
    pub fn prepare(state: &mut State) {
        let _ = state.update(Message::Waited(Ok(Some(Release::of("1.1.0")))));
    }

    /// Do what a message asks for, and all that follows.
    async fn settle(state: &mut State, message: Message) {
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
            settle(&mut state, Message::Waited(Ok(None))).await;
            assert!(matches!(state.progress(), Progress::Latest));
        }
    }

    #[tokio::test]
    async fn only_who_asks_hears_of_a_failure() {
        let mut state = installed(Fake::Offline);
        settle(&mut state, Message::Look(Asker::App)).await;
        assert!(matches!(state.progress(), Progress::Unknown));
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert!(matches!(state.progress(), Progress::Failed));

        // They joined while the app was at it.
        let _ = state.update(Message::Look(Asker::App));
        let _ = state.update(Message::Look(Asker::Person));
        let error = Arc::new(velopack::Error::NotSupported("offline".into()).into());
        let _ = state.update(Message::Looked(Err(error)));
        assert!(matches!(state.progress(), Progress::Failed));
    }

    #[tokio::test]
    async fn nothing_is_downloaded_before_the_person_wants_it() {
        let downloads = Arc::new(AtomicUsize::new(0));
        let fake = Fake::Counts("1.1.0", downloads.clone());
        let mut state = from(Installation::of(fake, UPDATER).trusting());
        settle(&mut state, Message::Waited(Ok(None))).await;
        settle(&mut state, Message::Look(Asker::App)).await;
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert_eq!(offered(&state).as_deref(), Some("1.1.0"));
        assert_eq!(downloads.load(Ordering::Relaxed), 0);

        // One press is enough for all of it.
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
        settle(&mut state, Message::Look(Asker::App)).await;
        for attempt in 1..=2 {
            settle(&mut state, Message::Get).await;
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
            settle(&mut state, waiting).await;
            assert_eq!(state.ready().is_none(), is_better, "{version}");
            assert_eq!(offered(&state).is_some(), is_better, "{version}");
        }
    }

    #[tokio::test]
    async fn nothing_is_asked_by_itself_when_that_is_off() {
        let mut state = installed(Fake::Offers("1.1.0"));
        settle(&mut state, Message::Notify(false)).await;
        assert!(!Settings::load().notifies);
        settle(&mut state, Message::Waited(Ok(None))).await;
        assert!(matches!(state.progress(), Progress::Unknown));
        assert!(!state.is_announced());
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert!(offered(&state).is_some() && state.is_announced());
        settle(&mut state, Message::Notify(true)).await;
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
        // What someone builds does not look by itself, and does when asked.
        website.is_released = false;
        let mut state = source(website.clone());
        assert_eq!(testing::finish(state.look_alone()).await.len(), 0);
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert_eq!(offered(&state).as_deref(), Some("1.10.0"));

        website.is_released = true;
        let mut state = source(website);
        let found = testing::finish(state.look_alone()).await;
        assert_eq!(found.len(), 1);
        for message in found {
            settle(&mut state, message).await;
        }
        assert_eq!(SHOWN.get(), 0);
        settle(&mut state, Message::Get).await;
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
        // It is there, and can't be started.
        let mut state = from(Installation::of(Fake::Offline, "Cargo.toml"));
        prepare(&mut state);
        let _ = state.update(Message::Restart);
        assert!(!state.replace());
        assert!(!state.is_leaving());
        assert_eq!(state.ready().map(Release::version), Some("1.1.0"));
    }

    #[test]
    fn an_app_that_can_not_be_updated_asks_for_nothing() {
        let mut state = State::stuck(Obstacle::Misplaced);
        let _ = state.update(Message::Look(Asker::Person));
        assert!(matches!(state.progress(), Progress::Unknown));
    }
}
