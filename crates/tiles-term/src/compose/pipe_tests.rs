//! The pipe's own rules: when a frame is due, what is written outside one,
//! and how the terminal comes back.

use std::time::Duration;

use super::{Deck, FLOOR, Pipe, SYNC_WAIT, say};
use crate::compose::facts::Facts;
use crate::compose::frame::Card;
use crate::compose::sink::precut::Precut;
use crate::compose::types::{Art, Band, CardId, Cell, Colour, Frame};

struct None_;

impl Art for None_ {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

impl Deck for None_ {
    fn card(&mut self, _: &str) -> Option<Card> {
        None
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        Vec::new()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn pipe() -> Pipe {
    Pipe::new((6, 20), Facts::default(), Box::new(Precut::new(0)), None)
}

#[test]
fn a_frame_is_due_at_once_then_no_closer_than_the_floor_and_not_when_idle() {
    let mut p = pipe();
    p.feed(b"a", ms(5));
    assert!(p.due().is_some_and(|d| d <= ms(5)));
    p.frame(&mut None_, ms(5));
    assert_eq!(p.due(), None, "idle");
    p.feed(b"b", ms(6));
    assert_eq!(p.due(), Some(ms(5) + FLOOR));
}

/// Codex answers a key with two updates about 2 ms apart: the first only
/// puts its cursor where it already is, the second types the key. The first
/// one's frame writes nothing, so it holds the key's frame back by no floor:
/// the floor spaces what reaches the terminal, and that frame sent nothing.
#[test]
fn a_frame_that_writes_nothing_holds_the_next_back_by_no_floor() {
    let mut p = pipe();
    p.feed(b"a", ms(0));
    let wrote = p.frame(&mut None_, ms(0));
    assert_ne!(wrote.len(), 0, "the frame wrote");
    p.feed(b"\x1b[?2026h\x1b[1;2H\x1b[?2026l", ms(20));
    let wrote = p.frame(&mut None_, ms(20));
    assert!(wrote.is_empty(), "nothing changed");
    p.feed(b"\x1b[?2026hb\x1b[?2026l", ms(22));
    let due = p.due().unwrap();
    assert!(
        due <= ms(22),
        "a floor after a frame that wrote nothing: {due:?}"
    );
    let wrote = p.frame(&mut None_, ms(22));
    assert_ne!(wrote.len(), 0, "the frame wrote");
    // A frame that wrote holds the next back by the floor, as before.
    p.feed(b"c", ms(23));
    assert_eq!(p.due(), Some(ms(22) + FLOOR));
}

#[test]
fn an_update_left_open_is_composed_after_a_second() {
    let mut p = pipe();
    p.feed(b"a", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h", ms(10));
    p.feed(b"half", ms(11));
    // A second, not the constant: the judges borrow `SYNC_WAIT`, so they
    // would follow it anywhere.
    assert_eq!(p.due(), Some(ms(1_010)));
    assert_eq!(p.due(), Some(ms(10) + SYNC_WAIT));
    p.feed(b"\x1b[?2026l", ms(12));
    assert_eq!(p.due(), Some(ms(12).min(FLOOR)));
}

/// `OpenCode`'s screen of 10 rows: `talk` in its conversation, and its
/// box at the foot with the cursor in it and `foot` under it.
fn opencode_foot(talk: &str, foot: &str) -> Vec<u8> {
    let rows = [
        "  line 1",
        talk,
        "",
        "",
        "  ┃",
        "  ┃ + box",
        "  ┃",
        "  ╹▀▀▀▀▀▀▀",
        foot,
        "",
    ];
    let mut out = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        out.extend(format!("\x1b[{};1H\x1b[2K{row}", y + 1).into_bytes());
    }
    out.extend(b"\x1b[6;7H\x1b[?25h");
    out
}

/// The agent's footer shows "esc again to interrupt" when it is drawn under
/// its box, not when the conversation over the box quotes it.
#[test]
fn footer_shows_text_under_the_box_only() {
    const AGAIN: &str = "  esc again to interrupt";
    for (talk, foot, shows) in [
        ("", AGAIN, true),
        (AGAIN, "  esc interrupt", false),
        ("", "  esc interrupt", false),
    ] {
        let mut p = Pipe::new((10, 60), Facts::default(), Box::new(Precut::new(0)), None);
        p.feed(&opencode_foot(talk, foot), ms(0));
        p.frame(&mut None_, ms(0));
        assert_eq!(
            p.footer_shows("esc again to interrupt"),
            shows,
            "{talk:?} {foot:?}"
        );
    }
}

/// What the agent drew since the last frame is read: its footer shows the
/// hint drawn after that frame, before the next is made.
#[test]
fn footer_shows_text_drawn_since_the_last_frame() {
    let mut p = Pipe::new((10, 60), Facts::default(), Box::new(Precut::new(0)), None);
    p.feed(&opencode_foot("", "  esc interrupt"), ms(0));
    p.frame(&mut None_, ms(0));
    assert!(!p.footer_shows("esc again to interrupt"), "before");
    p.feed(&opencode_foot("", "  esc again to interrupt"), ms(10));
    assert!(p.footer_shows("esc again to interrupt"), "drawn since");
}

/// The frame's text, a line a row.
fn text_of(f: &Frame) -> Vec<String> {
    (0..f.rows)
        .map(|y| f.row(y).iter().map(|c| c.text.as_str()).collect::<String>())
        .map(|r| r.trim_end().to_string())
        .collect()
}

#[test]
fn a_resize_inside_an_open_update_waits_for_its_end() {
    let mut p = pipe();
    p.feed(b"\x1b[Hold", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h\x1b[2J\x1b[Hne", ms(100));
    p.again();
    assert!(!p.resize(4, 20, ms(102)));
    // Nothing is due until the update ends, and a frame asked for anyway
    // draws nothing.
    assert_eq!(p.due(), Some(ms(100) + SYNC_WAIT));
    assert_eq!(p.frame(&mut None_, ms(103)), b"");
    assert_eq!(text_of(p.shown().unwrap())[0], "old");
    p.feed(b"w\x1b[?2026l", ms(104));
    assert!(p.due().is_some_and(|d| d <= ms(104)));
    assert_ne!(p.frame(&mut None_, ms(104)), b"");
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "new"));
}

#[test]
fn a_screen_written_past_its_last_column_is_not_drawn_until_every_row_is_written_again() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(6, 10, ms(100));
    p.frame(&mut None_, ms(100));
    p.feed(b"\x1b[1;15Hwide", ms(110));
    assert_eq!(p.frame(&mut None_, ms(120)), b"");
    assert_eq!(text_of(p.shown().unwrap())[0], "old");
    assert_eq!(p.due(), Some(ms(110) + SYNC_WAIT));
    p.feed(
        b"\x1b[1;1Hnew\x1b[K\x1b[2;1H\x1b[K\x1b[3;1H\x1b[K\
          \x1b[4;1H\x1b[K\x1b[5;1H\x1b[K\x1b[6;1H\x1b[K",
        ms(130),
    );
    assert!(p.due().is_some_and(|d| d <= ms(130)));
    assert_ne!(p.frame(&mut None_, ms(130)), b"");
    assert_eq!(text_of(p.shown().unwrap())[0], "new");
}

#[test]
fn a_screen_written_past_its_last_column_is_drawn_after_a_second() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(6, 10, ms(100));
    p.frame(&mut None_, ms(100));
    p.feed(b"\x1b[1;15Hwide", ms(110));
    assert_eq!(p.due(), Some(ms(110) + SYNC_WAIT));
    assert_ne!(p.frame(&mut None_, ms(110) + SYNC_WAIT), b"");
}

/// An agent that places its cursor past the last column again and again, as
/// one that keeps a stale width or asks the terminal's size by `CSI 999;999H`,
/// is held a second from the first time, not from each: then its screen is
/// drawn as it writes, and held again only after the next resize.
#[test]
fn a_screen_written_past_its_last_column_again_and_again_is_drawn_a_second_after_the_first() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(6, 10, ms(100));
    p.frame(&mut None_, ms(100));
    let since = ms(110);
    let mut drawn = Vec::new();
    for tick in 0..300u64 {
        let now = since + ms(10 * tick);
        if tick % 20 == 0 {
            let line = format!("\x1b[1;15H*\x1b[2;1Hline-{}\x1b[K", tick / 20);
            p.feed(line.as_bytes(), now);
        }
        if p.due().is_some_and(|due| due <= now) && !p.frame(&mut None_, now).is_empty() {
            drawn.push(now);
        }
    }
    assert_eq!(
        drawn.first(),
        Some(&(since + SYNC_WAIT)),
        "the first frame comes a second after the first write past the last column: {drawn:?}"
    );
    assert_eq!(text_of(p.shown().unwrap())[1], "line-14");
    assert_eq!(
        drawn.len(),
        10,
        "after the second, each write is drawn: {drawn:?}"
    );
    // The next resize holds the screen again.
    p.resize(6, 12, ms(3200));
    p.frame(&mut None_, ms(3200));
    p.feed(b"\x1b[1;15H*\x1b[2;1Hnew\x1b[K", ms(3210));
    assert_eq!(p.frame(&mut None_, ms(3220)), b"");
    assert_eq!(p.due(), Some(ms(3210) + SYNC_WAIT));
    assert_ne!(p.frame(&mut None_, ms(3210) + SYNC_WAIT), b"");
    assert_eq!(text_of(p.shown().unwrap())[1], "new");
}

/// An agent that writes every row and then places its cursor past the last
/// column, again and again (a size probe `CSI 999;999H` at the end of each
/// redraw, or a stale width's input cursor), is held a second from the
/// first time after a resize, not from each.
#[test]
fn every_row_then_past_the_last_column_again_and_again_is_drawn_a_second_after_the_first() {
    use std::fmt::Write as _;

    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(6, 10, ms(100));
    p.frame(&mut None_, ms(100));
    let since = ms(110);
    let mut drawn = Vec::new();
    for tick in 0..300u64 {
        let now = since + ms(10 * tick);
        if tick % 20 == 0 {
            let mut line = String::new();
            for row in 1..=6 {
                let _ = write!(line, "\x1b[{row};1Hr{row}-{}\x1b[K", tick / 20);
            }
            line.push_str("\x1b[999;999H");
            p.feed(line.as_bytes(), now);
        }
        if p.due().is_some_and(|due| due <= now) && !p.frame(&mut None_, now).is_empty() {
            drawn.push(now);
        }
    }
    assert_eq!(drawn.first(), Some(&(since + SYNC_WAIT)), "{drawn:?}");
    assert_eq!(drawn.len(), 10, "{drawn:?}");
}

/// Before any resize no older width exists, so a cursor placed past the last
/// column, as by a harness that asks the terminal's size by `CSI 999;999H` as
/// it starts, holds no frame: the session's first second is drawn as it
/// comes. The first resize makes the rule hold again.
#[test]
fn a_size_probe_before_any_resize_holds_no_frame() {
    let mut p = pipe();
    p.feed(b"hello\x1b[999;999H\x1b[6n", ms(0));
    assert!(p.due().is_some_and(|d| d <= ms(0)), "{:?}", p.due());
    assert_ne!(p.frame(&mut None_, ms(0)), b"");
    assert_eq!(text_of(p.shown().unwrap())[0], "hello");
    for tick in 1..10u64 {
        let now = ms(50 * tick);
        let line = format!("\x1b[2;1Hline-{tick}\x1b[K\x1b[999;999H");
        p.feed(line.as_bytes(), now);
        assert!(p.due().is_some_and(|d| d <= now), "{tick}: {:?}", p.due());
        assert_ne!(p.frame(&mut None_, now), b"", "{tick}");
        assert_eq!(text_of(p.shown().unwrap())[1], format!("line-{tick}"));
    }
    p.resize(6, 10, ms(600));
    p.frame(&mut None_, ms(600));
    p.feed(b"\x1b[1;15Hwide", ms(610));
    assert_eq!(p.frame(&mut None_, ms(620)), b"", "held after the resize");
    assert_eq!(p.due(), Some(ms(610) + SYNC_WAIT));
}

#[test]
fn a_resize_ends_a_screen_written_past_its_last_column() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(6, 10, ms(100));
    p.frame(&mut None_, ms(100));
    p.feed(b"\x1b[1;15Hwide", ms(110));
    assert_eq!(p.frame(&mut None_, ms(140)), b"");
    p.resize(6, 20, ms(150));
    assert_ne!(p.frame(&mut None_, ms(150)), b"");
}

