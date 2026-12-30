//! The table of what the agent's bytes lead to, row by row, each with its
//! example bytes, and the rule that `leave` gives the terminal back.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use super::super::facts::Facts;
use super::super::memory::Vt100Memory;
use super::super::mirror::{self, Ledger, MAX_CLIPBOARD, MAX_DEPTH, MAX_TITLE, RESTORE, decode};
use super::super::sniff::{Item, MAX_CSI, MAX_DCS, MAX_OSC, Splitter, Str};
use super::super::types::{CursorShape, Grid, Memory};
use super::{Action, Host, LINES, MAX_NAMES, MAX_REPLY, MAX_REQUESTS, Now, Router, TABLE};

fn facts() -> Facts {
    Facts {
        da1: Some("62;4;22".into()),
        da2: Some("1;4000;32".into()),
        version: Some("kitty(0.32.2)".into()),
        keyboard: true,
        colours: [Some((1, 2, 3)), Some((4, 5, 6)), Some((7, 8, 9))],
        palette: vec![(0, (0, 0, 0)), (1, (205, 0, 0)), (15, (255, 255, 255))],
        cell_px: Some((8, 16)),
        graphemes: true,
        ..Facts::default()
    }
}

/// A screen that keeps what it is given, in order.
#[derive(Default)]
struct Seen {
    drawn: Vec<u8>,
    calls: usize,
    terminal: Vec<u8>,
    agent: Vec<u8>,
    updates: Vec<bool>,
    now: Now,
}

impl Host for Seen {
    fn draw(&mut self, bytes: &[u8]) {
        self.calls += 1;
        self.drawn.extend_from_slice(bytes);
        // Columns only: enough to show that a query sees the text before it.
        let n = bytes.iter().filter(|b| (0x20..0x7f).contains(*b)).count();
        let n = u16::try_from(n).unwrap_or(u16::MAX);
        self.now.cursor.1 = self.now.cursor.1.saturating_add(n);
    }
    fn now(&mut self) -> Now {
        self.now
    }
    fn answer(&mut self, bytes: &[u8]) {
        self.agent.extend_from_slice(bytes);
    }
    fn terminal(&mut self, bytes: &[u8]) {
        self.terminal.extend_from_slice(bytes);
    }
    fn update(&mut self, on: bool) {
        self.updates.push(on);
    }
}

struct Lab {
    r: Router,
    s: Seen,
}

impl Lab {
    fn new() -> Self {
        Self::with(facts())
    }
    fn with(facts: Facts) -> Self {
        Self {
            r: Router::new(facts),
            s: Seen {
                now: Now {
                    size: (10, 40),
                    cursor_shown: true,
                    ..Now::default()
                },
                ..Seen::default()
            },
        }
    }
    fn feed(&mut self, bytes: impl AsRef<[u8]>) -> &mut Self {
        self.r.feed(bytes.as_ref(), &mut self.s);
        self
    }
    fn drawn(&self) -> String {
        String::from_utf8_lossy(&self.s.drawn).into_owned()
    }
    fn terminal(&self) -> String {
        String::from_utf8_lossy(&self.s.terminal).into_owned()
    }
    fn agent(&self) -> String {
        String::from_utf8_lossy(&self.s.agent).into_owned()
    }
    fn leave(&mut self) -> String {
        String::from_utf8(mirror::leave(&mut self.r.ledger)).unwrap()
    }
    fn counted(&self) -> u64 {
        self.r.dropped.values().chain(self.r.lost.values()).sum()
    }
}

#[test]
fn every_row_of_the_table_does_what_it_says() {
    for (name, action, example) in TABLE {
        let mut lab = Lab::new();
        lab.feed(example);
        let got = (
            !lab.s.drawn.is_empty(),
            !lab.s.terminal.is_empty(),
            !lab.s.agent.is_empty(),
            lab.counted() > 0,
        );
        let want = match action {
            Action::Draw => (true, false, false, false),
            Action::Frame => (false, false, false, false),
            Action::Mirror | Action::Forward => (false, true, false, false),
            Action::Answer => (false, false, true, false),
            Action::Drop => (false, false, false, true),
        };
        // (drawn, terminal, agent, counted)
        assert_eq!(got, want, "{name}: {example:?}");
        assert_eq!(lab.s.updates.is_empty(), *action != Action::Frame, "{name}");
        assert_eq!(
            !lab.r.ledger.is_empty(),
            *action == Action::Mirror,
            "{name}"
        );
        lab.leave();
        assert!(lab.r.ledger.is_empty(), "{name}");
    }
}

#[test]
fn every_row_of_the_scope_is_in_the_table() {
    // Scope section 3, one word of each row.
    for row in [
        "SGR",
        "region",
        "saved cursor",
        "alternate screen",
        "REP",
        "line drawing",
        "insert mode",
        "autowrap off",
        "synchronized",
        "mouse 9",
        "mouse 1000",
        "mouse 1002",
        "mouse 1003",
        "mouse 1005",
        "mouse 1006",
        "mouse 1016",
        "focus",
        "paste",
        "app cursor",
        "keypad",
        "cursor blink",
        "alternate scroll",
        "keyboard push",
        "keyboard set",
        "modifyOtherKeys",
        "cursor shape",
        "show and hide",
        "cursor colour set",
        "title",
        "title stack",
        "notification 9",
        "notification 99",
        "notification 777",
        "clipboard write",
        "clipboard read",
        "hyperlink",
        "palette set",
        "foreground set",
        "background set",
        "palette reset",
        "OSC 7",
        "OSC 133",
        "OSC 633",
        "OSC 1337",
        "cursor query",
        "DEC cursor query",
        "status query",
        "DA1",
        "DA2",
        "XTVERSION",
        "keyboard query",
        "foreground query",
        "background query",
        "cursor colour query",
        "palette query",
        "mode query",
        "14 t",
        "16 t",
        "18 t",
        "resize request",
        "XTGETTCAP",
        "DECRQSS",
        "kitty graphics",
        "sixel",
        "privacy message",
        "start of string",
        "grapheme",
        "theme",
    ] {
        assert!(
            TABLE.iter().any(|(n, ..)| n.contains(row)),
            "no row {row:?}"
        );
    }
}

#[test]
fn replies_are_the_terminals_own_answers() {
    for (ask, reply) in [
        ("ab\x1b[6n", "\x1b[1;3R"),
        ("ab\x1b[?6n", "\x1b[?1;3R"),
        ("\x1b[5n", "\x1b[0n"),
        ("\x1b[c", "\x1b[?62;22c"),
        ("\x1b[0c", "\x1b[?62;22c"),
        ("\x1b[>c", "\x1b[>1;4000;32c"),
        ("\x1b[>q", "\x1bP>|kitty(0.32.2)\x1b\\"),
        ("\x1b[?u", "\x1b[?0u"),
        ("\x1b[>5u\x1b[?u", "\x1b[?5u"),
        ("\x1b[=3u\x1b[=4;2u\x1b[=1;3u\x1b[?u", "\x1b[?6u"),
        ("\x1b]10;?\x07", "\x1b]10;rgb:0101/0202/0303\x07"),
        ("\x1b]11;?\x1b\\", "\x1b]11;rgb:0404/0505/0606\x1b\\"),
        ("\x1b]12;?\x1b\\", "\x1b]12;rgb:0707/0808/0909\x1b\\"),
        // One question may ask for the next colours too.
        (
            "\x1b]10;?;?\x07",
            "\x1b]10;rgb:0101/0202/0303\x07\x1b]11;rgb:0404/0505/0606\x07",
        ),
        // The agent's own cursor colour is what a terminal would say.
        (
            "\x1b]12;#0a0b0c\x07\x1b]12;?\x07",
            "\x1b]12;rgb:0a0a/0b0b/0c0c\x07",
        ),
        ("\x1b]4;1;?\x07", "\x1b]4;1;rgb:cdcd/0000/0000\x07"),
        (
            "\x1b]4;0;?;15;?\x1b\\",
            "\x1b]4;0;rgb:0000/0000/0000\x1b\\\x1b]4;15;rgb:ffff/ffff/ffff\x1b\\",
        ),
        ("\x1b]4;7;?\x07", ""),
        ("\x1b]4;300;?\x07", ""),
        ("\x1b[?1004h\x1b[?1004$p", "\x1b[?1004;1$y"),
        ("\x1b[?1004$p", "\x1b[?1004;2$y"),
        ("\x1b[?1007$p", "\x1b[?1007;1$y"),
        ("\x1b[?2026$p", "\x1b[?2026;2$y"),
        ("\x1b[?2026h\x1b[?2026$p", "\x1b[?2026;1$y"),
        ("\x1b[?2027$p", "\x1b[?2027;1$y"),
        ("\x1b[?2031$p", "\x1b[?2031;0$y"),
        ("\x1b[?25$p", "\x1b[?25;1$y"),
        ("\x1b[?1049$p", "\x1b[?1049;2$y"),
        ("\x1b[14t", "\x1b[4;160;320t"),
        ("\x1b[16t", "\x1b[6;16;8t"),
        ("\x1b[18t", "\x1b[8;10;40t"),
        ("\x1bP$qm\x1b\\", "\x1bP0$r\x1b\\"),
        ("\x1bP+q524742\x1b\\", "\x1bP0+r\x1b\\"),
        // A title report would type the agent's own text back.
        ("\x1b[21t", ""),
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(lab.agent(), reply, "{ask:?}");
    }
}

#[test]
fn a_terminal_that_said_nothing_is_answered_for_safely() {
    let mut lab = Lab::with(Facts::default());
    lab.feed("\x1b[c\x1b[18t");
    assert_eq!(lab.agent(), "\x1b[?62c\x1b[8;10;40t");
    lab.feed("\x1b[>c\x1b[>q\x1b[?u\x1b[>1u\x1b[=1u\x1b]10;?\x07\x1b]4;1;?\x07\x1b[14t\x1b[16t");
    assert_eq!(lab.agent(), "\x1b[?62c\x1b[8;10;40t");
    assert_eq!(lab.terminal(), "", "no keyboard flag where none is known");
    assert_eq!(lab.counted(), 9, "{:?}", lab.r.dropped);
}

#[test]
fn facts_cannot_break_out_of_an_answer() {
    let mut lab = Lab::with(Facts {
        da1: Some("62;\x1b]0;x\x07".into()),
        da2: Some("1\x1b[2J".into()),
        version: Some("x\x1b\\\x1b[2J".into()),
        ..facts()
    });
    lab.feed("\x1b[c\x1b[>c\x1b[>q");
    assert_eq!(lab.agent(), "\x1b[?62c\x1bP>|x\\[2J\x1b\\");
}

#[test]
fn rep_is_written_out() {
    let mut lab = Lab::new();
    lab.feed("a\x1b[3b");
    assert_eq!(lab.drawn(), "aaaa");
    // A character cut between two reads, a colour between, and the default.
    let mut lab = Lab::new();
    lab.feed(b"\xe2\x94")
        .feed(b"\x80")
        .feed("\x1b[31m\x1b[2b\x1b[b");
    assert_eq!(lab.drawn(), "─\x1b[31m───");
    // Nothing written yet, and a count past a row.
    let mut lab = Lab::new();
    lab.feed("\x1b[5b");
    assert_eq!(lab.drawn(), "");
    lab.feed("x\x1b[65535b");
    assert_eq!(lab.drawn().len(), 41);
}

#[test]
fn a_flood_of_rep_is_bounded() {
    let mut lab = Lab::new();
    lab.feed("x").feed(b"\x1b[40b".repeat(10_000));
    assert!(lab.s.drawn.len() <= 4 * 400 + 1, "{}", lab.s.drawn.len());
    assert!(lab.counted() > 0);
}

