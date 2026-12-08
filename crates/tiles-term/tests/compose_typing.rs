//! A minute of typing under a shown card, replayed through the whole pipe in
//! kitty and in Ghostty, with the card held till whole and shown ahead: an `OpenCode` screen with its input box growing, its
//! notice after a copy at the screen's right over the card's rows, and the
//! next block typed while that notice stands. Every frame, each card on the
//! terminal is whole: its rows one run, each as wide as the card, none of
//! them written as anything but its placeholders; the notice is on no more
//! rows than on the agent's own screen.
#![cfg(feature = "compose")]
#![allow(clippy::format_push_string)]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, Band, CardId};
use tiles_term::kitty;

const ROWS: u16 = 40;
const COLS: u16 = 120;
/// The shown card's block, then the one typed later: id, rows.
const FIRST: (&str, u16) = ("a1b2c3", 21);
const NEXT: (&str, u16) = ("b4c5d6", 12);
/// Columns of both cards.
const WIDE: u16 = 58;
const NOTICE: &str = "Copied to clipboard";

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

/// Both cards; each is fresh once, when its block begins.
struct Cards(Vec<CardId>);

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        [FIRST, NEXT]
            .into_iter()
            .find(|(id, _)| image(id) == card)
            .map(|(_, rows)| (WIDE, rows))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let (_, rows) = [FIRST, NEXT].into_iter().find(|(i, _)| *i == id)?;
        Some(Card {
            id: image(id),
            cols: WIDE,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.0)
    }
}

/// The agent's screen: its conversation, the person's half-typed line in
/// its box at the foot, and its notice at the right.
#[derive(Default)]
struct Screen {
    talk: Vec<String>,
    typed: String,
    notice: bool,
}

impl Screen {
    /// One update that draws the whole screen anew.
    fn bytes(&self) -> Vec<u8> {
        let mut lines: Vec<String> = self
            .typed
            .as_bytes()
            .chunks(100)
            .map(|c| format!("  ┃  {}", String::from_utf8_lossy(c)))
            .collect();
        if lines.is_empty() {
            lines.push("  ┃  ".to_owned());
        }
        // The cursor stands after the last letter typed: the box's rows
        // from the blank one over it, and the column.
        let typed = lines.len();
        let column = lines.last().map_or(0, |l| l.chars().count());
        let mut foot = vec![String::new(), "  ┃".to_owned()];
        foot.extend(lines);
        foot.push("  ┃".to_owned());
        foot.push("  ┃  Build · scripted stub".to_owned());
        foot.push(format!("  ╹{}", "▀".repeat(100)));
        foot.push("   ~/work                                   ctrl+p commands".to_owned());
        let room = usize::from(ROWS) - foot.len();
        let from = self.talk.len().saturating_sub(room);
        let mut rows: Vec<String> = self.talk[from..].to_vec();
        rows.resize(room, String::new());
        rows.extend(foot);
        let mut out = String::from("\x1b[?2026h");
        for (y, row) in rows.iter().enumerate() {
            out += &format!("\x1b[{};1H\x1b[2K{row}", y + 1);
        }
        if self.notice {
            let width = NOTICE.len() + 4;
            for (y, inside) in [
                (3, String::new()),
                (4, NOTICE.to_owned()),
                (5, String::new()),
            ] {
                out += &format!("\x1b[{y};94H┃  {inside:<width$}┃");
            }
        }
        out += &format!("\x1b[{};{}H\x1b[?2026l", room + 2 + typed, column + 1);
        out.into_bytes()
    }
}