#[test]
fn a_resize_inside_an_update_left_open_is_drawn_after_a_second() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h\x1b[2J\x1b[Hhalf", ms(100));
    p.resize(4, 20, ms(102));
    assert_eq!(p.due(), Some(ms(100) + SYNC_WAIT));
    assert_ne!(p.frame(&mut None_, ms(100) + SYNC_WAIT), b"");
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "half"));
}

#[test]
fn a_resize_outside_an_update_is_drawn_at_once() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(4, 20, ms(100));
    assert!(p.due().is_some_and(|d| d <= ms(100)));
    p.frame(&mut None_, ms(100));
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "old"));
}

#[test]
fn leaving_gives_the_screen_back_once_and_prints_no_marker() {
    let mut p = pipe();
    p.feed(
        b"before\r\n[tile:5fab86 01/02] A\r\n[tile:5fab86 02/02]\r\n",
        ms(0),
    );
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.leave()).unwrap();
    assert_eq!(out.matches("\x1b[?1049l").count(), 1);
    assert!(out.contains("before"), "{out:?}");
    assert!(!out.contains("[tile:"), "{out:?}");
    assert_eq!(p.leave(), b"");
}

#[test]
fn the_print_at_the_end_stops_at_the_agents_cursor() {
    // (what the agent leaves on its main screen, the lines printed)
    for (drawn, lines) in [
        // OpenCode's end: a blank line before the prompt.
        ("title\r\n  name\r\n\r\n", "title|  name|"),
        ("title\r\n", "title"),
        // No line end: the prompt starts a line of its own.
        ("title\r\n^C", "title|^C"),
        // A card's rows at the end are no lines.
        (
            "text\r\n[tile:5fab86 01/02]\r\n[tile:5fab86 02/02]\r\n",
            "text",
        ),
        ("\r\n\r\n", ""),
        ("", ""),
        ("\x1b[?1049h\x1b[2Jfull", ""),
    ] {
        let mut p = pipe();
        p.feed(drawn.as_bytes(), ms(0));
        p.frame(&mut None_, ms(0));
        let out = String::from_utf8(p.leave()).unwrap();
        let tail = out.rsplit("\x1b[?1049l").next().unwrap();
        let tail = tail
            .replace("\x1b[?7l", "")
            .replace("\x1b[?7h", "")
            .replace("\x1b[?2026l", "")
            .replace("\x1b[m", "");
        let want = if lines.is_empty() {
            String::new()
        } else {
            lines.replace('|', "\r\n") + "\r\n"
        };
        assert_eq!(tail.replace("\x1b[3G", "  "), want, "{drawn:?}");
    }
}

