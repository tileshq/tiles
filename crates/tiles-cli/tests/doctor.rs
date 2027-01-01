//! `tiles doctor` into a reader that has gone, as `tiles doctor | head -1`
//! leaves it once `head` has its line: doctor stops printing without a word
//! and exits 1, as `tiles setup` does on a write that fails, and never
//! panics on the broken pipe.

use std::path::Path;
use std::process::{Command, Stdio};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

#[test]
fn doctor_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = std::env::temp_dir().join(format!("tiles-doctor-pipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["home", "config", "cache"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let (reader, writer) = std::io::pipe().unwrap();
    // Gone before doctor writes a byte: what `head -1` does once it has its
    // line, on every run and not only when it wins the race.
    drop(reader);
    let out = Command::new(TILES)
        .arg("doctor")
        .env_clear()
        .env("HOME", root.join("home"))
        .env(
            "PATH",
            format!(
                "{}:/usr/bin:/bin",
                Path::new(TILES).parent().unwrap().display()
            ),
        )
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_STATE_DIR", root.join("config"))
        .env("TILES_CACHE_DIR", root.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.is_empty(), "{said}");
    assert_eq!(out.status.code(), Some(1), "{said}");
}
