//! The MCP server's life against its agent's: however the agent ends, the
//! `tiles mcp` it started ends with it, so nothing Tiles starts outlives the
//! session. The server reads its requests from a pipe the agent writes and
//! ends when that pipe closes; a session `tiles run` ends hangs up the
//! agent's terminal as well.
#![cfg(unix)]

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// How long the server may run on after its agent ended.
const ENDS_WITHIN: Duration = Duration::from_secs(2);

/// How long a step of the agent's may take.
const WAIT: Duration = Duration::from_secs(20);

/// Times each way is tried: an end can race the server's own start.
const TRIES: usize = 3;

/// The shells a fake agent runs under, where present: the system's `sh`
/// (dash on Debian and Ubuntu) and bash, which is macOS's `sh`. The two
/// differ in how a signal ends them.
const SHELLS: [&str; 2] = ["/bin/sh", "/bin/bash"];

/// The first request a harness sends.
const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"agent","version":"0"}}}"#;

/// A shell function, `serve`, that starts the server as a harness does, its
/// input on a pipe only the agent writes, and sends it the first request.
/// The server is noted in `$D`.
fn serve_function() -> String {
    format!(
        "serve() {{\n\
         mkfifo \"$D/in\"\n\
         \"$T\" mcp <\"$D/in\" >\"$D/out\" 2>\"$D/err\" &\n\
         echo $! >\"$D/server\"\n\
         exec 3>\"$D/in\"\n\
         printf '%s\\n' '{INITIALIZE}' >&3\n\
         }}\n"
    )
}

/// A fresh folder for one try.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-life-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    dir
}

/// The process noted in `dir`'s file `name`.
fn noted(dir: &Path, name: &str) -> Option<Pid> {
    let text = std::fs::read_to_string(dir.join(name)).ok()?;
    Pid::from_raw(text.trim().parse().ok()?)
}