#[test]
fn the_scroll_line_takes_the_last_row_and_cuts_a_card_there() {
    let band = |row, rows| Band {
        card: 1,
        row,
        col: 0,
        rows,
        cols: 4,
        first: 0,
        card_rows: rows,
        card_cols: 4,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    };
    let mut f = Frame {
        rows: 3,
        cols: 20,
        cells: vec![Cell::default(); 60],
        bands: vec![band(1, 2), band(2, 1)],
        ..Frame::default()
    };
    say(&mut f, "12 lines up");
    assert_eq!(f.bands.len(), 1);
    assert_eq!(f.bands[0].rows, 1);
    assert_eq!(f.row(2)[0].text.as_str(), "1");
    assert!(f.row(2)[2].text.is_blank());
}

#[test]
fn a_hand_over_frees_the_pictures_keeps_the_agents_modes_and_never_leaves_again() {
    let mut p = pipe();
    p.feed(b"\x1b[?1049h\x1b[?2004hfull", ms(0));
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.hand_over()).unwrap();
    assert!(out.ends_with("\x1b[H\x1b[2J"), "an empty screen: {out:?}");
    assert!(
        out.contains("\x1b[?25h") && out.contains("\x1b[?7h"),
        "{out:?}"
    );
    assert!(!out.contains("\x1b[?2004l"), "the agent's paste stays");
    assert!(!out.contains("\x1b[?1049l"), "and its screen");
    assert_eq!(p.leave(), b"", "the session passes through now");
    let mut p = pipe();
    p.feed(b"on its main screen", ms(0));
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.hand_over()).unwrap();
    assert!(out.ends_with("\x1b[?1049l"), "the terminal's own: {out:?}");
}

#[test]
fn a_kept_failure_count_hands_over_on_the_fourth_not_the_third() {
    let mut p = pipe();
    p.panics = super::MAX_REBUILDS;
    assert!(!p.failed());
    p.panics += 1;
    assert!(p.failed());
}

