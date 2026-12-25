//! Where each agent's input box stands, from its own screen as recorded.

use super::super::memory::Vt100Memory;
use super::super::table::{Host, Now, Router};
use super::super::types::{Cell, Grid, Memory, Text};
use super::{Refuse, Region, Shape, box_row, region};

/// A screen of `rows` by 40 whose last rows are `foot`, the cursor `up` rows
/// over the last, with `body` at `at`.
fn screen(rows: u16, at: u16, body: &[&str], foot: &[&str], up: u16) -> Grid {
    let mut g = Grid::blank(rows, 40);
    let from = rows - u16::try_from(foot.len()).unwrap();
    let lines = body.iter().zip(at..).chain(foot.iter().zip(from..));
    for (line, y) in lines {
        let row = usize::from(y) * 40;
        for (c, x) in line.chars().zip(0..40) {
            if c != ' ' {
                g.cells[row + x] = Cell {
                    text: Text::new(c.encode_utf8(&mut [0; 4])),
                    ..Cell::default()
                };
            }
        }
    }
    g.cursor.row = rows - 1 - up;
    g
}

const OPENCODE: &[&str] = &[
    "  ┃",
    "  ┃",
    "  ┃",
    "  ┃  Build · scripted loop",
    "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
    "   ⬝⬝⬝⬝⬝■■■  esc interrupt",
    "",
];
const CODEX: &[&str] = &[
    "› Ask Codex to do anything",
    "",
    "  scripted default · ~/work",
    "  ← for agents · ? for shortcuts",
];
const RULE: &str = "────────────────────────────────────────";
const CLAUDE: &[&str] = &[RULE, "❯", RULE, "  ⏵⏵ auto mode on (shift+tab to cycle)"];
const PI: &[&str] = &[
    "── ⠼ Working ───────────────────────────",
    "",
    RULE,
    "~/work",
    "↑20 ↓20 0.4%/100k (auto)",
];
const ROW: &str = "[tile:a1b2c3 01/41] Signups";

#[test]
fn each_agents_foot_is_found_where_it_was_recorded() {
    // The recordings' 42 rows: (foot, gap over it).
    for (shape, foot, up, want) in [
        (Shape::OpenCode, OPENCODE, 5, (35, 1)),
        (Shape::Codex, CODEX, 3, (38, 2)),
        (Shape::Rules, CLAUDE, 2, (38, 1)),
        (Shape::Rules, PI, 3, (37, 1)),
    ] {
        let g = screen(42, 20, &[ROW], foot, up);
        let r = region(&g).unwrap();
        assert_eq!((r.shape, r.foot, r.gap), (shape, want.0, want.1));
    }
    // A hint of Claude's at the right of the gap, as in a short conversation.
    let hint = [&["                              ◐ · /effort"][..], CLAUDE].concat();
    let g = screen(42, 16, &[ROW], &hint, 2);
    assert_eq!(region(&g).map(|r| (r.foot, r.gap)), Ok((38, 1)));
    assert_eq!(region(&g).unwrap().tail(&g, 17), Ok(0));
    let text = [&["a line of the reply               ◐ ·"][..], CLAUDE].concat();
    assert_eq!(region(&screen(42, 16, &[ROW], &text, 2)), Err(Refuse::Gap));
    let codex = [&["                              ◐ · /effort"][..], CODEX].concat();
    assert_eq!(region(&screen(42, 16, &[ROW], &codex, 3)), Err(Refuse::Gap));
    // A row more under Claude's box on its main screen.
    let main = [CLAUDE, &[""]].concat();
    let r = region(&screen(42, 20, &[ROW], &main, 3)).unwrap();
    assert_eq!((r.foot, r.gap), (37, 1));
}

#[test]
fn a_block_ends_where_the_recordings_ended_it() {
    // (foot, cursor, text under the block, its row, its last row)
    for (foot, up, under, first, last) in [
        (OPENCODE, 5, &["", "     ▣  Build · scripted"][..], 9, 31),
        (OPENCODE, 5, &["", "     ▣  Build · scripted"], 31, 31),
        (CODEX, 3, &[], 24, 35),
        (CODEX, 3, &[], 35, 35),
        (CLAUDE, 2, &[], 35, 36),
        (PI, 3, &["```"], 34, 34),
    ] {
        let body = [&[ROW][..], under].concat();
        let g = screen(42, first, &body, foot, up);
        let r = region(&g).unwrap();
        let tail = r.tail(&g, first + 1).unwrap();
        let (down, rise) = r.grow(first, tail, 40);
        assert_eq!(first + down, last, "{first}");
        assert_eq!(down + rise, 40, "every row is made room for");
        // A short block in a long gap rises nothing.
        let (down, rise) = r.grow(first, tail, 2);
        assert_eq!(down, (last - first).min(2));
        assert_eq!(rise, 2 - down);
    }
}

