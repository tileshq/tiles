//! Readable periods under a plot (ADR-164): ISO 8601 dates and times as
//! short dates or times, and a long run of them, or of whole numbers such
//! as epochs, thinned to round steps that fit the plot's width.

/// The month names a short date writes.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Seconds in a day.
const DAY: i64 = 86_400;

/// A label under the plot at its x, with, for a time on a run over several
/// days, its day and that day's date: the label is written as the date
/// where it is the first drawn on its day.
pub(super) type Tick = (String, f32, Option<(i64, String)>);

/// One ISO 8601 date or date and time, as written: its offset is not
/// applied, so the card shows the clock time the data gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    year: i64,
    month: usize,
    day: i64,
    /// Seconds since midnight, `None` for a date alone.
    clock: Option<i64>,
}

impl Stamp {
    /// Days since 1970-01-01 (Howard Hinnant's days from civil).
    fn days(self) -> i64 {
        let m = i64::try_from(self.month).unwrap_or(1);
        let y = if m <= 2 { self.year - 1 } else { self.year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + self.day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Seconds since 1970-01-01 00:00 at the written clock time.
    fn seconds(self) -> i64 {
        self.days() * DAY + self.clock.unwrap_or(0)
    }

    /// `21 Dec`, or `21 Dec 26` with the year.
    fn date(self, year: bool) -> String {
        let name = MONTHS[self.month - 1];
        if year {
            format!("{} {name} {:02}", self.day, self.year.rem_euclid(100))
        } else {
            format!("{} {name}", self.day)
        }
    }

    /// `09:30`, or `09:30:15` with seconds.
    fn time(self, seconds: bool) -> String {
        let c = self.clock.unwrap_or(0);
        if seconds {
            format!("{:02}:{:02}:{:02}", c / 3600, c / 60 % 60, c % 60)
        } else {
            format!("{:02}:{:02}", c / 3600, c / 60 % 60)
        }
    }
}

/// Reads `YYYY-MM-DD`, optionally followed by `T` or a space, `HH:MM`,
/// `:SS`, a fraction, and `Z` or an offset such as `+01:00`.
fn stamp(label: &str) -> Option<Stamp> {
    stamped(label).map(|(s, _)| s)
}

/// [`stamp`], with the offset from UTC in seconds its `Z` or `+hh:mm`
/// gives, `None` where it gives none.
fn stamped(label: &str) -> Option<(Stamp, Option<i64>)> {
    let b = label.as_bytes();
    let digits = |from: usize, n: usize| -> Option<i64> {
        let part = b.get(from..from + n)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| part.iter().fold(0, |v, d| v * 10 + i64::from(d - b'0')))
    };
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (year, month, day) = (digits(0, 4)?, digits(5, 2)?, digits(8, 2)?);
    let month = usize::try_from(month)
        .ok()
        .filter(|m| (1..=12).contains(m))?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=days_in[month - 1]).contains(&day) {
        return None;
    }
    if b.len() == 10 {
        return Some((
            Stamp {
                year,
                month,
                day,
                clock: None,
            },
            None,
        ));
    }
    if !matches!(b[10], b'T' | b' ') || b.get(13) != Some(&b':') {
        return None;
    }
    let (hour, minute) = (digits(11, 2)?, digits(14, 2)?);
    let mut at = 16;
    let mut second = 0;
    if b.get(at) == Some(&b':') {
        second = digits(at + 1, 2)?;
        at += 3;
        if b.get(at) == Some(&b'.') {
            at += 1;
            let start = at;
            while b.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            if at == start {
                return None;
            }
        }
    }
    let offset = offset(&b[at..]).ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some((
        Stamp {
            year,
            month,
            day,
            clock: Some(hour * 3600 + minute * 60 + second),
        },
        offset,
    ))
}

/// A stamp's zone, `Z` or an offset such as `+01:00`, `+0100` or `+01`,
/// as its offset from UTC in seconds, `None` where none is written; `Err`
/// for text that is no zone.
fn offset(zone: &[u8]) -> Result<Option<i64>, ()> {
    let digit = |i: usize| {
        zone.get(i)
            .filter(|c| c.is_ascii_digit())
            .map(|c| i64::from(c - b'0'))
    };
    let two = |i: usize| Ok(digit(i).ok_or(())? * 10 + digit(i + 1).ok_or(())?);
    match zone {
        [] => Ok(None),
        [b'Z' | b'z'] => Ok(Some(0)),
        [sign @ (b'+' | b'-'), ..] => {
            let minutes = match zone.len() {
                3 => 0,
                5 => two(3)?,
                6 if zone[3] == b':' || zone[3].is_ascii_digit() => two(4)?,
                _ => return Err(()),
            };
            let east = two(1)? * 3600 + minutes * 60;
            Ok(Some(if *sign == b'-' { -east } else { east }))
        }
        _ => Err(()),
    }
}

/// How a run of stamps is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// Dates alone: every stamp is a date or falls at midnight, or each
    /// falls on a day of its own.
    Dates { year: bool },
    /// Clock times alone: every stamp falls on one day.
    Times { seconds: bool },
    /// Times over several days: a time, and a date for the first drawn on
    /// each day.
    DayTimes { seconds: bool },
}

impl Shown {
    fn of(stamps: &[Stamp]) -> Self {
        let first = stamps[0];
        let seconds = stamps.iter().any(|s| s.clock.unwrap_or(0) % 60 != 0);
        let mut days: Vec<i64> = stamps.iter().map(|s| s.days()).collect();
        days.sort_unstable();
        days.dedup();
        if stamps.iter().all(|s| s.clock.unwrap_or(0) == 0)
            || (days.len() > 1 && days.len() == stamps.len())
        {
            Shown::Dates {
                year: stamps.iter().any(|s| s.year != first.year),
            }
        } else if days.len() == 1 {
            Shown::Times { seconds }
        } else {
            Shown::DayTimes { seconds }
        }
    }

