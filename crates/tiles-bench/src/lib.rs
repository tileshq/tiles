//! The benches' one harness (ADR-181): a clock around whole replays of the
//! repository's recorded sessions, and one line of JSON per bench, which
//! `scripts/bench-gate.py` compares between a pull request and its base.
//!
//! The benches are the binaries `bench-paint` and `bench-stream`. Run with
//! `--bench`, as the gate runs them, a binary times each bench: a warm-up
//! replay sets how many replays one sample holds, so a sample lasts at least
//! 40 ms, and ten samples follow. Each sample's time per replay is written in
//! nanoseconds. Without `--bench`, as `tests/replay.rs` runs them, each
//! bench replays once and says how many bytes it wrote, so a bench that
//! panics fails the tests.
//!
//! The harness is std only, so the benches add no dependency.

use std::hint::black_box;
use std::io::Write as _;
use std::time::{Duration, Instant};

#[cfg(feature = "compose")]
pub mod session;
#[cfg(feature = "compose")]
pub mod stream;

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
    /// Bytes one replay wrote. The gate shows each round's count beside the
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

/// Runs the bench `name` with `settings`: `replay` does the whole work once
/// and returns the bytes it wrote. Writes the bench's line to stdout and
/// returns what it measured.
///
/// # Panics
///
/// When stdout cannot be written.
#[must_use = "the bench's line is written already; the measure is for tests"]
pub fn bench(settings: &Settings, name: &str, mut replay: impl FnMut() -> usize) -> Measured {
    let started = Instant::now();
    let out = black_box(replay());
    let once = started.elapsed();
    let mut stdout = std::io::stdout().lock();
    if !settings.timed {
        writeln!(stdout, "bench {name}: ok, {out} bytes").expect("stdout");
        return Measured {
            name: name.to_string(),
            iters: 1,
            out,
            ns: vec![nanos(once)],
        };
    }
    let iters = settings
        .sample
        .as_nanos()
        .div_ceil(once.as_nanos().max(1))
        .clamp(1, 1_000_000);
    let iters = u64::try_from(iters).unwrap_or(1);
    let ns = (0..settings.samples)
        .map(|_| {
            let started = Instant::now();
            for _ in 0..iters {
                black_box(replay());
            }
            nanos(started.elapsed()) / iters
        })
        .collect();
    let measured = Measured {
        name: name.to_string(),
        iters,
        out,
        ns,
    };
    writeln!(stdout, "{}", measured.json()).expect("stdout");
    measured
}

/// `d` in nanoseconds, saturating.
fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Measured, Settings, bench};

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
