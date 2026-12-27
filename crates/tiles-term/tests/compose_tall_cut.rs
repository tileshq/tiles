//! A card taller than the screen a resize cuts it to ends exactly on its
//! block. When the window gets shorter while the block is typed, the
//! terminal keeps the old screen's top rows, and a row the agent does not
//! draw again can still hold one of the block's tokens at the new screen's
//! foot. That leftover piece is no block being typed: the card is the
//! block's, and it ends where the agent's own screen has the block.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The block's card id, as typed.
const ID: &str = "c0ffee";

/// The block's rows.
const ROWS: u16 = 30;

fn image() -> CardId {
    kitty::image_id(u64::from_str_radix(ID, 16).unwrap_or(1))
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
        let id = kitty::image_id(u64::from_str_radix(id, 16).ok()?);
        let (cols, rows) = *self.known.get(&id)?;
        Some(Card { id, cols, rows })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// `OpenCode`'s screen of `h` rows and `w` columns, in one synchronized
/// update: the conversation's last lines over its input box. It draws every
/// row but the screen's last when `foot` is false, not the row over the
/// screen's last when `over` is true, and none past the terminal's `cut`.
fn opencode(
    lines: &[String],
    (h, w): (usize, usize),
    cut: usize,
    foot: bool,
    over: bool,
) -> Vec<u8> {
    let mut all = lines.to_vec();
    all.extend([String::new(), "     ▣  Build · scripted".into()]);
    let from = all.len().saturating_sub(h - 7);
    let mut rows = all[from..].to_vec();
    rows.resize(h - 6, String::new());
    rows.extend(["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from));
    rows.push(format!("  ╹{}", "▀".repeat(w - 5)));
    rows.push("   esc interrupt".into());
    if foot {
        rows.push(String::new());
    }
    let mut out = "\x1b[?2026h".to_string();
    for (y, row) in rows.iter().enumerate().take(cut) {
        if over && y + 2 == h {
            continue;
        }
        let _ = write!(out, "\x1b[{};1H\x1b[48;2;10;10;10m\x1b[K{row}", y + 1);
    }
    let _ = write!(out, "\x1b[{};6H\x1b[?2026l", (h - 4).min(cut));
    out.into_bytes()
}

/// A scripted `OpenCode` session in a 40×80 window: 12 lines of talk, then
/// the block's 30 rows, one every 40 ms from 200 ms, two lines after it at
/// 1400 ms, and `talk` lines more, one every 40 ms; then, when `again`, the
/// same block typed once more the same way. At 905 ms, with 18 of its rows
/// typed, the window gets `h` rows. The agent draws nothing for `silent`
/// ms, then its whole screen for the new size, and goes on; when `over`, it
/// draws no row over its screen's last from then on.
fn session(h: u16, silent: u64, foot: bool, over: bool, talk: usize, again: bool) -> Vec<u8> {
    let mut ev: BTreeMap<u64, Vec<Option<usize>>> = BTreeMap::new();
    let more = if again { usize::from(ROWS) } else { 0 };
    for k in 0..=usize::from(ROWS) + talk + more {
        ev.entry(200 + 40 * k as u64).or_default().push(Some(k));
    }
    ev.entry(100).or_default().push(None);
    ev.entry(905).or_default();
    ev.entry(905 + silent).or_default().push(None);
    let mut bytes = Vec::new();
    let mut w = log::Writer::new(&mut bytes).unwrap();
    w.write(0, &Rec::Resize { rows: 40, cols: 80 }).unwrap();
    let mut lines: Vec<String> = (0..12)
        .map(|n| format!("     Line {n} of the talk."))
        .collect();
    let rows = block::lines(ID, ROWS, "", 60);
    let mut first = true;
    for (t, evs) in ev {
        if t == 905 {
            w.write(t * 1000, &Rec::Resize { rows: h, cols: 80 })
                .unwrap();
        }
        let mut draw = (t < 905 || t >= 905 + silent) && !evs.is_empty();
        for e in evs {
            match e {
                Some(k) if k < rows.len() => lines.push(format!("     {}", rows[k].trim_end())),
                Some(k) if k == rows.len() => {
                    lines.extend([String::new(), "     The chart is above.".into()]);
                }
                Some(k) if k <= rows.len() + talk => {
                    lines.push(format!("     More talk, line {}.", k - rows.len()));
                }
                Some(k) => {
                    let row = &rows[k - rows.len() - talk - 1];
                    lines.push(format!("     {}", row.trim_end()));
                }
                None => draw = true,
            }
        }
        if !draw {
            continue;
        }
        let size = if t < 905 {
            (40, 80)
        } else {
            (usize::from(h), 80)
        };
        let cut = if t < 905 { 40 } else { usize::from(h) };
        let mut out = if first {
            b"\x1b[?1049h".to_vec()
        } else {
            vec![]
        };
        out.extend(opencode(&lines, size, cut, foot, over && t >= 905));
        w.write(t * 1000, &Rec::Out(&out)).unwrap();
        if first {
            first = false;
            let card = Rec::Card {
                id: image(),
                cols: 56,
                rows: ROWS,
            };
            w.write(t * 1000 + 50_000, &card).unwrap();
            lines.push(String::new());
        }
    }
    w.write(4_000_000, &Rec::In(&b""[..])).unwrap();
    bytes
}

/// Whether the agent's own screen has a token of the block on a row over
/// its last one, the row a cut screen can leave from the old screen.
fn agent_has(screen: &vt100::Screen) -> bool {
    let (h, w) = screen.size();
    screen
        .rows(0, w)
        .take(usize::from(h).saturating_sub(1))
        .any(|row| {
            let chars: Vec<char> = row.chars().collect();
            block::find(&chars).iter().any(|t| t.id == ID)
        })
}

/// Whether the agent's own screen has a token of the block over its input
/// box, the six rows at its foot: a row it drew, not one the old screen left.
fn agent_has_above(screen: &vt100::Screen) -> bool {
    let (h, w) = screen.size();
    screen
        .rows(0, w)
        .take(usize::from(h).saturating_sub(6))
        .any(|row| {
            let chars: Vec<char> = row.chars().collect();
            block::find(&chars).iter().any(|t| t.id == ID)
        })
}

/// How many of the block's rows the agent's own screen has over its last
/// row.
fn agent_rows(screen: &vt100::Screen) -> usize {
    let (h, w) = screen.size();
    screen
        .rows(0, w)
        .take(usize::from(h).saturating_sub(1))
        .map(|row| {
            let chars: Vec<char> = row.chars().collect();
            block::find(&chars).iter().filter(|t| t.id == ID).count()
        })
        .sum()
}

/// The top of the block on the agent's own screen: the screen row its first
/// row would stand on, from its highest token; and whether its last row is
/// there.
fn agent_top(screen: &vt100::Screen) -> Option<(i32, bool)> {
    let (h, w) = screen.size();
    let mut top = None;
    let mut last = false;
    for (y, row) in screen.rows(0, w).enumerate().take(usize::from(h)) {
        let chars: Vec<char> = row.chars().collect();
        for t in block::find(&chars).into_iter().filter(|t| t.id == ID) {
            top.get_or_insert(i32::try_from(y).unwrap() - i32::from(t.row) + 1);
            last |= t.row == t.rows;
        }
    }
    top.map(|t| (t, last))
}

/// One run: the block's top on the agent's screen at each whole update, the
/// card's top in every frame (`None` for away), when the agent's screen
/// first had the block's last row, and each frame's bands of the card that
/// stand away from that top, by their screen row and card row; and each
/// frame's bands of the card while the agent's screen has the block on no
/// row over its last, by the same; when that first was; and each frame's
/// one-row bands of the card on the screen's last row while the block typed
/// again has a few rows, with how many.
#[derive(Default)]
struct Run {
    agent: Vec<(Duration, i32)>,
    frames: Vec<(Duration, Option<i32>)>,
    last: Option<Duration>,
    strays: Vec<(Duration, Bands)>,
    gone: Vec<(Duration, Bands)>,
    left: Option<Duration>,
    foot: Vec<(Duration, usize, Bands)>,
    above: Vec<(Duration, Bands)>,
    gone_above: Option<Duration>,
}

/// Bands of the card in a frame, by their screen row and card row.
type Bands = Vec<(u16, u16)>;

/// The log through the pipe as the 101-block gate composes it, the card
/// shown ahead by default, beside a terminal of its own as the oracle.
fn replay(bytes: &[u8]) -> Run {
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let mut pipe = Pipe::new((40, 80), f0, made, Some((80, 40)));
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::ByDefault);
    let mut deck = Cards::default();
    let mut agent = vt100::Parser::new(40, 80, 0);
    let mut out = Run::default();
    let mut seen = false;
    let mut real = false;
    // The rows of the block typed again, once it has gone.
    let mut again = 0;
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(1), |r| r.0);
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
                seen = agent_has(agent.screen());
                real = agent_has_above(agent.screen());
                if !real && out.last.is_some() {
                    out.gone_above.get_or_insert(*now);
                }
                if !seen && out.last.is_some() {
                    out.left.get_or_insert(*now);
                }
                if out.left.is_some() {
                    again = agent_rows(agent.screen());
                }
                if let Some((top, last)) = agent_top(agent.screen()) {
                    if out.agent.last().is_none_or(|a| a.1 != top) {
                        out.agent.push((*now, top));
                    }
                    if last {
                        out.last.get_or_insert(*now);
                    }
                }
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            let f = pipe.shown().unwrap();
            // The card's top: where its first row stands, from its highest
            // band, the one over the block.
            let band = f.bands.iter().find(|b| b.card == image());
            let top = band.map(|b| i32::from(b.row) - i32::from(b.first));
            let away: Vec<(u16, u16)> = f
                .bands
                .iter()
                .filter(|b| b.card == image())
                .filter(|b| Some(i32::from(b.row) - i32::from(b.first)) != top)
                .map(|b| (b.row, b.first))
                .collect();
            if !away.is_empty() {
                out.strays.push((due, away));
            }
            let all: Vec<(u16, u16)> = f
                .bands
                .iter()
                .filter(|b| b.card == image())
                .map(|b| (b.row, b.first))
                .collect();
            // While the block typed again has a few rows, a one-row band of
            // the card on the screen's last row.
            let last = agent.screen().size().0 - 1;
            let foot: Vec<(u16, u16)> = f
                .bands
                .iter()
                .filter(|b| b.card == image() && b.row == last && b.rows == 1)
                .map(|b| (b.row, b.first))
                .collect();
            if (1..=6).contains(&again) && !foot.is_empty() {
                out.foot.push((due, again, foot));
            }
            // Once the agent's screen has none of the block over its input
            // box, a band of the card on the row over its last.
            let over: Bands = all.iter().copied().filter(|b| b.0 + 1 == last).collect();
            if !real && out.last.is_some() && !over.is_empty() {
                out.above.push((due, over));
            }
            if !seen && !all.is_empty() && due >= Duration::from_millis(905) {
                out.gone.push((due, all));
            }
            if top.is_some() || !out.frames.is_empty() {
                out.frames.push((due, top));
            }
        }
    }
    out
}

