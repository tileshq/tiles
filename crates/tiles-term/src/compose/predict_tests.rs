//! The layout shown at a block's first row against the one the harness
//! makes of it.

use super::super::facts::Facts;
use super::super::frame::{Block, Card, Look, Show, place, read};

use super::super::log;
use super::super::memory::Vt100Memory;
use super::super::table::{Host, Now, Router};
use super::super::types::{Cell, Frame, Grid, Memory, Rec, Text};
use super::{Colour, Plan, Refuse, plan};
use crate::{block, kitty};

const ID: &str = "c0ffee";
/// A rule across the screen.
const RULE: &str = "────────────────────────────────────────────────────────────";

/// A card of `rows` rows and 56 columns under every id but `ffffff`.
fn cards(rows: u16) -> impl FnMut(&str) -> Option<Card> {
    move |id| {
        let n = u64::from_str_radix(id, 16).ok()?;
        (id != "ffffff").then(|| Card {
            id: kitty::image_id(n),
            cols: 56,
            rows,
        })
    }
}

fn look(grid: &Grid, edge: u16, rows: u16) -> Look {
    read(grid, edge, &mut cards(rows))
}

/// The grid as a frame, its whole blocks drawn.
fn drawn(grid: &Grid, edge: u16, rows: u16) -> Frame {
    place(grid, edge, &mut cards(rows), &mut |b: &Block| {
        if b.ends() {
            Show::Band { step: 0, steps: 0 }
        } else {
            Show::Blank
        }
    })
}

/// A harness's whole screen, drawn again at each row as these do.
#[derive(Clone)]
struct Harness {
    rows: u16,
    /// Rows pinned at the top.
    head: Vec<String>,
    /// The conversation.
    text: Vec<String>,
    /// What stands under the block and moves with it.
    under: Vec<String>,
    /// The rows over the box that never go.
    keep: u16,
    /// The input box and what is under it, pinned at the foot.
    foot: Vec<String>,
    /// Pins its last prompt over the top row, as Codex does.
    pins: bool,
}

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(|s| (*s).to_string()).collect()
}

impl Harness {
    /// Its screen with `typed` rows of a block of `total`.
    fn grid(&self, typed: u16, total: u16) -> Grid {
        let mut all = self.text.clone();
        let mut block = block::lines(ID, total, "", 58);
        block.truncate(usize::from(typed));
        all.extend(block.iter().map(|l| format!("   {l}")));
        all.extend(self.under.clone());
        let rows = usize::from(self.rows);
        let room = rows - self.head.len() - self.foot.len() - usize::from(self.keep);
        let from = all.len().saturating_sub(room);
        let mut screen = self.head.clone();
        screen.extend(all[from..].iter().cloned());
        let prompt = all.iter().rposition(|l| l.starts_with('›'));
        if let Some(p) = prompt.filter(|p| self.pins && p + 2 <= from) {
            screen[0].clone_from(&all[p]);
        }
        screen.resize(rows - self.foot.len(), String::new());
        screen.extend(self.foot.clone());
        let mut memory = Vt100Memory::new(self.rows, 100);
        for (y, line) in screen.iter().enumerate() {
            memory.feed(format!("\x1b[{};1H{line}", y + 1).as_bytes());
        }
        memory.feed(format!("\x1b[{};3H", rows - self.foot.len() + 2).as_bytes());
        let mut grid = Grid::default();
        memory.grid(&mut grid);
        grid
    }
}

/// `OpenCode` as recorded: a status line under the reply, a box with a blank
/// row over it and a hint line under it.
fn opencode(rows: u16, text: &[&str]) -> Harness {
    Harness {
        rows,
        head: Vec::new(),
        text: lines(text),
        under: lines(&["", "     ▣  Build · scripted"]),
        keep: 1,
        pins: false,
        foot: lines(&[
            "  ┃",
            "  ┃",
            "  ┃  Build",
            "  ╹▀▀▀▀▀▀▀",
            "   esc interrupt",
            "",
        ]),
    }
}

/// Pi's: the box right under the conversation.
fn full(rows: u16) -> Harness {
    let mut text = Vec::new();
    for n in 0..rows {
        text.push(format!("  Row {n:03} of the long reply."));
        text.push(String::new());
    }
    text.push("  Here is the chart.".into());
    text.push(String::new());
    Harness {
        rows,
        head: Vec::new(),
        text,
        under: Vec::new(),
        keep: 1,
        pins: false,
        foot: lines(&[RULE, "", RULE, " ~/work"]),
    }
}

/// Every row of the block typed, one at a time: the layout shown at each is
/// the one the harness has at the last.
#[allow(clippy::many_single_char_names)]
fn same_at_every_row(h: &Harness, total: u16) {
    let last = h.grid(total, total);
    let end = drawn(&last, 100, total);
    assert!(!end.bands.is_empty(), "the card is in view at its end");
    let first = h.grid(1, total);
    let p = plan(&first, &look(&first, 100, total), 100).expect("a plan");
    for typed in 1..total {
        let g = h.grid(typed, total);
        let early = p
            .show(&g, &look(&g, 100, total), 100)
            .unwrap_or_else(|e| panic!("row {typed}: {e:?}"));
        let f = drawn(&early.grid, 100, total);
        assert_eq!(f.bands, end.bands, "row {typed}");
        assert!(f.cells == end.cells, "row {typed}: text");
        assert_eq!(early.grid.cursor.row, last.cursor.row, "row {typed}");
        assert_eq!(early.order.len(), usize::from(h.rows));
        let b = end.bands[0];
        assert_eq!(early.row, i32::from(b.row) - i32::from(b.first));
        assert_eq!(early.id, ID);
        // A row is the agent's own where the order says so.
        for (y, from) in (0u16..).zip(&early.order) {
            if let Some(from) = from {
                assert!(early.grid.row(y) == g.row(*from), "row {typed}: {y}");
            }
        }
    }
}

