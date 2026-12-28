//! The time of day a pane asked for its rows, for the note that says so
//! (ADR-220).
//!
//! The workspace has no crate that knows time zones, and the pane wants no
//! new one for a single line: the local time comes from the system's own
//! `date`, as the trace reads `ps`. Where that gives no time of day, the
//! time is said in UTC and named so, so it is never read as local.

use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// The system's `date`, by its fixed path: never one found on `PATH`.
const DATE: &str = "/bin/date";

/// The time of day now, as `HH:MM` on the machine's own clock, or as
/// `HH:MM UTC` where the system does not say.
pub fn now() -> String {
    local().unwrap_or_else(|| {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        utc(secs)
    })
}

/// The local time of day from the system's `date`; none where it did not
/// run or wrote anything else.
fn local() -> Option<String> {
    let out = Command::new(DATE)
        .arg("+%H:%M")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    time_of_day(text.trim()).map(str::to_string)
}

/// `text` where it is a time of day as `HH:MM`, and nothing else.
fn time_of_day(text: &str) -> Option<&str> {
    let (hours, minutes) = text.split_once(':')?;
    let two = |part: &str, below: u8| {
        part.len() == 2
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u8>().is_ok_and(|n| n < below)
    };
    (two(hours, 24) && two(minutes, 60)).then_some(text)
}

/// The time of day `secs` seconds after the Unix epoch, in UTC and named
/// so.
fn utc(secs: u64) -> String {
    let minutes = secs / 60;
    format!("{:02}:{:02} UTC", minutes / 60 % 24, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::{now, time_of_day, utc};

    #[test]
    fn only_a_time_of_day_is_taken_from_the_system() {
        for good in ["00:00", "09:14", "23:59"] {
            assert_eq!(time_of_day(good), Some(good));
        }
        for bad in [
            "", "9:14", "24:00", "09:60", "09:14:07", "09-14", "ab:cd", "09:14 ", "+9:14", "09:１4",
        ] {
            assert_eq!(time_of_day(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_time_without_a_system_clock_is_named_utc() {
        assert_eq!(utc(0), "00:00 UTC");
        assert_eq!(utc(9 * 3600 + 14 * 60 + 59), "09:14 UTC");
        assert_eq!(utc(86_400 + 23 * 3600 + 59 * 60), "23:59 UTC");
    }

    #[test]
    fn now_is_a_time_of_day() {
        let now = now();
        let time = now.strip_suffix(" UTC").unwrap_or(&now);
        assert_eq!(time_of_day(time), Some(time), "{now:?}");
    }
}