/// The box's first row is told wherever the box stands: with blank rows
/// under it too, which [`region`] refuses; and none where there is no box.
#[test]
fn the_box_row_is_told_with_blank_rows_under_it() {
    // `OpenCode`'s box on the last 7 rows of 42, the cursor in it.
    let foot = screen(42, 4, &[ROW], OPENCODE, 5);
    assert_eq!(region(&foot).map(|r| r.foot), Ok(35));
    assert_eq!(box_row(&foot), Some(35));
    // The same with 6 blank rows under it.
    let loose = [OPENCODE, &["", "", "", "", "", ""]].concat();
    let g = screen(42, 4, &[ROW], &loose, 11);
    assert_eq!(region(&g), Err(Refuse::Loose));
    assert_eq!(box_row(&g), Some(29));
    // No box, and no screen.
    assert_eq!(box_row(&screen(42, 20, &[ROW], &[], 0)), None);
    assert_eq!(box_row(&Grid::blank(0, 0)), None);
}

#[test]
fn a_foot_that_is_not_sure_is_refused() {
    let no = |g: &Grid, why| assert_eq!(region(g).unwrap_err(), why);
    // No box, a box the cursor is not in, one that follows the text.
    no(&screen(42, 20, &[ROW], &[], 0), Refuse::NoFoot);
    no(&screen(42, 20, &[ROW], CLAUDE, 12), Refuse::NoFoot);
    no(&screen(42, 20, &[ROW], CODEX, 8), Refuse::NoFoot);
    let loose = [CLAUDE, &["", "", "", "", "", "", "", "", ""]].concat();
    no(&screen(42, 4, &[ROW], &loose, 11), Refuse::Loose);
    // A quoted message of the person's is no box of Codex's.
    let g = screen(42, 5, &["› say lines", ROW], &[], 36);
    no(&g, Refuse::Loose);
    // The gap over the box holds text.
    let close = [&["text right on it"][..], CODEX].concat();
    no(&screen(42, 5, &[ROW], &close, 3), Refuse::Gap);
    // A box that takes the screen, and no screen.
    no(&screen(5, 0, &[], CLAUDE, 2), Refuse::Small);
    no(&Grid::blank(0, 0), Refuse::Small);
    // A box's side, with no foot of its own, is not OpenCode's.
    no(&screen(42, 20, &[ROW], &OPENCODE[..4], 1), Refuse::NoFoot);
    let mut bad = screen(42, 20, &[ROW], CLAUDE, 2);
    bad.cells.truncate(17);
    no(&bad, Refuse::Small);
}

#[test]
fn text_under_a_block_that_is_not_known_to_move_with_it_is_refused() {
    for (under, want) in [
        (&[][..], Ok(0)),
        (&["", "     ▣  Build · scripted"], Ok(2)),
        (&["  ```"], Ok(1)),
        (&["", "a line of the reply"], Err(Refuse::Text)),
        (&["", "▣  Build", "and more"], Err(Refuse::Text)),
        (&["```", "", "a line"], Err(Refuse::Text)),
        (&["", "", "", "", "▣  far away"], Err(Refuse::Text)),
    ] {
        let body = [&[ROW][..], under].concat();
        let g = screen(42, 12, &body, OPENCODE, 5);
        assert_eq!(region(&g).unwrap().tail(&g, 13), want, "{under:?}");
    }
    let g = screen(42, 12, &[ROW], OPENCODE, 5);
    let r = region(&g).unwrap();
    for below in [35, 36, 42, u16::MAX] {
        assert_eq!(
            r.tail(&g, below),
            Err(Refuse::Text),
            "under the box: {below}"
        );
    }
    let r = Region {
        shape: Shape::Codex,
        foot: 0,
        gap: 2,
    };
    assert_eq!(
        r.grow(u16::MAX, u16::MAX, u16::MAX),
        (0, u16::MAX),
        "no panic"
    );
}

