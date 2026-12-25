//! Placeholders: a window that narrows past a card on the main screen, as a
//! split opening beside it does. Ghostty and kitty rewrap the main screen's
//! rows, the placeholder cells too: each card row longer than the new width
//! goes on over the rows under it, its right part under its left. A harness
//! that does not write its screen again, as an inline one in its scrollback
//! or a quiet one anywhere, leaves those pieces, and every cell still draws
//! its part of the picture: the card shows in strips, out of place (the Mac
//! pass of 23 Dec, G6b).

use std::collections::{HashMap, HashSet};

use super::*;

/// A model terminal that rewraps its main screen when it narrows, and keeps
/// which kitty images it holds.
struct Term {
    cells: vt100::Parser,
    images: HashSet<u32>,
}

impl Term {
    fn new(rows: u16, cols: u16) -> Self {
        Self {
            cells: vt100::Parser::new(rows, cols, 0),
            images: HashSet::new(),
        }
    }

    /// Reads the painter's bytes: the cells, and each image sent (`a=T`,
    /// `a=t`) or deleted (`a=d` by id with no placement named).
    fn process(&mut self, out: &[u8]) {
        self.cells.process(out);
        let text = String::from_utf8_lossy(out);
        for command in text.split("\x1b_G").skip(1) {
            let keys = command.split([';', '\x1b']).next().unwrap_or_default();
            let key = |k: &str| {
                keys.split(',')
                    .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
            };
            let Some(id) = key("i").and_then(|i| i.parse::<u32>().ok()) else {
                continue;
            };
            match (key("a"), key("d"), key("p")) {
                (Some("T" | "t"), ..) => {
                    self.images.insert(id);
                }
                (Some("d"), Some("I"), _) | (Some("d"), Some("i"), None) => {
                    self.images.remove(&id);
                }
                _ => {}
            }
        }
    }

    /// Rewraps to `rows` by `cols` as Ghostty and kitty do on the main
    /// screen: rows it wrapped are put back together, and every line is
    /// written again from column 0, so a line longer than the new width
    /// goes on over the rows under it, rows pushed off the top go to the
    /// scrollback, and the empty rows at the foot are not carried over.
    fn reflow(&mut self, rows: u16, cols: u16) {
        let screen = self.cells.screen();
        let old = screen.size().1;
        let mut lines: Vec<Vec<u8>> = Vec::new();
        let mut joined = false;
        for (y, row) in (0..).zip(screen.rows_formatted(0, old)) {
            match lines.last_mut() {
                Some(line) if joined => line.extend(row),
                _ => lines.push(row),
            }
            joined = screen.row_wrapped(y);
        }
        while lines.last().is_some_and(Vec::is_empty) {
            lines.pop();
        }
        let mut cells = vt100::Parser::new(rows, cols, 0);
        for (n, line) in lines.iter().enumerate() {
            if n > 0 {
                cells.process(b"\x1b[m\r\n");
            }
            cells.process(line);
        }
        self.cells = cells;
    }

    /// Each held image's placeholder cells: screen row and column, card row
    /// and column.
    fn shown(&self) -> HashMap<u32, Vec<(u16, u16, u16, u16)>> {
        let marks: HashMap<char, u16> = kitty::placeholder_rows(1, 1, 200)
            .iter()
            .zip(0..)
            .map(|(row, n)| {
                let mark = row.chars().skip_while(|&c| c != '\u{10EEEE}').nth(1);
                (mark.unwrap(), n)
            })
            .collect();
        let screen = self.cells.screen();
        let (rows, cols) = screen.size();
        let mut shown: HashMap<u32, Vec<_>> = HashMap::new();
        for y in 0..rows {
            for x in 0..cols {
                let Some(cell) = screen.cell(y, x) else {
                    continue;
                };
                let vt100::Color::Rgb(r, g, b) = cell.fgcolor() else {
                    continue;
                };
                let image = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
                let mut chars = cell.contents().chars();
                if chars.next() != Some('\u{10EEEE}') || !self.images.contains(&image) {
                    continue;
                }
                let (Some(row), Some(col)) = (
                    chars.next().and_then(|c| marks.get(&c)),
                    chars.next().and_then(|c| marks.get(&c)),
                ) else {
                    continue;
                };
                shown.entry(image).or_default().push((y, x, *row, *col));
            }
        }
        shown
    }

