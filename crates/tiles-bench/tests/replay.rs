//! Each bench replays its sessions once without a panic and writes bytes,
//! so a change that breaks a bench fails the tests, not only the bench job.

use std::process::Command;

/// The lines the binary `bin` prints when it replays each bench once.
fn once(bin: &str) -> Vec<String> {
    let path = std::env::var(format!("CARGO_BIN_EXE_{bin}")).unwrap();
    let out = Command::new(path).output().unwrap();
    assert!(
        out.status.success(),
        "{bin}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// Each line's bench name and what it counts: bytes written, or the
/// pieces of work kept apart.
fn benches(lines: &[String]) -> Vec<(String, usize)> {
    lines
        .iter()
        .map(|line| {
            let rest = line.strip_prefix("bench ").unwrap();
            let (name, rest) = rest.split_once(": ok, ").unwrap();
            let (count, unit) = rest.split_once(' ').unwrap();
            let unit_is = if name.starts_with("stream/make/") {
                "pieces"
            } else {
                "bytes"
            };
            assert_eq!(unit, unit_is, "{line}");
            (name.to_string(), count.parse().unwrap())
        })
        .collect()
}

#[test]
fn the_stream_splits_and_pipes_every_session_on_every_sink() {
    let got = benches(&once("bench-stream"));
    let (made, own): (Vec<_>, Vec<_>) = got
        .iter()
        .partition(|(name, _)| name.starts_with("stream/make/"));
    assert_eq!(own.len(), 5 + 5 * 4, "{got:?}");
    for (name, count) in &own {
        assert!(name.starts_with("stream/"), "{name}");
        assert!(*count > 0, "{name} did nothing");
    }
    // Every pipe's line is followed by its maker's, pictures or none, so a
    // base and its head both have it; every session makes some on sixel.
    let pipes: Vec<_> = own
        .iter()
        .filter(|(name, _)| name.starts_with("stream/pipe/"))
        .collect();
    assert_eq!((pipes.len(), made.len()), (5 * 4, 5 * 4), "{got:?}");
    for (pipe, _) in pipes {
        let maker = pipe.replace("stream/pipe/", "stream/make/");
        let at = got.iter().position(|(n, _)| n == pipe).unwrap();
        assert_eq!(got.get(at + 1).map(|(n, _)| n), Some(&maker), "{pipe}");
    }
    for (name, count) in &made {
        if name.ends_with("/sixel") {
            assert!(*count > 0, "{name} made no picture");
        }
    }
}
