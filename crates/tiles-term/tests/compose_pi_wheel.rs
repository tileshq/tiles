//! A wheel in a hold under Pi: Pi 1.7.0 with a scripted model, recorded in
//! kitty 0.32.2 (`fixtures/compose/wheel/pi.txt`: Pi's setup, the first
//! chart's card, then from Pi's repaint after a drag to the second chart's
//! card). The person wheels up 3 and down 6 while the second chart's block of
//! 43 rows is typed; Pi's view stays scrolled, with its own scrollbar in the
//! screen's last column and 'Jump to latest message' under the conversation,
//! until Ctrl+End. In Pi's scrolled view the block grows row by row until
//! Ctrl+End shows its last. While it is typed, the rows Pi shows of it are
//! blank on our screen, with Pi's own lines and scrollbar on them; its card
//! comes whole with its block's last row, entering. Every row Pi shows of a
//! whole block is on our screen as the card's, as Pi has it, and never
//! blank; a row Pi draws its own line over, as 'Jump to latest message',
//! shows that line.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::{block, kitty};

/// What Pi writes under a scrolled view.
const SCROLLED: &str = "Jump to latest message";
/// The longest a row of a block in Pi's scrolled view may be off our
/// screen: the scene's own wait for a scroll (100 ms) and a frame or two.
const MOST: Duration = Duration::from_millis(300);

fn log_text() -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/wheel/pi.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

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

/// Each block row on Pi's own screen: its card, its screen row, what
/// stands on it but the token, and its number in the block (0 when it
/// reads none) and whether it is the block's last.
fn token_rows(agent: &vt100::Parser) -> Vec<(CardId, u16, String, (u16, bool))> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for (y, row) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let end = (at + block::TOKEN_LEN).min(row.len());
        let rest = format!("{}{:w$}{}", &row[..at], "", &row[end..], w = end - at);
        let count = row.get(at + 13..at + 18).unwrap_or_default();
        let (n, of) = count.split_once('/').unwrap_or_default();
        let at = (n.parse().unwrap_or(0), !n.is_empty() && n == of);
        if let (Ok(id), Ok(y)) = (u64::from_str_radix(id, 16), u16::try_from(y)) {
            out.push((kitty::image_id(id), y, rest.trim_end().to_string(), at));
        }
    }
    out
}

/// Whether `c` is one of the box-drawing characters a scrollbar is made of.
fn lines(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

/// The text of row `y` of our frame.
fn ours(f: &Frame, y: u16) -> String {
    let cells = f.row(y).iter().filter(|c| c.width > 0);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    row.trim_end().to_string()
}

/// A stretch of frames in which a block row Pi shows in its scrolled view
/// was not on our screen as it should be: a whole block's as its card's, a
/// typed block's blank.
#[derive(Debug, Default, Clone, Copy)]
struct Hole {
    from: Duration,
    to: Duration,
    rows: usize,
}

impl Hole {
    fn long(&self) -> Duration {
        self.to.saturating_sub(self.from)
    }
}

/// The replay, and every hole.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    open: Option<Hole>,
    holes: Vec<Hole>,
    /// Frames drawn while Pi's view was scrolled.
    scrolled: usize,
    /// When Pi first showed a row of each card's block that was not its
    /// last: the block is typed in the recording.
    typed: BTreeMap<CardId, Duration>,
    /// When Pi first showed each card's last row.
    last_row: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, and its entrance's step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// The furthest entrance step each card reached, and its settled step.
    settled: BTreeMap<CardId, (u8, u8)>,
    /// A typed block's card on our screen before its last row, or a card
    /// that came cut.
    faults: Vec<String>,
    now: Duration,
    /// The fault put into each frame read, and how many it changed.
    tamper: Tamper,
    tampered: usize,
}

impl Lab {
    /// Every frame due before `until`; none before the last record fed.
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

