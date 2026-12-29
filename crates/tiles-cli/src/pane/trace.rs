//! `tiles pane --trace <file>` (ADR-063): one line per event, which
//! `scripts/pane-trace.py` turns into the go or no-go table.
//!
//! Each line is the milliseconds since the command started, the event and
//! its fields as `key=value`:
//!
//! - `start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`: the
//!   pane took the screen.
//! - `size waited_ms=<w> rows=<r> cols=<c>`: how long the first frame waited
//!   for the terminal's size (ADR-073), and the size it is drawn at.
//! - `read bytes=<b> reports=<k>`: input read; `reports` counts mouse
//!   reports. An update a read causes is timed from it.
//! - `paste bytes=<b> cut=<yes|no>`: text pasted between the bracketed
//!   paste markers was read as one paste and dropped whole; `bytes` counts
//!   what the pane kept of it and `cut` says it was longer. None of the
//!   text is written here.
//! - `burst bytes=<b>`: text that came with no paste markers, two or more
//!   characters in one read and one of them no key of the pane's, was read
//!   as a paste and dropped whole. None of the text is written here.
//! - `escape waited_ms=<w>`: an ESC with nothing after it for that long
//!   was read as the Escape key, at the end of its wait or as another ESC
//!   came in a later read. Written only while something acts on Escape,
//!   since no ESC is given the wait otherwise.
//! - `winch size=<rows>x<cols>`: a SIGWINCH came, with the size then read.
//!   The pane draws the resize at once, even at the same size.
//! - `begin update=<n> kind=<first|hover|click|resize|scroll|focus|show|late>`:
//!   an update starts. The first starts when the command does, at 0. `focus`
//!   is the pane taking or losing the keyboard, `show` another card in it,
//!   and `late` the answer to a press made on the card before.
//! - `draw update=<n> kind=<kind> card=<i>`: card `i` (or the overlay,
//!   `card=overlay`) is drawn and compressed, and its picture sent.
//! - `writing update=<n> kind=<kind>`: the update's first byte goes. From
//!   here to its `write` line the terminal is taking the bytes.
//! - `write update=<n> kind=<kind> bytes=<b> cards=<k>`: the update's bytes
//!   are written and flushed; `cards` counts the cards whose pictures were
//!   sent.
//! - `rss kb=<k>` and `cpu ms=<total>`: the process's resident memory and
//!   its user and system time so far, sampled once a second.
//! - `raw update=<n> bytes=<b>`: the update's bytes went to the file
//!   `TILES_TRACE_RAW` names (see below), or `raw update=<n> failed`.
//!
//! With `TILES_TRACE_RAW=<file>` in its environment and `--trace` given,
//! the pane also writes the bytes of its first resize update to that file,
//! exactly as it wrote them to the terminal, the cards' pixels included, so
//! they can be replayed with `cat <file>` into a fresh terminal of the new
//! size: that tells a fault in the bytes from one in the terminal's state.
//! Without `--trace` it writes no such file. The file holds whatever the
//! pane showed, so it is made new as the pane starts, readable by its owner
//! alone, and a file already there stops the pane before it draws.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The trace file, or nothing when `--trace` is not given.
#[derive(Debug)]
pub struct Trace {
    file: Option<Mutex<std::fs::File>>,
    start: Instant,
    /// Where the next resize update's bytes go, once.
    raw: Mutex<Option<std::fs::File>>,
}

impl Trace {
    /// A trace to `path` (created or emptied), timed from `start`; one
    /// that writes nothing when `path` is `None`.
    ///
    /// # Errors
    ///
    /// When the file cannot be created.
    pub fn open(path: Option<&Path>, start: Instant) -> Result<Self, String> {
        let file = path
            .map(|p| {
                std::fs::File::create(p).map_err(|e| {
                    format!(
                        "cannot create the trace {}: {e}",
                        tiles_intent::one_line(&p.display().to_string())
                    )
                })
            })
            .transpose()?;
        Ok(Self {
            file: file.map(Mutex::new),
            start,
            raw: Mutex::new(None),
        })
    }