#[test]
fn with_room_for_it_the_block_pushes_the_status_line_down() {
    same_at_every_row(
        &opencode(42, &["", "  chart please", "", "  Here is the chart.", ""]),
        21,
    );
}

#[test]
fn with_some_room_the_status_line_goes_down_and_then_the_text_goes_up() {
    same_at_every_row(
        &opencode(24, &["", "  chart please", "", "  Here is the chart.", ""]),
        21,
    );
    for text in 1..12usize {
        same_at_every_row(&opencode(24, &["  text"].repeat(text)), 9);
    }
}

#[test]
fn with_no_room_the_text_goes_up_and_the_box_stays() {
    for (rows, total) in [(24, 5), (24, 18), (24, 22), (42, 41)] {
        same_at_every_row(&full(rows), total);
        same_at_every_row(&opencode(rows, &["  text"].repeat(90)), total);
    }
}

/// Codex': an empty row of the box in a colour of its own over the prompt.
fn codex(rows: u16, text: usize) -> Harness {
    const TONE: &str = "\x1b[48;2;44;48;51m\x1b[K\x1b[m";
    let mut h = full(rows);
    h.text = lines(&["› chart please", "", "• Here is the chart.", ""]);
    for _ in 0..text {
        h.text.insert(0, "  text".into());
    }
    let input = "\x1b[48;2;44;48;51m› Ask\x1b[K\x1b[m";
    h.foot = vec![TONE.into(), input.into(), TONE.into(), "  model".into()];
    h
}

#[test]
fn codex_is_shown_ahead_while_its_block_s_top_row_stays_in_view() {
    let mut seen = 0;
    for text in 0..12 {
        for total in [4, 9, 16] {
            let h = codex(24, text);
            let g = h.grid(1, total);
            // A prompt on the top row that is one row from going: see pin().
            let p = match plan(&g, &look(&g, 100, total), 100) {
                Err(Refuse::Pin) if text == 0 => continue,
                p => p.expect("a plan"),
            };
            assert!(!p.by_default());
            // Its pinned prompt is not in this harness's screen.
            if p.head.is_none() {
                seen += 1;
                same_at_every_row(&h, total);
            }
        }
    }
    assert!(seen > 5, "{seen}");
}

#[test]
fn a_bullet_before_the_first_row_is_on_no_other_row_of_the_layout_ahead() {
    let mut h = codex(24, 0);
    h.text.truncate(2);
    let bullet = |g: &mut Grid, total: u16| {
        let top = look(g, 100, total);
        let y = top.blocks.iter().find(|b| b.first == 0).map(|b| b.y);
        if let Some(y) = y {
            write(g, y, 0, "•", Colour::Default);
        }
    };
    let total = 9;
    // Codex' block stands two columns in, after its bullet.
    let mut first = h.grid(1, total);
    bullet(&mut first, total);
    let l = look(&first, 100, total);
    assert_eq!(l.blocks.len(), 1, "{:?}", l.blocks);
    let p = plan(&first, &l, 100).expect("a plan");
    let e = p.show(&first, &l, 100).unwrap();
    let dots = e
        .grid
        .cells
        .iter()
        .filter(|c| c.text.as_str() == "•")
        .count();
    assert_eq!(dots, 1, "the bullet stands once");
    assert_eq!(drawn(&e.grid, 100, total).bands.len(), 1);
    assert_eq!(drawn(&e.grid, 100, total).bands[0].rows, total);
}

#[test]
fn claude_is_held_for_its_reply_may_come_with_the_last_row() {
    let mut h = full(24);
    h.foot[1] = "❯ ".into();
    let g = h.grid(1, 9);
    assert_eq!(plan(&g, &look(&g, 100, 9), 100), Err(Refuse::Agent));
}

#[test]
fn opencode_alone_is_shown_ahead_unasked() {
    for (h, want) in [(opencode(24, &["  text"]), true), (full(24), false)] {
        let g = h.grid(1, 9);
        let p = plan(&g, &look(&g, 100, 9), 100).unwrap();
        assert_eq!(p.by_default(), want);
    }
}

#[test]
fn pi_s_early_closing_fence_goes_with_the_block() {
    let mut h = full(24);
    h.text.push(" ```tiles".into());
    h.under = lines(&[" ```"]);
    same_at_every_row(&h, 9);
}

#[test]
fn a_half_typed_row_changes_nothing() {
    let h = opencode(24, &["  Here is the chart.", ""]);
    let first = h.grid(1, 9);
    let p = plan(&first, &look(&first, 100, 9), 100).unwrap();
    let want = p.show(&first, &look(&first, 100, 9), 100).unwrap();
    let mut g = h.grid(3, 9);
    // The harness has made room for a fourth row and typed half of it.
    let token = block::lines(ID, 9, "", 58)[2].clone();
    let y = (0..g.rows).find(|y| g.chars(*y).iter().collect::<String>().contains(&token));
    let y = usize::from(y.unwrap());
    for x in 12..22 {
        g.cells[y * 100 + x] = Cell::default();
    }
    let early = p.show(&g, &look(&g, 100, 9), 100).unwrap();
    assert_eq!(early.grid.cells, want.grid.cells);
}

