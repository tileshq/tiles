//! `tiles omni set-key`'s hidden key question at a real terminal: the binary
//! under test reads the key from a pseudo-terminal this test holds.

#![cfg(unix)]

use std::io::{Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustix::termios::LocalModes;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// Longest the question, or the end of the command, is waited for.
const WITHIN: Duration = Duration::from_secs(20);

/// Both ends of a new pseudo-terminal, neither the test's own terminal.
fn terminal() -> (std::fs::File, OwnedFd) {
    use rustix::fs::{Mode, OFlags};
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let path = ptsname(&master, Vec::new()).unwrap();
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
    let slave = rustix::fs::open(path.as_c_str(), flags, Mode::empty()).unwrap();
    (std::fs::File::from(master), slave)
}

/// What the terminal shows until `want` is in it.
fn wait_for(master: &mut std::fs::File, want: &str) -> String {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let ends = Instant::now() + WITHIN;
    let mut shown = Vec::new();
    while !String::from_utf8_lossy(&shown).contains(want) {
        assert!(
            Instant::now() < ends,
            "no {want:?} within {WITHIN:?}: {:?}",
            String::from_utf8_lossy(&shown)
        );
        let mut fds = [PollFd::new(&*master, PollFlags::IN)];
        let soon = Timespec::try_from(Duration::from_millis(50)).unwrap();
        if matches!(poll(&mut fds, Some(&soon)), Ok(n) if n > 0) {
            let mut chunk = [0; 512];
            let n = master.read(&mut chunk).unwrap_or(0);
            shown.extend_from_slice(&chunk[..n]);
        }
    }
    String::from_utf8_lossy(&shown).into_owned()
}

/// `tiles omni set-key` in a fresh home, with standard input on `slave`.
fn set_key(home: &std::path::Path, slave: &OwnedFd, stderr: Stdio) -> std::process::Child {
    let _ = std::fs::remove_dir_all(home);
    std::fs::create_dir_all(home).unwrap();
    Command::new(TILES)
        .args(["omni", "set-key", "https://acme.omniapp.co"])
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("CODEX_HOME", home.join("codex"))
        .env("TILES_UPDATE_CHECK", "off")
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stderr(stderr)
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

/// How `child` ended, or `None` if it still runs after [`WITHIN`]; it is
/// then stopped.
fn ended(child: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    let ends = Instant::now() + WITHIN;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        if Instant::now() > ends {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn echoes(slave: &OwnedFd) -> bool {
    rustix::termios::tcgetattr(slave)
        .unwrap()
        .local_modes
        .contains(LocalModes::ECHO)
}

/// Ctrl+C at the question cancels set-key and leaves the terminal echoing,
/// with nothing stored. It must not stop the process with echo off.
#[test]
fn ctrl_c_at_the_key_question_cancels_and_leaves_echo_on() {
    let home = std::env::temp_dir().join(format!("tiles-set-key-ctrl-c-{}", std::process::id()));
    let (mut master, slave) = terminal();
    assert!(echoes(&slave));
    let mut child = set_key(&home, &slave, Stdio::from(slave.try_clone().unwrap()));
    wait_for(&mut master, "(input hidden): ");
    master.write_all(b"partial\x03").unwrap();
    let status = ended(&mut child);
    let echo = echoes(&slave);
    let _ = std::fs::remove_dir_all(&home);
    let status = status.expect("set-key still waits after Ctrl+C");
    assert_eq!(status.code(), Some(130), "{status:?}");
    assert!(echo, "echo is off after set-key ended");
    let shown = wait_for(&mut master, "nothing was stored");
    assert!(
        shown.contains("tiles: cancelled; nothing was stored"),
        "{shown:?}"
    );
    assert!(!shown.contains("partial"), "{shown:?}");
}

/// Ctrl+C still cancels when nothing can be written to standard error: the
/// command exits 130 with echo on, and does not panic.
#[test]
fn ctrl_c_cancels_with_standard_error_closed() {
    let home = std::env::temp_dir().join(format!("tiles-set-key-closed-{}", std::process::id()));
    let (mut master, slave) = terminal();
    let mut child = set_key(&home, &slave, Stdio::piped());
    drop(child.stderr.take());
    // The question cannot be seen, so wait for echo to go off instead.
    let ends = Instant::now() + WITHIN;
    while echoes(&slave) && Instant::now() < ends {
        std::thread::sleep(Duration::from_millis(20));
    }
    master.write_all(b"partial\x03").unwrap();
    let status = ended(&mut child);
    let echo = echoes(&slave);
    let _ = std::fs::remove_dir_all(&home);
    let status = status.expect("set-key still waits after Ctrl+C");
    assert_eq!(status.code(), Some(130), "{status:?}");
    assert!(echo, "echo is off after set-key ended");
}
