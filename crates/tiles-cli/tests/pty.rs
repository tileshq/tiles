//! Byte-level tests of `tiles run` through a real pseudo-terminal, one per
//! image route (ADR-004): the binary under test runs a fake harness that
//! prints a placeholder block for a card made by `tiles card`, stamping the
//! card's geometry first with the run's session token as the MCP server under
//! `tiles run` would write it, and the test reads every byte the wrapper
//! writes to the terminal.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A fake harness's first line after `#!/bin/sh`: it answers `--version` as
/// Codex 0.163.0 does, which `tiles run` asks before the launch (ADR-032),
/// so the question never runs the rest of the script.
const ANSWERS_VERSION: &str = "[ \"$1\" = --version ] && { echo 'codex-cli 0.163.0'; exit 0; }\n";

struct Lab {
    dir: PathBuf,
    cache: PathBuf,
    bin: PathBuf,
    block: PathBuf,
    /// The card's geometry file, which the fake harness stamps with the
    /// run's session token.
    card: PathBuf,
}

/// Makes a card, a block file naming it, and a fake `codex` that prints it.
fn lab(name: &str) -> Lab {
    lab_on(name, "")
}

/// [`lab`], with `prefix` written before each block line, as a harness that
/// paints its conversation and indents the block does.
fn lab_on(name: &str, prefix: &str) -> Lab {
    lab_beside(name, prefix, "")
}

