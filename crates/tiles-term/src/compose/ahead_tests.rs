//! Tests of [`super::make`]: where a card's place is made from its tool's
//! return, on each agent's screen as recorded.

use super::super::frame::{self, Card};
use super::super::types::{CardId, Cell, Grid, Text};
use super::*;

/// The card of the tests: id `a1b2c3`, 4 rows.
const CARD: CardId = 0x00a1_b2c3;

/// A screen `cols` wide of `lines`, a blank cell for each space, the
/// cursor on row `cursor`.
fn screen(cols: u16, lines: &[&str], cursor: u16) -> Grid {
    let rows = u16::try_from(lines.len()).unwrap();
    let mut g = Grid::blank(rows, cols);
    for (y, line) in lines.iter().enumerate() {
        for (x, c) in line.chars().take(usize::from(cols)).enumerate() {
            if c != ' ' {
                g.cells[y * usize::from(cols) + x] = Cell {
                    text: Text::new(c.encode_utf8(&mut [0; 4])),
                    ..Cell::default()
                };
            }
        }
    }
    g.cursor.row = cursor;
    g
}

/// The rows of `grid` left of `edge` as text, each trimmed at its end.
fn text(grid: &Grid, edge: u16) -> Vec<String> {
    (0..grid.rows)
        .map(|y| row_text(grid, y, edge).trim_end().to_owned())
        .collect()
}

fn due(rows: u16) -> Due {
    Due {
        card: CARD,
        id: "a1b2c3".to_owned(),
        rows,
    }
}

/// What a frame reads of `grid`, the card of the tests known at `rows`.
fn look(grid: &Grid, edge: u16, rows: u16) -> Look {
    frame::read(grid, edge, &mut |id| {
        (id == "a1b2c3").then_some(Card {
            id: CARD,
            cols: 30,
            rows,
        })
    })
}

/// The place made for a card of `rows` on `grid`, as text.
fn made(grid: &Grid, rows: u16, lay: Option<Lay>) -> Vec<String> {
    let made = make(
        grid,
        &look(grid, grid.cols, rows),
        grid.cols,
        &due(rows),
        Near {
            lay,
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    text(&made.grid, made.grid.cols)
}

fn token(n: u16, total: u16, col: usize) -> String {
    format!("{}[tile:a1b2c3 {n:02}/{total:02}]", " ".repeat(col))
}

/// `OpenCode` writes its line under a message at once, the message over
/// it as it comes: the card stands over that line, the line under it.
#[test]
fn opencode_s_card_stands_over_the_line_under_its_message() {
    let grid = screen(
        60,
        &[
            "  ┃",
            "  ┃  chart it",
            "  ┃",
            "",
            "     ⚙ tiles_tiles_chart [v=1]",
            "",
            "     ▣  Build · scripted",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "  ┃",
            "  ┃  Build · scripted loop",
            "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "   ⬝⬝⬝⬝⬝■■■  esc interrupt",
        ],
        16,
    );
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[4], "     ⚙ tiles_tiles_chart [v=1]");
    assert_eq!(rows[5], "");
    for n in 1..=4 {
        assert_eq!(rows[5 + usize::from(n)], token(n, 4, 5), "{rows:#?}");
    }
    assert_eq!(rows[10], "");
    assert_eq!(rows[11], "     ▣  Build · scripted", "{rows:#?}");
    // The box stays where it is.
    assert_eq!(rows[16..], text(&grid, 60)[16..]);
}

/// `OpenCode`'s screen as the owner's recordings have it (1 Jan 2027): a
/// full screen of conversation over its box, its status line under the
/// box and its own padding row under that, at the screen's foot. `more`
/// lines end the conversation.
fn opencode_padded(more: &[&str]) -> Grid {
    let mut lines = vec![
        "  ┃",
        "  ┃  earlier question",
        "  ┃",
        "",
        "     Earlier answer, its first line.",
        "     Earlier answer, its last line.",
        "",
        "  ┃",
        "  ┃  chart it",
        "  ┃",
        "",
        "     ⚙ tiles_tiles_chart [v=1]",
    ];
    lines.extend_from_slice(more);
    lines.extend([
        "",
        "     ▣  Build · scripted",
        "",
        "  ┃",
        "  ┃  Build · scripted loop",
        "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
        "   ⬝⬝⬝⬝⬝■■■  esc interrupt",
        "",
    ]);
    let cursor = u16::try_from(lines.len() - 5).unwrap();
    screen(60, &lines, cursor)
}

/// The row under `OpenCode`'s status line is its own padding, not room:
/// a card that lacks room moves the conversation up by all it lacks, and
/// the box, the status line and the padding row stay on their rows while
/// it arrives (F, 1 Jan 2027: they went down a row for 1.6 to 2.6 s).
#[test]
fn opencode_s_padding_row_under_its_status_line_is_no_room_for_a_card() {
    let grid = opencode_padded(&[]);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    // Five rows needed, none blank under the place: five lines go off the
    // top.
    assert_eq!(rows[6], "     ⚙ tiles_tiles_chart [v=1]", "{rows:#?}");
    assert_eq!(rows[7], "", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[7 + usize::from(n)], token(n, 4, 5), "{rows:#?}");
    }
    assert_eq!(rows[12], "", "{rows:#?}");
    assert_eq!(rows[13], "     ▣  Build · scripted", "{rows:#?}");
    // The box, its status line and its padding row stay where they are.
    assert_eq!(rows[14..], text(&grid, 60)[14..], "{rows:#?}");
}

/// The same with the block part typed: its rows to come take no row under
/// `OpenCode`'s status line either.
#[test]
fn opencode_s_padding_row_is_no_room_for_a_block_part_typed() {
    let tokens: Vec<String> = (1..=2).map(|n| token(n, 4, 5)).collect();
    let mut more = vec![""];
    more.extend(tokens.iter().map(String::as_str));
    let grid = opencode_padded(&more);
    let rows = made(&grid, 4, None);
    for n in 1..=4 {
        assert_eq!(rows[10 + usize::from(n)], token(n, 4, 5), "{rows:#?}");
    }
    assert_eq!(rows[15], "", "{rows:#?}");
    assert_eq!(rows[16], "     ▣  Build · scripted", "{rows:#?}");
    assert_eq!(rows[17..], text(&grid, 60)[17..], "{rows:#?}");
}

/// `OpenCode`'s ask to allow a tool stands on its box's rows, its padding
/// row under it at the screen's foot as recorded (2.6.6): that row is no
/// room either, and the ask stays on its rows.
#[test]
fn opencode_s_padding_row_under_its_ask_is_no_room_for_a_card() {
    let lines = [
        "   Title                         +",
        "",
        "  ┃",
        "  ┃  chart it",
        "  ┃",
        "",
        "     + 1 tool",
        "  ┃",
        "  ┃  ⠼ echo hello",
        "  ┃",
        "",
        "  ┃",
        "  ┃  △ Permission required",
        "  ┃",
        "  ┃  $ echo hello",
        "  ┃",
        "  ┃   Allow once   Always allow   Reject",
        "  ┃",
        "",
    ];
    let grid = screen(60, &lines, 17);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[3], "  ┃  ⠼ echo hello", "{rows:#?}");
    assert_eq!(rows[4], "  ┃", "{rows:#?}");
    assert_eq!(rows[5], "", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[5 + usize::from(n)], token(n, 4, 5), "{rows:#?}");
    }
    // The ask and its padding row stay where they are.
    assert_eq!(rows[10..], text(&grid, 60)[10..], "{rows:#?}");
}