#[test]
fn what_is_not_sure_is_refused() {
    let first = |h: &Harness, rows: u16, card: u16, edge: u16| -> Result<Plan, Refuse> {
        let g = h.grid(1, rows);
        plan(&g, &look(&g, edge, card), edge)
    };
    let h = opencode(24, &["  Here is the chart.", ""]);
    assert!(first(&h, 9, 9, 100).is_ok());
    assert_eq!(first(&h, 9, 8, 100), Err(Refuse::NoCard), "another height");
    assert_eq!(first(&h, 9, 9, 60), Err(Refuse::Panel));
    assert_eq!(first(&h, 1, 1, 100), Err(Refuse::NoBlock), "whole at once");
    let none = Grid::blank(24, 100);
    assert_eq!(plan(&none, &look(&none, 100, 9), 100), Err(Refuse::NoBlock));
    // Scrolled up.
    let mut g = h.grid(1, 9);
    g.up = 2;
    assert_eq!(plan(&g, &look(&g, 100, 9), 100), Err(Refuse::Scrolled));
    // The first row is not in view.
    let mut cut = full(24);
    cut.text.clear();
    let mut g = cut.grid(9, 9);
    g.cells.drain(..100 * 2);
    g.cells.resize(2400, Cell::default());
    assert!(plan(&g, &look(&g, 100, 9), 100).is_err());
    // The same card above, and another block half typed above.
    for (above, typed, want) in [(ID, 9, Refuse::Copy), ("aa0001", 4, Refuse::Two)] {
        let mut two = opencode(42, &["  text"]);
        let mut block = block::lines(above, 9, "", 58);
        block.truncate(typed);
        two.text.extend(block);
        two.text.push("  and".into());
        assert_eq!(first(&two, 9, 9, 100).unwrap_err(), want);
    }
    // Two stretches of blank rows, a box that follows the text, and a gap
    // that may be the box's own.
    let mut gap = opencode(42, &["  text"]);
    gap.under = lines(&["", "", "", "  status"]);
    assert_eq!(first(&gap, 9, 9, 100), Err(Refuse::Region));
    let mut low = full(24);
    low.foot.extend(lines(&["", "", ""]));
    assert_eq!(first(&low, 9, 9, 100), Err(Refuse::Region));
    // A panel nobody named: its columns are blank and not the page's.
    let mut g = opencode(42, &["  text"]).grid(1, 9);
    for y in 0..42usize {
        for cell in &mut g.cells[y * 100 + 70..(y + 1) * 100] {
            *cell = Cell::blank(super::Colour::Rgb(20, 20, 20));
        }
    }
    let l = look(&g, 100, 9);
    assert_eq!(plan(&g, &l, 100), Err(Refuse::Region));
    let mut two = full(24);
    two.keep = 2;
    assert_eq!(first(&two, 9, 9, 100), Err(Refuse::Region));
}

#[test]
fn a_harness_that_does_something_else_is_refused_at_that_row() {
    let h = opencode(24, &["  Here is the chart.", ""]);
    let g = h.grid(1, 9);
    let p = plan(&g, &look(&g, 100, 9), 100).unwrap();
    let show = |g: &Grid| p.show(g, &look(g, 100, 9), 100).map(|e| e.row);
    assert!(show(&h.grid(4, 9)).is_ok());
    // Another size.
    let mut wide = h.grid(4, 9);
    wide.rows -= 1;
    wide.cells.truncate(2300);
    assert_eq!(show(&wide), Err(Refuse::Resized));
    // The block moved though there was room.
    let mut moved = h.grid(4, 9);
    moved.cells.drain(..100);
    moved.cells.resize(2400, Cell::default());
    assert_eq!(show(&moved), Err(Refuse::Changed));
    // The box grew: the person typed a second line.
    let mut taller = opencode(24, &["  Here is the chart.", ""]);
    taller.foot.insert(1, "  ┃  a second line".into());
    assert_eq!(show(&taller.grid(4, 9)), Err(Refuse::Changed));
    // Gone, whole, scrolled.
    assert_eq!(show(&h.grid(0, 9)), Err(Refuse::NoBlock));
    assert_eq!(show(&h.grid(9, 9)), Err(Refuse::NoBlock));
    let mut up = h.grid(4, 9);
    up.up = 1;
    assert_eq!(show(&up), Err(Refuse::Scrolled));
}

#[test]
fn no_grid_however_broken_is_a_panic() {
    let h = opencode(24, &["  text"]);
    let good = h.grid(2, 9);
    let p = plan(&good, &look(&good, 100, 9), 100).unwrap();
    for (rows, cols) in [
        (0, 0),
        (0, 9),
        (9, 0),
        (1, 30),
        (24, 100),
        (24, 99),
        (3, 100),
    ] {
        for cells in [0, 7, 2400, 9000] {
            let mut g = good.clone();
            (g.rows, g.cols) = (rows, cols);
            g.cells.resize(cells, Cell::default());
            for edge in [0, 1, cols, u16::MAX] {
                let l = look(&g, edge, 9);
                let _ = plan(&g, &l, edge);
                let _ = p.show(&g, &l, edge);
                // A look that is another grid's.
                let _ = p.show(&g, &look(&good, 100, 9), edge);
                let _ = plan(&g, &look(&good, 100, 9), edge);
            }
        }
    }
}

/// What opens over a conversation while a block is typed in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialog {
    /// A permission box in the input box's place, taller than it.
    Permission,
    /// The same, as tall as the box.
    Asked,
    /// A model picker in the middle, in a colour of its own, no border.
    Picker,
    /// A help screen over everything.
    Help,
    /// A session list in the middle, bordered.
    Sessions,
    /// A search line over the top row, the cursor in it.
    Search,
    /// The same in the place of the last line.
    Find,
    /// A bordered notice in the top right corner.
    Notice,
    /// One that has no border and no colour.
    Plain,
    /// One over the last rows of the conversation.
    Low,
    /// A completion list right over the input box.
    Complete,
}