    /// The held images whose cells do not show their picture in one piece:
    /// some card cell stands at another offset from its screen cell than
    /// the rest.
    fn in_pieces(&self) -> Vec<u32> {
        let mut broken: Vec<u32> = self
            .shown()
            .into_iter()
            .filter(|(_, cells)| {
                let at: HashSet<(i32, i32)> = cells
                    .iter()
                    .map(|&(y, x, r, c)| (i32::from(y) - i32::from(r), i32::from(x) - i32::from(c)))
                    .collect();
                at.len() > 1
            })
            .map(|(image, _)| image)
            .collect();
        broken.sort_unstable();
        broken
    }
}

/// A painter of the main screen, 10 by 40, whose card is `cols` wide, with
/// the model terminal it draws on once the card's block is typed.
fn drawn(cols: u16) -> (Painter<Fake>, Term) {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPlaceholders,
        Fake {
            cols,
            ..Fake::default()
        },
    );
    let mut term = Term::new(10, 40);
    term.process(&p.feed(BLOCK));
    assert_eq!(term.shown()[&FIRST_CARD].len(), usize::from(cols) * 3);
    assert_eq!(term.in_pieces(), [] as [u32; 0], "drawn whole");
    (p, term)
}

/// The resize to `rows` by `cols`, the terminal's own first, then a tick
/// 100 ms on with the harness quiet.
fn resized(p: &mut Painter<Fake>, term: &mut Term, rows: u16, cols: u16) -> Vec<u8> {
    term.reflow(rows, cols);
    let out = [
        p.resize(rows, cols),
        p.tick(p.now + Duration::from_millis(100)),
    ]
    .concat();
    term.process(&out);
    out
}

#[test]
fn a_narrowing_past_a_card_leaves_no_strips_of_it_when_the_harness_is_quiet() {
    // The card is 30 columns wide; the window goes from 40 to 20, as when a
    // split opens beside it. The terminal rewraps each card row into two,
    // its last 10 columns under its first 20, and the harness writes
    // nothing: the painter takes the picture away, so no strip shows.
    let (mut p, mut term) = drawn(30);
    let mut rewrapped = Term {
        cells: vt100::Parser::new(10, 40, 0),
        images: term.images.clone(),
    };
    rewrapped
        .cells
        .process(&term.cells.screen().contents_formatted());
    rewrapped.reflow(10, 20);
    assert_eq!(
        rewrapped.in_pieces(),
        [FIRST_CARD],
        "the model terminal shows the rewrapped card in strips"
    );
    let out = resized(&mut p, &mut term, 10, 20);
    assert_eq!(
        term.in_pieces(),
        [] as [u32; 0],
        "the card shows in strips after the narrowing: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert!(
        contains(&out, &kitty::delete(FIRST_CARD)),
        "the picture is deleted, not left to the harness"
    );
}