    /// The label of `s`, when the kept ticks fall `step` seconds apart. A
    /// stamp off the step's whole minutes, such as a first or last label
    /// kept beside the round ticks, keeps its own seconds.
    fn write(self, s: Stamp, step: i64) -> String {
        match self {
            Shown::Dates { year } => s.date(year),
            Shown::Times { seconds } | Shown::DayTimes { seconds } => {
                s.time(seconds && (step % 60 != 0 || s.clock.unwrap_or(0) % 60 != 0))
            }
        }
    }
}

/// The steps a tick may keep, in seconds: round clock steps, days, and
/// weeks from a Monday; past these, months ([`MONTH_STEPS`]).
const TIME_STEPS: [i64; 21] = [
    1,
    2,
    5,
    10,
    15,
    30,
    60,
    120,
    300,
    600,
    900,
    1800,
    3600,
    7200,
    3 * 3600,
    6 * 3600,
    12 * 3600,
    DAY,
    2 * DAY,
    7 * DAY,
    14 * DAY,
];

/// The months a tick may keep, at the first stamp of each, past two weeks.
const MONTH_STEPS: [i64; 5] = [1, 2, 3, 6, 12];

/// The months a tick may keep past a year: two, five and ten years, from a
/// year they divide.
const YEAR_STEPS: [i64; 3] = [24, 60, 120];

/// A tick step: whole seconds, or whole months at the first stamp of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Seconds(i64),
    Months(i64),
}

impl Step {
    /// Whether a tick at `s`, after `prev`, falls on the step: a week
    /// from a Monday, a month at the run's first stamp in it (a run's first
    /// stamp only at midnight on the 1st), every n-th month from January.
    fn holds(self, s: Stamp, prev: Option<Stamp>) -> bool {
        match self {
            // 1970-01-01 was a Thursday: three days on is a Monday's offset.
            Step::Seconds(n) if n % (7 * DAY) == 0 => (s.seconds() + 3 * DAY).rem_euclid(n) == 0,
            Step::Seconds(n) => s.seconds().rem_euclid(n) == 0,
            Step::Months(n) => {
                let starts = prev.map_or(s.day == 1 && s.clock.unwrap_or(0) == 0, |p| {
                    (p.year, p.month) != (s.year, s.month)
                });
                starts && (s.year * 12 + i64::try_from(s.month).unwrap_or(1) - 1).rem_euclid(n) == 0
            }
        }
    }

    /// The label of `s` on this step: a month as `Jan 26`.
    fn write(self, shown: Shown, s: Stamp) -> String {
        match self {
            Step::Seconds(n) => shown.write(s, n),
            Step::Months(_) => format!("{} {:02}", MONTHS[s.month - 1], s.year.rem_euclid(100)),
        }
    }
}

/// The round steps a run of whole numbers may keep, smallest first: 1, 2,
/// 2.5 and 5 times a power of ten, 2.5 from 25 up.
fn number_steps() -> impl Iterator<Item = i64> {
    (0..16).flat_map(|p| {
        let b = 10_i64.pow(p);
        [
            Some(b),
            Some(2 * b),
            (p > 0).then(|| 25 * b / 10),
            Some(5 * b),
        ]
        .into_iter()
        .flatten()
    })
}