/// Claude Code's box follows its text on the main screen: the blank rows
/// under its hint at the screen's foot are room, taken before the
/// conversation moves up (ADR-238), the box and its hint moved down into
/// them.
#[test]
fn claude_code_s_blank_rows_under_its_box_are_room() {
    let rule = "────────────────────────────────────────";
    let grid = screen(
        40,
        &[
            "❯ chart it",
            "",
            "● Here is the chart.",
            "",
            rule,
            "❯",
            rule,
            "  ? for shortcuts",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
        ],
        5,
    );
    let lay = Lay {
        col: 2,
        over: 2,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    // Nothing goes off the top.
    assert_eq!(rows[..3], text(&grid, 40)[..3], "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[4 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[9], "", "{rows:#?}");
    assert_eq!(rows[10..14], text(&grid, 40)[4..8], "{rows:#?}");
    assert!(rows[14..].iter().all(String::is_empty), "{rows:#?}");
}

/// The place made for a card of `rows` on `grid`, `near` as given, as
/// text.
fn made_near(grid: &Grid, rows: u16, near: Near<'_>) -> Vec<String> {
    let made = make(
        grid,
        &look(grid, grid.cols, rows),
        grid.cols,
        &due(rows),
        near,
    )
    .expect("made")
    .expect("a place");
    text(&made.grid, made.grid.cols)
}

/// `OpenCode`'s screen full once its turn ended: its line under the reply
/// timed, its hints under the box, its padding row at the screen's foot.
fn opencode_full_ended() -> Grid {
    let lines = [
        "  ┃",
        "  ┃  earlier question",
        "  ┃",
        "",
        "     Earlier answer, its first line.",
        "     Earlier answer, its last line.",
        "",
        "  ┃",
        "  ┃  chart it",
        "  ┃",
        "",
        "     Here is the chart.",
        "",
        "     ▣  Build · scripted · 2.1s",
        "",
        "  ┃",
        "  ┃  Build · scripted loop",
        "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
        "                              tab agents  ctrl+p commands",
        "",
    ];
    screen(60, &lines, 16)
}

/// A card that lands on `OpenCode`'s full screen once its turn ended, under
/// its last line or under the line it stood under (F, 1 Jan 2027, on a
/// Mac: the box and the status line went down a row for about 1.4 s):
/// the padding row is no room, the conversation moves up by all the card
/// needs, and the box, its hints and the padding row stay on their rows.
#[test]
fn opencode_s_padding_row_on_a_full_screen_is_no_room_once_its_turn_ended() {
    let grid = opencode_full_ended();
    let was = text(&grid, 60);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let anchor = end_of(&grid, 60).expect("the conversation's end");
    for anchor in [None, Some(&anchor)] {
        let rows = made_near(
            &grid,
            4,
            Near {
                lay: Some(lay),
                anchor,
                ..Near::default()
            },
        );
        // Five rows needed, none blank under the place save the one kept
        // over the box: five lines go off the top.
        assert_eq!(rows[8], was[13], "{anchor:?} {rows:#?}");
        assert_eq!(rows[9], "", "{anchor:?} {rows:#?}");
        for n in 1..=4 {
            assert_eq!(
                rows[9 + usize::from(n)],
                token(n, 4, 5),
                "{anchor:?} {rows:#?}"
            );
        }
        assert_eq!(rows[14..], was[14..], "{anchor:?} {rows:#?}");
    }
}

/// Claude Code's screen full: the conversation down to its box, its hint
/// under the box, and at the screen's foot the blank row it keeps under
/// all it writes, each of its frames ending with a line break (as its
/// recorded bytes have it). `more` lines end the conversation.
fn claude_full(more: &[&str]) -> Grid {
    let rule = "────────────────────────────────────────";
    let mut lines = vec![
        "❯ earlier question",
        "",
        "● Earlier answer, its first line.",
        "  Earlier answer, its last line.",
        "",
        "❯ chart it",
        "",
        "● Here is the chart.",
    ];
    lines.extend_from_slice(more);
    lines.extend(["", rule, "❯", rule, "  ? for shortcuts", ""]);
    let cursor = u16::try_from(lines.len() - 4).unwrap();
    screen(40, &lines, cursor)
}

/// Claude Code's blank last row on a full screen is its own, not room: a
/// card landing there moves the conversation up by all it needs, and the
/// box, the hint and that row stay on their rows (F, 1 Jan 2027).
#[test]
fn claude_code_s_blank_last_row_on_a_full_screen_is_no_room_for_a_card() {
    let grid = claude_full(&[]);
    let was = text(&grid, 40);
    let lay = Lay {
        col: 2,
        over: 2,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    // Six rows needed, none blank under the place save the one kept over
    // the box: six lines go off the top.
    assert_eq!(rows[..2], was[6..8], "{rows:#?}");
    assert_eq!(rows[2..4], ["", ""], "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[3 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[8..], was[8..], "{rows:#?}");
}

/// The same with the block part typed: its rows to come take no row under
/// Claude Code's hint either.
#[test]
fn claude_code_s_blank_last_row_is_no_room_for_a_block_part_typed() {
    let tokens: Vec<String> = (1..=2).map(|n| token(n, 4, 2)).collect();
    let mut more = vec!["", "  tiles"];
    more.extend(tokens.iter().map(String::as_str));
    let grid = claude_full(&more);
    let was = text(&grid, 40);
    let rows = made(&grid, 4, None);
    for n in 1..=4 {
        assert_eq!(rows[7 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[12..], was[12..], "{rows:#?}");
}

/// `OpenCode` asks the person to allow a tool on its box's rows, as
/// recorded (2.6.6): the ask's side runs down to the screen's last rows
/// with no foot under it. The card's place is made under the tool's block
/// as it would be over the box, and the ask stays on its rows (F4: refused
/// for want of a box, the card and its room went until the ask was
/// answered).
#[test]
fn opencode_s_ask_to_allow_a_tool_keeps_the_card_s_place() {
    let lines = [
        "   Title                         +",
        "",
        "  ┃",
        "  ┃  chart it",
        "  ┃",
        "",
        "     + 1 tool",
        "  ┃",
        "  ┃  ⠼ echo hello",
        "  ┃",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "  ┃",
        "  ┃  △ Permission required",
        "  ┃",
        "  ┃  $ echo hello",
        "  ┃",
        "  ┃   Allow once   Always allow   Reject",
        "  ┃",
        "",
    ];
    let grid = screen(60, &lines, 29);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[8], "  ┃  ⠼ echo hello", "{rows:#?}");
    assert_eq!(rows[9], "  ┃", "{rows:#?}");
    assert_eq!(rows[10], "", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[10 + usize::from(n)], token(n, 4, 5), "{rows:#?}");
    }
    // The ask stays where it is.
    assert_eq!(rows[23..], text(&grid, 60)[23..], "{rows:#?}");
}

/// A line under a message whose time is told is a turn that ended: the
/// conversation, which the card goes under.
#[test]
fn a_timed_line_under_a_message_is_the_conversation() {
    let grid = screen(
        40,
        &[
            "     ▣  Build · scripted · 3.6s",
            "     ▣  Build · scripted",
        ],
        0,
    );
    assert!(!footer(&grid, 0, 40));
    assert!(footer(&grid, 1, 40));
}

/// Claude Code's working lines and its hint over the box are no part of the
/// conversation: the card goes under the last line that is.
#[test]
fn claude_code_s_working_lines_and_hint_stay_under_the_card() {
    let grid = screen(
        60,
        &[
            "❯ chart first please",
            "",
            "● Here is the chart.",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "✽ Orchestrating… (0s · ↓ 22 tokens)",
            "                                  ◐ medium · /effort",
            "────────────────────────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────────────────────────",
            "  ⏵⏵ auto mode on (shift+tab to cycle)",
        ],
        14,
    );
    let lay = Lay {
        col: 2,
        over: 2,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    // Nothing of the conversation moved.
    assert_eq!(rows[..3], text(&grid, 60)[..3], "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[4 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[13..], text(&grid, 60)[13..]);
}

/// Claude Code writes its tip as `⎿`, a space, a no-break space and `Tip`
/// (as recorded on 2.1.340): that line is a live one like the spinner over
/// it, so the card goes under the conversation's last line, not under the
/// tip, and does not move up once the block lands and the tip goes.
#[test]
fn claude_code_s_tip_with_a_no_break_space_stays_under_the_card() {
    for tip in [
        "  ⎿ \u{a0}Tip: Use /feedback to share",
        "  ⎿  Tip: Use /feedback to share",
    ] {
        let grid = screen(
            60,
            &[
                "❯ chart first please",
                "",
                "● Here is the chart.",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "✽ Burrowing… (0s · ↓ 22 tokens)",
                tip,
                "",
                "────────────────────────────────────────────────────────────",
                "❯",
                "────────────────────────────────────────────────────────────",
                "  ⏵⏵ auto mode on (shift+tab to cycle)",
            ],
            14,
        );
        assert!(live_line(&grid, 11, 60), "{tip:?}");
        let lay = Lay {
            col: 2,
            over: 2,
            under: 0,
        };
        let rows = made(&grid, 4, Some(lay));
        assert_eq!(rows[..3], text(&grid, 60)[..3], "{tip:?} {rows:#?}");
        for n in 1..=4 {
            assert_eq!(
                rows[4 + usize::from(n)],
                token(n, 4, 2),
                "{tip:?} {rows:#?}"
            );
        }
    }
}

/// Claude Code writes the block's fence as its word alone, `tiles`, on the
/// row over the block's first: the rows go right under it.
#[test]
fn claude_code_s_fence_word_opens_the_block() {
    let mut grid = screen(
        60,
        &[
            "❯ chart first please",
            "",
            "● Here is the chart.",
            "",
            "  tiles",
            "",
            "",
            "",
            "",
            "",
            "✽ Burrowing… (0s · ↓ 22 tokens)",
            "  ⎿ \u{a0}Tip: Use /feedback to share",
            "",
            "────────────────────────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────────────────────────",
            "  ⏵⏵ auto mode on (shift+tab to cycle)",
        ],
        14,
    );
    // The cursor in the box, after its mark, as Claude Code leaves it.
    grid.cursor.col = 2;
    assert_eq!(
        region::region(&grid).map(|r| r.shape),
        Ok(region::Shape::Rules)
    );
    let lay = Lay {
        col: 2,
        over: 2,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[..5], text(&grid, 60)[..5], "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[4 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
}

/// Codex writes a space as a blank cell: its working line is told by its
/// words all the same.
#[test]
fn codex_s_working_line_is_told_with_its_spaces_blank() {
    let grid = screen(
        50,
        &["• Working (0s • esc to interrupt)", "• Here is the chart."],
        0,
    );
    assert!(live_line(&grid, 0, 50));
    assert!(!live_line(&grid, 1, 50));
}

/// Pi draws the block's fence shut as soon as the model opens it: the
/// rows go inside.
#[test]
fn pi_s_rows_go_inside_the_fence_it_drew() {
    let grid = screen(
        50,
        &[
            " chart first please",
            "",
            " Here is the chart.",
            "",
            " ```tiles",
            "",
            " ```",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "── ⠧ Working ─────────────────────────────────────",
            "",
            "──────────────────────────────────────────────────",
            "tiles main",
        ],
        15,
    );
    let lay = Lay {
        col: 3,
        over: 2,
        under: 1,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[4], " ```tiles", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[4 + usize::from(n)], token(n, 4, 3), "{rows:#?}");
    }
    assert_eq!(rows[9], " ```", "{rows:#?}");
}

/// An agent that says its view is scrolled up has the conversation's end
/// off screen: no place is made until the person goes back down.
#[test]
fn a_view_the_agent_says_is_scrolled_is_refused() {
    for notice in [
        "                    Jump to bottom (ctrl+End) ↓",
        "          New activity · Back to bottom · esc",
    ] {
        let grid = screen(
            60,
            &[
                "❯ chart first please",
                "",
                "● Here is the chart.",
                notice,
                "",
                "────────────────────────────────────────────────────────────",
                "❯",
                "────────────────────────────────────────────────────────────",
            ],
            6,
        );
        let refused = make(&grid, &look(&grid, 60, 4), 60, &due(4), Near::default());
        assert!(matches!(refused, Err(Refuse::Scrolled)), "{notice}");
    }
}

/// Right of the conversation's edge stands `OpenCode`'s side panel: it is
/// read as no line of the conversation, and stays on its rows while the
/// conversation's rows move.
#[test]
fn the_side_panel_stays_on_its_rows() {
    let rows: Vec<String> = [
        "  ┃",
        "  ┃  chart it",
        "  ┃",
        "",
        "     ⚙ tiles_tiles_chart",
        "",
        "",
        "",
        "",
        "  ┃",
        "  ┃  Build · scripted loop",
        "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
    ]
    .iter()
    .enumerate()
    .map(|(y, line)| format!("{line:30}{}", ["Title", "Context", "$0.00 spent"][y % 3]))
    .collect();
    let lines: Vec<&str> = rows.iter().map(String::as_str).collect();
    let grid = screen(50, &lines, 10);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let made = make(
        &grid,
        &look(&grid, 30, 4),
        30,
        &due(4),
        Near {
            lay: Some(lay),
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    for y in 0..grid.rows {
        let right: String = row_text(&made.grid, y, 50).chars().skip(30).collect();
        let was: String = row_text(&grid, y, 50).chars().skip(30).collect();
        assert_eq!(right, was, "row {y}");
    }
    // Three blank rows of room over the box, one kept: the conversation
    // goes up by two.
    let left = text(&made.grid, 30);
    assert_eq!(left[2], "     ⚙ tiles_tiles_chart", "{left:#?}");
    assert_eq!(left[4], token(1, 4, 5), "{left:#?}");
}

/// A block already whole needs no place.
#[test]
fn a_whole_block_needs_no_place() {
    let mut lines = vec!["❯ chart it", "", "● Here is the chart.", "", "  tiles"];
    let tokens: Vec<String> = (1..=4).map(|n| token(n, 4, 2)).collect();
    lines.extend(tokens.iter().map(String::as_str));
    lines.extend([
        "",
        "────────────────────────────────────────",
        "❯",
        "────────────────────────────────────────",
    ]);
    let grid = screen(40, &lines, 11);
    let made = make(&grid, &look(&grid, 40, 4), 40, &due(4), Near::default());
    assert!(matches!(made, Ok(None)), "{made:?}");
}

/// A block part typed takes its rows to come under the rows typed; a row
/// half typed is one of them.
#[test]
fn a_block_part_typed_takes_its_rows_to_come_under_it() {
    let mut lines = vec!["❯ chart it", "", "● Here is the chart.", "", "  tiles"];
    let tokens: Vec<String> = (1..=2).map(|n| token(n, 4, 2)).collect();
    lines.extend(tokens.iter().map(String::as_str));
    lines.push("  [tile:a1b2");
    lines.extend([
        "",
        "",
        "",
        "",
        "────────────────────────────────────────",
        "❯",
        "────────────────────────────────────────",
    ]);
    let grid = screen(40, &lines, 13);
    let rows = made(&grid, 4, None);
    for n in 1..=4 {
        assert_eq!(rows[4 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[9], "", "{rows:#?}");
    assert_eq!(rows[13..], text(&grid, 40)[13..]);
}

/// The same block where the model's stream stopped right after the `[`
/// that opens its next row: that row is half typed too, so the card is
/// made as with the token half typed, and no line goes off the top for a
/// row the block already holds. The conversation fills the screen to its
/// box, with no blank row at its foot to take.
#[test]
fn a_lone_bracket_under_a_part_typed_block_is_its_next_row() {
    let made_with = |next: &str| {
        let mut lines = vec!["❯ chart it", "", "● Here is the chart.", "", "  tiles"];
        let tokens: Vec<String> = (1..=2).map(|n| token(n, 4, 2)).collect();
        lines.extend(tokens.iter().map(String::as_str));
        lines.push(next);
        lines.extend([
            "",
            "",
            "────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────",
        ]);
        let grid = screen(40, &lines, 11);
        (made(&grid, 4, None), text(&grid, 40))
    };
    let (lone, was) = made_with("  [");
    assert_eq!(lone[..5], was[..5], "the conversation moved up: {lone:#?}");
    for n in 1..=4 {
        assert_eq!(lone[4 + usize::from(n)], token(n, 4, 2), "{lone:#?}");
    }
    let (half, _) = made_with("  [tile:a1b2");
    assert_eq!(lone, half);
}

/// `OpenCode`'s first chart as a model streams its block: two rows typed,
/// then a chunk that ends right after the `[` of the third, then the third
/// whole. Each frame makes the same grid, on a fresh screen and on a full
/// one: the card and the conversation stand still, with no bounce up for
/// the `[` and back down once the token is whole.
#[test]
fn a_block_streamed_to_a_lone_bracket_makes_the_same_grid() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let frame = |said: usize, next: &str| {
        let mut lines: Vec<String> = (1..=said).map(|n| format!("     line {n}")).collect();
        lines.extend(
            [
                "",
                "     ⚙ tiles_tiles_chart [v=1]",
                "",
                "     Here is the chart.",
                "",
            ]
            .map(String::from),
        );
        lines.extend([token(1, 4, 5), token(2, 4, 5), next.to_owned()]);
        lines.extend(["", "     ▣  Build · scripted"].map(String::from));
        let box_at = 24 - 4;
        lines.resize(lines.len().max(box_at), String::new());
        let lines = lines[lines.len() - box_at..].to_vec();
        let mut all = lines;
        all.extend(
            [
                "  ┃",
                "  ┃  Build · scripted loop",
                "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
                "   ⬝⬝⬝⬝⬝■■■  esc interrupt",
            ]
            .map(String::from),
        );
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        screen(60, &all, 21)
    };
    for said in [0, 30] {
        let at = |ms: u64| Duration::from_millis(ms);
        let mut scene = Scene::default();
        scene.ahead_cards(true);
        scene.expect(CARD);
        let mut card = two_cards;
        let mut made = |next: &str, ms: u64| {
            let grid = frame(said, next);
            let made = scene.make_ahead(&grid, 60, &mut card, at(ms));
            text(&made.expect("made"), 60)
        };
        let two = made("", 0);
        let lone = made("     [", 50);
        assert_eq!(lone, two, "said {said}: the `[` moved the conversation");
        let three = made(&token(3, 4, 5), 150);
        assert_eq!(three, two, "said {said}");
    }
}

/// A card taller than the room moves the conversation up by what it
/// lacks, and no more.
#[test]
fn a_card_taller_than_the_room_moves_the_conversation_up_by_what_it_lacks() {
    let grid = screen(
        40,
        &[
            "❯ one",
            "",
            "● two",
            "",
            "❯ chart it",
            "",
            "● Here is the chart.",
            "",
            "",
            "────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────",
        ],
        10,
    );
    let lay = Lay {
        col: 2,
        over: 2,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    // Six rows needed, one blank row taken: five lines go off the top.
    assert_eq!(rows[0], "", "{rows:#?}");
    assert_eq!(rows[1], "● Here is the chart.", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[3 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[9..], text(&grid, 40)[9..]);
}

/// A turn that ended with no block leaves its card under the line it stood
/// under: a question typed next goes under the card, not over it.
#[test]
fn a_card_whose_turn_ended_stays_under_its_line() {
    let before = screen(
        40,
        &[
            "❯ chart it",
            "",
            "● Here is the chart.",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            "────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────",
        ],
        11,
    );
    let lay = Lay {
        col: 2,
        over: 1,
        under: 0,
    };
    let first = make(
        &before,
        &look(&before, 40, 4),
        40,
        &due(4),
        Near {
            lay: Some(lay),
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    let anchor = first.ended.expect("the turn ended");
    assert_eq!(
        anchor,
        (
            String::from("❯ chart it"),
            String::from("● Here is the chart.")
        )
    );
    let after = screen(
        40,
        &[
            "❯ chart it",
            "",
            "● Here is the chart.",
            "",
            "❯ and now?",
            "",
            "",
            "",
            "",
            "",
            "────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────",
        ],
        11,
    );
    let made = make(
        &after,
        &look(&after, 40, 4),
        40,
        &due(4),
        Near {
            lay: Some(lay),
            anchor: Some(&anchor),
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    // The question takes a row of the room: the conversation, the card
    // with it, goes up by that row.
    let rows = text(&made.grid, 40);
    assert_eq!(rows[0], "", "{rows:#?}");
    assert_eq!(rows[1], "● Here is the chart.", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[2 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
    assert_eq!(rows[8], "❯ and now?", "{rows:#?}");
    assert_eq!(rows[10..], text(&after, 40)[10..]);
}

/// The card's line gone off the screen's top, the card is gone with it.
#[test]
fn a_card_whose_line_went_off_the_top_is_gone() {
    let grid = screen(
        40,
        &[
            "❯ next",
            "",
            "● more",
            "",
            "",
            "",
            "────────────────────────────────────────",
            "❯",
            "────────────────────────────────────────",
        ],
        7,
    );
    let anchor = (
        String::from("❯ chart it"),
        String::from("● Here is the chart."),
    );
    let made = make(
        &grid,
        &look(&grid, 40, 4),
        40,
        &due(4),
        Near {
            anchor: Some(&anchor),
            ..Near::default()
        },
    );
    assert!(matches!(made, Err(Refuse::Gone)), "{made:?}");
}

/// The agent writes on the line its card stands under after a second with
/// no sign of work, so that the turn was taken for ended: its turn went on,
/// the line is written on, not as it was, and the card follows the
/// conversation's end, its rows from the block's first row as it is typed.
/// Were it dropped there, a hold begun with the block's first row on that
/// frame laid the agent's rows against the card's grid and showed a line
/// twice. Found by the tear model (`composed-screen`, `OpenCode`, a
/// second's pause after the first letter of the line over the block).
#[test]
fn a_card_follows_the_end_once_its_line_is_written_on_after_its_turn_seemed_to_end() {
    let foot = ["", "  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", "spin 1"];
    let opencode = |talk: &[String]| {
        let mut lines: Vec<&str> = talk.iter().map(String::as_str).collect();
        lines.extend(foot);
        screen(58, &lines, 12)
    };
    let said = |from: u16| (from..=10).map(|i| format!("  line {i}"));
    let mut talk: Vec<String> = said(2).collect();
    talk.push("  H".into());
    let quiet = opencode(&talk);
    let first = make(&quiet, &look(&quiet, 58, 6), 58, &due(6), Near::default())
        .expect("made")
        .expect("a place");
    let anchor = first
        .ended
        .expect("no sign of work: the turn taken for ended");
    assert_eq!(anchor, (String::from("line 10"), String::from("H")));
    assert!(!written_on(&quiet, 58, &anchor), "the line as it was");
    let mut talk: Vec<String> = said(3).collect();
    talk.extend(["  Here is the chart.", "  [t"].map(String::from));
    let written = opencode(&talk);
    assert!(written_on(&written, 58, &anchor), "the line written on");
    let made = make(
        &written,
        &look(&written, 58, 6),
        58,
        &due(6),
        Near::default(),
    )
    .expect("made")
    .expect("a place");
    let rows = text(&made.grid, 58);
    let tokens = token_rows(&made.grid, "a1b2c3");
    assert_eq!(tokens.len(), 6, "{rows:#?}");
    assert_eq!(
        line_over(&rows, tokens[0]),
        Some("  Here is the chart."),
        "{rows:#?}"
    );
    for (i, y) in tokens.iter().enumerate() {
        let n = u16::try_from(i).unwrap() + 1;
        assert_eq!(rows[*y], token(n, 6, 2), "{rows:#?}");
    }
    let said: Vec<&String> = rows.iter().filter(|r| r.starts_with("  line ")).collect();
    let mut once = said.clone();
    once.dedup();
    assert_eq!(said, once, "{rows:#?}");
    assert_eq!(rows[10..], text(&written, 58)[10..], "{rows:#?}");
}

/// The block's first row half typed under the conversation: the rows go
/// from that row, so the block lands where its card stands. Found by the
/// tear model (`composed-screen`, Pi, a resize while `[t` was typed).
#[test]
fn a_first_row_half_typed_is_the_cards_first_row() {
    let rule = "─".repeat(58);
    let mut lines: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
    lines.push("  Here is the chart.".into());
    lines.push("  [t".into());
    lines.extend(["", ""].map(String::from));
    lines.extend([
        String::new(),
        rule.clone(),
        String::new(),
        rule,
        "tiles main".into(),
        "0.1%".into(),
    ]);
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let grid = screen(58, &refs, 16);
    // The rows typed over it go up, its box stays.
    let rows = made(&grid, 6, None);
    let said = rows
        .iter()
        .position(|r| r == "  Here is the chart.")
        .expect("said");
    for n in 1..=6 {
        assert_eq!(rows[said + usize::from(n)], token(n, 6, 2), "{rows:#?}");
    }
    assert_eq!(rows[..said], text(&grid, 58)[10 - said..10], "{rows:#?}");
    assert_eq!(rows[14..], text(&grid, 58)[14..]);
}

/// The block's first row typed whole with the agent's text beside it, as a
/// capture of `OpenCode` on a Mac has it: that row stays the agent's, the
/// card's other rows go under it, so the card stands where it will once the
/// block is typed, not a row lower first.
#[test]
fn a_first_row_with_text_beside_it_stays_the_agents() {
    let rule = "─".repeat(58);
    let first = format!("{}   W3 during the outage", token(1, 6, 2));
    let mut lines: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
    lines.push("  Here is the chart.".into());
    lines.push(first.clone());
    lines.extend(["", ""].map(String::from));
    lines.extend([
        String::new(),
        rule.clone(),
        String::new(),
        rule,
        "tiles main".into(),
        "0.1%".into(),
    ]);
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let grid = screen(58, &refs, 16);
    let rows = made(&grid, 6, None);
    let at = rows
        .iter()
        .position(|r| *r == first)
        .expect("the row with text");
    for n in 2..=6 {
        assert_eq!(rows[at + usize::from(n) - 1], token(n, 6, 2), "{rows:#?}");
    }
    assert_eq!(rows[at - 1], "  Here is the chart.", "{rows:#?}");
    assert_eq!(rows[14..], text(&grid, 58)[14..]);
}

/// The row after one with text beside it half typed: it is the card's
/// second row, so the card stays where it stood.
#[test]
fn a_row_half_typed_under_one_with_text_is_the_next_row() {
    let rule = "─".repeat(58);
    let first = format!("{}   W3 during the outage", token(1, 6, 2));
    let mut lines: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
    lines.push("  Here is the chart.".into());
    lines.push(first.clone());
    lines.push("  [tile:a1b".into());
    lines.extend([""].map(String::from));
    lines.extend([
        String::new(),
        rule.clone(),
        String::new(),
        rule,
        "tiles main".into(),
        "0.1%".into(),
    ]);
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let grid = screen(58, &refs, 16);
    let rows = made(&grid, 6, None);
    let at = rows
        .iter()
        .position(|r| *r == first)
        .expect("the row with text");
    for n in 2..=6 {
        assert_eq!(rows[at + usize::from(n) - 1], token(n, 6, 2), "{rows:#?}");
    }
}

/// The fence that opens the block typed: the rows go right under it.
#[test]
fn an_open_fence_takes_the_rows_right_under_it() {
    let lines = [
        "❯ chart it",
        "",
        "  Here is the chart.",
        "  ```tiles",
        "",
        "",
        "",
        "",
        "",
        "",
        "────────────────────────────────────────",
        "❯",
        "────────────────────────────────────────",
    ];
    let grid = screen(40, &lines, 11);
    let lay = Lay {
        col: 2,
        over: 1,
        under: 0,
    };
    let rows = made(&grid, 4, Some(lay));
    assert_eq!(rows[3], "  ```tiles", "{rows:#?}");
    for n in 1..=4 {
        assert_eq!(rows[3 + usize::from(n)], token(n, 4, 2), "{rows:#?}");
    }
}

/// The scene keeps a card under its line only once the agent has shown no
/// sign of working for a second: until then the card follows the
/// conversation's end, and after it a question typed next goes under it.
#[test]
fn the_scene_keeps_a_card_under_its_line_a_second_after_the_turn_ends() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let rule = "────────────────────────────────────────";
    let talk = |extra: &[&'static str]| {
        let mut lines = vec!["❯ chart it", "", "● Here is the chart."];
        lines.extend_from_slice(extra);
        lines.resize(13, "");
        lines.extend([rule, "❯", rule]);
        screen(40, &lines, 14)
    };
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = |id: &str| {
        (id == "a1b2c3").then_some(Card {
            id: CARD,
            cols: 30,
            rows: 4,
        })
    };
    let first_token = |g: &Grid| {
        text(g, 40)
            .iter()
            .position(|r| r.contains("[tile:a1b2c3 01/04]"))
    };
    let quiet = talk(&[]);
    let at = |ms: u64| Duration::from_millis(ms);
    let made = scene
        .make_ahead(&quiet, 40, &mut card, at(0))
        .expect("made");
    let under = first_token(&made).expect("shown");
    // Within the second, the end of the conversation is still the card's.
    let asked = talk(&["", "❯ and now?"]);
    let made = scene
        .make_ahead(&asked, 40, &mut card, at(500))
        .expect("made");
    let rows = text(&made, 40);
    let asked_at = rows.iter().position(|r| r == "❯ and now?").expect("asked");
    assert!(first_token(&made) > Some(asked_at.max(under)), "{rows:#?}");
    // A second quiet, the card stays under its line.
    let made = scene
        .make_ahead(&quiet, 40, &mut card, at(600))
        .expect("made");
    assert_eq!(first_token(&made), Some(under));
    let made = scene
        .make_ahead(&quiet, 40, &mut card, at(1700))
        .expect("made");
    assert_eq!(first_token(&made), Some(under));
    let made = scene
        .make_ahead(&asked, 40, &mut card, at(1800))
        .expect("made");
    let rows = text(&made, 40);
    let token = first_token(&made).expect("shown");
    let over = rows[..token].iter().rev().find(|r| !r.is_empty());
    assert_eq!(
        over.map(String::as_str),
        Some("● Here is the chart."),
        "{rows:#?}"
    );
    let asked_at = rows.iter().position(|r| r == "❯ and now?").expect("asked");
    assert!(asked_at > token + 3, "{rows:#?}");
}

/// The rows of `grid` with a token of card `id`, top first.
fn token_rows(grid: &Grid, id: &str) -> Vec<usize> {
    let token = format!("[tile:{id} ");
    text(grid, grid.cols)
        .iter()
        .enumerate()
        .filter(|(_, r)| r.contains(&token))
        .map(|(y, _)| y)
        .collect()
}

/// The nearest row over row `y` of `rows` with text.
fn line_over(rows: &[String], y: usize) -> Option<&str> {
    rows[..y]
        .iter()
        .rev()
        .find(|r| !r.is_empty())
        .map(String::as_str)
}

/// Two chart tools that return in one turn: both cards stand whole at
/// once, the first returned first and the other under it, Claude Code's
/// blank row and label over each, whatever their ids. Neither waits for
/// the other's block, and no line of the conversation is covered.
#[test]
fn two_cards_due_at_once_both_stand_in_the_order_their_tools_returned() {
    use std::time::Duration;

    use super::super::scene::Scene;

    // The card that returned first has the higher id.
    const FIRST: CardId = 0x00ff_0001;
    const SECOND: CardId = 0x0000_0002;
    let rule = "────────────────────────────────────────";
    let mut lines = vec!["❯ chart both", "", "● Here are both."];
    lines.resize(21, "");
    lines.extend([rule, "❯", rule]);
    let grid = screen(40, &lines, 22);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(FIRST);
    scene.expect(SECOND);
    let mut card = |id: &str| match id {
        "ff0001" => Some(Card {
            id: FIRST,
            cols: 30,
            rows: 3,
        }),
        "000002" => Some(Card {
            id: SECOND,
            cols: 30,
            rows: 4,
        }),
        _ => None,
    };
    let made = scene
        .make_ahead(&grid, 40, &mut card, Duration::ZERO)
        .expect("made");
    let rows = text(&made, 40);
    let first = token_rows(&made, "ff0001");
    let second = token_rows(&made, "000002");
    assert_eq!(first.len(), 3, "{rows:#?}");
    assert_eq!(second.len(), 4, "{rows:#?}");
    for (n, y) in (1..).zip(&first) {
        assert_eq!(rows[*y], format!("  [tile:ff0001 {n:02}/03]"), "{rows:#?}");
    }
    for (n, y) in (1..).zip(&second) {
        assert_eq!(rows[*y], format!("  [tile:000002 {n:02}/04]"), "{rows:#?}");
    }
    // In one run each, the second under the first with a blank row and
    // the label's row between.
    assert_eq!(
        first,
        vec![first[0], first[0] + 1, first[0] + 2],
        "{rows:#?}"
    );
    assert_eq!(second[0], first[2] + 3, "{rows:#?}");
    assert_eq!(second, (second[0]..second[0] + 4).collect::<Vec<_>>());
    assert_eq!(line_over(&rows, first[0]), Some("● Here are both."));
    assert_eq!(rows[first[0] - 2..first[0]], ["", ""], "{rows:#?}");
    assert_eq!(rows[first[2] + 1..second[0]], ["", ""], "{rows:#?}");
    // Every line of the conversation stands, in its order, and the box.
    let said: Vec<&String> = rows.iter().filter(|r| r.starts_with(['❯', '●'])).collect();
    assert_eq!(said, ["❯ chart both", "● Here are both.", "❯"], "{rows:#?}");
    assert_eq!(rows[21..], text(&grid, 40)[21..]);
}

/// A card whose turn ended with no block stays under its line; a newer
/// card goes after it, at the conversation's end, under what was said
/// since.
#[test]
fn a_newer_card_goes_after_one_that_stays_under_its_line() {
    use std::time::Duration;

    use super::super::scene::Scene;

    const NEWER: CardId = 0x0000_0007;
    let rule = "────────────────────────────────────────";
    // The working line, when the agent works, right over its box.
    let talk = |extra: &[&'static str], working: &'static str| {
        let mut lines = vec!["❯ chart it", "", "● Here is the chart."];
        lines.extend_from_slice(extra);
        lines.resize(24, "");
        lines.extend([working, rule, "❯", rule]);
        screen(40, &lines, 26)
    };
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = |id: &str| match id {
        "a1b2c3" => Some(Card {
            id: CARD,
            cols: 30,
            rows: 4,
        }),
        "000007" => Some(Card {
            id: NEWER,
            cols: 30,
            rows: 3,
        }),
        _ => None,
    };
    let quiet = talk(&[], "");
    scene
        .make_ahead(&quiet, 40, &mut card, at(0))
        .expect("made");
    // A second quiet: the turn ended, the card stays under its line.
    scene
        .make_ahead(&quiet, 40, &mut card, at(1100))
        .expect("made");
    scene.expect(NEWER);
    let asked = talk(
        &["", "❯ and another", "", "● Here is another."],
        "✻ Thinking… (esc to interrupt)",
    );
    let made = scene
        .make_ahead(&asked, 40, &mut card, at(1200))
        .expect("made");
    let rows = text(&made, 40);
    let kept = token_rows(&made, "a1b2c3");
    let newer = token_rows(&made, "000007");
    assert_eq!(kept.len(), 4, "{rows:#?}");
    assert_eq!(newer.len(), 3, "{rows:#?}");
    assert_eq!(line_over(&rows, kept[0]), Some("● Here is the chart."));
    let asked_at = rows
        .iter()
        .position(|r| r == "❯ and another")
        .expect("asked");
    let said_at = rows
        .iter()
        .position(|r| r == "● Here is another.")
        .expect("said");
    assert!(kept[3] < asked_at && asked_at < said_at, "{rows:#?}");
    assert_eq!(line_over(&rows, newer[0]), Some("● Here is another."));
    assert!(newer[0] > said_at, "{rows:#?}");
    // Nothing of the conversation is lost, the working line and the box
    // stay under the cards.
    for line in ["❯ chart it", "● Here is the chart."] {
        assert!(rows.iter().any(|r| r == line), "{line}: {rows:#?}");
    }
    let working = rows
        .iter()
        .position(|r| r.starts_with('✻'))
        .expect("working");
    assert!(working > newer[2], "{rows:#?}");
    assert_eq!(rows[25..], text(&asked, 40)[25..]);
}

/// `OpenCode`'s screen of 16 rows and 50 columns: the 12 lines of `all`
/// that end `scroll` lines up from its last, over its box, with "esc
/// interrupt" under it while it `works`.
fn opencode(all: &[String], scroll: usize, works: bool) -> Grid {
    let end = all.len() - scroll;
    let mut lines: Vec<&str> = all[end - 12..end].iter().map(String::as_str).collect();
    lines.extend([
        "  ┃",
        "  ┃  Build · scripted loop",
        "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
        if works {
            "   ⬝⬝⬝■■■  esc interrupt"
        } else {
            ""
        },
    ]);
    screen(50, &lines, 13)
}

/// Twenty lines of talk, then `more`.
fn talk(more: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = (1..=20).map(|n| format!("     line {n}")).collect();
    all.extend(more.iter().map(|s| (*s).to_owned()));
    all
}

/// The card of the tests, 4 rows, and card 000007 of 3.
fn two_cards(id: &str) -> Option<Card> {
    match id {
        "a1b2c3" => Some(Card {
            id: CARD,
            cols: 30,
            rows: 4,
        }),
        "000007" => Some(Card {
            id: 7,
            cols: 30,
            rows: 3,
        }),
        _ => None,
    }
}

/// Asserts the card of the tests stands whole on `made`, under `line`.
fn stands_under(made: &Grid, line: &str) {
    let rows = text(made, made.cols);
    let first = token_rows(made, "a1b2c3");
    assert_eq!(first.len(), 4, "{rows:#?}");
    assert_eq!(line_over(&rows, first[0]), Some(line), "{rows:#?}");
}

/// `OpenCode` scrolls its own view on the wheel, with no mark of it: the
/// card stays under the line it stood under, is off the view with that
/// line, and is back in its place when the view is back at the bottom. The
/// view's last line is never taken for the conversation's end.
#[test]
fn a_wheeled_view_keeps_the_card_under_its_line_or_off_with_it() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = talk(&["", "     Here it is.", "", "     ▣  Build · scripted"]);
    let view = |scroll: usize| opencode(&all, scroll, true);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let made = scene
        .make_ahead(&view(0), 50, &mut card, at(0))
        .expect("made");
    stands_under(&made, "     Here it is.");
    scene.wheel_over(&view(0), 50, at(100));
    // The conversation moved down by two: its line is lower, the card
    // under it.
    let made = scene
        .make_ahead(&view(2), 50, &mut card, at(250))
        .expect("made");
    stands_under(&made, "     Here it is.");
    // Its line under the view: the card is off with it, not under the
    // view's last line, however long the person reads there.
    scene.wheel_over(&view(2), 50, at(800));
    assert_eq!(scene.make_ahead(&view(4), 50, &mut card, at(950)), None);
    scene.wheel_over(&view(4), 50, at(1100));
    for ms in [1250, 2000, 3000] {
        assert_eq!(
            scene.make_ahead(&view(8), 50, &mut card, at(ms)),
            None,
            "{ms}"
        );
    }
    // Back at the bottom, the card is back in its place.
    scene.wheel_over(&view(8), 50, at(3100));
    let made = scene
        .make_ahead(&view(0), 50, &mut card, at(3250))
        .expect("made");
    stands_under(&made, "     Here it is.");
}

/// The line the conversation ended with was still being written when the
/// person wheeled: shown finished, the view is back at its end.
#[test]
fn a_line_finished_after_the_wheel_is_the_end_again() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let footer = "     ▣  Build · scripted";
    let writing = talk(&["", "     Here it", "", footer]);
    let written = talk(&["", "     Here it is, the chart.", "", footer]);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let made = scene
        .make_ahead(&opencode(&writing, 0, true), 50, &mut card, at(0))
        .expect("made");
    stands_under(&made, "     Here it");
    scene.wheel_over(&opencode(&writing, 0, true), 50, at(100));
    let up = opencode(&writing, 4, true);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.wheel_over(&up, 50, at(300));
    for ms in [450, 1200] {
        let made = scene
            .make_ahead(&opencode(&written, 0, true), 50, &mut card, at(ms))
            .expect("made");
        stands_under(&made, "     Here it is, the chart.");
    }
}

/// The agent wrote more than a screen while the view was up: the line the
/// conversation ended with is above the view's top when the person comes
/// back, and the next line the agent writes at the view's end ends the
/// wheel.
#[test]
fn a_line_written_at_the_view_s_end_ends_the_wheel() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let footer = "     ▣  Build · scripted";
    let before = talk(&["", "     Here it is.", "", footer]);
    let more = |n: usize| {
        let mut all = talk(&["", "     Here it is."]);
        all.extend((1..=n).map(|k| format!("     more {k}")));
        all.extend([String::new(), footer.to_owned()]);
        all
    };
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    scene
        .make_ahead(&opencode(&before, 0, true), 50, &mut card, at(0))
        .expect("made");
    scene.wheel_over(&opencode(&before, 0, true), 50, at(100));
    let up = opencode(&before, 4, true);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    // Back down, past a screen the agent wrote: its old end is gone.
    scene.wheel_over(&up, 50, at(400));
    let down = opencode(&more(20), 0, true);
    assert_eq!(scene.make_ahead(&down, 50, &mut card, at(550)), None);
    let made = scene
        .make_ahead(&opencode(&more(21), 0, true), 50, &mut card, at(1200))
        .expect("made");
    stands_under(&made, "     more 21");
}

/// A card whose line is off the wheeled view stops no card due after it: a
/// newer card whose block is typed in view stands there.
#[test]
fn a_card_off_the_view_stops_no_card_after_it() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = talk(&[
        "",
        "     Let me chart both.",
        "",
        "     [tile:000007 01/03]",
        "",
        "     I could not finish.",
    ]);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    scene.expect(7);
    let mut card = two_cards;
    // The turn ended a second ago: the card stays under its line.
    for ms in [0, 1100] {
        let made = scene
            .make_ahead(&opencode(&all, 0, false), 50, &mut card, at(ms))
            .expect("made");
        stands_under(&made, "     I could not finish.");
    }
    scene.wheel_over(&opencode(&all, 0, false), 50, at(1200));
    let made = scene
        .make_ahead(&opencode(&all, 2, false), 50, &mut card, at(1350))
        .expect("made");
    let rows = text(&made, 50);
    assert!(token_rows(&made, "a1b2c3").is_empty(), "{rows:#?}");
    let newer = token_rows(&made, "000007");
    assert_eq!(newer.len(), 3, "{rows:#?}");
    assert_eq!(
        line_over(&rows, newer[0]),
        Some("     Let me chart both."),
        "{rows:#?}"
    );
}

/// The person wheeled the view up before the tool returned: the card is
/// never under the view's last line, an old message's, and stands in its
/// place once the view is back at the bottom.
#[test]
fn a_card_due_while_the_view_is_up_waits_for_the_bottom() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = talk(&["", "     Here it is.", "", "     ▣  Build · scripted"]);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    assert_eq!(
        scene.make_ahead(&opencode(&all, 0, true), 50, &mut card, at(0)),
        None
    );
    scene.wheel_over(&opencode(&all, 0, true), 50, at(100));
    let up = opencode(&all, 4, true);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.expect(CARD);
    for ms in [300, 2000] {
        assert_eq!(scene.make_ahead(&up, 50, &mut card, at(ms)), None, "{ms}");
    }
    scene.wheel_over(&up, 50, at(2100));
    let made = scene
        .make_ahead(&opencode(&all, 0, true), 50, &mut card, at(2250))
        .expect("made");
    stands_under(&made, "     Here it is.");
}

/// A block part typed, its rows seen, then the view held off the
/// conversation's end for more than a second, by Tiles' own scroll or by
/// the agent's own mark that its view is scrolled: back at the bottom, the
/// card is still due and stands whole with its typed rows.
#[test]
fn a_view_held_off_the_end_keeps_a_typed_card_due() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let rule = "────────────────────────────────────────";
    let mut lines = vec!["❯ chart it", "", "● Here is the chart.", "", "  tiles"];
    let tokens: Vec<String> = (1..=2).map(|n| token(n, 4, 2)).collect();
    lines.extend(tokens.iter().map(String::as_str));
    lines.resize(12, "");
    lines.extend([rule, "❯", rule]);
    let typed = screen(40, &lines, 13);
    let older: Vec<String> = (1..=15).map(|n| format!("  line {n}")).collect();
    let older: Vec<&str> = older.iter().map(String::as_str).collect();
    let mut scrolled = screen(40, &older, 14);
    scrolled.up = 6;
    let mut marked = older.clone();
    marked[11] = "        Jump to bottom (ctrl+End) ↓";
    let marked = screen(40, &marked, 14);
    let at = |ms: u64| Duration::from_millis(ms);
    for (name, away) in [("scrolled", &scrolled), ("marked", &marked)] {
        let mut scene = Scene::default();
        scene.ahead_cards(true);
        scene.expect(CARD);
        let mut card = |id: &str| {
            (id == "a1b2c3").then_some(Card {
                id: CARD,
                cols: 30,
                rows: 4,
            })
        };
        let made = scene
            .make_ahead(&typed, 40, &mut card, at(0))
            .expect("made");
        assert_eq!(token_rows(&made, "a1b2c3"), [5, 6, 7, 8], "{name}");
        for ms in [100, 600, 1200, 1600] {
            assert_eq!(
                scene.make_ahead(away, 40, &mut card, at(ms)),
                None,
                "{name} {ms}"
            );
        }
        let made = scene
            .make_ahead(&typed, 40, &mut card, at(1700))
            .expect(name);
        let rows = text(&made, 40);
        for n in 1..=4 {
            assert_eq!(
                rows[4 + usize::from(n)],
                token(n, 4, 2),
                "{name}: {rows:#?}"
            );
        }
        assert_eq!(rows[12..], text(&typed, 40)[12..], "{name}");
    }
}

/// `OpenCode` 2's screen of `rows` rows and 50 columns: the lines of `all`
/// from `top` (`None` for the view at the conversation's end), over its row
/// for the state of its view, `mark` at that row's right (or blank), then
/// its box with the person's `typed` lines and "esc interrupt" under it.
fn opencode2(all: &[String], top: Option<usize>, mark: &str, typed: &[&str], rows: u16) -> Grid {
    let n = usize::from(rows) - 5 - typed.len();
    let start = top.unwrap_or(all.len() - n);
    let mut lines: Vec<String> = all[start..start + n].to_vec();
    lines.push(if mark.is_empty() {
        String::new()
    } else {
        format!("{mark:>48}")
    });
    lines.push("  ┃".into());
    lines.extend(typed.iter().map(|t| format!("  ┃  {t}")));
    lines.push("  ┃  Build · scripted loop".into());
    lines.push(format!("  ╹{}", "▀".repeat(29)));
    lines.push("   ⬝⬝⬝■■■  esc interrupt".into());
    let cursor = u16::try_from(n + 1 + typed.len()).unwrap();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    screen(50, &lines, cursor)
}

/// `OpenCode` 1's screen as [`opencode2`]'s, with no row for the state of
/// its view: the conversation's lines right over its box.
fn opencode1(all: &[String], top: Option<usize>, typed: &[&str], rows: u16) -> Grid {
    let n = usize::from(rows) - 4 - typed.len();
    let start = top.unwrap_or(all.len() - n);
    let mut lines: Vec<String> = all[start..start + n].to_vec();
    lines.push("  ┃".into());
    lines.extend(typed.iter().map(|t| format!("  ┃  {t}")));
    lines.push("  ┃  Build · scripted loop".into());
    lines.push(format!("  ╹{}", "▀".repeat(29)));
    lines.push("   ⬝⬝⬝■■■  esc interrupt".into());
    let cursor = u16::try_from(n + typed.len()).unwrap();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    screen(50, &lines, cursor)
}

/// `OpenCode` 2's mark that its view is up.
const UP: &str = "Jump to latest ↓";

/// `OpenCode` 2's row for the state of its view tells it: its mark while the
/// view is up or loads the history above, blank at the end. A row over the
/// box with a line of the conversation (`OpenCode` 1, which keeps no such
/// row), its list over the box, or a dialog's rows over that row tell
/// nothing.
#[test]
fn opencode_s_own_row_tells_where_its_view_is() {
    let all = talk(&["", "     Here it is.", "", "     ▣  Build · scripted"]);
    assert_eq!(
        view_mark(&opencode2(&all, Some(3), UP, &[], 16), 50),
        Some(true)
    );
    let loading = "Loading session history…";
    assert_eq!(
        view_mark(&opencode2(&all, Some(0), loading, &[], 16), 50),
        Some(true)
    );
    assert_eq!(
        view_mark(&opencode2(&all, None, "", &[], 16), 50),
        Some(false)
    );
    assert_eq!(
        view_mark(&opencode2(&all, None, "", &["two", "lines"], 16), 50),
        Some(false)
    );
    // A line of the conversation right over the box: no such row.
    assert_eq!(view_mark(&opencode(&all, 0, true), 50), None);
    // Its list over the box, items on its side.
    let mut listed = opencode2(&all, None, "", &[], 16);
    let item = screen(50, &["  ┃ /compact     Compact session          ┃"], 0);
    for y in 10..=11 {
        for x in 0..50 {
            listed.cells[y * 50 + x] = item.cells[x];
        }
    }
    assert_eq!(view_mark(&listed, 50), None);
    // A dialog's blank row over the mark's row, on its own background.
    let mut dialog = opencode2(&all, None, "", &[], 16);
    for x in 10..40 {
        dialog.cells[11 * 50 + x].style.bg = Colour::Rgb(30, 30, 40);
    }
    assert_eq!(view_mark(&dialog, 50), None);
}

/// Lines of talk ending in a block of `OpenCode` 2's with a left border,
/// as its shell output, user message and reasoning parts: the block's
/// last row, its padding, the border alone, right over the mark's row at
/// the end (seen on `OpenCode` 2.6.6, 30 Dec 2026).
fn bordered() -> Vec<String> {
    talk(&["", "  ┃  Here it is.", "  ┃  line 50", "  ┃"])
}

/// With a bordered block last, `OpenCode` 2's row for the state of its
/// view still tells it: blank under the block's padding row at the end,
/// its mark while the view is up.
#[test]
fn opencode_s_own_row_under_a_bordered_block_tells_where_its_view_is() {
    let all = bordered();
    let end = opencode2(&all, None, "", &[], 16);
    assert_eq!(text(&end, 50)[10], "  ┃");
    assert_eq!(view_mark(&end, 50), Some(false));
    let up = opencode2(&all, Some(3), UP, &[], 16);
    assert_eq!(view_mark(&up, 50), Some(true));
}

/// The mark seen, a card due while the view is up, the person wheels back
/// down to a bordered block last: the card stands at the end on that
/// frame, as it stands there for a view that never left it, with no wait
/// for a row of the agent's with no border.
#[test]
fn back_at_the_end_under_a_bordered_block_the_card_stands_at_once() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = bordered();
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    assert_eq!(scene.make_ahead(&end, 50, &mut card, at(0)), None);
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2(&all, Some(3), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.expect(CARD);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(1000)), None);
    scene.wheel_over(&up, 50, at(2000));
    let made = scene
        .make_ahead(&end, 50, &mut card, at(2150))
        .expect("back at the end");
    let mut still = Scene::default();
    still.ahead_cards(true);
    still.expect(CARD);
    let at_end = still.make_ahead(&end, 50, &mut card, at(2150));
    assert_eq!(Some(made), at_end);
}

/// Lines of talk ending in the card's line, then `n` more the agent wrote
/// while the person read above, and its line under the message.
fn more(n: usize) -> Vec<String> {
    let mut all = talk(&["", "     Here it is."]);
    all.extend((1..=n).map(|k| format!("     more {k}")));
    all.extend([String::new(), "     ▣  Build · scripted".to_owned()]);
    all
}

/// The agent wrote more than a screen while the person read above, and
/// they wheel back down with nothing more written: `OpenCode` 2's mark goes
/// on the frame the view is back at the end, and the card stands there at
/// once, not at the agent's next line.
#[test]
fn back_at_the_bottom_by_the_agent_s_mark_the_card_stands_at_once() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let before = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&before, None, "", &[], 16);
    let made = scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    stands_under(&made, "     Here it is.");
    scene.wheel_over(&end, 50, at(100));
    // The view up, its mark drawn after it moved.
    let up = opencode2(&before, Some(8), "", &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(120)), None);
    let up = opencode2(&before, Some(8), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    // Twenty lines come under the view: it stays where it was.
    let written = more(20);
    let up = opencode2(&written, Some(8), UP, &[], 16);
    for ms in [1000, 2000] {
        assert_eq!(scene.make_ahead(&up, 50, &mut card, at(ms)), None, "{ms}");
    }
    scene.wheel_over(&up, 50, at(2900));
    let down = opencode2(&written, Some(12), UP, &[], 16);
    assert_eq!(scene.make_ahead(&down, 50, &mut card, at(3050)), None);
    scene.wheel_over(&down, 50, at(3100));
    let back = opencode2(&written, None, "", &[], 16);
    let made = scene
        .make_ahead(&back, 50, &mut card, at(3250))
        .expect("at once");
    stands_under(&made, "     more 20");
}

/// While the view is up, the person's text wraps in the box, or the window
/// is resized: the view's last line changes with no line written, and the
/// card is never put under it, an old message's. With `OpenCode` 2's mark,
/// the view is up for as long as the mark shows; with `OpenCode` 1, which
/// draws none, a view's end that moves with the box, or after a resize, is
/// not taken for the agent writing at its end.
#[test]
fn a_box_grown_or_a_resize_while_the_view_is_up_puts_no_card_under_an_old_line() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    for (marks, resize) in [(true, false), (true, true), (false, false), (false, true)] {
        let name = format!("mark {marks}, resize {resize}");
        let view = |top: Option<usize>, typed: &[&str], rows: u16| {
            if marks {
                let mark = if top.is_some() { UP } else { "" };
                opencode2(&all, top, mark, typed, rows)
            } else {
                opencode1(&all, top, typed, rows)
            }
        };
        let mut scene = Scene::default();
        scene.ahead_cards(true);
        scene.expect(CARD);
        let mut card = two_cards;
        let end = view(None, &[], 16);
        let made = scene.make_ahead(&end, 50, &mut card, at(0)).expect(&name);
        stands_under(&made, "     Here it is.");
        scene.wheel_over(&end, 50, at(100));
        let up = view(Some(6), &[], 16);
        for ms in [250, 900] {
            assert_eq!(
                scene.make_ahead(&up, 50, &mut card, at(ms)),
                None,
                "{name} {ms}"
            );
        }
        let changed = if resize {
            scene.resized();
            view(Some(6), &[], 14)
        } else {
            view(Some(6), &["words that wrap", "onto two rows"], 16)
        };
        for ms in [1200, 1900, 2600] {
            let made = scene.make_ahead(&changed, 50, &mut card, at(ms));
            assert!(
                made.as_ref()
                    .is_none_or(|m| token_rows(m, "a1b2c3").is_empty()),
                "{name} {ms}: {:#?}",
                made.map(|m| text(&m, 50))
            );
        }
    }
}

/// `OpenCode` takes its mark off at a click on it, or at Enter, and moves
/// its view to the end a moment after: the frame between, the mark gone
/// and the view still up, puts no card under the view's last line. Once
/// that moment is past, the card stands at the end.
#[test]
fn a_mark_gone_at_a_click_waits_for_the_view_to_move() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2(&all, Some(6), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.touched(at(2000));
    let unmarked = opencode2(&all, Some(6), "", &[], 16);
    assert_eq!(scene.make_ahead(&unmarked, 50, &mut card, at(2010)), None);
    assert_eq!(scene.make_ahead(&end, 50, &mut card, at(2060)), None);
    let made = scene
        .make_ahead(&end, 50, &mut card, at(2510))
        .expect("made");
    stands_under(&made, "     Here it is.");
}

/// `OpenCode` 2's mark shown with no wheel, as after a scroll key bound by
/// the person, or a list over its row: the card is off the view while the
/// mark shows, and stays off while the row is covered.
#[test]
fn the_agent_s_mark_alone_takes_the_card_off_the_view() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    let up = opencode2(&all, Some(6), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(1000)), None);
    // A list drawn over the row: nothing told, the card stays off.
    let mut listed = opencode2(&all, Some(6), "", &[], 16);
    let item = screen(50, &["  ┃ /compact     Compact session          ┃"], 0);
    for y in 10..=11 {
        for x in 0..50 {
            listed.cells[y * 50 + x] = item.cells[x];
        }
    }
    assert_eq!(scene.make_ahead(&listed, 50, &mut card, at(2000)), None);
    let made = scene
        .make_ahead(&end, 50, &mut card, at(3000))
        .expect("made");
    stands_under(&made, "     Here it is.");
}

/// The blank rows between the card's first row on `made` and the line over
/// it.
fn gap_over(made: &Grid) -> usize {
    let rows = text(made, made.cols);
    let first = token_rows(made, "a1b2c3")[0];
    rows[..first]
        .iter()
        .rev()
        .take_while(|r| r.trim().is_empty())
        .count()
}

/// The rows between a block and the line over it are learned from a block
/// the agent typed, never from one whose first row stands right under the
/// screen's top row: `OpenCode`'s title is there, no line of the
/// conversation, as when its view is wheeled up to an earlier block or the
/// block goes off the top. The next card stands with the agent's blank row
/// over it, as its block will.
#[test]
fn the_rows_over_a_block_are_not_learned_from_the_screen_s_top_row() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = |ms: u64| Duration::from_millis(ms);
    let block = |rows: &mut Vec<String>| {
        rows.extend((1..=3).map(|n| format!("     [tile:000007 0{n}/03]")));
    };
    let mut a = talk(&["", "     Earlier."]);
    a.push(String::new());
    block(&mut a);
    a.extend(["", "     ▣  Build · scripted", "", "     Here it is."].map(String::from));
    let mut b = vec!["  Title".to_owned()];
    block(&mut b);
    b.extend(["", "     ▣  Build · scripted", "", "     Here it is."].map(String::from));
    b.extend((1..=6).map(|k| format!("     more {k}")));
    let mut c = vec!["  Title".to_owned()];
    c.extend((1..=10).map(|k| format!("     more {k}")));
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let made = scene
        .make_ahead(&opencode2(&a, None, "", &[], 16), 50, &mut card, at(0))
        .expect("made");
    assert_eq!(gap_over(&made), 1, "{:#?}", text(&made, 50));
    let made = scene
        .make_ahead(
            &opencode2(&b, Some(0), "", &[], 16),
            50,
            &mut card,
            at(2000),
        )
        .expect("made");
    assert_eq!(gap_over(&made), 1, "{:#?}", text(&made, 50));
    let made = scene
        .make_ahead(
            &opencode2(&c, Some(0), "", &[], 16),
            50,
            &mut card,
            at(4000),
        )
        .expect("made");
    assert_eq!(gap_over(&made), 1, "{:#?}", text(&made, 50));
}

/// Back at the bottom by `OpenCode` 2's mark, the person's wheel runs on
/// past the end, notch after notch, as a mouse wheel or a trackpad's
/// inertia does: the view does not move, and the card that stands at the
/// end stays there on every frame, the agent writing under it or not.
#[test]
fn notches_past_the_end_keep_the_card_standing() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let before = more(0);
    let written = more(20);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&before, None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2(&written, Some(8), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.wheel_over(&up, 50, at(2900));
    let back = opencode2(&written, None, "", &[], 16);
    let made = scene
        .make_ahead(&back, 50, &mut card, at(3050))
        .expect("back");
    stands_under(&made, "     more 20");
    scene.wheel_over(&back, 50, at(3100));
    for ms in [3150, 3300] {
        let made = scene.make_ahead(&back, 50, &mut card, at(ms));
        stands_under(&made.expect("past the end"), "     more 20");
    }
    let on = more(21);
    let on = opencode2(&on, None, "", &[], 16);
    scene.wheel_over(&back, 50, at(3400));
    for ms in [3450, 3700, 4000] {
        let made = scene.make_ahead(&on, 50, &mut card, at(ms));
        stands_under(&made.expect("past the end, written"), "     more 21");
    }
}

/// Back at the bottom by `OpenCode` 2's mark, a notch past the end, then
/// the person types in the box, key after key, or opens its list over the
/// mark's row: the view never left the end, and the card standing there
/// stays on every frame.
#[test]
fn keys_after_a_notch_past_the_end_keep_the_card_standing() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let before = more(0);
    let written = more(20);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&before, None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2(&written, Some(8), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.wheel_over(&up, 50, at(2900));
    let back = opencode2(&written, None, "", &[], 16);
    let made = scene
        .make_ahead(&back, 50, &mut card, at(3050))
        .expect("back");
    stands_under(&made, "     more 20");
    scene.wheel_over(&back, 50, at(3100));
    for key in [3200, 3500, 3800, 4100] {
        scene.touched(at(key));
        for ms in [key + 50, key + 250] {
            let made = scene.make_ahead(&back, 50, &mut card, at(ms));
            stands_under(&made.expect("typing"), "     more 20");
        }
    }
    scene.touched(at(4400));
    let mut listed = opencode2(&written, None, "", &[], 16);
    let item = screen(50, &["  ┃ /compact     Compact session          ┃"], 0);
    for x in 0..50 {
        listed.cells[11 * 50 + x] = item.cells[x];
    }
    assert_eq!(view_mark(&listed, 50), None);
    for ms in [4450, 4700, 5200] {
        let made = scene.make_ahead(&listed, 50, &mut card, at(ms));
        stands_under(&made.expect("its list open"), "     more 20");
    }
}

/// A scene at `OpenCode` 2's end after the person wheeled up and back
/// down past twenty lines written, the card standing under the last, then
/// one notch past the end at 3100 ms.
fn notched_past_the_end() -> super::super::scene::Scene {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&more(0), None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    scene.wheel_over(&end, 50, at(100));
    let written = more(20);
    let up = opencode2(&written, Some(8), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.wheel_over(&up, 50, at(2900));
    let back = opencode2(&written, None, "", &[], 16);
    let made = scene
        .make_ahead(&back, 50, &mut card, at(3050))
        .expect("back");
    stands_under(&made, "     more 20");
    scene.wheel_over(&back, 50, at(3100));
    scene
}

/// After a notch past the end, the person types key after key, under
/// 500 ms apart, while the agent writes more than a view's height: the
/// view is at the end all along, and once 500 ms is past the notch the
/// card stands under the conversation's new end on every frame.
#[test]
fn keys_after_a_notch_past_the_end_follow_the_agent_s_writing() {
    use std::time::Duration;

    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = notched_past_the_end();
    let mut card = two_cards;
    let back = opencode2(&more(20), None, "", &[], 16);
    scene.touched(at(3200));
    stands_under(
        &scene
            .make_ahead(&back, 50, &mut card, at(3250))
            .expect("3250"),
        "     more 20",
    );
    scene.touched(at(3500));
    for (key, ms, n) in [
        (3800, 3700, 35),
        (4100, 3900, 45),
        (4400, 4200, 60),
        (4700, 4500, 70),
        (5000, 4800, 80),
    ] {
        let view = opencode2(&more(n), None, "", &[], 16);
        let made = scene.make_ahead(&view, 50, &mut card, at(ms));
        stands_under(&made.expect("typing"), &format!("     more {n}"));
        scene.touched(at(key));
    }
}

/// `OpenCode`'s list (`/`, `@`) drawn over the mark's row of `grid`, row
/// `row`.
fn listed(mut grid: Grid, row: usize) -> Grid {
    let item = screen(50, &["  ┃ /compact     Compact session          ┃"], 0);
    for x in 0..50 {
        grid.cells[row * 50 + x] = item.cells[x];
    }
    grid
}

/// After a notch past the end, the person opens `OpenCode`'s list over the
/// mark's row, and the agent writes more than a view's height: the row
/// tells nothing while the list is open, and the card waits off the view;
/// on the first frame the row is blank again, it stands at the new end.
#[test]
fn a_list_after_a_notch_past_the_end_holds_the_card_until_it_closes() {
    use std::time::Duration;

    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = notched_past_the_end();
    let mut card = two_cards;
    let list = |n: usize| listed(opencode2(&more(n), None, "", &[], 16), 11);
    scene.touched(at(3200));
    assert_eq!(view_mark(&list(40), 50), None);
    for (ms, n) in [(3300, 40), (3700, 50), (4000, 60), (5000, 70)] {
        assert_eq!(
            scene.make_ahead(&list(n), 50, &mut card, at(ms)),
            None,
            "{ms}"
        );
    }
    let closed = opencode2(&more(70), None, "", &[], 16);
    let made = scene.make_ahead(&closed, 50, &mut card, at(5100));
    stands_under(&made.expect("its list closed"), "     more 70");
}

/// The person opens `OpenCode`'s list over the mark's row, then wheels the
/// conversation up, and a card comes due: the mark, under the list, cannot
/// be seen. The card stands under no old message while the list stays,
/// nor once it closes and the mark shows; back at the end, it stands
/// there.
#[test]
fn a_wheel_up_under_a_list_puts_no_card_under_an_old_message() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    let marked = opencode2(&all, Some(6), UP, &[], 16);
    scene.wheel_over(&marked, 50, at(0));
    assert_eq!(scene.make_ahead(&marked, 50, &mut card, at(150)), None);
    scene.wheel_over(&marked, 50, at(200));
    assert_eq!(scene.make_ahead(&end, 50, &mut card, at(350)), None);
    let open = listed(end.clone(), 11);
    assert_eq!(scene.make_ahead(&open, 50, &mut card, at(1000)), None);
    scene.wheel_over(&open, 50, at(1100));
    scene.expect(CARD);
    let up = listed(opencode2(&all, Some(6), "", &[], 16), 11);
    for ms in [1250, 1601, 1900, 2500, 3000] {
        assert_eq!(scene.make_ahead(&up, 50, &mut card, at(ms)), None, "{ms}");
    }
    assert_eq!(scene.make_ahead(&marked, 50, &mut card, at(3500)), None);
    scene.wheel_over(&marked, 50, at(4000));
    let made = scene
        .make_ahead(&end, 50, &mut card, at(4150))
        .expect("back at the end");
    stands_under(&made, "     Here it is.");
}

/// `OpenCode` 1, which draws no mark: the person wheels up and the window
/// is resized, then the view comes back to the end with no wheel (Enter on
/// a new prompt) once the agent has drawn for the new size, more than a
/// screen written in between. The view's end moving there is the agent's
/// writing: the wheel is over, and the card stands at the end.
#[test]
fn after_the_redraw_for_a_resize_the_agent_s_writing_ends_the_wheel() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let mut frame = |scene: &mut Scene, grid: &Grid, ms: u64| {
        let made = scene.make_ahead(grid, 50, &mut card, at(ms));
        let shown = made.as_ref().unwrap_or(grid);
        scene.arrange(shown, &look(shown, 50, 4), 50, at(ms));
        made
    };
    let before = more(0);
    let end = opencode1(&before, None, &[], 16);
    stands_under(
        &frame(&mut scene, &end, 0).expect("made"),
        "     Here it is.",
    );
    scene.wheel_over(&end, 50, at(100));
    let up = opencode1(&before, Some(6), &[], 16);
    assert_eq!(frame(&mut scene, &up, 250), None);
    scene.resized();
    let up = opencode1(&before, Some(6), &[], 14);
    for ms in [1200, 1500, 1900, 2600] {
        assert_eq!(frame(&mut scene, &up, ms), None, "{ms}");
    }
    let written = more(20);
    let back = opencode1(&written, None, &[], 14);
    let made = frame(&mut scene, &back, 3000).expect("back at the end");
    stands_under(&made, "     more 20");
}

/// `OpenCode` 2's screen as [`opencode2`]'s, `queued` prompts waiting: its
/// queued-prompt dock (`QueuedPromptDock`, `OpenCode` 2.6.6) between the
/// row for the state of its view and its box: a padding row, the
/// "<n> queued · <next prompt>" line and a padding row, each with its left
/// border, then a blank row over the box.
fn opencode2_queued(all: &[String], top: Option<usize>, mark: &str, queued: usize) -> Grid {
    let n = 7;
    let start = top.unwrap_or(all.len() - n);
    let mut lines: Vec<String> = all[start..start + n].to_vec();
    lines.push(if mark.is_empty() {
        String::new()
    } else {
        format!("{mark:>48}")
    });
    lines.push("  ┃".into());
    lines.push(format!("  ┃  {queued} queued · and one of costs"));
    lines.push("  ┃".into());
    lines.push(String::new());
    lines.push("  ┃".into());
    lines.push("  ┃  Build · scripted loop".into());
    lines.push(format!("  ╹{}", "▀".repeat(29)));
    lines.push("   ⬝⬝⬝■■■  esc interrupt".into());
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    screen(50, &lines, 12)
}

/// `OpenCode`'s list (`/`, `@`) over [`opencode2_queued`]'s screen where
/// `OpenCode` 2.6.6 draws it: right over its box (its top the composer's
/// less its height), over the blank row under the dock, the dock and the
/// mark's row.
fn listed_over_the_dock(grid: Grid) -> Grid {
    (7..12).fold(grid, listed)
}

/// `OpenCode` 2 with prompts queued: its queued-prompt dock stands between
/// the row of its mark and its box. The mark over it tells the view is up;
/// that row blank over it, the view is at the end. Its list over that row
/// tells nothing.
#[test]
fn opencode_s_mark_over_its_queued_prompts_tells_where_its_view_is() {
    let all = talk(&["", "     Here it is."]);
    for queued in [1, 3] {
        for (mark, told) in [(UP, Some(true)), ("", Some(false))] {
            let grid = opencode2_queued(&all, Some(0), mark, queued);
            assert_eq!(view_mark(&grid, 50), told, "{queued} queued, {mark:?}");
        }
    }
    let covered = listed_over_the_dock(opencode2_queued(&all, Some(0), "", 2));
    assert_eq!(view_mark(&covered, 50), None);
}

/// Prompts queued while the agent works, the person wheels up, its mark
/// shown over the dock, a card due. Its list drawn over the mark's row
/// says nothing of the view: the card stays off it. Back down, the mark's
/// row blanks with the dock still there, and the card stands at the end on
/// that frame, as it stands there for a view that never left it.
#[test]
fn back_at_the_end_over_queued_prompts_the_card_stands() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let end = opencode2_queued(&all, None, "", 1);
    assert_eq!(scene.make_ahead(&end, 50, &mut card, at(0)), None);
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2_queued(&all, Some(6), UP, 1);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.expect(CARD);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(1000)), None);
    let covered = listed_over_the_dock(opencode2_queued(&all, Some(6), "", 1));
    for ms in [1200, 1800] {
        assert_eq!(scene.make_ahead(&covered, 50, &mut card, at(ms)), None);
    }
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(1900)), None);
    scene.wheel_over(&up, 50, at(2000));
    let made = scene
        .make_ahead(&end, 50, &mut card, at(2150))
        .expect("back at the end");
    let mut still = Scene::default();
    still.ahead_cards(true);
    still.expect(CARD);
    let at_end = still.make_ahead(&end, 50, &mut card, at(2150));
    assert_eq!(Some(made), at_end);
}

