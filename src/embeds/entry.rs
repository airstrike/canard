//! An entry of the preview cache: its content, how long it is valid, and its
//! file format.

use std::time::Duration;

use canard_client::site::{Answer, Failure, Page, Validator, caching};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::gallery::bitmap::Packed;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// An entry is fresh for at least this long and at most [`LONGEST`], even if
/// the site asks for another time.
const SHORTEST: i64 = DAY;
const LONGEST: i64 = 7 * DAY;
/// How long an entry can be shown after the site last confirmed it, while newer
/// visits fail.
pub const MAX_AGE: i64 = 30 * DAY;

/// The version of the file format. Files with another version are ignored.
const VERSION: u32 = 1;

/// The content at an address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Content {
    /// There is no preview, or the visit failed.
    Nothing,
    Page(Page),
    Picture(Packed),
}

/// The state of an entry at a given time. All times are in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Age {
    /// The entry is used without a visit to the site.
    Fresh,
    /// The entry is shown while the site is visited again.
    Stale,
    /// The entry can't be used any more.
    Expired,
}

/// The cached result of visits to an address.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub address: String,
    pub content: Content,
    /// When the site last sent or confirmed the content.
    confirmed: i64,
    /// When the site should be visited again.
    pub until: i64,
    #[serde(default)]
    validator: Validator,
    /// Whether the site doesn't allow saving it to disk.
    #[serde(skip)]
    pub is_temporary: bool,
    /// Whether the last visit didn't reach the site. Such an entry is only kept
    /// in memory. It takes precedence over the file on disk and doesn't change
    /// it.
    #[serde(skip)]
    pub is_unreachable: bool,
}

impl Entry {
    /// Create the entry after a visit at the time `now`. `old` is the entry
    /// from before the visit.
    pub fn after(
        address: String,
        old: Option<Self>,
        result: Result<Answer<Content>, Failure>,
        now: i64,
    ) -> Self {
        let old = old.filter(|old| old.is_usable(now));
        let (content, caching, was_temporary) = match (result, old) {
            (
                Ok(Answer {
                    content: None,
                    caching,
                }),
                Some(old),
            ) => (old.content, caching, old.is_temporary),
            (Ok(Answer { content, caching }), old) => {
                match (content.unwrap_or(Content::Nothing), old) {
                    // The site had a preview before, so this may be a temporary
                    // problem.
                    (Content::Nothing, Some(old)) => return old.delayed(now + DAY),
                    (Content::Nothing, None) => {
                        return Self {
                            is_temporary: caching.is_temporary,
                            ..Self::nothing(address, now, DAY)
                        };
                    }
                    (content, _) => (content, caching, false),
                }
            }
            (Err(failure), old) => {
                let pause = failure.delay.map_or(0, seconds);
                let is_unreachable = failure.is_unreachable();
                let pause = if is_unreachable {
                    5 * MINUTE
                } else if failure.is_passing() {
                    pause.clamp(HOUR, DAY)
                } else {
                    DAY
                };
                let entry = match old {
                    Some(old) => old.delayed(now + pause),
                    None => Self::nothing(address, now, pause),
                };
                return Self {
                    is_unreachable,
                    ..entry
                };
            }
        };
        let caching::Policy {
            lifetime,
            is_temporary,
            validator,
        } = caching;
        let lifetime = lifetime.map_or(SHORTEST, seconds);
        Self {
            address,
            content,
            confirmed: now,
            until: now + lifetime.clamp(SHORTEST, LONGEST),
            validator,
            is_temporary: is_temporary || was_temporary,
            is_unreachable: false,
        }
    }

    fn nothing(address: String, now: i64, pause: i64) -> Self {
        Self {
            address,
            content: Content::Nothing,
            confirmed: now,
            until: now + pause,
            validator: Validator::default(),
            is_temporary: false,
            is_unreachable: false,
        }
    }

    /// The same entry, with the next visit at a later time.
    fn delayed(self, until: i64) -> Self {
        Self {
            until,
            is_unreachable: false,
            ..self
        }
    }

    /// The state of the entry at the time `now`.
    pub fn age(&self, now: i64) -> Age {
        // `until` is never further away than [`LONGEST`], unless the clock was
        // set back.
        let is_fresh = now < self.until && self.until - now <= LONGEST;
        let is_nothing = self.content == Content::Nothing;
        match is_fresh {
            true if is_nothing || self.is_usable(now) => Age::Fresh,
            false if self.is_usable(now) => Age::Stale,
            _ => Age::Expired,
        }
    }