/// The periods under a plot as they are best read: ISO dates and times
/// written short, and, `thin`, a run too long for the plot's width kept at
/// a round step (a calendar step for times, or a clock step from the first
/// where none suits, as `times` says; 1, 2, 2.5 or 5 times a power of ten
/// for whole numbers) of at most `ticks` labels. `fits` says how
/// many labels as wide as the widest given fit across the plot; a run
/// that fits keeps every label. `None` when the labels are neither dates
/// nor whole numbers, are already read best as given, or are whole
/// numbers no round step lands on two of.
pub(super) fn readable(
    labels: &[(String, f32)],
    thin: bool,
    fits: impl Fn(&[String]) -> usize,
    ticks: usize,
) -> Option<Vec<Tick>> {
    if labels.is_empty() {
        return None;
    }
    if let Some(stamps) = labels
        .iter()
        .map(|(l, _)| stamp(l))
        .collect::<Option<Vec<_>>>()
    {
        return Some(times(labels, &stamps, thin, fits, ticks));
    }
    if !thin {
        return None;
    }
    let numbers: Vec<i64> = labels
        .iter()
        .map(|(l, _)| {
            let t = l.trim();
            (!t.is_empty()
                && t.len() <= 15
                && t.trim_start_matches('-')
                    .bytes()
                    .all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
        })
        .collect::<Option<_>>()?;
    let all: Vec<String> = labels.iter().map(|(l, _)| l.clone()).collect();
    let room = fits(&all);
    if labels.len() <= room {
        return None;
    }
    let room = room.min(ticks);
    let on = number_steps()
        .map(|step| on(numbers.len(), |i| numbers[i].rem_euclid(step) == 0))
        .find(|on| (2..=room).contains(&on.len()))?;
    Some(
        keep(labels, &on, room)
            .into_iter()
            .map(|i| (labels[i].0.clone(), labels[i].1, None))
            .collect(),
    )
}

/// The indexes below `n` that `holds`.
fn on(n: usize, holds: impl Fn(usize) -> bool) -> Vec<usize> {
    (0..n).filter(|&i| holds(i)).collect()
}

/// The indexes at `on`, and the first and the last label's too where
/// `room` holds one more and it sits at least half a step before the first
/// of those, or after the last.
fn keep(labels: &[(String, f32)], on: &[usize], room: usize) -> Vec<usize> {
    let end = labels.len() - 1;
    let apart = |a: usize, b: usize| (labels[b].1 - labels[a].1).abs();
    let lead = on.len() < room
        && match on {
            [] => true,
            [first] => *first > 0,
            [first, second, ..] => {
                *first > 0 && apart(0, *first) + 0.5 >= apart(*first, *second) / 2.0
            }
        };
    let trail = on.len() + usize::from(lead) < room
        && match on {
            [] => end > 0,
            [last] => *last < end,
            [.., before, last] => {
                *last < end && apart(*last, end) + 0.5 >= apart(*before, *last) / 2.0
            }
        };
    let mut out = Vec::with_capacity(on.len() + 2);
    if lead {
        out.push(0);
    }
    out.extend_from_slice(on);
    if trail {
        out.push(end);
    }
    out
}

/// A run of stamps written short, and, `thin`, a run too long for the
/// plot kept at the smallest calendar step that lands on at least two of
/// them and no more than fit, nor than `ticks`: a round clock step, a day,
/// a week from a Monday, or months or years from January; else a clock
/// step of whole minutes counted from the first; else every stamp, for the
/// check under the plot to thin. Where the run's gaps between two stamps
/// are not all whole multiples of its smallest, a step of seconds shorter
/// than that gap is not tried: it lands on them unevenly, as a fortnight
/// from a Monday does on the first of each month.
fn times(
    labels: &[(String, f32)],
    stamps: &[Stamp],
    thin: bool,
    fits: impl Fn(&[String]) -> usize,
    ticks: usize,
) -> Vec<Tick> {
    let shown = Shown::of(stamps);
    // A run written as dates keeps its ticks by day, whatever their clock.
    let stamps: Vec<Stamp> = stamps
        .iter()
        .map(|s| match shown {
            Shown::Dates { .. } => Stamp { clock: None, ..*s },
            _ => *s,
        })
        .collect();
    let text = |kept: &[usize], step: Step| -> Vec<Tick> {
        kept.iter()
            .map(|&i| {
                let s = stamps[i];
                let day = matches!((shown, step), (Shown::DayTimes { .. }, Step::Seconds(_)))
                    .then(|| (s.days(), s.date(false)));
                (step.write(shown, s), labels[i].1, day)
            })
            .collect()
    };
    let every = text(&(0..stamps.len()).collect::<Vec<_>>(), Step::Seconds(1));
    if !thin {
        return every;
    }
    let all: Vec<String> = every
        .iter()
        .flat_map(|(l, _, day)| std::iter::once(l).chain(day.as_ref().map(|d| &d.1)))
        .cloned()
        .collect();
    let room = fits(&all);
    if labels.len() <= room {
        return every;
    }
    let room = room.min(ticks);
    // Clock times that no round step suits, such as each hour at half past
    // or quarter hours whose round steps jump from more ticks than fit to
    // one, keep a clock step of whole minutes counted from the first time,
    // so the times drawn are still evenly apart. Dates, whole days apart,
    // land on every such step, so it never thins them.
    let first = stamps[0].seconds();
    let gaps: Vec<i64> = stamps
        .windows(2)
        .map(|w| (w[1].seconds() - w[0].seconds()).abs())
        .collect();
    let least = gaps.iter().copied().min().unwrap_or(0);
    let gap = if least > 0 && gaps.iter().any(|g| g % least != 0) {
        least
    } else {
        0
    };
    let from_first = TIME_STEPS
        .into_iter()
        .filter(|n| n % 60 == 0 && *n < DAY)
        .map(|n| (Step::Seconds(n), Some(first)));
    let steps = TIME_STEPS
        .into_iter()
        .map(Step::Seconds)
        .chain(MONTH_STEPS.into_iter().chain(YEAR_STEPS).map(Step::Months))
        .map(|step| (step, None))
        .chain(from_first)
        .filter(|(step, _)| !matches!(step, Step::Seconds(n) if *n < gap));
    for (step, from) in steps {
        let on = on(stamps.len(), |i| match (step, from) {
            (Step::Seconds(n), Some(first)) => (stamps[i].seconds() - first).rem_euclid(n) == 0,
            _ => step.holds(stamps[i], i.checked_sub(1).map(|p| stamps[p])),
        });
        if (2..=room).contains(&on.len()) {
            let mut kept = keep(labels, &on, room);
            if let Step::Months(_) = step {
                kept.dedup_by_key(|i| (stamps[*i].year, stamps[*i].month));
            }
            return text(&kept, step);
        }
    }
    every
}

impl Stamp {
    /// The stamp `seconds` after 1970-01-01 00:00, with a clock unless it
    /// falls at midnight and `clock` is false (Howard Hinnant's civil from
    /// days).
    fn at(seconds: i64, clock: bool) -> Self {
        let (days, secs) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Stamp {
            year,
            month: usize::try_from(month).unwrap_or(1),
            day,
            clock: (clock || secs != 0).then_some(secs),
        }
    }
}

/// An ISO 8601 date or time as seconds since 1970-01-01 00:00 at the
/// clock time written, whether it gives a clock time, and the offset from
/// UTC in seconds it gives, if any.
pub(super) fn instant(label: &str) -> Option<(i64, bool, Option<i64>)> {
    stamped(label.trim()).map(|(s, offset)| (s.seconds(), s.clock.is_some(), offset))
}

/// The instant `seconds` written short: `22 Dec`, or `22 Dec 09:30` when
/// it falls off midnight.
pub(super) fn written(seconds: i64) -> String {
    let s = Stamp::at(seconds, false);
    match s.clock {
        Some(_) => format!("{} {}", s.date(false), s.time(false)),
        None => s.date(false),
    }
}

/// Ticks on a continuous time axis from `lo` to `hi`, in seconds since
/// 1970: the smallest round step (a clock step, a day, a week from a
/// Monday, or months or years from a month's first day) that puts at
/// least two and at most `most` ticks in the span, with as many as `fits`
/// says fit across the plot, each written as [`readable`] writes a run of
/// stamps.
/// A span of dates alone (`clock` false) steps by a day or more. Empty
/// when no step fits.
pub(super) fn time_ticks(
    lo: i64,
    hi: i64,
    clock: bool,
    most: usize,
    fits: impl Fn(&[String]) -> usize,
) -> Vec<(i64, String)> {
    let steps = TIME_STEPS
        .into_iter()
        .filter(|s| clock || *s >= DAY)
        .map(Step::Seconds)
        .chain(MONTH_STEPS.into_iter().chain(YEAR_STEPS).map(Step::Months));
    for step in steps {
        let at: Vec<i64> = match step {
            Step::Seconds(n) => {
                // Weeks start on a Monday (1970-01-01 was a Thursday), and
                // a step of days from the span's first whole day.
                let first = if n % (7 * DAY) == 0 {
                    let f = (lo + 3 * DAY).div_euclid(n) * n - 3 * DAY;
                    if f < lo { f + n } else { f }
                } else if n > DAY {
                    (lo + DAY - 1).div_euclid(DAY) * DAY
                } else {
                    let f = lo.div_euclid(n) * n;
                    if f < lo { f + n } else { f }
                };
                if (hi - first) / n > 64 {
                    continue;
                }
                (0..=64)
                    .map(|k| first + k * n)
                    .take_while(|t| *t <= hi)
                    .collect()
            }
            Step::Months(n) => {
                let s = Stamp::at(lo, false);
                let mut m = s.year * 12 + i64::try_from(s.month).unwrap_or(1) - 1;
                if s.day > 1 || s.clock.is_some() {
                    m += 1;
                }
                m += (n - m.rem_euclid(n)) % n;
                let month_start = |m: i64| {
                    Stamp {
                        year: m.div_euclid(12),
                        month: usize::try_from(m.rem_euclid(12) + 1).unwrap_or(1),
                        day: 1,
                        clock: None,
                    }
                    .seconds()
                };
                (0..64)
                    .map(|k| month_start(m + k * n))
                    .take_while(|t| *t <= hi)
                    .collect()
            }
        };
        if at.len() < 2 || at.len() > most {
            continue;
        }
        let stamps: Vec<Stamp> = at.iter().map(|t| Stamp::at(*t, clock)).collect();
        let shown = Shown::of(&stamps);
        let labels: Vec<String> = stamps.iter().map(|s| step.write(shown, *s)).collect();
        if labels.len() <= fits(&labels) {
            return at.into_iter().zip(labels).collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{Stamp, Tick, instant, readable, stamp, time_ticks, written};

    /// `labels` ten pixels apart.
    fn at(labels: &[&str]) -> Vec<(String, f32)> {
        labels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                (
                    (*l).to_string(),
                    10.0 * f32::from(u16::try_from(i).unwrap()),
                )
            })
            .collect()
    }

    /// The labels as drawn where every one is: a time is written as its
    /// date where it is the first on its day.
    fn texts(out: &[Tick]) -> Vec<String> {
        let mut day_drawn = None;
        out.iter()
            .map(|(l, _, day)| match day {
                Some((d, date)) if day_drawn != Some(*d) => {
                    day_drawn = Some(*d);
                    date.clone()
                }
                _ => l.clone(),
            })
            .collect()
    }

    #[test]
    fn iso_dates_and_times_are_read_as_written() {
        let s = |year, month, day, clock| Stamp {
            year,
            month,
            day,
            clock,
        };
        assert_eq!(stamp("2026-12-21"), Some(s(2026, 12, 21, None)));
        assert_eq!(
            stamp("2026-12-21T09:30:00Z"),
            Some(s(2026, 12, 21, Some(9 * 3600 + 30 * 60)))
        );
        assert_eq!(
            stamp("2026-12-21 09:30"),
            Some(s(2026, 12, 21, Some(9 * 3600 + 30 * 60)))
        );
        assert_eq!(
            stamp("2026-12-21T09:30:15.250+01:00"),
            Some(s(2026, 12, 21, Some(9 * 3600 + 30 * 60 + 15)))
        );
        assert_eq!(stamp("2026-12-21T23:59:59-0500").map(|s| s.day), Some(21));
        for bad in [
            "2026-13-01",
            "2026-12-32",
            "2026-02-29",
            "2100-02-29",
            "2026-04-31",
            "2026-12-21T24:00",
            "2026-12-21T09:30:00 UTC",
            "2026-12-21X",
            "W3",
            "2026-12",
            "２０２６-12-21",
            "2026-12-21T09:30:00.Z",
        ] {
            assert_eq!(stamp(bad), None, "{bad}");
        }
        assert!(stamp("2028-02-29").is_some() && stamp("2000-02-29").is_some());
        assert_eq!(stamp("1970-01-01").unwrap().days(), 0);
        assert_eq!(stamp("2000-03-01").unwrap().days(), 11_017);
        assert_eq!(stamp("1969-12-31").unwrap().days(), -1);
    }

    #[test]
    fn dates_read_as_day_and_month() {
        let out = readable(
            &at(&["2026-12-21", "2026-12-22T00:00:00Z"]),
            false,
            |_| 10,
            usize::MAX,
        );
        assert_eq!(texts(&out.unwrap()), ["21 Dec", "22 Dec"]);
        let out = readable(
            &at(&["2025-12-31", "2026-01-01"]),
            false,
            |_| 10,
            usize::MAX,
        );
        assert_eq!(texts(&out.unwrap()), ["31 Dec 25", "1 Jan 26"]);
    }

    #[test]
    fn times_of_one_day_read_as_clock_times() {
        let out = readable(
            &at(&["2026-12-21T09:00:00Z", "2026-12-21T09:30:00Z"]),
            false,
            |_| 10,
            usize::MAX,
        );
        assert_eq!(texts(&out.unwrap()), ["09:00", "09:30"]);
        let out = readable(
            &at(&["2026-12-21T09:00:05Z", "2026-12-21T09:00:10Z"]),
            false,
            |_| 10,
            usize::MAX,
        );
        assert_eq!(texts(&out.unwrap()), ["09:00:05", "09:00:10"]);
    }

    #[test]
    fn a_long_day_of_times_keeps_round_hours() {
        // 288 five-minute windows from midnight, room for about eight labels.
        let labels: Vec<String> = (0..288)
            .map(|i| format!("2026-12-21T{:02}:{:02}:00Z", i * 5 / 60, i * 5 % 60))
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 8, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            [
                "00:00", "03:00", "06:00", "09:00", "12:00", "15:00", "18:00", "21:00"
            ]
        );
    }

    #[test]
    fn times_over_days_mark_each_midnight_with_its_date() {
        let labels: Vec<String> = (0..72)
            .map(|h| format!("2026-12-{:02}T{:02}:00:00Z", 21 + h / 24, h % 24))
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 12, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            [
                "21 Dec", "06:00", "12:00", "18:00", "22 Dec", "06:00", "12:00", "18:00", "23 Dec",
                "06:00", "12:00", "18:00"
            ]
        );
        let out = readable(&at(&refs), true, |_| 3, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["21 Dec", "22 Dec", "23 Dec"]);
    }

    #[test]
    fn a_stamp_a_day_reads_as_its_date_whatever_its_clock() {
        // Daily data exported in UTC from CET: each day's stamp at 23:00.
        let week: Vec<String> = (14..=20)
            .map(|d| format!("2026-12-{d:02}T23:00:00Z"))
            .collect();
        let refs: Vec<&str> = week.iter().map(String::as_str).collect();
        let dates = [
            "14 Dec", "15 Dec", "16 Dec", "17 Dec", "18 Dec", "19 Dec", "20 Dec",
        ];
        for thin in [true, false] {
            let out = readable(&at(&refs), thin, |_| 10, usize::MAX).unwrap();
            assert_eq!(texts(&out), dates, "thin {thin}");
        }
        // A month of nightly runs at 02:00 from Tuesday 1 December, thinned
        // to its Mondays.
        let month: Vec<String> = (1..=30)
            .map(|d| format!("2026-12-{d:02}T02:00:00Z"))
            .collect();
        let refs: Vec<&str> = month.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["1 Dec", "7 Dec", "14 Dec", "21 Dec", "28 Dec"]
        );
    }

    #[test]
    fn times_over_days_that_miss_midnight_date_each_days_first() {
        let labels: Vec<String> = (0..12)
            .map(|i| {
                let h = 3 + 6 * i;
                format!("2026-12-{:02}T{:02}:00:00Z", 15 + h / 24, h % 24)
            })
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 12, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            [
                "15 Dec", "09:00", "15:00", "21:00", "16 Dec", "09:00", "15:00", "21:00", "17 Dec",
                "09:00", "15:00", "21:00"
            ]
        );
    }

    #[test]
    fn weeks_start_on_mondays_and_long_runs_on_months() {
        let from = |first: &str, n: i64| -> Vec<String> {
            let start = stamp(first).unwrap().days();
            (0..n).map(|i| civil(start + i)).collect()
        };
        // Six weeks from Tuesday 10 November: Mondays.
        let weeks = from("2026-11-10", 42);
        let refs: Vec<&str> = weeks.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["16 Nov", "23 Nov", "30 Nov", "7 Dec", "14 Dec", "21 Dec"]
        );
        let year = from("2026-01-01", 365);
        let refs: Vec<&str> = year.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["Jan 26", "Mar 26", "May 26", "Jul 26", "Sep 26", "Nov 26"]
        );
    }

    #[test]
    fn weekly_and_weekday_runs_keep_even_months() {
        // Weekly Mondays over two years, 6 January 2025 to 28 December 2026:
        // few of them fall on a month's 1st, yet every quarter is drawn.
        let start = stamp("2025-01-06").unwrap().days();
        let weeks: Vec<String> = (0..104).map(|w| civil(start + 7 * w)).collect();
        let refs: Vec<&str> = weeks.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 8, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            [
                "Jan 25", "Apr 25", "Jul 25", "Oct 25", "Jan 26", "Apr 26", "Jul 26", "Oct 26"
            ]
        );
        let gaps: Vec<f32> = out.windows(2).map(|w| w[1].1 - w[0].1).collect();
        assert!(gaps.iter().all(|g| (120.0..=140.0).contains(g)), "{gaps:?}");
        // Weekdays through 2026: 1 November falls on a Sunday, 1 February,
        // 1 March and 1 August on a weekend too, and no month is skipped.
        let first = stamp("2026-01-01").unwrap().days();
        let weekdays: Vec<String> = (first..first + 365)
            .filter(|d| (d + 3).rem_euclid(7) < 5)
            .map(civil)
            .collect();
        let refs: Vec<&str> = weekdays.iter().map(String::as_str).collect();
        for room in [12, 13] {
            let out = readable(&at(&refs), true, |_| room, usize::MAX).unwrap();
            assert_eq!(
                texts(&out),
                [
                    "Jan 26", "Feb 26", "Mar 26", "Apr 26", "May 26", "Jun 26", "Jul 26", "Aug 26",
                    "Sep 26", "Oct 26", "Nov 26", "Dec 26"
                ],
                "room {room}"
            );
        }
    }

    /// The first of each month from `year`-01 for `months` months.
    fn monthly(year: i64, months: i64) -> Vec<String> {
        (0..months)
            .map(|m| format!("{:04}-{:02}-01", year + m / 12, m % 12 + 1))
            .collect()
    }

    #[test]
    fn a_decade_of_months_steps_by_years() {
        // Ten years of months: twelve months is ten labels, more than fit,
        // so every other year from an even one.
        let decade = monthly(2016, 120);
        let refs: Vec<&str> = decade.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 5, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["Jan 16", "Jan 18", "Jan 20", "Jan 22", "Jan 24"]
        );
        // Forty years from 1986: every ten years, from a year ten divides.
        let forty = monthly(1986, 480);
        let refs: Vec<&str> = forty.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["Jan 90", "Jan 00", "Jan 10", "Jan 20"]);
        // Thirty years from 1996: every five years, from a year five
        // divides.
        let thirty = monthly(1996, 360);
        let refs: Vec<&str> = thirty.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["Jan 00", "Jan 05", "Jan 10", "Jan 15", "Jan 20", "Jan 25"]
        );
    }

    #[test]
    fn months_never_keep_a_step_of_days_or_weeks() {
        // A fortnight from a Monday lands on nine scattered firsts of a
        // month in ten years, Feb 21 and Mar 21 among them, and a fortnight
        // or two days on six in three or five: the steps of months and
        // years are kept instead.
        let cases: [(i64, i64, usize, &[&str]); 5] = [
            (
                2016,
                120,
                9,
                &["Jan 16", "Jan 18", "Jan 20", "Jan 22", "Jan 24", "Dec 25"],
            ),
            (
                2016,
                120,
                18,
                &[
                    "Jan 16", "Jan 17", "Jan 18", "Jan 19", "Jan 20", "Jan 21", "Jan 22", "Jan 23",
                    "Jan 24", "Jan 25", "Dec 25",
                ],
            ),
            (
                2023,
                36,
                6,
                &["Jan 23", "Jul 23", "Jan 24", "Jul 24", "Jan 25", "Jul 25"],
            ),
            (
                2021,
                60,
                6,
                &["Jan 21", "Jan 22", "Jan 23", "Jan 24", "Jan 25", "Dec 25"],
            ),
            (
                2020,
                72,
                10,
                &[
                    "Jan 20", "Jan 21", "Jan 22", "Jan 23", "Jan 24", "Jan 25", "Dec 25",
                ],
            ),
        ];
        for (year, months, room, want) in cases {
            let run = monthly(year, months);
            let refs: Vec<&str> = run.iter().map(String::as_str).collect();
            let out = readable(&at(&refs), true, |_| room, usize::MAX).unwrap();
            assert_eq!(
                texts(&out),
                want,
                "{months} months from {year}, room {room}"
            );
        }
        // Newest first, as many exports give them, the same steps hold.
        let newest: [(i64, i64, usize, &[&str]); 2] = [
            (
                2016,
                120,
                9,
                &["Dec 25", "Jan 24", "Jan 22", "Jan 20", "Jan 18", "Jan 16"],
            ),
            (
                2023,
                36,
                6,
                &["Jul 25", "Jan 25", "Jul 24", "Jan 24", "Jul 23", "Jan 23"],
            ),
        ];
        for (year, months, room, want) in newest {
            let mut run = monthly(year, months);
            run.reverse();
            let refs: Vec<&str> = run.iter().map(String::as_str).collect();
            let out = readable(&at(&refs), true, |_| room, usize::MAX).unwrap();
            assert_eq!(
                texts(&out),
                want,
                "{months} months newest first from {year}, room {room}"
            );
        }
    }

    /// `n` dates `every` days apart from `first`.
    fn every_days(first: &str, every: i64, n: i64) -> Vec<String> {
        let start = stamp(first).unwrap().days();
        (0..n).map(|i| civil(start + every * i)).collect()
    }

    #[test]
    fn evenly_spaced_days_and_weeks_keep_every_step_of_days() {
        // Days keep their Mondays.
        let days = every_days("2026-11-30", 1, 28);
        let refs: Vec<&str> = days.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["30 Nov", "7 Dec", "14 Dec", "21 Dec"]);
        // A week is an odd number of days, so two days land on every other
        // week, from an even day since 1970: Mondays from 12 October.
        let weeks = every_days("2026-10-05", 7, 12);
        let refs: Vec<&str> = weeks.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["12 Oct", "26 Oct", "9 Nov", "23 Nov", "7 Dec", "21 Dec"]
        );
        // Sundays, which no week from a Monday lands on, keep a fortnight.
        let sundays = every_days("2026-10-04", 7, 12);
        let refs: Vec<&str> = sundays.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["4 Oct", "18 Oct", "1 Nov", "15 Nov", "29 Nov", "13 Dec"]
        );
        let out = readable(&at(&refs[..8]), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["4 Oct", "18 Oct", "1 Nov", "15 Nov"]);
        // Eight Mondays from 3 August, as the weekly orders line runs on;
        // with room for one more, the last, a week past, is kept too.
        let weeks = every_days("2026-08-03", 7, 8);
        let refs: Vec<&str> = weeks.iter().map(String::as_str).collect();
        for room in 4..=7 {
            let out = readable(&at(&refs), true, |_| room, usize::MAX).unwrap();
            let want: &[&str] = if room == 4 {
                &["3 Aug", "17 Aug", "31 Aug", "14 Sep"]
            } else {
                &["3 Aug", "17 Aug", "31 Aug", "14 Sep", "21 Sep"]
            };
            assert_eq!(texts(&out), want, "room {room}");
        }
        // A week left out keeps the fortnights of the weeks given.
        let mut gapped = every_days("2026-10-04", 7, 12);
        gapped.remove(3);
        let refs: Vec<&str> = gapped.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            ["4 Oct", "18 Oct", "1 Nov", "15 Nov", "29 Nov", "13 Dec"]
        );
    }

    /// `n` times `every` seconds apart on 21 December 2026, from `first`
    /// seconds past midnight.
    fn clock_run(first: i64, every: i64, n: i64) -> Vec<String> {
        (0..n)
            .map(|i| {
                let t = first + i * every;
                format!("2026-12-21T{:02}:{:02}", t / 3600, t / 60 % 60)
            })
            .collect()
    }

    #[test]
    fn times_off_every_round_step_keep_a_clock_step_from_the_first() {
        // Each hour at half past: no step of an hour or more lands on any.
        let run = clock_run(1800, 3600, 24);
        let refs: Vec<&str> = run.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 8, usize::MAX).unwrap();
        assert_eq!(
            texts(&out),
            [
                "00:30", "03:30", "06:30", "09:30", "12:30", "15:30", "18:30", "21:30"
            ]
        );
        // Fifteen-minute windows from 00:10: none falls on a quarter hour.
        let run = clock_run(600, 900, 96);
        let refs: Vec<&str> = run.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["00:10", "06:10", "12:10", "18:10"]);
        // Ten-minute windows from 09:05 to 18:55, with room for one more
        // than the step's: the last, past half a step, is kept too.
        let run = clock_run(9 * 3600 + 300, 600, 60);
        let refs: Vec<&str> = run.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 3, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["09:05", "15:05", "18:55"]);
        // Readings ten seconds apart from 09:00:01: a step of whole minutes
        // from the first, never one of seconds such as every 30 s.
        let run: Vec<String> = (0..12)
            .map(|i| {
                format!(
                    "2026-12-21T09:{:02}:{:02}",
                    (1 + 10 * i) / 60,
                    (1 + 10 * i) % 60
                )
            })
            .collect();
        let refs: Vec<&str> = run.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["09:00:01", "09:01:01", "09:01:51"]);
    }

    #[test]
    fn a_run_whose_round_steps_skip_its_room_keeps_a_clock_step_from_the_first() {
        // Quarter hours from 09:00 to 17:00 with room for two: three hours
        // land on three, six hours on 12:00 alone.
        let run = clock_run(9 * 3600, 900, 33);
        let refs: Vec<&str> = run.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 2, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["09:00", "15:00"]);
        // With room for three, the round step holds as before.
        let out = readable(&at(&refs), true, |_| 3, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["09:00", "12:00", "15:00"]);
    }

    /// The ISO date `days` after 1970-01-01.
    fn civil(days: i64) -> String {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}")
    }

    #[test]
    fn a_long_run_of_whole_numbers_keeps_round_steps() {
        let labels: Vec<String> = (1..=200).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 6, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["1", "50", "100", "150", "200"]);
        // A run that fits is read as given.
        assert_eq!(readable(&at(&refs[..5]), true, |_| 6, usize::MAX), None);
        // Words are not periods.
        assert_eq!(readable(&at(&["W1", "W2"]), true, |_| 1, usize::MAX), None);
        // Nor whole numbers on bars, each of which keeps its label.
        assert_eq!(readable(&at(&refs), false, |_| 6, usize::MAX), None);
    }

    #[test]
    fn a_run_that_fits_keeps_every_label_however_few_round_steps_fit() {
        // Eleven years with room for thirteen labels, round steps for five.
        let years: Vec<String> = (2015..=2025).map(|y| y.to_string()).collect();
        let refs: Vec<&str> = years.iter().map(String::as_str).collect();
        assert_eq!(readable(&at(&refs), true, |_| 13, 5), None);
        // A week of dates the same way, each written short.
        let days: Vec<String> = (1..=7).map(|d| format!("2026-12-{d:02}")).collect();
        let refs: Vec<&str> = days.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 9, 3).unwrap();
        assert_eq!(
            texts(&out),
            [
                "1 Dec", "2 Dec", "3 Dec", "4 Dec", "5 Dec", "6 Dec", "7 Dec"
            ]
        );
    }

    #[test]
    fn a_thinned_run_keeps_its_first_and_last_labels_where_room_holds_them() {
        let labels: Vec<String> = (1..=199).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 20, 6).unwrap();
        assert_eq!(texts(&out), ["1", "50", "100", "150", "199"]);
        // With room for the steps alone, the steps alone.
        let out = readable(&at(&refs), true, |_| 20, 3).unwrap();
        assert_eq!(texts(&out), ["50", "100", "150"]);
    }

    #[test]
    fn a_round_step_lands_on_at_least_two_whole_numbers() {
        // Odd epochs: steps of 2, 10 and 20 land on none, 25 on four.
        let odd: Vec<String> = (1..=199).step_by(2).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = odd.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 20, 6).unwrap();
        assert_eq!(texts(&out), ["25", "75", "125", "175"]);
        // Steps logged at 1, 11, 21: no round step lands on two of them,
        // so the thinning under the plot takes over.
        let tens: Vec<String> = (1..=991).step_by(10).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = tens.iter().map(String::as_str).collect();
        assert_eq!(readable(&at(&refs), true, |_| 20, 6), None);
        // Odd fives and 100: steps of 2, 10 and 20 land on 100 alone, so
        // the step is 25, which lands on five.
        let mut fives: Vec<i32> = (5..=195).step_by(10).collect();
        fives.push(100);
        fives.sort_unstable();
        let fives: Vec<String> = fives.iter().map(ToString::to_string).collect();
        let refs: Vec<&str> = fives.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 20, 5).unwrap();
        assert_eq!(texts(&out), ["25", "75", "100", "125", "175"]);
    }

    #[test]
    fn a_last_label_within_half_a_pixel_of_half_a_step_is_kept() {
        // Steps of 10 land on 0, 10 and 20; 25 sits a hair under half a
        // step past 20, which rounding at another width could tip.
        let labels: Vec<String> = (0..=25).map(|i| i.to_string()).collect();
        let mut placed: Vec<(String, f32)> = labels
            .iter()
            .enumerate()
            .map(|(i, l)| (l.clone(), f32::from(u8::try_from(i).unwrap())))
            .collect();
        placed[25].1 = 24.9;
        let out = readable(&placed, true, |_| 20, 4).unwrap();
        assert_eq!(texts(&out), ["0", "10", "20", "25"]);
    }

    #[test]
    fn a_last_time_off_the_minute_keeps_its_seconds() {
        // A stamp a second from 09:00:00 to 09:02:59: the minutes and the
        // last stamp, which must not read as the round 09:02 beside it.
        let labels: Vec<String> = (0..180)
            .map(|i| format!("2026-12-21T09:{:02}:{:02}Z", i / 60, i % 60))
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert_eq!(texts(&out), ["09:00", "09:01", "09:02", "09:02:59"]);
    }

    #[test]
    fn steps_that_name_no_period_fall_back_to_every_label() {
        // Times seven seconds apart: no round step under a minute lands on
        // more than a few, and the overlap check under the plot thins them.
        let labels: Vec<String> = (0..40)
            .map(|i| format!("2026-12-21T09:{:02}:{:02}Z", i * 7 / 60, i * 7 % 60 + 1))
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let out = readable(&at(&refs), true, |_| 4, usize::MAX).unwrap();
        assert!(out.len() <= 40 && !out.is_empty());
    }

    #[test]
    fn a_time_axis_steps_round_and_reads_back_its_instants() {
        let day = 86_400;
        let (lo, clock, offset) = instant("2026-12-22").unwrap();
        assert!(!clock && offset.is_none());
        assert_eq!(
            instant(" 2026-12-22T09:30Z "),
            Some((lo + 9 * 3600 + 1800, true, Some(0)))
        );
        for (written, east) in [
            ("2026-12-22T09:30+01:00", 3600),
            ("2026-12-22T09:30:00.5-0530", -(5 * 3600 + 1800)),
            ("2026-12-22T09:30+02", 7200),
        ] {
            assert_eq!(
                instant(written),
                Some((lo + 9 * 3600 + 1800, true, Some(east))),
                "{written}"
            );
        }
        assert_eq!(written(lo), "22 Dec");
        assert_eq!(written(lo + 9 * 3600 + 1800), "22 Dec 09:30");
        for t in [lo, lo - 400 * day, lo + 4000 * day + 61] {
            assert_eq!(Stamp::at(t, true).seconds(), t, "{t}");
        }
        let hi = instant("2027-01-01").unwrap().0;
        let ticks = time_ticks(lo, hi, false, 6, |_| 10);
        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        // A span across a new year writes the year, as a line's dates do.
        assert_eq!(
            labels,
            [
                "22 Dec 26",
                "24 Dec 26",
                "26 Dec 26",
                "28 Dec 26",
                "30 Dec 26",
                "1 Jan 27"
            ]
        );
        assert!(ticks.windows(2).all(|w| w[1].0 - w[0].0 == 2 * day));
        // Two months take a longer step: weeks from a Monday.
        let (from, to) = (
            instant("2026-12-01").unwrap().0,
            instant("2027-01-31").unwrap().0,
        );
        let weeks = time_ticks(from, to, false, 6, |_| 10);
        assert!((2..=6).contains(&weeks.len()), "{weeks:?}");
        assert!(
            weeks
                .iter()
                .all(|(t, _)| (t + 3 * day).rem_euclid(7 * day) == 0)
        );
        // Clock times over one morning step by round clock times.
        let run = instant("2026-12-22T09:00:00Z").unwrap().0;
        let ticks = time_ticks(run, run + 16 * 60 + 26, true, 6, |_| 10);
        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["09:00", "09:05", "09:10", "09:15"]);
        assert_eq!(time_ticks(lo, lo, false, 6, |_| 10), []);
    }

    #[test]
    fn a_time_axis_over_a_decade_steps_by_years() {
        // Ten yearly ticks are more than seven: every other year, from an
        // even one.
        let (lo, hi) = (
            instant("2016-06-01").unwrap().0,
            instant("2026-05-31").unwrap().0,
        );
        let ticks = time_ticks(lo, hi, false, 7, |_| 10);
        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["Jan 18", "Jan 20", "Jan 22", "Jan 24", "Jan 26"]);
        assert_eq!(ticks[0].0, instant("2018-01-01").unwrap().0);
        // Forty years step by ten, from a year ten divides.
        let (lo, hi) = (
            instant("1985-03-01").unwrap().0,
            instant("2026-12-31").unwrap().0,
        );
        let ticks = time_ticks(lo, hi, false, 7, |_| 10);
        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["Jan 90", "Jan 00", "Jan 10", "Jan 20"]);
    }
}
