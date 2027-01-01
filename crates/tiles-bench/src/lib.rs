//! The benches' one harness (ADR-181): a clock around whole replays of the
//! repository's recorded sessions, and one line of JSON per bench, which
//! `scripts/bench-gate.py` compares between a pull request and its base.
//!
//! The bench is the binary `bench-stream`. Run with
//! `--bench`, as the gate runs them, a binary times each bench: a warm-up
//! replay sets how many replays one sample holds, so a sample lasts at least
//! 40 ms, and ten samples follow. Each sample's time per replay is written in
//! nanoseconds. Without `--bench`, as `tests/replay.rs` runs them, each
//! bench replays once and says how many bytes it wrote, so a bench that
//! panics fails the tests.
//!
//! Work a replay does through [`apart`] stands for work `tiles run` does on
//! another thread, such as its maker's pictures (ADR-144): its time is left
//! out of the replay's samples and written as a bench line of its own, so a
//! cost there still shows.
//!
//! The harness is std only, so the benches add no dependency.

use std::cell::Cell;
use std::hint::black_box;
use std::io::Write as _;
use std::time::{Duration, Instant};

pub mod session;

/// How a bench binary measures, from its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Time each bench (`--bench`); else replay each once.
    pub timed: bool,
    /// Samples a bench takes.
    pub samples: usize,
    /// The shortest a sample may last.
    pub sample: Duration,
}

impl Settings {
    /// The settings of this process.
    #[must_use]
    pub fn from_args() -> Self {
        Self::parse(std::env::args().skip(1))
    }

    /// The settings `args` give.
    #[must_use]
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        Self {
            timed: args.into_iter().any(|arg| arg == "--bench"),
            samples: 10,
            sample: Duration::from_millis(40),
        }
    }
}

/// What one bench measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// The bench's name: its path, its session and its sink or route.
    pub name: String,
    /// Replays in each sample.
    pub iters: u64,
    /// Bytes one replay wrote, or on a line of work kept [`apart`], the
    /// pieces of it one replay did. The gate shows each round's count beside the
    /// time and flags a head that wrote fewer only when both sides wrote the
    /// same count every round; a bench whose count varies, such as the
    /// pre-cut route, whose cutter thread takes jobs by scheduling, shows a
    /// range instead.
    pub out: usize,
    /// Each sample's time per replay, in nanoseconds.
    pub ns: Vec<u64>,
}

impl Measured {
    /// The bench as the one line of JSON the gate reads.
    ///
    /// # Panics
    ///
    /// On a name with a character JSON would have to escape; every name is
    /// the benches' own.
    #[must_use]
    pub fn json(&self) -> String {
        assert!(
            self.name
                .chars()
                .all(|c| c.is_ascii_graphic() && c != '"' && c != '\\'),
            "bench name {:?}",
            self.name
        );
        let ns: Vec<String> = self.ns.iter().map(u64::to_string).collect();
        format!(
            "{{\"bench\":\"{}\",\"iters\":{},\"out\":{},\"ns\":[{}]}}",
            self.name,
            self.iters,
            self.out,
            ns.join(",")
        )
    }
}

thread_local! {
    /// The time the running replay spent in [`apart`], and how many pieces.
    static APART: Cell<(Duration, u64)> = const { Cell::new((Duration::ZERO, 0)) };
}

/// Does `work` for the running replay as work `tiles run` does on another
/// thread: its time is kept out of the replay's sample and counted on the
/// bench's line of such work ([`bench_apart`]).
pub fn apart<T>(work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = work();
    let took = started.elapsed();
    APART.with(|a| {
        let (time, pieces) = a.get();
        a.set((time + took, pieces + 1));
    });
    out
}

/// What `replay` did `iters` times over: how long it took, the time it kept
/// [`apart`] taken out, and that time and its pieces.
fn timed(iters: u64, replay: &mut impl FnMut() -> usize) -> (usize, Duration, (Duration, u64)) {
    APART.with(|a| a.set((Duration::ZERO, 0)));
    let started = Instant::now();
    let mut out = 0;
    for _ in 0..iters {
        out = black_box(replay());
    }
    let all = started.elapsed();
    let kept = APART.with(Cell::get);
    (out, all.saturating_sub(kept.0), kept)
}

/// Runs the bench `name` with `settings`: `replay` does the whole work once
/// and returns the bytes it wrote. Writes the bench's line to stdout and
/// returns what it measured.
///
/// # Panics
///
/// When stdout cannot be written, or when `replay` kept work [`apart`],
/// which only [`bench_apart`] has a line for.
#[must_use = "the bench's line is written already; the measure is for tests"]
pub fn bench(settings: &Settings, name: &str, replay: impl FnMut() -> usize) -> Measured {
    let (measured, kept) = measure(settings, name, replay);
    assert!(kept.out == 0, "{name} kept work apart with no line for it");
    measured
}