#[test]
fn line_drawing_is_translated() {
    let mut lab = Lab::new();
    lab.feed("\x1b(0lqk\x1b(Blqk");
    assert_eq!(lab.drawn(), "┌─┐lqk");
    // By the shift to G1, kept over a saved cursor, and repeated.
    let mut lab = Lab::new();
    lab.feed("\x1b)0\x0ex\x0fx\x0e\x1b7\x0fx\x1b8x\x1b[2b");
    assert_eq!(lab.drawn(), "│x\x1b7x\x1b8│││");
    assert_eq!(lab.counted(), 0);
    // A reset is a reset, and text past ASCII is left alone.
    let mut lab = Lab::new();
    lab.feed("\x1b(0é\x1bcq");
    assert_eq!(lab.drawn(), "é\x1bcq");
    // Not through a second intermediate.
    let mut lab = Lab::new();
    lab.feed("\x1b#(0q");
    assert_eq!(lab.drawn(), "q");
}

#[test]
fn a_soft_reset_resets_attributes_modes_and_the_save_and_keeps_the_screen() {
    // DECSTR (VT220; xterm keeps autowrap at its default, on): normal
    // rendition, cursor shown, origin mode off, full margins, ASCII sets,
    // and the saved cursor at home in normal rendition. The screen and the
    // cursor's place stay.
    let after = |bytes: &str| {
        // Whole, and one byte a read; both must agree.
        let [byte, whole] = [1, bytes.len()].map(|step| {
            let mut r = Router::new(facts());
            let mut m = Model(vt100::Parser::new(6, 20, 0));
            for chunk in bytes.as_bytes().chunks(step) {
                r.feed(chunk, &mut m);
            }
            assert!(r.dropped.is_empty(), "{bytes:?}: {:?}", r.dropped);
            m.0
        });
        assert_eq!(
            byte.screen().contents_formatted(),
            whole.screen().contents_formatted(),
            "{bytes:?}"
        );
        whole
    };
    let red = vt100::Color::Idx(1);
    let set = "\x1b[1;31mkept\x1b[?25l\x1b[2;5r\x1b[?6h\x1b(0\x1b[3;3H";
    let m = after(&format!("{set}\x1b[!px"));
    let s = m.screen();
    assert_eq!(s.contents(), "kept\n\n\n  x", "in place, as ASCII");
    let kept = s.cell(0, 0).unwrap();
    assert!(kept.bold() && kept.fgcolor() == red, "the screen stays");
    let x = s.cell(3, 2).unwrap();
    assert!(!x.bold() && x.fgcolor() == vt100::Color::Default);
    assert!(!s.hide_cursor());
    // Origin mode off: a move is from the screen's corner.
    let m = after(&format!("{set}\x1b[!p\x1b[1;1Hx"));
    assert_eq!(m.screen().contents(), "xept");
    // The whole screen scrolls.
    let m = after(&format!("{set}\x1b[!p\x1b[6;1H\n\n"));
    assert_eq!(m.screen().contents(), "");
    // The save is at home, in normal rendition.
    let m = after("\x1b[4;6H\x1b[31m\x1b7\x1b[!p\x1b[32m\x1b8x");
    let s = m.screen();
    assert_eq!(s.contents(), "x");
    assert_eq!(s.cell(0, 0).unwrap().fgcolor(), vt100::Color::Default);
    // Autowrap back on, and the router's own line drawing and save cleared.
    let m = after("\x1b[?7l\x1b[!p\x1b[1;19Habcd");
    let rows: Vec<String> = m.screen().rows(0, 20).take(2).collect();
    assert_eq!(rows, [format!("{}ab", " ".repeat(18)), "cd".to_string()]);
    let m = after("\x1b)0\x0e\x1b7\x1b[!p\x1b8q\x0eq");
    assert_eq!(m.screen().contents(), "qq");
    // On the screen it is on: the cursor stays on the alternate one.
    let m = after("\x1b[?1049h\x1b[2;4r\x1b[5;7H\x1b[!px");
    let s = m.screen();
    assert!(s.alternate_screen());
    assert_eq!(s.cursor_position(), (4, 7));
}

#[test]
fn a_soft_reset_puts_the_keys_and_cursor_back_on_the_terminal() {
    // xterm's DECSTR (charproc.c, ReallyReset) clears DECCKM and DECKPAM,
    // the DECSCUSR shape and ?12 blink, and modifyOtherKeys; mouse, paste,
    // focus, kitty flags, cursor colour, pointer and titles it leaves. So
    // the terminal sends keys as a fresh one does: Up as CSI A and keypad
    // Enter as CR, not SS3 A and SS3 M.
    let keys = |t: &Terminal| {
        let up = if t.modes.contains(&1) {
            "\x1bOA"
        } else {
            "\x1b[A"
        };
        let enter = if t.keypad { "\x1bOM" } else { "\r" };
        format!("{up}{enter}")
    };
    for (set, reset) in [
        ("\x1b[?1h", "\x1b[?1l"),
        ("\x1b=", "\x1b>"),
        ("\x1b[?12h", "\x1b[?12l\x1b[0 q"),
        ("\x1b[5 q", "\x1b[0 q"),
        ("\x1b[>4;2m", "\x1b[>4m"),
        (
            "\x1b[?1;12h\x1b=\x1b[>4;1m\x1b[3 q",
            "\x1b[?1l\x1b[?12l\x1b>\x1b[>4m\x1b[0 q",
        ),
        ("", ""),
        ("\x1b[?1h\x1b[?1l\x1b=\x1b>", ""),
    ] {
        let mut lab = Lab::new();
        let mut t = Terminal::default();
        lab.feed(set);
        t.write(&lab.s.terminal);
        assert_eq!(t.on().is_empty(), reset.is_empty(), "{set:?}");
        let before = lab.s.terminal.len();
        lab.feed("\x1b[!p\x1b[?1$p\x1b[?12$p");
        let sent = lab.s.terminal.split_off(before);
        assert_eq!(String::from_utf8_lossy(&sent), reset, "{set:?}");
        t.write(&sent);
        assert_eq!(keys(&t), "\x1b[A\r", "{set:?}");
        assert_eq!(t.on(), Vec::<String>::new(), "{set:?}");
        assert_eq!(lab.agent(), "\x1b[?1;2$y\x1b[?12;2$y", "{set:?}");
        assert!(lab.r.ledger.is_empty(), "{set:?}: nothing left to undo");
    }
    // What xterm's DECSTR leaves stays set.
    let mut lab = Lab::new();
    lab.feed("\x1b[?1000;2004h\x1b[>1u\x1b[!p\x1b[?1000$p\x1b[?2004$p");
    assert!(!lab.terminal().contains('l'), "{:?}", lab.terminal());
    assert_eq!(lab.agent(), "\x1b[?1000;1$y\x1b[?2004;1$y");
}

#[test]
fn what_the_model_cannot_hold_is_counted_by_name() {
    let mut lab = Lab::new();
    lab.feed("\x1b[4h\x1b[4l\x1b[?7h\x1b[?2048h\x1b[?69h\x1b#8\x1b]7;file:///x\x07");
    let names: Vec<&str> = lab.r.dropped.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "CSI ? 2048 h",
            "CSI ? 69 h",
            "ESC # 8",
            "OSC 7 set",
            "insert mode"
        ]
    );
    assert_eq!(lab.drawn(), "");
}

#[test]
fn attributes_the_model_lacks_are_counted_and_leave_colours_alone() {
    let mut lab = Lab::new();
    lab.feed(
        "\x1b[9mgone\x1b[4:3;58;2;1;2;3;31mwave\x1b]8;;https://acme.omniapp.co\x1b\\link\x1b]8;;\x1b\\",
    );
    assert_eq!(lab.drawn(), "gone\x1b[4;31mwavelink");
    let lost: Vec<_> = lab.r.lost.iter().map(|(k, n)| (*k, *n)).collect();
    assert_eq!(
        lost,
        [
            ("hyperlink", 1),
            ("strikethrough", 1),
            ("underline colour", 1),
            ("underline style", 1)
        ]
    );
    // A colour cut short takes nothing after it for an attribute.
    let mut lab = Lab::new();
    lab.feed("\x1b[1;38;2;7;9m\x1b[38:2::1:2:3m\x1b[48;5;4m\x1b[m");
    assert_eq!(lab.drawn(), "\x1b[1m\x1b[38:2:1:2:3m\x1b[48;5;4m\x1b[m");
}

#[test]
fn drawing_is_built_from_parsed_numbers() {
    let mut lab = Lab::new();
    lab.feed(
        "\x1b[99999999999999;2H\x1b[99999;2H\x1b[;5f\x1b[4`\x1b[2a\x1b[3e\x1b[s\x1b[u\x1b[2;9r",
    );
    assert_eq!(
        lab.drawn(),
        "\x1b[65535;2H\x1b[65535;2H\x1b[0;5H\x1b[4G\x1b[2C\x1b[3B\x1b7\x1b8\x1b[2;9r"
    );
    assert_eq!(lab.counted(), 0, "a number past 32 bits is 65535");
}

#[test]
fn a_number_past_32_bits_is_65535_as_in_xterm() {
    for (ask, reply) in [
        ("\x1b[?99999999999$p", "\x1b[?65535;0$y"),
        ("\x1b[?4294967296$p", "\x1b[?65535;0$y"),
        ("\x1b[?99999999999999999999$p", "\x1b[?65535;0$y"),
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(lab.agent(), reply, "{ask:?}");
        assert_eq!(lab.counted(), 0, "{ask:?}");
    }
}

#[test]
fn a_long_number_beside_a_stray_byte_is_dropped_as_a_short_one_is() {
    for ask in [
        "\x1b[2;5>H",
        "\x1b[2;99999999999>H",
        "\x1b[?5!$p",
        "\x1b[?99999999999!$p",
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(lab.drawn(), "", "{ask:?}");
        assert_eq!(lab.agent(), "", "{ask:?}");
        assert_eq!(lab.counted(), 1, "{ask:?}");
    }
}

#[test]
fn a_subparameter_past_32_bits_is_65535_too() {
    let (mut long, mut max) = (Lab::new(), Lab::new());
    long.feed("\x1b[38:2::1:99999999999:3m\x1b[4:99999999999m");
    max.feed("\x1b[38:2::1:65535:3m\x1b[4:65535m");
    assert_eq!(long.drawn(), max.drawn());
    assert_eq!(long.counted(), max.counted());
}

#[test]
fn the_cursor_colour_is_forwarded_parsed() {
    for (ask, sent) in [
        ("#ff8000", "\x1b]12;#ff8000\x1b\\"),
        ("#f80", "\x1b]12;#ff8800\x1b\\"),
        ("#ffff80800000", "\x1b]12;#ff8000\x1b\\"),
        ("rgb:ff/80/00", "\x1b]12;#ff8000\x1b\\"),
        ("rgb:ffff/8080/0000", "\x1b]12;#ff8000\x1b\\"),
        ("rgb:f/8/0", "\x1b]12;#ff8800\x1b\\"),
        ("default", "\x1b]12;#070809\x1b\\\x1b]112\x1b\\"),
        ("red", ""),
        ("#12345", ""),
        ("#+1+2+3", ""),
        ("rgb:1/2", ""),
        ("rgb:1/2/3/4", ""),
        ("rgb://", ""),
        ("#ffffff;#000000", ""),
        ("#é1234", ""),
    ] {
        let mut lab = Lab::new();
        lab.feed(format!("\x1b]12;{ask}\x07"));
        assert_eq!(lab.terminal(), sent, "{ask:?}");
        assert_eq!(lab.counted(), u64::from(sent.is_empty()), "{ask:?}");
        let left = lab.leave();
        // The terminal's own colour, then its reset, so one without
        // `OSC 112` is right too.
        assert_eq!(
            left.contains("\x1b]12;#070809\x1b\\\x1b]112\x1b\\"),
            !sent.is_empty() && ask != "default",
            "{ask:?}"
        );
    }
    let mut lab = Lab::with(Facts::default());
    lab.feed("\x1b]12;#010203\x07\x1b]112\x07");
    assert_eq!(lab.terminal(), "\x1b]12;#010203\x1b\\\x1b]112\x1b\\");
    assert!(lab.r.ledger.is_empty());
}

#[test]
fn alternate_scroll_comes_back_on() {
    let mut lab = Lab::new();
    lab.feed("\x1b[?1007l");
    assert_eq!(lab.terminal(), "\x1b[?1007l");
    assert_eq!(lab.r.ledger.undo(), b"\x1b[?1007h");
    lab.feed("\x1b[?1007h");
    assert!(lab.r.ledger.is_empty());
}

