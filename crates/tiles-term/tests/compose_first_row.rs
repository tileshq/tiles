//! A card at its block's first row, for every agent, as ADR-137 shows it
//! where `TILES_COMPOSE_EARLY=1` tells no layout ahead. While a block is
//! typed, no row the agent shows as that block stands blank on our screen:
//! from the frame that has its first row, the card is drawn in its place, as
//! far as it is typed or as far as the room under it goes. Measured as the
//! matrix does ('SPACE'): the rows the agent shows as the block while our
//! frame has them blank, from its first row to its card.
//!
//! Unset, `tiles run` shows no card ahead (ADR-233): the block is held to its
//! last row and the whole card enters there, which the held tests below pin.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Colour, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The longest a stretch of two or more blank block rows may last: the
/// limit as recommended (red over 0.3 s).
const MOST: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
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

/// A block row on the agent's own screen.
#[derive(Debug, Clone, Copy)]
struct Token {
    card: CardId,
    /// Its screen row.
    y: u16,
    /// Which row of the block it is, from 1, and how many there are; `None`
    /// while it is still being typed.
    n: Option<(u16, u16)>,
}

/// The block rows on the agent's own screen, top first.
fn token_rows(agent: &vt100::Parser) -> Vec<Token> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for (y, row) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let n = row
            .get(at + 13..at + 18)
            .and_then(|t| Some((t.get(0..2)?.parse().ok()?, t.get(3..5)?.parse().ok()?)));
        if let (Ok(id), Ok(y)) = (u64::from_str_radix(id, 16), u16::try_from(y)) {
            out.push(Token {
                card: kitty::image_id(id),
                y,
                n,
            });
        }
    }
    out
}

/// Whether row `y` of the agent's own screen shows nothing: an empty row of
/// its input box, in a colour of its own, shows the box.
fn agent_blank(agent: &vt100::Parser, y: u16) -> bool {
    let cols = agent.screen().size().1;
    let empty = agent
        .screen()
        .rows(0, cols)
        .nth(usize::from(y))
        .is_none_or(|row| row.trim().is_empty());
    empty && !agent_toned(agent, y)
}

/// Whether row `y` of our frame shows nothing: no text and no card.
fn blank(f: &Frame, y: u16) -> bool {
    let band = f.bands.iter().any(|b| (b.row..b.row + b.rows).contains(&y));
    !band && f.row(y).iter().all(|c| c.text.as_str().trim().is_empty())
}

/// Whether row `y` of the agent's own screen is empty in a colour of its
/// own, as a row of Codex's input box over and under its `›` line.
fn agent_toned(agent: &vt100::Parser, y: u16) -> bool {
    let cols = agent.screen().size().1;
    (0..cols).all(|x| {
        agent
            .screen()
            .cell(y, x)
            .is_some_and(|c| c.contents().trim().is_empty() && c.bgcolor() != vt100::Color::Default)
    })
}

/// Whether row `y` of our frame is such a row, with no card on it.
fn toned(f: &Frame, y: u16) -> bool {
    blank(f, y) && f.row(y).iter().all(|c| c.style.bg != Colour::Default)
}

/// One block's space before its card.
#[derive(Debug, Default, Clone)]
struct Space {
    card: CardId,
    /// When its first row was on the agent's screen.
    first: Option<Duration>,
    /// When our frame first had its card.
    shown: Option<Duration>,
    /// The longest stretch with two or more of its rows blank, and the most
    /// rows in it.
    long: Duration,
    rows: usize,
    /// The stretch open now.
    open: Option<(Duration, usize)>,
    /// Frames on which its card, shown while the block was typed, stood
    /// shorter than its room.
    short: usize,
    /// The first of them.
    first_short: Option<String>,
    /// Frames on which it stood past its room: on a row the agent has not
    /// typed that is no room for it.
    over: usize,
    /// The first of them.
    first_over: Option<String>,
    /// The most rows the agent had empty in a colour of their own under the
    /// block while it was typed with its card shown: its input box's.
    toned: usize,
    /// Frames on which our screen showed fewer of them under the card.
    covered: usize,
    /// The first of them.
    first_covered: Option<String>,
    /// When the block's last row was first on the agent's screen.
    last: Option<Duration>,
    /// Frames that had its card before its last row, and the first of them.
    before_last: usize,
    first_before_last: Option<String>,
    /// On the frame that first had its card: the rows it covered, and the
    /// rows the agent showed as the block.
    arrived: Option<(u16, usize)>,
    /// The most rows its card covered from that frame to its settled
    /// entrance frame.
    entering_rows: u16,
    /// Its entrance frames shown, in order, each once, until the settled one;
    /// and that settled frame's number.
    steps: Vec<u8>,
    settled: Option<u8>,
}

