//! What is kept of one address, for how long, and how that is written down.

use std::time::Duration;

use canard_client::site::{Answer, Failure, Page, Terms, Validator};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::gallery::bitmap::Packed;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// How long what a site said counts, whatever it says about that.
const SHORTEST: i64 = DAY;
const LONGEST: i64 = 7 * DAY;
/// How long it still stands in after that, while the site says nothing newer.
pub const LAST: i64 = 30 * DAY;

/// Changes with how entries are written. Those of other versions are of no use.
const VERSION: u32 = 1;

/// What there is at an address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Content {
    /// Nothing that can be shown.
    Nothing,
    Page(Page),
    Picture(Packed),
}

/// How an entry stands at some time. All times are in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// The site need not be asked.
    Fresh,
    /// It can be shown while the site is asked.
    Stale,
    /// It is as good as nothing.
    Spent,
}

/// What is known of an address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub address: String,
    pub content: Content,
    /// When the site last said so.
    confirmed: i64,
    /// When to ask it again.
    pub until: i64,
    #[serde(default)]
    validator: Validator,
    /// Whether it must not be written down.
    #[serde(skip)]
    pub is_fleeting: bool,
    /// Whether that is all because the site was not reached. It goes before
    /// what is written down, and leaves that as it is.
    #[serde(skip)]
    pub is_unheard: bool,
}

impl Entry {
    /// What is known after a visit at the time `now`, with what was known
    /// before it.
    pub fn after(
        address: String,
        old: Option<Self>,
        result: Result<Answer<Content>, Failure>,
        now: i64,
    ) -> Self {
        let old = old.filter(|old| old.is_usable(now));
        let (content, terms, was_fleeting) = match (result, old) {
            (Ok(Answer { news: None, terms }), Some(old)) => (old.content, terms, old.is_fleeting),
            (Ok(Answer { news, terms }), old) => match (news.unwrap_or(Content::Nothing), old) {
                // It said something before, and may only have trouble now.
                (Content::Nothing, Some(old)) => return old.rested(now + DAY),
                (Content::Nothing, None) => {
                    return Self {
                        is_fleeting: terms.is_fleeting,
                        ..Self::nothing(address, now, DAY)
                    };
                }
                (content, _) => (content, terms, false),
            },
            (Err(failure), old) => {
                let rest = failure.rest.map_or(0, seconds);
                let is_unheard = failure.is_unheard();
                let rest = if is_unheard {
                    5 * MINUTE
                } else if failure.is_passing() {
                    rest.clamp(HOUR, DAY)
                } else {
                    DAY
                };
                let entry = match old {
                    Some(old) => old.rested(now + rest),
                    None => Self::nothing(address, now, rest),
                };
                return Self {
                    is_unheard,
                    ..entry
                };
            }
        };
        let Terms {
            lifetime,
            is_fleeting,
            validator,
        } = terms;
        let lifetime = lifetime.map_or(SHORTEST, seconds);
        Self {
            address,
            content,
            confirmed: now,
            until: now + lifetime.clamp(SHORTEST, LONGEST),
            validator,
            is_fleeting: is_fleeting || was_fleeting,
            is_unheard: false,
        }
    }

    fn nothing(address: String, now: i64, rest: i64) -> Self {
        Self {
            address,
            content: Content::Nothing,
            confirmed: now,
            until: now + rest,
            validator: Validator::default(),
            is_fleeting: false,
            is_unheard: false,
        }
    }

    /// The same, with the site left alone for longer.
    fn rested(self, until: i64) -> Self {
        Self {
            until,
            is_unheard: false,
            ..self
        }
    }

    /// How it stands at this time.
    pub fn age(&self, now: i64) -> Age {
        // No answer counts for longer, unless the clock went back.
        let is_fresh = now < self.until && self.until - now <= LONGEST;
        let is_nothing = self.content == Content::Nothing;
        match is_fresh {
            true if is_nothing || self.is_usable(now) => Age::Fresh,
            false if self.is_usable(now) => Age::Stale,
            _ => Age::Spent,
        }
    }

    /// Whether it has something that can still be shown.
    fn is_usable(&self, now: i64) -> bool {
        self.content != Content::Nothing && now < self.confirmed + LAST
    }

    /// What to ask the site with, so that it only sends what is new.
    pub fn validator(&self, now: i64) -> Validator {
        if self.is_usable(now) {
            self.validator.clone()
        } else {
            Validator::default()
        }
    }

    /// What a file with it holds: the version and a sum of the rest on the
    /// first line, the entry on the second, and then its picture.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        let mut rest = serde_json::to_vec(self)?;
        rest.push(b'\n');
        if let Content::Picture(picture) = &self.content {
            rest.extend_from_slice(&picture.bytes);
        }
        Ok([start(&rest).as_bytes(), &rest].concat())
    }

    /// Read such a file. `None` if it is damaged or of another version.
    pub fn read(file: &[u8]) -> Option<Self> {
        let (_, rest) = split(file)?;
        if !file.starts_with(start(rest).as_bytes()) {
            return None;
        }
        let (entry, bytes) = split(rest)?;
        let mut entry: Self = serde_json::from_slice(entry).ok()?;
        if let Content::Picture(picture) = &mut entry.content {
            picture.bytes = bytes.to_vec();
        }
        Some(entry)
    }
}

/// The first line of a file that goes on with `rest`.
fn start(rest: &[u8]) -> String {
    format!("{VERSION} {}\n", sum(rest))
}

/// What is before the end of a line, and what is after it.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().position(|it| *it == b'\n')?;
    Some((&bytes[..end], &bytes[end + 1..]))
}

