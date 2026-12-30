//! A window dragged while a card's block is typed. For a moment the agent's
//! screen is its old one cut and written over at the new size, and the rows
//! of the block stand out of order. The card shown ahead is never drawn so:
//! its rows stand in order from the block's top as the agent has it, over
//! every row the agent shows as the block, and every other row is the
//! agent's own, where the agent has it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// `OpenCode` in kitty 0.32.2, its window dragged through many sizes while
/// card `565b41` is typed: from 21.825 s to 21.966 s its own screen has the
/// block's rows out of order (27, 9, 21, 36 ...), till it draws its whole
/// screen again at 21.987 s. Cut from a recorded session: what takes the
/// alternate screen, the two cards, and 20.97 s to 22.40 s, which begins
/// with a resize the agent answers by drawing its whole screen, before the
/// block's first row. Paths are blanked.
const LOG: &str = "kitty/opencode-drag-scramble.txt";

/// The card typed while the window is dragged, and its rows.
const TYPED: &str = "565b41";
const ROWS: u16 = 43;

fn fixture(name: &str) -> String {
    format!(
        "{}/../../fixtures/compose/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let (cols, rows) = *self.known.get(&image(id))?;
        Some(Card {
            id: image(id),
            cols,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// The agent's screen as text, a line a row, trailing blanks dropped.
fn whole_rows(agent: &vt100::Parser) -> Vec<String> {
    let (_, w) = agent.screen().size();
    agent
        .screen()
        .rows(0, w)
        .map(|r| r.trim_end().to_string())
        .collect()
}

/// The rows of block `id` on a screen of `rows`: each one's screen row and
/// block row, from 1.
fn block_rows(rows: &[String], id: &str) -> Vec<(u16, u16)> {
    let mark = format!("[tile:{id} ");
    let mut out = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let Some(at) = row.find(&mark) else {
            continue;
        };
        let n = row.get(at + mark.len()..at + mark.len() + 2).unwrap_or("");
        if let (Ok(n), Ok(y)) = (n.parse::<u16>(), u16::try_from(y)) {
            out.push((y, n));
        }
    }
    out
}

/// The frame's text a line a row, trailing blanks dropped.
fn frame_rows(f: &Frame) -> Vec<String> {
    (0..f.rows)
        .map(|y| {
            let cells = f.row(y).iter().filter(|c| c.width > 0);
            let row: String = cells
                .map(|c| {
                    if c.text.is_blank() {
                        " "
                    } else {
                        c.text.as_str()
                    }
                })
                .collect();
            row.trim_end().to_string()
        })
        .collect()
}

/// The pieces of `card` in `f`, top to bottom: screen row, rows, and the
/// first card row, from 0.
fn pieces(f: &Frame, card: CardId) -> Vec<(u16, u16, u16)> {
    let mut out: Vec<(u16, u16, u16)> = f
        .bands
        .iter()
        .filter(|b| b.card == card)
        .map(|b| (b.row, b.rows, b.first))
        .collect();
    out.sort_unstable();
    out
}

/// Whether each piece shows card rows under those of the piece above it.
fn in_order(pieces: &[(u16, u16, u16)]) -> bool {
    pieces.windows(2).all(|w| w[0].2 + w[0].1 <= w[1].2)
}

/// A frame `f` of card `card` against the agent's last whole screen,
/// `whole`: whether the agent has the block's rows out of order, and what
/// is wrong. `None` when the frame does not show the card while the agent
/// has rows of it.
fn judge(f: &Frame, whole: &[String], card: CardId) -> Option<(bool, Vec<String>)> {
    let typed = block_rows(whole, TYPED);
    let drawn = pieces(f, card);
    if typed.is_empty() || drawn.is_empty() || usize::from(f.rows) != whole.len() {
        return None;
    }
    let mut faults = Vec::new();
    let out_of_order = typed.windows(2).any(|w| w[1].1 != w[0].1 + 1);
    if !in_order(&drawn) {
        faults.push(format!(": the card's pieces out of order: {drawn:?}"));
    }
    // Its top where the agent's top row of the block puts it, while the
    // block is typed: the update with its last row may move it once, as
    // the gate's 'pushed' allows.
    let (y, n) = typed[0];
    let top = i32::from(y) - i32::from(n) + 1;
    let (row, _, first) = drawn[0];
    let typing = typed.iter().all(|t| t.1 < ROWS);
    let drawn_top = i32::from(row) - i32::from(first);
    if typing && drawn_top != top {
        faults.push(format!(
            ": the card's top {drawn_top} where the agent's is {top}"
        ));
    }
    let covered = |y: u16| drawn.iter().any(|p| (p.0..p.0 + p.1).contains(&y));
    for (y, n) in &typed {
        if !covered(*y) {
            faults.push(format!(" row {y}: the agent's row {n} blank"));
        }
    }
    if out_of_order {
        let text = frame_rows(f);
        for (y, (drawn, had)) in text.iter().zip(whole).enumerate() {
            let y = u16::try_from(y).unwrap();
            if !covered(y) && !had.contains("[tile:") && drawn != had {
                faults.push(format!(" row {y}: drawn {drawn:?}, the agent's {had:?}"));
            }
        }
    }
    Some((out_of_order, faults))
}

#[test]
fn a_dragged_window_shows_its_card_in_order() {
    let read = std::fs::read(fixture(LOG)).unwrap();
    let bytes = log::from_text(&read).unwrap();
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    // As the 101-block gate composes it.
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let mut pipe = Pipe::new(size, f0, made, None);
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::ByDefault);
    let mut deck = Cards::default();
    let card = image(TYPED);
    // The agent's own screen, and its last whole one.
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let mut whole = whole_rows(&agent);
    let mut inside = false;
    let (mut scrambled, mut shown, mut faults) = (0, 0, Vec::new());
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(3), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(*rows, *cols, *now);
                agent.screen_mut().set_size(*rows, *cols);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, *now);
                agent.process(b);
                for at in 0..b.len() {
                    if b[at..].starts_with(b"\x1b[?2026h") {
                        inside = true;
                    } else if b[at..].starts_with(b"\x1b[?2026l") {
                        inside = false;
                    }
                }
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        if !inside {
            whole = whole_rows(&agent);
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            let f = pipe.shown().unwrap();
            let Some((out_of_order, mut more)) = judge(f, &whole, card) else {
                continue;
            };
            shown += 1;
            scrambled += usize::from(out_of_order);
            let ms = due.as_millis();
            faults.extend(more.drain(..).map(|m| format!("{ms} ms{m}")));
        }
    }
    assert!(shown > 20, "{shown} frames show the card");
    assert!(
        scrambled > 3,
        "{scrambled} frames of the agent's are out of order"
    );
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}

