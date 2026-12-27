//! Who runs `tiles copy` or `tiles save` for a card its chart result keeps
//! from the model (ADR-218, ADR-028): the person, typing the command in a
//! terminal of their own or clicking a button of the `tiles open` window, or
//! some other program, such as a coding tool's model in its shell.
//!
//! The person's command has a terminal for its input and output, or the
//! window as its parent, and no coding tool and no `tiles run` among the
//! processes above it. A model's shell command has its tool above it,
//! whatever variables it unsets. This is read from the process tree as it
//! stands, so a program that starts a process outside its own tree, as a
//! model with a full shell on the person's machine can, gets past it.

use std::io::IsTerminal as _;

use crate::harness::Harness;

/// Programs that run a coding tool's script, whose name is then the
/// script's: `node …/bin/codex.js`, `node …/bin/pi`.
const INTERPRETERS: [&str; 4] = ["node", "nodejs", "bun", "deno"];

/// Path parts that name a coding tool whose file is named otherwise: Claude
/// Code's own install keeps each version as a file named for it, and its npm
/// package runs as `cli.js`.
const HARNESS_PATHS: [(&str, &str); 3] = [
    ("/claude/versions/", "claude"),
    ("/@anthropic-ai/claude-code/", "claude"),
    ("/@openai/codex/", "codex"),
];

/// The most processes read above this one; a longer chain is not known.
const MOST_ABOVE: usize = 64;

/// One process above this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// Its id.
    pub pid: u32,
    /// Its arguments, its program first: exact on Linux, and on macOS as
    /// `ps` prints them, split at white space.
    pub argv: Vec<String>,
    /// Its executable's path, where the system tells it (Linux).
    pub exe: Option<String>,
}

/// This command's caller, as the process tree and its standard streams
/// tell it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    /// Whether its input and its output are both a terminal.
    pub terminal: bool,
    /// The processes above it, its parent first.
    pub above: Vec<Process>,
    /// Why that list stops short of the first process, when it does.
    pub unknown: Option<String>,
}

impl Caller {
    /// This process's caller. In debug builds `TILES_TEST_ABOVE_STOP` in
    /// `env` names a process whose own ancestors are left out, so a test
    /// reads only the processes it started; release builds read the whole
    /// tree.
    pub fn here(env: crate::picture::Env<'_>) -> Self {
        let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        let stop = env("TILES_TEST_ABOVE_STOP")
            .filter(|_| cfg!(debug_assertions))
            .and_then(|v| v.trim().parse::<u32>().ok());
        let (above, unknown) = above(std::os::unix::process::parent_id(), stop, &read);
        Self {
            terminal,
            above,
            unknown,
        }
    }

    /// Whether the person runs this command: with no coding tool and no
    /// `tiles run` above it, and in a terminal or from the `tiles open`
    /// window.
    ///
    /// # Errors
    ///
    /// Why not, as what follows "this command": "runs under claude".
    pub fn persons(&self) -> Result<(), String> {
        if let Some(why) = &self.unknown {
            return Err(format!("cannot tell which programs run it, since {why}"));
        }
        if let Some(tool) = self.above.iter().find_map(harness) {
            return Err(format!("runs under {tool}"));
        }
        if self.terminal || self.above.first().is_some_and(is_window) {
            return Ok(());
        }
        Err("has no terminal for its input and output".to_string())
    }
}

/// The coding tool `p` is, or `tiles run`, by its program's name: its first
/// argument's file name, or its script's for an interpreter, or its
/// executable's path. The coding tools are [`Harness`]'s programs.
fn harness(p: &Process) -> Option<&'static str> {
    let mut words = p.argv.iter().map(String::as_str);
    let program = words.next()?;
    let mut rest = words.skip_while(|w| w.starts_with('-'));
    if stem(program) == "tiles" {
        return (rest.next() == Some("run")).then_some("tiles run");
    }
    let script = INTERPRETERS
        .contains(&stem(program).as_str())
        .then(|| rest.next())
        .flatten();
    [Some(program), script, p.exe.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|path| {
            Harness::from_name(&stem(path))
                .map(Harness::name)
                .or_else(|| {
                    HARNESS_PATHS
                        .iter()
                        .find(|(part, _)| path.contains(part))
                        .map(|(_, h)| *h)
                })
        })
}