/// A name that no two addresses share.
pub fn sum(bytes: &[u8]) -> String {
    let sum = Sha256::digest(bytes);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canard_client::error::Error;

    const NOW: i64 = 1_800_000_000;

    fn page(title: &str) -> Content {
        Content::Page(Page {
            site: None,
            title: title.into(),
            description: None,
            picture: None,
        })
    }

    fn after(old: Option<&Entry>, result: Result<Answer<Content>, Failure>, now: i64) -> Entry {
        Entry::after("page https://a.example/".into(), old.cloned(), result, now)
    }

    fn answer(news: Option<Content>, lifetime: Option<i64>) -> Result<Answer<Content>, Failure> {
        Ok(Answer {
            news,
            terms: Terms {
                lifetime: lifetime.map(|it| Duration::from_secs(it.cast_unsigned())),
                ..Terms::default()
            },
        })
    }

    fn refused(status: u16, rest: Option<i64>) -> Result<Answer<Content>, Failure> {
        let status = reqwest::StatusCode::from_u16(status).unwrap();
        Err(Failure {
            error: Error::Status(status),
            rest: rest.map(|it| Duration::from_secs(it.cast_unsigned())),
        })
    }

    #[test]
    fn an_answer_counts_for_a_day_to_a_week() {
        for (said, counts) in [
            (None, DAY),
            (Some(0), DAY),
            (Some(3 * DAY), 3 * DAY),
            (Some(365 * DAY), 7 * DAY),
        ] {
            let entry = after(None, answer(Some(page("A")), said), NOW);
            assert_eq!(entry.until, NOW + counts, "{said:?}");
            assert_eq!(entry.age(NOW + counts - 1), Age::Fresh);
            assert_eq!(entry.age(NOW + counts), Age::Stale);
        }
    }

    #[test]
    fn failures_are_remembered_by_what_went_wrong() {
        for (result, rest) in [
            (Err(Error::Slow.into()), 5 * MINUTE),
            (refused(500, None), HOUR),
            (refused(503, Some(60)), HOUR),
            (refused(503, Some(5 * HOUR)), 5 * HOUR),
            (refused(429, Some(9 * DAY)), DAY),
            (refused(404, None), DAY),
            (Err(Error::Private.into()), DAY),
            (answer(Some(Content::Nothing), Some(7 * DAY)), DAY),
        ] {
            let told = format!("{result:?}");
            let entry = after(None, result, NOW);
            assert_eq!(entry.content, Content::Nothing, "{told}");
            assert_eq!(entry.age(NOW + rest - 1), Age::Fresh, "{told}");
            assert_eq!(entry.age(NOW + rest), Age::Spent, "{told}");
        }
    }

    #[test]
    fn the_old_answer_stays_for_a_month_while_there_is_no_new_one() {
        let old = after(None, answer(Some(page("A")), None), NOW);
        let later = NOW + 2 * DAY;
        for result in [refused(404, None), answer(Some(Content::Nothing), None)] {
            let kept = after(Some(&old), result, later);
            assert_eq!(kept.content, old.content);
            assert_eq!(kept.age(later + DAY - 1), Age::Fresh);
            assert_eq!(kept.age(later + DAY), Age::Stale);
            assert_eq!(kept.age(NOW + LAST), Age::Spent);
        }
        let late = after(Some(&old), refused(404, None), NOW + LAST);
        assert_eq!(late.content, Content::Nothing);

        let same = after(Some(&old), answer(None, None), later);
        assert_eq!(same.content, old.content);
        assert_eq!(same.age(later + LAST - 1), Age::Stale);
        let new = after(Some(&old), answer(Some(page("B")), None), later);
        assert_eq!(new.content, page("B"));
    }

    #[test]
    fn only_a_site_that_was_not_reached_is_unheard() {
        let old = after(None, answer(Some(page("A")), None), NOW);
        let lost = after(Some(&old), Err(Error::Slow.into()), NOW + 2 * DAY);
        assert!(lost.is_unheard && lost.content == old.content);
        for result in [answer(None, None), refused(500, None), refused(404, None)] {
            let heard = after(Some(&lost), result, NOW + 3 * DAY);
            assert!(!heard.is_unheard && heard.content == old.content);
        }
    }

    #[test]
    fn an_entry_from_the_future_is_asked_about_again() {
        let entry = after(None, answer(Some(page("A")), None), NOW + 365 * DAY);
        assert_eq!(entry.age(NOW), Age::Stale);
    }

    #[test]
    fn what_must_not_be_written_down_stays_so_when_it_did_not_change() {
        let mut secret = answer(Some(page("A")), None).unwrap();
        secret.terms.is_fleeting = true;
        let old = after(None, Ok(secret), NOW);
        assert!(old.is_fleeting);
        assert!(after(Some(&old), answer(None, None), NOW + DAY).is_fleeting);
        assert!(!after(Some(&old), answer(Some(page("B")), None), NOW + DAY).is_fleeting);
    }

    #[test]
    fn a_file_is_read_as_it_was_written_or_not_at_all() {
        let picture = Content::Picture(Packed {
            pixels: (800, 420),
            bytes: b"a\npicture\n".to_vec(),
        });
        for content in [page("Tides"), picture, Content::Nothing] {
            let entry = after(None, answer(Some(content), None), NOW);
            let file = entry.write().unwrap();
            assert_eq!(Entry::read(&file).as_ref(), Some(&entry));
            assert_eq!(Entry::read(&file[..file.len() - 1]), None);
            for at in [0, 5, 80, file.len() - 1] {
                let mut damaged = file.clone();
                damaged[at] ^= 1;
                assert_eq!(Entry::read(&damaged), None, "{at}");
            }
            let other = [b"2", &file[1..]].concat();
            assert_eq!(Entry::read(&other), None);
        }
        assert_eq!(Entry::read(b""), None);
    }
}
