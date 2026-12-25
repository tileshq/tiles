//! A property of the painter, checked on generated sessions with
//! shrinking, beside the `terminal_stream` fuzz target: a shell's lines,
//! a block typed among them, its card drawn and drawn again, and the clock
//! running. A terminal that follows the painter shows the same cursor and
//! the same text on every row but the block's as one that follows the
//! harness alone. A failure prints the smallest session proptest found and
//! its seed; it is saved in `proptest-regressions/wrap/paint/tests/
//! properties.txt` under the crate, which every run tries first.
//!
//! `PROPTEST_CASES` sets how many sessions the property tries: CI fixes it
//! on pull requests and raises it in the nightly run.

use std::time::Duration;

use proptest::prelude::*;
use tiles_term::detect::Route;

use super::{Fake, Painter, SYNC_ON, screen_rows};

/// The card's block, a row at a time.
const BLOCK_ROWS: [&str; 3] = [
    "[tile:a1b2c3 01/03] Signups dipped",
    "[tile:a1b2c3 02/03]",
    "[tile:a1b2c3 03/03]",
];

/// One thing that happens in a session.
#[derive(Debug, Clone)]
enum Step {
    /// The harness prints a line of the shell's and ends it.
    Line(&'static str),
    /// The harness prints a prompt and leaves the cursor after it.
    Prompt,
    /// The harness prints the block's next `n` rows, each ended.
    Block(usize),
    /// The harness moves the cursor to a row and column.
    Move(u16, u16),
    /// The harness clears the screen and goes home.
    Clear,
    /// The card is drawn again, as after a change of theme, and the clock
    /// runs on to the painter's next tick.
    Redraw,
    /// The clock runs on by `ms`.
    Wait(u64),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => prop::sample::select(vec!["$ ls", "notes.md  plan.md", "  Here is the chart.", ""])
            .prop_map(Step::Line),
        1 => Just(Step::Prompt),
        3 => (1usize..=3).prop_map(Step::Block),
        1 => (0u16..40, 0u16..90).prop_map(|(y, x)| Step::Move(y, x)),
        1 => Just(Step::Clear),
        3 => Just(Step::Redraw),
        2 => (10u64..400).prop_map(Step::Wait),
    ]
}

/// The painter's ways to draw a card.
#[derive(Debug, Clone, Copy)]
enum Way {
    /// Kitty's Unicode placeholders, placed when the block is whole.
    Placeholders,
    /// The same, with the card placed early and its entrance played.
    PlaceholdersMoving,
    /// Pre-cut bands, a band a row.
    Precut,
}

fn painter(way: Way, rows: u16, cols: u16) -> Painter<Fake> {
    let (route, moving) = match way {
        Way::Placeholders => (Route::KittyPlaceholders, false),
        Way::PlaceholdersMoving => (Route::KittyPlaceholders, true),
        Way::Precut => (Route::KittyPrecut, true),
    };
    let p = Painter::new(rows, cols, route, Fake::default());
    if moving {
        p.with_motion(Some((20, 20, 20)))
    } else {
        p
    }
}

/// Where the two terminals differ, if they do: the cursor, or a cell that
/// is neither on a row of the harness's block nor under a card the painter
/// shows. A pre-cut card shows whole from its block's first row (ADR-044),
/// so it may cover a line the harness writes under a block it has not
/// finished; that is the card's place, not a line moved.
fn differs(p: &Painter<Fake>, term: &vt100::Parser, alone: &vt100::Parser) -> Option<String> {
    let (at, want) = (
        term.screen().cursor_position(),
        alone.screen().cursor_position(),
    );
    if at != want {
        return Some(format!(
            "the cursor is at {at:?}, the harness left it at {want:?}"
        ));
    }
    let strips: Vec<_> = p.strips.values().flatten().cloned().collect();
    let (shown, own) = (screen_rows(term), screen_rows(alone));
    for (y, (a, b)) in shown.iter().zip(&own).enumerate() {
        if a == b || b.contains("[tile:") {
            continue;
        }
        let y = u16::try_from(y).unwrap();
        let moved = a.chars().zip(b.chars()).enumerate().any(|(x, (ca, cb))| {
            let x = u16::try_from(x).unwrap();
            let under = strips.iter().any(|s| {
                (s.y..=s.y + (s.hi - s.lo)).contains(&y) && (s.col..s.col + s.width).contains(&x)
            });
            ca != cb && !under
        });
        if moved {
            return Some(format!(
                "row {y} shows {:?}, the harness wrote {:?}",
                a.trim_end(),
                b.trim_end()
            ));
        }
    }
    None
}