const DIALOGS: [Dialog; 11] = [
    Dialog::Permission,
    Dialog::Asked,
    Dialog::Picker,
    Dialog::Help,
    Dialog::Sessions,
    Dialog::Search,
    Dialog::Find,
    Dialog::Notice,
    Dialog::Plain,
    Dialog::Low,
    Dialog::Complete,
];

/// Writes `text` at `y`, `x` on `bg`.
fn write(grid: &mut Grid, y: u16, x: u16, text: &str, bg: Colour) -> Vec<usize> {
    let at = usize::from(y) * usize::from(grid.cols) + usize::from(x);
    let mut out = Vec::new();
    for c in text.chars() {
        let here = out.len() + at;
        let Some(cell) = grid.cells.get_mut(here) else {
            break;
        };
        *cell = Cell::blank(bg);
        if c != ' ' {
            cell.text = Text::new(&c.to_string());
        }
        out.push(here);
    }
    out
}

/// The harness' screen at `typed` rows with the dialog open, and the cells
/// that are the dialog's.
fn opened(h: &Harness, dialog: Dialog, typed: u16, total: u16) -> (Grid, Vec<usize>) {
    let tone = Colour::Rgb(30, 30, 30);
    let boxes = |taller: bool| {
        let mut other = h.clone();
        let side = if h.foot[0].contains('┃') {
            "  ┃ "
        } else {
            " "
        };
        let ask = format!("{side} Permission required: run this?");
        if taller {
            other.foot.insert(1, ask);
            other
                .foot
                .insert(2, format!("{side} Allow once   Always   Reject"));
        } else {
            other.foot[1] = ask;
        }
        other.grid(typed, total)
    };
    let mut g = h.grid(typed, total);
    let mut cells = Vec::new();
    match dialog {
        Dialog::Permission => g = boxes(true),
        Dialog::Asked => g = boxes(false),
        Dialog::Picker | Dialog::Sessions => {
            let top = g.rows / 2 - 4;
            for n in 0..8 {
                let line = match (dialog, n) {
                    (Dialog::Picker, _) => format!("  model number {n}{:<30}", ""),
                    (_, 0) => format!("╭{}╮", "─".repeat(40)),
                    (_, 7) => format!("╰{}╯", "─".repeat(40)),
                    _ => format!("│ session {n}{:<30}│", ""),
                };
                let bg = if dialog == Dialog::Picker {
                    tone
                } else {
                    Colour::Default
                };
                cells.extend(write(&mut g, top + n, 24, &line, bg));
            }
            (g.cursor.row, g.cursor.col) = (top + 1, 26);
        }
        Dialog::Help => {
            for y in 0..g.rows {
                let line = format!("{:<100}", format!(" help line {y}"));
                cells.extend(write(&mut g, y, 0, &line, Colour::Default));
            }
        }
        Dialog::Search | Dialog::Find => {
            let y = if dialog == Dialog::Search {
                0
            } else {
                g.rows - 1
            };
            cells = write(
                &mut g,
                y,
                0,
                &format!("{:<100}", " Search: w"),
                Colour::Default,
            );
            (g.cursor.row, g.cursor.col) = (y, 10);
        }
        Dialog::Notice => {
            for (n, line) in ["┃              ", "┃  Copied      ", "┃              "]
                .iter()
                .enumerate()
            {
                let y = u16::try_from(n).unwrap() + 1;
                cells.extend(write(&mut g, y, 80, line, tone));
            }
        }
        Dialog::Plain => cells = write(&mut g, 1, 84, "Update ready", Colour::Default),
        Dialog::Low => {
            let y = g.rows - u16::try_from(h.foot.len()).unwrap() - 3;
            for n in 0..2 {
                cells.extend(write(&mut g, y + n, 78, "┃ Saved to disk  ", tone));
            }
        }
        Dialog::Complete => {
            let y = g.rows - u16::try_from(h.foot.len()).unwrap() - 4;
            for n in 0..4 {
                let line = format!("{:<40}", format!("  /command{n}   does it"));
                cells.extend(write(&mut g, y + n, 2, &line, tone));
            }
        }
    }
    (g, cells)
}

/// Whether a layout ahead of a screen with a dialog is right: the card where
/// it will be and every cell of the dialog where the agent has it.
fn stands(early: &super::Early, (g, cells): &(Grid, Vec<usize>), row: i32) -> bool {
    early.row == row && cells.iter().all(|at| early.grid.cells[*at] == g.cells[*at])
}

#[test]
fn a_dialog_over_a_block_being_typed_is_refused_or_changes_nothing() {
    let mut pi = full(24);
    pi.under = lines(&[" ```"]);
    let screens = [
        ("opencode with room", opencode(42, &["  text", ""]), 12),
        (
            "opencode some room",
            opencode(24, &["  text", "", "  more"]),
            14,
        ),
        ("opencode full", opencode(24, &["  text"].repeat(60)), 9),
        ("opencode full 42", opencode(42, &["  text"].repeat(60)), 30),
        ("pi", pi, 9),
        ("codex", codex(24, 0), 9),
    ];
    let mut kept = std::collections::BTreeMap::<String, [u32; 2]>::new();
    for (name, h, total) in &screens {
        let total = *total;
        let end = h.grid(total, total);
        let whole = look(&end, 100, total).blocks[0].clone();
        let row = i32::from(whole.y) - i32::from(whole.first);
        let first = h.grid(1, total);
        let before = plan(&first, &look(&first, 100, total), 100)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for dialog in DIALOGS {
            for typed in 1..total {
                let on = opened(h, dialog, typed, total);
                let l = look(&on.0, 100, total);
                // Open when the block begins, and opening under a plan.
                let at_first = plan(&on.0, &l, 100).and_then(|p| p.show(&on.0, &l, 100));
                // A taller box that stays has the card higher.
                let stays = opened(h, dialog, total, total).0;
                let stays = look(&stays, 100, total)
                    .blocks
                    .first()
                    .map(|b| i32::from(b.y) - i32::from(b.first));
                for (e, row) in [
                    (at_first, stays.unwrap_or(row)),
                    (before.show(&on.0, &l, 100), row),
                ] {
                    let seen = kept.entry(format!("{dialog:?}")).or_default();
                    match e {
                        Ok(e) => {
                            seen[0] += 1;
                            assert!(
                                stands(&e, &on, row),
                                "{name} {dialog:?} at row {typed}: card {} not {row}, or the dialog moved",
                                e.row
                            );
                        }
                        Err(_) => seen[1] += 1,
                    }
                }
            }
        }
    }
    println!("stands, refused: {kept:?}");
}

