//! Formats dates and times.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// The number of seconds in a day.
pub const DAY: i64 = 24 * 60 * 60;

/// The day a message was sent, in the system's time zone. The server can send
/// any number, so this is `None` for one that is not a valid time.
pub fn day(unix: i64) -> Option<Date> {
    zoned(unix).map(|time| time.date())
}

/// A fixed-width time for the compact chat column.
pub fn compact(unix: i64) -> String {
    zoned(unix).map_or_else(String::new, |time| time.strftime("%H:%M").to_string())
}

/// The time in the heading of a message: only the time if it is from the same
/// day as `now`, or else the day and the time.
pub fn moment(unix: i64, now: i64) -> String {
    match Day::of(unix, now) {
        Some(Day::Today) => clock(unix),
        Some(Day::Yesterday) => format!("Yesterday at {}", clock(unix)),
        Some(Day::Other(day)) => format!("{} {}", day.strftime("%-m/%-d/%Y"), clock(unix)),
        None => String::new(),
    }
}

/// The time for a sentence such as "3 new messages since …", with the day in
/// words unless it is the same day as `now`.
pub fn since(unix: i64, now: i64) -> String {
    match Day::of(unix, now) {
        Some(Day::Today) | None => moment(unix, now),
        Some(Day::Yesterday | Day::Other(_)) => {
            let day = day(unix).map(long).unwrap_or_default();
            format!("{} on {day}", clock(unix))
        }
    }
}

/// A short time for narrow places: the time if it is from the same day as
/// `now`, or else only the day.
pub fn short(unix: i64, now: i64) -> String {
    match Day::of(unix, now) {
        Some(Day::Today) => clock(unix),
        Some(Day::Yesterday) => "Yesterday".to_owned(),
        Some(Day::Other(day)) => day.strftime("%-m/%-d/%Y").to_string(),
        None => String::new(),
    }
}

/// The text of a date divider, such as "March 1, 2026".
pub fn date(unix: i64, now: i64) -> String {
    match Day::of(unix, now) {
        Some(Day::Today) => "Today".to_owned(),
        Some(Day::Yesterday) => "Yesterday".to_owned(),
        Some(Day::Other(day)) => long(day),
        None => String::new(),
    }
}

/// A date with the name of the month.
fn long(day: Date) -> String {
    day.strftime("%B %-d, %Y").to_string()
}

/// A day relative to the current one.
enum Day {
    Today,
    Yesterday,
    Other(Date),
}

impl Day {
    fn of(unix: i64, now: i64) -> Option<Self> {
        let (sent, today) = (day(unix)?, day(now)?);
        let yesterday = today.yesterday().ok();
        Some(if sent == today {
            Self::Today
        } else if Some(sent) == yesterday {
            Self::Yesterday
        } else {
            Self::Other(sent)
        })
    }
}

/// How long before `now` something happened, such as "19m ago".
pub fn ago(unix: i64, now: i64) -> String {
    let seconds = now.saturating_sub(unix).max(0);
    match (seconds / 60, seconds / 3_600, seconds / DAY) {
        (0, ..) => "just now".into(),
        (minutes, 0, _) => format!("{minutes}m ago"),
        (_, hours, 0) => format!("{hours}h ago"),
        (_, _, days) if days <= 30 => format!("{days}d ago"),
        _ => ">30d ago".into(),
    }
}

/// The current time, in Unix seconds. For `update` and subscriptions; a view
/// gets the time as an argument.
pub fn now() -> i64 {
    Timestamp::now().as_second()
}

fn zoned(unix: i64) -> Option<ZonedDateTime> {
    let time = Timestamp::from_second(unix).ok()?;
    Some(time.to_zoned_datetime(TimeZone::system()))
}

/// The time of day, such as "3:04 PM".
pub(super) fn clock(unix: i64) -> String {
    let time = zoned(unix);
    time.map_or_else(String::new, |time| time.strftime("%-I:%M %p").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Midday on a day in the system's time zone.
    fn noon(year: i16, month: i8, day: i8) -> i64 {
        let noon = jiff::civil::date(year, month, day).at(12, 5, 0, 0);
        let noon = noon.to_zoned_datetime(TimeZone::system()).unwrap();
        noon.timestamp().as_second()
    }

    #[test]
    fn compact_times_use_two_digits_and_a_24_hour_clock() {
        let midday = noon(2026, 3, 2);
        assert_eq!(compact(midday - 3_600 * 3), "09:05");
        assert_eq!(compact(midday + 3_600 * 7), "19:05");
    }

    #[test]
    fn an_older_message_says_which_day_it_is_from() {
        let now = noon(2026, 3, 2);
        let texts = |unix| [moment(unix, now), short(unix, now), date(unix, now)];
        assert_eq!(texts(now), ["12:05 PM", "12:05 PM", "Today"]);
        let yesterday = ["Yesterday at 12:05 PM", "Yesterday", "Yesterday"];
        assert_eq!(texts(noon(2026, 3, 1)), yesterday);
        let before = ["2/9/2026 12:05 PM", "2/9/2026", "February 9, 2026"];
        assert_eq!(texts(noon(2026, 2, 9)), before);
    }

    #[test]
    fn a_sentence_names_every_day_but_today() {
        let now = noon(2026, 5, 6);
        assert_eq!(since(now, now), "12:05 PM");
        assert_eq!(since(noon(2026, 5, 5), now), "12:05 PM on May 5, 2026");
        assert_eq!(since(noon(2025, 5, 4), now), "12:05 PM on May 4, 2025");
    }

    #[test]
    fn a_number_that_is_no_time_shows_none() {
        let now = noon(2026, 3, 2);
        for unix in [i64::MIN, i64::MAX, 1_u64.rotate_right(9).cast_signed()] {
            assert_eq!(moment(unix, now), "");
            assert_eq!(compact(unix), "");
            assert_eq!(short(unix, now), "");
            assert_eq!(date(unix, now), "");
            assert_eq!(day(unix), None);
            ago(unix, now);
        }
    }

    #[test]
    fn the_elapsed_time_shows_its_largest_unit() {
        for (seconds, words) in [
            (5, "just now"),
            (19 * 60 + 59, "19m ago"),
            (5 * 3_600, "5h ago"),
            (30 * DAY, "30d ago"),
            (31 * DAY, ">30d ago"),
        ] {
            assert_eq!(ago(1_000, 1_000 + seconds), words);
        }
    }
}
