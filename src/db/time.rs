//! Moments and days. A moment is kept in UTC; a day is the one the clock on
//! the wall says.

use anyhow::{Context, Result};

/// The day a task sleeps until, if it is still asleep today. A day that
/// has come is the same as no day: nothing has to wake a task on time.
pub fn asleep_until(snoozed_until: Option<String>, today: &str) -> Option<String> {
    snoozed_until.filter(|day| day.as_str() > today)
}

/// The day a task came back from sleep, while that is today or yesterday.
///
/// Nothing wakes a task: its day comes, and from then on it reads like any
/// other. For two days it is said to be back, so that what returns is not
/// lost among what was there all along. A task woken by hand has no day
/// left to say: whoever woke it knows.
pub fn woke_on(snoozed_until: Option<&str>, today: &str) -> Option<String> {
    let day = snoozed_until?;
    let yesterday = today.parse::<jiff::civil::Date>().ok()?.yesterday().ok()?.to_string();
    (day <= today && day >= yesterday.as_str()).then(|| day.to_string())
}

/// Timestamps are stored as UTC in RFC 3339, which sorts as text.
pub fn now() -> String {
    stamp(jiff::Timestamp::now())
}

/// A moment to the second, cut down rather than rounded: a moment is never
/// stamped later than it happened. Git keeps a commit's time the same way,
/// and a sitting rounded half a second up began after a commit made in its
/// first second - which then belonged to no sitting at all. Found by CI on
/// a runner fast enough to commit within that half second.
pub(super) fn stamp(at: jiff::Timestamp) -> String {
    jiff::Timestamp::from_second(at.as_second())
        .map(|t| t.to_string())
        .unwrap_or_else(|_| at.to_string())
}

/// Today, as a hub dates its lines: `2026-09-08`.
///
/// The owner's today, by the machine's clock, where the moments in the record
/// stay in UTC. A person says "due tomorrow" in the evening of their own day:
/// counted from UTC, three hours west of it, that was the day after.
pub fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

/// The day a moment of the record fell on for the person who reads it, by the
/// machine's clock.
///
/// The record keeps its moments in UTC, and a day cut out of one is another
/// day: three hours west of it, an evening's work was dated tomorrow. A day
/// that was written down without an hour is kept as its midnight, and is that
/// day wherever it is read.
pub fn day_of(moment: &str) -> String {
    let bare = || moment.split(['T', ' ']).next().unwrap_or(moment).to_string();
    if moment.ends_with("T00:00:00Z") {
        return bare();
    }
    match moment.parse::<jiff::Timestamp>() {
        Ok(at) => at.to_zoned_datetime(jiff::tz::TimeZone::system()).date().to_string(),
        Err(_) => bare(),
    }
}

/// The day `days` before today.
pub fn day_before(days: i64) -> String {
    let today = jiff::ZonedDateTime::now().date();
    today.saturating_sub(jiff::Span::new().days(days)).to_string()
}

/// Whether a day has gone by. The day itself is not past: a question due
/// today can still be answered on time.
pub fn is_past(day: &str, today: &str) -> bool {
    day < today
}

/// Reads a day the way a person writes one: `2026-09-25`, or `today`,
/// `tomorrow`, `+3d`, `friday` - the last meaning the coming one, today
/// included. Kept to days: a question is due on a day, not at an hour.
///
/// A span from today is spelt as kasl spells how long an issue sleeps -
/// `3d`, `2w` - with or without the `+`, so that putting a ticket to sleep
/// and putting its card to sleep take the same words.
pub fn parse_day(text: &str, today: &str) -> Result<String> {
    let base: jiff::civil::Date = today.parse().with_context(|| format!("{today:?} is not a day"))?;
    let word = text.trim().to_ascii_lowercase();
    let day = match word.as_str() {
        "today" => base,
        "tomorrow" => base.tomorrow()?,
        _ if word.starts_with('+') || word.starts_with(|c: char| c.is_ascii_digit()) && !word.contains('-') => {
            base.checked_add(jiff::Span::new().days(days_in_span(&word, text)?))?
        }
        _ => match weekday(&word) {
            Some(wanted) => {
                let ahead = (wanted.to_monday_zero_offset() - base.weekday().to_monday_zero_offset()).rem_euclid(7);
                base.checked_add(jiff::Span::new().days(i64::from(ahead)))?
            }
            None => word
                .parse()
                .map_err(|_| anyhow::anyhow!("{text:?} is not a day; write it as 2026-09-25, today, tomorrow, +3d, 2w or a weekday"))?,
        },
    };
    Ok(day.to_string())
}

/// Reads the day a reading of the record starts from: `2026-11-06`, or a
/// span back from today - `30d`, `4w`, a bare `30` - or `today`.
///
/// A span is what a ritual can write once and mean every month ("the
/// project's findings of the last thirty days"); a day is what a person
/// copies out of a release note.
pub fn parse_since(text: &str, today: &str) -> Result<String> {
    let base: jiff::civil::Date = today.parse().with_context(|| format!("{today:?} is not a day"))?;
    let word = text.trim().to_ascii_lowercase();
    let wrong = || anyhow::anyhow!("{text:?} is not a day to read from; write it as 2026-11-06, 30d, 4w or today");
    let day = match word.as_str() {
        "today" => base,
        _ if word.starts_with(|c: char| c.is_ascii_digit()) && !word.contains('-') => {
            base.checked_sub(jiff::Span::new().days(days_in_span(&word, text).map_err(|_| wrong())?))?
        }
        _ => word.parse().map_err(|_| wrong())?,
    };
    Ok(day.to_string())
}