/// Prompts queued, the mark seen, then the person types "/" and its list
/// covers the mark's row, a blank row of the conversation over the list,
/// with the view up and once it is back at the end: through 500 ms after
/// the key and the wheel and long after, no card stands under an old
/// message; the card waits off the view until the list closes, then
/// stands at the end.
#[test]
fn a_list_over_the_mark_s_row_by_queued_prompts_puts_no_card_under_an_old_message() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let marked = opencode2_queued(&all, Some(6), UP, 1);
    scene.wheel_over(&marked, 50, at(0));
    assert_eq!(scene.make_ahead(&marked, 50, &mut card, at(150)), None);
    scene.touched(at(1000));
    scene.expect(CARD);
    let up = listed_over_the_dock(opencode2_queued(&all, Some(14), "", 1));
    assert_eq!(text(&up, 50)[6], "");
    for ms in [1100, 1501, 1600, 2500] {
        assert_eq!(scene.make_ahead(&up, 50, &mut card, at(ms)), None, "{ms}");
    }
    scene.wheel_over(&up, 50, at(3000));
    let end = listed_over_the_dock(opencode2_queued(&all, None, "", 1));
    for ms in [3150, 3501, 4000] {
        assert_eq!(scene.make_ahead(&end, 50, &mut card, at(ms)), None, "{ms}");
    }
    let closed = opencode2(&all, None, "", &[], 16);
    let made = scene
        .make_ahead(&closed, 50, &mut card, at(4500))
        .expect("the list closed");
    stands_under(&made, "     Here it is.");
}