#[test]
fn a_warning_sign_is_as_wide_as_the_terminal_named_at_the_start_draws_it() {
    let at = |version: &str| {
        let facts = Facts {
            version: Some(version.to_string()),
            ..Facts::default()
        };
        let mut p = Pipe::new((6, 20), facts, Box::new(Precut::new(0)), None);
        p.feed("\u{26a0}\u{fe0f}x".as_bytes(), ms(0));
        p.frame(&mut None_, ms(0));
        let frame = p.shown().unwrap();
        frame.row(0).iter().position(|c| c.text.as_str() == "x")
    };
    assert_eq!(at("kitty(0.32.2)"), Some(2));
    assert_eq!(at("no name Tiles knows"), Some(1), "as vt100 counts");
}

/// One card, new at the first frame, of one block of two rows.
struct One(bool);

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![7; 20_000])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((10, 2))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "5fab86").then_some(Card {
            id: 0x005f_ab87,
            cols: 10,
            rows: 2,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.0)
            .then_some(0x005f_ab87)
            .into_iter()
            .collect()
    }
}

#[test]
fn a_frame_never_waits_for_a_picture_it_does_not_show() {
    let sink = crate::compose::sink::placeholder::Placeholder::new(true, 8);
    let mut p = Pipe::new((6, 40), Facts::default(), Box::new(sink), None);
    let mut deck = One(true);
    p.feed(b"typed", ms(0));
    let out = p.frame(&mut deck, ms(0));
    assert!(out.len() < 200, "{} bytes", out.len());
    assert!(p.sending());
    let first = p.upload().unwrap();
    assert!(first.starts_with(b"\x1b_Ga=T") && first.len() < 30_000);
    // A frame between two pictures is the frame alone.
    p.feed(b" on", ms(20));
    let out = p.frame(&mut deck, ms(20));
    assert!(out.len() < 60 && !out.contains(&b'_'), "{out:?}");
    // The card shown before all of it went ahead: the rest goes first, and
    // outside the update.
    p.feed(
        b"\r\n[tile:5fab86 01/02]\r\n[tile:5fab86 02/02]\r\n",
        ms(40),
    );
    let mut out = Vec::new();
    for n in 0..60 {
        out.extend(p.frame(&mut deck, ms(40 + n * 10)));
    }
    let text = String::from_utf8(out).unwrap();
    assert_eq!(
        text.matches("a=f,").count(),
        7,
        "every frame of the entrance"
    );
    for update in text.split("\x1b[?2026h").skip(1) {
        let inside = update.split("\x1b[?2026l").next().unwrap();
        assert!(!inside.contains("a=T") && !inside.contains("a=f"));
    }
    assert!(!p.sending());
    // Nothing is sent after the pictures were taken away.
    let mut p = Pipe::new(
        (6, 40),
        Facts::default(),
        Box::new(crate::compose::sink::placeholder::Placeholder::new(true, 8)),
        None,
    );
    p.frame(&mut One(true), ms(0));
    p.leave();
    assert!(!p.sending() && p.upload().is_none());
}

#[test]
fn no_picture_goes_while_a_frame_stands_ready() {
    let sink = crate::compose::sink::placeholder::Placeholder::new(true, 8);
    let mut p = Pipe::new((6, 40), Facts::default(), Box::new(sink), None);
    let mut deck = One(true);
    p.feed(b"typed", ms(0));
    p.frame(&mut deck, ms(0));
    assert!(p.sending());
    // Half an update, then the rest of it inside the floor.
    p.feed(b"\x1b[?2026hmore", ms(3));
    assert!(!p.sending() && p.upload().is_none());
    p.feed(b" text\x1b[?2026l", ms(5));
    assert!(!p.sending() && p.upload().is_none());
    p.frame(&mut deck, ms(8));
    assert!(p.sending() && p.upload().is_some());
}

/// Claude Code's own frame on its main screen, as it draws it inline, the
/// cursor left in its input box: a line of its reply, the box and the status
/// line under it, then a blank row, all in one synchronized update.
const CLAUDE_FRAME: &str = "\x1b[?2026h\x1b[H\x1b[2J\u{25cf} The W3 dip was a one-week blip.\r\r\n\r\r\n\
    \u{2500}\u{2500}\u{2500}\u{2500}\r\r\n\u{276f}\u{a0}\r\r\n\u{2500}\u{2500}\u{2500}\u{2500}\r\r\n  \
    auto mode on (shift+tab to cycle)\r\r\n\x1b[2C\x1b[3A\x1b[?25h\x1b[?2026l";

/// What Claude Code writes on Ctrl-Z after its last frame, as a live run
/// recorded it: the cursor under its status line, its modes undone, and its
/// notice.
const CLAUDE_STOP: &str = "\x1b[2D\x1b[3B\x1b[?25h\x1b[?1006l\x1b[?1003l\x1b[?1002l\
    \x1b[?1000l\x1b[?1004l\x1b[>4m\x1b[<u\x1b[?2031l\x1b[?2004l\r\n\
    Claude Code is suspended. Run `fg` to bring it back.\r\nTo undo typing, press ctrl+_.\r\n";

/// The lines printed after the terminal is given back, as a terminal shows
/// them from where its cursor stood, down to where it leaves it.
fn printed_at_stop(out: &[u8]) -> Vec<String> {
    let back = super::mirror::give_back();
    let at = out
        .windows(back.len())
        .position(|w| w == back)
        .expect("the terminal given back");
    let mut terminal = vt100::Parser::new(60, 200, 0);
    terminal.process(&out[at + back.len()..]);
    let screen = terminal.screen();
    let (end, _) = screen.cursor_position();
    screen.rows(0, 200).take(usize::from(end)).collect()
}