/// [`lab_on`], with `suffix` written after each block line, as a harness
/// with a side panel writes the panel's lines on the same rows.
fn lab_beside(name: &str, prefix: &str, suffix: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("tiles-pty-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let out = Command::new(TILES)
        .args(["card", intent.to_str().unwrap()])
        .env("TILES_CACHE_DIR", &cache)
        .env("TILES_COLS", "50")
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_DRAW", "block")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let card: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let text = card["text"].as_str().unwrap();
    let block: Vec<&str> = text.lines().filter(|l| l.starts_with("[tile:")).collect();
    assert_eq!(
        block.len(),
        usize::try_from(card["rows"].as_u64().unwrap()).unwrap()
    );
    let card_meta = cache.join(format!("cards/{}.json", card["card"].as_str().unwrap()));
    let block_file = dir.join("block.txt");
    std::fs::write(
        &block_file,
        format!(
            "assistant reply\n{}\ndone\n",
            block
                .iter()
                .map(|l| format!("{prefix}{l}\x1b[0m{suffix}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )
    .unwrap();
    let fake = bin.join("codex");
    std::fs::write(&fake, fake_harness("\"$TILES_SESSION\"")).unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    Lab {
        dir,
        cache,
        bin,
        block: block_file,
        card: card_meta,
    }
}

/// A fake harness that writes `session` (JSON, shell-expanded) into the
/// card's geometry, then prints the block.
fn fake_harness(session: &str) -> String {
    format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         sed \"s/\\\"session\\\":null/\\\"session\\\":{}/\" \"$TILES_TEST_CARD\" > \"$TILES_TEST_CARD.new\" \\\n\
         && mv \"$TILES_TEST_CARD.new\" \"$TILES_TEST_CARD\"\n\
         cat \"$TILES_TEST_BLOCK\"\n\
         sleep 1\n",
        session.replace('"', "\\\"")
    )
}

/// The image id card `name` is sent under: the first of its session's
/// card image ids, the session named in the card's file.
fn card_image(lab: &Lab, name: &str) -> u32 {
    let meta: serde_json::Value = serde_json::from_slice(
        &std::fs::read(lab.cache.join(format!("cards/{name}.json"))).unwrap(),
    )
    .unwrap();
    let session = u64::from_str_radix(meta["session"].as_str().unwrap(), 16).unwrap();
    tiles_term::kitty::CardImages::new(session).id(name)
}

/// Runs `tiles run --terminal <terminal> codex` in a 40x120 pseudo-terminal
/// and returns everything it wrote.
fn run(lab: &Lab, terminal: &str) -> Vec<u8> {
    run_with(lab, terminal, &[])
}

/// [`run`], with `vars` set for it.
fn run_with(lab: &Lab, terminal: &str, vars: &[(&str, &Path)]) -> Vec<u8> {
    run_ended(lab, terminal, vars).0
}

/// [`run_with`], and the exit status `tiles run` ended with.
fn run_ended(
    lab: &Lab,
    terminal: &str,
    vars: &[(&str, &Path)],
) -> (Vec<u8>, std::process::ExitStatus) {
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", terminal, "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_TEST_BLOCK", &lab.block)
        .env("TILES_TEST_CARD", &lab.card)
        .env("TILES_MOTION", "on")
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TILES_THEME")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .envs(vars.iter().copied())
        .spawn(pts)
        .unwrap();
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
        }
    }
    let status = child.wait().unwrap();
    (out, status)
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn done(lab: &Lab) {
    let _ = std::fs::remove_dir_all(&lab.dir);
}

#[test]
fn every_route_starts_by_asking_the_terminal() {
    let lab = lab("query");
    let out = run(&lab, "kitty");
    assert!(has(&out, tiles_term::detect::QUERIES.as_bytes()));
    done(&lab);
}

#[test]
fn kitty_draws_through_placeholder_cells() {
    let lab = lab("kitty");
    let out = run(&lab, "kitty");
    assert!(
        has(&out, b"\x1b_Ga=T,f=100,t=d,q=2,U=1,i="),
        "virtual placement sent"
    );
    assert!(
        has(&out, "\u{10EEEE}".as_bytes()),
        "placeholder cells written"
    );
    assert!(has(&out, b"\x1b[?2026h"), "inside synchronized output");
    assert!(
        has(&out, b"assistant reply") && has(&out, b"done"),
        "the harness's text passes through"
    );
    done(&lab);
}

#[test]
fn kitty_card_cells_take_the_conversation_background() {
    let lab = lab_on("kitty-bg", "\x1b[48;2;10;10;10m  ");
    let out = run(&lab, "kitty");
    assert!(
        has(&out, b"\x1b[0;48;2;10;10;10m\x1b[38;2;"),
        "placeholder rows on the conversation's colour"
    );
    assert!(has(&out, "\u{10EEEE}".as_bytes()));
    assert!(
        !has(&out, b"\x1b[0m\x1b[38;2;"),
        "no placeholder row on the terminal's default"
    );
    done(&lab);
}

#[test]
fn a_fence_around_the_block_is_blanked_on_every_route() {
    for terminal in ["kitty", "warp", "foot"] {
        // A model that fences the block, shown as Pi shows it: the
        // fence lines at the margin and the block two columns in.
        let lab = lab_on(&format!("fence-{terminal}"), "  ");
        let block = std::fs::read_to_string(&lab.block).unwrap();
        let fenced = block
            .replacen("assistant reply\n", "assistant reply\n```tiles\n", 1)
            .replacen("\ndone\n", "\n```\ndone\n", 1);
        std::fs::write(&lab.block, fenced).unwrap();
        let out = run(&lab, terminal);
        let mut term = vt100::Parser::new(40, 120, 0);
        term.process(&out);
        let screen = term.screen().contents();
        assert!(
            screen.contains("assistant reply") && screen.contains("done"),
            "{terminal}: {screen}"
        );
        assert!(!screen.contains("```"), "{terminal}: {screen}");
        done(&lab);
    }
}

#[test]
fn kitty_cuts_a_card_at_a_side_panel_beside_its_block() {
    // The card is 42 columns wide; a panel's border and label sit at
    // column 39 on every row of its block, as OpenCode's sidebar does.
    let lab = lab_beside("kitty-panel", "", "\x1b[40G\u{2502} Context");
    let out = run(&lab, "kitty");
    let text = String::from_utf8_lossy(&out);
    let widths: Vec<usize> = text
        .split("\x1b[38;2;")
        .skip(1)
        .filter_map(|row| row.split_once("\x1b[39m"))
        .map(|(row, _)| row.matches('\u{10EEEE}').count())
        .filter(|n| *n > 0)
        .collect();
    assert!(!widths.is_empty(), "placeholder rows written");
    assert!(
        widths.iter().all(|w| *w == 39),
        "every row stops at the panel: {widths:?}"
    );
    assert!(
        has(&out, "\u{2502} Context".as_bytes()),
        "the panel passes through"
    );
    done(&lab);
}

/// Warp places each picture where the cursor is (`C=1`), no placeholder
/// cells. The whole card goes up over the rows its block will take from
/// the block's first row (ADR-044), so however the pty hands the fake
/// harness's `cat` over, the card's 23 rows go up once, a picture a row
/// (ADR-161).
#[test]
fn warp_draws_a_placed_picture_without_placeholders() {
    let lab = lab("warp");
    let out = run(&lab, "warp");
    let shown = String::from_utf8_lossy(&out);
    let strips: Vec<u16> = shown
        .split("\x1b_Ga=T,f=100,t=d,q=2,C=1,i=")
        .skip(1)
        .filter_map(|keys| keys.split_once(';'))
        .filter_map(|(keys, _)| keys.split_once(",c=42,r="))
        .filter_map(|(_, rows)| rows.split(',').next()?.parse().ok())
        .collect();
    // The fake harness types the block as it makes the card: the card goes
    // up whole if its rows are not cut yet, then a picture a row where it
    // stands once they are (ADR-161).
    let rows = strips.strip_prefix(&[23]).unwrap_or(&strips);
    assert_eq!(
        rows, [1; 23],
        "the card's 23 rows, once, a picture a row: {strips:?}"
    );
    assert!(
        !has(&out, "\u{10EEEE}".as_bytes()),
        "no placeholders on Warp"
    );
    done(&lab);
}

#[test]
fn rex_draws_a_placed_picture_without_placeholders() {
    let lab = lab("rex");
    let out = run(&lab, "rex");
    assert!(
        has(&out, b"\x1b_Ga=T,f=100,t=d,q=2,C=1,i="),
        "a placed picture"
    );
    assert!(
        !has(&out, "\u{10EEEE}".as_bytes()),
        "no placeholders in Rex"
    );
    done(&lab);
}

/// `OpenCode` in Rex when Rex's side panel closed: the terminal widens, the
/// harness asks the window's size and then draws its screen again with the
/// same rows. Every token it wrote again is blanked again, so none shows
/// beside or under the card.
#[test]
fn rex_blanks_a_block_drawn_again_unchanged_after_a_resize() {
    let lab = lab("rex-again");
    std::fs::write(
        lab.bin.join("codex"),
        fake_harness("\"$TILES_SESSION\"").replace(
            "sleep 1\n",
            "sleep 1.5\nprintf '\\033[14t'\nsleep 0.3\nprintf '\\033[H'\ncat \"$TILES_TEST_BLOCK\"\nsleep 1\n",
        ),
    )
    .unwrap();
    let (pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "rex", "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_TEST_BLOCK", &lab.block)
        .env("TILES_TEST_CARD", &lab.card)
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TILES_THEME")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
    let (chunks, read) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut from = std::fs::File::from(reader);
        let mut buf = vec![0u8; 65536];
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            match from.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if chunks.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    // What the terminal shows: everything `tiles run` writes, at the
    // terminal's size when it wrote it.
    let mut term = vt100::Parser::new(40, 120, 0);
    let mut out = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !has(&out, b"\x1b_Ga=T,f=100") && Instant::now() < deadline {
        if let Ok(chunk) = read.recv_timeout(Duration::from_millis(100)) {
            term.process(&chunk);
            out.extend_from_slice(&chunk);
        }
    }
    assert!(has(&out, b"\x1b_Ga=T,f=100"), "a placed picture");
    assert!(!has(&out, b"\x1b[14t"), "resized before the harness redrew");
    term.screen_mut().set_size(40, 130);
    pty.resize(pty_process::Size::new(40, 130)).unwrap();
    while let Ok(chunk) = read.recv_timeout(Duration::from_secs(5)) {
        term.process(&chunk);
        out.extend_from_slice(&chunk);
    }
    let _ = child.wait();
    let lines = term.screen().contents();
    assert!(has(&out, b"\x1b[14t"), "the harness drew its screen again");
    assert!(
        !lines.contains("[tile:"),
        "no token shows after the block was drawn again:\n{lines}"
    );
    done(&lab);
}

/// A split opens below an inline harness on a full screen's last row, then
/// closes. `tiles run` tells its painter which terminal it is in: Ghostty,
/// with nothing between, pulls rows back from its scrollback as the screen
/// grows with the cursor on its last row, so the painter pulls back the
/// rows the split pushed off its top; kitty takes blank rows at the foot,
/// so the painter pulls nothing.
#[test]
fn a_split_closed_in_ghostty_pulls_back_the_rows_it_pushed_and_in_kitty_does_not() {
    for (terminal, pulls) in [("ghostty", true), ("kitty", false)] {
        let lab = lab(&format!("pull-{terminal}"));
        let go = lab.dir.join("go");
        let trace = lab.dir.join("trace");
        std::fs::write(
            lab.bin.join("codex"),
            fake_harness("\"$TILES_SESSION\"")
                .replace(
                    "cat \"$TILES_TEST_BLOCK\"\n",
                    "seq 1 60\ncat \"$TILES_TEST_BLOCK\"\n",
                )
                .replace(
                    "sleep 1\n",
                    "i=0\nwhile [ ! -e \"$TILES_TEST_GO\" ] && [ $i -lt 400 ]; do \
                     sleep 0.05; i=$((i+1)); done\nprintf '\\033[?25h'\nsleep 0.5\n",
                ),
        )
        .unwrap();
        let (pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(pty_process::Size::new(40, 120)).unwrap();
        let path = format!(
            "{}:{}",
            lab.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = pty_process::blocking::Command::new(TILES)
            .args(["run", "--terminal", terminal, "codex"])
            .env("TILES_DISPLAYS", "off")
            .env("PATH", path)
            .env("TILES_CACHE_DIR", &lab.cache)
            .env("TILES_CELL_PX", "16x32")
            .env("TILES_TEST_BLOCK", &lab.block)
            .env("TILES_TEST_CARD", &lab.card)
            .env("TILES_TEST_GO", &go)
            .env("TILES_TRACE", &trace)
            .env("TERM", "xterm-256color")
            .env_remove("TERM_PROGRAM")
            .env_remove("TILES_THEME")
            .env_remove("TMUX")
            .env_remove("STY")
            .env_remove("HERDR_PANE_ID")
            .env_remove("HERDR_SESSION")
            .spawn(pts)
            .unwrap();
        let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
        std::thread::spawn(move || {
            let mut from = std::fs::File::from(reader);
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = from.read(&mut buf) {
                if n == 0 {
                    break;
                }
            }
        });
        let text = || std::fs::read_to_string(&trace).unwrap_or_default();
        // Waits until `seen` holds, or 20 s.
        let wait = |seen: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !seen() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            seen()
        };
        let drawn = wait(&|| text().contains("drawn in its block"));
        assert!(drawn, "{terminal}: the card is drawn\n{}", text());
        pty.resize(pty_process::Size::new(34, 120)).unwrap();
        let pushed = wait(&|| text().contains("6 rows pushed off the top before the resize"));
        assert!(pushed, "{terminal}: the split pushed 6 rows\n{}", text());
        pty.resize(pty_process::Size::new(40, 120)).unwrap();
        // The size file is written as the grow is taken: the harness's next
        // bytes come after it.
        let size = || {
            std::fs::read_dir(&lab.cache)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("cols-"))
                .any(|e| std::fs::read_to_string(e.path()).is_ok_and(|s| s.ends_with(" 40")))
        };
        assert!(wait(&size), "{terminal}: the grow is taken\n{}", text());
        std::fs::write(&go, "").unwrap();
        let _ = child.wait();
        let text = text();
        let pulled = text.contains("6 rows pulled back to the top after the resize");
        assert_eq!(pulled, pulls, "{terminal}: rows pulled back\n{text}");
        done(&lab);
    }
}

/// The security review's F9: a block naming a card made for no session or
/// for another `tiles run` (an earlier session in scrollback, a second tab,
/// a file the harness shows) is not drawn on any route, even when the card
/// was written during this run.
#[test]
fn another_sessions_card_is_not_drawn() {
    let lab = lab("stale");
    for session in ["null", "\"0000000000000001\""] {
        std::fs::write(lab.bin.join("codex"), fake_harness(session)).unwrap();
        for terminal in ["kitty", "warp", "foot"] {
            let out = run(&lab, terminal);
            let case = format!("{terminal}, session {session}");
            assert!(has(&out, b"[tile:"), "{case}: the block passes through");
            assert!(!has(&out, b"\x1b_Ga="), "{case}: no kitty picture");
            assert!(!has(&out, b"\x1bP0;1;0q"), "{case}: no sixel picture");
        }
    }
    done(&lab);
}

/// The block lines `lab`'s fake harness prints, as the harness wrote them.
fn block_lines(lab: &Lab) -> Vec<String> {
    std::fs::read_to_string(&lab.block)
        .unwrap()
        .lines()
        .filter(|l| l.starts_with("[tile:"))
        .map(|l| l.replace("\x1b[0m", ""))
        .collect()
}

/// The rows of `screen`, a string a row with no trailing spaces.
fn screen_text(screen: &vt100::Screen) -> Vec<String> {
    let (rows, cols) = screen.size();
    (0..rows)
        .map(|y| {
            (0..cols)
                .map(|x| match screen.cell(y, x).map(vt100::Cell::contents) {
                    Some(c) if !c.is_empty() => c.to_string(),
                    _ => " ".to_string(),
                })
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// The rows of `rows` that show a whole token.
fn token_rows(rows: &[String]) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| !tiles_term::block::find(&row.chars().collect::<Vec<_>>()).is_empty())
        .map(|(y, _)| y)
        .collect()
}

/// Runs `tiles run --terminal <terminal> codex` in a 40x120 terminal that
/// answers where its cursor is and its device attributes, so the run waits
/// for no answer; with every byte written and what the screen showed once
/// the harness had written `done` and then nothing for a second: the
/// screen as it settles while the harness still runs.
fn run_settled(lab: &Lab, terminal: &str) -> (Vec<u8>, Option<Vec<String>>) {
    use std::io::Write as _;
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", terminal, "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_TEST_BLOCK", &lab.block)
        .env("TILES_TEST_CARD", &lab.card)
        .env("TILES_MOTION", "on")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TILES_THEME")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .env_remove("TILES_COMPOSE")
        .spawn(pts)
        .unwrap();
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let mut term = vt100::Parser::new(40, 120, 0);
    let (mut out, mut settled) = (Vec::new(), None);
    let (mut reported, mut attributes) = (0, 0);
    let mut buf = vec![0u8; 65536];
    let mut last = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(30);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let wait = rustix::event::Timespec::try_from(left.min(Duration::from_millis(100))).unwrap();
        let mut fds = [rustix::event::PollFd::new(
            &pty,
            rustix::event::PollFlags::IN,
        )];
        if rustix::event::poll(&mut fds, Some(&wait)).unwrap_or(0) == 0 {
            if settled.is_none()
                && last.elapsed() >= Duration::from_secs(1)
                && term.screen().contents().contains("done")
            {
                settled = Some(screen_text(term.screen()));
            }
            continue;
        }
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                term.process(&buf[..n]);
                last = Instant::now();
            }
        }
        while reported < count(&out, b"\x1b[6n") {
            reported += 1;
            let (y, x) = term.screen().cursor_position();
            pty.write_all(format!("\x1b[{};{}R", y + 1, x + 1).as_bytes())
                .unwrap();
        }
        while attributes < count(&out, b"\x1b[c") {
            attributes += 1;
            pty.write_all(b"\x1b[?62;c").unwrap();
        }
    }
    if Instant::now() >= deadline {
        let _ = child.kill();
    }
    let _ = child.wait();
    (out, settled)
}

/// A resumed session: a second `tiles run` whose harness prints again a
/// block whose card an earlier session drew. That card is another
/// session's (F9), so it is not drawn, and its markers do not stay on the
/// screen: each row's token is blanked, and the title stays as the harness
/// wrote it, as a block seen only in part is. On every image route, for a
/// harness that replays the conversation inline (Codex) and one that paints
/// it again on the alternate screen (`OpenCode`).
#[test]
fn a_resumed_session_shows_no_marker_of_an_earlier_sessions_card() {
    use std::fmt::Write as _;
    for alternate in [false, true] {
        for terminal in ["kitty", "warp", "foot"] {
            let shape = if alternate { "alt" } else { "inline" };
            let case = format!("{terminal}, {shape}");
            let lab = lab(&format!("resumed-{terminal}-{shape}"));
            let block = block_lines(&lab);
            // The block's column on the screen.
            let col = if alternate {
                let mut paint = String::from("\x1b[?1049h\x1b[2J");
                for _ in 0..2 {
                    paint.push_str("\x1b[2;3Hassistant reply");
                    for (n, line) in block.iter().enumerate() {
                        write!(paint, "\x1b[{};3H{line}", n + 3).unwrap();
                    }
                    write!(paint, "\x1b[{};3Hdone", block.len() + 3).unwrap();
                }
                std::fs::write(&lab.block, paint).unwrap();
                2
            } else {
                0
            };
            std::fs::write(
                lab.bin.join("codex"),
                fake_harness("\"$TILES_SESSION\"").replace("sleep 1\n", "sleep 2\n"),
            )
            .unwrap();
            let (first, _) = run_settled(&lab, terminal);
            assert!(
                has(&first, b"\x1b_Ga=") || has(&first, b"\x1bP0;1;0q"),
                "{case}: the first session draws its card"
            );
            let stamped = std::fs::read_to_string(&lab.card).unwrap();
            let (out, rows) = run_settled(&lab, terminal);
            let rows = rows.unwrap_or_else(|| panic!("{case}: the screen never settled"));
            assert_eq!(
                std::fs::read_to_string(&lab.card).unwrap(),
                stamped,
                "{case}: the resumed session does not take the card"
            );
            assert!(has(&out, b"[tile:"), "{case}: the block passes through");
            assert!(!has(&out, b"\x1b_Ga="), "{case}: no kitty picture");
            assert!(!has(&out, b"\x1bP0;1;0q"), "{case}: no sixel picture");
            let screen = rows.join("\n");
            assert_eq!(
                token_rows(&rows),
                Vec::<usize>::new(),
                "{case}: no marker stays:\n{screen}"
            );
            let title = &block[0][tiles_term::block::TOKEN_LEN..];
            let written = format!("{}{title}", " ".repeat(col + tiles_term::block::TOKEN_LEN));
            assert!(
                rows.iter().any(|row| *row == written.trim_end()),
                "{case}: the title stays as written, {written:?}:\n{screen}"
            );
            done(&lab);
        }
    }
}

#[test]
fn foot_draws_sixel() {
    let lab = lab("foot");
    let out = run(&lab, "foot");
    assert!(has(&out, b"\x1bP0;1;0q\"1;1;"), "a sixel picture");
    assert!(
        !has(&out, b"\x1b_Ga="),
        "no kitty commands on the sixel route"
    );
    done(&lab);
}

#[test]
fn a_terminal_without_images_runs_the_harness_unwrapped() {
    let lab = lab("text");
    let out = run(&lab, "apple-terminal");
    assert!(!has(&out, b"\x1b_Ga=") && !has(&out, b"\x1bP0;1;0q"));
    assert!(
        has(&out, b"[tile:"),
        "the block stays as the harness printed it"
    );
    done(&lab);
}

/// Konsole 23.08.5's answers to the first round as it wrote them on
/// 1 December 2026 under Xvfb (ADR-103): kitty graphics `OK`, a name Tiles
/// does not know, its cell, its background and sixel.
const KONSOLE: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;1;4c";

/// The variables a terminal or multiplexer Tiles knows is named by, taken
/// out of the environment of a run in a terminal it does not know.
const NAMES: &[&str] = &[
    "TERM_PROGRAM",
    "TILES_TERMINAL",
    "TILES_ROUTE",
    "TILES_COMPOSE",
    "TILES_THEME",
    "TMUX",
    "STY",
    "HERDR_PANE_ID",
    "HERDR_SESSION",
    "KITTY_WINDOW_ID",
    "GHOSTTY_RESOURCES_DIR",
    "ITERM_SESSION_ID",
    "WEZTERM_PANE",
    "WT_SESSION",
    "ALACRITTY_WINDOW_ID",
    "WARP_IS_LOCAL_SHELL_SESSION",
    "WARP_SESSION_ID",
    "WARP_TERMINAL_SESSION_UUID",
    "VTE_VERSION",
];

/// The longest pause [`konsole_lab`]'s harness keeps between two writes of
/// the recording, so the replay is short.
const PAUSE: Duration = Duration::from_millis(250);

/// A lab whose fake `codex` plays `OpenCode`'s screen from the session
/// recorded in Konsole (`fixtures/compose/konsole/opencode.txt`), up to the
/// drag that begins 32.6 s in, its card's id written over by the lab's own
/// card of the same size, where the server was told to give the model a
/// block (`TILES_DRAW=block`): what a model typing that block writes.
/// Told otherwise, it prints the card's summary, as the text route's
/// result gives it. Then `done`.
fn konsole_lab(name: &str) -> Lab {
    use std::fmt::Write as _;
    let dir = std::env::temp_dir().join(format!("tiles-pty-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let bin = dir.join("bin");
    let writes = dir.join("writes");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&writes).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // Konsole's cell, so the card is the recorded one's 63 by 41 cells.
    let out = Command::new(TILES)
        .args(["card", "crates/tiles-engine/tests/intents/column.json"])
        .current_dir(&root)
        .env("TILES_CACHE_DIR", &cache)
        .env("TILES_COLS", "120")
        .env("TILES_CELL_PX", "9x18")
        .env("TILES_DRAW", "block")
        .output()
        .unwrap();
    assert!(out.status.success());
    let card: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (card["cols"].as_u64(), card["rows"].as_u64()),
        (Some(63), Some(41))
    );
    let id = card["card"].as_str().unwrap();
    let log = std::fs::read_to_string(root.join("fixtures/compose/konsole/opencode.txt")).unwrap();
    let mut script = format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         sed 's/\"session\":null/\"session\":\"'\"$TILES_SESSION\"'\"/' \"$TILES_TEST_CARD\" > \"$TILES_TEST_CARD.new\" \\\n\
         && mv \"$TILES_TEST_CARD.new\" \"$TILES_TEST_CARD\"\n\
         if [ \"$TILES_DRAW\" != block ]; then\n\
         \x20 echo 'Tiles drew \"Signups dipped in W3\" as a column card.'; echo done; sleep 1; exit 0\n\
         fi\n\
         cd '{}'\n",
        writes.display()
    );
    let mut last = None;
    for (n, line) in log.lines().filter(|l| l.starts_with("o ")).enumerate() {
        let mut parts = line.splitn(3, ' ').skip(1);
        let at = Duration::from_micros(parts.next().unwrap().parse().unwrap());
        if at > Duration::from_millis(32_600) {
            break;
        }
        let bytes = unescaped(parts.next().unwrap_or(""));
        let bytes = String::from_utf8_lossy(&bytes).replace("a7c117", id);
        std::fs::write(writes.join(n.to_string()), bytes).unwrap();
        if let Some(before) = last {
            let pause = at.saturating_sub(before).min(PAUSE);
            writeln!(script, "sleep {:.3}", pause.as_secs_f64()).unwrap();
        }
        writeln!(script, "cat {n}").unwrap();
        last = Some(at);
    }
    script.push_str("sleep 0.5\nprintf '\\033[?1049l'\necho done\nsleep 1\n");
    let fake = bin.join("codex");
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    Lab {
        dir: dir.clone(),
        cache: cache.clone(),
        bin,
        block: dir.join("unused"),
        card: cache.join(format!("cards/{id}.json")),
    }
}