proptest! {
    /// Whatever the harness prints around a block and however often its
    /// card is drawn again, the cursor and the shell's lines stay where the
    /// harness put them.
    #[test]
    fn the_cursor_and_the_shells_lines_stay_put_when_a_card_is_drawn_again(
        way in prop_oneof![
            Just(Way::Placeholders),
            Just(Way::PlaceholdersMoving),
            Just(Way::Precut),
        ],
        rows in 6u16..30,
        cols in 40u16..100,
        steps in prop::collection::vec(step(), 1..30),
    ) {
        let mut p = painter(way, rows, cols);
        let mut term = vt100::Parser::new(rows, cols, 0);
        let mut alone = vt100::Parser::new(rows, cols, 0);
        let (mut typed, mut now, mut held, mut redraws) = (0, 0u64, false, 0u8);
        for (n, step) in steps.iter().enumerate() {
            // A reply prints a block's rows one after another: until the
            // block is whole, the harness prints nothing else in its place.
            let mid = typed > 0 && typed < BLOCK_ROWS.len();
            let step = &match step {
                Step::Line(_) | Step::Prompt | Step::Move(..) if mid => Step::Wait(10),
                step => step.clone(),
            };
            now += 10;
            p.set_now(Duration::from_millis(now));
            let harness: Vec<u8> = match step {
                Step::Line(text) => format!("{text}\r\n").into_bytes(),
                Step::Prompt => b"$ ".to_vec(),
                Step::Block(k) => {
                    // A block row begins a line of its own.
                    let mut out = Vec::new();
                    if alone.screen().cursor_position().1 > 0 {
                        out.extend_from_slice(b"\r\n");
                    }
                    for row in BLOCK_ROWS.iter().skip(typed).take(*k) {
                        out.extend(format!("{row}\r\n").bytes());
                    }
                    typed = (typed + k).min(BLOCK_ROWS.len());
                    out
                }
                Step::Move(y, x) => format!("\x1b[{};{}H", y + 1, x + 1).into_bytes(),
                Step::Clear => {
                    // The screen goes, and the block with it: the next
                    // block rows begin another copy.
                    typed = 0;
                    b"\x1b[2J\x1b[H".to_vec()
                }
                Step::Redraw | Step::Wait(_) => Vec::new(),
            };
            let out = match step {
                Step::Redraw => {
                    redraws = redraws.wrapping_add(1);
                    p.pictures.png = Some(format!("\u{89}PNG drawn again {redraws}").into_bytes());
                    p.pictures.redrawn = vec!["a1b2c3".into()];
                    now += 50;
                    p.tick(Duration::from_millis(now))
                }
                Step::Wait(ms) => {
                    now += ms;
                    p.tick(Duration::from_millis(now))
                }
                _ => p.feed(&harness),
            };
            term.process(&out);
            alone.process(&harness);
            for w in out.windows(SYNC_ON.len()) {
                if w == SYNC_ON {
                    held = true;
                } else if w == b"\x1b[?2026l" {
                    held = false;
                }
            }
            if !held && let Some(wrong) = differs(&p, &term, &alone) {
                prop_assert!(false, "after step {} {:?}: {}", n, step, wrong);
            }
        }
        // The harness never opens a synchronized update of its own, so one
        // still open here is the painter's, and it would hide every check above.
        prop_assert!(!held, "the painter left a synchronized update open");
        if let Some(wrong) = differs(&p, &term, &alone) {
            prop_assert!(false, "at the end: {}", wrong);
        }
    }
}

/// The smallest session the property found at the nightly count: the
/// harness's prompt ends on the last column, so its cursor waits there to
/// wrap, and a paint must leave it waiting, so the shell's next character
/// starts the next row instead of overwriting the last cell.
#[test]
fn a_paint_keeps_a_cursor_waiting_past_the_last_column_to_wrap() {
    let (rows, cols) = (6, 52);
    let mut p = painter(Way::Placeholders, rows, cols);
    let mut term = vt100::Parser::new(rows, cols, 0);
    let mut alone = vt100::Parser::new(rows, cols, 0);
    let block: String = BLOCK_ROWS.iter().flat_map(|row| [*row, "\r\n"]).collect();
    let steps: [&[u8]; 4] = [block.as_bytes(), b"\x1b[1;51H", b"$ ", b"x"];
    let mut now = 0;
    for (n, harness) in steps.into_iter().enumerate() {
        now += 10;
        p.set_now(Duration::from_millis(now));
        term.process(&p.feed(harness));
        alone.process(harness);
        if n == 2 {
            assert_eq!(alone.screen().cursor_position(), (0, cols));
            assert_eq!(
                term.screen().cursor_position(),
                alone.screen().cursor_position(),
                "the paint put the cursor waiting to wrap on the last column"
            );
        }
    }
    // The `x` starts the next row; the prompt's last cell keeps its space.
    let last = |t: &vt100::Parser| {
        let cell = t.screen().cell(0, cols - 1).unwrap();
        cell.contents().to_string()
    };
    assert_eq!(last(&alone), " ");
    assert_eq!(
        last(&term),
        last(&alone),
        "the shell's next character overwrote the last cell"
    );
}

/// The smallest session the property found with a new seed once a block's
/// wrapped first row was drawn on the row its title goes on to: the
/// harness writes on from the end of the block's first row, so that row
/// wraps and its own line covers the block's second row. The wrapped row
/// is the harness's, not the title's, so the card's first row stays on its
/// token's row and the harness's line shows. Which copy of the card the
/// paint picks follows a map's order, so the session runs on many painters.
#[test]
fn a_line_written_on_from_the_end_of_a_blocks_first_row_stays_the_harnesss() {
    let (rows, cols) = (6, 40);
    let block: String = BLOCK_ROWS.iter().flat_map(|row| [*row, "\r\n"]).collect();
    let first = format!("$ ls\r\n{block}");
    for run in 0..32 {
        let mut p = painter(Way::Placeholders, rows, cols);
        let mut term = vt100::Parser::new(rows, cols, 0);
        let mut alone = vt100::Parser::new(rows, cols, 0);
        let mut now = 10;
        for harness in [first.as_bytes(), b"\x1b[2;72H"] {
            p.set_now(Duration::from_millis(now));
            term.process(&p.feed(harness));
            alone.process(harness);
            now += 10;
        }
        p.pictures.png = Some(b"\x89PNG drawn again 1".to_vec());
        p.pictures.redrawn = vec!["a1b2c3".into()];
        now += 50;
        term.process(&p.tick(Duration::from_millis(now)));
        now += 10;
        p.set_now(Duration::from_millis(now));
        let line = b"  Here is the chart.\r\n";
        term.process(&p.feed(line));
        alone.process(line);
        assert_eq!(differs(&p, &term, &alone), None, "run {run}");
    }
}