/// Ends the server the agent in `dir` noted, if a failed try left it, and
/// takes the folder away.
fn clean(dir: &Path) {
    if let Some(pid) = noted(dir, "server")
        && runs_tiles(pid)
    {
        let _ = kill_process(pid, Signal::KILL);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether `pid` still runs `program`: not ended, not a zombie, and, where
/// processes can be read, not another program under a reused number.
fn runs(pid: Pid, program: &str) -> bool {
    if test_kill_process(pid).is_err() {
        return false;
    }
    if !Path::new("/proc/self/stat").exists() {
        return true;
    }
    let proc = PathBuf::from(format!("/proc/{}", pid.as_raw_nonzero()));
    let stat = std::fs::read_to_string(proc.join("stat")).unwrap_or_default();
    let state = stat.rsplit(") ").next().and_then(|s| s.chars().next());
    let command = std::fs::read(proc.join("cmdline")).unwrap_or_default();
    state.is_some_and(|s| s != 'Z') && command.starts_with(program.as_bytes())
}

/// Whether `pid` still runs `tiles`.
fn runs_tiles(pid: Pid) -> bool {
    runs(pid, TILES)
}

/// What can be read of process `pid`: its state, group, session and
/// terminal, and its signals; where processes cannot be read as files, as on
/// macOS, what `ps` says of it.
fn about(pid: Pid) -> String {
    if !Path::new("/proc/self/stat").exists() {
        return Command::new("ps")
            .args(["-o", "pid=,ppid=,pgid=,stat=,tty=,command=", "-p"])
            .arg(pid.as_raw_nonzero().to_string())
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .unwrap_or_default();
    }
    let proc = PathBuf::from(format!("/proc/{}", pid.as_raw_nonzero()));
    let stat = std::fs::read_to_string(proc.join("stat")).unwrap_or_default();
    let status = std::fs::read_to_string(proc.join("status")).unwrap_or_default();
    let signals: Vec<&str> = status.lines().filter(|l| l.starts_with("Sig")).collect();
    format!("{stat} {signals:?}")
}

/// Waits until `done`, failing on `what` after [`WAIT`].
fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let at = Instant::now();
    while !done() {
        assert!(at.elapsed() < WAIT, "no {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Waits for `child`, which `what` told to end, to end; after [`WAIT`] ends
/// it and fails: no test waits on a process for ever.
fn ends(child: &mut Child, what: &str) {
    let at = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if at.elapsed() >= WAIT {
            let pid = Pid::from_child(child);
            let state = about(pid);
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "{what}: the process ({}) still runs {:?} after it was told to end: {state}",
                pid.as_raw_nonzero(),
                at.elapsed()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether the server in `dir` has answered its first request.
fn answered(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("out")).is_ok_and(|out| out.contains(r#""id":1"#))
}

/// Asserts that `server` ends within [`ENDS_WITHIN`] of `ended`, then
/// cleans `dir`.
fn ends_with_agent(dir: &Path, server: Pid, ended: Instant, way: &str) {
    let result = std::panic::catch_unwind(|| {
        while runs_tiles(server) {
            assert!(
                ended.elapsed() < ENDS_WITHIN,
                "{way}: tiles mcp ({}) still runs {:?} after its agent ended",
                server.as_raw_nonzero(),
                ended.elapsed()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    clean(dir);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn no_tiles_mcp_outlives_its_agent_however_the_agent_ends() {
    for shell in SHELLS.into_iter().filter(|s| Path::new(s).exists()) {
        for way in ["quits", "kill -9", "TERM", "HUP", "INT"] {
            for n in 0..TRIES {
                one_agent(shell, way, n);
            }
        }
    }
}

/// One try of an agent under `shell` that starts the server and ends by
/// `way`.
fn one_agent(shell: &str, way: &str, n: usize) {
    let name = Path::new(shell).file_name().unwrap().to_string_lossy();
    let dir = folder(&format!("agent-{name}-{}-{n}", way.replace(' ', "")));
    // The agent ends on INT, as a harness does, under every shell: bash,
    // sent INT alone while a command runs in the foreground that does not
    // die of it, takes the command to have handled it and carries on. Hence
    // the trap, and the trap alone is not enough: macOS's bash 3.2 now and
    // then loses an INT that lands while it waits for a foreground command,
    // trap or none, and then loops for ever. The `wait` builtin
    // returns on a trapped signal at once, so the loop sleeps in the
    // background; that sleep closes the server's pipe, which stays the
    // agent's alone.
    let script = dir.join("agent.sh");
    std::fs::write(
        &script,
        format!(
            "D='{}'\n{}serve\ntrap 'exit 130' INT\n\
             while [ ! -e \"$D/end\" ]; do sleep 0.05 3>&- & wait $!; done\n",
            dir.display(),
            serve_function()
        ),
    )
    .unwrap();
    let mut agent = Command::new(shell)
        .arg(&script)
        .env("T", TILES)
        .env("HOME", &dir)
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let way = format!("{way}, {shell}, try {n}");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait("answer from the server", || answered(&dir));
        let pid = Pid::from_child(&agent);
        match way.split(',').next().unwrap() {
            "quits" => std::fs::write(dir.join("end"), b"").unwrap(),
            "kill -9" => kill_process(pid, Signal::KILL).unwrap(),
            "TERM" => kill_process(pid, Signal::TERM).unwrap(),
            "HUP" => kill_process(pid, Signal::HUP).unwrap(),
            _ => kill_process(pid, Signal::INT).unwrap(),
        }
        ends(&mut agent, &format!("{way}: the agent"));
    }));
    if let Err(e) = result {
        let _ = agent.kill();
        let _ = agent.wait();
        clean(&dir);
        std::panic::resume_unwind(e);
    }
    let server = noted(&dir, "server").expect("the server is noted");
    ends_with_agent(&dir, server, Instant::now(), &way);
}

/// `tiles run` in a pseudo-terminal, its agent the fake `codex` in `dir`
/// running `script`, and a thread that reads everything it writes.
fn session(dir: &Path, script: &str) -> (std::fs::File, Child) {
    let fake = dir.join("bin/codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'codex-cli 0.163.0'; exit 0; }}\n\
             D='{}'\n{script}\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(24, 80)).unwrap();
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let child = pty_process::blocking::Command::new("/bin/sh")
        .args(["-c", "exec \"$T\" run --terminal kitty codex"])
        .env("T", TILES)
        .env("PATH", path)
        .env("HOME", dir)
        .env("TILES_COMPOSE", "1")
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let mut pty = std::fs::File::from(rustix::io::dup(&pty).unwrap());
    asked::first_questions(&mut pty);
    std::io::Write::write_all(
        &mut pty,
        b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c",
    )
    .unwrap();
    let mut reader = pty.try_clone().unwrap();
    let mut answers = pty.try_clone().unwrap();
    std::thread::spawn(move || {
        // Answers where its cursor is, when the wrapper asks just before
        // the harness starts, as a terminal does: then device attributes.
        let mut screen = vt100::Parser::new(24, 80, 0);
        let (mut shown, mut reported) = (Vec::new(), 0);
        let mut buf = vec![0u8; 65536];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            shown.extend_from_slice(&buf[..n]);
            screen.process(&buf[..n]);
            let asked = shown.windows(4).filter(|w| *w == b"\x1b[6n").count();
            while reported < asked {
                reported += 1;
                let (y, x) = screen.screen().cursor_position();
                let answer = format!("\x1b[{};{}R\x1b[?62;4c", y + 1, x + 1);
                let _ = std::io::Write::write_all(&mut answers, answer.as_bytes());
            }
        }
    });
    (pty, child)
}

// The session's end hangs up the agent's terminal. The server goes with the
// hangup when it was running then, and with its agent's end when the agent
// started it on its way out, as a harness still connecting does. That one
// ignores the hangup, so that the end of its pipe, not the hangup the end of
// the agent's terminal brings its group, is what is judged.
#[test]
fn no_tiles_mcp_outlives_a_session_tiles_was_told_to_end() {
    let before = format!(
        "{}serve\n\
         trap 'echo $$ >\"$D/agent\"; exit 0' HUP TERM\n\
         echo $$ >\"$D/started\"\n\
         while :; do sleep 0.05; done",
        serve_function()
    );
    let on_the_way_out = format!(
        "{}late() {{\n\
         trap '' HUP\n\
         serve\n\
         i=0\n\
         while ! grep -q '\"id\":1' \"$D/out\" 2>/dev/null && [ $i -lt 400 ]; do sleep 0.05; i=$((i+1)); done\n\
         echo $$ >\"$D/agent\"\n\
         exit 0\n\
         }}\n\
         trap late HUP TERM\n\
         echo $$ >\"$D/started\"\n\
         while :; do sleep 0.05; done",
        serve_function()
    );
    for (when, script) in [("before", &before), ("on the way out", &on_the_way_out)] {
        for (way, signal) in [
            ("TERM to tiles", Signal::TERM),
            ("kill -9 of tiles", Signal::KILL),
        ] {
            for n in 0..TRIES {
                let dir = folder(&format!("run-{}-{}-{n}", when.len(), signal.as_raw()));
                let (pty, mut child) = session(&dir, script);
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    wait("agent", || noted(&dir, "started").is_some());
                    if when == "before" {
                        wait("answer from the server", || answered(&dir));
                    }
                    kill_process(Pid::from_child(&child), signal).unwrap();
                    ends(
                        &mut child,
                        &format!("{way}, server started {when}, try {n}: tiles"),
                    );
                    let agent = noted(&dir, "started").expect("the agent is noted");
                    let at = Instant::now();
                    // Noted by its trap, or ended by the hangup before the
                    // trap was read.
                    while noted(&dir, "agent").is_none() && runs(agent, "/bin/sh") {
                        assert!(
                            at.elapsed() < WAIT,
                            "{way}, server started {when}, try {n}: the agent ({}) runs {:?} after the session ended: {}",
                            agent.as_raw_nonzero(),
                            at.elapsed(),
                            about(agent)
                        );
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }));
                if let Err(e) = result {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(agent) = noted(&dir, "started")
                        && runs(agent, "/bin/sh")
                    {
                        let _ = kill_process(agent, Signal::KILL);
                    }
                    clean(&dir);
                    std::panic::resume_unwind(e);
                }
                let ended = Instant::now();
                let server = noted(&dir, "server").expect("the server is noted");
                let way = format!("{way}, server started {when}, try {n}");
                ends_with_agent(&dir, server, ended, &way);
                drop(pty);
            }
        }
    }
}