/// The days in a span such as `+3d`, `3d`, `3` or `2w`.
fn days_in_span(word: &str, text: &str) -> Result<i64> {
    let bare = word.trim_start_matches('+');
    let (digits, per) = match bare.strip_suffix('w') {
        Some(digits) => (digits, 7),
        None => (bare.strip_suffix('d').unwrap_or(bare), 1),
    };
    let n: i64 = digits
        .parse()
        .ok()
        .filter(|n| *n >= 0)
        .with_context(|| format!("{text:?} is not a number of days; write it as +3d or 2w"))?;
    Ok(n * per)
}

fn weekday(word: &str) -> Option<jiff::civil::Weekday> {
    use jiff::civil::Weekday::*;
    Some(match word {
        "monday" | "mon" => Monday,
        "tuesday" | "tue" => Tuesday,
        "wednesday" | "wed" => Wednesday,
        "thursday" | "thu" => Thursday,
        "friday" | "fri" => Friday,
        "saturday" | "sat" => Saturday,
        "sunday" | "sun" => Sunday,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{is_past, parse_day, parse_since, stamp, woke_on};

    /// Back on the day the sleep ends and the day after, across a month and
    /// a year; not before, not later, and not without a day.
    #[test]
    fn a_task_is_back_from_sleep_on_its_day_and_the_next() {
        assert_eq!(woke_on(Some("2026-03-01"), "2026-03-01").as_deref(), Some("2026-03-01"));
        assert_eq!(woke_on(Some("2026-02-28"), "2026-03-01").as_deref(), Some("2026-02-28"));
        assert_eq!(woke_on(Some("2025-12-31"), "2026-01-01").as_deref(), Some("2025-12-31"));
        assert_eq!(woke_on(Some("2026-02-27"), "2026-03-01"), None, "two days on it is not news");
        assert_eq!(woke_on(Some("2026-03-02"), "2026-03-01"), None, "still asleep");
        assert_eq!(woke_on(None, "2026-03-01"), None);
    }

    #[test]
    fn a_moment_is_stamped_no_later_than_it_happened() {
        let late_in_a_second: jiff::Timestamp = "2026-10-07T13:28:14.9Z".parse().unwrap();
        assert_eq!(stamp(late_in_a_second), "2026-10-07T13:28:14Z");
        let on_the_second: jiff::Timestamp = "2026-10-07T13:28:14Z".parse().unwrap();
        assert_eq!(stamp(on_the_second), "2026-10-07T13:28:14Z");
    }

    #[test]
    fn a_day_is_read_the_way_a_person_writes_it() {
        // 2026-09-22 is a Tuesday.
        let today = "2026-09-22";
        assert_eq!(parse_day("2026-09-25", today).unwrap(), "2026-09-25");
        assert_eq!(parse_day("today", today).unwrap(), "2026-09-22");
        assert_eq!(parse_day("tomorrow", today).unwrap(), "2026-09-23");
        assert_eq!(parse_day("+3d", today).unwrap(), "2026-09-25");
        assert_eq!(parse_day("Friday", today).unwrap(), "2026-09-25");
        // The coming Tuesday is today, not a week away: "due Tuesday" said on
        // a Tuesday means today.
        assert_eq!(parse_day("tue", today).unwrap(), "2026-09-22");
        assert_eq!(parse_day("monday", today).unwrap(), "2026-09-28");
        assert!(parse_day("soon", today).is_err());
        // The spans kasl sleeps an issue for.
        assert_eq!(parse_day("3d", today).unwrap(), "2026-09-25");
        assert_eq!(parse_day("2w", today).unwrap(), "2026-10-06");
        assert_eq!(parse_day("+1w", today).unwrap(), "2026-09-29");
        assert!(parse_day("3x", today).is_err());
        assert!(parse_day("2026-02-30", today).is_err());
    }

    #[test]
    fn a_reading_starts_from_a_day_or_a_span_back() {
        let today = "2026-12-06";
        assert_eq!(parse_since("2026-11-06", today).unwrap(), "2026-11-06");
        assert_eq!(parse_since("today", today).unwrap(), "2026-12-06");
        // A span counts back, where a question's due day counts forward.
        assert_eq!(parse_since("30d", today).unwrap(), "2026-11-06");
        assert_eq!(parse_since("4w", today).unwrap(), "2026-11-08");
        assert_eq!(parse_since("30", today).unwrap(), "2026-11-06");
        assert_eq!(parse_since("0d", today).unwrap(), "2026-12-06");
        // Forward words have no meaning for a reading of what happened.
        for wrong in ["tomorrow", "+3d", "friday", "3x", "2026-02-30", "last month", ""] {
            let err = parse_since(wrong, today).unwrap_err().to_string();
            assert!(err.contains("30d"), "{wrong:?}: {err}");
        }
    }

    #[test]
    fn the_day_itself_is_not_past() {
        assert!(!is_past("2026-09-22", "2026-09-22"));
        assert!(is_past("2026-09-21", "2026-09-22"));
        assert!(!is_past("2026-09-23", "2026-09-22"));
    }
}
