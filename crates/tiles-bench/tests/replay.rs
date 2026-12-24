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

/// Each line's bench name and bytes written.
fn benches(lines: &[String]) -> Vec<(String, usize)> {
    lines
        .iter()
        .map(|line| {
            let rest = line.strip_prefix("bench ").unwrap();
            let (name, rest) = rest.split_once(": ok, ").unwrap();
            let bytes = rest.strip_suffix(" bytes").unwrap().parse().unwrap();
            (name.to_string(), bytes)
        })
        .collect()
}

#[test]
fn the_painter_paints_every_session_on_every_route() {
    let got = benches(&once("bench-paint"));
    assert_eq!(got.len(), 5 * 3, "{got:?}");
    for (name, bytes) in &got {
        assert!(name.starts_with("paint/"), "{name}");
        assert!(*bytes > 0, "{name} wrote nothing");
    }
}

#[test]
fn the_stream_splits_and_pipes_every_session_on_every_sink() {
    let got = benches(&once("bench-stream"));
    assert_eq!(got.len(), 5 + 5 * 3, "{got:?}");
    for (name, bytes) in &got {
        assert!(name.starts_with("stream/"), "{name}");
        assert!(*bytes > 0, "{name} wrote nothing");
    }
}