/// What [`Pipe::suspend`] wrote before ADR-200, for the pipe `make` gives:
/// the modes undone, the pictures freed and the screen given back, nothing
/// after; and what it writes now, for another pipe `make` gives.
fn stops(make: impl Fn() -> Pipe) -> (Vec<u8>, Vec<u8>) {
    let mut p = make();
    let mut before = p.let_go();
    before.extend_from_slice(super::mirror::give_back());
    (before, make().suspend())
}

#[test]
fn ctrl_z_prints_claude_codes_notice_and_nothing_of_its_frame() {
    // The blank row it leaves under its status line, then its notice.
    // A screen the notice fits under, and one it scrolls at the bottom of.
    for rows in [24, 7] {
        let mut p = Pipe::new((rows, 60), Facts::default(), Box::new(Precut::new(0)), None);
        p.feed(CLAUDE_FRAME.as_bytes(), ms(0));
        p.frame(&mut None_, ms(0));
        p.feed(CLAUDE_STOP.as_bytes(), ms(100));
        // The last words are drawn before the stop is acted on.
        p.frame(&mut None_, ms(150));
        let out = p.suspend();
        assert_eq!(
            printed_at_stop(&out),
            [
                "",
                "Claude Code is suspended. Run `fg` to bring it back.",
                "To undo typing, press ctrl+_.",
            ],
            "{rows} rows: {:?}",
            String::from_utf8_lossy(&out)
        );
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.matches("\x1b[?1049l").count(), 1);
        assert!(
            out.ends_with("ctrl+_.\r\n\x1b[?7h"),
            "the shell's line next: {out:?}"
        );
    }
}

#[test]
fn ctrl_z_prints_what_was_written_below_the_last_frame_only_once() {
    let mut p = Pipe::new((24, 60), Facts::default(), Box::new(Precut::new(0)), None);
    p.feed(CLAUDE_FRAME.as_bytes(), ms(0));
    p.feed(CLAUDE_STOP.as_bytes(), ms(100));
    assert_eq!(printed_at_stop(&p.suspend()).len(), 3);
    // `fg`, and stopped again before a frame: only the new words, then none.
    let _ = p.resume();
    p.feed(b"\x1b[?25hgone again\r\n", ms(300));
    assert_eq!(printed_at_stop(&p.suspend()), ["gone again"]);
    let _ = p.resume();
    assert_eq!(printed_at_stop(&p.suspend()), Vec::<String>::new());
}

/// A pipe fed `bytes` in turn, a frame drawn after each.
fn fed(rows: u16, bytes: &[&str]) -> Pipe {
    let mut p = Pipe::new((rows, 60), Facts::default(), Box::new(Precut::new(0)), None);
    for (n, b) in (0..).zip(bytes) {
        p.feed(b.as_bytes(), ms(n * 50));
        p.frame(&mut None_, ms(n * 50));
    }
    p
}

#[test]
fn a_stop_with_nothing_written_after_the_last_frame_prints_nothing() {
    // (what the agent writes after its frame, before it stops)
    for after in [
        // Its cursor moved and its modes undone, no text.
        "\x1b[2D\x1b[3B\x1b[?25h\x1b[?1006l\x1b[?2004l\r\n",
        "",
        // Blank lines only.
        "\x1b[3B\r\n\r\n\r\n",
        // Its frame's own rows written over, none below them.
        "\x1b[H\u{25cf} redrawn",
    ] {
        let (before, now) = stops(|| fed(24, &[CLAUDE_FRAME, after]));
        assert_eq!(now, before, "{after:?}");
    }
    // An agent that never drew a synchronized frame: none is its last.
    let (before, now) = stops(|| fed(24, &["plain text\r\n", CLAUDE_STOP]));
    assert_eq!(now, before);
    // A resize since the last frame: its rows may have moved.
    let (before, now) = stops(|| {
        let mut p = fed(24, &[CLAUDE_FRAME]);
        p.resize(20, 60, ms(50));
        p.feed(CLAUDE_STOP.as_bytes(), ms(100));
        p
    });
    assert_eq!(now, before);
}

#[test]
fn an_agent_on_its_alternate_screen_prints_only_what_it_writes_on_its_main_one_after() {
    const FULL: &str = "\x1b[?2026h\x1b[H\x1b[2Jthe whole screen\x1b[?2026l";
    // Written on the main screen before the alternate one is taken, and
    // between two of its frames there: before the last frame, not after it.
    let drawn = [
        "$ before\r\n\x1b[?1049h",
        FULL,
        "\x1b[?1049lbetween\r\n\x1b[?1049h",
        FULL,
    ];
    let (before, now) = stops(|| {
        let mut p = fed(24, &drawn);
        p.feed(b"\x1b[?1049l\x1b[?2004l", ms(500));
        p
    });
    assert_eq!(now, before, "a full-screen agent's stop");
    let mut p = fed(24, &drawn);
    p.feed(b"\x1b[?1049lsuspended, fg to go on\r\n", ms(500));
    assert_eq!(printed_at_stop(&p.suspend()), ["suspended, fg to go on"]);
}

/// Claude Code 2.1.358 on its alternate screen, as live runs recorded it:
/// one frame there, then at Ctrl-Z its screen left, its modes undone and a
/// line of notice under a blank row.
const FULL_FRAME: &str = "\x1b[?1049h\x1b[2J\x1b[H\x1b[?2026h\x1b[H\u{276f} \x1b[42;1H\x1b[?2026l";
const FULL_STOP: &str = "\x1b[?25h\x1b[?1006l\x1b[?1003l\x1b[<u\x1b[?1049l\x1b[>4m\x1b[?2004l\r\n\
    Claude Code is suspended. Run `fg` to bring it back \u{b7} ctrl+_ to undo typing\r\n";
