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
    lab_made(name, prefix, suffix, &[])
}

/// [`lab`], its card made by a server of a session that draws each card as
/// text: the block is the text's (`TILES_TEXT_BLOCK`) and holds tokens
/// alone (`TILES_BARE_BLOCK`), as `tiles run` asks of its server in a
/// terminal that shows no picture.
fn text_lab(name: &str) -> Lab {
    let vars = [("TILES_TEXT_BLOCK", "1"), ("TILES_BARE_BLOCK", "1")];
    lab_made(name, "", "", &vars)
}

/// [`lab_beside`], the card's server told `vars` too.
fn lab_made(name: &str, prefix: &str, suffix: &str, vars: &[(&str, &str)]) -> Lab {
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
        .env_remove("TILES_TEXT_BLOCK")
        .envs(vars.iter().copied())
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
    if vars.is_empty() {
        assert_eq!(
            block.len(),
            usize::try_from(card["rows"].as_u64().unwrap()).unwrap()
        );
    }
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

/// ADR-236: herdr hides the terminal it runs in and answers its questions
/// itself, but leaves Rex's `REX_*` in its panes. With them a card is a
/// placed picture, which herdr passes on to Rex; in a Terminal.app, which
/// draws none, it is its text.
#[test]
fn a_picture_passes_a_multiplexer_to_the_terminal_its_variables_name() {
    let lab = lab("mux-rex");
    // What a herdr 0.9.5 pane answered the first round in a lab.
    let herdr = b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty\x1b\\\x1b[6;16;8t\x1b[?62;22c";
    let (block, card) = (lab.block.to_str().unwrap(), lab.card.to_str().unwrap());
    let pane = [
        ("TERM", "xterm-256color"),
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("TILES_TEST_BLOCK", block),
        ("TILES_TEST_CARD", card),
        ("TILES_MOTION", "on"),
        ("TILES_DISPLAYS", "off"),
        ("REX_BLOCK", "b1"),
    ];
    let line = "\"$TILES\" run codex";
    let out = typed_answering(&lab, line, &pane, herdr);
    assert!(
        has(&out, b"\x1b_Ga=T,f=100,t=d,q=2,C=1,i="),
        "a placed picture: {}",
        String::from_utf8_lossy(&out)
    );
    assert!(!has(&out, "\u{10EEEE}".as_bytes()), "no placeholders");
    done(&lab);
    let lab = self::lab("mux-none");
    let (block, card) = (lab.block.to_str().unwrap(), lab.card.to_str().unwrap());
    let pane = [
        ("TERM", "xterm-256color"),
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1:p1"),
        ("TILES_TEST_BLOCK", block),
        ("TILES_TEST_CARD", card),
        ("TILES_MOTION", "on"),
        ("TILES_DISPLAYS", "off"),
        ("__CFBundleIdentifier", "com.apple.Terminal"),
    ];
    let out = typed_answering(&lab, line, &pane, herdr);
    assert!(!has(&out, b"\x1b_Ga="), "no picture");
    assert!(
        has(&out, b"PNG: /"),
        "the card as text: {}",
        String::from_utf8_lossy(&out)
    );
    done(&lab);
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
/// answers its device attributes, so the run waits for no answer; with every byte written and what the screen showed once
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
        .spawn(pts)
        .unwrap();
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let mut term = vt100::Parser::new(40, 120, 0);
    let (mut out, mut settled) = (Vec::new(), None);
    let mut attributes = 0;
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

/// ADR-201: a terminal that shows no picture is composed too, and the card
/// is drawn as its text in its block's place: its title, and the path of
/// its picture on its last row, with no picture sent and no marker shown.
#[test]
fn a_terminal_without_images_draws_each_card_as_its_text() {
    let lab = lab("text");
    let out = run(&lab, "apple-terminal");
    assert!(
        !has(&out, b"\x1b_Ga=") && !has(&out, b"\x1bP0;1;0q"),
        "no picture is sent"
    );
    assert!(
        !has(&out, b"[tile:") && !has(&out, "\u{10EEEE}".as_bytes()),
        "no marker is shown"
    );
    assert!(has(&out, b"Signups dipped in W3"), "the card's title");
    assert!(
        has(&out, b"PNG: /"),
        "the path of the card's picture: {}",
        String::from_utf8_lossy(&out)
    );
    done(&lab);
}

/// Seen in tmux and as Terminal.app on 25 December 2026: a six-value card
/// drawn as text took its picture's rows, eight of text and then fifteen
/// blank before the reply went on, its values' dot was written `?`, their
/// indent was gone and the picture's path was cut at the card's width. The
/// block of a session that draws text is the text's: the reply goes on on
/// the row under the card's last line, each line is whole, and the path
/// can be read to its end.
#[test]
fn a_card_drawn_as_text_takes_the_rows_of_its_text_and_no_more() {
    let lab = text_lab("text-rows");
    let out = run(&lab, "apple-terminal");
    // The last frame before the terminal's own screen comes back.
    let leave = b"\x1b[?1049l";
    let end = out
        .windows(leave.len())
        .rposition(|w| w == leave)
        .expect("the session left its screen");
    let mut term = vt100::Parser::new(40, 120, 0);
    term.process(&out[..end]);
    let rows: Vec<String> = term.screen().rows(0, 120).collect();
    let shown = rows.join("\n");
    let at = |what: &str| {
        rows.iter()
            .position(|r| r.trim_end() == what)
            .unwrap_or_else(|| panic!("no row {what:?} in:\n{shown}"))
    };
    let title = at("\u{258d} Signups dipped in W3");
    for (n, value) in ["W1 \u{b7} signups: 412", "W6 \u{b7} signups: 489"]
        .iter()
        .enumerate()
    {
        let row = &rows[title + 1 + n * 5];
        assert_eq!(row.trim_end(), format!("  week: {value}"), "{shown}");
    }
    let path = rows[title + 7..]
        .iter()
        .take_while(|r| r.starts_with("  "))
        .map(|r| r.trim())
        .collect::<String>();
    // The folder may be written by another of its names (macOS).
    let id = lab.card.file_stem().unwrap().to_str().unwrap();
    assert!(
        path.starts_with("PNG: /") && path.ends_with(&format!("/cache/cards/{id}.png")),
        "{path:?} in:\n{shown}"
    );
    // The reply goes on under the card: no blank row of a picture's height.
    let after = at("done");
    let last = rows[..after].iter().rposition(|r| !r.trim().is_empty());
    assert_eq!(last, Some(after - 1), "{shown}");
    assert!(
        after - title <= 12,
        "{} rows for a card of text:\n{shown}",
        after - title
    );
    assert!(!shown.contains("[tile:") && !shown.contains('?'), "{shown}");
    done(&lab);
}

/// `tiles check` with the session's trace says the session saw its card
/// whole: it reported "never saw it whole, so it stayed blank" after every
/// composed session, since only the painter this screen replaced wrote the
/// line it reads.
#[test]
fn tiles_check_reads_a_composed_sessions_trace_as_its_card_seen_whole() {
    let lab = lab("check-trace");
    let trace = lab.dir.join("trace.txt");
    let out = run_with(&lab, "kitty", &[("TILES_TRACE", &trace)]);
    assert!(has(&out, b"\x1b_G"), "the card was drawn");
    let said = std::fs::read_to_string(&trace).unwrap();
    // It holds the session's token: its owner's alone, whatever the umask.
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&trace).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600, "the trace file's mode");
    let id = lab.card.file_stem().unwrap().to_str().unwrap().to_string();
    assert_eq!(
        said.lines()
            .filter(|l| l.contains(&format!(" {id} whole: ")))
            .count(),
        1,
        "{said}"
    );
    let check = Command::new(TILES)
        .arg("check")
        .env("TILES_TRACE", &trace)
        .env("TILES_CACHE_DIR", &lab.cache)
        .env("TILES_DISPLAYS", "off")
        .env("TILES_UPDATE_CHECK", "off")
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&check.stdout).into_owned();
    let want = format!(
        "pass trace: the last session in {} saw its 1 card whole: {id}",
        trace.display()
    );
    assert!(report.lines().any(|l| l == want), "{report}\n{said}");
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
    let mut attributes = 0;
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
        // Device attributes, the first time with the rest of the first
        // round's answers.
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

#[test]
fn narrowing_the_pane_past_a_wide_character_keeps_the_harness_alive() {
    // vt100 0.16.2 panics when a wide character ends at the new last column;
    // a screen model that let it through would end `tiles run` with 101 and
    // the harness with SIGHUP before it wrote its mark.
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
    assert!(mark.exists(), "the harness ran to its end");
    done(&lab);
}

/// Each picture `out` sends whole (`a=T` or `a=t`), with where it starts,
/// its image id and its bytes.
fn sent_pictures(out: &[u8]) -> Vec<(usize, u32, Vec<u8>)> {
    let mut sent = Vec::new();
    let mut open: Option<(usize, u32, Vec<u8>)> = None;
    let mut at = 0;
    while let Some(start) = out[at..].windows(3).position(|w| w == b"\x1b_G") {
        let start = at + start;
        let Some(end) = out[start..].windows(2).position(|w| w == b"\x1b\\") else {
            break;
        };
        let body = &out[start + 3..start + end];
        at = start + end + 2;
        let (keys, data) = match body.iter().position(|&b| b == b';') {
            Some(semi) => (&body[..semi], &body[semi + 1..]),
            None => (body, &[][..]),
        };
        let keys = String::from_utf8_lossy(keys);
        let key = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
                .map(str::to_string)
        };
        let action = key("a");
        if matches!(action.as_deref(), Some("T" | "t")) {
            let id = key("i").and_then(|i| i.parse().ok()).unwrap_or(0);
            open = Some((start, id, Vec::new()));
        } else if action.is_some() {
            open = None;
            continue;
        }
        if let Some((_, _, b64)) = open.as_mut() {
            b64.extend_from_slice(data);
        }
        if key("m").as_deref() != Some("1")
            && let Some((start, id, b64)) = open.take()
        {
            sent.push((start, id, base64(&b64)));
        }
    }
    sent
}

/// `b64` decoded, standard alphabet, padding allowed.
fn base64(b64: &[u8]) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => u32::from(c - b'A'),
        b'a'..=b'z' => u32::from(c - b'a') + 26,
        b'0'..=b'9' => u32::from(c - b'0') + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut bytes = Vec::new();
    for quad in b64.chunks(4) {
        let digits: Vec<u32> = quad
            .iter()
            .take_while(|&&c| c != b'=')
            .map(|&c| value(c))
            .collect();
        let n = digits.iter().fold(0, |n, d| (n << 6) | d) << (6 * (4 - digits.len()));
        bytes.extend(n.to_be_bytes()[1..digits.len()].iter());
    }
    bytes
}