/// Where the card stands against the block: at the first frame with the
/// block's last row, and at the end, once what came under it has settled.
/// Each as (the card's top, the block's top).
fn ends(r: &Run) -> [(Option<i32>, i32); 2] {
    let last = r.last.expect("the block's last row");
    let at = |t: Duration| r.agent.iter().rev().find(|a| a.0 <= t).unwrap().1;
    let first = r.frames.iter().find(|f| f.0 >= last).expect("a frame then");
    let end = r.frames.last().unwrap();
    [(first.1, at(first.0)), (end.1, at(end.0))]
}

/// The frames from the resize to the block's last row in which the card is
/// neither where it stood until the agent moved the block, nor where it ends.
fn between(r: &Run) -> Vec<(Duration, Option<i32>)> {
    let resized = Duration::from_millis(905);
    let last = r.last.expect("the block's last row");
    let stood = r
        .frames
        .iter()
        .rev()
        .find(|f| f.0 < resized)
        .and_then(|f| f.1);
    let held = r.agent.iter().rev().find(|a| a.0 <= resized).unwrap().1;
    let moved = r.agent.iter().find(|a| a.0 > resized && a.1 != held);
    let moved = moved.map_or(last, |a| a.0);
    let end = r.frames.iter().find(|f| f.0 >= last).and_then(|f| f.1);
    let during = r.frames.iter().filter(|f| f.0 >= resized && f.0 < last);
    during
        .filter(|(t, top)| *top != end && !(*top == stood && *t < moved))
        .copied()
        .collect()
}