#[test]
fn codex_s_prompt_is_pinned_over_a_card_cut_at_its_top() {
    // Its whole block is drawn over by the prompt once that has gone.
    let pinned = |typed: u16, total: u16| {
        let h = codex(24, 6);
        let mut g = h.grid(typed, total);
        let at = look(&g, 100, total).blocks[0].clone();
        // The prompt stood four rows over the block's first row.
        let prompt = i32::from(at.y) - i32::from(at.first) - 4;
        if prompt <= -2 {
            write(
                &mut g,
                0,
                0,
                &format!("{:<100}", "› chart please"),
                Colour::Default,
            );
        } else if prompt == -1 {
            write(&mut g, 0, 0, &format!("{:<100}", ""), Colour::Default);
        }
        g
    };
    for total in [16, 20, 22, 30] {
        let first = pinned(1, total);
        let p = match plan(&first, &look(&first, 100, total), 100) {
            Ok(p) => p,
            Err(e) => panic!("{total} rows: {e:?}"),
        };
        let end = drawn(&pinned(total, total), 100, total);
        for typed in 1..total {
            let g = pinned(typed, total);
            let e = p.show(&g, &look(&g, 100, total), 100);
            let e = e.unwrap_or_else(|e| panic!("{total} rows at {typed}: {e:?}"));
            let f = drawn(&e.grid, 100, total);
            assert_eq!(f.bands, end.bands, "{total} rows at {typed}");
            for y in 0..24 {
                assert!(alike(f.row(y), end.row(y)), "{total} at {typed}: row {y}");
            }
        }
    }
}

#[test]
fn codex_is_refused_where_its_pin_can_not_be_told() {
    // A prompt of two lines, and a card cut with no prompt in view.
    let mut two = codex(24, 6);
    two.text[6] = "› chart".into();
    two.text[7] = "  please".into();
    let mut none = codex(24, 6);
    none.text[6] = "  said".into();
    for (h, want) in [(two, Refuse::Pin), (none, Refuse::Clipped)] {
        let g = h.grid(1, 30);
        assert_eq!(plan(&g, &look(&g, 100, 30), 100).unwrap_err(), want);
    }
}

// Random sessions: a harness of one of the known shapes that does, while a
// block is typed, what these do and what they were never seen to do.

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n.max(1) as u64).unwrap_or(0)
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.roll(n) == 0
    }

    fn row(&mut self, n: usize) -> u16 {
        u16::try_from(self.roll(n)).unwrap()
    }
}

fn some_text(dice: &mut Dice) -> String {
    match dice.roll(11) {
        0 | 1 => String::new(),
        2 => "  - a point of the list".into(),
        3 => "    let x = 1;                                   // far".into(),
        4 => "  │ a │ table │ of a reply │".into(),
        5 => "  ```rust".into(),
        6 => "  \x1b[48;2;20;20;20m ┃  a message in a tone\x1b[K\x1b[m".into(),
        7 => "  see [1] and a [t of text".into(),
        _ => format!("  Row {} of the long reply.", dice.roll(900)),
    }
}

fn some_harness(dice: &mut Dice) -> Harness {
    let rows = 18 + dice.row(30);
    let mut h = match dice.roll(3) {
        0 => opencode(rows, &[]),
        1 => codex(rows, 0),
        _ => full(rows),
    };
    let codex = h.foot[1].contains('›');
    h.pins = codex;
    h.text = (0..dice.roll(60)).map(|_| some_text(dice)).collect();
    if codex && !dice.one_in(6) {
        h.text.push("› chart please".into());
        h.text.push(String::new());
    }
    h.text.push("  Here is the chart.".into());
    h.text.push(String::new());
    if h.foot[0] == RULE && dice.one_in(2) {
        h.text.push(" ```tiles".into());
        h.under = lines(&[" ```"]);
    }
    if dice.one_in(8) && h.foot[0] != RULE {
        h.foot.insert(1, "  ┃  a draft of the person".into());
    }
    h
}

/// What else happens in one random session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Nothing,
    Open(Dialog),
    /// The input box grows by a row and stays so.
    Draft,
    /// A line over the block changes.
    Above,
    /// A line over the block goes.
    Gone,
    /// The status line under the block changes its text.
    Status,
    /// Another block begins under this one.
    Second,
}