impl Space {
    fn first_to_card(&self) -> Option<Duration> {
        Some(self.shown?.saturating_sub(self.first?))
    }
}

struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    blocks: BTreeMap<CardId, Space>,
    now: Duration,
}

impl Lab {
    /// Every frame due before `until`.
    fn run(&mut self, until: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < until) {
            self.now = self.now.max(due);
            self.pipe.frame(&mut self.cards, self.now);
            self.look(self.now);
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }

    /// Our frame at `now` against the agent's screen.
    fn look(&mut self, now: Duration) {
        let rows = token_rows(&self.agent);
        for t in &rows {
            let s = self.blocks.entry(t.card).or_insert(Space {
                card: t.card,
                ..Space::default()
            });
            s.first.get_or_insert(now);
        }
        let Some(f) = self.pipe.shown() else {
            return;
        };
        for s in self.blocks.values_mut() {
            arrives(s, f, &rows, now);
            if s.shown.is_some() || f.bands.iter().any(|b| b.card == s.card) {
                s.shown.get_or_insert(now);
                if let Some((from, n)) = s.open.take() {
                    close(s, from, now, n);
                }
                keeps_room(s, f, &self.agent, &rows, now);
                keeps_box(s, f, &self.agent, &rows, now);
                continue;
            }
            let n = rows
                .iter()
                .filter(|t| t.card == s.card && blank(f, t.y))
                .count();
            match (n >= 2, s.open) {
                (true, None) => s.open = Some((now, n)),
                (true, Some((from, most))) => s.open = Some((from, most.max(n))),
                (false, Some((from, most))) => {
                    s.open = None;
                    close(s, from, now, most);
                }
                (false, None) => {}
            }
        }
    }
}

/// How the card of `s` arrives on frame `f`: whether it is there before its
/// block's last row is on the agent's screen, how many rows it covers on its
/// first frame against the rows the agent shows as the block, and its
/// entrance frames until it settles.
fn arrives(s: &mut Space, f: &Frame, rows: &[Token], now: Duration) {
    let typed: Vec<&Token> = rows.iter().filter(|t| t.card == s.card).collect();
    if s.last.is_none()
        && typed
            .iter()
            .any(|t| t.n.is_some_and(|(n, total)| n == total))
    {
        s.last = Some(now);
    }
    let bands: Vec<_> = f.bands.iter().filter(|b| b.card == s.card).collect();
    let Some(band) = bands.first() else {
        return;
    };
    if s.last.is_none() {
        s.before_last += 1;
        s.first_before_last.get_or_insert_with(|| {
            format!(
                "{} ms: {} rows of the card shown with {} of its rows typed",
                now.as_millis(),
                bands.iter().map(|b| b.rows).sum::<u16>(),
                typed.len(),
            )
        });
    }
    let covered: u16 = bands.iter().map(|b| b.rows).sum();
    s.arrived.get_or_insert((covered, typed.len()));
    if s.settled.is_none() {
        s.entering_rows = s.entering_rows.max(covered);
        if s.steps.last() != Some(&band.step) {
            s.steps.push(band.step);
        }
        if band.step >= band.steps {
            s.settled = Some(band.steps);
        }
    }
}

