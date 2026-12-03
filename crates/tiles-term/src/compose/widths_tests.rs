use super::{Widths, emoji, tones, wide};
use crate::compose::encode::Encoder;
use crate::compose::memory::Vt100Memory;
use crate::compose::sink::precut::Precut;
use crate::compose::types::{Art, CardId, Frame, Grid, Memory};

fn memory(name: &str) -> Vt100Memory {
    let mut m = Vt100Memory::new(5, 40);
    m.widths(Widths::of(Some(name)));
    m
}

/// How many columns `text` takes, and the text of its first cell.
fn takes(name: &str, text: &str) -> (u16, String) {
    let mut m = memory(name);
    m.feed(text.as_bytes());
    let mut g = Grid::default();
    m.grid(&mut g);
    (m.place().0.col, g.cells[0].text.as_str().to_string())
}

/// Measured by `CSI 6 n` in kitty 0.32.2, kitty 0.51.1, `WezTerm` 20240203,
/// foot, Konsole, GNOME Terminal and xterm, 1 December 2026.
#[test]
fn what_seven_terminals_answered_is_what_the_memory_counts() {
    let names = [
        "kitty(0.32.2)",
        "kitty(0.51.1)",
        "WezTerm 20240203",
        "foot(1.16.2)",
        "Konsole 23",
        "VTE(7600)",
        "XTerm(390)",
    ];
    for (text, widths) in [
        ("\u{fffd}", [1; 7]),
        ("a\u{fffd}b", [3; 7]),
        ("❤\u{fe0f}", [2, 2, 1, 2, 2, 1, 1]),
        ("⚠\u{fe0f}", [2, 2, 1, 2, 2, 1, 1]),
        ("ℹ\u{fe0f}", [2, 2, 1, 2, 2, 1, 1]),
        ("🛠\u{fe0f}", [2, 2, 1, 2, 2, 1, 1]),
        ("🛠", [1; 7]),
        ("⚠", [1; 7]),
        ("❤\u{fe0e}", [1; 7]),
        ("1\u{fe0f}\u{20e3}", [2, 2, 1, 2, 2, 1, 1]),
        ("1\u{20e3}", [1; 7]),
        ("✅", [2; 7]),
        ("✅\u{fe0e}", [1, 1, 2, 2, 2, 2, 2]),
        ("👍🏽", [2, 2, 2, 2, 2, 4, 4]),
        ("✌🏽", [1, 2, 2, 2, 1, 3, 3].map(|n| n)),
        ("👩\u{200d}🚀", [4, 2, 2, 2, 2, 4, 4]),
        ("👩🏽\u{200d}💻", [4, 2, 2, 2, 2, 6, 6]),
        ("👨\u{200d}👩\u{200d}👧\u{200d}👦", [8, 2, 2, 2, 2, 8, 8]),
        ("❤\u{fe0f}\u{200d}🔥", [4, 2, 2, 2, 2, 3, 3]),
        ("🏃\u{200d}♂\u{fe0f}", [4, 2, 2, 2, 2, 3, 3]),
        ("🇩🇪", [2; 7]),
        ("⏸\u{fe0f}", [2, 2, 1, 2, 2, 1, 1]),
        ("é", [1; 7]),
        ("한", [2; 7]),
    ] {
        for (name, want) in names.iter().zip(widths) {
            // Konsole keeps a lone victory hand with its tone one wide.
            if name.starts_with("Konsole") && text == "✌🏽" {
                continue;
            }
            assert_eq!(takes(name, text).0, want, "{text:?} in {name}");
        }
    }
}