/// `OpenCode` 2 loads older messages while its view is up, its row reading
/// "Loading session history…" in place of its mark: the card stays off
/// the view on every such frame, and stands at the end once the row is
/// blank, the view back there.
#[test]
fn loading_the_history_above_keeps_the_card_off_the_view() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    scene.make_ahead(&end, 50, &mut card, at(0)).expect("made");
    scene.wheel_over(&end, 50, at(100));
    let up = opencode2(&all, Some(3), UP, &[], 16);
    assert_eq!(scene.make_ahead(&up, 50, &mut card, at(250)), None);
    scene.wheel_over(&up, 50, at(400));
    let loading = opencode2(&all, Some(0), "Loading session history…", &[], 16);
    for ms in [550, 900, 2000, 3000] {
        assert_eq!(
            scene.make_ahead(&loading, 50, &mut card, at(ms)),
            None,
            "{ms}"
        );
    }
    let made = scene
        .make_ahead(&end, 50, &mut card, at(3500))
        .expect("back at the end");
    stands_under(&made, "     Here it is.");
}

/// `OpenCode`'s list open over a bordered message while its view is up tells
/// nothing: its rows carry a right border too, over the box's first row,
/// while `box_top` walks the left border up into the old message's padding
/// row. A card due stays off the view until the list closes. A typed line
/// ending in `┃` under the box's first row is not a list row.
#[test]
fn a_list_over_a_bordered_message_while_the_view_is_up_tells_nothing() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = Duration::from_millis;
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let mut all = more(25);
    for (n, row) in ["", "  ┃", "  ┃  Earlier question", "  ┃"]
        .iter()
        .enumerate()
    {
        all[10 + n] = (*row).to_string();
    }
    let up = opencode2(&all, Some(3), UP, &[], 16);
    scene.wheel_over(&opencode2(&all, None, "", &[], 16), 50, at(0));
    assert!(scene.make_ahead(&up, 50, &mut card, at(150)).is_none());
    scene.touched(at(1000));
    scene.expect(CARD);
    let shown = listed(opencode2(&all, Some(3), UP, &[], 16), 11);
    assert_eq!(view_mark(&shown, 50), None);
    for ms in [1100, 1501, 2500] {
        assert!(
            scene.make_ahead(&shown, 50, &mut card, at(ms)).is_none(),
            "{ms}"
        );
    }
    let typed = opencode2(&all, None, "", &["a line ending ┃"], 16);
    assert_eq!(view_mark(&typed, 50), Some(false));
}

