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

    /// Narrows to `rows` by `cols` as Ghostty and kitty do on the main
    /// screen: every row is written again from column 0, so a row longer
    /// than the new width goes on over the rows under it, and rows pushed
    /// off the top go to the scrollback.
    fn narrow(&mut self, rows: u16, cols: u16) {
        let old = self.cells.screen().size().1;
        let lines: Vec<Vec<u8>> = self.cells.screen().rows_formatted(0, old).collect();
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
fn narrow(p: &mut Painter<Fake>, term: &mut Term, rows: u16, cols: u16) -> Vec<u8> {
    term.narrow(rows, cols);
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
    rewrapped.narrow(10, 20);
    assert_eq!(
        rewrapped.in_pieces(),
        [FIRST_CARD],
        "the model terminal shows the rewrapped card in strips"
    );
    let out = narrow(&mut p, &mut term, 10, 20);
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
    let _ = narrow(&mut p, &mut term, 10, 20);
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
    // A 20-column card in a window going from 40 to 30: no card row is
    // longer than the new width, so the card stays and is not sent again.
    let (mut p, mut term) = drawn(20);
    let out = narrow(&mut p, &mut term, 10, 30);
    assert!(
        !contains(&out, b"a=d"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    let out = p.feed(b"\x1b[14t");
    assert!(
        !contains(&out, b"a=T"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    assert!(contains(
        &out,
        kitty::placeholder_rows(FIRST_CARD, 20, 3)[0].as_bytes()
    ));
}

#[test]
fn a_narrowing_while_the_harness_is_on_the_alternate_screen_still_takes_the_main_screens_card() {
    // An inline harness opens a full-screen child: the card stays on the
    // main screen, which the terminal rewraps all the same.
    let (mut p, _) = drawn(30);
    let _ = p.feed(b"\x1b[?1049h\x1b[Hchild");
    let out = [p.resize(10, 20), p.tick(p.now + Duration::from_millis(100))].concat();
    assert!(contains(&out, &kitty::delete(FIRST_CARD)));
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

/// The resize back to `rows` by `cols`, as a split closing: Ghostty and kitty
/// put the rows they wrapped back together, so the terminal shows `before`'s
/// cells again; then a tick 100 ms on with the harness quiet.
fn widen(p: &mut Painter<Fake>, term: &mut Term, before: &[u8], rows: u16, cols: u16) -> Vec<u8> {
    term.cells = vt100::Parser::new(rows, cols, 0);
    term.cells.process(before);
    let out = [
        p.resize(rows, cols),
        p.tick(p.now + Duration::from_millis(100)),
    ]
    .concat();
    term.process(&out);
    out
}

#[test]
fn a_card_taken_away_by_a_narrowing_shows_again_when_the_window_widens_back() {
    // The split closes with the harness still quiet: the terminal puts the
    // card's rows back together, and its picture goes up again under the id
    // those cells name, so the card shows whole where it stood.
    let (mut p, mut term) = drawn(30);
    let before = term.cells.screen().contents_formatted();
    let _ = narrow(&mut p, &mut term, 10, 20);
    let out = widen(&mut p, &mut term, &before, 10, 40);
    assert!(
        contains(
            &out,
            format!("a=T,f=100,t=d,q=2,U=1,i={FIRST_CARD},c=30,r=3").as_bytes()
        ),
        "the picture goes up again: {:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(term.shown()[&FIRST_CARD].len(), 30 * 3, "the card is whole");
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
    // A second split takes it away again.
    let out = narrow(&mut p, &mut term, 10, 20);
    assert!(contains(&out, &kitty::delete(FIRST_CARD)));
    assert_eq!(term.in_pieces(), [] as [u32; 0]);
}

#[test]
fn a_widening_short_of_the_card_leaves_its_rows_empty() {
    // 40 to 20 and back only to 25: a row of the card is still longer than
    // the screen, so its picture stays away.
    let (mut p, mut term) = drawn(30);
    let _ = narrow(&mut p, &mut term, 10, 20);
    let out = [p.resize(10, 25), p.tick(p.now + Duration::from_millis(100))].concat();
    assert!(
        !contains(&out, b"a=T"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn a_widening_after_the_card_went_up_again_restores_both_copies() {
    // The harness wrote the block again while the window was narrow, so the
    // card went up under a new id; once the window is wide again the strips
    // the terminal kept, put back together, show the first copy too.
    let (mut p, mut term) = drawn(30);
    let _ = narrow(&mut p, &mut term, 10, 20);
    let again = b"\r\n[tile:a1b2c3 01/03]\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let out = p.feed(again);
    let image = term_images_sent(&out);
    assert_eq!(image.len(), 1);
    assert_ne!(image[0], FIRST_CARD);
    let out = [p.resize(10, 40), p.tick(p.now + Duration::from_millis(100))].concat();
    assert!(contains(
        &out,
        format!("a=T,f=100,t=d,q=2,U=1,i={FIRST_CARD},c=30,r=3").as_bytes()
    ));
    assert!(
        !contains(&out, format!("i={},", image[0]).as_bytes()),
        "the new copy, cut to 20 columns, is not cut by the widening"
    );
}

/// The image ids `out` sends with a virtual placement.
fn term_images_sent(out: &[u8]) -> Vec<u32> {
    let mut term = Term::new(10, 40);
    term.process(out);
    let mut ids: Vec<u32> = term.images.into_iter().collect();
    ids.sort_unstable();
    ids
}

#[test]
fn a_card_drawn_again_after_it_showed_again_changes_under_its_old_id_too() {
    // `tiles theme` after the split closed: the copy the widening brought
    // back names the old id, so the new picture goes there too (ADR-021).
    const DARK: &[u8] = b"\x89PNG whole card, dark";
    let fake = Fake {
        cols: 30,
        ..Fake::default()
    };
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let _ = p.feed(BLOCK);
    let _ = p.tick(Duration::from_millis(50));
    let _ = [p.resize(10, 20), p.tick(Duration::from_millis(100))].concat();
    let back = [p.resize(10, 40), p.tick(Duration::from_millis(150))].concat();
    assert!(contains(&back, &kitty::virtual_png(FIRST_CARD, PNG, 30, 3)));
    p.pictures.png = Some(DARK.to_vec());
    p.pictures.redrawn = vec!["a1b2c3".into()];
    let swap = p.tick(Duration::from_millis(200));
    assert_eq!(
        swap,
        kitty::virtual_png(FIRST_CARD, DARK, 30, 3),
        "{}",
        String::from_utf8_lossy(&swap)
    );
}