#[test]
fn codex_pins_the_prompt_that_went_off_the_top() {
    // (rows over the box, how far they go up, the row shown first)
    let p = "› chart first please";
    for (body, up, want) in [
        (&["", "", p, "", "• Called"][..], 1, Ok(None)),
        (&["", "", p, "", "• Called"], 2, Ok(None)),
        // Off the top, the empty row under it on the first row.
        (&["", "", p, "", "• Called"], 3, Ok(None)),
        (&["", "", p, "", "• Called"], 4, Ok(Some(2))),
        (&["", "", p, "", "• Called"], 30, Ok(Some(2))),
        // Pinned already, and nothing new in sight.
        (&["› before", "a line", "", "more"], 1, Ok(Some(0))),
        (&["› before", "a line", "", "more"], 9, Ok(Some(0))),
        // The next prompt comes: five, four, three rows from the top.
        (&["› before", "a", "b", "c", "d", p, ""], 1, Ok(Some(0))),
        (&["› before", "a", "b", "c", "d", p, ""], 2, Ok(None)),
        (&["› before", "a", "b", "c", "d", p, ""], 6, Ok(None)),
        (&["› before", "a", "b", "c", "d", p, ""], 7, Ok(Some(5))),
        // Pinned or standing there: not told by the screen.
        (&["› before", "", "text"], 1, Err(Refuse::Pin)),
        (&["› before", "", "text"], 2, Ok(Some(0))),
        // Two lines of a prompt.
        (&["", p, "  and more of it", ""], 5, Err(Refuse::Pin)),
        (&["no prompt", "at all"], 5, Ok(None)),
        (&["› before", "a line"], 0, Ok(None)),
    ] {
        let g = screen(42, 0, body, CODEX, 3);
        assert_eq!(region(&g).unwrap().pin(&g, up), want, "{body:?} up {up}");
    }
    // Nobody else was seen to.
    for (foot, cursor) in [(OPENCODE, 5), (CLAUDE, 2), (PI, 3)] {
        let g = screen(42, 0, &["› before", "a line"], foot, cursor);
        assert_eq!(region(&g).unwrap().pin(&g, 9), Ok(None));
    }
}

/// The router's drawing into the memory terminal, a grid an update.
struct Play {
    m: Vt100Memory,
    grids: Vec<Grid>,
    open: bool,
    dirty: bool,
    size: (u16, u16),
}

impl Play {
    fn keep(&mut self) {
        if std::mem::take(&mut self.dirty) {
            let mut g = Grid::default();
            self.m.grid(&mut g);
            self.grids.push(g);
        }
    }
}

impl Host for Play {
    fn draw(&mut self, bytes: &[u8]) {
        self.m.feed(bytes);
        self.dirty = true;
    }
    fn now(&mut self) -> Now {
        let (cursor, alternate) = self.m.place();
        Now {
            size: self.size,
            cursor: (cursor.row, cursor.col),
            cursor_shown: cursor.shown,
            alternate,
        }
    }
    fn answer(&mut self, _: &[u8]) {}
    fn terminal(&mut self, _: &[u8]) {}
    fn update(&mut self, on: bool) {
        if !on {
            self.keep();
        }
        self.open = on;
    }
}

/// `TILES_REGION_RUNS` names folders with `h.bin`, `h.idx` and `size.log`,
/// `:` between. Recordings stay on the machine they were made on.
#[test]
#[ignore = "needs recordings"]
fn the_recordings_blocks_end_where_the_first_row_says() {
    let runs = std::env::var("TILES_REGION_RUNS").unwrap();
    let mut wrong = 0;
    for dir in runs.split(':').filter(|d| !d.is_empty()) {
        let text = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
        let bytes = std::fs::read(format!("{dir}/h.bin")).unwrap();
        let idx = text("h.idx");
        let start: f64 = idx.split_whitespace().next().unwrap().parse().unwrap();
        let mut size = None;
        for line in text("size.log").lines() {
            let p: Vec<f64> = line
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            if p.len() >= 3 && (size.is_none() || p[0] <= start + 0.05) {
                size = Some((p[1], p[2]));
            }
        }
        let int = |v: f64| format!("{v:.0}").parse::<u16>().unwrap();
        let (rows, cols) = size.map(|(r, c)| (int(r), int(c))).unwrap();
        let mut r = Router::default();
        let mut play = Play {
            m: Vt100Memory::new(rows, cols),
            grids: Vec::new(),
            open: false,
            dirty: false,
            size: (rows, cols),
        };
        for line in idx.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            if w[1] == "SIZE" {
                let b: Vec<u16> = (0..4)
                    .map(|i| u16::from_str_radix(&w[2][2 * i..2 * i + 2], 16).unwrap())
                    .collect();
                play.size = (b[0] + 256 * b[1], b[2] + 256 * b[3]);
                let (rows, cols) = play.size;
                play.m.resize(rows, cols);
                continue;
            }
            let (at, len): (usize, usize) = (w[1].parse().unwrap(), w[2].parse().unwrap());
            r.feed(&bytes[at..at + len], &mut play);
            if !play.open {
                play.keep();
            }
        }
        wrong += check(dir, &play.grids);
    }
    assert_eq!(wrong, 0);
}