/// `path`'s file name, lower-cased, without a script's or program's
/// extension.
fn stem(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    for ext in [".js", ".mjs", ".cjs", ".exe"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    name
}

/// Whether `p` is the `tiles open` window: the system's `osascript` running
/// `window.js`, whose buttons are the person's click.
fn is_window(p: &Process) -> bool {
    let start = format!(
        "{} -l JavaScript -e {}",
        crate::window::OSASCRIPT,
        crate::window::MARK
    );
    p.argv.join(" ").starts_with(&start)
}

/// Reads process `pid`: itself and its parent's id.
type Read<'a> = dyn Fn(u32) -> Result<(Process, u32), String> + 'a;

/// The processes from `pid` up, nearest first, ending with the first
/// process or before `stop`, and why the list stops short when it does.
fn above(pid: u32, stop: Option<u32>, read: &Read<'_>) -> (Vec<Process>, Option<String>) {
    let mut out = Vec::new();
    let mut at = pid;
    while at != 0 && Some(at) != stop {
        if out.len() == MOST_ABOVE {
            return (
                out,
                Some(format!("more than {MOST_ABOVE} processes run it")),
            );
        }
        match read(at) {
            Ok((p, parent)) => {
                out.push(p);
                if at == 1 || parent == at {
                    break;
                }
                at = parent;
            }
            Err(e) => return (out, Some(e)),
        }
    }
    (out, None)
}

/// Process `pid` and its parent's id, from `/proc` on Linux.
#[cfg(target_os = "linux")]
fn read(pid: u32) -> Result<(Process, u32), String> {
    let gone = |e: std::io::Error| format!("process {pid} could not be read: {e}");
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).map_err(gone)?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).map_err(gone)?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    let parent =
        parent_in_stat(&stat).ok_or_else(|| format!("process {pid}'s parent is not known"))?;
    let argv = cmdline
        .split(|b| *b == 0)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    Ok((Process { pid, argv, exe }, parent))
}

/// The parent's id in a `/proc/<pid>/stat` line: the second field after
/// the command name, which ends at the line's last `)`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parent_in_stat(stat: &str) -> Option<u32> {
    let (_, after) = stat.rsplit_once(')')?;
    after.split_whitespace().nth(1)?.parse().ok()
}

/// Process `pid` and its parent's id, as the system's `ps` lists them, on
/// macOS and other systems with no `/proc`.
#[cfg(not(target_os = "linux"))]
fn read(pid: u32) -> Result<(Process, u32), String> {
    let out = std::process::Command::new(PS)
        .args(["-ww", "-o", "ppid=,command=", "-p", &pid.to_string()])
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("{PS} could not run: {e}"))?;
    if !out.status.success() {
        return Err(format!("{PS} did not list process {pid}"));
    }
    let (parent, argv) = ps_line(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| format!("{PS} did not list process {pid}'s parent"))?;
    Ok((
        Process {
            pid,
            argv,
            exe: None,
        },
        parent,
    ))
}

/// The system's `ps`, by its path, so no program on `PATH` stands in.
#[cfg(not(target_os = "linux"))]
const PS: &str = "/bin/ps";