/// Every case where the card does not end on its block, by `foot` and
/// `over`; and where the agent draws its new screen in time, every frame
/// before the end that is at a third place.
fn off(foot: bool, over: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, foot, over, 0, false));
        let name = format!("40 -> {h} rows, the agent silent {silent} ms");
        for ((card, block), when) in ends(&r).into_iter().zip(["at its last row", "at the end"]) {
            if card != Some(block) {
                out.push(format!(
                    "{name}, {when}: card at {card:?}, block at {block}"
                ));
            }
        }
        // A longer silence is the resize's own rule, `REDRAW`, not this.
        if silent < 500 {
            for (t, top) in between(&r) {
                out.push(format!("{name}, {} ms: card at {top:?}", t.as_millis()));
            }
        }
    }
    out
}

#[test]
fn a_card_taller_than_a_cut_screen_ends_on_its_block() {
    let off = off(false, false);
    assert!(off.is_empty(), "{off:#?}");
}

/// The same, the agent drawing its screen's last row too: no row of the old
/// screen is left.
#[test]
fn a_card_taller_than_a_cut_screen_drawn_whole_ends_on_its_block() {
    let off = off(true, false);
    assert!(off.is_empty(), "{off:#?}");
}

/// The same, the agent drawing its screen's last row after the resize but
/// not the row over it: the row of the old screen left there, over the
/// foot, is no piece of the block being typed, and the card still ends on
/// its block, not on that row.
#[test]
fn a_card_taller_than_a_cut_screen_ends_on_its_block_with_a_row_left_over_the_foot() {
    let off = off(true, true);
    assert!(off.is_empty(), "{off:#?}");
}