/// And at `/quit`, after `fg`: its screen taken again and left, then the
/// line to resume it by.
const FULL_QUIT: &str = "\x1b[?1049h\x1b[2J\x1b[H\x1b[?2026h\x1b[H\u{276f} /quit\x1b[?2026l\
    \x1b[<u\x1b[?1049l\x1b[?2004l\x1b[?25h\r\nResume this session with:\r\nclaude --resume 0123\r\n";

#[test]
fn claude_codes_notice_from_its_alternate_screen_is_printed_at_the_stop_and_not_at_the_exit() {
    let mut p = Pipe::new((42, 80), Facts::default(), Box::new(Precut::new(0)), None);
    p.feed(b"\x1b[?2004h", ms(0));
    p.feed(FULL_FRAME.as_bytes(), ms(10));
    p.frame(&mut None_, ms(10));
    p.feed(FULL_STOP.as_bytes(), ms(100));
    p.frame(&mut None_, ms(150));
    // A blank, the notice; the shell's own blank
    // and `[1]+ Stopped` come next.
    let notice = "Claude Code is suspended. Run `fg` to bring it back \u{b7} ctrl+_ to undo typing";
    assert_eq!(printed_at_stop(&p.suspend()), ["", notice]);
    let _ = p.resume();
    p.feed(FULL_QUIT.as_bytes(), ms(2000));
    p.frame(&mut None_, ms(2000));
    // Under the shell's `go`: the blank and the line to resume by, no
    // second notice.
    assert_eq!(
        printed_at_stop(&p.leave()),
        ["", "Resume this session with:", "claude --resume 0123"]
    );
}

