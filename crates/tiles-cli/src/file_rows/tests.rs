//! Every refusal of a file source's path (ADR-170): outside the working
//! folder, a symlink out of it, a folder, a FIFO, a socket, a device, a
//! missing file, an oversized one, and a component swapped for a symlink
//! after the check. None names the path or the folder.

use std::ffi::OsStr;
use std::os::unix::fs::symlink;
use std::path::Path;

use rustix::fs::FileType;
use tiles_intent::source::{FileSource, MAX_FILE_BYTES};

use super::{Scratch, kind_refusal, read_beneath, read_in};

const ROWS: &str = "week,signups\nW1,412\nW2,380\n";

fn source(path: &str) -> FileSource {
    FileSource { path: path.into() }
}

/// The refusal of `path` read in `root`, checked to name neither.
fn refused(root: &Path, path: &str) -> String {
    let e = read_in(root, &source(path)).expect_err(path).to_string();
    assert!(e.starts_with("data.file"), "{e}");
    assert!(
        !e.contains(&*root.to_string_lossy()),
        "names the folder: {e}"
    );
    let shown = Path::new(path).file_name().unwrap_or_default();
    assert!(
        !e.contains(&*shown.to_string_lossy()),
        "names the file: {e}"
    );
    e
}

#[test]
fn a_file_in_the_folder_is_read_by_a_relative_or_absolute_path() {
    let dir = Scratch::new("inside");
    std::fs::create_dir(dir.0.join("out")).unwrap();
    std::fs::write(dir.0.join("out/signups.csv"), ROWS).unwrap();
    let table = read_in(&dir.0, &source("out/signups.csv")).expect("relative");
    assert_eq!(table.rows().len(), 2);
    let absolute = dir.0.join("out/signups.csv");
    assert!(read_in(&dir.0, &source(absolute.to_str().unwrap())).is_ok());
    assert!(read_in(&dir.0, &source("out/../out/./signups.csv")).is_ok());
}