/// Contradictions of one random session, and whether a plan was shown, its
/// first row refused, or it given up on the way.
#[allow(clippy::many_single_char_names, clippy::too_many_lines)]
fn session(seed: u64, odd: bool) -> (Vec<String>, &'static str) {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut h = some_harness(&mut dice);
    if odd {
        h.keep += 1 + dice.row(2);
    }
    let total = 2 + dice.row(26);
    let event = match dice.roll(12) {
        0..=4 => Event::Nothing,
        5 | 6 => Event::Open(DIALOGS[dice.roll(DIALOGS.len())]),
        7 => Event::Draft,
        8 => Event::Above,
        9 => Event::Gone,
        10 => Event::Status,
        _ => Event::Second,
    };
    let at = 1 + dice.row(usize::from(total));
    let mut out = Vec::new();
    let mut live: Option<(Plan, super::Early)> = None;
    let (mut asked, mut was_open) = (false, false);
    let mut typed = 1;
    let before = h.clone();
    loop {
        let mut dialog = None;
        // At the last row nothing else happens: that no plan can know.
        if typed >= at && typed < total {
            match event {
                Event::Open(d) if typed < at + 3 => dialog = Some(d),
                Event::Draft if h.foot.len() == before.foot.len() => {
                    let row = h.foot[1].clone();
                    h.foot.insert(1, row);
                }
                Event::Above => {
                    let n = h.text.len().saturating_sub(3);
                    h.text[n] = "  changed by the agent".into();
                }
                Event::Gone if h.text.len() == before.text.len() && !h.text[0].starts_with('›') =>
                {
                    h.text.remove(0);
                }
                Event::Status => {
                    if let Some(s) = h.under.last_mut() {
                        s.push('.');
                    }
                }
                Event::Second if h.under.len() == before.under.len() => {
                    h.under.push("   [tile:aa0001 01/09]".into());
                }
                _ => {}
            }
        }
        let (g, cells) = match dialog {
            Some(d) => opened(&h, d, typed, total),
            None => (h.grid(typed, total), Vec::new()),
        };
        let l = look(&g, 100, total);
        let name =
            |what: &str| format!("seed {seed} {event:?} at {at}, {typed} of {total}: {what}");
        if typed >= total {
            // A box that closes in the last row's own update is no plan's.
            let Some((_, first)) = live.as_ref().filter(|_| !was_open) else {
                break;
            };
            let end = drawn(&g, 100, total);
            let early = drawn(&first.grid, 100, total);
            if early.bands != end.bands {
                out.push(name(&format!("{:?} then {:?}", early.bands, end.bands)));
            }
            for y in 0..g.rows {
                let few = early.row(y).iter().zip(end.row(y)).filter(|(a, b)| a != b);
                let own = first.order[usize::from(y)].is_some();
                let spins = own && few.count() <= 30 && event != Event::Nothing;
                if !alike(early.row(y), end.row(y)) && !spins {
                    out.push(name(&format!("row {y} differs")));
                    break;
                }
            }
            return (out, "shown");
        }
        was_open = dialog.is_some();
        match &live {
            None if !asked => {
                asked = true;
                match plan(&g, &l, 100) {
                    Ok(p) => match p.show(&g, &l, 100) {
                        Ok(e) => live = Some((p, e)),
                        Err(_) => out.push(name("its own first row refuses it")),
                    },
                    Err(_) => return (out, "refused"),
                }
            }
            None => {}
            Some((p, first)) => match p.show(&g, &l, 100) {
                Ok(e) => {
                    if e.row != first.row || !stands(&e, &(g, cells), first.row) {
                        out.push(name(&format!(
                            "card {} then {}, or a dialog moved",
                            first.row, e.row
                        )));
                    }
                }
                Err(_) => return (out, "given up"),
            },
        }
        typed = (typed + 1 + dice.row(4)).min(total);
    }
    (out, "refused")
}