/// Runs the bench `name` as [`bench`] does, and writes the line of the work
/// `replay` kept [`apart`] too, as the bench `apart_name`: its samples' time
/// per replay and, for bytes, the pieces of it one replay did, none when it
/// kept nothing apart, so a base and its head both have the line. Returns
/// both.
///
/// # Panics
///
/// When stdout cannot be written.
pub fn bench_apart(
    settings: &Settings,
    name: &str,
    apart_name: &str,
    replay: impl FnMut() -> usize,
) -> (Measured, Measured) {
    let (measured, mut kept) = measure(settings, name, replay);
    kept.name = apart_name.to_string();
    let mut stdout = std::io::stdout().lock();
    if settings.timed {
        writeln!(stdout, "{}", kept.json()).expect("stdout");
    } else {
        writeln!(stdout, "bench {apart_name}: ok, {} pieces", kept.out).expect("stdout");
    }
    (measured, kept)
}

/// Runs the bench `name` and writes its line: what it measured, and the
/// work it kept [`apart`], unnamed.
fn measure(
    settings: &Settings,
    name: &str,
    mut replay: impl FnMut() -> usize,
) -> (Measured, Measured) {
    let (out, once, (kept_once, pieces)) = timed(1, &mut replay);
    let pieces = usize::try_from(pieces).unwrap_or(usize::MAX);
    let mut stdout = std::io::stdout().lock();
    if !settings.timed {
        writeln!(stdout, "bench {name}: ok, {out} bytes").expect("stdout");
        let measured = Measured {
            name: name.to_string(),
            iters: 1,
            out,
            ns: vec![nanos(once)],
        };
        let kept = Measured {
            name: String::new(),
            iters: 1,
            out: pieces,
            ns: vec![nanos(kept_once)],
        };
        return (measured, kept);
    }
    // A sample lasts the time it always did, the work kept apart with it.
    let iters = settings
        .sample
        .as_nanos()
        .div_ceil((once + kept_once).as_nanos().max(1))
        .clamp(1, 1_000_000);
    let iters = u64::try_from(iters).unwrap_or(1);
    let (ns, kept_ns): (Vec<u64>, Vec<u64>) = (0..settings.samples)
        .map(|_| {
            let (_, own, (kept, _)) = timed(iters, &mut replay);
            (nanos(own) / iters, nanos(kept) / iters)
        })
        .unzip();
    let measured = Measured {
        name: name.to_string(),
        iters,
        out,
        ns,
    };
    writeln!(stdout, "{}", measured.json()).expect("stdout");
    let kept = Measured {
        name: String::new(),
        iters,
        out: pieces,
        ns: kept_ns,
    };
    (measured, kept)
}

/// `d` in nanoseconds, saturating.
fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Measured, Settings, apart, bench, bench_apart};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn cargo_bench_times_and_cargo_test_replays_once() {
        let timed = Settings::parse(args(&["--bench"]));
        assert!(timed.timed);
        assert_eq!((timed.samples, timed.sample.as_millis()), (10, 40));
        assert!(!Settings::parse(args(&["--nocapture", "--test-threads=1"])).timed);
    }

    #[test]
    fn a_timed_bench_fills_each_sample_and_writes_one_json_line() {
        let s = Settings {
            timed: true,
            samples: 3,
            sample: Duration::from_millis(1),
        };
        let mut runs = 0;
        let m = bench(&s, "paint/x/kitty", || {
            runs += 1;
            7
        });
        assert_eq!(m.ns.len(), 3);
        assert_eq!(
            runs,
            1 + 3 * m.iters,
            "a warm-up, then every sample's replays"
        );
        assert_eq!(m.out, 7);
        let line = Measured {
            ns: vec![5, 6],
            iters: 2,
            ..m
        }
        .json();
        assert_eq!(
            line,
            r#"{"bench":"paint/x/kitty","iters":2,"out":7,"ns":[5,6]}"#
        );
    }

    #[test]
    fn work_kept_apart_is_timed_on_a_line_of_its_own() {
        let s = Settings {
            timed: true,
            samples: 3,
            sample: Duration::from_millis(1),
        };
        let (own, kept) = bench_apart(&s, "stream/pipe/x/sixel", "stream/make/x/sixel", || {
            apart(|| std::thread::sleep(Duration::from_millis(3)));
            apart(|| ());
            5
        });
        assert_eq!(
            (kept.name.as_str(), kept.out, kept.iters),
            ("stream/make/x/sixel", 2, own.iters)
        );
        assert_eq!(own.out, 5);
        // The sleep is on the kept line only.
        assert!(kept.ns.iter().all(|ns| *ns >= 3_000_000), "{kept:?}");
        assert!(own.ns.iter().all(|ns| *ns < 3_000_000), "{own:?}");
        let (own, none) = bench_apart(&s, "stream/pipe/x/kitty", "stream/make/x/kitty", || 5);
        assert_eq!(
            (none.name.as_str(), none.out, none.iters),
            ("stream/make/x/kitty", 0, own.iters),
            "a line, of no pieces, where nothing was kept apart"
        );
        assert!(none.ns.iter().all(|ns| *ns == 0), "{none:?}");
    }

    #[test]
    #[should_panic(expected = "no line for it")]
    fn a_bench_that_keeps_work_apart_needs_its_line() {
        let once = Settings::parse(Vec::new());
        let _ = bench(&once, "stream/pipe/x/sixel", || apart(|| 1));
    }

    #[test]
    #[should_panic(expected = "bench name")]
    fn a_name_json_would_escape_is_refused() {
        let _ = Measured {
            name: "a\"b".into(),
            iters: 1,
            out: 0,
            ns: Vec::new(),
        }
        .json();
    }
}