    /// This trace, writing the next resize update's bytes to `path`, when
    /// one is given and the trace writes lines. The file is created here,
    /// new and its owner's alone, as `TILES_COMPOSE_RECORD`'s is.
    ///
    /// # Errors
    ///
    /// When the file is already there or cannot be created.
    pub fn raw_to(self, path: Option<PathBuf>) -> Result<Self, String> {
        use std::os::unix::fs::OpenOptionsExt as _;
        let file = path
            .filter(|_| self.on())
            .map(|p| {
                std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&p)
                    .map_err(|e| {
                        format!(
                            "cannot create the raw file {}: {e}",
                            tiles_intent::one_line(&p.display().to_string())
                        )
                    })
            })
            .transpose()?;
        Ok(Self {
            raw: Mutex::new(file),
            ..self
        })
    }

    /// Writes update `update`'s `bytes` to the raw file, the first time
    /// only, and traces it.
    pub fn raw(&self, update: u64, bytes: &[u8]) {
        let Some(mut file) = self.raw.lock().ok().and_then(|mut f| f.take()) else {
            return;
        };
        if file.write_all(bytes).and_then(|()| file.flush()).is_ok() {
            self.line("raw", format_args!("update={update} bytes={}", bytes.len()));
        } else {
            self.line("raw", format_args!("update={update} failed"));
        }
    }

    /// Whether lines are written.
    #[must_use]
    pub fn on(&self) -> bool {
        self.file.is_some()
    }

    /// Writes one line: the time, `event` and `fields`.
    pub fn line(&self, event: &str, fields: std::fmt::Arguments<'_>) {
        let Some(file) = &self.file else { return };
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{ms:.3} {event} {fields}");
        }
    }
}

/// Samples resident memory and CPU time into `trace` every `period` from
/// a thread of its own, until the process ends.
pub fn sample(trace: Arc<Trace>, period: Duration) {
    if !trace.on() {
        return;
    }
    std::thread::spawn(move || -> ! {
        loop {
            if let Some((kb, cpu_ms)) = usage() {
                trace.line("rss", format_args!("kb={kb}"));
                trace.line("cpu", format_args!("ms={cpu_ms:.1}"));
            }
            std::thread::sleep(period);
        }
    });
}

/// This process's resident memory in KB and CPU time in milliseconds.
#[cfg(target_os = "linux")]
fn usage() -> Option<(u64, f64)> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    Some((statm_kb(&statm)?, stat_cpu_ms(&stat)?))
}

/// This process's resident memory in KB and CPU time in milliseconds, from
/// `ps`, since macOS keeps them behind calls safe Rust cannot make.
#[cfg(not(target_os = "linux"))]
fn usage() -> Option<(u64, f64)> {
    let out = std::process::Command::new("/bin/ps")
        .args(["-o", "rss=,time=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    ps_line(std::str::from_utf8(&out.stdout).ok()?)
}

/// `ps -o rss=,time=`'s line: KB, then `[[dd-]hh:]mm:ss.cc`.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn ps_line(line: &str) -> Option<(u64, f64)> {
    let mut words = line.split_whitespace();
    let kb = words.next()?.parse().ok()?;
    let time = words.next()?;
    let (days, clock) = match time.split_once('-') {
        Some((d, rest)) => (d.parse::<f64>().ok()?, rest),
        None => (0.0, time),
    };
    let mut secs = 0.0;
    for part in clock.split(':') {
        secs = secs * 60.0 + part.parse::<f64>().ok()?;
    }
    Some((kb, (days * 86_400.0 + secs) * 1000.0))
}

/// `/proc/self/statm`'s resident pages as KB, at 4 KB a page.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn statm_kb(statm: &str) -> Option<u64> {
    statm
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()?
        .checked_mul(4)
}

