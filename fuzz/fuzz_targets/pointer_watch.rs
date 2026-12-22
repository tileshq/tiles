//! The person's keys on their way to a harness, through `tiles run`'s
//! pointer watcher (ADR-173). No panic; the reports found do not depend on
//! how the bytes were split between reads (the first byte picks the cut);
//! a report cut by a read has no start there, so it is never taken; and
//! the bytes passed are the input with exactly the reports taken left out,
//! every other byte in order.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tiles_term::pointer::{Report, Watch, pass};

/// Each report's kind, cell and absolute end.
fn found(reports: &[Report], offset: usize) -> Vec<(tiles_term::pointer::Kind, u16, u16, usize)> {
    reports
        .iter()
        .map(|r| (r.kind, r.col, r.row, r.end + offset))
        .collect()
}

fuzz_target!(|data: &[u8]| {
    let Some((&cut, bytes)) = data.split_first() else {
        return;
    };
    let whole = Watch::new().feed(bytes);
    let cut = usize::from(cut).min(bytes.len());
    let mut split = Watch::new();
    let first = split.feed(&bytes[..cut]);
    let second = split.feed(&bytes[cut..]);
    let mut both = found(&first, 0);
    both.extend(found(&second, cut));
    assert_eq!(found(&whole, 0), both);
    // Starts agree, but a report the cut runs through has none after it.
    let starts = first
        .iter()
        .map(|r| r.start)
        .chain(second.iter().map(|r| r.start.map(|x| x + cut)));
    for (w, s) in whole.iter().zip(starts) {
        let w_start = w.start.expect("a report in one read starts in it");
        if w_start < cut && w.end > cut {
            assert_eq!(s, None);
        } else {
            assert_eq!(s, Some(w_start));
        }
    }
    // Nothing taken: every byte passes. Every report taken: the input with
    // those bytes left out, the rest in order.
    assert_eq!(pass(bytes, &whole, |_| false), bytes);
    let left = pass(bytes, &whole, |_| true);
    let mut expect = Vec::new();
    let mut from = 0;
    for r in &whole {
        let start = r.start.expect("a report in one read starts in it");
        assert!(start >= from && start < r.end && r.end <= bytes.len());
        expect.extend_from_slice(&bytes[from..start]);
        from = r.end;
    }
    expect.extend_from_slice(&bytes[from..]);
    assert_eq!(left, expect);
    // Taken on the split, only the reports that start and end on one side
    // of the cut are left out.
    let mut kept = pass(&bytes[..cut], &first, |_| true);
    kept.extend(pass(&bytes[cut..], &second, |_| true));
    let mut expect = Vec::new();
    let mut from = 0;
    for r in &whole {
        let start = r.start.unwrap_or(0);
        if start < cut && r.end > cut {
            continue;
        }
        expect.extend_from_slice(&bytes[from..start]);
        from = r.end;
    }
    expect.extend_from_slice(&bytes[from..]);
    assert_eq!(kept, expect);
});