#[test]
fn in_random_sessions_no_layout_ahead_is_contradicted() {
    let count = std::env::var("TILES_SESSIONS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(400);
    let mut kinds = std::collections::BTreeMap::<&str, u64>::new();
    let mut bad = Vec::new();
    for seed in 1..=count {
        let (faults, kind) = session(seed, false);
        *kinds.entry(kind).or_default() += 1;
        bad.extend(faults);
    }
    // A harness that keeps more rows over its box than any was seen to: where
    // it has room, one grid does not tell. Counted, not forbidden.
    let odd = (1..=count / 4)
        .map(|s| session(s, true))
        .collect::<Vec<_>>();
    let shown = odd.iter().filter(|(_, k)| *k != "refused").count();
    let wrong = odd.iter().filter(|(f, _)| !f.is_empty()).count();
    println!("{count} sessions: {kinds:?}, {} contradictions", bad.len());
    println!(
        "{} of unknown harnesses: {shown} planned, {wrong} contradicted",
        odd.len()
    );
    assert!(
        bad.is_empty(),
        "{} of them\n{}",
        bad.len(),
        bad[..bad.len().min(12)].join("\n")
    );
    assert!(kinds["shown"] * 8 > count, "{kinds:?}");
}

// The recorded streams. They are not in the repository.

/// A recording's reads with their time; a size as `Err`.
type Reads = Vec<(f64, Result<Vec<u8>, (u16, u16)>)>;

/// A folder with `h.bin`, `h.idx` and `size.log`, or a `.rec` file of
/// `<dcI` records.
fn reads(path: &std::path::Path) -> Reads {
    let mut out: Reads = Vec::new();
    if path.is_dir() {
        let bytes = std::fs::read(path.join("h.bin")).unwrap();
        let text = |n: &str| std::fs::read_to_string(path.join(n)).unwrap();
        let sizes = text("size.log");
        let mut first = sizes.split_whitespace().take(3);
        let mut num = || first.next().unwrap().parse::<f64>().unwrap();
        let t = num();
        let mut size = || format!("{}", num()).parse::<u16>().unwrap();
        out.push((t, Err((size(), size()))));
        for line in text("h.idx").lines() {
            let p: Vec<&str> = line.split(' ').collect();
            let t: f64 = p[0].parse().unwrap();
            if p[1] == "SIZE" {
                let hex = u32::from_str_radix(p[2], 16).unwrap().to_be_bytes();
                let n = |at: usize| u16::from_le_bytes([hex[at], hex[at + 1]]);
                out.push((t, Err((n(0), n(2)))));
                continue;
            }
            let (at, n): (usize, usize) = (p[1].parse().unwrap(), p[2].parse().unwrap());
            out.push((t, Ok(bytes[at..at + n].to_vec())));
        }
    } else if path.extension().is_some_and(|e| e == "log" || e == "txt") {
        let read = std::fs::read(path).unwrap();
        let bytes = log::from_text(&read).unwrap_or(read);
        for (micros, rec) in log::read(&bytes) {
            let t = std::time::Duration::from_micros(micros).as_secs_f64();
            match rec {
                Rec::Out(b) => out.push((t, Ok(b.to_vec()))),
                Rec::Resize { rows, cols } => out.push((t, Err((rows, cols)))),
                _ => {}
            }
        }
        // A log's size is its first record, whenever it was written.
        out.retain(|(_, r)| !matches!(r, Err((0, _) | (_, 0))));
    } else {
        let bytes = std::fs::read(path).unwrap();
        let mut rest = &bytes[..];
        while rest.len() >= 13 {
            let t = f64::from_le_bytes(rest[..8].try_into().unwrap());
            let n = u32::from_le_bytes(rest[9..13].try_into().unwrap()) as usize;
            let data = &rest[13..13 + n];
            let size = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
            match rest[8] {
                b'o' => out.push((t, Ok(data.to_vec()))),
                b'r' => out.push((t, Err((size(0), size(2))))),
                _ => {}
            }
            rest = &rest[13 + n..];
        }
    }
    out
}

/// Takes the title off a block's first row: the recordings are from before
/// a composed block's rows were its tokens alone.
fn untitle(grid: &mut Grid) {
    for y in 0..grid.rows {
        let row = grid.chars(y);
        let first = block::find(&row).into_iter().find(|t| t.row == 1);
        let Some(t) = first else { continue };
        let start = t.col + block::TOKEN_LEN;
        let gap = |x: usize| row[x] == ' ' && row.get(x + 1).is_none_or(|c| *c == ' ');
        let end = (start + 1..row.len()).find(|x| gap(*x));
        let at = usize::from(y) * usize::from(grid.cols);
        for x in start..end.unwrap_or(row.len()) {
            let cell = &mut grid.cells[at + x];
            *cell = Cell::blank(cell.style.bg);
        }
    }
}

/// The grids a recording's frames are made of: one at each update's end,
/// and after a read outside one.
fn grids(reads: &Reads) -> Vec<(f64, Grid)> {
    struct Screen {
        memory: Vt100Memory,
        open: bool,
        out: Vec<Grid>,
    }
    impl Host for Screen {
        fn draw(&mut self, bytes: &[u8]) {
            self.memory.feed(bytes);
        }
        fn now(&mut self) -> Now {
            let (cursor, alternate) = self.memory.place();
            Now {
                size: (24, 80),
                cursor: (cursor.row, cursor.col),
                cursor_shown: cursor.shown,
                alternate,
            }
        }
        fn answer(&mut self, _: &[u8]) {}
        fn terminal(&mut self, _: &[u8]) {}
        fn update(&mut self, on: bool) {
            self.open = on;
            if !on {
                self.snap();
            }
        }
    }
    impl Screen {
        fn snap(&mut self) {
            let mut grid = Grid::default();
            self.memory.grid(&mut grid);
            untitle(&mut grid);
            self.out.push(grid);
        }
    }
    let Some((t0, Err((rows, cols)))) = reads.first() else {
        panic!("a size first")
    };
    let mut router = Router::new(Facts::default());
    let mut screen = Screen {
        memory: Vt100Memory::new(*rows, *cols),
        open: false,
        out: Vec::new(),
    };
    let mut all = Vec::new();
    for (t, read) in &reads[1..] {
        match read {
            Err((rows, cols)) => screen.memory.resize(*rows, *cols),
            Ok(bytes) => {
                router.feed(bytes, &mut screen);
                if !screen.open {
                    screen.snap();
                }
            }
        }
        all.extend(screen.out.drain(..).map(|g| (t - t0, g)));
    }
    all
}

/// Whether two rows look the same: a blank cell has no foreground.
fn alike(a: &[Cell], b: &[Cell]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a == b
                || (a.text.is_blank()
                    && b.text.is_blank()
                    && a.width == b.width
                    && a.style.bg == b.style.bg)
        })
}

/// How many rows the conversation stands higher than the layout ahead had
/// it: the reply's next lines may come with the block's last row.
fn moved_up(first: &super::Early, look: &Look) -> i32 {
    let whole = look.blocks.iter().find(|b| b.ends()).unwrap();
    first.row - (i32::from(whole.y) - i32::from(whole.first))
}