/// `OpenCode` 2's mark padded one column from the right edge in a narrow
/// window of 36 columns tells the view is up for both its mark and its
/// loading words. A conversation line reading the same words near the left
/// with more than one blank cell after it is not the mark.
#[test]
fn opencode_s_mark_padded_in_a_narrow_window_tells_where_its_view_is() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = Duration::from_millis;
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    let grid = |mark: &str| {
        let marker = format!("{mark:>35}");
        screen(
            36,
            &[
                "  Older answer",
                "  line 2",
                "  line 3",
                "  line 4",
                "  line 5",
                "  line 6",
                "  line 7",
                &marker,
                " ┃",
                " ┃  1 queued · costs",
                " ┃",
                "",
                " ┃",
                " ┃  Build",
                " ╹▀▀▀▀▀▀▀▀",
                " esc interrupt",
            ],
            12,
        )
    };
    let up = grid(UP);
    assert_eq!(view_mark(&up, 36), Some(true));
    scene.wheel_over(&up, 36, at(0));
    assert!(scene.make_ahead(&up, 36, &mut card, at(150)).is_none());
    scene.expect(CARD);
    let loading = grid("Loading session history…");
    assert_eq!(view_mark(&loading, 36), Some(true));
    assert!(
        scene
            .make_ahead(&loading, 36, &mut card, at(1000))
            .is_none()
    );
    let line = screen(
        36,
        &[
            "  line 1",
            "  line 2",
            "  Jump to latest ↓",
            "  line 4",
            "  line 5",
            "  line 6",
            "  line 7",
            "",
            " ┃",
            " ┃  1 queued · costs",
            " ┃",
            "",
            " ┃",
            " ┃  Build",
            " ╹▀▀▀▀▀▀▀▀",
            " esc interrupt",
        ],
        12,
    );
    assert_ne!(view_mark(&line, 36), Some(true));
}