#[test]
fn a_path_outside_the_folder_is_refused() {
    let dir = Scratch::new("root");
    let other = Scratch::new("other");
    std::fs::create_dir(dir.0.join("work")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    std::fs::write(other.0.join("rows.csv"), ROWS).unwrap();
    let work = dir.0.join("work");
    assert!(refused(&work, "../rows.csv").contains("outside the working folder"));
    let elsewhere = other.0.join("rows.csv");
    assert!(refused(&work, elsewhere.to_str().unwrap()).contains("outside the working folder"));
}

#[test]
fn a_symlink_out_of_the_folder_is_refused_and_one_within_it_is_followed() {
    let dir = Scratch::new("links");
    let other = Scratch::new("links-out");
    std::fs::write(other.0.join("secret.csv"), ROWS).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    symlink(other.0.join("secret.csv"), dir.0.join("out.csv")).unwrap();
    symlink(&other.0, dir.0.join("away")).unwrap();
    symlink(dir.0.join("rows.csv"), dir.0.join("in.csv")).unwrap();
    assert!(refused(&dir.0, "out.csv").contains("symlink leads out"));
    assert!(refused(&dir.0, "away/secret.csv").contains("outside"));
    assert!(read_in(&dir.0, &source("in.csv")).is_ok());
}

#[test]
fn a_folder_a_fifo_and_a_socket_are_refused_without_being_opened() {
    let dir = Scratch::new("kinds");
    std::fs::create_dir(dir.0.join("folder.csv")).unwrap();
    assert!(refused(&dir.0, "folder.csv").contains("is a folder"));
    // `mkfifo` makes the pipe in the test only: Tiles runs no command.
    let made = std::process::Command::new("mkfifo")
        .arg(dir.0.join("pipe.csv"))
        .status()
        .unwrap();
    assert!(made.success());
    // Opening a FIFO with no writer would block; the look before the open
    // refuses it first, so this returns.
    assert!(refused(&dir.0, "pipe.csv").contains("named pipe"));
    let _listener = std::os::unix::net::UnixListener::bind(dir.0.join("sock.jsonl")).unwrap();
    assert!(refused(&dir.0, "sock.jsonl").contains("socket"));
}

#[test]
fn a_device_is_refused_by_kind() {
    // Making a device node needs root, so the kind itself is checked; the
    // look that decides it is the same `statat` the FIFO test passes.
    for kind in [FileType::CharacterDevice, FileType::BlockDevice] {
        let e = kind_refusal(kind).expect("refused").to_string();
        assert!(e.contains("is a device"), "{e}");
    }
    assert!(kind_refusal(FileType::RegularFile).is_none());
    assert!(
        kind_refusal(FileType::Unknown)
            .unwrap()
            .to_string()
            .contains("not a regular file")
    );
}

#[test]
fn a_missing_file_and_a_bad_extension_say_what_to_do() {
    let dir = Scratch::new("missing");
    assert!(refused(&dir.0, "nowhere.csv").contains("write the rows to a file there first"));
    std::fs::write(dir.0.join("rows.txt"), ROWS).unwrap();
    assert!(refused(&dir.0, "rows.txt").contains(".csv, .json or .jsonl"));
    std::fs::write(dir.0.join(".env"), "KEY=value\n").unwrap();
    let e = refused(&dir.0, ".env");
    assert!(!e.contains("KEY"), "{e}");
}

/// The extension of the file a symlink resolves to must give the format the
/// named path gives, so a link named like rows never reads a `.env` or
/// reads JSON as CSV.
#[test]
fn a_symlink_to_a_file_of_another_extension_is_refused() {
    let dir = Scratch::new("ext-links");
    std::fs::write(dir.0.join(".env"), "API_KEY=sk-secret\n").unwrap();
    std::fs::write(dir.0.join("rows.json"), r#"[{"a": "x", "b": 1}]"#).unwrap();
    std::fs::create_dir(dir.0.join("env")).unwrap();
    std::fs::create_dir(dir.0.join("json")).unwrap();
    symlink(dir.0.join(".env"), dir.0.join("env/rows.csv")).unwrap();
    symlink(dir.0.join("rows.json"), dir.0.join("json/rows.csv")).unwrap();
    for path in ["env/rows.csv", "json/rows.csv"] {
        let e = refused(&dir.0, path);
        assert!(e.starts_with("data.file.path "), "{e}");
        assert!(e.contains("another format"), "{e}");
        assert!(!e.contains("API_KEY") && !e.contains("secret"), "{e}");
        assert!(!e.contains(".env") && !e.contains("rows.json"), "{e}");
    }
    assert!(read_in(&dir.0, &source("rows.json")).is_ok());
}

#[test]
fn an_oversized_file_is_refused_before_it_is_read() {
    let dir = Scratch::new("big");
    let mut big = String::from("n\n");
    while big.len() <= MAX_FILE_BYTES {
        big.push_str("1\n");
    }
    std::fs::write(dir.0.join("big.csv"), &big).unwrap();
    assert!(refused(&dir.0, "big.csv").contains("byte limit"));
    big.truncate(MAX_FILE_BYTES);
    std::fs::write(dir.0.join("big.csv"), &big).unwrap();
    // At the limit it is read, and refused only for its rows.
    let e = refused(&dir.0, "big.csv");
    assert!(e.contains("over 10000 rows"), "{e}");
}

/// A component swapped for a symlink after the path was resolved: the walk
/// follows no symlink, so it refuses where a resolved path would have led
/// out.
#[test]
fn a_component_swapped_for_a_symlink_is_refused_not_followed() {
    let dir = Scratch::new("swap");
    let other = Scratch::new("swap-out");
    std::fs::write(other.0.join("rows.csv"), ROWS).unwrap();
    symlink(&other.0, dir.0.join("sub")).unwrap();
    symlink(other.0.join("rows.csv"), dir.0.join("rows.csv")).unwrap();
    let root = std::fs::canonicalize(&dir.0).unwrap();
    for parts in [
        vec![OsStr::new("sub"), OsStr::new("rows.csv")],
        vec![OsStr::new("rows.csv")],
    ] {
        let e = read_beneath(&root, &parts)
            .expect_err("followed a symlink")
            .to_string();
        assert!(e.contains("changed while Tiles opened it"), "{e}");
    }
    std::fs::remove_file(dir.0.join("rows.csv")).unwrap();
    std::fs::write(dir.0.join("rows.csv"), ROWS).unwrap();
    assert!(read_beneath(&root, &[OsStr::new("rows.csv")]).is_ok());
}

#[test]
fn rows_that_break_a_rule_are_refused_by_the_reader() {
    let dir = Scratch::new("rules");
    std::fs::write(dir.0.join("rows.csv"), "a,b\nx,1\ny,secret\n").unwrap();
    let e = refused(&dir.0, "rows.csv");
    assert!(!e.contains("secret"), "{e}");
    std::fs::write(dir.0.join("rows.jsonl"), b"{\"a\": \"\xff\"}\n").unwrap();
    assert!(refused(&dir.0, "rows.jsonl").contains("not UTF-8"));
}

/// Whether a file outside the folder exists must not show in the refusal,
/// so a model cannot probe for files there: both get the one refusal.
#[test]
fn a_path_outside_the_folder_is_refused_alike_whether_or_not_it_exists() {
    let dir = Scratch::new("probe");
    let other = Scratch::new("probe-out");
    std::fs::create_dir(dir.0.join("sub")).unwrap();
    std::fs::write(dir.0.join("exists.csv"), ROWS).unwrap();
    std::fs::write(other.0.join("exists.csv"), ROWS).unwrap();
    let sub = dir.0.join("sub");
    let existing = refused(&sub, "../exists.csv");
    assert!(
        existing.contains("outside the working folder"),
        "{existing}"
    );
    assert_eq!(refused(&sub, "../missing.csv"), existing);
    let absent = other.0.join("missing.csv");
    let present = other.0.join("exists.csv");
    assert_eq!(refused(&sub, absent.to_str().unwrap()), existing);
    assert_eq!(refused(&sub, present.to_str().unwrap()), existing);
    // A missing target reached through a symlink out of the folder, a
    // folder link or a dangling file link, is refused the same way.
    symlink(&other.0, sub.join("away")).unwrap();
    symlink(other.0.join("missing.csv"), sub.join("gone.csv")).unwrap();
    assert_eq!(refused(&sub, "away/missing.csv"), existing);
    assert_eq!(refused(&sub, "gone.csv"), existing);
    // A missing file inside the folder still says to write it first.
    assert!(refused(&sub, "missing.csv").contains("write the rows to a file there first"));
}