    /// Whether it has content that can still be shown.
    fn is_usable(&self, now: i64) -> bool {
        self.content != Content::Nothing && now < self.confirmed + MAX_AGE
    }

    /// The version to send to the site, so that it only responds with the
    /// content if that changed.
    pub fn validator(&self, now: i64) -> Validator {
        if self.is_usable(now) {
            self.validator.clone()
        } else {
            Validator::default()
        }
    }

    /// Convert to the file format: the version and a checksum on the first
    /// line, the entry as JSON on the second, and then the bytes of its image.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        let mut rest = serde_json::to_vec(self)?;
        rest.push(b'\n');
        if let Content::Picture(picture) = &self.content {
            rest.extend_from_slice(&picture.bytes);
        }
        Ok([start(&rest).as_bytes(), &rest].concat())
    }

    /// Read a file. `None` if it is damaged or has another version.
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

/// The first line of a file, where `rest` is everything after it.
fn start(rest: &[u8]) -> String {
    format!("{VERSION} {}\n", sum(rest))
}

/// Split at the first line break. Returns the first line and everything after
/// it.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = bytes.iter().position(|it| *it == b'\n')?;
    Some((&bytes[..end], &bytes[end + 1..]))
}

/// The SHA-256 of some bytes in hexadecimal, for checksums and file names.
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

    fn answer(content: Option<Content>, lifetime: Option<i64>) -> Result<Answer<Content>, Failure> {
        Ok(Answer {
            content,
            caching: caching::Policy {
                lifetime: lifetime.map(|it| Duration::from_secs(it.cast_unsigned())),
                ..caching::Policy::default()
            },
        })
    }

    fn refused(status: u16, pause: Option<i64>) -> Result<Answer<Content>, Failure> {
        let status = reqwest::StatusCode::from_u16(status).unwrap();
        Err(Failure {
            error: Error::Status(status),
            delay: pause.map(|it| Duration::from_secs(it.cast_unsigned())),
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
        for (result, pause) in [
            (Err(Error::Slow.into()), 5 * MINUTE),
            (refused(500, None), HOUR),
            (refused(503, Some(60)), HOUR),
            (refused(503, Some(5 * HOUR)), 5 * HOUR),
            (refused(429, Some(9 * DAY)), DAY),
            (refused(404, None), DAY),
            (Err(Error::Private.into()), DAY),
            (answer(Some(Content::Nothing), Some(7 * DAY)), DAY),
        ] {
            let name = format!("{result:?}");
            let entry = after(None, result, NOW);
            assert_eq!(entry.content, Content::Nothing, "{name}");
            assert_eq!(entry.age(NOW + pause - 1), Age::Fresh, "{name}");
            assert_eq!(entry.age(NOW + pause), Age::Expired, "{name}");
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
            assert_eq!(kept.age(NOW + MAX_AGE), Age::Expired);
        }
        let late = after(Some(&old), refused(404, None), NOW + MAX_AGE);
        assert_eq!(late.content, Content::Nothing);

        let same = after(Some(&old), answer(None, None), later);
        assert_eq!(same.content, old.content);
        assert_eq!(same.age(later + MAX_AGE - 1), Age::Stale);
        let new = after(Some(&old), answer(Some(page("B")), None), later);
        assert_eq!(new.content, page("B"));
    }

    #[test]
    fn only_a_site_that_did_not_respond_is_unreachable() {
        let old = after(None, answer(Some(page("A")), None), NOW);
        let lost = after(Some(&old), Err(Error::Slow.into()), NOW + 2 * DAY);
        assert!(lost.is_unreachable && lost.content == old.content);
        for result in [answer(None, None), refused(500, None), refused(404, None)] {
            let entry = after(Some(&lost), result, NOW + 3 * DAY);
            assert!(!entry.is_unreachable && entry.content == old.content);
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
        secret.caching.is_temporary = true;
        let old = after(None, Ok(secret), NOW);
        assert!(old.is_temporary);
        assert!(after(Some(&old), answer(None, None), NOW + DAY).is_temporary);
        assert!(!after(Some(&old), answer(Some(page("B")), None), NOW + DAY).is_temporary);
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