/// Follows each block of a recording from its first row to its last.
#[allow(clippy::too_many_lines)] // One walk, read from top to bottom.
fn check(dir: &str, grids: &[Grid]) -> u32 {
    let name = dir.rsplit('/').next().unwrap_or(dir);
    let mut wrong = 0;
    let mut base: Option<Grid> = None;
    let (mut pins, mut shown) = (0, 0);
    let (mut frames, mut under) = (0, 0);
    let mut now: Option<(String, u16, u16, Region, u16, u16)> = None;
    let mut done: Vec<String> = Vec::new();
    for g in grids {
        let found = (0..g.rows).rev().find_map(|y| {
            let chars: Vec<char> = g
                .row(y)
                .iter()
                .map(|c| c.text.as_str().chars().next().unwrap_or(' '))
                .collect();
            crate::block::find(&chars).pop().map(|t| (y, t))
        });
        let Some((y, t)) = found else { continue };
        if done.contains(&t.id) {
            continue;
        }
        match &now {
            Some((id, seen, first, r, tail, start)) if *id == t.id && t.row >= *seen => {
                if base
                    .as_ref()
                    .is_some_and(|b| (b.rows, b.cols) != (g.rows, g.cols))
                {
                    println!("SIZE  {name} row {}/{}: the window changed", t.row, t.rows);
                    done.push(t.id);
                    (now, pins, shown) = (None, 0, 0);
                    (frames, under) = (0, 0);
                    continue;
                }
                let (down, up) = r.grow(*start, *tail, t.row - first);
                if let Some(from) = &base
                    && r.shape == Shape::Codex
                {
                    pins += 1;
                    let at = match r.pin(from, up) {
                        Ok(Some(y)) => Some(y),
                        // The row that stands there, if it was on the screen.
                        Ok(None) if up <= *start => Some(up),
                        _ => None,
                    };
                    shown += u32::from(at.is_some());
                    if at.is_some_and(|at| from.row(at) != g.row(0)) {
                        wrong += 1;
                        println!(
                            "WRONG {name} row {} up {up}: the first row is not {at:?}",
                            t.row
                        );
                    }
                }
                let moved = region(g).is_ok_and(|n| n != *r);
                // With the last row, the reply's own text may come under it:
                // that moves the card, and no first row could tell.
                frames += 1;
                under += u32::from(t.row < t.rows && r.tail(g, y + 1).is_err());
                let reply = t.row == t.rows && region(g).is_ok_and(|n| n.tail(g, y + 1).is_err());
                if start + down != y && reply {
                    println!(
                        "REPLY {name} row {}/{}: {} said, {y} is",
                        t.row,
                        t.rows,
                        start + down
                    );
                } else if start + down != y {
                    wrong += 1;
                    println!(
                        "WRONG {name} row {}/{}: {} said, {y} is, foot moved {moved}",
                        t.row,
                        t.rows,
                        start + down
                    );
                }
                let (id, first, r, tail, start) = (id.clone(), *first, *r, *tail, *start);
                if t.row == t.rows {
                    println!(
                        "UNDER {name} text of a reply before the last row: {under} of {frames} frames"
                    );
                    (frames, under) = (0, 0);
                }
                if t.row == t.rows && pins > 0 {
                    println!("PIN   {name} the first row of {shown} of {pins} frames as said");
                    (pins, shown) = (0, 0);
                }
                if t.row == t.rows {
                    println!(
                        "OK    {name} {}/{} from row {first} at {start}",
                        t.row, t.rows
                    );
                    done.push(id);
                    now = None;
                } else {
                    now = Some((id, t.row, first, r, tail, start));
                }
            }
            _ => match region(g).and_then(|r| Ok((r, r.tail(g, y + 1)?))) {
                Ok((r, tail)) => {
                    base = Some(g.clone());
                    now = Some((t.id, t.row, t.row, r, tail, y));
                }
                Err(why) => {
                    println!(
                        "NO    {name} row {}/{} at {y}: {}",
                        t.row,
                        t.rows,
                        why.name()
                    );
                    done.push(t.id);
                }
            },
        }
    }
    wrong
}