/// A recording's text written back as its bytes: `\\` a backslash, `\1b`
/// a byte by its two hex digits.
fn unescaped(text: &str) -> Vec<u8> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let first = bytes.next().unwrap();
        if first == b'\\' {
            out.push(first);
            continue;
        }
        let digit = |b: u8| u8::try_from(char::from(b).to_digit(16).unwrap()).unwrap();
        out.push(digit(first) * 16 + digit(bytes.next().unwrap()));
    }
    out
}

/// Whether a row of `screen` shows a marker's text, whole or in part: its
/// head (`[tile:`) or its row mark (`01/23]`).
fn shows_marker(screen: &vt100::Screen) -> bool {
    let (rows, cols) = screen.size();
    (0..rows).any(|y| {
        let row: Vec<u8> = (0..cols)
            .filter_map(|x| screen.cell(y, x).map(|c| c.contents().to_string()))
            .collect::<String>()
            .into_bytes();
        let mark = |w: &[u8]| {
            w[0].is_ascii_digit()
                && w[1].is_ascii_digit()
                && w[2] == b'/'
                && w[3].is_ascii_digit()
                && w[4].is_ascii_digit()
                && w[5] == b']'
        };
        has(&row, b"[tile") || has(&row, b"tile:") || row.windows(6).any(mark)
    })
}

/// Runs `tiles run codex` in a 56x120 pseudo-terminal, the recording's,
/// whose environment
/// names no terminal Tiles knows, as Konsole's does, answering the first
/// round as Konsole does and every later question as it would, with `extra`
/// set after; with the frames read and how many showed marker text.
fn run_in_konsole(lab: &Lab, extra: &[(&str, &str)]) -> (Vec<u8>, usize, usize) {
    use std::io::Write as _;
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(56, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = pty_process::blocking::Command::new(TILES)
        .args(["run", "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "9x18")
        .env("TILES_TEST_BLOCK", &lab.block)
        .env("TILES_TEST_CARD", &lab.card)
        .env("TILES_MOTION", "on")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("KONSOLE_VERSION", "230805");
    for name in NAMES {
        command = command.env_remove(name);
    }
    for (name, value) in extra {
        command = command.env(name, value);
    }
    let mut child = command.spawn(pts).unwrap();
    let mut screen = vt100::Parser::new(56, 120, 0);
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let (mut reported, mut attributes) = (0, 0);
    let (mut out, mut frames, mut marked) = (Vec::new(), 0, 0);
    let mut buf = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let left = rustix::event::Timespec::try_from(left.min(Duration::from_millis(100))).unwrap();
        let mut fds = [rustix::event::PollFd::new(
            &pty,
            rustix::event::PollFlags::IN,
        )];
        if rustix::event::poll(&mut fds, Some(&left)).unwrap_or(0) == 0 {
            continue;
        }
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                screen.process(&buf[..n]);
                frames += 1;
                marked += usize::from(shows_marker(screen.screen()));
            }
        }
        // In order: where the cursor is, then device attributes, the first
        // time with the rest of the first round's answers.
        while reported < count(&out, b"\x1b[6n") {
            reported += 1;
            let (y, x) = screen.screen().cursor_position();
            pty.write_all(format!("\x1b[{};{}R", y + 1, x + 1).as_bytes())
                .unwrap();
        }
        while attributes < count(&out, b"\x1b[c") {
            attributes += 1;
            pty.write_all(if attributes == 1 {
                KONSOLE
            } else {
                b"\x1b[?62;1;4c"
            })
            .unwrap();
        }
    }
    if Instant::now() >= deadline {
        let _ = child.kill();
    }
    let _ = child.wait();
    (out, frames, marked)
}

/// Konsole does not say it holds a synchronized update (23.08.5 answers
/// no `CSI ? 2026 $ p`), and a terminal Tiles does not know is not asked:
/// any of the bytes it is sent may be on its screen, so every read is a
/// frame, and no marker's text may reach it at all.
#[test]
fn a_terminal_tiles_does_not_know_never_shows_marker_text() {
    let lab = konsole_lab("konsole");
    let (out, frames, marked) = run_in_konsole(&lab, &[]);
    println!("{marked} of {frames} frames showed marker text");
    assert_eq!(marked, 0, "{marked} of {frames} frames showed marker text");
    assert!(
        !has(&out, b"[tile:"),
        "a marker's text reached the terminal"
    );
    assert!(has(&out, b"done"), "the harness ran to its end");
    done(&lab);
}