/// Whether the card of `s`, shown while its block is typed, takes its room
/// on frame `f`: every row of the block the agent shows, and as many of
/// the rows still to come as the longest stretch of blank rows the agent
/// has under them holds, but one, as ADR-137 lays a card out. Counted on
/// `s` when it does not. Where there is not room enough the card stops
/// there, at the agent's last typed row and that room: counted on `s` when
/// it stands past them. Only a stretch at the screen's own foot may be taken
/// whole.
fn keeps_room(s: &mut Space, f: &Frame, agent: &vt100::Parser, rows: &[Token], now: Duration) {
    let typed: Vec<&Token> = rows.iter().filter(|t| t.card == s.card).collect();
    let Some((at, n, total)) = typed
        .iter()
        .rev()
        .find_map(|t| t.n.map(|(n, total)| (t.y, n, total)))
    else {
        return;
    };
    let last = typed.last().map_or(at, |t| t.y);
    // A row typed in part after the last whole one is a row to come.
    let more = total.saturating_sub(n + (last - at));
    if more == 0 {
        return;
    }
    let screen = agent.screen().size().0;
    let (mut free, mut most) = (0, 0);
    let mut y = last + 1;
    while y < screen {
        let run = (y..screen).take_while(|y| agent_blank(agent, *y)).count();
        let run = u16::try_from(run).unwrap_or(u16::MAX);
        let foot = y + run == screen;
        // One row of a stretch stays, and the screen's foot keeps a short
        // one whole.
        if !(foot && run <= 2) {
            free = free.max(run.saturating_sub(1));
            most = most.max(if foot { run } else { run.saturating_sub(1) });
        }
        y += run.max(1);
    }
    let room = more.min(free);
    let shown: u16 = f
        .bands
        .iter()
        .filter(|b| b.card == s.card)
        .map(|b| b.rows)
        .sum();
    let want = u16::try_from(typed.len()).unwrap_or(u16::MAX) + room;
    if shown < want {
        s.short += 1;
        s.first_short.get_or_insert_with(|| {
            format!(
                "{} ms: the card stood {shown} rows, its {} typed rows and {room} of room \
                 are {want}",
                now.as_millis(),
                typed.len(),
            )
        });
    }
    let most = u16::try_from(typed.len()).unwrap_or(u16::MAX) + more.min(most);
    if shown > most {
        s.over += 1;
        s.first_over.get_or_insert_with(|| {
            format!(
                "{} ms: the card stood {shown} rows, its {} typed rows and its room are {most}",
                now.as_millis(),
                typed.len(),
            )
        });
    }
}

/// Whether the card of `s`, shown while its block is typed, leaves the
/// agent's input box whole on frame `f`: each row the agent has empty in a
/// colour of its own under the block is such a row under the card on our
/// screen too. Counted on `s` when one is not.
fn keeps_box(s: &mut Space, f: &Frame, agent: &vt100::Parser, rows: &[Token], now: Duration) {
    let typed = rows.iter().filter(|t| t.card == s.card);
    let (Some(last), Some(band)) = (
        typed.map(|t| t.y).max(),
        f.bands.iter().find(|b| b.card == s.card),
    ) else {
        return;
    };
    let screen = agent.screen().size().0;
    let theirs = (last + 1..screen)
        .filter(|y| agent_toned(agent, *y))
        .count();
    let ours = (band.row..f.rows).filter(|y| toned(f, *y)).count();
    s.toned = s.toned.max(theirs);
    if ours < theirs {
        s.covered += 1;
        s.first_covered.get_or_insert_with(|| {
            format!(
                "{} ms: the card on rows {} to {}, {ours} of the agent's {theirs} empty rows \
                 of the box left",
                now.as_millis(),
                band.row,
                band.row + band.rows - 1,
            )
        });
    }
}