/// A screen of 30 rows and 80 columns: `rows` from the top, the agent's box
/// at the foot.
fn screen(rows: &[String]) -> Vec<u8> {
    let mut out = "\x1b[?2026h\x1b[H\x1b[2J".to_string();
    for (y, row) in rows.iter().enumerate() {
        let _ = write!(out, "\x1b[{};1H{row}", y + 1);
    }
    let rule = "─".repeat(78);
    let _ = write!(out, "\x1b[27;1H╭{rule}╮\x1b[28;1H│ > {:75}│", "");
    let _ = write!(out, "\x1b[29;1H╰{rule}╯\x1b[28;5H\x1b[?2026l");
    out.into_bytes()
}

/// While a window is dragged, an agent's screen is for a moment the old
/// one cut and written over at the new size, and the rows of a block being
/// typed stand out of order: 04 over 01. A card shown at its block's first
/// row is never drawn so, a piece of it over an earlier one.
#[test]
fn a_card_ahead_is_never_drawn_with_its_rows_out_of_order() {
    const ID: &str = "c0ffee";
    let card = image(ID);
    let facts = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((30, 80), facts, made, None);
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::ByDefault);
    let mut cards = Cards::default();
    cards.known.insert(card, (60, 12));
    cards.fresh.push(card);
    let token = |n: u16| format!("  [tile:{ID} {n:02}/12]");
    let talk = || {
        let mut rows = vec![String::new(), "  Here is the chart.".to_string()];
        rows.push(String::new());
        rows
    };
    let mut now = Duration::ZERO;
    let draw = |pipe: &mut Pipe, cards: &mut Cards, rows: &[String], now: Duration| {
        pipe.feed(&screen(rows), now);
        while let Some(due) = pipe.due().filter(|d| *d <= now + Duration::from_millis(40)) {
            pipe.frame(cards, due.max(now));
            if pipe.due() == Some(due) {
                break;
            }
        }
        pipe.shown().cloned().expect("a frame")
    };
    draw(&mut pipe, &mut cards, &talk(), now);
    let mut shown = false;
    for typed in 1..=6 {
        now += Duration::from_millis(60);
        let mut rows = talk();
        rows.extend((1..=typed).map(token));
        let f = draw(&mut pipe, &mut cards, &rows, now);
        shown |= f.bands.iter().any(|b| b.card == card);
    }
    assert!(shown, "the card shows while its block is typed");
    // The drag: the rows stand 04, 05, 06, 01, 02, 03 for a frame.
    now += Duration::from_millis(60);
    let mut rows = talk();
    rows.extend([4, 5, 6, 1, 2, 3].map(token));
    let f = draw(&mut pipe, &mut cards, &rows, now);
    let drawn = pieces(&f, card);
    assert!(!drawn.is_empty(), "the card stays shown");
    assert!(in_order(&drawn), "the card's pieces: {drawn:?}");
    // Over every row the agent shows as the block, from its top as the
    // agent has it: 04 at row 3.
    assert_eq!(
        drawn.first().map(|p| i32::from(p.0) - i32::from(p.2)),
        Some(3 - 3),
        "{drawn:?}"
    );
    let covered = |y: u16| drawn.iter().any(|p| (p.0..p.0 + p.1).contains(&y));
    assert!((3..9).all(covered), "{drawn:?}");
}