    /// Our frame at `now` against Pi's screen.
    fn look(&mut self, now: Duration) {
        let scrolled = self.agent.screen().contents().contains(SCROLLED);
        let rows = token_rows(&self.agent);
        for (card, _, _, (_, last)) in &rows {
            if *last {
                self.last_row.entry(*card).or_insert(now);
            } else if !self.last_row.contains_key(card) {
                self.typed.entry(*card).or_insert(now);
            }
        }
        let Some(shown) = self.pipe.shown() else {
            return;
        };
        let mut f = shown.clone();
        let typed = |c: CardId| {
            let last = self.last_row.get(&c);
            self.typed
                .get(&c)
                .is_some_and(|from| last.is_some_and(|l| from < l))
        };
        let typing = self.typed.keys().any(|c| !self.last_row.contains_key(c));
        self.tampered += usize::from(self.tamper.put(&mut f, typed, typing));
        let f = &f;
        let fresh: Vec<CardId> = f
            .bands
            .iter()
            .map(|b| b.card)
            .filter(|c| !self.first_band.contains_key(c))
            .collect();
        for b in &f.bands {
            self.first_band.entry(b.card).or_insert((now, b.step));
            let reached = self.settled.entry(b.card).or_insert((b.step, b.steps));
            reached.0 = reached.0.max(b.step);
            if self.typed.contains_key(&b.card) && !self.last_row.contains_key(&b.card) {
                self.faults.push(format!(
                    "{now:?}: card {} at step {}, rows {}..{}, before its block's last row{}",
                    b.card,
                    b.step,
                    b.first,
                    b.first + b.rows,
                    if scrolled { ", Pi's view scrolled" } else { "" }
                ));
            }
        }
        let covered = |card: CardId, y: u16| {
            f.bands
                .iter()
                .any(|b| b.card == card && (b.row..b.row + b.rows).contains(&y))
        };
        // The card's, or the line Pi drew over it, as Pi has it; its
        // scrollbar alone is no line.
        let words = |rest: &str| rest.chars().any(|c| !c.is_whitespace() && !lines(c));
        let shown = |card: CardId, y: u16, rest: &str| {
            covered(card, y) || (words(rest) && ours(f, y) == rest)
        };
        // A whole block's rows are the card's; a typed block's are blank
        // where the token stands, Pi's own lines kept.
        let right = |(card, y, rest, _): &(CardId, u16, String, (u16, bool))| {
            if self.last_row.contains_key(card) {
                shown(*card, *y, rest)
            } else {
                ours(f, *y) == *rest
            }
        };
        // A card comes whole: at its first frame it shows as many of its
        // rows as Pi shows of its block but under Pi's own lines. Pi's
        // screen may be read in the middle of its redraw, a row or two off
        // ours, so rows are counted, not matched.
        for card in fresh {
            let mut of: Vec<u16> = rows
                .iter()
                .filter(|r| r.0 == card && !words(&r.2))
                .map(|r| r.3.0)
                .collect();
            of.sort_unstable();
            of.dedup();
            let has: u16 = f
                .bands
                .iter()
                .filter(|b| b.card == card)
                .map(|b| b.rows)
                .sum();
            if usize::from(has) < of.len() {
                self.faults.push(format!(
                    "{now:?}: card {card} came cut, {has} rows of the {} Pi shows",
                    of.len()
                ));
            }
        }
        let missing = rows.iter().filter(|r| !right(r)).count();
        self.scrolled += usize::from(scrolled);
        if scrolled && missing > 0 {
            let hole = self.open.get_or_insert(Hole {
                from: now,
                to: now,
                rows: 0,
            });
            hole.to = now;
            hole.rows = hole.rows.max(missing);
        } else if let Some(mut hole) = self.open.take() {
            hole.to = now;
            self.holes.push(hole);
        }
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink, each
/// frame read with `tamper` put into it.
fn replay(bytes: &[u8], tamper: Tamper) -> Lab {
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
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        open: None,
        holes: Vec::new(),
        scrolled: 0,
        typed: BTreeMap::new(),
        last_row: BTreeMap::new(),
        first_band: BTreeMap::new(),
        settled: BTreeMap::new(),
        faults: Vec::new(),
        now: Duration::ZERO,
        tamper,
        tampered: 0,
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
    if let Some(mut hole) = lab.open.take() {
        hole.to = end;
        lab.holes.push(hole);
    }
    lab
}

/// The cards of blocks typed in the recording, each with its block's last
/// row's time.
fn typed(lab: &Lab) -> Vec<(CardId, Duration)> {
    lab.typed
        .iter()
        .filter_map(|(card, from)| Some((*card, *from, *lab.last_row.get(card)?)))
        .filter(|(_, from, last)| from < last)
        .map(|(card, _, last)| (card, last))
        .collect()
}

/// What is wrong with a typed block's card: it came early, late, or
/// without its whole entrance.
fn entrance(lab: &Lab, card: CardId, last: Duration) -> Option<String> {
    match lab.first_band.get(&card) {
        None => Some(format!("card {card} never came; its last row at {last:?}")),
        Some(&(first, _)) if first < last || first > last + MOST => Some(format!(
            "card {card} first at {first:?}, its last row at {last:?}"
        )),
        Some(&(_, step)) if step != 1 => Some(format!("card {card} came at step {step}")),
        Some(_) => match lab.settled.get(&card) {
            Some(&(reached, steps)) if reached < steps => Some(format!(
                "card {card}'s entrance stopped at step {reached} of {steps}"
            )),
            _ => None,
        },
    }
}

/// A fault put into every frame the judge reads, as a product with it would
/// draw that frame: the judge must fail each. The typed block's card is the
/// one each moves or cuts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tamper {
    /// The frame as the product drew it.
    None,
    /// The card a row off.
    Row,
    /// The card a column off.
    Col,
    /// Its entrance goes from its first step straight to settled.
    SkipMid,
    /// Its entrance stops a step short of settled.
    StopShort,
    /// Its first frame shows half its rows.
    CutFirst,
    /// It comes four rows a step until settled.
    RowsIn,
    /// Whole at its first step, then half its rows until settled.
    CutMid,
    /// Every other card is hidden while a block is typed.
    HideWhole,
}

impl Tamper {
    /// Puts the fault into `f`, `typed` telling the card of a block typed
    /// in the recording whose last row has come, `typing` whether a block
    /// is being typed; whether it changed the frame.
    fn put(self, f: &mut Frame, typed: impl Fn(CardId) -> bool, typing: bool) -> bool {
        let before = f.bands.clone();
        if self == Self::HideWhole && typing {
            f.bands.retain(|b| typed(b.card));
        }
        let (rows, cols) = (f.rows, f.cols);
        for b in f.bands.iter_mut().filter(|b| typed(b.card)) {
            match self {
                Self::Row if b.row > 0 => b.row -= 1,
                Self::Row if b.row + b.rows < rows => b.row += 1,
                Self::Col if b.col > 0 => b.col -= 1,
                Self::Col if b.col + b.cols < cols => b.col += 1,
                Self::SkipMid if b.step > 1 => b.step = b.steps,
                Self::StopShort if b.step == b.steps && b.steps > 1 => b.step -= 1,
                Self::CutFirst if b.step == 1 => b.rows = b.rows.div_ceil(2),
                Self::RowsIn if b.step < b.steps => b.rows = b.rows.min(u16::from(b.step) * 4),
                Self::CutMid if b.step > 1 && b.step < b.steps => b.rows = b.rows.div_ceil(2),
                _ => {}
            }
        }
        f.bands != before
    }
}

/// The longest hole.
fn worst(holes: &[Hole]) -> Hole {
    holes
        .iter()
        .copied()
        .max_by_key(Hole::long)
        .unwrap_or_default()
}

/// What the judge finds wrong in a replay: a fault, a typed block's card
/// that came wrong, or a hole longer than `MOST`.
fn judge(lab: &Lab) -> Result<(), String> {
    if !lab.faults.is_empty() {
        return Err(format!("{:#?}", lab.faults));
    }
    let wrong: Vec<String> = typed(lab)
        .into_iter()
        .filter_map(|(card, last)| entrance(lab, card, last))
        .collect();
    if !wrong.is_empty() {
        return Err(format!("{wrong:?}"));
    }
    let worst = worst(&lab.holes);
    if worst.long() > MOST {
        return Err(format!(
            "block rows Pi shows were not the card's on our screen for {:?} \
             (up to {} rows, from {:?}); every hole: {:?}",
            worst.long(),
            worst.rows,
            worst.from,
            lab.holes
        ));
    }
    Ok(())
}

#[test]
fn a_block_in_pi_s_scrolled_view_enters_whole_with_its_last_row() {
    let lab = replay(&log_text(), Tamper::None);
    // The recording is the scene: Pi's view was scrolled in many frames,
    // and one block typed in it.
    assert!(lab.scrolled > 20, "{}", lab.scrolled);
    let typed = typed(&lab);
    assert_eq!(typed.len(), 1, "{:?} {:?}", lab.typed, lab.last_row);
    assert_eq!(judge(&lab), Ok(()));
}

/// The judge fails the scene with `tamper` put into every frame it reads.
fn bites(tamper: Tamper) {
    let lab = replay(&log_text(), tamper);
    assert!(lab.tampered > 0, "{tamper:?} changed no frame");
    let verdict = judge(&lab);
    println!(
        "typed {:?}, last rows {:?}, {} frames changed",
        lab.typed, lab.last_row, lab.tampered
    );
    println!("{tamper:?}: {verdict:?}");
    assert!(verdict.is_err(), "the judge passes {tamper:?}");
}

#[test]
fn the_judge_fails_a_card_a_row_off() {
    bites(Tamper::Row);
}

#[test]
fn the_judge_fails_a_card_a_column_off() {
    bites(Tamper::Col);
}

#[test]
fn the_judge_fails_an_entrance_that_skips_its_middle() {
    bites(Tamper::SkipMid);
}

#[test]
fn the_judge_fails_an_entrance_that_stops_short() {
    bites(Tamper::StopShort);
}

#[test]
fn the_judge_fails_a_first_frame_cut() {
    bites(Tamper::CutFirst);
}

#[test]
fn the_judge_fails_a_card_that_comes_row_by_row() {
    bites(Tamper::RowsIn);
}

#[test]
fn the_judge_fails_a_card_cut_after_its_first_frame() {
    bites(Tamper::CutMid);
}

#[test]
fn the_judge_fails_a_whole_card_hidden_in_a_hold() {
    bites(Tamper::HideWhole);
}

/// The same on recorded runs of Pi: `TILES_PI_WHEEL` names their logs, a
/// `:` between, as `tiles run` writes them or as text.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_pi_run_shows_its_scrolled_blocks() {
    let paths = std::env::var("TILES_PI_WHEEL").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let lab = replay(&bytes, Tamper::None);
        let worst = worst(&lab.holes);
        let late: Vec<_> = typed(&lab)
            .into_iter()
            .filter_map(|(card, last)| entrance(&lab, card, last))
            .collect();
        println!(
            "{path}: {} frames scrolled, worst hole {:?} ({} rows, from {:?}), {} holes, {} faults, {late:?}",
            lab.scrolled,
            worst.long(),
            worst.rows,
            worst.from,
            lab.holes.len(),
            lab.faults.len()
        );
        for fault in &lab.faults {
            println!("  {fault}");
        }
        if judge(&lab).is_err() {
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