/// The conversation's end over queued prompts is told with the line over the
/// dock too, so a dock that stays put while the view moves up no longer
/// reads as the end still on view before the mark is drawn. With a bordered
/// block last and no dock, the end still matches at the end.
#[test]
fn the_end_over_queued_prompts_is_a_line_of_the_conversation() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = more(0);
    let end = opencode2_queued(&all, None, "", 1);
    let moved = opencode2_queued(&all, Some(6), "", 1);
    let end_at = end_of(&end, 50).unwrap();
    assert!(shows(&end, 50, &end_at));
    assert!(!shows(&moved, 50, &end_at));
    let at = Duration::from_millis;
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.wheel_over(&end, 50, at(0));
    scene.expect(CARD);
    let mut card = two_cards;
    assert!(scene.make_ahead(&moved, 50, &mut card, at(20)).is_none());
    let up = opencode2_queued(&all, Some(6), UP, 1);
    scene.wheel_over(&up, 50, at(2000));
    assert!(scene.make_ahead(&end, 50, &mut card, at(2150)).is_some());
    let e = opencode2(&bordered(), None, "", &[], 16);
    assert!(shows(&e, 50, &end_of(&e, 50).unwrap()));
}

/// With prompts queued under a conversation that ends in a bordered block,
/// the end is told with the block's last line with text and how far it
/// stands from the dock, so a view wheeled up to another block's padding
/// row no longer reads as still at the end before `OpenCode`'s mark comes.
#[test]
fn the_end_over_queued_prompts_under_a_bordered_block_is_its_last_line() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let all = talk(&[
        "",
        "  ┃",
        "  ┃  First question",
        "  ┃",
        "",
        "  ┃",
        "  ┃  Second answer part",
        "  ┃",
    ]);
    let at = Duration::from_millis;
    let end = opencode2_queued(&all, None, "", 1);
    let anchor = end_of(&end, 50).expect("end");
    assert!(shows(&end, 50, &anchor));
    // The view moved up four lines: its last row is the first block's
    // padding row, the border alone, right over the blank mark's row.
    let moved = opencode2_queued(&all, Some(all.len() - 7 - 4), "", 1);
    assert_eq!(text(&moved, 50)[6], "  ┃");
    assert!(!shows(&moved, 50, &anchor));
    // Up one row: the block's last line with text is now right over the
    // mark's row, one row nearer the dock.
    let one = opencode2_queued(&all, Some(all.len() - 7 - 1), "", 1);
    assert!(!shows(&one, 50, &anchor));
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    let mut card = two_cards;
    scene.wheel_over(&end, 50, at(0));
    scene.expect(CARD);
    assert_eq!(scene.make_ahead(&moved, 50, &mut card, at(20)), None);
}