#[test]
fn grapheme_clusters_are_set_only_where_the_terminal_has_them() {
    let mut lab = Lab::with(Facts {
        graphemes: false,
        ..facts()
    });
    lab.feed("\x1b[?2027h\x1b[?2027$p");
    assert_eq!((lab.terminal().as_str(), lab.counted()), ("", 1));
    assert_eq!(lab.agent(), "\x1b[?2027;0$y");
    // A terminal that has them on keeps them.
    let mut lab = Lab::new();
    lab.feed("\x1b[?2027h\x1b[?2027l");
    assert_eq!(lab.terminal(), "\x1b[?2027h\x1b[?2027l");
    assert_eq!(lab.r.ledger.undo(), b"\x1b[?2027h");
}

#[test]
fn the_cursor_is_known_as_the_agent_set_it() {
    let mut lab = Lab::new();
    assert_eq!(lab.r.ledger.cursor(), (CursorShape::Default, false, None));
    for (ask, shape, blink) in [
        ("\x1b[1 q", CursorShape::Block, true),
        ("\x1b[4 q", CursorShape::Underline, false),
        ("\x1b[5 q", CursorShape::Bar, true),
        ("\x1b[6 q", CursorShape::Bar, false),
        ("\x1b[?12h", CursorShape::Bar, true),
        ("\x1b[?12l\x1b[0 q", CursorShape::Default, false),
    ] {
        lab.feed(ask);
        assert_eq!(lab.r.ledger.cursor(), (shape, blink, None), "{ask:?}");
    }
    lab.feed("\x1b]12;#010203\x07");
    assert_eq!(lab.r.ledger.cursor().2, Some((1, 2, 3)));
}

#[test]
fn the_guard_undoes_whatever_a_session_can_set() {
    let mut t = Terminal::default();
    for n in mirror::MIRRORED {
        t.modes.insert(n);
    }
    t.flags = vec![1; MAX_DEPTH];
    t.base = 1;
    (t.keypad, t.other_keys, t.shape, t.colour) = (true, true, true, true);
    (t.pointer, t.state) = (true, true);
    t.titles = 1;
    t.modes.extend([25, 7, 1049]);
    t.write(RESTORE);
    assert_eq!(t, Terminal::default());
}

#[test]
fn titles_and_notifications_are_cleaned_and_cut() {
    let long = "é".repeat(400);
    for (ask, sent) in [
        ("\x1b]0;a title\x07", "\x1b]0;a title\x1b\\"),
        ("\x1b]1;icon\x07", "\x1b]1;icon\x1b\\"),
        ("\x1b]2;a\u{202e}b\u{9d}c\x07", "\x1b]2;abc\x1b\\"),
        ("\x1b]9;done; now\x07", "\x1b]9;done; now\x1b\\"),
        ("\x1b]9;3 files\x07", "\x1b]9;3 files\x1b\\"),
        ("\x1b]9;4;1;50\x07", ""),
        ("\x1b]9;4\x07", ""),
        // Nor one that cleaning makes.
        ("\x1b]9;\u{202e}4;1;50\x07", ""),
        (
            "\x1b]777;notify;Codex;done; ok\x07",
            "\x1b]777;notify;Codex;done; ok\x1b\\",
        ),
        ("\x1b]777;precmd\x07", ""),
        ("\x1b]99;;hello\x07", "\x1b]99;;hello\x1b\\"),
        (
            "\x1b]99;i=1:d=0:p=body;hi\x07",
            "\x1b]99;i=1:d=0:p=body;hi\x1b\\",
        ),
        // A report or a query would be typed back as input.
        ("\x1b]99;i=1:a=report:c=1;hi\x07", "\x1b]99;i=1;hi\x1b\\"),
        ("\x1b]99;i=1:p=?;\x07", ""),
        ("\x1b]99;i=a b;hi\x07", ""),
        ("\x1b]99;e=1;aGkbWzJK\x07", "\x1b]99;;hi[2J\x1b\\"),
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(lab.terminal(), sent, "{ask:?}");
        assert_eq!(lab.counted(), u64::from(sent.is_empty()), "{ask:?}");
    }
    for (code, wrap) in [("0", 7), ("2", 7), ("9", 7), ("777;notify;t", 18)] {
        let mut lab = Lab::new();
        lab.feed(format!("\x1b]{code};{long}\x07"));
        let n = lab.s.terminal.len();
        assert!((200..=MAX_TITLE + wrap).contains(&n), "{code}: {n}");
    }
}

#[test]
fn the_clipboard_is_written_never_read() {
    let mut lab = Lab::new();
    lab.feed("\x1b]52;c;aGk\x07\x1b]52;;aGk=\x07");
    assert_eq!(lab.terminal(), "\x1b]52;c;aGk=\x1b\\\x1b]52;c;aGk=\x1b\\");
    let mut lab = Lab::new();
    lab.feed("\x1b]52;c;?\x07\x1b]52;p;aGk=\x07\x1b]52;c;a\x1b[2Jb\x07\x1b]52;c;*\x07\x1b]52;c;\x07\x1b]52\x07");
    // The escape ends the string, so its BEL is a bell.
    assert_eq!(lab.terminal(), "\x07");
    let mut lab = Lab::new();
    lab.feed(format!(
        "\x1b]52;c;{}\x07",
        "A".repeat((MAX_CLIPBOARD + 3) / 3 * 4)
    ));
    assert_eq!((lab.terminal().as_str(), lab.counted()), ("", 1));
    assert_eq!(decode(b"aGk="), Some(b"hi".to_vec()));
}

#[test]
fn the_bell_rings_once_a_read() {
    let mut lab = Lab::new();
    lab.feed("a\x07\x07\x07b");
    assert_eq!(lab.terminal(), "\x07");
    lab.feed("\x1b]0;t\x07");
    assert_eq!(
        lab.terminal(),
        "\x07\x1b]0;t\x1b\\",
        "a string's end is no bell"
    );
}

#[test]
fn pieces_arrive_in_order() {
    let mut lab = Lab::new();
    lab.feed("ab\x1b[?2026hcd\x1b[6n\x1b[?2026l");
    assert_eq!(lab.agent(), "\x1b[1;5R");
    assert_eq!(lab.s.updates, [true, false]);
    lab.feed("a\x1b[2J\x1b[H");
    assert_eq!(lab.s.calls, 5, "each sequence is one call");
    // A sequence cut between two reads is one sequence.
    let mut lab = Lab::new();
    for b in b"x\x1b[?1002h\x1b]0;t\x1b\\\x1b[6n" {
        lab.feed([*b]);
    }
    assert_eq!(lab.terminal(), "\x1b[?1002h\x1b]0;t\x1b\\");
    assert_eq!(lab.agent(), "\x1b[1;2R");
    // A cursor waiting past the last column is at it.
    let mut lab = Lab::new();
    lab.s.now.cursor = (3, 40);
    lab.feed("\x1b[6n");
    assert_eq!(lab.agent(), "\x1b[4;40R");
}

#[test]
fn leave_undoes_every_mode_set_once() {
    let mut lab = Lab::new();
    let enter = mirror::enter(&lab.r.facts);
    assert_eq!(enter, b"\x1b[22;0t\x1b[?1049h\x1b[?7l\x1b[?25l");
    lab.feed("\x1b[?1003;1006;2004;1004h\x1b[?1007l\x1b[>1u\x1b[>4;2m\x1b[3 q\x1b[?12h\x1b=\x1b[?25l\x1b[22;0t\x1b]2;t\x07\x1b]12;#fff\x07");
    let out = lab.leave() + std::str::from_utf8(mirror::give_back()).unwrap();
    for part in [
        "\x1b[?1003l",
        "\x1b[?1006l",
        "\x1b[?2004l",
        "\x1b[?1004l",
        "\x1b[?1007h",
        "\x1b[?12l",
        "\x1b[<1u",
        "\x1b[>4m",
        "\x1b[0 q",
        "\x1b]112\x1b\\",
        "\x1b>",
        "\x1b[m",
        "\x1b[?25h",
        "\x1b[?7h",
        "\x1b[?1049l",
    ] {
        assert_eq!(out.matches(part).count(), 1, "{part:?} in {out:?}");
    }
    assert_eq!(out.matches("\x1b[23;0t").count(), 2, "{out:?}");
    // Every frame is a whole update, and kitty logs an end with none open.
    assert!(!out.contains("2026") && out.ends_with("\x1b[?1049l"));
    assert!(
        RESTORE.starts_with(b"\x1b[?2026l"),
        "a killed Tiles may have one open"
    );
    assert!(
        out.find("\x1b[<1u") < out.find("\x1b[?1049l"),
        "flags go with their screen"
    );
    assert!(lab.r.ledger.is_empty());
    assert_eq!(lab.leave(), "\x1b[m", "nothing left");
}

#[test]
fn a_reset_undoes_what_the_agent_set_and_not_tiles_own() {
    let mut lab = Lab::new();
    let mouse = lab.r.ledger.own_mouse(true);
    assert_eq!(mouse, b"\x1b[?1000h\x1b[?1006h");
    lab.feed("\x1b[?1004h\x1b[?1006h\x1bc");
    assert_eq!(lab.terminal(), "\x1b[?1004h\x1b[?1006h\x1b[?1004l");
    assert!(!lab.r.ledger.is_empty() && lab.r.ledger.owns_mouse());
    assert!(lab.leave().contains("\x1b[?1000l\x1b[?1006l"));
}

#[test]
fn tiles_own_mouse_yields_to_the_agents() {
    let mut lab = Lab::new();
    lab.r.ledger.own_mouse(true);
    assert_eq!(lab.r.ledger.own_mouse(true), b"");
    // The agent never sees it, and cannot end it.
    lab.feed("\x1b[?1000$p\x1b[?1006l\x1b[?1000l\x1b[?1002l");
    assert_eq!(
        (lab.agent().as_str(), lab.terminal().as_str()),
        ("\x1b[?1000;2$y", "")
    );
    lab.feed("\x1b[?1002h");
    assert_eq!(lab.terminal(), "\x1b[?1000l\x1b[?1006l\x1b[?1002h");
    assert_eq!(lab.r.ledger.own_mouse(true), b"", "the agent has it");
    lab.feed("\x1b[?1002l");
    assert_eq!(lab.r.ledger.own_mouse(true), b"\x1b[?1000h\x1b[?1006h");
    // SGR reports the agent asked for stay when Tiles gives the mouse back.
    lab.feed("\x1b[?1006h");
    assert_eq!(lab.r.ledger.own_mouse(false), b"\x1b[?1000l");
}

#[test]
fn with_hover_tiles_own_mouse_asks_motion_and_focus_and_the_agent_never_sees_them() {
    let mut lab = Lab::new();
    lab.r.ledger.hover(true);
    assert_eq!(
        lab.r.ledger.own_mouse(true),
        b"\x1b[?1000h\x1b[?1003h\x1b[?1004h\x1b[?1006h"
    );
    assert!(lab.r.ledger.owns_focus());
    // The agent asks, sets and resets focus reports: the terminal keeps
    // sending them, the agent's while it asked.
    lab.feed("\x1b[?1004$p\x1b[?1004h");
    assert_eq!(
        (lab.agent().as_str(), lab.terminal().as_str()),
        ("\x1b[?1004;2$y", "")
    );
    assert!(!lab.r.ledger.owns_focus());
    lab.feed("\x1b[?1004l");
    assert_eq!(lab.terminal(), "");
    assert!(lab.r.ledger.owns_focus());
    // The agent takes the mouse: all of Tiles' own go first.
    lab.feed("\x1b[?1002h");
    assert_eq!(
        lab.terminal(),
        "\x1b[?1000l\x1b[?1003l\x1b[?1004l\x1b[?1006l\x1b[?1002h"
    );
    assert!(!lab.r.ledger.owns_focus());
    assert_eq!(lab.r.ledger.own_mouse(true), b"", "the agent has it");
    lab.feed("\x1b[?1002l");
    // Claude Code's main screen asks focus reports itself: they stay its
    // own, set and left as it had them.
    lab.feed("\x1b[?1004h");
    assert!(
        lab.terminal()
            .ends_with("\x1b[?1002h\x1b[?1002l\x1b[?1004h")
    );
    assert_eq!(
        lab.r.ledger.own_mouse(true),
        b"\x1b[?1000h\x1b[?1003h\x1b[?1006h"
    );
    assert!(!lab.r.ledger.owns_focus());
    assert_eq!(
        lab.r.ledger.own_mouse(false),
        b"\x1b[?1000l\x1b[?1003l\x1b[?1006l"
    );
    assert!(
        lab.leave().contains("\x1b[?1004l"),
        "the agent's goes at the end"
    );
}