/// `/proc/self/stat`'s user and system time in milliseconds, at 100 ticks a
/// second. The command name in brackets can hold spaces, so the fields are
/// counted from its closing bracket.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn stat_cpu_ms(stat: &str) -> Option<f64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // utime and stime are fields 14 and 15; `rest` starts at field 3.
    let ticks = fields.get(11)?.parse::<f64>().ok()? + fields.get(12)?.parse::<f64>().ok()?;
    Some(ticks * 10.0)
}

#[cfg(test)]
mod tests {
    use super::{Trace, ps_line, stat_cpu_ms, statm_kb};
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn ps_lines_read_as_kb_and_milliseconds() {
        assert_eq!(ps_line("  45680   0:01.25\n"), Some((45680, 1250.0)));
        assert_eq!(ps_line("100 1:02:03.50"), Some((100, 3_723_500.0)));
        assert_eq!(ps_line("100 2-00:00:01.00"), Some((100, 172_801_000.0)));
        assert_eq!(ps_line(""), None);
        assert_eq!(ps_line("x 0:01.00"), None);
    }

    #[test]
    fn proc_files_read_as_kb_and_milliseconds() {
        assert_eq!(statm_kb("5000 1200 300 1 0 900 0"), Some(4800));
        let stat = "42 (tiles pane) S 1 42 42 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 3 0";
        assert_eq!(stat_cpu_ms(stat), Some(3000.0));
        assert_eq!(stat_cpu_ms("garbage"), None);
    }

    #[test]
    fn a_trace_writes_time_event_and_fields() {
        let dir = std::env::temp_dir().join(format!("tiles-pane-trace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trace.txt");
        let trace = Trace::open(Some(&path), std::time::Instant::now()).unwrap();
        trace.line("write", format_args!("update=3 kind=hover bytes=10"));
        let text = std::fs::read_to_string(&path).unwrap();
        let words: Vec<&str> = text.split_whitespace().collect();
        assert!(words[0].parse::<f64>().is_ok());
        assert_eq!(words[1..], ["write", "update=3", "kind=hover", "bytes=10"]);
        assert!(!Trace::open(None, std::time::Instant::now()).unwrap().on());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_raw_file_takes_one_update_whole() {
        let dir = std::env::temp_dir().join(format!("tiles-pane-raw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, raw) = (dir.join("trace.txt"), dir.join("update.bin"));
        let trace = Trace::open(Some(&path), std::time::Instant::now())
            .unwrap()
            .raw_to(Some(raw.clone()))
            .unwrap();
        trace.raw(4, b"\x1b[2Jfirst");
        trace.raw(5, b"second");
        assert_eq!(std::fs::read(&raw).unwrap(), b"\x1b[2Jfirst");
        let mode = std::fs::metadata(&raw).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the raw file is its owner's alone");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with(" raw update=4 bytes=9\n"), "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_raw_file_that_is_already_there_is_refused_and_kept() {
        let dir = std::env::temp_dir().join(format!("tiles-pane-raw-there-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, raw) = (dir.join("trace.txt"), dir.join("update.bin"));
        std::fs::write(&raw, b"kept").unwrap();
        let opened = Trace::open(Some(&path), std::time::Instant::now())
            .unwrap()
            .raw_to(Some(raw.clone()));
        let kept = std::fs::read(&raw).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let why = opened.unwrap_err();
        assert!(why.starts_with("cannot create the raw file "), "{why}");
        assert!(why.contains("update.bin"), "{why}");
        assert_eq!(kept, b"kept");
    }

    #[test]
    fn a_trace_with_no_file_writes_no_raw_file() {
        let dir = std::env::temp_dir().join(format!("tiles-pane-raw-off-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let raw = dir.join("update.bin");
        let trace = Trace::open(None, std::time::Instant::now())
            .unwrap()
            .raw_to(Some(raw.clone()))
            .unwrap();
        trace.raw(4, b"\x1b[2Jfirst");
        assert!(!raw.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