/// After a notch past the end under a bordered block's padding row, the
/// agent writes one more line to the block: the line the end was told with
/// stands as far from the box or farther, and the card stays on every
/// frame past the wait for `OpenCode`'s mark.
#[test]
fn a_line_written_on_a_bordered_block_after_a_notch_keeps_the_card_standing() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = |ms: u64| Duration::from_millis(ms);
    let all = bordered();
    let mut grown = all.clone();
    grown.insert(grown.len() - 1, "  ┃  line 51".to_owned());
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2(&all, None, "", &[], 16);
    assert!(scene.make_ahead(&end, 50, &mut card, at(0)).is_some());
    assert!(shows(
        &opencode2(&grown, None, "", &[], 16),
        50,
        &end_of(&end, 50).unwrap()
    ));
    scene.wheel_over(&end, 50, at(100));
    let on = opencode2(&grown, None, "", &[], 16);
    for ms in [150, 300, 450, 700] {
        assert!(
            scene.make_ahead(&on, 50, &mut card, at(ms)).is_some(),
            "{ms}"
        );
    }
}

/// After a notch past the end with prompts queued, the agent writes one
/// more line above the dock: that line stands as far from the box or
/// farther, and the card stays on every frame past the wait for
/// `OpenCode`'s mark.
#[test]
fn a_line_written_over_queued_prompts_after_a_notch_keeps_the_card_standing() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let at = |ms: u64| Duration::from_millis(ms);
    let mut scene = Scene::default();
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = two_cards;
    let end = opencode2_queued(&more(0), None, "", 1);
    assert!(scene.make_ahead(&end, 50, &mut card, at(0)).is_some());
    let on = opencode2_queued(&more(1), None, "", 1);
    assert!(shows(&on, 50, &end_of(&end, 50).unwrap()));
    scene.wheel_over(&end, 50, at(100));
    for ms in [150, 300, 450, 700] {
        assert!(
            scene.make_ahead(&on, 50, &mut card, at(ms)).is_some(),
            "{ms}"
        );
    }
}

/// With a prompt queued, `OpenCode`'s queued-prompt dock stands between
/// the conversation and the box: the card due stands under the
/// conversation's last line, where its block lands, never under the dock,
/// and the dock stays over the box. A bordered message last is still the
/// conversation's.
#[test]
fn over_queued_prompts_the_card_stands_under_the_last_line_not_the_dock() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let made = |all: &[String], queued: usize| {
        let mut scene = Scene::default();
        scene.ahead_cards(true);
        scene.expect(CARD);
        let mut card = two_cards;
        let end = opencode2_queued(all, None, "", queued);
        let made = scene
            .make_ahead(&end, 50, &mut card, Duration::ZERO)
            .expect("made");
        let first = token_rows(&made, "a1b2c3");
        assert_eq!(first.len(), 4);
        (text(&made, 50), first[0])
    };
    for queued in [1, 3] {
        let (rows, first) = made(&more(0), queued);
        let dock = format!("  ┃  {queued} queued · and one of costs");
        assert_eq!(
            rows[first + 4..first + 10],
            ["", "     ▣  Build · scripted", "", "  ┃", &dock, "  ┃"],
            "{rows:#?}"
        );
    }
    let all = talk(&["", "  ┃", "  ┃  A question of the person's", "  ┃"]);
    let (rows, first) = made(&all, 1);
    assert_eq!(rows[first - 2..first], ["  ┃", ""], "{rows:#?}");
    assert_eq!(
        rows[first + 4..first + 7],
        ["", "  ┃", "  ┃  1 queued · and one of costs"],
        "{rows:#?}"
    );
}

/// Only `OpenCode`'s own dock is taken for the dock: a bare "<n> queued"
/// line (the next prompt has no text) is one; a bordered block of the
/// conversation of the same rows whose line only begins "<n> queued" is
/// the conversation's last, and the card stands under it.
#[test]
fn only_opencode_s_own_dock_is_taken_for_the_dock() {
    use std::time::Duration;

    use super::super::scene::Scene;

    let made = |over: [&str; 3]| {
        let all = more(0);
        let foot = format!("  ╹{}", "▀".repeat(29));
        let mut lines: Vec<&str> = all[all.len() - 7..].iter().map(String::as_str).collect();
        lines.push("");
        lines.extend(over);
        lines.extend(["", "  ┃", "  ┃  Build · scripted loop", &foot]);
        lines.push("   ⬝⬝⬝■■■  esc interrupt");
        let grid = screen(50, &lines, 12);
        let mut scene = Scene::default();
        scene.ahead_cards(true);
        scene.expect(CARD);
        let mut card = two_cards;
        let made = scene
            .make_ahead(&grid, 50, &mut card, Duration::ZERO)
            .expect("made");
        let first = token_rows(&made, "a1b2c3");
        assert_eq!(first.len(), 4);
        (text(&made, 50), first[0])
    };
    let (rows, first) = made(["  ┃", "  ┃  2 queued", "  ┃"]);
    assert_eq!(
        rows[first + 4..first + 10],
        [
            "",
            "     ▣  Build · scripted",
            "",
            "  ┃",
            "  ┃  2 queued",
            "  ┃"
        ],
        "{rows:#?}"
    );
    let (rows, first) = made(["  ┃", "  ┃  3 queued jobs, 1 running", "  ┃"]);
    assert_eq!(
        rows[first - 4..first],
        ["  ┃", "  ┃  3 queued jobs, 1 running", "  ┃", ""],
        "{rows:#?}"
    );
}

/// A Codex screen with the mark's words at the right of a row of the
/// conversation, over its `›` box.
fn codex_with_mark() -> Grid {
    let mark = format!("{UP:>48}");
    screen(
        50,
        &[
            "❯ chart first please",
            "",
            "● Here is the chart.",
            &mark,
            "",
            "› ask anything",
            "",
        ],
        5,
    )
}

/// A Claude Code screen with the mark's words at the right of a row of the
/// conversation, over its box between two rules.
fn claude_with_mark() -> Grid {
    let mark = format!("{UP:>48}");
    let rule = "─".repeat(50);
    screen(
        50,
        &[
            "❯ chart first please",
            "",
            "● Here is the chart.",
            &mark,
            &rule,
            "> some typed text",
            &rule,
        ],
        5,
    )
}

/// The mark's words at the right of a row of another agent's screen tell
/// nothing: the mark is looked for over `OpenCode`'s own box only, its `┃`
/// side over `╹▀`. A Codex screen with its `›` box and a Claude Code screen
/// with its box between two rules have none, while `OpenCode` 2's own box
/// still tells.
#[test]
fn a_mark_s_words_over_another_agent_s_box_tell_nothing() {
    let all = talk(&["", "     Here it is.", "", "     ▣  Build · scripted"]);
    assert_eq!(view_mark(&codex_with_mark(), 50), None);
    assert_eq!(view_mark(&claude_with_mark(), 50), None);
    assert_eq!(
        view_mark(&opencode2(&all, Some(3), UP, &[], 16), 50),
        Some(true)
    );
}

/// The end and the lines over the box, found from the box's first row once,
/// are those found with the box looked up each time, on every agent's
/// screen: `OpenCode` 2 at the end, up, over a bordered block, with
/// prompts queued and 1, Codex, and Claude Code; and a screen with no box
/// has no box, no end.
#[test]
fn the_end_over_a_box_found_once_is_the_end_found_with_it() {
    let all = talk(&["", "     Here it is.", "", "     ▣  Build · scripted"]);
    let anchor = |over: &str, line: &str| (over.to_owned(), line.to_owned());
    let end = opencode2(&all, None, "", &[], 16);
    let up = opencode2(&all, Some(3), UP, &[], 16);
    let block = opencode2(&bordered(), None, "", &[], 16);
    let queued = opencode2_queued(&more(0), None, "", 1);
    let moved = opencode2_queued(&more(0), Some(6), "", 1);
    let said = anchor("❯ chart first please", "● Here is the chart.");
    let cases = [
        (&end, 12, anchor("line 20", "Here it is.")),
        (&up, 12, anchor("line 13", "line 14")),
        (&block, 12, anchor("line 19\n6", "line 20")),
        (&queued, 12, anchor("line 20\n8", "Here it is.")),
        (&codex_with_mark(), 5, said.clone()),
        (&claude_with_mark(), 4, said.clone()),
        (
            &opencode1(&all, None, &[], 16),
            12,
            anchor("line 20", "Here it is."),
        ),
    ];
    for (grid, top, at_end) in &cases {
        assert_eq!(box_row(grid, 50), Some(*top), "{at_end:?}");
        assert_eq!(end_at(grid, 50, *top).as_ref(), Some(at_end));
        assert_eq!(end_of(grid, 50).as_ref(), Some(at_end));
        assert!(shows_at(grid, 50, *top, at_end), "{at_end:?}");
        assert!(shows(grid, 50, at_end), "{at_end:?}");
    }
    let here = anchor("line 20", "Here it is.");
    // The view up, the end not on it.
    assert!(!shows_at(&up, 50, 12, &here));
    assert!(!shows_at(
        &moved,
        50,
        12,
        &anchor("line 20\n8", "Here it is.")
    ));
    assert!(!shows_at(&end, 50, 12, &said));
    // Only the rows over the box's first row are looked at: with the box's
    // first row over the end's line, the end is not on view.
    assert!(!shows_at(&end, 50, 8, &here));
    // The line over a bordered block matches at its distance from the box
    // or farther, not nearer.
    let over_block = anchor("line 19\n6", "line 20");
    assert!(shows_at(&block, 50, 13, &over_block));
    assert!(!shows_at(&block, 50, 11, &over_block));
    let plain = screen(
        50,
        &["a line", "", "another line", "", "and one more", ""],
        0,
    );
    assert_eq!(box_row(&plain, 50), None);
    assert_eq!(end_of(&plain, 50), None);
}

/// `OpenCode` paints its own page, its messages and tool output on panels
/// of their own colour.
const PAGE: Colour = Colour::Rgb(8, 8, 8);
const PANEL: Colour = Colour::Rgb(32, 32, 32);