fn close(s: &mut Space, from: Duration, to: Duration, rows: usize) {
    if to.saturating_sub(from) >= s.long {
        s.long = to.saturating_sub(from);
        s.rows = s.rows.max(rows);
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink with the
/// cards shown at their first row as `when` says: each block's space.
fn replay(bytes: &[u8], when: When) -> Vec<Space> {
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .expect("facts");
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let made = sink::make(Sink::PlaceholderKitty, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    pipe.scene.early(when);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        blocks: BTreeMap::new(),
        now: Duration::ZERO,
    };
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } => {
                if lab.pipe.resize(rows, cols, *at) {
                    lab.look(*at);
                }
                lab.agent.screen_mut().set_size(rows, cols);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                lab.agent.process(b);
                let _ = lab.pipe.feed(b, *at);
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    lab.run(end);
    let mut out: Vec<Space> = lab.blocks.into_values().collect();
    for s in &mut out {
        if let Some((from, n)) = s.open.take() {
            close(s, from, end, n);
        }
    }
    out.sort_by_key(|s| s.first);
    out
}

/// What `TILES_FIRST_ROW_EARLY` says: 1 and 0 as `tiles run` reads
/// `TILES_COMPOSE_EARLY`. Unset is ADR-137's card in its block's own place,
/// which this measure is for: held, as `tiles run` is unset (ADR-233), every
/// block fails it.
fn when() -> When {
    match std::env::var("TILES_FIRST_ROW_EARLY").as_deref() {
        Ok("1") => When::Always,
        Ok("0") => When::Never,
        _ => When::ByDefault,
    }
}

/// A recorded first chart under `fixtures/compose/first-row/`: the agent's
/// setup and its first chart, the person's input left out and every path
/// blanked. Recorded in kitty with a scripted model, on 2 December 2026.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/first-row/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// The first chart of `name` with its card in its block's own place
/// (ADR-137), as `TILES_COMPOSE_EARLY=1` shows it where no layout is told
/// ahead: its card from the frame with its first row, and never two of its
/// rows blank for longer than [`MOST`].
fn first_chart_has_no_space(name: &str) {
    let spaces = replay(&fixture(name), When::ByDefault);
    let s = spaces.first().expect("a block");
    assert!(s.shown.is_some(), "{name}: the card never showed: {s:?}");
    assert!(
        s.long <= MOST,
        "{name}: {} rows of the block blank on our screen for {:?} before its card \
         (first row to card {:?})",
        s.rows,
        s.long,
        s.first_to_card(),
    );
}

/// Claude Code 2.1.333 on the main screen, kitty 0.51.1: a 41-row card
/// in a 40-row window. Held, its longest stretch with two or more of its
/// rows blank was 35 rows for 1.39 s.
#[test]
fn claude_inline_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("claude-inline");
}

/// Claude Code 2.1.333 on the alternate screen, kitty 0.32.2. Held, its
/// longest stretch with two or more of its rows blank was 39 rows for
/// 1.45 s.
#[test]
fn claude_full_screen_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("claude-full");
}

/// Codex, kitty 0.51.1. Held, its longest stretch with two or more of its
/// rows blank was 33 rows for 1.40 s.
#[test]
fn codex_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("codex");
}

/// Pi 1.7.0, kitty 0.32.2. Held, its longest stretch with two or more of
/// its rows blank was 37 rows for 1.43 s.
#[test]
fn pi_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("pi");
}

/// The first chart of `name` with its card in its block's own place
/// (ADR-137): on every frame while the block is typed,
/// its card keeps the room it stands in, not only on its first, and never
/// drops back to the rows typed so far to grow row by row from there.
fn first_card_keeps_its_room(name: &str) {
    let spaces = replay(&fixture(name), When::ByDefault);
    let s = spaces.first().expect("a block");
    assert!(s.shown.is_some(), "{name}: the card never showed: {s:?}");
    assert_eq!(
        s.short,
        0,
        "{name}: on {} frames the card stood shorter than its room, first at {}",
        s.short,
        s.first_short.as_deref().unwrap_or_default(),
    );
    assert_eq!(
        s.over,
        0,
        "{name}: on {} frames the card stood past its typed rows and its room, first at {}",
        s.over,
        s.first_over.as_deref().unwrap_or_default(),
    );
}

#[test]
fn claude_inline_keeps_its_first_cards_room_while_it_is_typed() {
    first_card_keeps_its_room("claude-inline");
}

#[test]
fn claude_full_screen_keeps_its_first_cards_room_while_it_is_typed() {
    first_card_keeps_its_room("claude-full");
}

#[test]
fn codex_keeps_its_first_cards_room_while_it_is_typed() {
    first_card_keeps_its_room("codex");
}

