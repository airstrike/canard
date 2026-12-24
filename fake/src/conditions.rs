//! Faults and other behavior of the server that tests and developers can turn
//! on.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Error;

/// Faults the server produces on purpose. All off by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conditions {
    /// How long every request waits before the server responds. Event polls
    /// have no delay, since they wait anyway.
    pub delay: Duration,
    /// Whether sending messages works.
    pub sends: Outcome,
    /// Whether loading message history and topic lists works.
    pub loads: Outcome,
    /// Whether file uploads work.
    pub uploads: Outcome,
    /// Whether thumbnails and copies of pictures from other websites load.
    pub pictures: Outcome,
    /// Whether the pages of another website load.
    pub pages: Outcome,
    /// Which version of `/pages/edition` is served: the first one for 0 and 1,
    /// and the second one for all others.
    pub edition: u32,
    /// Whether edits, deletions, reactions, flags and settings work.
    pub changes: Outcome,
    /// Whether the page of communities loads.
    pub communities: Outcome,
    /// The sign-in methods that the server offers.
    pub entrance: Entrance,
    /// Whether every connection breaks before the server responds.
    pub offline: bool,
    /// Whether this is an older server, on which every topic has a name. A
    /// search for the empty name finds nothing, and the server doesn't report a
    /// setting for topics without a name.
    pub old: bool,
}

/// The sign-in methods that a server can offer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Entrance {
    /// With a password, or with GitHub.
    #[default]
    Any,
    /// With a password only.
    Password,
    /// With GitHub or GitLab, and never with a password.
    Browser,
}

/// Whether requests of one kind succeed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Outcome {
    /// They succeed.
    #[default]
    Succeed,
    /// The next one fails, then they succeed, so a retry works.
    FailOnce,
    /// They all fail.
    Fail,
    /// The next one succeeds, but its answer never arrives.
    LoseAnswer,
}

impl Conditions {
    /// Change one condition by name, as on the command line and in the
    /// control requests: `delay=1500`, `sends=fail`, `loads=once`,
    /// `offline=true`.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), Error> {
        match name {
            "delay" => {
                let milliseconds = value
                    .parse()
                    .map_err(|_| Error::bad("delay is a number of milliseconds"))?;
                self.delay = Duration::from_millis(milliseconds);
            }
            "sends" => self.sends = Outcome::parse(value)?,
            "loads" => self.loads = Outcome::parse(value)?,
            "uploads" => self.uploads = Outcome::parse(value)?,
            "pictures" => self.pictures = Outcome::parse(value)?,
            "pages" => self.pages = Outcome::parse(value)?,
            "edition" => {
                self.edition = value
                    .parse()
                    .map_err(|_| Error::bad("edition is a number"))?;
            }
            "changes" => self.changes = Outcome::parse(value)?,
            "communities" => self.communities = Outcome::parse(value)?,
            "entrance" => {
                self.entrance = match value {
                    "any" => Entrance::Any,
                    "password" => Entrance::Password,
                    "browser" => Entrance::Browser,
                    _ => return Err(Error::bad("an entrance is any, password or browser")),
                };
            }
            "offline" => {
                self.offline = value
                    .parse()
                    .map_err(|_| Error::bad("offline is true or false"))?;
            }
            "old" => {
                self.old = value
                    .parse()
                    .map_err(|_| Error::bad("old is true or false"))?;
            }
            _ => return Err(Error::bad(format!("There is no condition named {name}"))),
        }
        Ok(())
    }

    /// All conditions, with the names and values that [`set`](Self::set) takes.
    pub(crate) fn describe(&self) -> Value {
        json!({
            "delay": u64::try_from(self.delay.as_millis()).unwrap_or(u64::MAX),
            "sends": self.sends.word(),
            "loads": self.loads.word(),
            "uploads": self.uploads.word(),
            "pictures": self.pictures.word(),
            "pages": self.pages.word(),
            "edition": self.edition,
            "changes": self.changes.word(),
            "communities": self.communities.word(),
            "entrance": match self.entrance {
                Entrance::Any => "any",
                Entrance::Password => "password",
                Entrance::Browser => "browser",
            },
            "offline": self.offline,
            "old": self.old,
        })
    }
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Self::Succeed => "ok",
            Self::FailOnce => "once",
            Self::Fail => "fail",
            Self::LoseAnswer => "lost",
        }
    }

    fn parse(value: &str) -> Result<Self, Error> {
        match value {
            "ok" => Ok(Self::Succeed),
            "once" => Ok(Self::FailOnce),
            "fail" => Ok(Self::Fail),
            "lost" => Ok(Self::LoseAnswer),
            _ => Err(Error::bad("an outcome is ok, once, fail or lost")),
        }
    }

    /// The outcome for one request. An outcome for the next request only is
    /// reset to [`Succeed`](Self::Succeed).
    pub(crate) fn take(&mut self) -> Self {
        match self {
            Self::Succeed | Self::Fail => *self,
            Self::FailOnce | Self::LoseAnswer => std::mem::take(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failing_once_lets_the_retry_through() {
        let mut conditions = Conditions::default();
        conditions.set("sends", "once").unwrap();
        assert_eq!(conditions.sends.take(), Outcome::FailOnce);
        assert_eq!(conditions.sends.take(), Outcome::Succeed);
    }

    #[test]
    fn unknown_conditions_are_refused() {
        assert!(Conditions::default().set("weather", "rain").is_err());
        assert!(Conditions::default().set("sends", "maybe").is_err());
        assert!(Conditions::default().set("entrance", "roof").is_err());
    }
}