#[test]
fn without_hover_tiles_own_mouse_is_as_before() {
    let mut lab = Lab::new();
    lab.r.ledger.hover(false);
    assert_eq!(lab.r.ledger.own_mouse(true), b"\x1b[?1000h\x1b[?1006h");
    assert!(!lab.r.ledger.owns_focus());
    lab.feed("\x1b[?1004h\x1b[?1004l");
    assert_eq!(lab.terminal(), "\x1b[?1004h\x1b[?1004l");
    assert_eq!(lab.r.ledger.own_mouse(false), b"\x1b[?1000l\x1b[?1006l");
}

#[test]
fn keyboard_flags_are_popped_before_the_base_is_cleared() {
    let mut lab = Lab::new();
    lab.feed("\x1b[=3u\x1b[>1u\x1b[>5u\x1b[<9u\x1b[<1u\x1b[>2u");
    assert_eq!(
        lab.terminal(),
        "\x1b[=3;1u\x1b[>1u\x1b[>5u\x1b[<2u\x1b[>2u",
        "the shell's own flags are never popped"
    );
    let undo = String::from_utf8(lab.r.ledger.undo()).unwrap();
    assert_eq!(undo, "\x1b[<1u\x1b[=0;1u");
}

#[test]
fn strings_and_floods_are_bounded() {
    let mut s = Splitter::default();
    for (start, max) in [("\x1b]0;", MAX_OSC), ("\x1bP", MAX_DCS), ("\x1b_G", 1)] {
        s.feed(start.as_bytes(), &mut |_| {});
        for _ in 0..200 {
            s.feed(&[b'a'; 4096], &mut |_| {});
        }
        assert!(s.held() <= max, "{start:?} held {}", s.held());
        let mut cut = false;
        s.feed(b"\x1b\\", &mut |i| cut |= !matches!(i, Item::Text(_)));
        assert!(cut, "{start:?} ended");
    }
    let mut lab = Lab::new();
    lab.feed(b"\x1b[6n".repeat(10_000));
    assert!(lab.s.agent.len() <= MAX_REQUESTS * 8);
    for n in 3000..5000 {
        lab.feed(format!("\x1b[?{n}h"));
    }
    assert!(lab.r.dropped.len() <= MAX_NAMES + 1);
    assert!(lab.counted() >= 2000, "each is counted, named or not");
    lab.feed(b"\x1b[>1u\x1b[22;0t".repeat(200));
    let undo = String::from_utf8(lab.r.ledger.undo()).unwrap();
    assert!(undo.contains(&format!("\x1b[<{MAX_DEPTH}u")), "{undo:?}");
    assert_eq!(undo.matches("\x1b[23;0t").count(), MAX_DEPTH);
    // One question that asks thousands of times.
    let mut lab = Lab::new();
    lab.feed(format!("\x1b]4{}\x07", ";1;?".repeat(30_000)));
    lab.feed(format!("\x1b]10{}\x07", ";?".repeat(60_000)));
    assert!(lab.s.agent.len() <= MAX_REPLY);
}

/// The ESC mark is given only where no other item ends a character cut
/// before the sequence, so a sequence that ends costs the sink no call more.
#[test]
fn an_escape_is_marked_only_where_its_sequence_gives_no_item() {
    let items = |reads: &[&[u8]]| {
        let mut s = Splitter::default();
        let mut got = Vec::new();
        for read in reads {
            s.feed(read, &mut |item| got.push(format!("{item:?}")));
            got.push("|".to_string());
        }
        got.join(" ")
    };
    for (reads, want) in [
        (
            &[&b"a\x1b[1mb\x1b7\x1b]0;t\x07"[..]][..],
            "Text([97]) Csi([49], 109) Text([98]) Esc(None, 55) String(Osc, [48, 59, 116], true) |",
        ),
        (&[b"a\x1b\x18b"], "Text([97]) Escape Text([98]) |"),
        (&[b"\x1b\xc3\xa9b"], "Escape Text([98]) |"),
        (&[b"\x1b[\nm"], "Escape Text([10]) Csi([], 109) |"),
        (
            &[b"a\x1b[1", b";2H"],
            "Text([97]) Escape | Csi([49, 59, 50], 72) |",
        ),
        (&[b"\x1b]0;t\x1a"], "Escape |"),
    ] {
        assert_eq!(items(reads), want, "{reads:?}");
    }
}

/// A CSI's parameters are taken a run at a time, so however reads cut it,
/// one is kept whole up to [`MAX_CSI`] bytes and cut past it, as when they
/// were taken a byte at a time.
#[test]
fn a_csi_is_kept_or_cut_the_same_however_reads_cut_it() {
    let lengths = [0, 1, MAX_CSI - 1, MAX_CSI, MAX_CSI + 1, 3 * MAX_CSI];
    let body = |n: usize| -> Vec<u8> { b"12;3 ".iter().copied().cycle().take(n).collect() };
    let mut stream = Vec::new();
    let mut want = Vec::new();
    for n in lengths {
        stream.extend_from_slice(b"a\x1b[");
        stream.extend(body(n));
        stream.extend_from_slice(b"mb");
        want.push(if n <= MAX_CSI {
            format!("{:?}", Item::Csi(&body(n), b'm'))
        } else {
            format!("{:?}", Item::Cut("CSI over its limit"))
        });
    }
    for step in 1..=stream.len() {
        let mut s = Splitter::default();
        let mut got = Vec::new();
        for read in stream.chunks(step) {
            s.feed(read, &mut |item| {
                if !matches!(item, Item::Text(_) | Item::Escape) {
                    got.push(format!("{item:?}"));
                }
            });
        }
        assert_eq!(got, want, "reads of {step} bytes");
    }
}

#[test]
fn a_flood_never_parts_the_ledger_from_the_terminal() {
    let mut lab = Lab::new();
    lab.feed("\x1b[?1003h");
    let mut flood = b"\x1b[6n".repeat(400);
    flood.extend_from_slice(b"\x1b[?1004h\x1b[?1003l\x1b]12;#fff\x07\x1b]2;late\x07");
    lab.feed(flood);
    let mut t = Terminal::default();
    t.write(&lab.s.terminal);
    t.write(lab.leave().as_bytes());
    assert_eq!(t, Terminal::default());
    assert!(!lab.terminal().contains("late"), "a title is not a mode");
}

/// What a terminal holds that outlives a session: the far side of the
/// ledger. Off and empty stand for how it was before.
#[allow(clippy::struct_excessive_bools)] // One thing set each.
#[derive(Debug, Default, PartialEq, Eq)]
struct Terminal {
    modes: BTreeSet<u16>,
    flags: Vec<u16>,
    base: u16,
    keypad: bool,
    other_keys: bool,
    shape: bool,
    colour: bool,
    titles: i32,
    pointer: bool,
    state: bool,
    unclosed: bool,
}

impl Terminal {
    /// Reads bytes meant for the terminal; any form but Tiles' own fails.
    fn write(&mut self, bytes: &[u8]) {
        let mut s = Splitter::default();
        s.feed(bytes, &mut |item| self.item(item));
        // Nothing half written: what is inside a sequence swallows this.
        let mut whole = false;
        s.feed(b"\x1a.", &mut |item| whole |= item == Item::Text(b"\x1a."));
        self.unclosed |= !whole;
    }

    fn item(&mut self, item: Item<'_>) {
        let nums = |b: &[u8]| -> Vec<u16> {
            let text = String::from_utf8(b.to_vec()).unwrap();
            text.split(';').map(|n| n.parse().unwrap()).collect()
        };
        match item {
            Item::Text(b"\x07") | Item::Csi(b"", b'm') => {}
            Item::Csi([b'?', n @ ..], end @ (b'h' | b'l')) => {
                let [n] = nums(n)[..] else { panic!("{item:?}") };
                let ours = [2026, 2027, 25, 7, 1049].contains(&n);
                assert!(ours || mirror::MIRRORED.contains(&n), "{item:?}");
                // On before: 1007, and 25 and 7 as every terminal has them.
                let on = (end == b'h') != [1007, 2027, 25, 7].contains(&n);
                if on {
                    self.modes.insert(n);
                } else {
                    self.modes.remove(&n);
                }
                self.shape |= n == 12;
            }
            Item::Csi(b"", b'u') => panic!("a cursor restored"),
            Item::Csi([b'>', n @ ..], b'u') => self.flags.push(nums(n)[0]),
            Item::Csi([b'<', n @ ..], b'u') => {
                let left = self.flags.len().checked_sub(usize::from(nums(n)[0]));
                self.flags.truncate(left.expect("popped the shell's flags"));
            }
            Item::Csi([b'=', n @ ..], b'u') => {
                let n = nums(n);
                let slot = self.flags.last_mut().unwrap_or(&mut self.base);
                match n[1] {
                    1 => *slot = n[0],
                    2 => *slot |= n[0],
                    3 => *slot &= !n[0],
                    _ => panic!("{item:?}"),
                }
            }
            Item::Csi(b">4", b'm') => self.other_keys = false,
            Item::Csi([b'>', n @ ..], b'm') => self.other_keys = nums(n)[1] != 0,
            Item::Csi([n @ b'0'..=b'6', b' '], b'q') => self.shape = *n != b'0',
            Item::Csi(b"22;0", b't') => self.titles += 1,
            Item::Csi(b"23;0", b't') => self.titles -= 1,
            Item::Esc(None, end @ (b'=' | b'>')) => self.keypad = end == b'=',
            Item::String(Str::Osc, b"112", false) => self.colour = false,
            Item::String(Str::Osc, body, false) => {
                let text = std::str::from_utf8(body).unwrap();
                assert!(!text.chars().any(char::is_control), "{text:?}");
                let (code, rest) = text.split_once(';').unwrap();
                match code {
                    "12" => {
                        self.colour = true;
                        assert!(rest.len() == 7 && rest.starts_with('#'), "{text:?}");
                    }
                    "0" | "1" | "2" | "9" | "99" => {
                        assert!(rest.len() <= MAX_TITLE + 80, "{text:?}");
                    }
                    "22" => {
                        self.pointer = !rest.is_empty();
                        let known = mirror::POINTERS.contains(&rest);
                        assert!(known || rest.is_empty(), "{text:?}");
                    }
                    "7501" => {
                        let state = rest.strip_prefix("state=").unwrap();
                        let state = state.split(':').next().unwrap();
                        assert!(mirror::STATES.contains(&state), "{text:?}");
                        self.state = state != "clear";
                    }
                    "777" => assert!(rest.starts_with("notify;"), "{text:?}"),
                    "52" => assert!(rest.starts_with("c;") && rest.len() > 2, "{text:?}"),
                    _ => panic!("{text:?}"),
                }
            }
            _ => panic!("{item:?} reached the terminal"),
        }
    }
}

/// A small generator with a fixed seed, so a failure repeats.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n.max(1) as u64).unwrap()
    }
}

impl Terminal {
    /// What is on, by name: nothing, at the end of a session.
    fn on(&self) -> Vec<String> {
        let mut on: Vec<String> = self.modes.iter().map(|n| format!("mode {n}")).collect();
        let flags = [
            (!self.flags.is_empty(), "keyboard flags"),
            (self.base != 0, "keyboard base"),
            (self.keypad, "keypad"),
            (self.other_keys, "modifyOtherKeys"),
            (self.shape, "cursor shape"),
            (self.colour, "cursor colour"),
            (self.titles != 0, "title stack"),
            (self.pointer, "pointer shape"),
            (self.state, "agent state"),
            (self.unclosed, "a sequence not closed"),
        ];
        on.extend(flags.iter().filter(|f| f.0).map(|f| f.1.to_string()));
        on
    }
}