/// A `ps -o ppid=,command=` listing of one process: its parent's id, then
/// its command split at white space. The id comes first, so no argument can
/// stand in for it.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn ps_line(said: &str) -> Option<(u32, Vec<String>)> {
    let said = said.trim_start();
    let (parent, command) = said.split_once(char::is_whitespace).unwrap_or((said, ""));
    let parent = parent.parse().ok()?;
    Some((
        parent,
        command.split_whitespace().map(String::from).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{Caller, Process, above, harness, parent_in_stat, ps_line, stem};

    fn process(pid: u32, command: &str) -> Process {
        Process {
            pid,
            argv: command.split_whitespace().map(String::from).collect(),
            exe: None,
        }
    }

    fn caller(terminal: bool, above: &[&str]) -> Caller {
        Caller {
            terminal,
            above: above
                .iter()
                .enumerate()
                .map(|(i, c)| process(100 - u32::try_from(i).unwrap(), c))
                .collect(),
            unknown: None,
        }
    }

    /// The person types it in a terminal of their own, under a shell, a
    /// multiplexer and the terminal app, and it runs.
    #[test]
    fn a_command_typed_in_the_persons_terminal_is_theirs() {
        for chain in [
            &[
                "-zsh",
                "login -pfl alice /bin/bash -c exec -la zsh /bin/zsh",
                "/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal",
                "/sbin/launchd",
            ][..],
            &[
                "/bin/zsh -l",
                "tmux new -s claude",
                "/Applications/Ghostty.app/Contents/MacOS/ghostty",
                "/sbin/launchd",
            ][..],
            &[
                "bash",
                "sshd: alice@pts/0",
                "/usr/sbin/sshd -D",
                "/sbin/init",
            ][..],
        ] {
            assert_eq!(caller(true, chain).persons(), Ok(()), "{chain:?}");
        }
    }

    /// A model's shell command runs under its coding tool, or under `tiles
    /// run`, however each is installed, and with a terminal or without.
    #[test]
    fn a_command_under_a_coding_tool_or_tiles_run_is_not_the_persons() {
        for (chain, tool) in [
            (&["/bin/zsh -c tiles save", "claude --resume"][..], "claude"),
            (
                &[
                    "/bin/bash -c tiles save",
                    "/Users/alice/.local/share/claude/versions/2.1.358 -p hi",
                ][..],
                "claude",
            ),
            (
                &[
                    "bash",
                    "node --no-warnings /usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js",
                ][..],
                "claude",
            ),
            (
                &[
                    "/bin/bash -lc tiles save a1b2c3",
                    "/opt/codex/codex-aarch64-apple-darwin app-server",
                    "node /Users/alice/.local/bin/codex.js",
                ][..],
                "codex",
            ),
            (
                &[
                    "/bin/zsh -c tiles save",
                    "/Users/alice/.codex/packages/standalone/releases/0.180.0/bin/codex app-server",
                ][..],
                "codex",
            ),
            (
                &["sh -c tiles copy", "/Users/alice/.opencode/bin/opencode"][..],
                "opencode",
            ),
            (&["bash", "node /opt/homebrew/bin/pi"][..], "pi"),
            (&["bash", "/Users/alice/bin/Claude"][..], "claude"),
            (
                &[
                    "/bin/zsh -c tiles save",
                    "/Users/alice/my agent/bin/odd-name",
                    "/opt/homebrew/bin/tiles run --terminal ghostty odd-name",
                ][..],
                "tiles run",
            ),
        ] {
            for terminal in [true, false] {
                assert_eq!(
                    caller(terminal, chain).persons(),
                    Err(format!("runs under {tool}")),
                    "{chain:?}"
                );
            }
        }
    }

    /// Claude Code's own install names its file for its version: on Linux the
    /// executable's path tells it even when it was started by another name.
    #[test]
    fn a_coding_tool_is_known_by_its_executable_too() {
        let mut c = caller(true, &["bash", "2.1.358 --continue"]);
        assert_eq!(c.persons(), Ok(()), "the name alone tells nothing");
        c.above[1].exe = Some("/home/alice/.local/share/claude/versions/2.1.358".into());
        assert_eq!(c.persons(), Err("runs under claude".into()));
    }

    /// Words that merely hold a tool's name, a tmux session called claude or
    /// a script argument, are no coding tool; only the program is.
    #[test]
    fn only_the_program_names_a_coding_tool() {
        for chain in [
            &["tmux new -s claude"][..],
            &["vim codex.js"][..],
            &["/bin/zsh /Users/alice/pi"][..],
            &["tiles pane a1b2c3"][..],
            &["python3 opencode"][..],
        ] {
            assert_eq!(caller(true, chain).persons(), Ok(()), "{chain:?}");
        }
        assert_eq!(stem("/a/b/Codex.JS"), "codex");
        assert_eq!(stem("claude"), "claude");
        assert!(harness(&process(1, "")).is_none());
    }

    /// With no terminal for its input and output, the only command that is
    /// the person's is a button of the `tiles open` window: the system's
    /// osascript running `window.js`, as Linux and macOS's `ps` give it.
    #[test]
    fn with_no_terminal_only_the_window_is_the_persons() {
        assert_eq!(
            caller(false, &["/bin/zsh", "/sbin/launchd"]).persons(),
            Err("has no terminal for its input and output".into())
        );
        let window = format!(
            "/usr/bin/osascript -l JavaScript -e {}\n// a plain-language comment",
            crate::window::SCRIPT.lines().next().unwrap()
        );
        let mut exact = process(90, "");
        exact.argv = [
            "/usr/bin/osascript",
            "-l",
            "JavaScript",
            "-e",
            crate::window::SCRIPT,
            "/c/a1b2c3.png",
        ]
        .map(String::from)
        .to_vec();
        for parent in [process(90, &window), exact] {
            let c = Caller {
                terminal: false,
                above: vec![parent, process(1, "/sbin/launchd")],
                unknown: None,
            };
            assert_eq!(c.persons(), Ok(()), "{c:?}");
            // Only as the parent, and only with no coding tool above it.
            let mut deeper = c.clone();
            deeper.above.insert(0, process(91, "/bin/sh -c tiles save"));
            assert!(deeper.persons().is_err(), "{deeper:?}");
            let mut under = c.clone();
            under.above.insert(1, process(92, "claude"));
            assert_eq!(under.persons(), Err("runs under claude".into()));
        }
        for other in [
            "/usr/bin/osascript -e display dialog",
            "osascript -l JavaScript -e // tiles open's window",
            "/usr/bin/osascript -l JavaScript -e ObjC.import('AppKit')",
        ] {
            let c = Caller {
                terminal: false,
                above: vec![process(90, other), process(1, "/sbin/launchd")],
                unknown: None,
            };
            assert!(c.persons().is_err(), "{other}");
        }
    }

    /// A tree that cannot be read whole is not the person's.
    #[test]
    fn a_process_tree_not_read_whole_is_not_the_persons() {
        let c = Caller {
            terminal: true,
            above: vec![process(9, "-zsh")],
            unknown: Some("process 8 could not be read: gone".into()),
        };
        let e = c.persons().unwrap_err();
        assert!(e.starts_with("cannot tell which programs run it"), "{e}");
    }

    /// The walk up: each process's parent in turn, to the first process,
    /// or to the process a test names; a read that fails ends it with why,
    /// and so does a chain too long to be real.
    #[test]
    fn the_walk_reads_each_parent_to_the_first_process() {
        let tree: HashMap<u32, (u32, &str)> = HashMap::from([
            (40, (30, "tiles save")),
            (30, (20, "-zsh")),
            (20, (1, "Terminal")),
            (1, (0, "/sbin/launchd")),
        ]);
        let read = |pid: u32| {
            tree.get(&pid)
                .map(|(parent, c)| (process(pid, c), *parent))
                .ok_or_else(|| format!("process {pid} could not be read"))
        };
        let (got, why) = above(30, None, &read);
        assert_eq!(why, None);
        assert_eq!(got.iter().map(|p| p.pid).collect::<Vec<_>>(), [30, 20, 1]);
        let (got, why) = above(30, Some(20), &read);
        assert_eq!((got.len(), why), (1, None), "stops before the named one");
        let (got, why) = above(41, None, &read);
        assert!(got.is_empty(), "{got:?}");
        assert_eq!(why.as_deref(), Some("process 41 could not be read"));

        let endless = |pid: u32| Ok((process(pid, "sh"), pid + 1));
        let (got, why) = above(2, None, &endless);
        assert_eq!(got.len(), 64);
        assert!(why.unwrap().contains("more than 64"));
        let own = |pid: u32| Ok((process(pid, "sh"), pid));
        assert_eq!(above(5, None, &own).0.len(), 1, "a process its own parent");
    }

    /// `/proc/<pid>/stat` and `ps` lines: the parent's id comes before any
    /// text a process chose, a command name with `)` and spaces included.
    #[test]
    fn the_parent_is_read_before_any_text_a_process_chose() {
        assert_eq!(
            parent_in_stat("812 (we ird) 3 (x)) S 77 812 812 0 -1"),
            Some(77)
        );
        assert_eq!(parent_in_stat("812 (sh"), None);
        assert_eq!(
            ps_line("  501 /bin/zsh -c tiles save\n 9 1 fake\n"),
            Some((
                501,
                ["/bin/zsh", "-c", "tiles", "save", "9", "1", "fake"]
                    .map(String::from)
                    .to_vec()
            ))
        );
        assert_eq!(ps_line("\n"), None);
        assert_eq!(ps_line("1"), Some((1, vec![])));
    }

    /// The real tree of this test: cargo's test runner is no coding tool
    /// by its own name, and the walk reads to the first process, or
    /// stops before a named one.
    #[test]
    #[cfg(debug_assertions)]
    fn here_reads_this_processs_own_tree() {
        if proc_hides_pids() {
            println!(
                "skipped: /proc is mounted with hidepid, so processes of other users above this one cannot be read"
            );
            return;
        }
        let parent = std::os::unix::process::parent_id().to_string();
        let stopped = Caller::here(&|k| (k == "TILES_TEST_ABOVE_STOP").then(|| parent.clone()));
        assert_eq!(stopped.unknown, None);
        assert!(
            stopped.above.is_empty(),
            "the stop is not listed: {stopped:?}"
        );
        let whole = Caller::here(&|_| None);
        assert_eq!(whole.unknown, None, "{whole:?}");
        assert!(!whole.above.is_empty(), "{whole:?}");
    }

    /// Whether `/proc` is mounted with a `hidepid` other than 0 or off, as
    /// `/proc/self/mountinfo` gives its mount's options after the ` - `.
    fn proc_hides_pids() -> bool {
        let Ok(info) = std::fs::read_to_string("/proc/self/mountinfo") else {
            return false;
        };
        info.lines().any(|line| {
            let Some((front, back)) = line.split_once(" - ") else {
                return false;
            };
            let mut back = back.split_whitespace();
            front.split_whitespace().nth(4) == Some("/proc")
                && back.next() == Some("proc")
                && back.nth(1).is_some_and(|options| {
                    options.split(',').any(|o| {
                        o.strip_prefix("hidepid=")
                            .is_some_and(|v| v != "0" && v != "off")
                    })
                })
        })
    }
}
