//! The benches' one harness (ADR-151): a clock around whole replays of the
//! repository's recorded sessions, and one line of JSON per bench, which
//! `scripts/bench-gate.py` compares between a pull request and its base.
//!
//! The benches are the binaries `bench-paint` and `bench-stream`. Run with
//! `--bench`, as the gate runs them, a binary times each bench: a warm-up
//! replay sets how many replays one sample holds, so a sample lasts at least
//! `TILES_BENCH_SAMPLE_MS` (40 by default), and `TILES_BENCH_SAMPLES`
//! samples (10) follow. Each sample's time per replay is written in
//! nanoseconds. Without `--bench`, as `tests/replay.rs` runs them, each
//! bench replays once and says how many bytes it wrote, so a bench that
//! panics fails the tests. Any other argument that does not start with `--`
//! keeps only the benches whose name holds it.
//!
//! The harness is std only, so the benches add no dependency.

use std::hint::black_box;
use std::io::Write as _;
use std::time::{Duration, Instant};

#[cfg(feature = "compose")]
pub mod session;

/// How a bench binary measures, from its arguments and environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Time each bench (`--bench`); else replay each once.
    pub timed: bool,
    /// Samples a bench takes.
    pub samples: usize,
    /// The shortest a sample may last.
    pub sample: Duration,
    /// Only benches whose name holds one of these run; all when empty.
    pub only: Vec<String>,
}

impl Settings {
    /// The settings of this process.
    #[must_use]
    pub fn from_env() -> Self {
        let number = |key: &str| std::env::var(key).ok().and_then(|v| v.parse::<u64>().ok());
        Self::parse(
            std::env::args().skip(1),
            number("TILES_BENCH_SAMPLES"),
            number("TILES_BENCH_SAMPLE_MS"),
        )
    }

    /// The settings `args` and the two numbers give.
    #[must_use]
    pub fn parse(
        args: impl IntoIterator<Item = String>,
        samples: Option<u64>,
        sample_ms: Option<u64>,
    ) -> Self {
        let mut timed = false;
        let mut only = Vec::new();
        for arg in args {
            if arg == "--bench" {
                timed = true;
            } else if !arg.starts_with("--") {
                only.push(arg);
            }
        }
        Self {
            timed,
            samples: samples
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0)
                .unwrap_or(10),
            sample: Duration::from_millis(sample_ms.filter(|n| *n > 0).unwrap_or(40)),
            only,
        }
    }

    /// Whether the bench `name` runs.
    #[must_use]
    pub fn wants(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|o| name.contains(o.as_str()))
    }
}

/// What one bench measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// The bench's name: its path, its session and its sink or route.
    pub name: String,
    /// Replays in each sample.
    pub iters: u64,
    /// Bytes one replay wrote, so a change in the work done shows beside
    /// its time.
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
/// returns what it measured; `None` when the settings leave it out.
///
/// # Panics
///
/// When stdout cannot be written.
#[must_use = "the bench's line is written already; the measure is for tests"]
pub fn bench(
    settings: &Settings,
    name: &str,
    mut replay: impl FnMut() -> usize,
) -> Option<Measured> {
    if !settings.wants(name) {
        return None;
    }
    let started = Instant::now();
    let out = black_box(replay());
    let once = started.elapsed();
    let mut stdout = std::io::stdout().lock();
    if !settings.timed {
        writeln!(stdout, "bench {name}: ok, {out} bytes").expect("stdout");
        return Some(Measured {
            name: name.to_string(),
            iters: 1,
            out,
            ns: vec![nanos(once)],
        });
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
    Some(measured)
}

/// `d` in nanoseconds, saturating.
fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::{Measured, Settings, bench};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn cargo_bench_times_and_cargo_test_replays_once() {
        let timed = Settings::parse(args(&["--bench"]), None, None);
        assert!(timed.timed);
        assert_eq!((timed.samples, timed.sample.as_millis()), (10, 40));
        let once = Settings::parse(args(&["--nocapture", "--test-threads=1"]), Some(3), Some(5));
        assert!(!once.timed);
        assert_eq!((once.samples, once.sample.as_millis()), (3, 5));
        assert!(once.only.is_empty(), "flags are not filters");
    }

    #[test]
    fn a_zero_from_the_environment_keeps_the_default() {
        let s = Settings::parse(Vec::new(), Some(0), Some(0));
        assert_eq!((s.samples, s.sample.as_millis()), (10, 40));
    }

    #[test]
    fn a_word_keeps_only_the_benches_that_hold_it() {
        let s = Settings::parse(args(&["--bench", "paint/", "sixel"]), None, None);
        assert!(s.wants("paint/codex/kitty"));
        assert!(s.wants("stream/pipe/codex/sixel"));
        assert!(!s.wants("stream/split/codex"));
        assert_eq!(bench(&s, "stream/split/codex", || 1), None);
    }

    #[test]
    fn a_timed_bench_fills_each_sample_and_writes_one_json_line() {
        let s = Settings::parse(args(&["--bench"]), Some(3), Some(1));
        let mut runs = 0;
        let m = bench(&s, "paint/x/kitty", || {
            runs += 1;
            7
        })
        .unwrap();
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