/// Runs one session of `reads`, each `None` taking or giving Tiles' own
/// mouse; every byte for the terminal must be of the closed set. Returns
/// what was on just before the end, and what is left on after it.
fn session(reads: &[Option<Vec<u8>>]) -> (Vec<String>, Vec<String>) {
    session_with(reads, false)
}

/// [`session`], Tiles' own mouse asking motion and focus too when `hover`
/// (ADR-173).
fn session_with(reads: &[Option<Vec<u8>>], hover: bool) -> (Vec<String>, Vec<String>) {
    let mut lab = Lab::new();
    lab.r.ledger.hover(hover);
    let mut t = Terminal::default();
    t.write(&mirror::enter(&lab.r.facts));
    let mut want = false;
    for read in reads {
        if let Some(bytes) = read {
            lab.feed(bytes);
        } else {
            want = !want;
            let mouse = lab.r.ledger.own_mouse(want);
            t.write(&mouse);
        }
        let sent = std::mem::take(&mut lab.s.terminal);
        t.write(&sent);
        // Every answer is whole and of its own closed set, too.
        Splitter::default().feed(&std::mem::take(&mut lab.s.agent), &mut |item| {
            let ok = match item {
                Item::Csi(body, b'R' | b'n' | b'c' | b'u' | b'y' | b't') => body
                    .iter()
                    .all(|b| b.is_ascii_digit() || b";?>$".contains(b)),
                Item::String(Str::Dcs, body, false) => {
                    body.starts_with(b">|kitty") || body == b"0+r" || body == b"0$r"
                }
                Item::String(Str::Osc, body, _) => ["4;", "10;", "11;", "12;", "99;i=opentui"]
                    .iter()
                    .any(|p| body.starts_with(p.as_bytes())),
                _ => false,
            };
            assert!(ok, "{item:?} reached the agent");
        });
        // Nothing the memory terminal would answer or keep reaches it.
        let drawn = std::mem::take(&mut lab.s.drawn);
        Splitter::default().feed(&drawn, &mut |item| {
            assert!(!matches!(item, Item::String(..) | Item::Cut(_)), "{item:?}");
        });
        lab.s.now.cursor = (0, 0);
    }
    let before = t.on();
    t.write(lab.leave().as_bytes());
    t.write(mirror::give_back());
    assert!(lab.r.ledger.is_empty(), "{:?}", lab.r.ledger);
    (before, t.on())
}

/// A stream of table rows, their counterparts, cut pieces and raw bytes.
fn stream(dice: &mut Dice) -> Vec<Option<Vec<u8>>> {
    const EXTRA: &[&str] = &[
        "\x1b[?9h",
        "\x1b[?1000l",
        "\x1b[?1006l",
        "\x1b[?1007h",
        "\x1b[?12l",
        "\x1b[<1u",
        "\x1b[<99u",
        "\x1b[=0u",
        "\x1b[=5;2u",
        "\x1b[=9;3u",
        "\x1b[0 q",
        "\x1b>",
        "\x1b[>4;0m",
        "\x1b[>4m",
        "\x1b[23;0t",
        "\x1b]112\x07",
        "\x1b]12;default\x07",
        "\x1b]22;\x07",
        "\x1b]7501;state=clear\x07",
        "\x1b[?2027l",
        "\x1b[?2027h",
        "\x1bc",
        "text",
        "\x07",
        "\x1b",
        "\x1b[?10",
        "\x1b]12;",
        "\x1b]0;",
        "\x18",
        "\x1b\\",
        "\u{9b}",
        "界",
        "\x1b[?1003;1004;9999;2027h",
        "\x1b[99;98;97m",
        "\x1b[?7l",
        "\x1b[?7h",
        "\x0e",
        "\x0f",
    ];
    let mut reads = Vec::new();
    for _ in 0..dice.roll(60) {
        reads.push(match dice.roll(9) {
            0 => None,
            1 => {
                let n = dice.roll(20);
                Some(
                    (0..n)
                        .map(|_| u8::try_from(dice.roll(256)).unwrap())
                        .collect(),
                )
            }
            2 => {
                // A row with a byte changed, or cut short.
                let mut row = TABLE[dice.roll(TABLE.len())].2.as_bytes().to_vec();
                let at = dice.roll(row.len());
                if dice.roll(2) == 0 {
                    row.truncate(at);
                } else {
                    row[at] = u8::try_from(dice.roll(256)).unwrap();
                }
                Some(row)
            }
            3..=5 => Some(EXTRA[dice.roll(EXTRA.len())].into()),
            _ => Some(TABLE[dice.roll(TABLE.len())].2.into()),
        });
    }
    reads
}

#[test]
fn leave_after_any_stream_leaves_nothing_on_and_every_byte_is_of_the_closed_set() {
    // 60,000 takes minutes unoptimized; the suite runs a slice of them.
    let streams = std::env::var("TILES_ROUTER_STREAMS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1500u64);
    let (mut was, mut left) = (BTreeMap::new(), BTreeMap::new());
    for seed in 1..=streams {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (before, after) = session_with(&stream(&mut dice), seed % 2 == 1);
        for (tally, on) in [(&mut was, before), (&mut left, after)] {
            for name in on {
                *tally.entry(name).or_insert(0u64) += 1;
            }
        }
    }
    println!("{streams} streams; on before the end: {was:?}; left on: {left:?}");
    // Every part of the ledger was put to use, or the rest proves nothing.
    for n in mirror::MIRRORED {
        assert!(was.contains_key(&format!("mode {n}")), "{n} never on");
    }
    for part in [
        "mode 2027",
        "keyboard flags",
        "keyboard base",
        "keypad",
        "modifyOtherKeys",
        "cursor shape",
        "cursor colour",
        "title stack",
        "pointer shape",
        "agent state",
    ] {
        assert!(was.contains_key(part), "{part} never on");
    }
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_fuzz_corpora_and_fixtures_stay_in_the_closed_set() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = 0;
    let mut dirs = vec![root.join("fixtures"), root.join("fuzz/corpus")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            files += 1;
            let bytes = std::fs::read(&path).unwrap();
            // As the fuzzer cuts it, whole, and a byte at a time.
            let cut = bytes
                .split(|b| *b == 0xff)
                .map(|c| Some(c.to_vec()))
                .collect();
            let single = bytes.iter().take(20_000).map(|b| Some(vec![*b])).collect();
            for reads in [cut, vec![Some(bytes.clone())], single] {
                let (_, left) = session(&reads);
                assert!(left.is_empty(), "{path:?}: {left:?}");
            }
        }
    }
    assert!(files >= 8, "{files} files");
}

#[test]
fn no_hostile_sequence_reaches_the_terminal() {
    let hostile: [&[u8]; 12] = [
        b"\x1b_Ga=T,f=100,t=f,i=1;L2V0Yy9wYXNzd2Q=\x1b\\",
        b"\x1b]1337;File=inline=1:AAAA\x07",
        b"\x1b]4;1;#ff0000\x07",
        b"\x1b]10;#ff0000\x07\x1b]104\x07\x1b]110\x07\x1b]111\x07",
        b"\x1b]0;a\x1b[2J\x07",
        b"\x1b[21t\x1b[8;1;1t\x1b[5i\x1b[3t",
        b"\x1bP1;2;3q#0;2;0;0;0\x1b\\",
        b"\x1bPtmux;\x1b\x1b]52;c;?\x07\x1b\\",
        b"\x1b]2;x\x18\x1b[5i",
        b"\x1b[?1047;2048;5;3h\x1b[?1049s\x1b[?1049r",
        b"\x9b2J\x9d0;x\x07\x90q\x9c",
        b"\x1b]7;file:///etc\x07\x1b]133;A\x07\x1b[!p\x1b#8\x1b]22;hand\x07\x1b]5522;x\x07",
    ];
    for bytes in hostile {
        let mut lab = Lab::new();
        lab.feed(bytes);
        let sent = lab.terminal();
        assert!(
            sent.is_empty() || sent == "\x07",
            "{bytes:?} wrote {sent:?}"
        );
        assert_eq!(lab.agent(), "", "{bytes:?}");
        assert!(lab.r.ledger.is_empty(), "{bytes:?}");
        // No string sequence reaches the memory terminal either.
        assert!(!lab.drawn().contains("\x1b]") && !lab.drawn().contains("\x1b_"));
    }
    // The repository's own corpus, as text, titles and notifications.
    let corpus = include_str!("../../../../fixtures/hostile/text.json");
    let corpus: serde_json::Value = serde_json::from_str(corpus).unwrap();
    for entry in corpus["entries"].as_array().unwrap() {
        let entry = entry.as_str().unwrap();
        for wrap in [
            "",
            "\x1b]0;",
            "\x1b]9;",
            "\x1b]99;;",
            "\x1b]777;notify;",
            "\x1b]12;",
            "\x1b]52;c;",
        ] {
            let mut lab = Lab::new();
            lab.feed(format!("{wrap}{entry}\x1b\\"));
            let mut t = Terminal::default();
            t.write(&lab.s.terminal);
            t.write(lab.leave().as_bytes());
            assert_eq!(t, Terminal::default(), "{wrap:?}{entry:?}");
            let sent = lab.terminal();
            assert!(
                !sent.contains(['\u{202e}', '\u{2066}', '\u{9b}', '\u{9d}']),
                "{sent:?}"
            );
        }
    }
}

#[test]
fn the_line_drawing_set_is_whole() {
    assert_eq!(LINES.len(), 0x7e - 0x5f + 1);
}

#[test]
fn a_mode_out_of_the_table_is_never_set() {
    let mut l = Ledger::new(&Facts::default());
    for n in 0..u16::MAX {
        if !l.mirrors(n) {
            assert!(l.mode(n, true).is_empty() && l.is_empty(), "{n}");
        }
    }
}

/// The memory terminal's own parser as the host.
struct Model(vt100::Parser);

impl Host for Model {
    fn draw(&mut self, bytes: &[u8]) {
        self.0.process(bytes);
    }
    fn now(&mut self) -> Now {
        let size = self.0.screen().size();
        let (y, x) = self.0.screen().cursor_position();
        Now {
            size,
            // Clamped as `Vt100Memory::place` does.
            cursor: (y, x.min(size.1 - 1)),
            alternate: self.0.screen().alternate_screen(),
            ..Now::default()
        }
    }
    fn answer(&mut self, _: &[u8]) {}
    fn terminal(&mut self, _: &[u8]) {}
    fn update(&mut self, _: bool) {}
}

/// The memory terminal's parser after `bytes`, read whole and one byte a
/// read; both must agree.
fn modelled(bytes: &str) -> vt100::Parser {
    let mut screens = [1, bytes.len().max(1)].map(|step| {
        let mut r = Router::new(facts());
        let mut m = Model(vt100::Parser::new(6, 20, 0));
        for chunk in bytes.as_bytes().chunks(step) {
            r.feed(chunk, &mut m);
        }
        assert!(r.dropped.is_empty(), "{bytes:?}: {:?}", r.dropped);
        m.0
    });
    let [byte, whole] = &screens;
    assert_eq!(
        byte.screen().contents_formatted(),
        whole.screen().contents_formatted(),
        "{bytes:?}"
    );
    std::mem::replace(&mut screens[0], vt100::Parser::new(1, 1, 0))
}

