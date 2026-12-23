//! New versions of the app: they are found and downloaded in the background,
//! and take its place when the person wants that.

pub mod installation;
mod releases;
mod setting;
mod trust;

use std::sync::Arc;
use std::time::Duration;

use ui::runtime::{Subscription, Task, time};

use self::installation::{Error, Installation, Obstacle, Offer, Release};
use self::releases::Releases;
use self::setting::Settings;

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

/// What happens with updates.
#[derive(Debug, Clone)]
pub enum Message {
    /// It is known what waits from the last time.
    Waited(Result<Option<Release>, Arc<Error>>),
    /// See whether there is a new version, and download it.
    Look(Asker),
    /// It is known whether there is one.
    Looked(Result<Option<Offer>, Arc<Error>>),
    /// It was downloaded and checked, or not.
    Downloaded(Result<Release, Arc<Error>>),
    /// Whether the app is to look by itself.
    Automatic(bool),
    /// Start again, as the new version.
    Restart,
}

/// What did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Look,
    Download,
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
    Downloading {
        version: String,
        asker: Asker,
    },
    /// There was no newer version.
    Latest,
    Failed(Failure),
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

/// Whether the app can be updated, and how far that is.
pub struct State {
    installation: Result<Installation, Obstacle>,
    progress: Progress,
    settings: Settings,
}

impl State {
    /// Start with what was downloaded before, or else look for something new.
    pub fn start() -> (Self, Task<Message>) {
        let installation = match Releases::new() {
            Ok(releases) => Installation::find(releases),
            Err(error) => {
                tracing::warn!("Nothing can be asked for new versions: {error}");
                Err(Obstacle::Unmanaged)
            }
        };
        let state = Self {
            installation,
            progress: Progress::Unknown,
            settings: Settings::load(),
        };
        let task = state.with_installation(
            |it| async move { it.waiting().await.map_err(Arc::new) },
            Message::Waited,
        );
        (state, task)
    }

    /// The state of an app that something else installed, or that is installed
    /// in a place for tests.
    #[cfg(test)]
    pub fn of(installation: Result<Installation, Obstacle>) -> Self {
        Self {
            installation,
            progress: Progress::Unknown,
            settings: Settings::default(),
        }
    }

    /// Why the app can't be updated, if it can't.
    pub fn obstacle(&self) -> Option<Obstacle> {
        self.installation.as_ref().err().copied()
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

    /// Whether the app looks for new versions by itself.
    pub fn is_automatic(&self) -> bool {
        self.settings.is_automatic
    }

    /// React to a message.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Waited(Ok(Some(release))) => {
                self.finish(release);
                Task::none()
            }
            Message::Waited(result) => {
                if let Err(error) = result {
                    tracing::warn!("What was downloaded is not used: {error}");
                }
                if self.is_automatic() {
                    self.look(Asker::App)
                } else {
                    Task::none()
                }
            }
            Message::Look(asker) => self.look(asker),
            Message::Looked(result) => {
                let Progress::Looking(asker) = self.progress else {
                    return Task::none();
                };
                match result {
                    Ok(Some(offer)) => {
                        let version = offer.version().to_owned();
                        tracing::info!("Version {version} is there");
                        self.progress = Progress::Downloading { version, asker };
                        self.with_installation(
                            |it| async move { it.download(offer).await.map_err(Arc::new) },
                            Message::Downloaded,
                        )
                    }
                    Ok(None) => {
                        self.progress = Progress::Latest;
                        Task::none()
                    }
                    Err(error) => {
                        tracing::warn!("Couldn't look for a new version: {error}");
                        self.fail(Failure::Look, asker);
                        Task::none()
                    }
                }
            }
            Message::Downloaded(result) => {
                let Progress::Downloading { asker, .. } = self.progress else {
                    return Task::none();
                };
                match result {
                    Ok(release) => self.finish(release),
                    Err(error) => {
                        tracing::warn!("Couldn't download the new version: {error}");
                        self.fail(Failure::Download, asker);
                    }
                }
                Task::none()
            }
            Message::Automatic(is_automatic) => {
                self.settings.is_automatic = is_automatic;
                self.settings.save();
                if is_automatic {
                    self.look(Asker::App)
                } else {
                    Task::none()
                }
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
        let (Ok(installation), Progress::Leaving(release)) = (&self.installation, &self.progress)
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
        if self.installation.is_ok() && self.is_automatic() {
            time::every(PAUSE).map(|_| Message::Look(Asker::App))
        } else {
            Subscription::none()
        }
    }