#[test]
fn pi_keeps_its_first_cards_room_while_it_is_typed() {
    first_card_keeps_its_room("pi");
}

/// Codex's input box is its `›` line between two empty rows in the box's
/// own colour. Its first chart, taller than the room over the box, is typed
/// with its card in the block's own place: on every frame the card stops
/// over the box's first row, which is the box's and no room for the card's
/// rows to come.
#[test]
fn codex_keeps_its_input_box_whole_while_its_first_card_is_typed() {
    let spaces = replay(&fixture("codex"), When::ByDefault);
    let s = spaces.first().expect("a block");
    assert!(s.shown.is_some(), "the card never showed: {s:?}");
    assert_eq!(s.toned, 2, "the box's empty rows over and under its line");
    assert_eq!(
        s.covered,
        0,
        "on {} frames the card stood on a row of the box, first at {}",
        s.covered,
        s.first_covered.as_deref().unwrap_or_default(),
    );
}

/// The first chart of `name` as `tiles run` shows it with
/// `TILES_COMPOSE_EARLY` unset (ADR-233): no row of its card on any frame
/// before the block's last row is on the agent's screen, and then the whole
/// card at once, over every row the agent shows as the block, entering
/// through its frames to the settled card without a row added on the way.
fn first_chart_arrives_whole_at_its_last_row(name: &str) {
    let spaces = replay(&fixture(name), When::Never);
    let s = spaces.first().expect("a block");
    assert!(
        s.last.is_some(),
        "{name}: the block's last row never came: {s:?}"
    );
    assert!(s.shown.is_some(), "{name}: the card never showed: {s:?}");
    assert_eq!(
        s.before_last,
        0,
        "{name}: on {} frames the card showed before its block's last row, first at {}",
        s.before_last,
        s.first_before_last.as_deref().unwrap_or_default(),
    );
    let (covered, typed) = s.arrived.expect("its first frame");
    assert!(
        usize::from(covered) >= typed,
        "{name}: the card's first frame covered {covered} rows of the {typed} the agent \
         showed as the block",
    );
    assert_eq!(
        s.entering_rows, covered,
        "{name}: the card grew from {covered} rows while it entered",
    );
    let settled = s.settled.expect("a settled card");
    assert!(
        s.steps.len() >= 2 && s.steps.first() < Some(&settled) && s.steps.last() == Some(&settled),
        "{name}: the card came in without its entrance: frames {:?} of {settled}",
        s.steps,
    );
}

/// Claude Code on its alternate screen: the owner's case for ADR-233, a
/// card that grew from the top down while the block was typed.
#[test]
fn claude_full_screen_holds_its_first_chart_and_the_whole_card_enters_at_its_last_row() {
    first_chart_arrives_whole_at_its_last_row("claude-full");
}

#[test]
fn claude_inline_holds_its_first_chart_and_the_whole_card_enters_at_its_last_row() {
    first_chart_arrives_whole_at_its_last_row("claude-inline");
}

#[test]
fn codex_holds_its_first_chart_and_the_whole_card_enters_at_its_last_row() {
    first_chart_arrives_whole_at_its_last_row("codex");
}

#[test]
fn pi_holds_its_first_chart_and_the_whole_card_enters_at_its_last_row() {
    first_chart_arrives_whole_at_its_last_row("pi");
}

/// Recorded runs of any agent: `TILES_FIRST_ROW` names their logs, a `:`
/// between, as `tiles run` writes them or as text. Each block's space and
/// its first row to card are printed; none may have two or more rows blank
/// for longer than [`MOST`], and no card may stand shorter than its room.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_run_draws_its_card_at_the_first_row() {
    let paths = std::env::var("TILES_FIRST_ROW").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let spaces = replay(&bytes, when());
        for (n, s) in spaces.iter().enumerate() {
            println!(
                "{path}: chart {}: {} rows blank for {:?}; first row to card {:?}; \
                 {} frames shorter than its room",
                n + 1,
                s.rows,
                s.long,
                s.first_to_card(),
                s.short,
            );
            if s.long > MOST || s.shown.is_none() || s.short > 0 {
                red.push(format!("{path} chart {}", n + 1));
            }
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}