#[test]
fn mode_1047_switches_screens_and_leaves_the_cursor_where_it_is() {
    // xterm: 1047 h uses the alternate screen; 1047 l uses the normal one,
    // clearing the alternate first. Neither saves nor restores the cursor:
    // that is 1048's, and 1049 is the two together.
    let m = modelled("main\x1b[3;5H\x1b[?1047h");
    assert!(m.screen().alternate_screen());
    assert_eq!(m.screen().cursor_position(), (2, 4), "the cursor stays");
    let m = modelled("main\x1b[3;5H\x1b[?1047h\x1b[5;9Halt\x1b[?1047l");
    assert!(!m.screen().alternate_screen());
    assert_eq!(m.screen().contents(), "main");
    assert_eq!(m.screen().cursor_position(), (4, 11), "and on the way back");
    // With other modes in the same sequence, on either side of it.
    let m = modelled("\x1b[3;5H\x1b[?25;1047h\x1b[5;9H\x1b[?1047;25l");
    assert!(!m.screen().alternate_screen() && m.screen().hide_cursor());
    assert_eq!(m.screen().cursor_position(), (4, 8));
    // A mode before 1047 in its sequence is drawn, and drawn first, so the
    // switch reads the screen that mode leaves.
    let m = modelled("\x1b[?25l\x1b[?25;1047h");
    assert!(m.screen().alternate_screen() && !m.screen().hide_cursor());
    let m = modelled("\x1b[3;5H\x1b[?47h\x1b[4;6H\x1b[?1049;1047l");
    assert!(!m.screen().alternate_screen());
    assert_eq!(m.screen().cursor_position(), (0, 0), "1049's restore");
    // The alternate screen is cleared on the way out, and not on the way in.
    for (bytes, alt) in [
        ("\x1b[?1047halt\x1b[?1047l\x1b[?1047h", ""),
        ("\x1b[?1047halt\x1b[?1047l\x1b[?47h", ""),
        ("\x1b[?47halt\x1b[?47l\x1b[?1047h", "alt"),
    ] {
        let m = modelled(bytes);
        assert!(m.screen().alternate_screen());
        assert_eq!(m.screen().contents(), alt, "{bytes:?}");
    }
    // A switch to the screen already shown changes nothing.
    for bytes in [
        "main\x1b[3;5H\x1b[?1047l",
        "\x1b[?1047hmain\x1b[3;5H\x1b[?1047h",
    ] {
        let m = modelled(bytes);
        assert_eq!(m.screen().contents(), "main", "{bytes:?}");
        assert_eq!(m.screen().cursor_position(), (2, 4), "{bytes:?}");
    }
}

#[test]
fn mode_1047_with_origin_mode_lands_where_the_memory_terminal_has_it() {
    // xterm 390 shares one origin mode and one scroll region between its
    // screens, and keeps the cursor's place on the screen across 1047. The
    // memory terminal keeps both per screen and reads the switch's move
    // under those of the screen switched to (see `switched`), so the two can
    // part whenever that screen's origin mode or scroll region is not
    // xterm's one setting, either way. Each row is the bytes, whether it
    // ends on the alternate screen, the model's cursor, and xterm 390's. The
    // rows that part are the limit documented in `switched` in table.rs: a
    // fix there flips their model cursor to xterm's.
    for (bytes, alternate, model, xterm) in [
        // Set on the alternate screen and used on the main one: the model's
        // main screen has origin mode off, so `2;3 H` goes elsewhere there,
        // and the switch back ends in xterm's place all the same.
        (
            "\x1b[?1047h\x1b[3;6r\x1b[?6h\x1b[?1047l\x1b[2;3H\x1b[?1047h",
            true,
            (3, 2),
            (3, 2),
        ),
        // Parts: origin mode turned off on the main screen only.
        (
            "\x1b[?1047h\x1b[3;6r\x1b[?6h\x1b[?1047l\x1b[?6l\x1b[2;3H\x1b[?1047h",
            true,
            (3, 2),
            (1, 2),
        ),
        // Parts: the scroll region reset on the main screen only.
        (
            "\x1b[?1047h\x1b[3;6r\x1b[?6h\x1b[?1047l\x1b[r\x1b[2;3H\x1b[?1047h",
            true,
            (3, 2),
            (1, 2),
        ),
        // Parts: the same on the way back to the main screen.
        (
            "\x1b[3;6r\x1b[?6h\x1b[?1047h\x1b[?6l\x1b[2;3H\x1b[?1047l",
            false,
            (3, 2),
            (1, 2),
        ),
        // Set on the screen left, so the screen switched to has it off.
        (
            "\x1b[3;6r\x1b[?6h\x1b[2;3H\x1b[?1047h",
            true,
            (3, 2),
            (3, 2),
        ),
        // Set on the alternate screen, which keeps it across a visit.
        (
            "\x1b[?1047h\x1b[3;6r\x1b[?6h\x1b[?1047l\x1b[?1047h\x1b[1;1H",
            true,
            (2, 0),
            (2, 0),
        ),
    ] {
        let m = modelled(bytes);
        assert_eq!(m.screen().alternate_screen(), alternate, "{bytes:?}");
        assert_eq!(
            m.screen().cursor_position(),
            model,
            "{bytes:?}, where xterm has {xterm:?}"
        );
    }
}

#[test]
fn with_autowrap_off_a_row_ends_at_the_last_column() {
    // Pi runs its whole session so. A terminal keeps the cursor on the last
    // column and writes each further character over it.
    for (bytes, rows) in [
        ("\x1b[?7labcdefgh", ["abcdh", ""]),
        ("\x1b[?7labcdefgh\r\nnext", ["abcdh", "next"]),
        ("\x1b[?7labcde\x1b[31mf\x1b[0mg", ["abcdg", ""]),
        ("\x1b[?7l────────x", ["────x", ""]),
        ("\x1b[?7labcd\u{754c}", ["abc\u{754c}", ""]),
        ("\x1b[?7labcde\u{301}", ["abcde\u{301}", ""]),
        ("\x1b[?7lab\x1b[9b", ["abbbb", ""]),
        ("\x1b[?7l\x1b(0qqqqqqx", ["────│", ""]),
        // On again, and after a reset, a row wraps.
        ("\x1b[?7labcdefg\x1b[?7h\r\nxxxxxy", ["abcdg", "xxxxx"]),
        ("\x1b[?7l\x1bcabcdefg", ["abcde", "fg"]),
    ] {
        // Whole, and one byte a read.
        for step in [bytes.len(), 1] {
            let mut r = Router::new(facts());
            let mut m = Model(vt100::Parser::new(3, 5, 0));
            for chunk in bytes.as_bytes().chunks(step) {
                r.feed(chunk, &mut m);
            }
            let got: Vec<String> = m.0.screen().rows(0, 5).take(2).collect();
            assert_eq!(got, rows, "{bytes:?} by {step}");
            assert!(r.dropped.is_empty(), "{bytes:?}: {:?}", r.dropped);
        }
    }
    let mut lab = Lab::new();
    lab.feed("\x1b[?7$p\x1b[?7l\x1b[?7$p");
    assert_eq!(lab.agent(), "\x1b[?7;1$y\x1b[?7;2$y");
    // One column, and a wide character that cannot fit it.
    let mut r = Router::new(facts());
    let mut m = Model(vt100::Parser::new(2, 1, 0));
    r.feed("\x1b[?7lab\u{754c}c".as_bytes(), &mut m);
    assert_eq!(m.0.screen().rows(0, 1).collect::<Vec<_>>(), ["c", ""]);
}