/// Konsole opened from a shell in a herdr pane keeps the pane's `HERDR_*`
/// and, setting none of its own, its `TERM_PROGRAM=herdr`, but answers
/// XTVERSION with its own name, where herdr answers libghostty: no herdr
/// pane is between, and no marker's text reaches it.
#[test]
fn a_terminal_tiles_does_not_know_opened_from_a_herdr_pane_never_shows_marker_text() {
    let lab = konsole_lab("konsole-herdr");
    let (out, frames, marked) = run_in_konsole(
        &lab,
        &[
            ("TERM_PROGRAM", "herdr"),
            ("HERDR_PANE_ID", "w1-t1-p2"),
            ("HERDR_SESSION", "main"),
        ],
    );
    println!("{marked} of {frames} frames showed marker text");
    assert_eq!(marked, 0, "{marked} of {frames} frames showed marker text");
    assert!(
        !has(&out, b"[tile:"),
        "a marker's text reached the terminal"
    );
    assert!(has(&out, b"done"), "the harness ran to its end");
    done(&lab);
}

/// The kitty graphics commands in `out`, each as its keys (`a=T,i=7,...`).
fn graphics_keys(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .split("\x1b_G")
        .skip(1)
        .map(|rest| {
            let end = rest.find([';', '\x1b']).unwrap_or(rest.len());
            rest[..end].to_string()
        })
        .collect()
}

/// The image ids of the pictures `out` places where they show (`a=T` or
/// `a=p`, not a virtual placement), and of those it deletes.
fn placed_and_deleted(out: &[u8]) -> (Vec<u32>, Vec<u32>) {
    let (mut placed, mut deleted) = (Vec::new(), Vec::new());
    for keys in graphics_keys(out) {
        let key = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
                .map(str::to_string)
        };
        let Some(id) = key("i").and_then(|i| i.parse::<u32>().ok()) else {
            continue;
        };
        match key("a").as_deref() {
            Some("T" | "p") if key("U").is_none() => placed.push(id),
            Some("d") => deleted.push(id),
            _ => {}
        }
    }
    (placed, deleted)
}

/// A fake harness that stamps its card, goes to the alternate screen with
/// mouse reports and kitty keys on and its cursor hidden, prints the
/// block, and once the card is up writes its last words, when `held` in an
/// update of its own that drew the block again lower down, and ends with
/// `end`.
fn killed_harness(end: &str, held: bool) -> String {
    format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         sed 's/\"session\":null/\"session\":\"'\"$TILES_SESSION\"'\"/' \"$TILES_TEST_CARD\" \
         > \"$TILES_TEST_CARD.new\" && mv \"$TILES_TEST_CARD.new\" \"$TILES_TEST_CARD\"\n\
         printf '\\033[?1049h\\033[H\\033[2J\\033[>1u\\033[?1000h\\033[?1002h\\033[?1006h\\033[?25l'\n\
         cat \"$TILES_TEST_BLOCK\"\n\
         sleep 1.5\n\
         {held}\
         printf 'last words'\n\
         {end}\n\
         sleep 5\n",
        held = if held {
            "printf '\\033[?2026h\\033[H\\033[2J\\033[6;1H'\n\
             cat \"$TILES_TEST_BLOCK\"\n\
             printf 'more'\n"
        } else {
            ""
        },
    )
}

/// What is wrong with `after`, a harness's last bytes and what `tiles run`
/// wrote after them, when the harness exited on its own, inside an update
/// of its own when `held`, with `undeleted` pictures never deleted: its
/// modes stay as it left them, and it is given only the end of that update
/// and the deletes the update kept back.
fn exited_on_its_own(after: &[u8], held: bool, undeleted: &[u32]) -> Vec<String> {
    let mut missed = Vec::new();
    let mut unsent = vec!["\x1b[?1000l", "\x1b[<", "\x1b[?25h"];
    if held {
        if !has(after, b"\x1b[?2026l") {
            missed.push("the update it held never ended".into());
        }
        if !undeleted.is_empty() {
            missed.push(format!("pictures {undeleted:?} never deleted"));
        }
    } else {
        unsent.extend(["\x1b[?2026l", "\x1b[?1049l"]);
    }
    for sent in unsent {
        if has(after, sent.as_bytes()) {
            missed.push(format!("{sent:?} written after the harness"));
        }
    }
    missed
}

/// A harness killed with its card up on the alternate screen, its mouse
/// and kitty keyboard modes on and its cursor hidden, on the placeholder
/// and the pre-cut routes, and once inside its own synchronized update:
/// after it, `tiles run` ends that update, leaves the alternate screen,
/// deletes the pictures it placed there, turns those modes off, and ends
/// with the status a shell gives a process killed by that signal. A
/// harness that exits on its own keeps its status and its modes: it is
/// given nothing after its last words but the end of an update it held
/// and the deletes that update kept back, here of the pictures of the
/// alternate screen it left inside it.
#[test]
fn a_killed_harness_leaves_the_terminal_as_the_shell_had_it() {
    use std::os::unix::process::ExitStatusExt as _;
    // Terminal, how the harness ends, whether it holds an update open.
    let cases = [
        ("kitty", "kill -KILL $$", false),
        ("kitty", "kill -TERM $$", true),
        ("warp", "kill -KILL $$", true),
        ("warp", "kill -TERM $$", false),
        ("kitty", "exit 3", false),
        ("warp", "printf '\\033[?1049l'; exit 1", true),
    ];
    // Every miss of every case, so one run tells all that is wrong.
    let mut missed = Vec::new();
    for (i, (terminal, end, held)) in cases.into_iter().enumerate() {
        let case = format!("{terminal}, {end}, held {held}");
        let mut miss = |what: String| missed.push(format!("{case}: {what}"));
        // A lab each: the card is stamped with one run's session only.
        let lab = lab(&format!("killed-{i}"));
        std::fs::write(lab.bin.join("codex"), killed_harness(end, held)).unwrap();
        let (out, status) = run_ended(&lab, terminal, &[]);
        let Some(words) = out.windows(10).rposition(|w| w == b"last words") else {
            miss("the harness never wrote its last words".into());
            continue;
        };
        let after = &out[words..];
        let (mut placed, deleted) = placed_and_deleted(&out);
        let up = if terminal == "kitty" {
            has(&out, "\u{10EEEE}".as_bytes())
        } else {
            !placed.is_empty()
        };
        assert!(up, "{case}: the card was up");
        let mut term = vt100::Parser::new(40, 120, 0);
        term.process(&out);
        let screen = term.screen();
        if let Some((_, code)) = end.rsplit_once("exit ") {
            if status.code() != code.parse().ok() {
                miss(format!("status {status:?}, not {code}"));
            }
            placed.retain(|id| !deleted.contains(id));
            for what in exited_on_its_own(after, held, &placed) {
                miss(what);
            }
            done(&lab);
            continue;
        }
        let signal = if end.contains("KILL") { 9 } else { 15 };
        if (status.code(), status.signal()) != (Some(128 + signal), None) {
            miss(format!("status {status:?}, not {}", 128 + signal));
        }
        let at = |sent: &[u8]| after.windows(sent.len()).position(|w| w == sent);
        if held {
            match (at(b"\x1b[?2026l"), at(b"\x1b[?1049l")) {
                (Some(end), Some(leave)) if end < leave => {}
                (end, leave) => miss(format!(
                    "the update's end at {end:?} not before the leave at {leave:?}"
                )),
            }
        }
        if screen.alternate_screen() {
            miss("left on the alternate screen".into());
        }
        if screen.contents().contains("[tile:") || has(after, "\u{10EEEE}".as_bytes()) {
            miss("card text after the harness".into());
        }
        placed.retain(|id| !deleted.contains(id));
        if !placed.is_empty() {
            miss(format!("pictures {placed:?} never deleted"));
        }
        // The leave deletes the frame the harness held, so it is not drawn.
        let (drawn, _) = placed_and_deleted(after);
        if !drawn.is_empty() {
            miss(format!("pictures {drawn:?} placed after the harness"));
        }
        if screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None {
            miss(format!("mouse reports {:?}", screen.mouse_protocol_mode()));
        }
        if screen.hide_cursor() {
            miss("the cursor left hidden".into());
        }
        if at(b"\x1b[?1006l").is_none() {
            miss("SGR mouse reports left on".into());
        }
        // kitty keeps a stack of key flags for each screen, and keeps the
        // alternate one after the leave: it is emptied before the leave,
        // and the main screen's after it.
        let last = |sent: &[u8]| after.windows(sent.len()).rposition(|w| w == sent);
        match (at(b"\x1b[<16u"), at(b"\x1b[?1049l")) {
            (Some(pop), Some(leave)) if pop < leave => {}
            (pop, leave) => miss(format!(
                "the alternate screen's kitty keys popped at {pop:?}, not before the leave at {leave:?}"
            )),
        }
        match (last(b"\x1b[<16u"), last(b"\x1b[?1049l")) {
            (Some(pop), Some(leave)) if pop > leave => {}
            (pop, leave) => miss(format!(
                "the main screen's kitty keys popped at {pop:?}, not after the leave at {leave:?}"
            )),
        }
        done(&lab);
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// The image ids of the pictures `out` leaves shown at its end, each with
/// the offset in `out` of the command that last placed it.
fn left_shown(out: &[u8]) -> Vec<(u32, usize)> {
    let text = String::from_utf8_lossy(out);
    let mut shown: Vec<(u32, usize)> = Vec::new();
    for (at, _) in text.match_indices("\x1b_G") {
        let rest = &text[at + 3..];
        let keys = &rest[..rest.find([';', '\x1b']).unwrap_or(rest.len())];
        let key = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
        };
        let Some(id) = key("i").and_then(|i| i.parse::<u32>().ok()) else {
            continue;
        };
        match key("a") {
            Some("T" | "p") if key("U").is_none() => {
                shown.retain(|(shown, _)| *shown != id);
                shown.push((id, at));
            }
            Some("d") => shown.retain(|(shown, _)| *shown != id),
            _ => {}
        }
    }
    shown
}

/// On the pre-cut route the pictures a card's move replaced wait a tick
/// (50 ms) to go, so that the new ones show first. A harness that moves
/// its card and exits within that tick is gone before the tick comes:
/// `tiles run` still deletes them, and leaves only the pictures of the card
/// where the harness left it.
#[test]
fn a_card_moved_just_before_its_harness_exits_leaves_no_old_picture() {
    let lab = lab("moved");
    std::fs::write(
        lab.bin.join("codex"),
        format!(
            "#!/bin/sh\n{ANSWERS_VERSION}\
             sed 's/\"session\":null/\"session\":\"'\"$TILES_SESSION\"'\"/' \"$TILES_TEST_CARD\" \
             > \"$TILES_TEST_CARD.new\" && mv \"$TILES_TEST_CARD.new\" \"$TILES_TEST_CARD\"\n\
             cat \"$TILES_TEST_BLOCK\"\n\
             sleep 1.5\n\
             printf '\\033[?2026h\\033[H\\033[2Jmoved\\n\\n'\n\
             cat \"$TILES_TEST_BLOCK\"\n\
             printf '\\033[?2026l'\n\
             exit 0\n"
        ),
    )
    .unwrap();
    let (out, status) = run_ended(&lab, "warp", &[]);
    assert_eq!(status.code(), Some(0), "the harness's own status");
    let moved = out
        .windows(5)
        .rposition(|w| w == b"moved")
        .expect("the harness moved its card");
    let (placed, _) = placed_and_deleted(&out[..moved]);
    assert!(!placed.is_empty(), "the card was up before the move");
    let shown = left_shown(&out);
    assert!(
        shown.iter().any(|&(_, at)| at > moved),
        "the card placed where it moved to"
    );
    let old: Vec<u32> = shown
        .iter()
        .filter(|&&(_, at)| at < moved)
        .map(|&(id, _)| id)
        .collect();
    assert!(old.is_empty(), "pictures {old:?} from before the move left");
    done(&lab);
}

#[test]
fn narrowing_the_pane_past_a_wide_character_keeps_the_harness_alive() {
    // vt100 0.16.2 panics when a wide character ends at the new last column;
    // before the painter contained it, `tiles run` exited 101 and the harness
    // got SIGHUP before writing its mark.
    let lab = lab("resize");
    let mark = lab.dir.join("mark.txt");
    std::fs::write(
        lab.bin.join("codex"),
        format!(
            "#!/bin/sh\n{ANSWERS_VERSION}printf '%s\\342\\234\\205' {}\nsleep 2\nprintf 'K\\r\\n'\nsleep 0.5\necho alive > \"$TILES_TEST_MARK\"\n",
            "x".repeat(118)
        ),
    )
    .unwrap();
    let (pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "warp", "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_TEST_MARK", &mark)
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
    let (chunks, read) = std::sync::mpsc::channel::<Vec<u8>>();
    let output = std::thread::spawn(move || {
        let mut from = std::fs::File::from(reader);
        let mut out = Vec::new();
        let mut buf = vec![0u8; 65536];
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            match from.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    let _ = chunks.send(buf[..n].to_vec());
                }
            }
        }
        out
    });
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !has(&seen, "\u{2705}".as_bytes()) && Instant::now() < deadline {
        if let Ok(chunk) = read.recv_timeout(Duration::from_millis(100)) {
            seen.extend_from_slice(&chunk);
        }
    }
    pty.resize(pty_process::Size::new(40, 119)).unwrap();
    let status = child.wait().unwrap();
    let out = output.join().unwrap();
    assert!(
        status.success(),
        "tiles exited {status:?}: {}",
        String::from_utf8_lossy(&out)
    );
    assert!(!has(&out, b"panicked"), "no panic message on the terminal");
    assert!(
        has(&out, b"cards stopped drawing"),
        "the resize reached the screen model's panic"
    );
    assert!(mark.exists(), "the harness ran to its end");
    done(&lab);
}

