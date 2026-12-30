//! Texts for numbers, times, and paths.

use std::{
    path::{MAIN_SEPARATOR, Path},
    time::{SystemTime, UNIX_EPOCH},
};

use jiff::{Timestamp, tz::TimeZone};
use pumice_core::Signer;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Older events show their date instead of their age.
const DATE_AFTER: i64 = 7 * DAY;

/// Returns the current time in seconds since 1970.
pub fn now() -> i64 {
    Timestamp::now().as_second()
}

/// Returns the seconds between 1970 and a time.
pub fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |distance| distance.as_secs() as i64)
}

/// Returns the time of the day, such as "14:05".
pub fn time_of_day(time: i64) -> String {
    date_with("%H:%M", time, &TimeZone::system())
}

/// Describes a time by its distance from now, such as "5 min" or "12 Mar 2025".
pub fn age(time: i64, now: i64) -> String {
    age_in(time, now, &TimeZone::system())
}

fn age_in(time: i64, now: i64, zone: &TimeZone) -> String {
    let distance = now - time;
    match distance {
        // The clocks of two computers can differ.
        i64::MIN..MINUTE if distance > -DAY => "now".to_owned(),
        MINUTE..HOUR => format!("{} min", distance / MINUTE),
        HOUR..DAY => format!("{} h", distance / HOUR),
        DAY..DATE_AFTER => count((distance / DAY) as usize, "day"),
        _ => {
            let year = |time| date_with("%Y", time, zone);
            let format = if year(time) == year(now) {
                "%-d %b"
            } else {
                "%-d %b %Y"
            };
            date_with(format, time, zone)
        }
    }
}

/// Returns the complete date and time, such as "12 March 2026, 14:05".
pub fn date_time(time: i64) -> String {
    date_with("%-d %B %Y, %H:%M", time, &TimeZone::system())
}

fn date_with(format: &str, time: i64, zone: &TimeZone) -> String {
    Timestamp::from_second(time)
        .map(|time| {
            time.to_zoned_datetime(zone.clone())
                .strftime(format)
                .to_string()
        })
        .unwrap_or_default()
}

/// Returns a number with its noun, such as "1 file" or "2 files".
pub fn count(number: usize, noun: &str) -> String {
    let digits = digits(number);
    match (number, noun.strip_suffix('y')) {
        (1, _) => format!("{digits} {noun}"),
        // A vowel before the last letter keeps the letter, as in "days".
        (_, Some(stem)) if !stem.ends_with(['a', 'e', 'o', 'u']) => format!("{digits} {stem}ies"),
        _ => format!("{digits} {noun}s"),
    }
}

/// Returns a number with a separator between the thousands.
pub fn digits(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns a path with `~` instead of the home folder.
pub fn path(path: &Path) -> String {
    std::env::home_dir()
        .and_then(|home| {
            let rest = path.strip_prefix(home).ok()?;
            Some(if rest.as_os_str().is_empty() {
                "~".to_owned()
            } else {
                format!("~{MAIN_SEPARATOR}{}", rest.display())
            })
        })
        .unwrap_or_else(|| path.display().to_string())
}

/// Describes who signed a program.
pub fn signer(signer: &Signer) -> String {
    match signer {
        Signer::Apple => "Apple, as a part of macOS".to_owned(),
        Signer::Developer {
            name,
            team: Some(team),
        } => format!("{name} ({team})"),
        Signer::Developer { name, team: None } => name.clone(),
        Signer::AdHoc => "No identity. The program was built on a Mac".to_owned(),
        Signer::Unsigned => "Not signed".to_owned(),
        Signer::Unknown => "Not available".to_owned(),
    }
}

/// Returns the last part of a path.
pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 31 December 2026, 12:00 UTC.
    const NOW: i64 = 1_798_718_400;

    fn age_utc(distance: i64) -> String {
        age_in(NOW - distance, NOW, &TimeZone::UTC)
    }

    #[test]
    fn recent_times_are_distances() {
        assert_eq!(age_utc(0), "now");
        assert_eq!(age_utc(59), "now");
        assert_eq!(age_utc(-30), "now");
        assert_eq!(age_utc(MINUTE), "1 min");
        assert_eq!(age_utc(HOUR - 1), "59 min");
        assert_eq!(age_utc(DAY - 1), "23 h");
        assert_eq!(age_utc(DAY), "1 day");
        assert_eq!(age_utc(6 * DAY), "6 days");
    }

    #[test]
    fn earlier_times_are_dates() {
        assert_eq!(age_utc(DATE_AFTER), "24 Dec");
        assert_eq!(age_utc(400 * DAY), "26 Nov 2025");
        assert_eq!(age_utc(-2 * DAY), "2 Jan 2027");
    }

    #[test]
    fn numbers_have_a_noun() {
        assert_eq!(count(0, "file"), "0 files");
        assert_eq!(count(1, "file"), "1 file");
        assert_eq!(count(12_345, "file"), "12,345 files");
        assert_eq!(count(2, "entry"), "2 entries");
        assert_eq!(count(3, "day"), "3 days");
    }

    #[test]
    fn digits_have_separators() {
        assert_eq!(digits(999), "999");
        assert_eq!(digits(1_000), "1,000");
        assert_eq!(digits(1_234_567), "1,234,567");
    }

    #[test]
    fn the_home_folder_is_short() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(path(&home), "~");
        assert_eq!(path(&home.join("work/app")), "~/work/app");
        assert_eq!(path(Path::new("/tmp")), "/tmp");
    }
}