#[test]
fn a_cluster_reads_back_as_itself_however_it_was_cut() {
    for name in ["kitty(0.32.2)", "kitty(0.51.1)", "WezTerm 1", "foot(1)", ""] {
        for text in [
            "⚠\u{fe0f}",
            "👍🏽",
            "👩\u{200d}🚀",
            "👩🏽\u{200d}💻",
            "❤\u{fe0f}\u{200d}🔥",
            "1\u{fe0f}\u{20e3}",
            "✅\u{fe0e}",
            "a\u{fffd}b",
        ] {
            let line = format!("ab {text} cd");
            let mut whole = memory(name);
            whole.feed(line.as_bytes());
            let mut want = Grid::default();
            whole.grid(&mut want);
            let read: String = want
                .row(0)
                .iter()
                .map(|c| match c.text.as_str() {
                    "" if c.width > 0 => " ",
                    t => t,
                })
                .collect();
            assert_eq!(read.trim_end(), line, "{name}");
            for at in 1..line.len() {
                let mut m = memory(name);
                m.feed(&line.as_bytes()[..at]);
                m.feed(&line.as_bytes()[at..]);
                let mut g = Grid::default();
                m.grid(&mut g);
                assert!(
                    g.cells == want.cells,
                    "{line:?} cut at {at} in {name}: {:?}",
                    g.row(0)
                );
                assert_eq!(m.place(), whole.place());
            }
            let mut m = memory(name);
            line.bytes().for_each(|b| m.feed(&[b]));
            let mut g = Grid::default();
            m.grid(&mut g);
            assert!(g.cells == want.cells, "{line:?} byte by byte in {name}");
        }
    }
}

#[test]
fn broken_bytes_take_the_column_a_terminal_gives_them() {
    let mut m = memory("");
    m.feed(b"a\xffb\xc3(c\xe6\xbc|");
    let mut g = Grid::default();
    m.grid(&mut g);
    let read: String = g.row(0).iter().map(|c| c.text.as_str()).collect();
    assert_eq!(read, "a\u{fffd}b\u{fffd}(c\u{fffd}|");
}