struct Lab {
    pipe: Pipe,
    /// What Tiles wrote, as the terminal has it.
    seen: vt100::Parser,
    /// The agent's own screen.
    plain: vt100::Parser,
    now: Duration,
    cards: Cards,
    screen: Screen,
    /// Each fault seen, with when.
    faults: Vec<String>,
    frames: usize,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl Lab {
    fn new(ghostty: bool, early: When) -> Self {
        let mut facts = Facts::default();
        let which = if ghostty {
            facts.version = Some("ghostty 1.4.0".to_owned());
            facts.colours = [Some((220, 220, 220)), Some((10, 10, 20)), None];
            facts.cell_px = Some((10, 20));
            facts.sync = true;
            Sink::PlaceholderSteps
        } else {
            Sink::PlaceholderKitty
        };
        let sink = sink::make_for(which, 10, 7, &facts);
        let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
        pipe.scene.entrance(Some((10, 26)), 8);
        pipe.scene.early(early);
        let mut lab = Self {
            pipe,
            seen: vt100::Parser::new(ROWS, COLS, 0),
            plain: vt100::Parser::new(ROWS, COLS, 0),
            now: Duration::ZERO,
            cards: Cards(Vec::new()),
            screen: Screen::default(),
            faults: Vec::new(),
            frames: 0,
        };
        lab.feed(b"\x1b[?1049h\x1b[2J\x1b[H");
        lab
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.plain.process(bytes);
        self.pipe.feed(bytes, self.now);
    }

    /// The agent draws its screen as it stands.
    fn draw(&mut self) {
        let bytes = self.screen.bytes();
        self.feed(&bytes);
    }

    /// `by` ms on, every frame written that is due, each one checked.
    fn run(&mut self, by: u64) {
        let end = self.now + ms(by);
        while self.now < end {
            self.now += ms(10);
            if self.pipe.due().is_some_and(|d| d <= self.now) {
                let bytes = self.pipe.frame(&mut self.cards, self.now);
                self.seen.process(&bytes);
                self.frames += 1;
                self.check();
            }
        }
    }

    /// A block typed row by row, with the lines the agent says after it;
    /// the notice comes up at row `notice` of it.
    fn reply(&mut self, (id, rows): (&str, u16), title: &str, after: &[&str], notice: u16) {
        self.cards.0.push(image(id));
        self.screen.talk.push(String::new());
        self.screen.talk.push(format!(
            "     ⚙ tiles_tiles_chart [v=1, form=column, title={title}]"
        ));
        self.screen.talk.push(String::new());
        // A composed run asks the model for its tokens alone.
        for (row, line) in (0..).zip(block::lines(id, rows, "", usize::from(WIDE))) {
            self.screen.notice |= row == notice;
            let token = &line[..block::TOKEN_LEN];
            self.screen.talk.push(format!("     {token}"));
            self.draw();
            self.run(90);
        }
        for line in after {
            self.screen.talk.push((*line).to_owned());
        }
        self.draw();
    }

    /// Faults of the terminal's screen as it stands.
    fn check(&mut self) {
        let at = self.now.as_millis();
        let bands = self.pipe.shown().map_or(&[][..], |f| &f.bands[..]);
        for fault in broken(&self.seen, bands, &self.plain) {
            self.faults.push(format!("{at} ms: {fault}"));
        }
        let notices = |p: &vt100::Parser| {
            let s = p.screen();
            (0..ROWS)
                .filter(|y| s.contents_between(*y, 0, *y, COLS).contains(NOTICE))
                .count()
        };
        let (seen, own) = (notices(&self.seen), notices(&self.plain));
        if seen > own {
            self.faults.push(format!(
                "{at} ms: the notice on {seen} rows, on the agent's own screen {own}"
            ));
        }
    }
}

/// Each card row's mark, the second character of its placeholder cells.
fn row_marks() -> Vec<char> {
    kitty::placeholder_rows(1, 1, 40)
        .iter()
        .filter_map(|row| {
            let mut after = row.chars().skip_while(|c| *c != kitty::PLACEHOLDER);
            after.nth(1)
        })
        .collect()
}

/// What is wrong with the cards on `p`'s screen: a row between a card's top
/// and its foot that is not its, a row of it narrower than the card, its
/// rows out of order, or its first or last row missing where the screen
/// does not cut it. `bands`, the last frame's, tell how many rows the card
/// at a place has: kitty's entrance is a picture of another id. A card shown
/// ahead stops short of its last row only while `agent`, the agent's own
/// screen, has not typed it: it has every row the agent has typed, and the
/// agent's own row under it.
fn broken(p: &vt100::Parser, bands: &[Band], agent: &vt100::Parser) -> Vec<String> {
    let s = p.screen();
    let marks = row_marks();
    // Each card's rows on the screen: placeholder cells and the card row the
    // first of them says.
    let mut cards: BTreeMap<u32, BTreeMap<u16, (u16, Option<usize>)>> = BTreeMap::new();
    for y in 0..ROWS {
        for x in 0..COLS {
            let Some(c) = s.cell(y, x) else { continue };
            let text = c.contents();
            if !text.contains(kitty::PLACEHOLDER) {
                continue;
            }
            let card = match c.fgcolor() {
                vt100::Color::Rgb(red, green, blue) => u32::from_be_bytes([0, red, green, blue]),
                _ => 0,
            };
            let row = cards.entry(card).or_default().entry(y).or_default();
            if row.0 == 0 {
                let mark = text.chars().nth(1);
                row.1 = marks.iter().position(|m| Some(*m) == mark);
            }
            row.0 += 1;
        }
    }
    let mut out = Vec::new();
    for (card, rows) in cards {
        let (Some(&top), Some(&foot)) = (rows.keys().min(), rows.keys().max()) else {
            continue;
        };
        let total = bands
            .iter()
            .find(|b| (b.row..b.row + b.rows).contains(&top))
            .map(|b| usize::from(b.card_rows));
        let text = |y: u16| s.contents_between(y, 0, y, COLS).trim_end().to_owned();
        for y in top..=foot {
            match rows.get(&y) {
                None => out.push(format!(
                    "card {card:x} rows {top} to {foot}: row {y} is {:?}",
                    text(y)
                )),
                Some((n, _)) if *n != WIDE => {
                    out.push(format!(
                        "card {card:x}: row {y} has {n} of its {WIDE} cells"
                    ));
                }
                Some(_) => {}
            }
            let (here, under) = (rows.get(&y), rows.get(&(y + 1)));
            if let (Some((_, Some(upper))), Some((_, Some(lower)))) = (here, under)
                && *lower != upper + 1
            {
                out.push(format!(
                    "card {card:x}: its row {upper} at {y}, then its row {lower}"
                ));
            }
        }
        let first = rows[&top].1;
        if top > 0 && first != Some(0) {
            out.push(format!(
                "card {card:x}: drawn from its row {first:?} at {top}, the row over it is {:?}",
                text(top - 1)
            ));
        }
        let last = rows[&foot].1;
        let typing = total
            .and_then(|n| typed(agent, n))
            .filter(|(has, n)| has < n);
        let rising = typing.is_some_and(|(has, _)| {
            let own = agent.screen().contents_between(foot + 1, 0, foot + 1, COLS);
            last.is_some_and(|l| l + 1 >= has) && text(foot + 1) == own.trim_end()
        });
        if foot + 1 < ROWS && !rising && total.is_some_and(|n| last != Some(n - 1)) {
            out.push(format!(
                "card {card:x}: drawn to its row {last:?} of {total:?} at {foot}, the row under it is {:?}",
                text(foot + 1)
            ));
        }
    }
    out
}

/// How many rows of the block of `total` rows the agent's screen `p` shows
/// typed, by the highest number on its tokens, and `total`.
fn typed(p: &vt100::Parser, total: usize) -> Option<(usize, usize)> {
    let tail = format!("/{total:02}]");
    let s = p.screen();
    let has = (0..ROWS)
        .filter_map(|y| {
            let line = s.contents_between(y, 0, y, COLS);
            let at = line.find(&tail)?;
            line.get(at.checked_sub(2)?..at)?.parse::<usize>().ok()
        })
        .max()?;
    Some((has, total))
}

const WORDS: &str = "show me four charts and while you are at it tell me why the numbers moved the way they did over the last few weeks ";

/// When the notice of the last copy comes up: before the next block, or
/// while it is typed.
#[derive(Clone, Copy, Debug)]
enum Copy {
    Before,
    During,
}

/// A minute of use: a shown card, a minute of typing that grows the box,
/// a copy that puts the notice up for a while, another, Enter, and the next
/// block typed under the notice.
fn minute(ghostty: bool, early: When, copy: Copy) -> Lab {
    let mut lab = Lab::new(ghostty, early);
    lab.screen.talk = vec![String::new(), "  ┃  show me the first chart".to_owned()];
    lab.draw();
    lab.run(300);
    // Lines enough under it that the card stands at the screen's top, under
    // where the notice comes.
    lab.reply(
        FIRST,
        "Signups rose to 310",
        &[
            "",
            "     Here is the chart you asked for.",
            "",
            "     Run the export now? y/n",
            "",
            "     ▣  Build · scripted · 3.6s",
            "",
            "  ┃  no, not now",
            "",
            "     Fine, nothing was exported.",
            "",
            "     ▣  Build · scripted · 0.8s",
        ],
        u16::MAX,
    );
    lab.run(1500);
    let shown = (0..ROWS).any(|y| {
        (0..COLS).any(|x| {
            lab.seen
                .screen()
                .cell(y, x)
                .is_some_and(|c| c.contents().contains(kitty::PLACEHOLDER))
        })
    });
    assert!(shown, "the first card is not on the terminal");
    // A key every 140 ms for a minute; a drag copies at 20 s and at 50 s.
    let keys: Vec<char> = WORDS.chars().cycle().take(60_000 / 140).collect();
    for (k, c) in keys.iter().enumerate() {
        let t = k * 140;
        lab.screen.typed.push(*c);
        let last = matches!(copy, Copy::Before) && t >= 50_000;
        lab.screen.notice = (20_000..23_000).contains(&t) || last;
        lab.draw();
        lab.run(140);
    }
    // Enter: the line goes into the conversation and the reply begins while
    // the notice still stands.
    let typed = std::mem::take(&mut lab.screen.typed);
    lab.screen.talk.push(String::new());
    for chunk in typed.as_bytes().chunks(100) {
        lab.screen
            .talk
            .push(format!("  ┃  {}", String::from_utf8_lossy(chunk)));
    }
    lab.draw();
    lab.run(400);
    lab.reply(
        NEXT,
        "Four charts",
        &[
            "",
            "     Here are the four.",
            "",
            "     ▣  Build · scripted · 2.1s",
        ],
        if matches!(copy, Copy::During) {
            4
        } else {
            u16::MAX
        },
    );
    lab.run(3000);
    lab.screen.notice = false;
    lab.draw();
    lab.run(1000);
    lab
}

fn judged(ghostty: bool, early: When) {
    for copy in [Copy::Before, Copy::During] {
        let lab = minute(ghostty, early, copy);
        let first = lab.faults.iter().take(12).cloned().collect::<Vec<_>>();
        assert!(
            lab.faults.is_empty(),
            "{copy:?}: {} of {} frames' checks failed; the first:\n{}\nthe screen at the end:\n{}",
            lab.faults.len(),
            lab.frames,
            first.join("\n"),
            lab.seen.screen().contents()
        );
    }
}

#[test]
fn a_minute_of_typing_under_a_shown_card_keeps_every_row_of_it_in_kitty() {
    judged(false, When::Never);
}

#[test]
fn a_minute_of_typing_under_a_shown_card_keeps_every_row_of_it_in_ghostty() {
    judged(true, When::Never);
}

#[test]
fn a_minute_of_typing_under_a_card_shown_ahead_keeps_every_row_of_it_in_kitty() {
    judged(false, When::Always);
}

#[test]
fn a_minute_of_typing_under_a_card_shown_ahead_keeps_every_row_of_it_in_ghostty() {
    judged(true, When::Always);
}