/// In kitty the harness's own card (made as the MCP server makes it, with the
/// frame count `tiles run` hands the harness) goes to the terminal before its
/// block is typed, the crisp card first and its entrance after as an image
/// of its own; the entrance is placed on the block's first row and runs, all
/// before the block's last row arrives; then it stops on its settled frame
/// and is deleted, handing over to the crisp card's placeholder cells.
#[test]
fn kitty_places_the_card_on_its_first_row_and_plays_its_entrance() {
    let lab = lab("kitty-motion");
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let script = format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         \"{tiles}\" card \"{intent}\" > \"{dir}/card.json\"\n\
         sleep 1.5\n\
         python3 -c 'import json,sys; t=json.load(open(sys.argv[1]))[\"text\"]; \
         rows=[l for l in t.splitlines() if l.startswith(\"[tile:\")]; \
         open(sys.argv[2],\"w\").write(rows[0]); open(sys.argv[3],\"w\").write(\"\\n\".join(rows[1:]))' \
         \"{dir}/card.json\" \"{dir}/first.txt\" \"{dir}/rest.txt\"\n\
         printf 'assistant reply\\n'; cat \"{dir}/first.txt\"; printf '\\n'\n\
         sleep 0.4\n\
         cat \"{dir}/rest.txt\"; printf '\\ndone\\n'\n\
         sleep 1.5\n",
        tiles = TILES,
        intent = intent.display(),
        dir = lab.dir.display(),
    );
    std::fs::write(lab.bin.join("codex"), script).unwrap();
    let out = run(&lab, "kitty");
    let at = |needle: &[u8]| {
        out.windows(needle.len())
            .position(|w| w == needle)
            .unwrap_or_else(|| panic!("{} not written", String::from_utf8_lossy(needle)))
    };
    let card: serde_json::Value =
        serde_json::from_slice(&std::fs::read(lab.dir.join("card.json")).unwrap()).unwrap();
    let rows = card["rows"].as_u64().unwrap();
    let crisp = card_image(&lab, card["card"].as_str().unwrap());
    // The wrapper's first image id (paint.rs FIRST_IMAGE) is the entrance's.
    let image = 0x50_0000;
    let settled = at(format!("\x1b_Ga=T,f=100,t=d,q=2,U=1,i={crisp},").as_bytes());
    let sent = at(format!("\x1b_Ga=t,f=100,t=d,q=2,i={image},").as_bytes());
    let frame = at(format!("\x1b_Ga=f,f=100,t=d,q=2,i={image},z=").as_bytes());
    let first_row = at(format!("[tile:{} 01/", card["card"].as_str().unwrap()).as_bytes());
    let placed = at(format!("C=1,i={image},p=2,").as_bytes());
    // Any frame after the first visible one, kitty's frame 2: a late tick
    // may skip some.
    let later = (3..=9)
        .filter_map(|c| {
            let needle = format!("\x1b_Ga=a,q=2,i={image},c={c},s=1");
            out.windows(needle.len())
                .position(|w| w == needle.as_bytes())
        })
        .min()
        .expect("a later frame is shown");
    let last_row = at(format!("{rows:02}/{rows:02}]").as_bytes());
    assert!(
        settled < sent && sent < first_row && frame < first_row,
        "the crisp card, then the entrance, before the block"
    );
    assert!(
        first_row < placed && placed < last_row,
        "placed on the first row"
    );
    assert!(
        later < last_row,
        "the entrance moves on while the block is typed"
    );
    // 10 frames: the settled card, the 8 visible entrance frames 50 ms
    // apart (frame 0, the card at no opacity, is never sent), the settled
    // card.
    let stop = at(format!("\x1b_Ga=a,q=2,i={image},c=10,s=1").as_bytes());
    let gone = at(format!("\x1b_Ga=d,d=i,q=2,i={image},p=2").as_bytes());
    let freed = at(format!("\x1b_Ga=d,d=I,q=2,i={image}\x1b").as_bytes());
    assert!(
        stop < gone && last_row < gone && gone < freed,
        "stopped, then handed over once the block is whole, and its frames freed"
    );
    assert!(
        has(&out, "\u{10EEEE}".as_bytes()),
        "the card's own cells remain"
    );
    done(&lab);
}

/// ADR-030 and ADR-044: in Warp the card's entrance frames go to the
/// terminal before its block is typed, as images of their own; the whole
/// card goes up on the block's first row, before its last, each 50 ms tick
/// placing the frame for the time passed, and the crisp card ends it. The
/// session numbers its pictures from an id of its own, never the fixed
/// first id every session used before.
#[test]
fn warp_sends_the_entrance_ahead_and_ends_on_the_crisp_card() {
    let lab = lab("warp-motion");
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let script = format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         \"{tiles}\" card \"{intent}\" > \"{dir}/card.json\"\n\
         sleep 1.5\n\
         python3 -c 'import json,sys; t=json.load(open(sys.argv[1]))[\"text\"]; \
         rows=[l for l in t.splitlines() if l.startswith(\"[tile:\")]; \
         open(sys.argv[2],\"w\").write(rows[0]); open(sys.argv[3],\"w\").write(\"\\n\".join(rows[1:]))' \
         \"{dir}/card.json\" \"{dir}/first.txt\" \"{dir}/rest.txt\"\n\
         printf 'assistant reply\\n'; cat \"{dir}/first.txt\"; printf '\\n'\n\
         sleep 0.2\n\
         cat \"{dir}/rest.txt\"; printf '\\ndone\\n'\n\
         sleep 1.5\n",
        tiles = TILES,
        intent = intent.display(),
        dir = lab.dir.display(),
    );
    std::fs::write(lab.bin.join("codex"), script).unwrap();
    let trace = lab.dir.join("trace.txt");
    let out = run_with(&lab, "warp", &[("TILES_TRACE", &trace)]);
    let at = |needle: &[u8]| {
        out.windows(needle.len())
            .position(|w| w == needle)
            .unwrap_or_else(|| panic!("{} not written", String::from_utf8_lossy(needle)))
    };
    let card: serde_json::Value =
        serde_json::from_slice(&std::fs::read(lab.dir.join("card.json")).unwrap()).unwrap();
    let (cols, rows) = (
        card["cols"].as_u64().unwrap(),
        card["rows"].as_u64().unwrap(),
    );
    let sent = at(b"\x1b_Ga=t,f=100,t=d,q=2,i=");
    let first_id: u32 = String::from_utf8_lossy(&out[sent + 23..sent + 40])
        .split(',')
        .next()
        .and_then(|id| id.parse().ok())
        .expect("the first frame's id");
    assert!(
        first_id >= 0x0100_0000,
        "a session's own ids, above every card's: {first_id:#x}"
    );
    let first_row = at(format!("[tile:{} 01/", card["card"].as_str().unwrap()).as_bytes());
    let last_row = at(format!("{rows:02}/{rows:02}]").as_bytes());
    assert!(sent < first_row, "the entrance goes ahead of the block");
    // The whole card, every row, a picture a row (ADR-161), is placed
    // before the last row is typed.
    let row = format!(",c={cols},r=1,z=");
    let early = out[first_row..last_row]
        .windows(row.len())
        .filter(|w| *w == row.as_bytes())
        .count();
    assert!(
        early >= usize::try_from(rows).unwrap(),
        "the whole card shows from the block's first row: {early} rows placed"
    );
    assert!(
        !has(&out, b"a=f,") && !has(&out, b"U=1"),
        "no kitty animation and no placeholders on Warp"
    );
    // From the first row, a placement per tick: more than a few between
    // the first row and the end.
    let placements = placed_at(&out[first_row..]).len();
    assert!(placements >= 4, "{placements} placements");
    // The entrance ran its length on the painter's clock, and the last
    // placement is the crisp card, whole.
    let name = card["card"].as_str().unwrap();
    let trace = std::fs::read_to_string(&trace).unwrap();
    let ms = |event: &str| -> f64 {
        trace
            .lines()
            .filter_map(|l| l.trim_start().split_once(' '))
            .find(|(_, e)| e.starts_with(&format!("{name} {event}")))
            .unwrap_or_else(|| panic!("no {event}\n{trace}"))
            .0
            .parse()
            .unwrap()
    };
    let (starts, over, typed) = (ms("entrance starts"), ms("entrance over"), ms("whole:"));
    let meta: serde_json::Value = serde_json::from_slice(
        &std::fs::read(lab.cache.join(format!("cards/{name}.json"))).unwrap(),
    )
    .unwrap();
    let num = |k: &str| u32::try_from(meta[k].as_u64().unwrap()).unwrap();
    // The trace rounds to a tenth.
    let length = f64::from((num("frames") - 2) * num("frame_ms"));
    assert!(over - starts >= length - 0.2, "{starts} to {over}\n{trace}");
    // The crisp card's rows are the last placements, each sent as it is
    // placed.
    let crisp = format!(",c={cols},r=1,");
    let starts = placed_at(&out);
    let last_rows = &starts[starts.len() - usize::try_from(rows).unwrap()..];
    for at in last_rows {
        let keys = String::from_utf8_lossy(&out[*at..(*at + 80).min(out.len())]).into_owned();
        assert!(
            keys.starts_with("\u{1b}_Ga=T,f=100") && keys.contains(&crisp),
            "{keys}"
        );
    }
    let last = last_rows[0];
    let keys = String::from_utf8_lossy(&out[last..(last + 80).min(out.len())]).into_owned();
    // It goes up after the last row, unless a held-up shell typed that row
    // once the entrance was already over.
    assert!(last > last_row || over <= typed, "{keys}\n{trace}");
    done(&lab);
}