    /// Look for a new version, unless that is known or under way.
    fn look(&mut self, asker: Asker) -> Task<Message> {
        if self.installation.is_err() {
            return Task::none();
        }
        match &mut self.progress {
            Progress::Ready { .. } | Progress::Leaving(_) | Progress::Left => {
                return Task::none();
            }
            Progress::Looking(earlier) | Progress::Downloading { asker: earlier, .. } => {
                // Now a person waits for it.
                if asker == Asker::Person {
                    *earlier = asker;
                }
                return Task::none();
            }
            Progress::Unknown | Progress::Latest | Progress::Failed(_) => {}
        }
        self.progress = Progress::Looking(asker);
        self.with_installation(
            |it| async move { it.look().await.map_err(Arc::new) },
            Message::Looked,
        )
    }

    fn finish(&mut self, release: Release) {
        tracing::info!("Version {} is ready", release.version());
        self.progress = Progress::Ready {
            release,
            refusal: None,
        };
    }

    fn fail(&mut self, failure: Failure, asker: Asker) {
        self.progress = match asker {
            Asker::App => Progress::Unknown,
            Asker::Person => Progress::Failed(failure),
        };
    }

    /// Do something with the installed app, if it can be updated.
    fn with_installation<T, F>(
        &self,
        work: impl FnOnce(Installation) -> F,
        done: impl Fn(T) -> Message + Send + 'static,
    ) -> Task<Message>
    where
        T: Send + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        match &self.installation {
            Ok(installation) => Task::perform(work(installation.clone()), done),
            Err(_) => Task::none(),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;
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
                Self::Offers(version) => Ok(VelopackAssetFeed {
                    Assets: vec![VelopackAsset {
                        PackageId: "Canard".into(),
                        Version: (*version).into(),
                        Type: "Full".into(),
                        FileName: "Canard-full.nupkg".into(),
                        ..VelopackAsset::default()
                    }],
                }),
            }
        }

        fn download_release_entry(
            &self,
            _asset: &VelopackAsset,
            file: &Path,
            _progress: Option<Sender<i16>>,
        ) -> Result<(), velopack::Error> {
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

    pub fn installed(source: Fake) -> State {
        State::of(Ok(Installation::of(source, UPDATER)))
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
        assert!(matches!(state.progress(), Progress::Failed(Failure::Look)));

        // They joined while the app was at it.
        let _ = state.update(Message::Look(Asker::App));
        let _ = state.update(Message::Look(Asker::Person));
        let error = Arc::new(velopack::Error::NotSupported("offline".into()).into());
        let _ = state.update(Message::Looked(Err(error)));
        assert!(matches!(state.progress(), Progress::Failed(Failure::Look)));
    }

    #[tokio::test]
    async fn a_download_that_is_no_app_is_refused_and_deleted() {
        let mut state = installed(Fake::Offers("1.1.0"));
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert!(state.ready().is_none());
        let failed = Progress::Failed(Failure::Download);
        assert_eq!(format!("{:?}", state.progress()), format!("{failed:?}"));
        let installation = state.installation.clone().unwrap();
        assert!(installation.waiting().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn nothing_is_asked_by_itself_when_that_is_off() {
        let mut state = installed(Fake::Offers("1.0.0"));
        settle(&mut state, Message::Automatic(false)).await;
        assert!(!Settings::load().is_automatic);
        settle(&mut state, Message::Waited(Ok(None))).await;
        assert!(matches!(state.progress(), Progress::Unknown));
        settle(&mut state, Message::Look(Asker::Person)).await;
        assert!(matches!(state.progress(), Progress::Latest));
        settle(&mut state, Message::Automatic(true)).await;
        assert!(Settings::load().is_automatic);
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
        let mut state = State::of(Ok(Installation::of(Fake::Offline, "Cargo.toml")));
        prepare(&mut state);
        let _ = state.update(Message::Restart);
        assert!(!state.replace());
        assert!(!state.is_leaving());
        assert_eq!(state.ready().map(Release::version), Some("1.1.0"));
    }

    #[test]
    fn an_app_that_can_not_be_updated_asks_for_nothing() {
        let mut state = State::of(Err(Obstacle::Misplaced));
        let _ = state.update(Message::Look(Asker::Person));
        assert!(matches!(state.progress(), Progress::Unknown));
    }
}