#[test]
fn the_probes_dropped_lines_are_applied_or_answered() {
    // (what an agent sent in the probe, terminal, agent, undone by)
    for (ask, terminal, agent, undo) in [
        (
            "\x1b]22;pointer\x1b\\",
            "\x1b]22;pointer\x1b\\",
            "",
            "\x1b]22;\x1b\\",
        ),
        ("\x1b]22;\x07", "\x1b]22;\x1b\\", "", ""),
        (
            "\x1b]7501;state=working:app=codex\x1b\\",
            "\x1b]7501;state=working:app=codex\x1b\\",
            "",
            "\x1b]7501;state=clear\x1b\\",
        ),
        (
            "\x1b]7501;state=clear\x1b\\",
            "\x1b]7501;state=clear\x1b\\",
            "",
            "",
        ),
        (
            "\x1b]99;i=opentui-notifications:p=?;\x1b\\",
            "",
            "\x1b]99;i=opentui-notifications:p=?;p=title,body:u=0,1,2:o=always,unfocused,invisible\x1b\\",
            "",
        ),
        ("\x1b[?1015l", "", "", ""),
        (
            "\x1b]99;o=unfocused;done\x1b\\",
            "\x1b]99;o=unfocused;done\x1b\\",
            "",
            "",
        ),
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(
            (lab.terminal().as_str(), lab.agent().as_str()),
            (terminal, agent),
            "{ask:?}"
        );
        assert_eq!(
            String::from_utf8(lab.r.ledger.undo()).unwrap(),
            undo,
            "{ask:?}"
        );
        assert_eq!(lab.counted(), 0, "{ask:?}");
    }
    // Only the forms above: another word, a stack or a query of a pointer,
    // an app name that is not one, an id an agent chose, a terminal that is
    // not known to have the notifications.
    for ask in [
        "\x1b]22;nosuch\x07",
        "\x1b]22;>pointer\x07",
        "\x1b]22;?\x07",
        "\x1b]22;POINTER\x07",
        "\x1b]7501;?\x07",
        "\x1b]7501;state=other:app=codex\x07",
        "\x1b]7501;state=idle:app=a b\x07",
        "\x1b]7501;app=codex\x07",
        "\x1b]99;i=rm:p=?;\x07",
        "\x1b]99;p=?;\x07",
        "\x1b]1337;Capabilities\x07",
        "\x1b]66;w=1; \x1b\\",
        "\x1b]13;?\x07",
        "\x1b]17;?\x07",
        "\x1b_Ga=d,d=A,q=2\x1b\\",
    ] {
        let mut lab = Lab::new();
        lab.feed(ask);
        assert_eq!(
            (lab.terminal().as_str(), lab.agent().as_str()),
            ("", ""),
            "{ask:?}"
        );
        assert_eq!(lab.counted(), 1, "{ask:?}");
    }
    let mut lab = Lab::with(Facts {
        version: Some("ghostty 1.2".into()),
        ..facts()
    });
    lab.feed("\x1b]99;i=opentui-notifications:p=?;\x1b\\");
    assert_eq!((lab.agent().as_str(), lab.counted()), ("", 1));
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn a_program_reports_its_status_where_the_terminal_reads_it() {
    let rex = || {
        Lab::with(Facts {
            version: Some("Rex 1.4".into()),
            ..facts()
        })
    };
    let mut lab = rex();
    lab.feed("\x1b]7501;?\x1b\\\x1b[c");
    assert_eq!(
        lab.agent(),
        "\x1b]7501;?\x1b\\\x1b[?62;22c",
        "before DA1, as Pi waits for"
    );
    for (ask, sent) in [
        (
            "state=blocked:app=pi:kind=permission",
            "state=blocked:app=pi:kind=permission",
        ),
        ("state=error", "state=error"),
        (
            "state=working:app=pi:msg=aGkbWzJK",
            "state=working:app=pi:msg=aGlbMko=",
        ),
        ("app=pi:state=done", "state=done:app=pi"),
        // A part the protocol may grow is left out; what it is not is refused.
        ("state=idle:new=1", "state=idle"),
        ("state=blocked:kind=shell", ""),
        ("state=other", ""),
        ("state=idle:app=a b", ""),
        ("state=idle:msg=**", ""),
        ("app=pi", ""),
        ("state=idle:state=done", ""),
    ] {
        let mut lab = rex();
        lab.feed(format!("\x1b]7501;{ask}\x1b\\"));
        let want = if sent.is_empty() {
            String::new()
        } else {
            format!("\x1b]7501;{sent}\x1b\\")
        };
        assert_eq!(lab.terminal(), want, "{ask}");
        assert_eq!(lab.counted(), u64::from(sent.is_empty()), "{ask}");
        let undo = String::from_utf8(lab.r.ledger.undo()).unwrap();
        assert_eq!(undo.contains("7501;state=clear"), !sent.is_empty(), "{ask}");
    }
    let long = crate::b64::encode("é".repeat(2000).as_bytes());
    let mut lab = rex();
    lab.feed(format!("\x1b]7501;state=done:msg={long}\x1b\\"));
    assert!(
        (100..500).contains(&lab.s.terminal.len()),
        "{}",
        lab.s.terminal.len()
    );
    // kitty does not say it reads them.
    let mut lab = Lab::new();
    lab.feed("\x1b]7501;?\x1b\\");
    assert_eq!((lab.agent().as_str(), lab.counted()), ("", 1));
}

#[test]
fn a_theme_switch_reaches_the_agent_with_the_new_colours() {
    let mut lab = Lab::new();
    assert!(
        !lab.r.hear(b"\x1b[?997;2n", at(0)),
        "not asked for: not taken"
    );
    lab.feed("\x1b[?2031h");
    assert_eq!(lab.terminal(), "\x1b[?2031h");
    assert!(lab.r.hear(b"\x1b[?997;2n", at(10)));
    let (ask, told) = lab.r.themes(at(10));
    assert_eq!(
        String::from_utf8(ask).unwrap(),
        "\x1b]10;?\x1b\\\x1b]11;?\x1b\\\x1b]12;?\x1b\\\x1b]4;0;?\x1b\\\x1b]4;1;?\x1b\\\x1b]4;15;?\x1b\\\x1b[5n"
    );
    assert_eq!(told, b"", "held until the colours are in");
    for reply in [
        "\x1b]10;rgb:1111/1111/1111\x1b\\",
        "\x1b]11;rgb:fafa/fafa/fafa\x07",
        "\x1b]12;rgb:2222/2222/2222\x1b\\",
        "\x1b]4;0;rgb:3333/3333/3333\x1b\\",
        "\x1b]4;1;rgb:4444/4444/4444\x1b\\",
    ] {
        assert!(lab.r.hear(reply.as_bytes(), at(12)), "{reply:?}");
    }
    assert_eq!(lab.r.themes(at(12)).1, b"");
    assert!(lab.r.hear(b"\x1b[0n", at(13)));
    assert_eq!(lab.r.themes(at(13)).1, b"\x1b[?997;2n");
    assert_eq!(lab.r.due(), None);
    lab.feed("\x1b]11;?\x1b\\\x1b]12;?\x1b\\\x1b]4;1;?\x1b\\\x1b[?996n");
    assert_eq!(
        lab.agent(),
        "\x1b]11;rgb:fafa/fafa/fafa\x1b\\\x1b]12;rgb:2222/2222/2222\x1b\\\x1b]4;1;rgb:4444/4444/4444\x1b\\\x1b[?997;2n"
    );
    // A colour the terminal did not give again is not told as it was.
    lab.feed("\x1b]4;15;?\x1b\\");
    assert!(!lab.agent().contains("4;15;"));
    // And the cursor goes back to what it is now.
    lab.feed("\x1b]12;#fff\x07");
    assert!(lab.leave().contains("\x1b]12;#222222\x1b\\"));
    // Nothing asked: an answer is the person's own program's, not Tiles'.
    assert!(!lab.r.hear(b"\x1b]11;rgb:0/0/0\x07", at(20)));
    assert!(!lab.r.hear(b"\x1b[0n", at(20)));
}

#[test]
fn a_theme_switch_waits_no_longer_than_its_limit() {
    let mut lab = Lab::new();
    lab.feed("\x1b[?2031h\x1b]12;#0a0b0c\x07");
    lab.r.hear(b"\x1b[?997;1n", at(0));
    let (ask, _) = lab.r.themes(at(0));
    assert!(
        !String::from_utf8(ask).unwrap().contains("]12;?"),
        "the cursor is the agent's"
    );
    lab.r.hear(b"\x1b]11;rgb:01/02/03\x07", at(1));
    let due = lab.r.due().unwrap();
    assert_eq!(lab.r.themes(due.saturating_sub(at(1))).1, b"");
    assert_eq!(lab.r.themes(due).1, b"\x1b[?997;1n");
    lab.feed("\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07");
    assert_eq!(
        lab.agent(),
        "\x1b]11;rgb:0101/0202/0303\x07\x1b]12;rgb:0a0a/0b0b/0c0c\x07",
        "an old foreground is not told as new"
    );
    // A late answer is still Tiles' own, and still read.
    assert!(lab.r.hear(b"\x1b]10;rgb:09/09/09\x07", due + at(100)));
    assert!(lab.r.hear(b"\x1b[0n", due + at(101)));
    assert_eq!(lab.r.themes(due + at(101)).1, b"", "told once");
    lab.feed("\x1b]10;?\x07");
    assert!(lab.agent().ends_with("\x1b]10;rgb:0909/0909/0909\x07"));
    // A terminal that never ends its answers is not listened to for ever.
    lab.r.hear(b"\x1b[?997;1n", at(10_000));
    lab.r.themes(at(10_000));
    lab.r.themes(at(10_400));
    assert!(!lab.r.hear(b"\x1b]11;rgb:0/0/0\x07", at(20_000)));
    assert_eq!(lab.r.due(), None);
}

#[test]
fn palette_colours_that_come_late_are_kept_and_asked_for_again() {
    let mut lab = Lab::new();
    lab.feed("\x1b[?2031h");
    lab.r.hear(b"\x1b[?997;2n", at(0));
    let (first, _) = lab.r.themes(at(0));
    lab.r.themes(at(1000));
    lab.feed("\x1b]4;1;?\x07");
    assert_eq!(lab.agent(), "", "the old theme's red is not told");
    lab.r.hear(b"\x1b]4;1;rgb:aa/bb/cc\x07", at(1001));
    lab.feed("\x1b]4;1;?\x07");
    assert_eq!(lab.agent(), "\x1b]4;1;rgb:aaaa/bbbb/cccc\x07");
    lab.r.hear(b"\x1b[0n", at(1002));
    lab.r.hear(b"\x1b[?997;1n", at(2000));
    assert_eq!(lab.r.themes(at(2000)).0, first, "the same colours again");
    // A colour nobody asked for is not kept.
    lab.r.hear(b"\x1b]4;7;rgb:aa/bb/cc\x07", at(2001));
    lab.r.hear(b"\x1b[0n", at(2002));
    lab.feed("\x1b]4;7;?\x07");
    assert!(!lab.agent().contains("4;7;"));
}

#[test]
fn a_second_switch_while_asking_asks_again_and_tells_the_last() {
    let mut lab = Lab::new();
    lab.feed("\x1b[?2031h");
    lab.r.hear(b"\x1b[?997;1n", at(0));
    lab.r.themes(at(0));
    lab.r.hear(b"\x1b[?997;2n", at(1));
    assert_eq!(lab.r.themes(at(1)), (vec![], vec![]));
    lab.r.hear(b"\x1b[0n", at(2));
    let (ask, told) = lab.r.themes(at(2));
    assert!(ask.ends_with(b"\x1b[5n") && told.is_empty());
    lab.r.hear(b"\x1b[0n", at(3));
    assert_eq!(lab.r.themes(at(3)).1, b"\x1b[?997;2n");
    // Off again in between: nothing is told.
    lab.r.hear(b"\x1b[?997;1n", at(4));
    lab.r.themes(at(4));
    lab.feed("\x1b[?2031l");
    lab.r.hear(b"\x1b[0n", at(5));
    assert_eq!(lab.r.themes(at(5)).1, b"");
    // Not a report.
    lab.feed("\x1b[?2031h");
    for not in [
        "\x1b[?997;3n",
        "\x1b[?997n",
        "\x1b[997;1n",
        "\x1b[?997;1;1n",
        "x",
        "",
        "\x1b[?",
    ] {
        assert!(!lab.r.hear(not.as_bytes(), at(6)), "{not:?}");
    }
}

#[test]
fn the_theme_is_answered_from_the_background_when_no_switch_was_seen() {
    for (bg, reply) in [
        (Some((10, 10, 10)), "\x1b[?997;1n"),
        (Some((250, 250, 250)), "\x1b[?997;2n"),
        (None, ""),
    ] {
        let mut lab = Lab::with(Facts {
            colours: [None, bg, None],
            ..facts()
        });
        lab.feed("\x1b[?996n");
        assert_eq!(lab.agent(), reply);
    }
}

#[test]
fn a_count_past_the_screen_is_cut_at_it() {
    // `CSI 65535 @` held the memory terminal for over a second.
    let mut lab = Lab::new();
    for end in ['@', 'P', 'X'] {
        lab.feed(format!("\x1b[65535{end}\x1b[7{end}\x1b[{end}"));
    }
    for end in ['L', 'M', 'S', 'T'] {
        lab.feed(format!("\x1b[65535{end}\x1b[7{end}\x1b[{end}"));
    }
    let want: Vec<String> = [("@PX", 40), ("LMST", 10)]
        .iter()
        .flat_map(|(ends, most)| ends.chars().map(move |end| (end, *most)))
        .map(|(end, most)| format!("\x1b[{most}{end}\x1b[7{end}\x1b[{end}"))
        .collect();
    assert_eq!(lab.drawn(), want.concat());
    // A move goes to the edge by itself, and a place is a place.
    let mut lab = Lab::new();
    lab.feed("\x1b[65535A\x1b[65535;3H");
    assert_eq!(lab.drawn(), "\x1b[65535A\x1b[65535;3H");
}

/// `fixtures/compose/opencode-bare.txt`: `OpenCode` with its startup questions
/// unanswered sends 1,181 glyphs as sized text.
#[test]
fn sized_texts_glyphs_are_drawn() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/compose/opencode-bare.txt"
    );
    let log = super::super::log::from_text(&std::fs::read(path).unwrap()).unwrap();
    let mut lab = Lab::new();
    let mut sent = Vec::new();
    for (_, rec) in super::super::log::read(&log) {
        if let super::super::types::Rec::Out(bytes) = rec {
            sent.extend_from_slice(bytes);
            lab.feed(bytes);
        }
    }
    // A glyph may be cut by the end of a read.
    let sent = String::from_utf8(sent).unwrap();
    assert_eq!(sent.matches("\x1b]66;").count(), 1183);
    let drawn = lab.drawn();
    for glyph in ['⬝', '■', '▀', '█', '·', '▣', '▄', '…', '⚙', '⊙'] {
        let (want, got) = (sent.matches(glyph).count(), drawn.matches(glyph).count());
        assert_eq!(got, want, "{glyph}");
    }
    assert!(!drawn.contains("]66"), "no sequence of it is drawn");
}

#[test]
fn sized_text_is_text_and_a_check_for_it_draws_nothing() {
    for (sent, want) in [
        ("\x1b]66;w=1;▣\x1b\\", "▣"),
        ("\x1b]66;w=1;界\x07", "界"),
        ("\x1b]66;s=2;Big title\x07", "Big title"),
        (
            "\x1b]66;s=2:w=0:n=1:d=2;half; and more\x07",
            "half; and more",
        ),
        ("\x1b]66;;plain\x07", "plain"),
        ("\x1b]66;w=1;e\u{301}\x07", "e\u{301}"),
        // Wider than its text: the rest of its cells are blank.
        ("\x1b]66;w=3;a\x07", "a  "),
        // Cleaned as every text is.
        ("\x1b]66;w=1;a\u{202e}b\u{10EEEE}\u{9b}2J\x07", "ab2J"),
        ("\x1b]66;w=1;a\x08\x0d\x0ab\x07", "ab"),
        // OpenCode asks so whether the cursor moves: it does not.
        ("\x1b]66;w=1; \x1b\\", ""),
        ("\x1b]66;s=2; \x1b\\", ""),
        ("\x1b]66;w=1;\x07", ""),
        ("\x1b]66\x07", ""),
        ("\x1b]66;w=1\x07", ""),
    ] {
        let mut lab = Lab::new();
        lab.feed(sent);
        assert_eq!(lab.drawn(), want, "{sent:?}");
        assert_eq!(
            (lab.terminal(), lab.agent()),
            (String::new(), String::new())
        );
        assert_eq!(lab.counted() > 0, want.is_empty(), "{sent:?}");
    }
    let mut lab = Lab::new();
    lab.feed("\x1b]66;w=99999999999999999999;a\x07");
    assert!(
        lab.drawn().len() < 8,
        "no room is made for a width it cannot have"
    );
    // Whole when it is longer than any other text of a terminal's.
    let long = "x".repeat(4096);
    let mut lab = Lab::new();
    lab.feed(format!("\x1b]66;s=1;{long}\x07"));
    assert_eq!(lab.drawn(), long);
}

/// The whole screen model: the router before the memory terminal.
struct Whole(Vt100Memory, (u16, u16));