/// Where in `out` each picture is placed, sent with it or ahead.
fn placed_at(out: &[u8]) -> Vec<usize> {
    out.windows(6)
        .enumerate()
        .filter(|(_, w)| *w == b"\x1b_Ga=T" || *w == b"\x1b_Ga=p")
        .map(|(at, _)| at)
        .collect()
}

/// ADR-021: switching theme inside a kitty session draws the session's
/// card again under its id, and the wrapper sends the new picture under the
/// card's image id with its virtual placement, so the placeholder cells
/// already on screen and in scrollback show it. Nothing is placed again and
/// no row is typed again.
#[test]
fn kitty_swaps_a_card_in_place_when_the_theme_changes() {
    let lab = lab("kitty-theme");
    // A theme other than the build's default, so switching to it redraws.
    let other = tiles_engine::Theme::all()
        .iter()
        .find(|t| **t != tiles_engine::Theme::default())
        .expect("the build carries more than one theme")
        .name();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let script = format!(
        "#!/bin/sh\n{ANSWERS_VERSION}\
         export TILES_CONFIG_DIR=\"{dir}/config\"\n\
         \"{tiles}\" card \"{intent}\" > \"{dir}/card.json\"\n\
         cp \"{dir}/cache/cards/$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[\"card\"])' \"{dir}/card.json\").png\" \"{dir}/before.png\"\n\
         python3 -c 'import json,sys; t=json.load(open(sys.argv[1]))[\"text\"]; \
         open(sys.argv[2],\"w\").write(\"\\n\".join(l for l in t.splitlines() if l.startswith(\"[tile:\")))' \
         \"{dir}/card.json\" \"{dir}/rows.txt\"\n\
         printf 'assistant reply\\n'; cat \"{dir}/rows.txt\"; printf '\\ndone\\n'\n\
         sleep 2\n\
         printf 'SWAP' > \"{dir}/mark\"\n\
         \"{tiles}\" theme {other} > \"{dir}/theme.txt\"\n\
         sleep 1.5\n",
        tiles = TILES,
        intent = intent.display(),
        dir = lab.dir.display(),
    );
    std::fs::write(lab.bin.join("codex"), script).unwrap();
    let out = run(&lab, "kitty");
    let said = std::fs::read_to_string(lab.dir.join("theme.txt")).unwrap();
    assert!(
        said.contains("The 1 card drawn earlier in this session switches in place."),
        "{said}"
    );
    let card: serde_json::Value =
        serde_json::from_slice(&std::fs::read(lab.dir.join("card.json")).unwrap()).unwrap();
    let name = card["card"].as_str().unwrap();
    let (cols, rows) = (
        u16::try_from(card["cols"].as_u64().unwrap()).unwrap(),
        u16::try_from(card["rows"].as_u64().unwrap()).unwrap(),
    );
    let image = card_image(&lab, name);
    let before = std::fs::read(lab.dir.join("before.png")).unwrap();
    let after = std::fs::read(lab.cache.join(format!("cards/{name}.png"))).unwrap();
    assert_ne!(before, after, "the card was drawn again");
    let meta: serde_json::Value = serde_json::from_slice(
        &std::fs::read(lab.cache.join(format!("cards/{name}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(meta["theme"], other);
    let new = tiles_term::kitty::virtual_png(image, &after, cols, rows);
    let at = out
        .windows(new.len())
        .position(|w| w == new.as_slice())
        .expect("the redrawn card is sent under the card's image id");
    let old = tiles_term::kitty::virtual_png(image, &before, cols, rows);
    let settled = out
        .windows(old.len())
        .position(|w| w == old.as_slice())
        .expect("the card in the default theme was sent first");
    assert!(settled < at);
    let tail = &out[at + new.len()..];
    assert!(
        !has(tail, format!("i={image},").as_bytes()),
        "sent once, and no new placement after the swap"
    );
    assert!(
        !has(tail, format!("[tile:{name}").as_bytes()) && !has(tail, "\u{10EEEE}".as_bytes()),
        "no row is typed or painted again"
    );
    assert_eq!(
        out.windows(new.len())
            .filter(|w| *w == new.as_slice())
            .count(),
        1,
        "no duplicate"
    );
    done(&lab);
}

/// The kitty graphics question.
const GRAPHICS: &str = "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// Every question a terminal was asked at startup, byte for byte, the kitty
/// graphics question first.
const ASKED_BEFORE: &str = concat!(
    "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\",
    "\x1b[>0q\x1b[16t\x1b]11;?\x1b\\",
    "\x1bP+q6b697474792d71756572792d6470695f78\x1b\\",
    "\x1bP+q6b697474792d71756572792d6f735f6e616d65\x1b\\",
    "\x1bP+q6b697474792d71756572792d666f6e745f73697a65\x1b\\",
    "\x1b]1337;ReportCellSize\x1b\\",
    "\x1b[c"
);

/// The XTGETTCAP questions (kitty's `dpi_x`, `os_name`, `font_size`), which
/// Terminal.app prints and GNU screen writes to its terminal as text.
const XTGETTCAP: [&str; 3] = [
    "\x1bP+q6b697474792d71756572792d6470695f78\x1b\\",
    "\x1bP+q6b697474792d71756572792d6f735f6e616d65\x1b\\",
    "\x1bP+q6b697474792d71756572792d666f6e745f73697a65\x1b\\",
];

/// The terminals of [`PLAIN`] that show a DCS string's body.
const PRINTS_DCS: [&str; 2] = ["Terminal.app", "GNU screen"];

/// What a plain terminal named `name` in [`PLAIN`] is asked: the questions
/// of before but the kitty graphics question, and where it shows a DCS
/// string's body ([`PRINTS_DCS`]) but the XTGETTCAP questions too.
fn plain_asked(name: &str) -> String {
    let mut asked = ASKED_BEFORE[GRAPHICS.len()..].to_string();
    if PRINTS_DCS.contains(&name) {
        for q in XTGETTCAP {
            asked = asked.replace(q, "");
        }
    }
    asked
}

/// The variables a terminal sets, as a list of its name and value.
type Vars = &'static [(&'static str, &'static str)];

/// Terminals that draw text whatever they answer, by what Tiles can see
/// before it asks: none of them is sent the kitty graphics question.
const PLAIN: &[(&str, Vars)] = &[
    (
        "Terminal.app",
        &[
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("TERM", "xterm-256color"),
        ],
    ),
    (
        "tmux",
        &[
            ("TERM_PROGRAM", "tmux"),
            ("TERM", "tmux-256color"),
            ("TMUX", "/t,1,0"),
            ("KITTY_WINDOW_ID", "1"),
        ],
    ),
    (
        "an older tmux",
        &[("TERM", "xterm-256color"), ("TMUX", "/t,1,0")],
    ),
    (
        "tmux over ssh",
        &[("TERM", "tmux-256color"), ("SSH_CONNECTION", "a 1 b 2")],
    ),
    (
        "GNU screen",
        &[("TERM", "screen.xterm-256color"), ("STY", "1.a")],
    ),
    ("the Linux console", &[("TERM", "linux")]),
    (
        "Alacritty",
        &[("TERM", "alacritty"), ("ALACRITTY_WINDOW_ID", "1")],
    ),
    (
        "GNOME Terminal",
        &[("TERM", "xterm-256color"), ("VTE_VERSION", "7600")],
    ),
];

/// Terminals the list does not name: asked every question, as before it.
const ASKED: &[(&str, Vars)] = &[
    (
        "kitty",
        &[("TERM", "xterm-kitty"), ("KITTY_WINDOW_ID", "1")],
    ),
    (
        "kitty started from Terminal.app",
        &[
            ("TERM", "xterm-kitty"),
            ("KITTY_WINDOW_ID", "1"),
            ("TERM_PROGRAM", "Apple_Terminal"),
        ],
    ),
    (
        "kitty with TERM=xterm-256color started from Terminal.app",
        &[
            ("TERM", "xterm-256color"),
            ("KITTY_WINDOW_ID", "1"),
            ("TERM_PROGRAM", "Apple_Terminal"),
        ],
    ),
    (
        "Terminal.app carrying a Warp, herdr and kitty shell's variables, \
         named kitty inside herdr as tiles run names it",
        &[
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("TERM", "xterm-256color"),
            ("WARP_SESSION_ID", "w"),
            ("HERDR_PANE_ID", "p1"),
            ("KITTY_WINDOW_ID", "1"),
        ],
    ),
    (
        "Ghostty",
        &[("TERM", "xterm-ghostty"), ("TERM_PROGRAM", "ghostty")],
    ),
    (
        "Warp",
        &[("TERM_PROGRAM", "WarpTerminal"), ("TERM", "xterm-256color")],
    ),
    (
        "iTerm2",
        &[("TERM_PROGRAM", "iTerm.app"), ("TERM", "xterm-256color")],
    ),
    (
        "WezTerm",
        &[("TERM_PROGRAM", "WezTerm"), ("TERM", "xterm-256color")],
    ),
    (
        "VS Code",
        &[("TERM_PROGRAM", "vscode"), ("TERM", "xterm-256color")],
    ),
    (
        "Rex",
        &[("TERM_PROGRAM", "rex"), ("TERM", "xterm-256color")],
    ),
    ("foot", &[("TERM", "foot")]),
    (
        "Windows Terminal",
        &[("WT_SESSION", "x"), ("TERM", "xterm-256color")],
    ),
    (
        "xterm",
        &[("TERM", "xterm"), ("XTERM_VERSION", "XTerm(390)")],
    ),
    (
        "Konsole",
        &[("TERM", "xterm-256color"), ("KONSOLE_VERSION", "230805")],
    ),
    (
        "herdr in a shell that came from tmux",
        &[
            ("TERM_PROGRAM", "herdr"),
            ("TERM", "xterm-256color"),
            ("TMUX", "/t,1,0"),
        ],
    ),
    (
        "an unnamed terminal over ssh",
        &[("TERM", "xterm-256color"), ("SSH_CONNECTION", "a 1 b 2")],
    ),
    ("no TERM", &[]),
    ("TERM=dumb", &[("TERM", "dumb")]),
    (
        "TILES_TERMINAL names another in Terminal.app",
        &[
            ("TERM_PROGRAM", "Apple_Terminal"),
            ("TILES_TERMINAL", "unknown"),
        ],
    ),
];

/// Every way Tiles asks the terminal, as a shell types it: `tiles run`, the
/// line the shell wiring runs, a resumed session, and `tiles doctor` and
/// `tiles check` on the terminal and with one end in a pipe.
const WAYS: &[&str] = &[
    "\"$TILES\" run codex",
    "\"$TILES\" run --from-shell codex",
    "\"$TILES\" run --from-shell codex resume 0199",
    "\"$TILES\" doctor",
    "\"$TILES\" check",
    "\"$TILES\" doctor | cat",
    "\"$TILES\" check | cat",
    "echo | \"$TILES\" doctor",
];

/// Runs `line` in a pseudo-terminal with only `vars` naming the terminal,
/// which answers device attributes whenever asked; returns every byte
/// written.
fn typed(lab: &Lab, line: &str, vars: Vars) -> Vec<u8> {
    typed_answering(lab, line, vars, b"\x1b[?1;2c")
}

/// [`typed`] in a terminal that answers `answer` when first asked device
/// attributes, and as a terminal does after that: where its cursor is, from
/// its screen, when asked, and device attributes each time.
fn typed_answering(lab: &Lab, line: &str, vars: Vars, answer: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let mut child = pty_process::blocking::Command::new("/bin/sh")
        .args(["-c", line])
        .env_clear()
        .env("TILES", TILES)
        .env("PATH", format!("{}:/usr/bin:/bin", lab.bin.display()))
        .env("HOME", lab.dir.join("home"))
        .env("TILES_CONFIG_DIR", lab.dir.join("config"))
        .env("TILES_STATE_DIR", lab.dir.join("config"))
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_WINDOW", "off")
        .envs(vars.iter().copied())
        .spawn(pts)
        .unwrap();
    let mut out = Vec::new();
    let mut screen = vt100::Parser::new(40, 120, 0);
    let mut buf = vec![0u8; 65536];
    let (mut reported, mut attributes) = (0, 0);
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                screen.process(&buf[..n]);
            }
        }
        while reported < count(&out, b"\x1b[6n") {
            reported += 1;
            let (y, x) = screen.screen().cursor_position();
            pty.write_all(format!("\x1b[{};{}R", y + 1, x + 1).as_bytes())
                .unwrap();
        }
        while attributes < count(&out, b"\x1b[c") {
            attributes += 1;
            pty.write_all(if attributes == 1 {
                answer
            } else {
                b"\x1b[?1;2c"
            })
            .unwrap();
        }
    }
    let _ = child.wait();
    out
}

/// What Terminal.app shows: it knows no string sequence but OSC, and of any
/// other (APC, PM, SOS, DCS) it drops the introducer and the closing ST and
/// prints the body. GNU screen writes a DCS string's body to its terminal
/// the same way.
fn printed(bytes: &[u8]) -> String {
    let mut kept = Vec::new();
    let mut in_body = false;
    let mut at = 0;
    while at < bytes.len() {
        let next = bytes.get(at + 1);
        if bytes[at] == 0x1b && matches!(next, Some(b'_' | b'^' | b'X' | b'P')) {
            in_body = true;
            at += 2;
        } else if in_body && bytes[at] == 0x1b && next == Some(&b'\\') {
            in_body = false;
            at += 2;
        } else {
            kept.push(bytes[at]);
            at += 1;
        }
    }
    let mut term = vt100::Parser::new(40, 120, 400);
    term.process(&kept);
    term.screen().contents()
}

/// A lab whose harnesses print one line and stop.
fn quiet_lab(name: &str) -> Lab {
    let lab = lab(name);
    for harness in ["codex", "claude", "opencode", "pi"] {
        let file = lab.bin.join(harness);
        std::fs::write(
            &file,
            format!("#!/bin/sh\n{ANSWERS_VERSION}echo \"{harness} here [$*]\"\n"),
        )
        .unwrap();
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
    }
    lab
}

#[test]
fn a_plain_terminal_is_never_shown_the_kitty_graphics_question() {
    let lab = quiet_lab("plain");
    for (name, vars) in PLAIN {
        for way in WAYS {
            let out = typed(&lab, way, vars);
            let shown = printed(&out);
            assert!(!shown.contains("Gi=31"), "{name}, {way}: {shown}");
            assert!(!has(&out, b"\x1b_"), "{name}, {way}: a sequence it has not");
            // The rest is asked as it was, in one write.
            let rest = plain_asked(name);
            assert!(out.starts_with(rest.as_bytes()), "{name}, {way}: {shown}");
            if PRINTS_DCS.contains(name) {
                assert!(!shown.contains("+q"), "{name}, {way}: {shown}");
            }
        }
    }
    done(&lab);
}

#[test]
fn every_other_terminal_is_asked_as_before_byte_for_byte() {
    let before = ASKED_BEFORE;
    let lab = quiet_lab("asked");
    for (name, vars) in ASKED {
        for way in WAYS {
            let out = typed(&lab, way, vars);
            assert!(
                out.starts_with(before.as_bytes()),
                "{name}, {way}: {:?}",
                String::from_utf8_lossy(&out)
            );
            assert!(
                !has(&out[before.len()..], b"\x1b_Gi=31"),
                "{name}, {way}: asked once"
            );
        }
    }
    done(&lab);
}

/// `--terminal` counts before the question as it does after it.
#[test]
fn the_terminal_flag_says_whether_the_question_is_asked() {
    let lab = quiet_lab("flag");
    let run = |terminal: &str, vars: Vars| {
        let line = format!("\"$TILES\" run --terminal {terminal} codex");
        typed(&lab, &line, vars).starts_with(b"\x1b_Gi=31")
    };
    assert!(!run("apple-terminal", &[("TERM", "xterm-kitty")]));
    assert!(run("unknown", PLAIN[0].1));
    done(&lab);
}

#[test]
fn every_harness_starts_on_a_plain_terminal_with_its_arguments() {
    let lab = quiet_lab("harnesses");
    for harness in ["codex", "claude", "opencode", "pi"] {
        for start in ["run", "run --from-shell"] {
            let line = format!("\"$TILES\" {start} {harness} last-words");
            let out = typed(&lab, &line, PLAIN[0].1);
            let shown = printed(&out);
            assert!(
                shown.contains(&format!("{harness} here [")) && shown.contains("last-words"),
                "{line}: {shown}"
            );
            assert!(!shown.contains("Gi=31"), "{line}: {shown}");
            assert!(!shown.contains("+q"), "{line}: {shown}");
            assert!(!has(&out, b"\x1b_"), "{line}");
        }
    }
    done(&lab);
}

#[test]
fn doctor_and_check_say_the_graphics_question_was_not_asked() {
    let lab = quiet_lab("not-asked");
    let vars = PLAIN[0].1;
    let doctor = printed(&typed(&lab, "\"$TILES\" doctor | head -5", vars));
    assert!(doctor.starts_with("tiles "), "{doctor}");
    assert!(
        doctor.contains("terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal)"),
        "{doctor}"
    );
    assert!(
        doctor.contains("  answers: kitty graphics not asked, sixel no"),
        "{doctor}"
    );
    let check = printed(&typed(&lab, "\"$TILES\" check | head -5", vars));
    assert!(check.starts_with("pass version: "), "{check}");
    assert!(
        check.contains("fail graphics: kitty not asked, sixel no, for the text route"),
        "{check}"
    );
    done(&lab);
}

/// A Ghostty opened with `open -na` from a shell in a herdr pane keeps the
/// pane's `HERDR_*` but answers XTVERSION itself, where herdr answers
/// libghostty: it is Ghostty alone, on the placeholder route, and says why.
#[test]
fn doctor_names_a_ghostty_opened_from_a_herdr_pane_ghostty_alone() {
    let lab = quiet_lab("stray-herdr");
    let vars: Vars = &[
        ("TERM", "xterm-ghostty"),
        ("TERM_PROGRAM", "ghostty"),
        ("TERM_PROGRAM_VERSION", "1.4.0"),
        (
            "GHOSTTY_RESOURCES_DIR",
            "/Applications/Ghostty.app/Contents/Resources/ghostty",
        ),
        ("HERDR_ENV", "1"),
        ("HERDR_PANE_ID", "w1-t1-p2"),
        ("HERDR_SOCKET_PATH", "/tmp/herdr-gone.sock"),
        ("HERDR_TAB_ID", "w1-t1"),
        ("HERDR_WORKSPACE_ID", "w1"),
    ];
    let ghostty = b"\x1b_Gi=31;OK\x1b\\\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62;22;52c";
    let doctor = printed(&typed_answering(
        &lab,
        "\"$TILES\" doctor | head -5",
        vars,
        ghostty,
    ));
    assert!(
        doctor.contains(
            "terminal: ghostty, route kitty-placeholders (TERM_PROGRAM=ghostty; HERDR_* ignored: \
             Ghostty answered XTVERSION itself, where herdr answers libghostty)"
        ),
        "{doctor}"
    );
    // herdr's own answer keeps it herdr.
    let herdr = b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c";
    let doctor = printed(&typed_answering(
        &lab,
        "\"$TILES\" doctor | head -5",
        vars,
        herdr,
    ));
    assert!(
        doctor.contains("terminal: ghostty inside herdr, route kitty-precut"),
        "{doctor}"
    );
    done(&lab);
}

/// A kitty started from Terminal.app keeps its `TERM_PROGRAM`: it is asked
/// and described as kitty, the terminal its route is decided for.
#[test]
fn doctor_and_check_ask_and_name_the_terminal_the_route_is_for() {
    let lab = quiet_lab("named");
    let vars: Vars = &[
        ("TERM", "xterm-256color"),
        ("KITTY_WINDOW_ID", "1"),
        ("TERM_PROGRAM", "Apple_Terminal"),
    ];
    let doctor = printed(&typed(&lab, "\"$TILES\" doctor | head -5", vars));
    assert!(
        doctor.contains("terminal: kitty, route kitty-placeholders"),
        "{doctor}"
    );
    assert!(doctor.contains("  answers: kitty graphics no,"), "{doctor}");
    let check = printed(&typed(&lab, "\"$TILES\" check | head -5", vars));
    assert!(
        check.contains("graphics: kitty no, sixel no, for the kitty-placeholders route"),
        "{check}"
    );
    done(&lab);
}

/// What `tiles run --terminal <terminal> codex` left on a 40 by 120 screen
/// that already held `lines` lines, the cursor on the row below them, in a
/// terminal that answers device attributes and the cursor's position as it
/// stands when asked; with every byte written.
fn run_on_screen(lab: &Lab, terminal: &str, lines: u16) -> (vt100::Parser, Vec<u8>) {
    let (screen, out, _) = run_answering(lab, terminal, lines, true, b"");
    (screen, out)
}

/// [`run_on_screen`], where the terminal answers where its cursor is only
/// if it `reports` (if not, it answers nothing to that question, device
/// attributes included), and `keys` are typed once it is asked where its
/// cursor is; with how long after the start the harness first wrote `got `.
/// A `tiles run` still going after 30 s is stopped.
fn run_answering(
    lab: &Lab,
    terminal: &str,
    lines: u16,
    reports: bool,
    keys: &[u8],
) -> (vt100::Parser, Vec<u8>, Option<Duration>) {
    use std::io::Write as _;
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        lab.bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", terminal, "codex"])
        .env("TILES_DISPLAYS", "off")
        .env("PATH", path)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_TEST_BLOCK", &lab.block)
        .env("TILES_TEST_CARD", &lab.card)
        .env("TILES_MOTION", "on")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TILES_THEME")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let mut screen = vt100::Parser::new(40, 120, 0);
    for line in 1..=lines {
        screen.process(format!("shell line {line}\r\n").as_bytes());
    }
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let (mut reported, mut attributes, mut typed) = (0, 0, false);
    let (mut out, mut got) = (Vec::new(), None);
    let mut buf = vec![0u8; 65536];
    let start = Instant::now();
    let deadline = start + Duration::from_secs(30);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        // Read only what has come, so a run that hangs silent still ends.
        let left = rustix::event::Timespec::try_from(left.min(Duration::from_millis(100))).unwrap();
        let mut fds = [rustix::event::PollFd::new(
            &pty,
            rustix::event::PollFlags::IN,
        )];
        if rustix::event::poll(&mut fds, Some(&left)).unwrap_or(0) == 0 {
            continue;
        }
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                screen.process(&buf[..n]);
                if got.is_none() && has(&out, b"got ") {
                    got = Some(start.elapsed());
                }
            }
        }
        // A terminal answers in order: the cursor's position as it stands
        // once everything before the question is on the screen, then device
        // attributes.
        let asked = count(&out, b"\x1b[6n");
        if asked > 0 && !typed {
            typed = true;
            pty.write_all(keys).unwrap();
        }
        while reports && reported < asked {
            reported += 1;
            let (y, x) = screen.screen().cursor_position();
            pty.write_all(format!("\x1b[{};{}R", y + 1, x + 1).as_bytes())
                .unwrap();
        }
        let questions = count(&out, b"\x1b[c") - if reports { 0 } else { asked };
        while attributes < questions {
            attributes += 1;
            pty.write_all(b"\x1b[?62;c").unwrap();
        }
    }
    if Instant::now() >= deadline {
        let _ = child.kill();
    }
    let _ = child.wait();
    (screen, out, got)
}

