//! What `tiles run` asks of the agent, without the launch waiting for it:
//! its answers are kept by the program's path, size and times, and asked
//! again when any of them changes (a build with the `compose` feature). Kept
//! only for a program that is certainly itself and starts no other.
//!
//! `OpenCode`'s flags depend on its `--help` (ADR-029), so the launch waits
//! for that one when nothing is kept. A version only leads to a line, which
//! is printed once the session is over.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};

use serde::{Deserialize, Serialize};

use crate::harness::Harness;
use crate::opencode::{self, Cli};

/// Longest file of answers read.
const MAX_FILE: u64 = 64 * 1024;
/// Most programs kept.
const MAX_KEPT: usize = 32;
/// The smallest program whose answers are kept: a version manager's native
/// shim is a few megabytes, an agent that is its own program tens of them.
const MIN_PROGRAM: u64 = 16 * 1024 * 1024;
/// Folders whose programs start another one.
const MANAGERS: [&str; 10] = [
    "shims", ".asdf", "asdf", "mise", ".nvm", ".volta", "volta", ".proto", ".nodenv", ".fnm",
];

/// A program as its answers are kept by: size, then change times.
type Print = (u64, i64, i64, i64, i64);

/// One program's answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    print: Print,
    /// `OpenCode`'s command line: whether it is the launcher.
    launcher: Option<bool>,
    version: Option<String>,
}

type File = BTreeMap<PathBuf, Kept>;

static ONE: Mutex<()> = Mutex::new(());

fn file() -> Option<PathBuf> {
    crate::serve::cache_dir()
        .ok()
        .map(|d| d.join("agents.json"))
}

/// The kept answers; none for a file that is not whole or not one.
fn load() -> File {
    let read = || -> Option<File> {
        let file = file()?;
        if !std::fs::symlink_metadata(&file).ok()?.is_file() {
            return None;
        }
        let mut text = Vec::new();
        let open = std::fs::File::open(file).ok()?;
        open.take(MAX_FILE).read_to_end(&mut text).ok()?;
        serde_json::from_slice(&text).ok()
    };
    read().unwrap_or_default()
}

/// Whether `head` starts a program of the system's own format, so not a
/// script: ELF, or Mach-O of one or of several processors.
fn native(head: [u8; 4]) -> bool {
    head == *b"\x7fELF"
        || matches!(
            u32::from_be_bytes(head),
            0xcffa_edfe | 0xcefa_edfe | 0xcafe_babe | 0xcafe_babf
        )
}

/// The program `name` runs, and what it is known by; `None` for a file that
/// may start another program, whose change its own size and times do not
/// show: a script, a small file, one of another name, one in a version
/// manager's folder.
fn program(name: &str) -> Option<(PathBuf, Print)> {
    let path = std::fs::canonicalize(crate::which(name)?).ok()?;
    let managed = path
        .components()
        .any(|c| MANAGERS.iter().any(|m| c.as_os_str() == *m));
    if managed || path.file_name()? != name {
        return None;
    }
    let m = std::fs::metadata(&path).ok()?;
    let mut head = [0u8; 4];
    let mut open = std::fs::File::open(&path).ok()?;
    open.read_exact(&mut head).ok()?;
    if !m.is_file() || m.len() < MIN_PROGRAM || !native(head) {
        return None;
    }
    let print = (
        m.size(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    );
    Some((path, print))
}

/// Keeps `change` to the answers of the program `name` is now, where that is
/// still `print`.
fn keep(name: &str, print: Print, change: impl FnOnce(&mut Kept)) {
    let (Some(file), Some((path, now))) = (file(), program(name)) else {
        return;
    };
    if now != print {
        return;
    }
    // Two questions of one launch can answer at once.
    let _one = ONE.lock();
    let mut all = load();
    if all.len() >= MAX_KEPT && !all.contains_key(&path) {
        all.clear();
    }
    let one = all.entry(path).or_default();
    if one.print != print {
        *one = Kept {
            print,
            ..Kept::default()
        };
    }
    change(one);
    if let Ok(text) = serde_json::to_vec(&all) {
        let _ = crate::addons::write_file(&file, &text);
    }
}

/// What is asked while the terminal is queried and the engine loads, as
/// `run.rs`'s own in a build without the feature.
pub struct Asked {
    harness: Harness,
    cli: Option<Cli>,
    help: Option<mpsc::Receiver<Option<Cli>>>,
    kept: Option<String>,
    version: Option<mpsc::Receiver<Option<String>>>,
    update: Option<crate::update::Pending>,
}

/// Runs `ask` in a thread.
fn ask<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (to, from) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = to.send(ask());
    });
    from
}

impl Asked {
    /// `composed`: whether the session will likely be composed; any other
    /// run asks and waits as a build without the feature does.
    pub fn start(harness: Harness, dry_run: bool, composed: bool) -> Self {
        let name = harness.name();
        let wanted = !dry_run && composed;
        let found = wanted.then(|| program(name)).flatten();
        let print = found.as_ref().map(|(_, p)| *p);
        let kept = found
            .and_then(|(path, print)| load().remove(&path).filter(|k| k.print == print))
            .unwrap_or_default();
        let cli = kept.launcher.map(
            |launcher| {
                if launcher { Cli::Launcher } else { Cli::Public }
            },
        );
        let help = move || {
            let cli = opencode::read_cli(Path::new(name));
            if let (Some(cli), Some(print)) = (cli, print) {
                keep(name, print, |k| k.launcher = Some(cli == Cli::Launcher));
            }
            cli
        };
        let version = move || {
            let version = crate::proved::read(Path::new(name));
            if let (Some(v), Some(print)) = (&version, print) {
                keep(name, print, |k| k.version = Some(v.clone()));
            }
            version
        };
        let help = (harness == Harness::OpenCode && cli.is_none()).then(|| ask(help));
        Self {
            harness,
            cli,
            help,
            version: kept.version.is_none().then(|| ask(version)),
            kept: kept.version,
            update: (!dry_run).then(crate::update::Pending::start),
        }
    }

    /// The `OpenCode` command line: the kept one, else once its `--help`
    /// answered.
    pub fn opencode(&mut self) -> Option<Cli> {
        if let Some(help) = self.help.take() {
            self.cli = help.recv().ok().flatten();
        }
        self.cli
    }

    /// The lines for the user: a version Tiles was not proved on, and the
    /// update notice, from the answers already in. With `wait`, as for a dry
    /// run, from every answer.
    pub fn lines(&mut self, wait: bool) -> Vec<String> {
        if let Some(version) = self.version.take() {
            self.kept = if wait {
                version.recv().ok().flatten()
            } else {
                version.try_recv().ok().flatten()
            };
        }
        let version = self
            .kept
            .as_deref()
            .filter(|v| opencode::version_of(v).as_deref() == Some(*v));
        let mut out: Vec<String> = crate::proved::run_line(self.harness, self.cli, version)
            .into_iter()
            .collect();
        out.extend(
            self.update
                .take()
                .and_then(|u| if wait { u.notice() } else { u.ready() }),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::native;

    #[test]
    fn a_script_is_not_a_program_of_its_own() {
        assert!(native(*b"\x7fELF"));
        assert!(native([0xcf, 0xfa, 0xed, 0xfe]));
        assert!(native([0xca, 0xfe, 0xba, 0xbe]));
        assert!(!native(*b"#!/b"));
        assert!(!native(*b"\n#!/"));
    }
}