/// The row of the old screen left at the cut screen's foot holds one of the
/// block's tokens, but it is no piece of the card to draw: no frame shows a
/// slice of the card there, under the input box, away from its block.
#[test]
fn a_row_a_cut_screen_left_at_its_foot_draws_no_slice_of_the_card() {
    let mut off = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, false, false, 0, false));
        for (t, away) in r.strays {
            off.push(format!(
                "40 -> {h} rows, the agent silent {silent} ms, {} ms: card rows at \
                 (screen row, card row) {away:?}",
                t.as_millis()
            ));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// The same, the talk going on under the block until every row of it has
/// gone off the top of the agent's screen: the row of the old screen still
/// stands at the foot, and no frame shows any slice of the card while the
/// agent's screen has none of the block.
#[test]
fn a_row_a_cut_screen_left_at_its_foot_draws_no_card_once_the_block_is_gone() {
    let mut off = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, false, false, 24, false));
        assert!(r.left.is_some(), "40 -> {h} rows: the block never leaves");
        for (t, bands) in r.gone {
            off.push(format!(
                "40 -> {h} rows, the agent silent {silent} ms, {} ms: card rows at \
                 (screen row, card row) {bands:?}",
                t.as_millis()
            ));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// The same, the agent typing the same block again once it has gone: the
/// row of the old screen still stands at the foot, and while the block typed
/// again has a few rows, none of them that row's, no frame shows a slice of
/// the card on that row.
#[test]
fn a_row_a_cut_screen_left_at_its_foot_draws_no_card_while_the_block_is_typed_again() {
    let mut off = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, false, false, 24, true));
        assert!(r.left.is_some(), "40 -> {h} rows: the block never leaves");
        for (t, typed, bands) in r.foot {
            off.push(format!(
                "40 -> {h} rows, the agent silent {silent} ms, {} ms, {typed} rows typed \
                 again: card rows at (screen row, card row) {bands:?}",
                t.as_millis()
            ));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// The off-foot case of
/// [`a_card_taller_than_a_cut_screen_ends_on_its_block_with_a_row_left_over_the_foot`]:
/// the row of the old screen left over the foot is no piece of the card to
/// draw either, at 20 and 26 rows.
#[test]
fn a_row_a_cut_screen_left_over_its_foot_draws_no_slice_of_the_card() {
    let mut off = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, true, true, 0, false));
        let last = r.last.map(|t| t.as_millis());
        for (t, away) in r.strays {
            off.push(format!(
                "40 -> {h} rows, the agent silent {silent} ms, {} ms (block's last row first seen at {last:?} ms): card rows at \
                 (screen row, card row) {away:?}",
                t.as_millis()
            ));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

/// The same, the talk going on under the block until every row of it the
/// agent draws has gone off the top: the row of the old screen over the foot
/// still stands, and no frame shows a slice of the card on it.
#[test]
fn a_row_a_cut_screen_left_over_its_foot_draws_no_card_once_the_block_is_gone() {
    let mut off = Vec::new();
    for (h, silent) in [(20, 100), (20, 700), (26, 700)] {
        let r = replay(&session(h, silent, true, true, 24, false));
        assert!(
            r.gone_above.is_some(),
            "40 -> {h} rows: the block never leaves"
        );
        for (t, bands) in r.above {
            off.push(format!(
                "40 -> {h} rows, the agent silent {silent} ms, {} ms: card rows at \
                 (screen row, card row) {bands:?}",
                t.as_millis()
            ));
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}