/// How the layout ahead, `first` and its frame, differs from the one the
/// harness made, `end`.
fn against(
    first: &super::Early,
    (early, end): (&Frame, &Frame),
    grid: &Grid,
    look: &Look,
) -> Vec<String> {
    let up = moved_up(first, look);
    let Ok(up) = u16::try_from(up) else {
        return vec![format!("DOWN {up}")];
    };
    let whole = look.blocks.iter().find(|b| b.ends()).unwrap();
    let under = whole.y + whole.count;
    let mut out = Vec::new();
    let row = |y: u16, from: u16| {
        let (a, b) = (early.row(from), end.row(y));
        // The agent's own animation is a few cells, in a row of its own.
        let few = a.iter().zip(b).filter(|(a, b)| a != b).count() <= 12;
        let own = first.order[usize::from(from)].is_some();
        let same = alike(a, b) || (own && few);
        (!same).then(|| {
            format!(
                "ROW {y}: {:.50?} then {:.50?}",
                words(&first.grid, from),
                words(grid, y)
            )
        })
    };
    // To the card's last row all of it, as much higher as the reply took.
    // Codex' pinned prompt stays where it is.
    let pinned = u16::from(first.order.first() == Some(&None) && first.row < 0);
    let pinned = pinned.min(u16::from(alike(early.row(0), end.row(0))));
    out.extend((pinned..under).filter_map(|y| row(y, y + up)));
    // Under it as many new rows, and the rest where it was.
    let new = (under..under + up).filter(|y| {
        let text = words(grid, *y);
        !text.is_empty() && (0..grid.rows).all(|y| words(&first.grid, y) != text)
    });
    if up > 0 && new.count() * 2 < usize::from(up) {
        out.push(format!("UP {up} FOR NOTHING"));
    }
    out.extend((under + up..grid.rows).filter_map(|y| row(y, y)));
    if up == 0 && early.bands != end.bands {
        out.push(format!("BANDS {:?} then {:?}", early.bands, end.bands));
    }
    out
}

fn words(grid: &Grid, y: u16) -> String {
    let row: String = grid.chars(y).iter().collect();
    row.replace('\0', "").trim_end().to_string()
}

/// How many faults the layouts ahead of the session at `path` have.
#[allow(clippy::too_many_lines)]
fn faults_of(path: &std::path::Path) -> usize {
    let mut bad = 0;

    let panel = path.extension().is_some_and(|e| e == "rec")
        || ["opencode", "oc-"]
            .iter()
            .any(|s| path.to_string_lossy().contains(s));
    let (mut plans, mut replies) = (0, 0);
    // The plan, the layout it gave at its first row, and that row.
    let mut live: Option<(Plan, super::Early)> = None;
    let mut refused: Vec<Refuse> = Vec::new();
    let mut steps = 0;
    let all = reads(path);
    if !matches!(all.first(), Some((_, Err(_)))) {
        println!("{path:?}: no size");
        return 0;
    }
    let all = grids(&all);
    let name = format!("{:?}", path.components().next_back().unwrap());
    let total = all.iter().find_map(|(_, g)| {
        let l = read(g, g.cols, &mut |_| None);
        l.blocks.first().map(|b| b.total)
    });
    let Some(total) = total else { return bad };
    let mut was_whole = false;
    for (t, g) in &all {
        let edge = if panel && g.cols > 120 {
            g.cols - 42
        } else {
            g.cols
        };
        let l = look(g, edge, total);
        let whole = l.blocks.iter().any(Block::ends);
        if let Some((p, first)) = &live {
            if whole {
                let (early, end) = (drawn(&first.grid, edge, total), drawn(g, edge, total));
                let faults = against(first, (&early, &end), g, &l);
                bad += faults.len();
                for f in &faults {
                    println!("  {name} {t:.3} {f}");
                }
                let up = moved_up(first, &l);
                replies += usize::from(up > 0);
                println!("  {name} {t:.3} whole, {up} rows up with the reply");
                live = None;
            } else {
                steps += 1;
                match p.show(g, &l, edge) {
                    Ok(e) => {
                        let (a, b) = (drawn(&first.grid, edge, total), drawn(&e.grid, edge, total));
                        if a.bands != b.bands {
                            bad += 1;
                            println!("  {name} {t:.3} MOVED {:?} then {:?}", a.bands, b.bands);
                        }
                    }
                    Err(e) => {
                        bad += 1;
                        println!("  {name} {t:.3} LATE {e:?}");
                        for y in 0..g.rows {
                            println!("     {y:2} {:.60}", words(g, y));
                        }
                        live = None;
                        was_whole = true;
                    }
                }
            }
        } else if !whole && !was_whole {
            match plan(g, &l, edge) {
                Ok(p) => {
                    let Ok(e) = p.show(g, &l, edge) else {
                        bad += 1;
                        println!("  {name} {t:.3} A PLAN ITS OWN FIRST ROW REFUSES");
                        continue;
                    };
                    plans += 1;
                    println!(
                        "  {name} {t:.3} PLAN start {} of {} room {:?} head {}",
                        p.start,
                        p.total,
                        p.room,
                        p.head.is_some()
                    );
                    live = Some((p, e));
                }
                Err(Refuse::NoBlock) => {}
                Err(e) => refused.push(e),
            }
        }
        was_whole = whole || (was_whole && !l.blocks.is_empty());
    }
    refused.dedup();
    let meant = [Refuse::Panel, Refuse::Clipped, Refuse::Agent];
    if plans == 0 && !refused.is_empty() && !refused.iter().any(|r| meant.contains(r)) {
        bad += 1;
        println!("  {name} NO PLAN");
    }
    println!(
        "{name}: {plans} plans, {steps} frames on the way, {replies} with the reply in the last, refused {refused:?}"
    );
    bad
}

#[test]
fn on_the_recorded_fixtures_the_layout_at_the_first_row_is_the_last_one() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/compose");
    let mut logs = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "txt") {
            logs += 1;
            assert_eq!(faults_of(&path), 0, "{path:?}");
        }
    }
    assert!(logs > 0);
}

#[test]
#[ignore = "recordings are not in the repository: TILES_FRAME_REC=<paths, : between>"]
fn on_recorded_streams_the_layout_at_the_first_row_is_the_last_one() {
    let paths = std::env::var("TILES_FRAME_REC").unwrap();
    let bad: usize = paths
        .split(':')
        .map(|p| faults_of(std::path::Path::new(p)))
        .sum();
    assert_eq!(bad, 0);
}
