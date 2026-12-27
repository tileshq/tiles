//! The sixel stream of each bench session, replayed again and again, takes
//! no fresh memory from the system once the first replay has run.
//!
//! Each buffer as large as the picture that the sink and the encoder make
//! and drop for every picture (a copy, a pixel per colour) adds to what the
//! C allocator frees at once: past its threshold it gives the top of its
//! heap back to the system after each picture and has every page faulted in
//! again, zeroed, for the next. On the claude session that was some 14,000
//! pages a replay, and its bench 13 ms slower than the base's 74 ms in CI
//! (ADR-181) with the encoder itself faster. The faults are counted, not
//! timed, so the check does not hang on the machine's speed or load; the
//! replays run on the process's main thread, as the bench runs them.
//!
//! Where the system gives no fault count (`/proc/self/stat`), it says so
//! and checks nothing.

use tiles_bench::session::Session;
use tiles_bench::stream;
use tiles_term::compose::route::Sink;

/// Replays counted after the first, which fills the heap.
const REPLAYS: u64 = 3;

/// Most page faults a replay may take after the first. A replay that keeps
/// its heap takes none to a few dozen (a frame or a picture larger than any
/// before); one whose heap is given back and faulted in again takes
/// thousands.
const MOST: u64 = 500;

/// The minor page faults this process has taken so far.
fn faults() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The fields after the command's name, which closes with the last ')':
    // state, ppid, pgrp, session, tty_nr, tpgid, flags, minflt.
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(7)?
        .parse()
        .ok()
}

fn main() {
    if faults().is_none() {
        println!("sixel_faults: this system counts no page faults; nothing checked");
        return;
    }
    let mut over = Vec::new();
    for session in &Session::all() {
        stream::pipe(session, Sink::Sixel, |_| {});
        let before = faults().unwrap_or_default();
        for _ in 0..REPLAYS {
            stream::pipe(session, Sink::Sixel, |_| {});
        }
        let each = faults().unwrap_or_default().saturating_sub(before) / REPLAYS;
        println!(
            "sixel_faults: {} takes {each} page faults a replay",
            session.name
        );
        if each > MOST {
            over.push((session.name, each));
        }
    }
    assert!(
        over.is_empty(),
        "replays of the sixel stream that take more than {MOST} page faults each: {over:?}"
    );
}