/// The rows of `screen` that hold a kitty placeholder cell.
fn placeholder_rows(screen: &vt100::Screen) -> Vec<u16> {
    let (rows, cols) = screen.size();
    (0..rows)
        .filter(|&y| {
            (0..cols).any(|x| {
                screen
                    .cell(y, x)
                    .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
            })
        })
        .collect()
}

/// A lab whose fake `codex` answers a version Tiles was not proved on, so
/// `tiles run` prints its notice before the harness starts.
fn noticed_lab(name: &str) -> Lab {
    let lab = lab(name);
    std::fs::write(
        lab.bin.join("codex"),
        fake_harness("\"$TILES_SESSION\"").replace("codex-cli 0.163.0", "codex-cli 0.1.0"),
    )
    .unwrap();
    lab
}

/// The screen model starts where the terminal's cursor is: `tiles run`
/// from a shell whose screen already holds lines, and Tiles' own notice
/// before the harness, draws the card on the rows the harness printed its
/// block on and puts the cursor back where the harness left it, so its next
/// text follows the card. Mid-screen, and on the last row, where every line
/// after scrolls the screen.
#[test]
fn the_card_and_the_cursor_land_where_the_harness_wrote_after_lines_already_on_screen() {
    for (terminal, lines) in [("ghostty", 12), ("ghostty", 39), ("kitty", 25)] {
        let case = format!("{terminal}, {lines} lines on screen");
        // A lab each: the harness stamps its card with its own session once.
        let lab = noticed_lab(&format!("start-row-{terminal}-{lines}"));
        let card: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&lab.card).unwrap()).unwrap();
        let rows = u16::try_from(card["rows"].as_u64().unwrap()).unwrap();
        let (screen, out) = run_on_screen(&lab, terminal, lines);
        let screen = screen.screen();
        let shown = screen.contents();
        let text: Vec<String> = screen.rows(0, 120).collect();
        let reply = text
            .iter()
            .position(|r| r.starts_with("assistant reply"))
            .unwrap_or_else(|| panic!("{case}: no reply on screen:\n{shown}"));
        let reply = u16::try_from(reply).unwrap();
        assert!(has(&out, "\u{10EEEE}".as_bytes()), "{case}: no card drawn");
        assert_eq!(
            placeholder_rows(screen),
            (reply + 1..=reply + rows).collect::<Vec<_>>(),
            "{case}: the card is not on the block's rows:\n{shown}"
        );
        let after = usize::from(reply + rows + 1);
        assert!(
            text[after].starts_with("done"),
            "{case}: the harness's next text is not below the card:\n{shown}"
        );
        // Tiles says its notice again once the harness is gone, where the
        // harness left the cursor.
        assert!(
            text[after + 1].starts_with("Tiles was proved on Codex"),
            "{case}: the cursor is not where the harness left it:\n{shown}"
        );
        assert_eq!(
            screen.cursor_position(),
            (reply + rows + 3, 0),
            "{case}: the cursor is not where the harness left it:\n{shown}"
        );
        // Above the reply, Tiles' notice, then the shell's lines, last
        // first, each where it was before Tiles began.
        let notice = usize::from(reply) - 1;
        assert!(
            text[notice].starts_with("Tiles was proved on Codex"),
            "{case}: the notice is not just above the reply:\n{shown}"
        );
        for (k, row) in (0..notice).rev().enumerate() {
            let line = usize::from(lines) - k;
            assert_eq!(
                text[row].trim_end(),
                format!("shell line {line}"),
                "{case}: the shell's lines were written over:\n{shown}"
            );
        }
        done(&lab);
    }
}