/// `OpenCode` in herdr two charts in: most of the screen is panels, a
/// prompt and the tool output over the first chart, and the input box. The
/// rows of the second chart's room show `OpenCode`'s page.
fn panelled() -> Grid {
    let mut lines: Vec<String> = Vec::new();
    for n in 0..4 {
        lines.push("  ┃".to_owned());
        lines.push(format!("  ┃  output line {n}"));
        lines.push(format!("  ┃  more output {n}"));
    }
    lines.extend(
        [
            "  ┃  chart it again",
            "  ┃",
            "",
            "     ⚙ tiles_tiles_chart [v=1]",
            "",
            "     ▣  Build · scripted",
            "",
            "",
            "",
            "",
            "",
            "",
            "  ┃",
            "  ┃  Build · scripted loop",
            "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "   ⬝⬝⬝⬝⬝■■■  esc interrupt",
        ]
        .map(str::to_owned),
    );
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut grid = screen(60, &lines, 24);
    let panel = |y: usize| y < 14 || (24..26).contains(&y);
    for (i, cell) in grid.cells.iter_mut().enumerate() {
        cell.style.bg = if panel(i / 60) { PANEL } else { PAGE };
    }
    grid
}

/// The rows made ahead stand on the page the agent will type the block on,
/// the colour of the blank rows they are made from, not the colour most of
/// the screen is on: on a screen of panels that is a panel's.
#[test]
fn rows_made_ahead_on_a_screen_of_panels_are_on_the_agent_s_page() {
    let grid = panelled();
    // Most of the screen is panels: a vote over it gives a panel's colour.
    assert_eq!(frame::page_of(&grid.cells), PANEL);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    // A card the room holds, and one taller than the room, which moves the
    // conversation up.
    for rows in [4, 12] {
        let made = make(
            &grid,
            &look(&grid, grid.cols, rows),
            grid.cols,
            &due(rows),
            Near {
                lay: Some(lay),
                ..Near::default()
            },
        )
        .expect("made")
        .expect("a place");
        let text = text(&made.grid, made.grid.cols);
        assert!(text.contains(&token(rows, rows, 5)), "{text:#?}");
        assert_eq!(made.drawn.page, PAGE, "{rows} rows");
        for (y, from) in made.order.iter().enumerate() {
            if from.is_some() {
                continue;
            }
            let bgs: Vec<Colour> = made
                .grid
                .row(u16::try_from(y).unwrap())
                .iter()
                .map(|c| c.style.bg)
                .collect();
            assert!(
                bgs.iter().all(|bg| *bg == PAGE),
                "{rows} rows: row {y} made ahead ({:?}) is on {bgs:?}",
                text[y]
            );
        }
    }
}

/// With no blank rows between the `▣` line and the input box, all the room
/// for the card comes from moving the conversation up: the rows made ahead
/// stand on the colour beside the line the card stands under, the `⚙`
/// line's page, not the panels' colour most of the screen is on.
#[test]
fn rows_made_ahead_with_no_blank_row_taken_are_on_the_colour_beside_their_line() {
    let mut lines: Vec<String> = Vec::new();
    for n in 0..4 {
        lines.push("  ┃".to_owned());
        lines.push(format!("  ┃  output line {n}"));
        lines.push(format!("  ┃  more output {n}"));
    }
    lines.extend(
        [
            "  ┃  chart it again",
            "  ┃",
            "",
            "     ⚙ tiles_tiles_chart [v=1]",
            "",
            "     ▣  Build · scripted",
            "  ┃",
            "  ┃  Build · scripted loop",
            "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            "   ⬝⬝⬝■■■  esc interrupt",
        ]
        .map(str::to_owned),
    );
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut grid = screen(60, &lines, 18);
    let panel = |y: usize| y < 14 || (18..20).contains(&y);
    for (i, cell) in grid.cells.iter_mut().enumerate() {
        cell.style.bg = if panel(i / 60) { PANEL } else { PAGE };
    }
    assert_eq!(frame::page_of(&grid.cells), PANEL);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    let made = make(
        &grid,
        &look(&grid, grid.cols, 4),
        grid.cols,
        &due(4),
        Near {
            lay: Some(lay),
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    assert_eq!(made.drawn.page, PAGE);
    assert_eq!(made.order.iter().filter(|from| from.is_none()).count(), 5);
    for (y, from) in made.order.iter().enumerate() {
        if from.is_some() {
            continue;
        }
        let bgs: Vec<Colour> = made
            .grid
            .row(u16::try_from(y).unwrap())
            .iter()
            .map(|c| c.style.bg)
            .collect();
        assert!(
            bgs.iter().all(|bg| *bg == PAGE),
            "row {y} made ahead is on {bgs:?}"
        );
    }
}

/// `grid`'s rows by colour: each row `y` for which `bg` gives a colour has
/// all its cells on it, every other row stays on the terminal's own.
fn paint(grid: &mut Grid, bg: impl Fn(usize) -> Option<Colour>) {
    let cols = usize::from(grid.cols);
    for (i, cell) in grid.cells.iter_mut().enumerate() {
        if let Some(colour) = bg(i / cols) {
            cell.style.bg = colour;
        }
    }
}

/// The place made for a due card of `rows` on `grid`: every row made ahead
/// stands on `page`, the colour the card is drawn on with them.
fn made_on(grid: &Grid, rows: u16, lay: Lay, page: Colour) {
    let made = make(
        grid,
        &look(grid, grid.cols, rows),
        grid.cols,
        &due(rows),
        Near {
            lay: Some(lay),
            ..Near::default()
        },
    )
    .expect("made")
    .expect("a place");
    let text = text(&made.grid, made.grid.cols);
    assert!(
        text.contains(&token(rows, rows, usize::from(lay.col))),
        "{text:#?}"
    );
    assert_eq!(made.drawn.page, page, "{text:#?}");
    for (y, from) in made.order.iter().enumerate() {
        if from.is_some() {
            continue;
        }
        let bgs: Vec<Colour> = made
            .grid
            .row(u16::try_from(y).unwrap())
            .iter()
            .map(|c| c.style.bg)
            .collect();
        assert!(
            bgs.iter().all(|bg| *bg == page),
            "row {y} made ahead ({:?}) is on {bgs:?}",
            text[y]
        );
    }
}

/// Codex, as its bench recording stands when its card is due: the prompt
/// is a box of its own colour, a blank row over and under its `›` line.
/// The room under it is the terminal's own page, and so are the rows made
/// ahead, not the box's colour of the blank row under the `›` line.
#[test]
fn rows_made_ahead_under_codex_s_prompt_box_are_on_the_terminal_s_page() {
    let mut lines = vec![
        "",
        " >_ OpenAI Codex (v0.172.0)",
        " ~/work",
        "",
        " To get started, describe a task or try one of these commands:",
        "",
        " /init - create an AGENTS.md file with instructions for Codex",
        " /status - show current session configuration",
        " /permissions - choose what Codex is allowed to do",
        " /model - choose what model and reasoning effort to use",
        " /review - review any changes and find issues",
        "",
        "",
        "› chart first please",
        "",
    ];
    lines.extend([""; 22]);
    lines.extend([
        "",
        "› Ask Codex to do anything",
        "",
        " scripted default · ~/work",
        " ← for agents · ? for shortcuts",
    ]);
    let mut grid = screen(80, &lines, 38);
    paint(&mut grid, |y| match y {
        12..=14 => Some(Colour::Rgb(54, 57, 60)),
        37..=39 => Some(Colour::Rgb(44, 48, 51)),
        _ => None,
    });
    let lay = Lay {
        col: 2,
        over: 1,
        under: 0,
    };
    for rows in [4, 20] {
        made_on(&grid, rows, lay, Colour::Default);
    }
}

/// Pi, as its bench recording stands when its fourth card is due: the
/// prompt and the chart tool's line are boxes of their own colours, each
/// with a blank row over and under its line. The rows made ahead stand on
/// the terminal's page, not the tool box's green.
#[test]
fn rows_made_ahead_under_pi_s_tool_box_are_on_the_terminal_s_page() {
    let working = format!("── ⠴ Working {}", "─".repeat(67));
    let rule = "─".repeat(80);
    let mut lines: Vec<&str> = Vec::new();
    for _ in 0..21 {
        lines.extend([" The reply goes on, line 1 of it.", ""]);
    }
    lines.extend([
        "",
        "",
        " chart later slow please",
        "",
        "",
        "",
        " tiles line Weekly active teams climbed all year",
        "",
        "",
        &working,
        "",
        &rule,
        "~/work",
        "↑30 ↓30 0.4%/100k (auto)",
    ]);
    let mut grid = screen(80, &lines, 52);
    let top = lines.len() - 14;
    paint(&mut grid, |y| match y.checked_sub(top) {
        Some(1..=3) => Some(Colour::Rgb(38, 41, 68)),
        Some(5..=7) => Some(Colour::Rgb(28, 50, 27)),
        _ => None,
    });
    let lay = Lay {
        col: 3,
        over: 1,
        under: 0,
    };
    for rows in [4, 20] {
        made_on(&grid, rows, lay, Colour::Default);
    }
}

/// `OpenCode` in herdr with its screen full, a tool's output on a panel as
/// the conversation's last line: no blank row of the page is taken, and
/// the line the card goes under is a panel's. The rows made ahead still
/// stand on `OpenCode`'s page.
#[test]
fn rows_made_ahead_under_a_tool_panel_on_a_full_screen_are_on_the_agent_s_page() {
    let mut lines: Vec<String> = Vec::new();
    for n in 0..4 {
        lines.push(" ┃".to_owned());
        lines.push(format!(" ┃ output line {n}"));
        lines.push(format!(" ┃ more output {n}"));
    }
    lines.extend(
        [
            "",
            " ⚙ tiles_tiles_chart [v=1]",
            "",
            " ┃",
            " ┃ $ ls",
            " ┃ Cargo.toml",
            "",
            " ▣ Build · scripted",
            " ┃",
            " ┃ Build · scripted loop",
            " ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
            " ⬝⬝⬝■■■ esc interrupt",
        ]
        .map(str::to_owned),
    );
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut grid = screen(60, &lines, 20);
    paint(&mut grid, |y| {
        Some(
            if y < 12 || (15..18).contains(&y) || (20..22).contains(&y) {
                PANEL
            } else {
                PAGE
            },
        )
    });
    assert_eq!(frame::page_of(&grid.cells), PANEL);
    let lay = Lay {
        col: 5,
        over: 1,
        under: 0,
    };
    made_on(&grid, 4, lay, PAGE);
}

/// Pi's screen as tear's composed-screen model draws it for `rows` rows,
/// `cols` wide: the conversation `talk`, then Pi's rules, its folder and
/// its count at the foot, the cursor between the rules.
fn pi(rows: u16, cols: u16, talk: &[&str]) -> Grid {
    let rule = "─".repeat(usize::from(cols));
    let foot = ["", rule.as_str(), "", rule.as_str(), "~/work", "0.1%"];
    let room = usize::from(rows) - foot.len();
    let mut lines: Vec<&str> = talk[talk.len().saturating_sub(room)..].to_vec();
    lines.resize(room, "");
    lines.extend(foot);
    screen(cols, &lines, rows - 4)
}

/// `grid`, a screen drawn for fewer rows, in a window of `rows` rows: the
/// rows it has no line for stay blank under it.
fn taller(grid: &Grid, rows: u16) -> Grid {
    let mut out = Grid::blank(rows, grid.cols);
    out.cells[..grid.cells.len()].copy_from_slice(&grid.cells);
    out.cursor = grid.cursor;
    out
}

/// A window grown taller before Pi draws its screen again: Pi's box
/// stands over blank rows, not on the screen's last rows. The card's place
/// is laid out as Pi lays a block, as it is once Pi draws for the new
/// size: the same column and the same blank rows over its first row.
#[test]
fn pi_s_layout_holds_while_its_screen_stands_over_blank_rows_after_a_regrow() {
    let talk = ["  line 1"];
    let old = taller(&pi(16, 58, &talk), 19);
    let redrawn = pi(19, 58, &talk);
    let first = |grid: &Grid| {
        let rows = made(grid, 4, None);
        let y = rows
            .iter()
            .position(|r| r.contains("[tile:a1b2c3 01/04]"))
            .expect("a first row");
        (y, rows[y].clone(), rows[..y].to_vec())
    };
    let (y, row, over) = first(&redrawn);
    assert_eq!(row, token(1, 4, 3), "Pi's block, as Pi draws it");
    assert_eq!(first(&old), (y, row, over), "the agent not yet redrawn");
}

/// A card placed at its tool's return and kept under its line once the
/// agent's turn reads as ended (a pause of a second), the block's first
/// row begun under it, then the window grows from 16 to 19 rows and Pi
/// draws its screen for the new size: every frame shows the card once,
/// one band. tear's composed-screen model found it (seed 303).
#[test]
fn a_card_kept_under_its_line_shows_once_through_a_regrow_and_pi_s_redraw() {
    use std::time::Duration;

    use super::super::scene::{Scene, When};

    const COLS: u16 = 58;
    let mut scene = Scene::default();
    scene.entrance(Some((10, 50)), 8);
    scene.early(When::Never);
    scene.ahead_cards(true);
    scene.expect(CARD);
    let mut card = |id: &str| {
        (id == "a1b2c3").then_some(Card {
            id: CARD,
            cols: 30,
            rows: 16,
        })
    };
    let at = Duration::from_millis;
    let said = ["  line 1"];
    let begun = ["  line 1", "  [t"];
    let steps = [
        ("the tool's return", pi(16, COLS, &said), at(0), false),
        ("the block begun", pi(16, COLS, &begun), at(1000), false),
        (
            "the regrow",
            taller(&pi(16, COLS, &begun), 19),
            at(1000),
            true,
        ),
        ("Pi's redraw", pi(19, COLS, &begun), at(1000), false),
    ];
    for (name, grid, now, resized) in steps {
        if resized {
            scene.resized();
        }
        let f = frame::compose(&grid, &mut scene, COLS, &mut card, now);
        let bands: Vec<_> = f
            .bands
            .iter()
            .filter(|b| b.card == CARD)
            .map(|b| (b.row, b.col, b.first, b.rows))
            .collect();
        assert_eq!(bands.len(), 1, "{name}: the card once, {bands:?}");
    }
}