#[test]
fn a_card_cut_by_a_narrowing_comes_back_under_a_new_image_where_its_block_is_written() {
    // The harness writes its screen again at the new width: the card goes
    // up again, under an image id of its own, so the strips the terminal
    // keeps in its scrollback, which still name the old id, stay empty.
    let (mut p, mut term) = drawn(30);
    let _ = resized(&mut p, &mut term, 10, 20);
    // Its block, as a harness lays it out 20 columns wide: the title,
    // which no longer fits beside the first token, is left out.
    let again =
        b"\x1b[H\x1b[2J[tile:a1b2c3 01/03]\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let out = p.feed(again);
    term.process(&out);
    assert!(
        !contains(&out, format!("i={FIRST_CARD},").as_bytes()),
        "the old image is not sent again"
    );
    let shown = term.shown();
    let images: Vec<&u32> = shown.keys().collect();
    assert_eq!(images.len(), 1, "one card: {images:?}");
    let image = *images[0];
    assert_ne!(image, FIRST_CARD);
    assert!(
        contains(
            &out,
            format!("a=T,f=100,t=d,q=2,U=1,i={image},c=30,r=3").as_bytes()
        ),
        "the card is sent again under its new id"
    );
    assert_eq!(shown[&image].len(), 20 * 3, "its left 20 columns");
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_narrowing_that_cuts_no_card_keeps_its_picture() {
    // A 20-column card, its title beside it up to column 34, in a window
    // going from 40 to 35: no card row is longer than the new width, its
    // text included, so the picture stays and its cells stand
    // as the terminal left them; the harness's next write draws nothing
    // again, since the model no longer knows where the terminal put them.
    let (mut p, mut term) = drawn(20);
    let out = resized(&mut p, &mut term, 10, 35);
    assert!(
        !contains(&out, b"a=d"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    let out = p.feed(b"\x1b[14t");
    term.process(&out);
    assert!(
        !contains(&out, b"a=T"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert!(
        !contains(
            &out,
            kitty::placeholder_rows(FIRST_CARD, 20, 3)[0].as_bytes()
        ),
        "not drawn again: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(
        term.shown()[&FIRST_CARD].len(),
        20 * 3,
        "the card shows whole"
    );
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_narrowing_while_the_harness_is_on_the_alternate_screen_still_takes_the_main_screens_card() {
    // An inline harness opens a full-screen child: the card stays on the
    // main screen, which the terminal rewraps all the same.
    let (mut p, _) = drawn(30);
    let _ = p.feed(b"\x1b[?1049h\x1b[Hchild");
    let out = [p.resize(10, 20), p.tick(p.now + Duration::from_millis(100))].concat();
    assert!(contains(&out, &kitty::delete(FIRST_CARD)));
    // Back on the main screen, whose rows the terminal rewrapped, the card
    // is not drawn again where its block stood before.
    let out = p.feed(b"\x1b[?1049l\x1b[14t");
    assert!(
        !contains(&out, b"a=T"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn a_card_drawn_only_on_the_alternate_screen_is_left_to_the_harness() {
    // A full-screen harness writes its screen again at every resize, and
    // the alternate screen has no scrollback to keep strips in: the
    // picture stays, to be placed again with no bytes sent.
    let mut p = on_alternate(Route::KittyPlaceholders);
    p.pictures.cols = 30;
    let _ = p.feed(BLOCK);
    let out = [p.resize(10, 20), p.tick(p.now + Duration::from_millis(100))].concat();
    assert!(
        !contains(&out, b"a=d"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn a_harness_write_after_a_narrowing_draws_no_card_where_its_rows_stood() {
    // A 35-column line of the harness on row 0 and a 30-column card on rows
    // 1 to 3 of a 40-column window, which narrows to 20: the terminal
    // rewraps the line onto rows 0 and 1 and the card into strips on rows 2
    // to 7. The harness then asks the size, as one does at a resize: the
    // card is not drawn on rows 1 to 3, over the end of the line, where the
    // block stood before the rewrap.
    const LINE: &str = "harness output, thirty-five columns";
    assert_eq!(LINE.len(), 35);
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPlaceholders,
        Fake {
            cols: 30,
            ..Fake::default()
        },
    );
    let mut term = Term::new(10, 40);
    term.process(&p.feed(&[LINE.as_bytes(), b"\r\n", BLOCK].concat()));
    assert_eq!(term.shown()[&FIRST_CARD].len(), 30 * 3);
    let _ = resized(&mut p, &mut term, 10, 20);
    let tail: String = term.cells.screen().rows(0, 20).nth(1).unwrap();
    assert_eq!(tail, LINE[20..], "the line's end on row 1");
    let out = p.feed(b"\x1b[14t");
    term.process(&out);
    assert!(
        !contains(&out, b"a=T"),
        "no picture goes up: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(term.shown(), HashMap::new(), "no card shows");
    let row: String = term.cells.screen().rows(0, 20).nth(1).unwrap();
    assert_eq!(row, tail, "the line's end stays");
}

/// Each held image's screen rows, in order.
fn rows_of(term: &Term) -> HashMap<u32, Vec<u16>> {
    term.shown()
        .into_iter()
        .map(|(image, cells)| {
            let mut rows: Vec<u16> = cells.iter().map(|&(y, ..)| y).collect();
            rows.sort_unstable();
            rows.dedup();
            (image, rows)
        })
        .collect()
}

#[test]
fn a_card_under_a_rewrapped_dashboard_is_not_drawn_again_where_it_stood() {
    // G6b: a 151-column dashboard on rows 0 to 2 and a 60-column card under
    // it on rows 3 to 5 of a 159-column window, which a split narrows to
    // 79. The terminal rewraps each dashboard row into two, so the card
    // goes down to rows 6 to 8, whole. At the harness's next write the
    // card is not drawn again on rows 3 to 5, over the dashboard's strips,
    // nor is the dashboard sent again.
    let mut p = Painter::new(
        10,
        159,
        Route::KittyPlaceholders,
        Fake {
            cols: 151,
            second_cols: 60,
            ..Fake::default()
        },
    );
    let mut term = Term::new(10, 159);
    let below = b"[tile:b0b0b0 01/03]\r\n[tile:b0b0b0 02/03]\r\n[tile:b0b0b0 03/03]\r\n";
    term.process(&p.feed(&[BLOCK, below.as_slice()].concat()));
    let small = *term.shown().keys().find(|&&i| i != FIRST_CARD).unwrap();
    assert_eq!(rows_of(&term)[&small], [3, 4, 5]);
    let _ = resized(&mut p, &mut term, 10, 79);
    assert_eq!(rows_of(&term)[&small], [6, 7, 8], "the terminal moved it");
    let out = p.feed(b"\x1b[14t");
    term.process(&out);
    assert!(
        !contains(&out, b"a=T"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(
        rows_of(&term),
        HashMap::from([(small, vec![6, 7, 8])]),
        "only the card the terminal moved shows: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_card_under_a_rewrapped_line_is_not_drawn_again_where_it_stood() {
    // A 35-column line on row 0 and a 20-column card on rows 1 to 3 of a
    // 40-column window narrowed to 30: the line rewraps onto rows 0 and 1,
    // and the card, cut by nothing, goes down to rows 2 to 4. At the
    // harness's next write the card is not drawn again on rows 1 to 3, over
    // the line's end.
    const LINE: &str = "harness output, thirty-five columns";
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default());
    let mut term = Term::new(10, 40);
    let block = b"[tile:a1b2c3 01/03]\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    term.process(&p.feed(&[LINE.as_bytes(), b"\r\n", block.as_slice()].concat()));
    let _ = resized(&mut p, &mut term, 10, 30);
    assert_eq!(
        rows_of(&term)[&FIRST_CARD],
        [2, 3, 4],
        "the terminal moved it"
    );
    let out = p.feed(b"\x1b[14t");
    term.process(&out);
    assert_eq!(
        rows_of(&term),
        HashMap::from([(FIRST_CARD, vec![2, 3, 4])]),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
    let row: String = term.cells.screen().rows(0, 30).nth(1).unwrap();
    assert_eq!(row, LINE[30..], "the line's end stays");
}

#[test]
fn a_narrowing_past_the_title_beside_a_card_takes_its_picture() {
    // The 20-column card's title goes on to column 34; at 30 columns the
    // terminal rewraps that row, and the card's rows under it go one row
    // down, apart from its first: the picture goes, so no strip shows.
    let (mut p, mut term) = drawn(20);
    let out = resized(&mut p, &mut term, 10, 30);
    assert!(contains(&out, &kitty::delete(FIRST_CARD)));
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_card_written_while_the_split_was_open_is_not_drawn_again_where_it_stood_once_it_closes() {
    // A 30-column card cut by a split, 40 to 20 columns: its rows rewrap
    // into six, and the harness writes a 20-column card under them. The
    // split closes: the terminal puts the first card's rows back together,
    // and the new card goes up three rows with them. At the harness's next
    // write the new card is not drawn again where it stood.
    let (mut p, mut term) = drawn(30);
    p.pictures.second_cols = 20;
    let _ = resized(&mut p, &mut term, 10, 20);
    let below = b"\x1b[7;1H[tile:b0b0b0 01/03]\r\n[tile:b0b0b0 02/03]\r\n[tile:b0b0b0 03/03]\r\n";
    let out = p.feed(below);
    term.process(&out);
    let small = *term.shown().keys().next().unwrap();
    assert_eq!(rows_of(&term)[&small], [6, 7, 8]);
    let _ = resized(&mut p, &mut term, 10, 40);
    assert_eq!(
        rows_of(&term)[&small],
        [3, 4, 5],
        "the terminal moved it up"
    );
    let out = p.feed(b"\x1b[14t");
    term.process(&out);
    assert_eq!(
        rows_of(&term),
        HashMap::from([(small, vec![3, 4, 5])]),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_card_whose_picture_comes_after_a_change_of_width_waits_for_its_block_written_again() {
    // A 35-column line on row 0 and a 20-column card's block on rows 1 to
    // 3, typed before the card's picture is made. The window narrows from
    // 40 columns to 30, so the terminal rewraps the line onto rows 0 and 1
    // and moves the block down to rows 2 to 4, or widens to 60, which
    // rewraps nothing. The picture comes, and the harness asks the size:
    // the card is drawn nowhere, never on rows 1 to 3 over the line's end,
    // until the harness writes its block again, where it is drawn once and
    // whole.
    const LINE: &str = "harness output, thirty-five columns";
    let block = b"[tile:a1b2c3 01/03]\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    for cols in [30, 60] {
        let mut p = Painter::new(
            10,
            40,
            Route::KittyPlaceholders,
            Fake {
                pending: true,
                ..Fake::default()
            },
        );
        let mut term = Term::new(10, 40);
        term.process(&p.feed(&[LINE.as_bytes(), b"\r\n", block.as_slice()].concat()));
        assert_eq!(
            term.shown(),
            HashMap::new(),
            "{cols} columns: no picture yet"
        );
        let _ = resized(&mut p, &mut term, 10, cols);
        p.pictures.pending = false;
        p.pictures.fresh = vec!["a1b2c3".into()];
        let out = [
            p.tick(p.now + Duration::from_millis(200)),
            p.feed(b"\x1b[14t"),
        ]
        .concat();
        term.process(&out);
        assert_eq!(
            term.shown(),
            HashMap::new(),
            "{cols} columns: drawn where the block stood: {:?}",
            String::from_utf8_lossy(&out)
        );
        let out = p.feed(&[b"\x1b[H\x1b[2J".as_slice(), block.as_slice()].concat());
        term.process(&out);
        assert_eq!(
            rows_of(&term),
            HashMap::from([(FIRST_CARD, vec![0, 1, 2])]),
            "{cols} columns: drawn where its block is written again: {:?}",
            String::from_utf8_lossy(&out)
        );
        assert_eq!(term.shown()[&FIRST_CARD].len(), 20 * 3, "{cols} columns");
        assert_eq!(term.in_pieces(), [] as [u32; 0], "{cols} columns");
    }
}

/// The title on the first row of [`tall_block`]: that row, 56 columns,
/// wraps at 49 ("…rose ever" / "y month") and fits 59.
const TITLE: &str = "Weekly paid signups rose every month";

/// The block of card `a1b2c3`, 23 rows, its title on its first.
fn tall_block() -> Vec<u8> {
    let mut out = String::new();
    for row in 1..=23 {
        let _ = write!(out, "[tile:a1b2c3 {row:02}/23]");
        if row == 1 {
            let _ = write!(out, " {TITLE}");
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// A quiet harness's card, `card` columns by 23 rows, in a window 40 rows
/// by `window` columns, which a split opened beside it narrows to `pane`
/// (the card's picture goes), and its block written again into the pane,
/// as the Mac pass of 24 Dec printed it on a key; with the paint's bytes.
fn written_again(window: u16, card: u16, pane: u16) -> (Painter<Fake>, Term, Vec<u8>) {
    let fake = Fake {
        cols: card,
        rows: 23,
        ..Fake::default()
    };
    let mut p = Painter::new(40, window, Route::KittyPlaceholders, fake);
    let mut term = Term::new(40, window);
    let first = [
        b"stand-in reply\r\n".as_slice(),
        &tall_block(),
        b"after the block\r\n",
    ]
    .concat();
    term.process(&p.feed(&first));
    assert_eq!(term.shown()[&FIRST_CARD].len(), usize::from(card) * 23);
    let out = resized(&mut p, &mut term, 40, pane);
    assert!(
        contains(&out, &kitty::delete(FIRST_CARD)),
        "cut by the split"
    );
    let again = [b"\r\nthe block again:\r\n".as_slice(), &tall_block()].concat();
    let out = p.feed(&again);
    term.process(&out);
    (p, term, out)
}

/// The screen's rows as text: the cells of a held picture as `#`, those of
/// a deleted one blank, as the terminal shows them.
fn screen_text(term: &Term) -> String {
    let held: HashSet<(u16, u16)> = term
        .shown()
        .values()
        .flatten()
        .map(|&(y, x, ..)| (y, x))
        .collect();
    let screen = term.cells.screen();
    let (rows, cols) = screen.size();
    (0..rows)
        .map(|y| {
            let row: String = (0..cols)
                .map(|x| match screen.cell(y, x).map(vt100::Cell::contents) {
                    _ if held.contains(&(y, x)) => '#',
                    Some(c) if !c.starts_with('\u{10EEEE}') => c.chars().next().unwrap_or(' '),
                    _ => ' ',
                })
                .collect();
            row.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The window, card and pane widths of the Mac pass of 24 Dec: a
/// 100-column window, an 82x23 card and a 49-column pane, where the
/// block's first row wraps; a 120-column one, an 88x23 card and a
/// 59-column pane, where it fits.
const PANES: [(u16, u16, u16); 2] = [(100, 82, 49), (120, 88, 59)];

#[test]
fn a_block_written_again_into_a_pane_narrower_than_its_card_keeps_its_title_on_one_row() {
    // The block's first row, longer than the pane, goes on over the row
    // under it; the card's first row is drawn there, over the title's
    // end, so the title shows on one row, cut at the pane's edge, and the
    // card stands whole over its block, its left part as wide as the pane.
    let mut faults = Vec::new();
    for (window, card, pane) in PANES {
        let (_, term, _) = written_again(window, card, pane);
        let text = screen_text(&term);
        let line = format!("[tile:a1b2c3 01/23] {TITLE}");
        if let Some(end) = line.get(usize::from(pane)..)
            && text.lines().any(|row| row.starts_with(end))
        {
            faults.push(format!(
                "{window}: the title wraps, \"{end}\" on a row of its own"
            ));
        }
        let shown = term.shown();
        let mut rows: Vec<u16> = shown
            .values()
            .flatten()
            .map(|&(_, _, row, _)| row + 1)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        if shown.len() != 1 || rows.len() != 23 || !term.in_pieces().is_empty() {
            faults.push(format!(
                "{window}: not one card whole over its block: {} images, card rows {rows:?}",
                shown.len(),
            ));
        } else if shown.values().flatten().count() != usize::from(pane) * 23 {
            faults.push(format!("{window}: the card is not its left {pane} columns"));
        }
        if !faults.is_empty() {
            faults.push(text);
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_card_cut_at_a_narrow_panes_edge_leaves_nothing_once_the_split_closes() {
    // The split closes: the terminal puts the wrapped rows back together
    // and the card's cells move with them. Its picture goes, so the cut
    // card does not stay, and the harness's next write draws it nowhere:
    // it shows again only where the harness writes its block again.
    let mut faults = Vec::new();
    for (window, card, pane) in PANES {
        let (mut p, mut term, _) = written_again(window, card, pane);
        let _ = resized(&mut p, &mut term, 40, window);
        let out = p.feed(b"\x1b[14t");
        term.process(&out);
        if !term.shown().is_empty() || contains(&out, b"a=T") {
            faults.push(format!(
                "{window}: the card cut at {pane} columns stays once the split closes\n{}",
                screen_text(&term)
            ));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_cut_card_deleted_once_the_split_closes_is_no_longer_counted_as_cut() {
    // Its picture is gone, and the card goes up again under a new id: the
    // painter keeps no note that the old id was cut at a pane's edge, so
    // the set of cut pictures holds only pictures that still stand.
    for (window, card, pane) in PANES {
        let (mut p, mut term, _) = written_again(window, card, pane);
        assert_eq!(p.edge_cut.len(), 1, "{window}: cut at {pane} columns");
        let _ = resized(&mut p, &mut term, 40, window);
        let out = p.feed(b"\x1b[14t");
        term.process(&out);
        assert!(term.shown().is_empty(), "{window}: the cut card went");
        assert!(
            p.edge_cut.iter().all(|image| p.wide.contains_key(image)),
            "{window}: cut pictures {:?} that no longer stand",
            p.edge_cut
        );
    }
}