impl Host for Whole {
    fn draw(&mut self, bytes: &[u8]) {
        self.0.feed(bytes);
    }
    fn now(&mut self) -> Now {
        let (cursor, alternate) = self.0.place();
        Now {
            size: self.1,
            cursor: (cursor.row, cursor.col),
            cursor_shown: cursor.shown,
            alternate,
        }
    }
    fn answer(&mut self, _: &[u8]) {}
    fn terminal(&mut self, _: &[u8]) {}
    fn update(&mut self, _: bool) {}
}

/// The rows of a 4 by 20 screen model fed `bytes` in reads of `step`.
fn modelled_rows(bytes: &[u8], step: usize) -> Vec<String> {
    let mut r = Router::new(facts());
    let mut w = Whole(Vt100Memory::new(4, 20), (4, 20));
    for chunk in bytes.chunks(step) {
        r.feed(chunk, &mut w);
    }
    let mut g = Grid::default();
    w.0.grid(&mut g);
    g.cells
        .chunks(usize::from(g.cols))
        .map(|row| {
            let line: String = row
                .iter()
                .filter(|c| c.width > 0)
                .map(|c| match c.text.as_str() {
                    "" => " ",
                    t => t,
                })
                .collect();
            line.trim_end().to_string()
        })
        .collect()
}

/// The rows a terminal shows: it decodes UTF-8 before it reads sequences,
/// so a broken character is a U+FFFD wherever it stands. A character after
/// an ESC and its intermediates, or inside a CSI, ends the escape, and any
/// string it was in, and is dropped with it, as xterm 390 and kitty show; a
/// control inside the escape is done in place. `vt100` reads past such a
/// character, so the oracle puts a CAN, which ends all and draws nothing,
/// there.
/// `vt100` draws no U+FFFD, so `¿` stands for it on both sides; a
/// character not yet whole is not drawn.
fn shown(bytes: &[u8]) -> Vec<String> {
    let end = (bytes.len().saturating_sub(3)..bytes.len())
        .find(|&at| {
            std::str::from_utf8(&bytes[at..])
                .is_err_and(|e| e.valid_up_to() == 0 && e.error_len().is_none())
        })
        .unwrap_or(bytes.len());
    let chars: Vec<char> = String::from_utf8_lossy(&bytes[..end]).chars().collect();
    let mut text = String::new();
    let mut at = 0;
    while at < chars.len() {
        if chars[at] == '\x1b' && chars.get(at + 1) == Some(&'[') {
            // So it is inside a CSI, after its parameters and intermediates.
            let inside = |c: &char| {
                (' '..='?').contains(c) || (c.is_ascii_control() && !"\x18\x1a\x1b".contains(*c))
            };
            let after = chars[at + 2..]
                .iter()
                .position(|c| !inside(c))
                .map(|n| at + 2 + n);
            if let Some(char_at) = after.filter(|&n| !chars[n].is_ascii()) {
                text.extend(
                    chars[at + 2..char_at]
                        .iter()
                        .filter(|c| c.is_ascii_control() && **c != '\x7f'),
                );
                text.push('\x18');
                at = char_at + 1;
                continue;
            }
        }
        if chars[at] == '\x1b' {
            // A control inside the escape is done there, and the escape
            // stays open; CAN, SUB and ESC end it.
            let inside = |c: &char| {
                (' '..='/').contains(c) || (c.is_ascii_control() && !"\x18\x1a\x1b".contains(*c))
            };
            let after = chars[at + 1..]
                .iter()
                .position(|c| !inside(c))
                .map(|n| at + 1 + n);
            if let Some(char_at) = after.filter(|&n| !chars[n].is_ascii()) {
                text.extend(
                    chars[at + 1..char_at]
                        .iter()
                        .filter(|c| c.is_ascii_control()),
                );
                text.push('\x18');
                at = char_at + 1;
                continue;
            }
        }
        text.push(chars[at]);
        at += 1;
    }
    let text = text.replace('\u{fffd}', "\u{bf}");
    let mut p = vt100::Parser::new(4, 20, 0);
    p.process(text.as_bytes());
    p.screen()
        .rows(0, 20)
        .map(|r| r.trim_end().to_string())
        .collect()
}

#[test]
fn a_letter_after_a_cancelled_sequence_is_drawn() {
    // A CAN or SUB ends any sequence or string unread, and the letter after
    // it is text, as in xterm.
    for cancel in ["\x18", "\x1a"] {
        for open in [
            "\x1b",
            "\x1b(",
            "\x1b#",
            "\x1b[",
            "\x1b[1",
            "\x1b[?25",
            "\x1b[1$",
            "\x1b]0;t",
            "\x1b]0;t\x1b",
            "\x1bP1$q",
            "\x1bPq#0",
            "\x1b_Gf=1",
            "\x1b^x",
            "\x1bXx",
        ] {
            let bytes = format!("ab{open}{cancel}cd\u{e9}");
            for step in [bytes.len(), 1, 2] {
                let got = modelled_rows(bytes.as_bytes(), step);
                assert_eq!(got, ["abcd\u{e9}", "", "", ""], "{bytes:?} by {step}");
            }
        }
    }
}

#[test]
fn malformed_bytes_leave_the_screen_a_terminal_shows() {
    for (bytes, row) in [
        // A character ends an escape and is dropped with it, as xterm and
        // kitty do: the byte after it is text again.
        ("ab\x1b\u{4e16}7cd".as_bytes(), "ab7cd"),
        ("ab\x1b \u{e9}Fcd".as_bytes(), "abFcd"),
        ("ab\x1b\u{e9}xcd".as_bytes(), "abxcd"),
        (b"ab\x1b\xff7cd", "ab7cd"),
        // A character cut short there ends where its bytes stop.
        (b"ab\x1b\xe4\xb87cd", "ab7cd"),
        (b"ab\x1b\xe4\x1b7cd", "abcd"),
        // A C1 control spelt in UTF-8 is such a character: Tiles never acts
        // on one, as kitty 0.32.2, foot 1.16.2 and xterm #413 show.
        ("ab\x1b\u{9b}7cd".as_bytes(), "ab7cd"),
        ("ab\x1b\u{9b}[5Ccd".as_bytes(), "ab[5Ccd"),
        // So does a character inside a CSI, and the final after it is text.
        (b"ab\x1b[\xb8cd", "abcd"),
        ("ab\x1b[1\u{d6}Zcd".as_bytes(), "abZcd"),
        ("ab\x1b[1\u{4e16}Zcd".as_bytes(), "abZcd"),
        ("ab\x1b[5\u{c3}cd".as_bytes(), "abcd"),
        ("ab\x1b[1 \u{e9}Zcd".as_bytes(), "abZcd"),
        (b"ab\x1b[1\xe4\xb8Zcd", "abZcd"),
        (b"ab\x1b[1\xe4\x1b[5Ccd", "ab     cd"),
        // A character cut by a sequence is one U+FFFD there, and the bytes
        // after it are no part of it.
        (
            b"ab\xe4\x1b]0;t\x07\xb8\x96cd",
            "ab\u{fffd}\u{fffd}\u{fffd}cd",
        ),
        (b"ab\xe4\x1b[m\xb8\x96cd", "ab\u{fffd}\u{fffd}\u{fffd}cd"),
        (b"ab\xe4\x1b#x\xb8\x96cd", "ab\u{fffd}\u{fffd}\u{fffd}cd"),
        (b"ab\xe4\x1b\x18\xb8\x96cd", "ab\u{fffd}\u{fffd}\u{fffd}cd"),
        (b"ab\xe4\x1b]0;unended", "ab\u{fffd}"),
        (b"ab\xe4\x1b[3", "ab\u{fffd}"),
        // So it is by a bell or a shift, which the model leaves out.
        (b"ab\xc3\x07\xa9cd", "ab\u{fffd}\u{fffd}cd"),
        (b"ab\xc3\x0f\xa9cd", "ab\u{fffd}\u{fffd}cd"),
        // With autowrap off, by any byte after it.
        (b"\x1b[?7lab\xc3Zcd", "ab\u{fffd}Zcd"),
        (
            b"\x1b[?7lab\xe4\x1b[m\xb8\x96cd",
            "ab\u{fffd}\u{fffd}\u{fffd}cd",
        ),
        // REP repeats the U+FFFD a broken character is, wherever it ends.
        (b"ab\xe4\x1b[2b", "ab\u{fffd}\u{fffd}\u{fffd}"),
        (b"\x1b[?7lab\xe4\x1b[2b", "ab\u{fffd}\u{fffd}\u{fffd}"),
        (b"ab\xff\x1b[2b", "ab\u{fffd}\u{fffd}\u{fffd}"),
    ] {
        for step in [bytes.len(), 1, 2] {
            let got = modelled_rows(bytes, step);
            assert_eq!(
                got[0],
                row,
                "{:?} by {step}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

#[test]
fn a_character_inside_a_csi_sets_no_mode() {
    // xterm 390 and kitty 0.32.2 refuse a mode change that holds one: the
    // cursor stays shown, and no mouse mode reaches the terminal.
    for bytes in [
        "ab\x1b[?\u{d6}25lcd",
        "ab\x1b[?\u{e9}25lcd",
        "ab\x1b[?25\u{d6}lcd",
    ] {
        let m = modelled(bytes);
        assert!(!m.screen().hide_cursor(), "{bytes:?}");
        assert!(m.screen().contents().starts_with("ab"), "{bytes:?}");
    }
    assert_eq!(
        modelled("ab\x1b[?\u{d6}25lcd").screen().contents(),
        "ab25lcd"
    );
    let mut lab = Lab::new();
    lab.feed(b"\x1b[?1000\xc3\xa9h\x1b[?1006\xe4\xb8\x96h\x1b[?1004\xffh");
    assert_eq!(lab.terminal(), "");
    assert_eq!(lab.drawn(), "hhh");
    assert_eq!(lab.counted(), 0);
}

#[test]
fn rep_after_controls_repeats_the_last_character_drawn() {
    // Tiles' rule, as kitty 0.32.2 shows: REP repeats the last character
    // drawn, however many controls follow it. xterm 390 differs: it ignores
    // a REP right after a control.
    let bytes = "x\u{e9}\x08\x08\x08\x08\x08\x08\x08\x1b[b".as_bytes();
    for step in [bytes.len(), 1, 2] {
        assert_eq!(modelled_rows(bytes, step)[0], "\u{e9}\u{e9}", "by {step}");
    }
}

/// Random streams of controls, sequences cut and cancelled and broken
/// characters give the rows a terminal shows, whole and in small reads. Left out are what `vt100` lacks and the model has: line
/// drawing, `REP` and the moves of `a` and `e`, a highlight `T`, autowrap
/// off; and C1 bytes, which `vt100` reads as controls inside a character.
#[test]
fn random_malformed_streams_give_the_rows_a_terminal_shows() {
    const PIECES: &[&[u8]] = &[
        b"x",
        b"y",
        b"Q",
        b"1",
        b"9",
        b";",
        b":",
        b"?",
        b"$",
        b"#",
        b" ",
        b"m",
        b"H",
        b"J",
        b"K",
        b"C",
        b"G",
        b"@",
        b"\x18",
        b"\x1a",
        b"\x07",
        b"\x08",
        b"\r",
        b"\n",
        b"\x1b",
        b"\x1b[",
        b"\x1b]",
        b"\x1bP",
        b"\x1b_",
        b"\x1b\\",
        b"\x1b[2J",
        b"\x1b[H",
        b"\x1b]0;t",
        b"\x1bP1$q",
        b"\x1b[1;",
        b"\xc3",
        b"\xe4",
        b"\x80",
        b"\xff",
        "\u{e9}".as_bytes(),
        "\u{4e16}".as_bytes(),
    ];
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % n as u64).unwrap()
    };
    for _ in 0..3000 {
        let mut bytes = Vec::new();
        for _ in 0..2 + below(12) {
            bytes.extend_from_slice(PIECES[below(PIECES.len())]);
        }
        let want = shown(&bytes);
        for step in [bytes.len(), 1, 3] {
            let got: Vec<String> = modelled_rows(&bytes, step)
                .iter()
                .map(|r| r.replace('\u{fffd}', "\u{bf}"))
                .collect();
            assert_eq!(got, want, "{bytes:02x?} by {step}");
        }
    }
}
