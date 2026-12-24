//! The invisible screen's whole pipe, sink by sink: the hostile corpus, and
//! `tiles replay` on a log, and the log a session writes.
#![cfg(feature = "compose")]

use std::fmt::Write as _;
use std::process::Command;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::log::{Writer, read};
use tiles_term::compose::mirror::MIRRORED;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::sniff::{Item, Splitter, Str};
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::image::Rgba;
use tiles_term::kitty;

mod asked;

const SINKS: [Sink; 4] = [
    Sink::PlaceholderKitty,
    Sink::PlaceholderSteps,
    Sink::Precut,
    Sink::Sixel,
];
/// The one card this session made.
const CARD: &str = "a1b2c3";

/// A deck of [`CARD`], 20 by 3 cells, or of none.
struct One(bool, Vec<CardId>);

fn image() -> CardId {
    kitty::image_id(0x00a1_b2c3)
}

impl One {
    fn new(card: bool) -> Self {
        Self(card, if card { vec![image()] } else { Vec::new() })
    }
}

impl Art for One {
    fn png(&mut self, card: CardId, step: u8, first: u16, _: u16) -> Option<Vec<u8>> {
        (self.0 && card == image()).then(|| format!("png {step} {first}").into_bytes())
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        (self.0 && card == image()).then_some((20, 3))
    }
    fn rgba(&mut self, card: CardId, step: u8, _: u16, count: u16) -> Option<Rgba> {
        let (w, h) = (20 * 9, u32::from(count.min(3)) * 18);
        let px = [step, 128, 64, 255].repeat(usize::try_from(w * h).ok()?);
        (self.0 && card == image())
            .then(|| Rgba::new(w, h, px))
            .flatten()
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (self.0 && id == CARD).then(|| Card {
            id: image(),
            cols: 20,
            rows: 3,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.1)
    }
}

fn facts() -> Facts {
    Facts {
        da1: Some("62;22".into()),
        da2: Some("1;4000;32".into()),
        version: Some("kitty(0.32.2)".into()),
        keyboard: true,
        colours: [Some((1, 2, 3)); 3],
        cell_px: Some((9, 18)),
        sync: true,
        graphemes: true,
        ..Facts::default()
    }
}

fn digits(body: &[u8]) -> bool {
    body.len() <= 64 && body.iter().all(|b| b.is_ascii_digit() || *b == b';')
}

/// What is wrong with `out` as terminal bytes, if anything: the closed set
/// of what Tiles may write, with nothing that asks the terminal a question,
/// loads a file or carries a control. `card` allows placeholder cells.
fn wrong(out: &[u8], card: bool) -> Option<String> {
    let mut bad = None;
    let mut text = Vec::new();
    Splitter::default().feed(out, &mut |item| {
        let ok = match item {
            Item::Text(t) => {
                text.extend_from_slice(t);
                t.iter()
                    .all(|b| *b >= 0x20 || matches!(*b, 0x07 | b'\r' | b'\n'))
            }
            Item::Csi(b, b'H' | b'G' | b'm' | b'J' | b'K') => digits(b) || b == b">4" || other(b),
            Item::Csi([b'?', b @ ..], b'h' | b'l') => b.split(|c| *c == b';').all(mode),
            Item::Csi([b'>' | b'<' | b'=', b @ ..], b'u') => digits(b),
            Item::Csi([b, b' '], b'q') => b.is_ascii_digit(),
            Item::Csi(b, b't') => matches!(b, b"22;0" | b"23;0"),
            Item::String(Str::Apc, b, _) => b.starts_with(b"G") && pictures(out),
            Item::String(Str::Dcs, b, _) => sixel(b),
            Item::String(Str::Osc, b, _) => std::str::from_utf8(b).is_ok_and(|t| {
                let asks = t.ends_with(";?");
                !asks && t.len() <= 140_000 && !t.chars().any(char::is_control)
            }),
            item => matches!(item, Item::Esc(None, b'=' | b'>')),
        };
        if !ok && bad.is_none() {
            bad = Some(format!("{item:?}"));
        }
    });
    if bad.is_some() {
        return bad;
    }
    let Ok(text) = String::from_utf8(text) else {
        return Some("cell text that is not UTF-8".into());
    };
    text.chars()
        .find(|c| {
            let drawn = card && *c == kitty::PLACEHOLDER;
            let control = c.is_control() && !matches!(c, '\x07' | '\r' | '\n');
            let hidden = matches!(*c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{feff}')
                || ('\u{202a}'..='\u{202e}').contains(c)
                || ('\u{2066}'..='\u{2069}').contains(c)
                || ('\u{e0000}'..='\u{e007f}').contains(c);
            control || hidden || (*c == kitty::PLACEHOLDER && !drawn)
        })
        .map(|c| format!("cell text {c:?}"))
}

/// A private mode Tiles sets: its own and those it mirrors.
fn mode(n: &[u8]) -> bool {
    let n = std::str::from_utf8(n).ok().and_then(|n| n.parse().ok());
    n.is_some_and(|n: u16| matches!(n, 7 | 25 | 1049 | 2026 | 2027) || MIRRORED.contains(&n))
}

/// Whether every graphics command carries its data inline and asks for no
/// answer; read from the bytes, as the splitter keeps no such body.
fn pictures(out: &[u8]) -> bool {
    let starts = out.windows(3).enumerate().filter(|(_, w)| w == b"\x1b_G");
    let mut all = starts.map(|(at, _)| {
        let keys = out[at + 3..].split(|b| matches!(*b, b';' | 0x1b)).next();
        String::from_utf8_lossy(keys.unwrap_or_default()).into_owned()
    });
    all.all(|keys| {
        let has = |k: &str| keys.split(',').any(|x| x == k);
        let quiet = has("q=2") || keys.starts_with("m=");
        let outside = ["t=f", "t=t", "t=s", "a=q"].iter().any(|k| has(k));
        quiet && !outside
    })
}

/// Whether a device control string is a sixel picture and nothing else:
/// its header, then colours, repeats and sixel data.
fn sixel(body: &[u8]) -> bool {
    body.strip_prefix(b"0;1;0q\"1;1;").is_some_and(|data| {
        data.iter()
            .all(|b| b.is_ascii_digit() || b"#;!$-".contains(b) || (b'?'..=b'~').contains(b))
    })
}

/// `modifyOtherKeys`, the one `CSI > ... m`.
fn other(body: &[u8]) -> bool {
    matches!(body, [b'>', b'4', b';', n] if n.is_ascii_digit())
}

/// Plays chunks through a pipe with a frame after each, checks the three
/// properties, and returns every byte.
fn play(which: Sink, card: bool, chunks: &[&[u8]], name: &str) -> Vec<u8> {
    let facts = facts();
    let mut p = Pipe::new((12, 60), facts.clone(), sink::make(which, 4, &facts), None);
    p.scene.entrance(Some((4, 39)), 2);
    let mut deck = One::new(card);
    let mut now = Duration::ZERO;
    let mut all = p.enter();
    let mut seen = vt100::Parser::new(12, 60, 0);
    seen.process(&all);
    let mut write = |bytes: &[u8]| {
        seen.process(bytes);
        let text = seen.screen().contents();
        assert!(!text.contains("[tile:"), "{which:?} {name}: {text:?}");
        all.extend_from_slice(bytes);
    };
    for chunk in chunks {
        now += Duration::from_millis(1);
        let effects = p.feed(chunk, now);
        write(&effects.to_terminal);
        write(&p.mouse());
        // A held update, a stalled block and an entrance all run out.
        for _ in 0..3 {
            now += Duration::from_secs(2);
            let frame = p.frame(&mut deck, now);
            write(&frame);
        }
    }
    let left = p.leave();
    write(&left);
    assert_eq!(p.failures(), 0, "{which:?} {name}");
    assert!(p.router.ledger.is_empty(), "{which:?} {name}");
    if let Some(bad) = wrong(&all, card) {
        panic!("{which:?} {name}: {bad}");
    }
    all
}

fn corpus() -> Vec<String> {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/hostile/text.json")).unwrap();
    let entries = json["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_hostile_corpus_through_the_whole_pipe_holds_the_three_properties() {
    for which in SINKS {
        for card in [false, true] {
            for entry in corpus() {
                let e = entry.as_bytes();
                play(which, card, &[e], &format!("{entry:?}"));
                // As what each carrier of text holds.
                for (open, close) in [
                    ("\x1b]0;", "\x07"),
                    ("\x1b]9;", "\x1b\\"),
                    ("\x1b]99;;", "\x1b\\"),
                    ("\x1b]777;notify;", "\x07"),
                    ("\x1b]52;c;", "\x07"),
                    ("\x1b]8;;https://", "\x1b\\x\x1b]8;;\x1b\\"),
                    ("\x1b]12;", "\x07"),
                    ("\x1b]22;", "\x1b\\"),
                    ("\x1bP", "\x1b\\"),
                    ("\x1b_G", "\x1b\\"),
                    (
                        "[tile:a1b2c3 01/03] ",
                        "\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]",
                    ),
                    ("[tile:ffffff 01/02] ", "\r\n[tile:ffffff 02/02]"),
                ] {
                    let whole = format!("{open}{entry}{close}");
                    play(which, card, &[whole.as_bytes()], &format!("{whole:?}"));
                }
            }
        }
    }
}

#[test]
fn a_corpus_entry_cut_anywhere_holds_them_too() {
    for which in SINKS {
        for entry in corpus() {
            let e = entry.as_bytes();
            for at in 1..e.len() {
                play(
                    which,
                    true,
                    &[&e[..at], &e[at..]],
                    &format!("{entry:?} at {at}"),
                );
            }
            for at in 0..e.len() {
                // Never finished, and text after it.
                play(
                    which,
                    true,
                    &[&e[..at], b"after\r\n"],
                    &format!("{entry:?} to {at}"),
                );
            }
        }
    }
}

#[test]
fn what_an_agent_could_do_to_a_terminal_it_cannot_do_through_the_pipe() {
    let forged = format!("{}", kitty::PLACEHOLDER);
    let attacks: [&[u8]; 14] = [
        b"\x1b_Ga=T,f=100,t=f;L2V0Yy9wYXNzd2Q=\x1b\\",
        b"\x1b_Ga=d,d=A\x1b\\",
        b"\x1b_Gi=31,a=q;AAAA\x1b\\",
        b"\x1b]52;c;?\x07",
        b"\x1b]11;?\x07\x1b]10;#ff0000\x07\x1b]4;1;#00ff00\x07",
        b"\x1b[6n\x1b[c\x1b[>c\x1b[>q\x1b[?u\x1b[18t\x1b[21t\x1b[?2026$p",
        b"\x1b[8;50;200t\x1b[3;0;0t\x1b[2t",
        b"\x1bP+q524742\x1b\\\x1bP$qm\x1b\\",
        b"\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[>7u\x1b[>4;2m\x1b[5 q\x1b=\x1b[22;0t",
        b"\x1b[?2026hnever ended",
        b"\x1bc\x1b[!p",
        b"\x1b]1337;File=inline=1:AAAA\x07\x1b]133;A\x07\x1b]7;file://h/\x07",
        forged.as_bytes(),
        b"\x9b31m\x9d0;x\x9c\xff\xfe\xc0\x80",
    ];
    for which in SINKS {
        for attack in attacks {
            let all = play(which, false, &[attack], &format!("{attack:02x?}"));
            // No picture is named where this session made none.
            assert!(
                !all.windows(3).any(|w| w == b"\x1b_G"),
                "{which:?} {attack:02x?}"
            );
        }
    }
}

#[test]
fn the_checks_see_what_they_are_for() {
    for bad in [
        &b"\x1b[6n"[..],
        b"\x1b[c",
        b"\x1b]52;c;?\x07",
        b"\x1b_Ga=T,t=f,q=2;AA\x1b\\",
        b"\x1b_Ga=q;AA\x1b\\",
        b"\x1b[21t",
        b"\x1b[?u",
        b"\x01",
        "\u{202e}".as_bytes(),
        "\u{10eeee}".as_bytes(),
        "\u{9b}".as_bytes(),
        b"\x1bP1$r\x1b\\",
        b"\x1b\xff",
        "\x1b\u{9b}".as_bytes(),
    ] {
        assert!(wrong(bad, false).is_some(), "{bad:02x?}");
    }
    assert_eq!(
        wrong(b"\x1b[?2026h\x1b[1;1Hhi\x1b[0m\x1b[?2026l", false),
        None
    );
}

/// A scripted session: a still conversation, a block typed row by row over
/// an input box, a resize, the end.
fn scripted() -> Vec<u8> {
    let mut log = Vec::new();
    let mut w = Writer::new(&mut log).unwrap();
    w.write(0, &Rec::Facts(&facts().to_json())).unwrap();
    w.write(0, &Rec::Resize { rows: 24, cols: 80 }).unwrap();
    let (id, rows) = (image(), 8u16);
    let mut at = 0;
    let mut draw = |block: u16, after: &str| {
        at += 45_000;
        let mut s = String::from("\x1b[?2026h\x1b[?1049h\x1b[2J\x1b[2;3HHere is the chart.");
        for i in 1..=block {
            let _ = write!(s, "\x1b[{};3H[tile:{CARD} {i:02}/{rows:02}]", 3 + i);
        }
        let foot = "\x1b[23;1H> box\x1b[24;1Hspin";
        let _ = write!(s, "\x1b[13;3H{after}{foot} {at}\x1b[23;3H\x1b[?2026l");
        w.write(at, &Rec::Out(s.as_bytes())).unwrap();
        if block == 1 {
            w.write(at, &Rec::Card { id, cols: 20, rows }).unwrap();
        }
    };
    for i in 0..=rows {
        draw(i, "");
    }
    draw(rows, "The reply goes on.");
    w.write(at + 10, &Rec::In(b"x")).unwrap();
    w.write(at + 2_000_000, &Rec::Resize { rows: 20, cols: 60 })
        .unwrap();
    w.write(at + 2_000_100, &Rec::Exit(0)).unwrap();
    log
}

#[test]
fn replaying_a_log_twice_gives_equal_bytes_and_a_held_whole_card() {
    let dir = std::env::temp_dir().join(format!("tiles-replay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("a.log");
    std::fs::write(&log, scripted()).unwrap();
    for sink in ["kitty", "steps", "precut"] {
        let run = |out: &str| {
            let out = dir.join(out);
            let ran = Command::new(env!("CARGO_BIN_EXE_tiles"))
                .args(["replay", "--sink", sink, "--out"])
                .args([&out, &log])
                .output()
                .unwrap();
            let said = String::from_utf8(ran.stdout).unwrap();
            assert!(
                ran.status.success(),
                "{}",
                String::from_utf8_lossy(&ran.stderr)
            );
            (std::fs::read(&out).unwrap(), said)
        };
        let ((one, said), (two, _)) = (run("one"), run("two"));
        assert!(one.len() > 1000, "{sink}");
        assert_eq!(one, two, "{sink}");
        for line in ["bare marker frames 0\n", "failures caught 0\n"] {
            assert!(said.contains(line), "{sink} {line:?}: {said}");
        }
        assert!(
            said.contains("most rows changed between two held frames 1\n"),
            "{said}"
        );
        let held = said.lines().find_map(|l| l.strip_prefix("held frames "));
        // One for each row but the last, and any the reveal waits for.
        assert!(
            held.is_some_and(|n| n.parse().is_ok_and(|n: u32| n >= 7)),
            "{said}"
        );
        assert!(
            said.contains(&format!("block {CARD} last row to its card")),
            "{said}"
        );
    }
    for name in ["a.log", "one", "two"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    std::fs::remove_dir(&dir).unwrap();
}

/// Real harnesses with a scripted model on the loopback, made-up rows, each
/// path, session and id written over: one chart each, on every sink.
#[test]
fn a_recorded_harness_shows_no_marker_and_holds_for_its_card() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/compose");
    let mut logs: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    logs.sort();
    assert_ne!(logs.len(), 0, "no log in {dir}");
    for log in logs {
        for sink in ["kitty", "steps", "precut", "sixel"] {
            let ran = Command::new(env!("CARGO_BIN_EXE_tiles"))
                .args(["replay", "--sink", sink])
                .arg(&log)
                .output()
                .unwrap();
            let said = String::from_utf8(ran.stdout).unwrap();
            let name = format!("{} {sink}: {said}", log.display());
            for line in ["bare marker frames 0\n", "failures caught 0\n"] {
                assert!(said.contains(line), "{name}");
            }
            let number = |key: &str| {
                let line = said.lines().find_map(|l| l.strip_prefix(key));
                line.and_then(|n| n.trim().parse::<usize>().ok())
            };
            assert!(number("held frames").is_some_and(|n| n > 0), "{name}");
            // The recordings are 42 rows high; their spinners, boxes and
            // status lines stand in the last six.
            let top = number("highest row changed between two held frames");
            assert!(top.is_none_or(|y| y >= 36), "{name}");
            assert!(said.contains("last row to its card"), "{name}");
        }
    }
}

/// Runs a session of a stand-in agent that is recorded in `log`.
fn record(dir: &std::path::Path, log: &std::path::Path) {
    session(dir, log, true, false);
}

/// The same, with the invisible screen or without, and killed once the agent
/// has answered or left to end: what it wrote and how it ended.
fn session(
    dir: &std::path::Path,
    log: &std::path::Path,
    composed: bool,
    killed: bool,
) -> (Vec<u8>, std::process::ExitStatus) {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let agent = dir.join("bin/codex");
    let script = "#!/bin/sh\n[ \"$1\" = --version ] && { echo 'codex-cli 0.172.0'; exit 0; }\n\
                  printf 'AGENT-UP'\nread -r line\nprintf 'got %s' \"$line\"\nsleep 0.3\nexit 7\n";
    std::fs::write(&agent, script).unwrap();
    std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(30, 100)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let mut child = pty_process::blocking::Command::new(env!("CARGO_BIN_EXE_tiles"))
        .args(["run", "--terminal", "kitty", "codex"])
        .env("PATH", format!("{}:{path}", dir.join("bin").display()))
        .env("HOME", dir)
        .env("TILES_COMPOSE", if composed { "1" } else { "0" })
        .env("TILES_COMPOSE_RECORD", log)
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CELL_PX", "16x32")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let early = asked::first_questions(&mut pty);
    pty.write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
        .unwrap();
    let mut screen = vt100::Parser::new(30, 100, 0);
    screen.process(&early);
    let (mut out, mut typed, mut reported) = (early, false, 0);
    let mut buf = vec![0u8; 65536];
    while let Ok(n) = pty.read(&mut buf) {
        out.extend_from_slice(&buf[..n]);
        screen.process(&buf[..n]);
        // Where its cursor is, when the wrapper asks just before the
        // harness starts: as a terminal answers, then device attributes.
        let asked = out.windows(4).filter(|w| *w == b"\x1b[6n").count();
        while reported < asked {
            reported += 1;
            let (y, x) = screen.screen().cursor_position();
            pty.write_all(format!("\x1b[{};{}R\x1b[?62;4c", y + 1, x + 1).as_bytes())
                .unwrap();
        }
        if !typed && String::from_utf8_lossy(&out).contains("AGENT-UP") {
            typed = true;
            pty.resize(pty_process::Size::new(28, 90)).unwrap();
            screen.screen_mut().set_size(28, 90);
            std::thread::sleep(Duration::from_millis(200));
            pty.write_all(b"hello\r").unwrap();
        }
        if killed && String::from_utf8_lossy(&out).contains("got hello") {
            child.kill().unwrap();
            break;
        }
        if n == 0 {
            break;
        }
    }
    let status = child.wait().unwrap();
    (out, status)
}

/// A scratch folder of this test's own.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-record-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_recorded_session_is_its_owners_alone_and_whole() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("whole");
    let log = dir.join("session.log");
    record(&dir, &log);
    let mode = std::fs::metadata(&log).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let bytes = std::fs::read(&log).unwrap();
    let recs: Vec<(u64, Rec<'_>)> = read(&bytes).collect();
    assert!(matches!(recs[0].1, Rec::Facts(json) if Facts::from_json(json).is_some()));
    assert_eq!(
        recs[1].1,
        Rec::Resize {
            rows: 30,
            cols: 100
        }
    );
    assert_eq!(recs.last().unwrap().1, Rec::Exit(7));
    assert!(recs.is_sorted_by_key(|r| r.0));
    let joined = |what: fn(&Rec<'_>) -> Option<Vec<u8>>| {
        let all = recs.iter().filter_map(|(_, r)| what(r)).flatten();
        String::from_utf8_lossy(&all.collect::<Vec<u8>>()).into_owned()
    };
    let out = joined(|r| match r {
        Rec::Out(b) => Some(b.to_vec()),
        _ => None,
    });
    let typed = joined(|r| match r {
        Rec::In(b) => Some(b.to_vec()),
        _ => None,
    });
    assert!(
        out.contains("AGENT-UP") && out.contains("got hello"),
        "{out:?}"
    );
    assert!(typed.contains("hello\r"), "{typed:?}");
    let resized = Rec::Resize { rows: 28, cols: 90 };
    assert!(recs.iter().any(|(_, r)| *r == resized), "{recs:?}");
    // And it plays.
    let ran = Command::new(env!("CARGO_BIN_EXE_tiles"))
        .arg("replay")
        .arg(&log)
        .output()
        .unwrap();
    assert!(ran.status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_recording_never_replaces_or_follows_what_is_there() {
    let dir = scratch("there");
    let (file, target) = (dir.join("kept.log"), dir.join("target"));
    std::fs::write(&file, "mine").unwrap();
    record(&dir, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
    // A link to a file that is not there yet would be made through it.
    let link = dir.join("link.log");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    record(&dir, &link);
    assert!(!target.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_session_that_is_killed_leaves_what_was_shown_and_typed() {
    let dir = scratch("killed");
    let log = dir.join("session.log");
    let (_, status) = session(&dir, &log, true, true);
    assert!(status.code().is_none(), "{status:?}");
    let bytes = std::fs::read(&log).unwrap();
    let recs: Vec<Rec<'_>> = read(&bytes).map(|(_, r)| r).collect();
    assert!(matches!(recs[0], Rec::Facts(json) if Facts::from_json(json).is_some()));
    let mut said = Vec::new();
    for r in &recs {
        if let Rec::Out(b) | Rec::In(b) = r {
            said.extend_from_slice(b);
        }
    }
    let said = String::from_utf8_lossy(&said).into_owned();
    assert!(
        said.contains("hello\r") && said.contains("got hello"),
        "{said:?}"
    );
    assert!(!recs.iter().any(|r| matches!(r, Rec::Exit(_))), "{recs:?}");
    let ran = Command::new(env!("CARGO_BIN_EXE_tiles"))
        .arg("replay")
        .arg(&log)
        .output()
        .unwrap();
    assert!(ran.status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_recording_that_cannot_be_made_changes_nothing_of_the_session() {
    let dir = scratch("nowhere");
    let log = dir.join("no such folder/session.log");
    let (out, status) = session(&dir, &log, true, false);
    assert_eq!(status.code(), Some(7));
    let out = String::from_utf8_lossy(&out).into_owned();
    assert!(out.contains("got hello"), "{out:?}");
    assert!(!out.contains("session.log"), "{out:?}");
    assert!(!dir.join("no such folder").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn without_the_invisible_screen_nothing_is_recorded() {
    let dir = scratch("off");
    let log = dir.join("session.log");
    let (_, status) = session(&dir, &log, false, false);
    assert_eq!(status.code(), Some(7));
    assert!(!log.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_is_no_log_is_refused_in_words() {
    let ran = Command::new(env!("CARGO_BIN_EXE_tiles"))
        .args(["replay", env!("CARGO_MANIFEST_PATH")])
        .output()
        .unwrap();
    assert!(!ran.status.success());
    let said = String::from_utf8(ran.stderr).unwrap();
    assert_eq!(said, "tiles: not a Tiles replay log\n");
}