/// A terminal that answers its first questions but nothing when asked where
/// its cursor is still starts the harness, once the wait for a named
/// terminal is over, and the card lands where its block is, counted from
/// the top. Keys typed while Tiles waits for that answer reach the harness
/// as keys typed after the first answers always have, once it starts: a
/// harness that reads a line before it takes its terminal raw gets it.
#[test]
fn a_terminal_that_never_says_where_its_cursor_is_starts_the_harness_and_draws_from_the_top() {
    let lab = lab("no-cursor");
    std::fs::write(
        lab.bin.join("codex"),
        fake_harness("\"$TILES_SESSION\"").replacen(
            "sed ",
            "read -r line\nprintf 'got %s\\n' \"$line\"\nsed ",
            1,
        ),
    )
    .unwrap();
    let card: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&lab.card).unwrap()).unwrap();
    let rows = u16::try_from(card["rows"].as_u64().unwrap()).unwrap();
    let (screen, out, got) = run_answering(&lab, "ghostty", 0, false, b"ls\r");
    let screen = screen.screen();
    let shown = screen.contents();
    assert!(has(&out, b"\x1b[6n"), "the cursor was not asked");
    let got = got.unwrap_or_else(|| panic!("the harness never had the typed line:\n{shown}"));
    // The wait for a named terminal's answer, 10 s, and room for a slow host.
    assert!(
        got < Duration::from_secs(20),
        "the harness started after {got:?}"
    );
    assert!(shown.contains("got ls"), "{shown}");
    let text: Vec<String> = screen.rows(0, 120).collect();
    let reply = text
        .iter()
        .position(|r| r.starts_with("assistant reply"))
        .unwrap_or_else(|| panic!("no reply on screen:\n{shown}"));
    let reply = u16::try_from(reply).unwrap();
    assert_eq!(
        placeholder_rows(screen),
        (reply + 1..=reply + rows).collect::<Vec<_>>(),
        "the card is not on the block's rows:\n{shown}"
    );
    assert!(
        text[usize::from(reply + rows + 1)].starts_with("done"),
        "the harness's next text is not below the card:\n{shown}"
    );
    done(&lab);
}

/// A terminal that answered nothing when first asked is not asked where
/// its cursor is, and the harness still runs.
#[test]
fn a_terminal_that_answered_nothing_is_not_asked_where_its_cursor_is() {
    let lab = noticed_lab("no-answer");
    let out = run(&lab, "ghostty");
    assert!(has(&out, b"assistant reply"));
    assert!(
        !has(&out, b"\x1b[6n"),
        "a terminal that answered nothing was asked again"
    );
    done(&lab);
}