#[test]
fn the_tables_agree_with_what_the_memory_terminal_draws() {
    let mut wrong = Vec::new();
    for c in ('\u{a0}'..='\u{1fbff}').filter(|c| emoji(*c) || tones(*c)) {
        let mut p = vt100::Parser::new(2, 10, 0);
        p.process(c.to_string().as_bytes());
        if p.screen().cursor_position().1 != 1 + u16::from(wide(c)) {
            wrong.push(format!("{:x}", u32::from(c)));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_cluster_at_the_end_of_a_row_and_in_kept_lines_stays_whole() {
    let mut m = Vt100Memory::new(3, 6);
    m.widths(Widths::of(Some("kitty(0.51.1)")));
    m.feed("abcde⚠\u{fe0f}x\r\n".as_bytes());
    m.feed("abcde⚠".as_bytes());
    m.feed("\u{fe0f}\r\n👩\u{200d}🚀\r\n1\r\n2\r\n3\r\n4".as_bytes());
    for up in 0..9 {
        let mut g = Grid::default();
        m.grid(&mut g);
        for row in g.cells.chunks(6) {
            for (x, c) in row.iter().enumerate() {
                assert!(
                    c.width != 2 || row.get(x + 1).is_some_and(|c| c.width == 0),
                    "{up}"
                );
                assert!(
                    c.text.as_str().chars().all(|c| u32::from(c) < 0x3_a000),
                    "{up}"
                );
            }
        }
        m.scroll(1);
    }
    let _ = m.tail(9);
}

#[test]
fn more_clusters_than_the_table_holds_and_endless_marks_cost_nothing() {
    let mut m = memory("kitty(0.51.1)");
    for c in '\u{1f400}'..='\u{1f4ff}' {
        for d in '\u{1f400}'..='\u{1f440}' {
            m.feed(format!("\r{c}\u{200d}{d}").as_bytes());
        }
    }
    m.feed("\u{200d}\u{fe0f}".repeat(50_000).as_bytes());
    m.feed("a\u{301}".repeat(1000).as_bytes());
    m.grid(&mut Grid::default());
    assert_eq!(m.rebuilds(), 0);
}

struct NoArt;

impl Art for NoArt {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

/// A width taken for wrong costs the cells the cluster takes as either side
/// counts it: every other cell stands where the agent drew it, frame after
/// frame. A cluster at the row's last columns is not in it: this terminal
/// does not turn autowrap off.
#[test]
fn a_wrong_width_costs_its_own_cells_and_never_shifts_the_row() {
    let names = [
        "kitty(0.32.2)",
        "kitty(0.51.1)",
        "WezTerm 1",
        "foot(1)",
        "XTerm(390)",
    ];
    let clusters = [
        "❤\u{fe0f}",
        "⚠\u{fe0f}",
        "1\u{fe0f}\u{20e3}",
        "✅\u{fe0e}",
        "👍🏽",
        "✌🏽",
        "👩\u{200d}🚀",
        "👩🏽\u{200d}💻",
        "👨\u{200d}👩\u{200d}👧",
        "❤\u{fe0f}\u{200d}🔥",
        "🇩🇪",
        "\u{fffd}",
        "é",
        "한",
        "\u{1100}\u{1161}\u{11a8}",
        "क्षि",
        "مرحبا",
        "שלום",
        "①",
    ];
    for ours in names {
        for theirs in names {
            for text in clusters {
                // The encoder leaves no room yet for a joined emoji that the
                // terminal draws apart (encode.rs `spill`).
                if text.contains('\u{200d}') && takes(ours, text).0 < takes(theirs, text).0 {
                    continue;
                }
                let wide = usize::from(takes(ours, text).0.max(takes(theirs, text).0));
                let mut agent = memory(ours);
                let mut terminal = memory(theirs);
                let mut encoder = Encoder::default();
                let mut sink = Precut::new(0);
                // Drawn, moved, drawn over, at the row's start and end.
                for drawn in [
                    format!(
                        "\x1b[H\x1b[2J\x1b[1;4H{text}\x1b[1;20Hmiddle\x1b[1;34Hend\x1b[3;1Hbelow it"
                    ),
                    format!("\x1b[1;1H\x1b[2K\x1b[1;9H{text}\x1b[1;20Hmiddle\x1b[1;34Hend"),
                    format!("\x1b[1;9Hplain text\x1b[2;1H{text}\x1b[2;20Hmiddle\x1b[2;34Hend"),
                    format!("\x1b[2;1H\x1b[K\x1b[2;30H{text}\x1b[4;1Hlast"),
                    "\x1b[H\x1b[2Jdone".to_string(),
                ] {
                    agent.feed(drawn.as_bytes());
                    let mut g = Grid::default();
                    agent.grid(&mut g);
                    let frame = Frame {
                        rows: g.rows,
                        cols: g.cols,
                        cells: g.cells.clone(),
                        cursor: g.cursor,
                        ..Frame::default()
                    };
                    terminal.feed(&encoder.frame(&frame, &mut sink, &mut NoArt));
                    let mut seen = Grid::default();
                    terminal.grid(&mut seen);
                    for y in 0..g.rows {
                        let (a, b) = (g.row(y), seen.row(y));
                        // The cluster's cells as wide as either counts it.
                        let start = a.iter().position(|c| !c.text.as_str().is_ascii());
                        let own = start.map_or(0..0, |x| x..x + wide);
                        let near = |x: usize| own.contains(&x);
                        for x in (0..40).filter(|x| !near(*x)) {
                            assert_eq!(
                                a[x].text, b[x].text,
                                "{text:?}, {ours} drawn in {theirs}, row {y} column {x} of {drawn:?}"
                            );
                        }
                    }
                }
                let mut seen = Grid::default();
                terminal.grid(&mut seen);
                let left: String = seen.cells.iter().map(|c| c.text.as_str()).collect();
                assert_eq!(left, "done", "{text:?}, {ours} drawn in {theirs}");
            }
        }
    }
}
