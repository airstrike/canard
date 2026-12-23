//! How well the server behaves.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Error;

/// Faults the server produces on purpose. All off by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conditions {
    /// How long every request waits before it is answered. Event polls,
    /// which wait anyway, are left alone.
    pub delay: Duration,
    /// What happens to sent messages.
    pub sends: Outcome,
    /// What happens to message history and topic lists.
    pub loads: Outcome,
    /// What happens to file uploads.
    pub uploads: Outcome,
    /// What happens to thumbnails and to copies of pictures from other sites.
    pub pictures: Outcome,
    /// What happens to the pages of another site.
    pub pages: Outcome,
    /// Which edition of its paper that site has, and the first one if it is 0.
    pub edition: u32,
    /// What happens to edits, deletions, reactions, flags and settings.
    pub changes: Outcome,
    /// What happens to the page of communities.
    pub communities: Outcome,
    /// How one can sign in.
    pub entrance: Entrance,
    /// Whether every connection breaks before it gets an answer.
    pub offline: bool,
    /// Whether it is a server from before topics could have no name. Asking
    /// for the topic with an empty name finds nothing there, and it has no
    /// policy about topics.
    pub old: bool,
}

/// The ways to sign in.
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

    /// Every condition, in the words [`set`](Self::set) takes.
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

    /// Decide one request. What happens only once is spent by it.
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