/// ADR-021: switching theme inside a kitty session draws the session's
/// card again under its id, and the composed screen sends the new picture
/// once and places it where the card is, so the card already on screen
/// shows it. No row is typed again.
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
         sleep 0.3\n\
         printf 'theme set\\n'\n\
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
    let old = tiles_term::kitty::virtual_png_fitted(image, &before, cols, rows);
    let settled = out
        .windows(old.len())
        .position(|w| w == old.as_slice())
        .expect("the card in the default theme was sent first");
    let sent = sent_pictures(&out);
    let new: Vec<&(usize, u32, Vec<u8>)> =
        sent.iter().filter(|(_, _, png)| *png == after).collect();
    assert_eq!(new.len(), 1, "the card in the new theme is sent once");
    let (at, id, _) = *new[0];
    assert!(settled < at, "after the card in the default theme");
    let placed = format!("a=p,U=1,q=2,i={id},");
    assert!(
        has(&out[at..], placed.as_bytes()),
        "the card in the new theme is placed where the card is"
    );
    assert!(
        !has(&out[at..], format!("[tile:{name}").as_bytes()),
        "no row is typed again"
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
/// Terminal.app prints and GNU screen writes to its terminal as text, even
/// where it is named tmux.
const XTGETTCAP: [&str; 3] = [
    "\x1bP+q6b697474792d71756572792d6470695f78\x1b\\",
    "\x1bP+q6b697474792d71756572792d6f735f6e616d65\x1b\\",
    "\x1bP+q6b697474792d71756572792d666f6e745f73697a65\x1b\\",
];

/// The terminals of [`PLAIN`] that show a DCS string's body.
const PRINTS_DCS: [&str; 3] = [
    "Terminal.app",
    "GNU screen",
    "GNU screen started from a tmux shell",
];

/// The terminals of [`PLAIN`] named tmux, which are not asked the XTGETTCAP
/// questions either: GNU screen started from a tmux shell is named tmux too.
const NAMED_TMUX: [&str; 4] = [
    "tmux",
    "an older tmux",
    "tmux over ssh",
    "GNU screen started from a tmux shell",
];

/// What a plain terminal named `name` in [`PLAIN`] is asked: the questions
/// of before but the kitty graphics question, and where it shows a DCS
/// string's body ([`PRINTS_DCS`]) or is named tmux ([`NAMED_TMUX`]) but the
/// XTGETTCAP questions too.
fn plain_asked(name: &str) -> String {
    let mut asked = ASKED_BEFORE[GRAPHICS.len()..].to_string();
    if PRINTS_DCS.contains(&name) || NAMED_TMUX.contains(&name) {
        for q in XTGETTCAP {
            asked = asked.replace(q, "");
        }
    }
    asked
}

/// The variables a terminal sets, as a list of its name and value.
type Vars = &'static [(&'static str, &'static str)];

/// Terminals that draw text whatever they answer, by what Tiles can see
/// before it asks: none of them is sent the kitty graphics question. Only a
/// `TMUX` a tmux pane left behind gives way after, when the terminal answers
/// XTVERSION with its own name and takes its own route.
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
    (
        "GNU screen started from a tmux shell",
        &[
            ("TERM_PROGRAM", "tmux"),
            ("TERM", "screen.xterm-256color"),
            ("TMUX", "/t,1,0"),
            ("STY", "1.a"),
        ],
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
/// attributes, and device attributes each time after that.
fn typed_answering(lab: &Lab, line: &str, vars: &[(&str, &str)], answer: &[u8]) -> Vec<u8> {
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
    let mut buf = vec![0u8; 65536];
    let mut attributes = 0;
    let count =
        |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).filter(|w| *w == needle).count();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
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
            // Where its rows break depends on how long this checkout's
            // paths are, so the words are looked for with the breaks out.
            let words: String = shown.split_whitespace().collect();
            assert!(
                words.contains(&format!("{harness}here[")) && words.contains("last-words"),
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
    // herdr's own answer keeps it herdr, which passes the pictures on.
    let herdr = b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c";
    let doctor = printed(&typed_answering(
        &lab,
        "\"$TILES\" doctor | head -5",
        vars,
        herdr,
    ));
    assert!(
        doctor.contains("terminal: ghostty inside herdr, route kitty-precut")
            && doctor.contains("  herdr: pictures pass through to ghostty"),
        "{doctor}"
    );
    done(&lab);
}

/// Zed opened from Ghostty keeps Ghostty's `GHOSTTY_RESOURCES_DIR` beside its
/// own `TERM_PROGRAM`: `tiles doctor` names no terminal by that leftover.
#[test]
fn doctor_names_no_terminal_by_another_terminals_leftover_variable() {
    let lab = quiet_lab("unknown-program-stray");
    let vars: Vars = &[
        ("TERM", "xterm-256color"),
        ("TERM_PROGRAM", "zed"),
        (
            "GHOSTTY_RESOURCES_DIR",
            "/Applications/Ghostty.app/Contents/Resources/ghostty",
        ),
    ];
    let doctor = printed(&typed(&lab, "\"$TILES\" doctor | head -5", vars));
    assert!(doctor.contains("terminal: unknown, "), "{doctor}");
    assert!(!doctor.contains("ghostty"), "{doctor}");
    done(&lab);
}

/// `tiles run --dry-run` reports the route `tiles run` draws with: Konsole,
/// which Tiles does not know, by the kitty graphics it answered, and a herdr
/// pane, whether a variable it leaves names Rex or nothing names the
/// terminal, by the cut pictures herdr passes on.
#[test]
fn a_dry_run_reports_the_route_tiles_run_draws_with() {
    let lab = quiet_lab("dry-drawn");
    let konsole: Vars = &[("TERM", "xterm-256color"), ("KONSOLE_VERSION", "230805")];
    let out = typed_answering(
        &lab,
        "\"$TILES\" run --dry-run codex",
        konsole,
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b[?62;1;4c",
    );
    let said = String::from_utf8_lossy(&out);
    assert!(
        has(&out, b"terminal: unknown, route kitty-precut ("),
        "{said}"
    );
    let herdr: Vars = &[("TERM_PROGRAM", "herdr"), ("HERDR_PANE_ID", "w1-t1-p2")];
    let out = typed_answering(
        &lab,
        "\"$TILES\" run --dry-run codex",
        herdr,
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c",
    );
    let said = String::from_utf8_lossy(&out);
    assert!(
        has(
            &out,
            b"terminal: unknown inside herdr, route kitty-precut ("
        ) && has(&out, b"herdr passes kitty graphics through"),
        "{said}"
    );
    let rex: Vars = &[
        ("TERM_PROGRAM", "herdr"),
        ("HERDR_PANE_ID", "w1-t1-p2"),
        ("REX_BLOCK", "b1"),
    ];
    let out = typed_answering(
        &lab,
        "\"$TILES\" run --dry-run codex",
        rex,
        b"\x1b_Gi=31;OK\x1b\\\x1bP>|libghostty 1.4.0\x1b\\\x1b[?62;22c",
    );
    let said = String::from_utf8_lossy(&out);
    assert!(
        has(&out, b"terminal: rex inside herdr, route kitty-precut ("),
        "{said}"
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
/// terminal that answers device attributes; with every byte written. A
/// `tiles run` still going after 30 s is stopped.
fn run_on_screen(lab: &Lab, terminal: &str, lines: u16) -> (vt100::Parser, Vec<u8>) {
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
    let mut attributes = 0;
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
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
            }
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
    (screen, out)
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

/// The composed screen starts where the terminal's cursor is: `tiles run`
/// from a shell whose screen already holds lines, and Tiles' own notice
/// before the harness, leaves the shell's lines where they were and the
/// harness's text below them, its next text after the card's rows.
/// Mid-screen, and on the last row, where every line after scrolls the
/// screen.
#[test]
fn the_card_and_the_cursor_land_where_the_harness_wrote_after_lines_already_on_screen() {
    for (terminal, lines) in [("ghostty", 12), ("ghostty", 39), ("kitty", 25)] {
        let case = format!("{terminal}, {lines} lines on screen");
        // A lab each: the harness stamps its card with its own session once.
        let lab = noticed_lab(&format!("start-row-{terminal}-{lines}"));
        let card: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&lab.card).unwrap()).unwrap();
        let rows = usize::try_from(card["rows"].as_u64().unwrap()).unwrap();
        let (screen, out) = run_on_screen(&lab, terminal, lines);
        let screen = screen.screen();
        let shown = screen.contents();
        let text: Vec<String> = screen.rows(0, 120).collect();
        let reply = text
            .iter()
            .position(|r| r.starts_with("assistant reply"))
            .unwrap_or_else(|| panic!("{case}: no reply on screen:\n{shown}"));
        assert!(has(&out, "\u{10EEEE}".as_bytes()), "{case}: no card drawn");
        assert!(
            text[reply + rows + 1].starts_with("done"),
            "{case}: the harness's next text is not below the card:\n{shown}"
        );
        // Above the reply, any notice of Tiles', then the shell's lines,
        // last first, each where it was before Tiles began.
        let above = if text[reply - 1].starts_with("Tiles was proved on Codex") {
            reply - 1
        } else {
            reply
        };
        for (k, row) in (0..above).rev().enumerate() {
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