#[test]
fn the_exit_after_a_stop_prints_the_conversation_but_not_the_notice_again() {
    let mut p = Pipe::new((24, 60), Facts::default(), Box::new(Precut::new(0)), None);
    p.feed(CLAUDE_FRAME.as_bytes(), ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(CLAUDE_STOP.as_bytes(), ms(100));
    let _ = p.suspend();
    let _ = p.resume();
    // `fg`, then the first row the stop printed written over: it shows, and
    // the row left as it was does not.
    let mut q = Pipe::new((24, 60), Facts::default(), Box::new(Precut::new(0)), None);
    q.feed(CLAUDE_FRAME.as_bytes(), ms(0));
    q.feed(CLAUDE_STOP.as_bytes(), ms(100));
    let _ = q.suspend();
    let _ = q.resume();
    q.feed(b"\x1b[8;1H\x1b[2Ksaid again\r\n", ms(300));
    let left = printed_at_stop(&p.leave());
    assert!(left.iter().any(|l| l.contains("one-week blip")), "{left:?}");
    assert!(!left.iter().any(|l| l.contains("suspended")), "{left:?}");
    let left = printed_at_stop(&q.leave());
    assert!(left.iter().any(|l| l.contains("said again")), "{left:?}");
    assert!(
        !left.iter().any(|l| l.contains("To undo typing")),
        "{left:?}"
    );
}

#[test]
fn the_exit_after_a_stop_keeps_a_blank_row_drawn_again_where_the_stop_printed_one() {
    let mut p = Pipe::new((24, 60), Facts::default(), Box::new(Precut::new(0)), None);
    p.feed(CLAUDE_FRAME.as_bytes(), ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(CLAUDE_STOP.as_bytes(), ms(100));
    p.frame(&mut None_, ms(150));
    let _ = p.suspend();
    let _ = p.resume();
    // `fg`: the frame drawn again from the top, its blank row under the
    // status line where the stop printed its own; then `/quit` under it.
    p.feed(CLAUDE_FRAME.as_bytes(), ms(300));
    p.frame(&mut None_, ms(300));
    p.feed(
        b"\x1b[2D\x1b[3B\x1b[?25h\x1b[?2004l\r\nResume this session with:\r\nclaude --resume 0123\r\n",
        ms(400),
    );
    p.frame(&mut None_, ms(400));
    assert_eq!(
        printed_at_stop(&p.leave()),
        [
            "\u{25cf} The W3 dip was a one-week blip.",
            "",
            "\u{2500}\u{2500}\u{2500}\u{2500}",
            "\u{276f}\u{a0}",
            "\u{2500}\u{2500}\u{2500}\u{2500}",
            "  auto mode on (shift+tab to cycle)",
            "",
            "Resume this session with:",
            "claude --resume 0123",
        ]
    );
}

/// Recorded session `name` under `fixtures/compose/` through a pipe, a frame
/// drawn whenever one is due, then `stop`.
fn replayed(name: &str, stop: &str) -> Pipe {
    use crate::compose::log;
    use crate::compose::types::Rec;
    let path = format!(
        "{}/../../fixtures/compose/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = log::from_text(&std::fs::read(path).unwrap()).unwrap();
    let mut p: Option<Pipe> = None;
    let mut facts = Facts::default();
    let mut last = Duration::ZERO;
    for (micros, rec) in log::read(&bytes) {
        last = Duration::from_micros(micros);
        match (rec, &mut p) {
            (Rec::Facts(json), _) => facts = Facts::from_json(json).unwrap(),
            (Rec::Resize { rows, cols }, None) => {
                let sink = Box::new(Precut::new(0));
                p = Some(Pipe::new((rows, cols), facts.clone(), sink, None));
            }
            (Rec::Resize { rows, cols }, Some(p)) => {
                p.resize(rows, cols, last);
            }
            (Rec::Out(out), Some(p)) => {
                p.feed(out, last);
                if p.due().is_some_and(|d| d <= last) {
                    p.frame(&mut None_, last);
                }
            }
            _ => {}
        }
    }
    let mut p = p.unwrap();
    p.frame(&mut None_, last);
    p.feed(stop.as_bytes(), last + ms(100));
    p.frame(&mut None_, last + ms(150));
    p
}

#[test]
fn a_full_screen_agents_stop_is_given_back_as_before() {
    for name in ["opencode", "opencode-bare", "codex", "pi", "claude"] {
        // Stopped on its own screen, or after leaving it.
        for stop in ["\x1b[?2004l\x1b[?1006l", "\x1b[?2004l\x1b[?1049l\x1b[?25h"] {
            let (before, now) = stops(|| replayed(name, stop));
            assert_eq!(now, before, "{name} {stop:?}");
        }
    }
}

/// A pipe on kitty's placeholder route showing [`One`]'s card settled, its
/// block's two rows at the top of six; and the band it shows.
fn shown_card() -> (Pipe, One, Band, Duration) {
    let sink = crate::compose::sink::placeholder::Placeholder::new(true, 8);
    let mut p = Pipe::new((6, 40), Facts::default(), Box::new(sink), None);
    let mut deck = One(true);
    p.feed(b"[tile:5fab86 01/02]\r\n[tile:5fab86 02/02]\r\n", ms(0));
    let mut now = ms(0);
    for _ in 0..200 {
        p.frame(&mut deck, now);
        while p.upload().is_some() {}
        now += ms(10);
        if let Some(b) = p.shown().and_then(|f| f.bands.first().copied())
            && b.step >= b.steps
            && !p.sending()
        {
            return (p, deck, b, now);
        }
    }
    panic!("the card never settled");
}

fn bubble(serial: u64, band: Band) -> crate::compose::bubble::Bubble {
    crate::compose::bubble::Bubble {
        serial,
        band,
        pieces: vec![crate::compose::bubble::Piece {
            col: 2,
            row: 1,
            x_px: 3,
            y_px: 4,
            cols: 2,
            rows: 1,
            width: 12,
            height: 6,
            zlib: std::sync::Arc::new(vec![1, 2, 3]),
        }],
    }
}

/// The frames written from `now` until one writes something.
fn next_write(p: &mut Pipe, deck: &mut One, now: &mut Duration) -> String {
    for _ in 0..100 {
        let out = p.frame(deck, *now);
        *now += ms(10);
        if !out.is_empty() {
            return String::from_utf8_lossy(&out).into_owned();
        }
    }
    String::new()
}

#[test]
fn a_bubble_is_written_inside_the_frames_update_and_goes_in_the_write_that_moves_its_card() {
    let (mut p, mut deck, band, mut now) = shown_card();
    assert!(p.bubbles());
    p.hover(Some(bubble(1, band)));
    let out = next_write(&mut p, &mut deck, &mut now);
    let inside = out
        .split("\x1b[?2026h")
        .nth(1)
        .and_then(|u| u.split("\x1b[?2026l").next())
        .unwrap_or_default();
    // Row 1 of the card is screen row 2; column 2 is screen column 3.
    assert!(
        inside.contains("\x1b[2;3H\x1b_Ga=T,f=32,o=z") && inside.contains("s=12,v=6,X=3,Y=4"),
        "{out:?}"
    );
    assert!(inside.contains(&format!("i={}", 0x004f_ff00)), "{out:?}");
    assert!(matches!(
        p.hover_told().as_slice(),
        [crate::compose::bubble::Told::Placed { serial: 1, .. }]
    ));
    // The same bubble again writes nothing more.
    p.hover(Some(bubble(1, band)));
    assert_eq!(next_write(&mut p, &mut deck, &mut now), "");
    // The agent's text scrolls the card up a row: the frame that moves it
    // takes the bubble away, inside its own update, and places none.
    p.feed(b"\r\n\r\n\r\n\r\nmore\r\n", now);
    let out = next_write(&mut p, &mut deck, &mut now);
    let inside = out
        .split("\x1b[?2026h")
        .nth(1)
        .and_then(|u| u.split("\x1b[?2026l").next())
        .unwrap_or_default();
    assert!(
        inside.contains(&format!("a=d,d=i,q=2,i={}", 0x004f_ff00)),
        "{out:?}"
    );
    assert!(!out.contains("o=z"), "{out:?}");
    let told = p.hover_told();
    assert!(
        matches!(
            told.as_slice(),
            [
                crate::compose::bubble::Told::Gone {
                    serial: 1,
                    why: "its card moved or changed"
                },
                ..
            ]
        ),
        "{told:?}"
    );
    // A bubble for a band no longer shown never goes up.
    p.hover(Some(bubble(2, band)));
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(!out.contains("o=z"), "{out:?}");
}

#[test]
fn a_bubble_goes_when_asked_away_and_at_the_leave() {
    let (mut p, mut deck, band, mut now) = shown_card();
    p.hover(Some(bubble(1, band)));
    next_write(&mut p, &mut deck, &mut now);
    p.hover(None);
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(
        out.contains(&format!("i={}", 0x004f_ff00)) && out.contains("a=d"),
        "{out:?}"
    );
    p.hover(Some(bubble(3, band)));
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(out.contains(&format!("i={}", 0x004f_ff00)), "{out:?}");
    let out = String::from_utf8_lossy(&p.leave()).into_owned();
    assert!(
        out.contains(&format!("a=d,d=i,q=2,i={}", 0x004f_ff00)),
        "{out:?}"
    );
}

#[test]
fn a_sink_that_places_no_bubble_takes_none() {
    let mut p = pipe();
    let band = Band {
        card: 1,
        row: 0,
        col: 0,
        rows: 2,
        cols: 10,
        first: 0,
        card_rows: 2,
        card_cols: 10,
        step: 1,
        steps: 1,
        surround: Colour::Default,
    };
    // The cut-picture route places it; the text route does not.
    assert!(p.bubbles());
    let mut t = Pipe::new(
        (6, 20),
        Facts::default(),
        Box::new(crate::compose::sink::text::Text::default()),
        None,
    );
    assert!(!t.bubbles());
    t.hover(Some(bubble(1, band)));
    assert_eq!(t.hover_epoch(), 0);
    p.hover(None);
}

/// The Copy and Download pill over `band`, tagged by Download's state:
/// its picture starts 3 and 5 px into cell (6, 0).
fn buttons(band: Band, save: crate::compose::buttons::State) -> crate::compose::buttons::Buttons {
    use crate::compose::buttons::{Button, Buttons, Geometry, Laid, State, Target};
    Buttons {
        band,
        laid: Laid {
            col: 6,
            row: 0,
            x_px: 3,
            y_px: 5,
            geometry: Geometry {
                width: 30,
                height: 14,
                pill: (1, 1, 29, 13),
                boxes: vec![
                    (Button::Copy, (2, 1, 14, 13)),
                    (Button::Save, (16, 1, 28, 13)),
                ],
                separator: Some((15, 4, 16, 10)),
            },
            pill: (52, 6, 80, 18),
            targets: vec![
                Target {
                    button: Button::Copy,
                    col: 6,
                    row: 0,
                    cols: 2,
                    rows: 2,
                },
                Target {
                    button: Button::Save,
                    col: 8,
                    row: 0,
                    cols: 2,
                    rows: 2,
                },
            ],
        },
        zlib: std::sync::Arc::new(if save == State::Ready {
            vec![9, 9]
        } else {
            vec![9, 7]
        }),
    }
}

/// The part of `out` inside its synchronized update.
fn update_of(out: &str) -> &str {
    out.split("\x1b[?2026h")
        .nth(1)
        .and_then(|u| u.split("\x1b[?2026l").next())
        .unwrap_or_default()
}

#[test]
fn the_buttons_are_written_inside_the_frames_update_after_the_bubble() {
    use crate::compose::buttons::{ID, State};
    let (mut p, mut deck, band, mut now) = shown_card();
    p.hover(Some(bubble(1, band)));
    p.buttons(Some(buttons(band, State::Ready)));
    let out = next_write(&mut p, &mut deck, &mut now);
    let inside = update_of(&out);
    // One picture, 3 and 5 px into cell (6, 0).
    let pill = inside.find("\x1b[1;7H\x1b_Ga=T,f=32,o=z");
    let bubble_at = inside.find(&format!("i={}", 0x004f_ff00));
    assert!(pill.is_some(), "{out:?}");
    assert!(bubble_at < pill, "after the bubble: {out:?}");
    assert!(inside.contains(&format!("i={ID},")), "{out:?}");
    assert!(inside.contains("s=30,v=14,X=3,Y=5"), "{out:?}");
    assert_eq!(p.buttons_at(), buttons(band, State::Ready).laid.targets);
    // The same pill again writes nothing.
    p.buttons(Some(buttons(band, State::Ready)));
    assert_eq!(next_write(&mut p, &mut deck, &mut now), "");
    // Download done: the pill is sent again over itself.
    p.buttons(Some(buttons(band, State::Done)));
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(update_of(&out).contains(&format!("i={ID},")), "{out:?}");
    assert!(!out.contains("a=d"), "{out:?}");
}

#[test]
fn the_buttons_go_in_the_write_that_moves_their_card_and_at_the_leave() {
    use crate::compose::buttons::{ID, State};
    let gone = format!("a=d,d=i,q=2,i={ID}");
    let (mut p, mut deck, band, mut now) = shown_card();
    p.buttons(Some(buttons(band, State::Ready)));
    next_write(&mut p, &mut deck, &mut now);
    p.feed(b"\r\n\r\n\r\n\r\nmore\r\n", now);
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(update_of(&out).contains(&gone), "{out:?}");
    assert_eq!(p.buttons_at(), []);
    // A pill for the band no longer shown never goes up.
    p.buttons(Some(buttons(band, State::Ready)));
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(!out.contains("o=z"), "{out:?}");

    let (mut p, mut deck, band, mut now) = shown_card();
    p.buttons(Some(buttons(band, State::Ready)));
    next_write(&mut p, &mut deck, &mut now);
    let out = String::from_utf8_lossy(&p.leave()).into_owned();
    assert!(out.contains(&gone), "{out:?}");
    // Asked away: gone in the next write.
    let (mut p, mut deck, band, mut now) = shown_card();
    p.buttons(Some(buttons(band, State::Ready)));
    next_write(&mut p, &mut deck, &mut now);
    p.buttons(None);
    let out = next_write(&mut p, &mut deck, &mut now);
    assert!(update_of(&out).contains(&gone), "{out:?}");
}

#[test]
fn a_sink_that_places_no_bubble_takes_no_buttons() {
    use crate::compose::buttons::State;
    let band = Band {
        card: 1,
        row: 0,
        col: 0,
        rows: 2,
        cols: 10,
        first: 0,
        card_rows: 2,
        card_cols: 10,
        step: 1,
        steps: 1,
        surround: Colour::Default,
    };
    let mut t = Pipe::new(
        (6, 40),
        Facts::default(),
        Box::new(crate::compose::sink::text::Text::default()),
        None,
    );
    t.feed(b"hello", ms(0));
    t.buttons(Some(buttons(band, State::Ready)));
    let mut deck = One(false);
    let mut out = Vec::new();
    for i in 0..20 {
        out.extend(t.frame(&mut deck, ms(i * 10)));
    }
    assert!(!String::from_utf8_lossy(&out).contains("\x1b_G"), "{out:?}");
}
