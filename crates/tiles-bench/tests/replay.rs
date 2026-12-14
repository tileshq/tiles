//! Each bench replays its sessions once without a panic and writes bytes,
//! so a change that breaks a bench fails the tests, not only the bench job.

use std::process::Command;

/// The lines `bin` prints when it replays each bench once.
fn once(bin: &str) -> Vec<String> {
    let out = Command::new(bin).output().unwrap();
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
    let got = benches(&once(env!("CARGO_BIN_EXE_bench-paint")));
    assert_eq!(got.len(), 5 * 3, "{got:?}");
    for (name, bytes) in &got {
        assert!(name.starts_with("paint/"), "{name}");
        assert!(*bytes > 0, "{name} wrote nothing");
    }
}

#[test]
fn the_stream_splits_and_pipes_every_session_on_every_sink() {
    let got = benches(&once(env!("CARGO_BIN_EXE_bench-stream")));
    assert_eq!(got.len(), 5 + 5 * 3, "{got:?}");
    for (name, bytes) in &got {
        assert!(name.starts_with("stream/"), "{name}");
        assert!(*bytes > 0, "{name} wrote nothing");
    }
}

#[test]
fn a_word_keeps_only_its_benches() {
    let out = Command::new(env!("CARGO_BIN_EXE_bench-stream"))
        .arg("split/codex")
        .output()
        .unwrap();
    let lines: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(benches(&lines).len(), 1, "{lines:?}");
}
