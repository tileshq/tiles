//! The short block ([`block::short_lines`]) through the whole pipe, as the
//! default of a composed session (ADR-234): each harness's screen typed a
//! row at a time, its block once long and once short, shows the same
//! frames, the card held and entering whole in the same place at the same
//! time, and no mark of either form on screen.

use std::fmt::Write as _;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

const ROWS: u16 = 60;
const COLS: u16 = 100;
const ID: &str = "a1b2c3";
/// The card's width in columns.
const WIDE: u16 = 72;
/// A row typed every 70 ms, inside the 57-77 ms and 65-100 ms a row two
/// harnesses were measured typing a block live.
const ROW_MS: u64 = 70;

fn image() -> CardId {
    kitty::image_id(u64::from_str_radix(ID, 16).unwrap())
}

/// The one card, `rows` tall, new at the first frame.
struct One {
    rows: u16,
    fresh: bool,
}

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        (card == image()).then_some((WIDE, self.rows))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == ID).then(|| Card {
            id: image(),
            cols: WIDE,
            rows: self.rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
            .then(image)
            .into_iter()
            .collect()
    }
}

/// The harnesses' screens, each as it lays out a reply around its box.
#[derive(Debug, Clone, Copy)]
enum Harness {
    /// On the main screen, its box under the reply, following it down.
    ClaudeCode,
    /// On the alternate screen, its box pinned to the foot.
    OpenCode,
    /// On the main screen, its box under the reply.
    Codex,
    /// On the alternate screen, a working line over a box pinned to the foot.
    Pi,
}

const HARNESSES: [Harness; 4] = [
    Harness::ClaudeCode,
    Harness::OpenCode,
    Harness::Codex,
    Harness::Pi,
];

impl Harness {
    fn alternate(self) -> bool {
        matches!(self, Self::OpenCode | Self::Pi)
    }

    /// The sign before a reply's first row, and the indent of the rest.
    fn sign(self) -> (&'static str, &'static str) {
        match self {
            Self::ClaudeCode => ("⏺ ", "  "),
            Self::Codex => ("• ", "  "),
            Self::OpenCode | Self::Pi => ("  ", "  "),
        }
    }

    /// The rows under the reply: a box that follows it, or one pinned to
    /// the foot with blank rows over it.
    fn foot(self) -> (bool, Vec<&'static str>) {
        match self {
            Self::ClaudeCode => (
                false,
                vec!["", "────────", "❯ ", "────────", "  ? for shortcuts"],
            ),
            Self::Codex => (false, vec!["", "› Ask Codex", "", "  gpt · 100% left"]),
            Self::OpenCode => (
                true,
                vec!["  ┃", "  ┃  Build", "  ╹▀▀▀▀▀▀▀", "   esc interrupt"],
            ),
            Self::Pi => (true, vec!["⠋ Working...", "────────", "> ", "────────"]),
        }
    }

    /// The whole screen with `typed` of `lines` written and `half` of the
    /// next, drawn as one synchronized frame.
    fn draw(self, lines: &[String], typed: usize, half: &str) -> Vec<u8> {
        let (sign, indent) = self.sign();
        let mut all: Vec<String> = (0..6).map(|n| format!("  earlier text {n:02}")).collect();
        all.push("› chart our weekly signups".into());
        all.push(String::new());
        let shown = lines[..typed].iter().map(String::as_str);
        let shown = shown.chain((!half.is_empty()).then_some(half));
        for (n, line) in shown.enumerate() {
            all.push(format!("{}{line}", if n == 0 { sign } else { indent }));
        }
        let (pinned, foot) = self.foot();
        let room = usize::from(ROWS) - foot.len();
        let mut screen: Vec<String> = all[all.len().saturating_sub(room)..].to_vec();
        if pinned {
            screen.resize(room, String::new());
        }
        screen.extend(foot.iter().map(|l| (*l).to_string()));
        screen.truncate(usize::from(ROWS));
        let mut out = String::from("\x1b[?2026h");
        for y in 0..usize::from(ROWS) {
            let l = screen.get(y).map_or("", String::as_str);
            let _ = write!(out, "\x1b[{};1H\x1b[2K{l}", y + 1);
        }
        out += "\x1b[?2026l";
        out.into_bytes()
    }
}

/// The block a composed session's model is given: tokens alone, long or
/// short.
fn block_of(rows: u16, short: bool) -> Vec<String> {
    let lines = if short {
        block::short_lines(ID, rows, "", usize::from(COLS))
    } else {
        block::lines(ID, rows, "", usize::from(COLS))
    };
    lines
        .into_iter()
        .map(|l| l.chars().take(block::TOKEN_LEN).collect())
        .collect()
}

/// A row half typed, as a model writes it: a short row's first three
/// characters, a token's first fourteen, up to its row's first digit.
fn half_of(line: &str) -> String {
    let n = if line.len() == block::SHORT_LEN {
        3
    } else {
        14
    };
    line.chars().take(n).collect()
}

/// What the terminal was shown of one session.
#[derive(Debug, Default, PartialEq, Eq)]
struct Played {
    /// Each frame: when, and its bytes.
    frames: Vec<(Duration, Vec<u8>)>,
    /// Frames whose screen shows a mark of either form.
    marks: Vec<Duration>,
    /// The first frame whose screen shows the card.
    first_card: Option<Duration>,
    /// When the block's last row was typed.
    last_row: Duration,
    /// The screen rows showing the card at the end.
    card_rows: Vec<u16>,
    /// The screen at the end, the card's cells blank.
    end: Vec<String>,
}

struct Lab {
    pipe: Pipe,
    seen: vt100::Parser,
    deck: One,
    now: Duration,
    out: Played,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl Lab {
    fn new(rows: u16, when: When) -> Self {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
        pipe.scene.entrance(Some((10, 26)), 8);
        pipe.scene.early(when);
        Self {
            pipe,
            seen: vt100::Parser::new(ROWS, COLS, 0),
            deck: One { rows, fresh: true },
            now: Duration::ZERO,
            out: Played::default(),
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.pipe.feed(bytes, self.now);
    }

    /// Every frame due in the next `by` ms, looked for every 10 ms.
    fn run(&mut self, by: u64) {
        let end = self.now + ms(by);
        while self.now < end {
            self.now += ms(10);
            if self.pipe.due().is_none_or(|d| d > self.now) {
                continue;
            }
            let bytes = self.pipe.frame(&mut self.deck, self.now);
            if bytes.is_empty() {
                continue;
            }
            self.seen.process(&bytes);
            let text = self.seen.screen().contents();
            if text.contains("[tile:") || text.split_whitespace().any(block::short_typed) {
                self.out.marks.push(self.now);
            }
            if self.out.first_card.is_none() && !card_rows(&self.seen).is_empty() {
                self.out.first_card = Some(self.now);
            }
            self.out.frames.push((self.now, bytes));
        }
    }
}

/// The screen rows that hold the card's placeholder cells.
fn card_rows(p: &vt100::Parser) -> Vec<u16> {
    (0..ROWS)
        .filter(|&y| {
            (0..COLS).any(|x| {
                p.screen()
                    .cell(y, x)
                    .is_some_and(|c| c.contents().contains(kitty::PLACEHOLDER))
            })
        })
        .collect()
}

/// Each row of the screen, the card's cells blank.
fn text(p: &vt100::Parser) -> Vec<String> {
    (0..ROWS)
        .map(|y| {
            let row: String = (0..COLS)
                .map(|x| match p.screen().cell(y, x).map(vt100::Cell::contents) {
                    Some(c) if !c.is_empty() && !c.contains(kitty::PLACEHOLDER) => c.to_string(),
                    _ => " ".to_string(),
                })
                .collect();
            row.trim_end().to_string()
        })
        .collect()
}

/// `harness` typing a `rows`-row block, long or `short`, a row every
/// [`ROW_MS`] with each row first half typed, then idle 3 s.
fn play(harness: Harness, rows: u16, short: bool, when: When) -> Played {
    let lines = block_of(rows, short);
    let mut lab = Lab::new(rows, when);
    if harness.alternate() {
        lab.feed(b"\x1b[?1049h\x1b[2J\x1b[H");
    }
    lab.feed(&harness.draw(&lines, 0, ""));
    lab.run(300);
    for typed in 0..lines.len() {
        lab.feed(&harness.draw(&lines, typed, &half_of(&lines[typed])));
        lab.run(ROW_MS / 2);
        if typed + 1 == lines.len() {
            lab.out.last_row = lab.now;
        }
        lab.feed(&harness.draw(&lines, typed + 1, ""));
        lab.run(ROW_MS / 2);
    }
    lab.run(3000);
    lab.out.card_rows = card_rows(&lab.seen);
    lab.out.end = text(&lab.seen);
    lab.out
}

/// The rows the block's tokens stand on in `harness`'s own screen, once
/// typed whole.
fn block_rows(harness: Harness, rows: u16) -> Vec<u16> {
    let lines = block_of(rows, false);
    let mut p = vt100::Parser::new(ROWS, COLS, 0);
    p.process(&harness.draw(&lines, lines.len(), ""));
    (0..ROWS)
        .filter(|&y| {
            let row: Vec<char> = (0..COLS)
                .map(|x| {
                    p.screen()
                        .cell(y, x)
                        .and_then(|c| c.contents().chars().next())
                        .unwrap_or(' ')
                })
                .collect();
            block::find(&row).iter().any(|t| t.id == ID)
        })
        .collect()
}

/// A typical card's block: 22 rows, and a tall one's, 41.
const SIZES: [u16; 2] = [22, 41];

#[test]
fn a_short_block_shows_every_frame_a_long_one_shows() {
    for harness in HARNESSES {
        for rows in SIZES {
            for when in [When::Never, When::ByDefault, When::Always] {
                let case = format!("{harness:?}, {rows} rows, {when:?}");
                let long = play(harness, rows, false, when);
                let short = play(harness, rows, true, when);
                assert!(!long.frames.is_empty(), "{case}: no frame");
                assert_eq!(
                    short.frames.len(),
                    long.frames.len(),
                    "{case}: as many frames"
                );
                for (n, (s, l)) in short.frames.iter().zip(&long.frames).enumerate() {
                    assert_eq!(s.0, l.0, "{case}: frame {n}'s time");
                    assert!(
                        s.1 == l.1,
                        "{case}: frame {n} at {:?}: {:?}\nlong: {:?}",
                        s.0,
                        String::from_utf8_lossy(&s.1),
                        String::from_utf8_lossy(&l.1)
                    );
                }
                assert_eq!(short, long, "{case}");
            }
        }
    }
}

#[test]
fn a_short_block_held_to_its_last_row_enters_whole_in_its_own_place() {
    for harness in HARNESSES {
        for rows in SIZES {
            let case = format!("{harness:?}, {rows} rows");
            let short = play(harness, rows, true, When::Never);
            assert!(
                short.marks.is_empty(),
                "{case}: a mark shown at {:?}",
                short.marks
            );
            let first = short
                .first_card
                .unwrap_or_else(|| panic!("{case}: no card"));
            assert!(
                first > short.last_row,
                "{case}: the card shown at {first:?}, before the last row at {:?}",
                short.last_row
            );
            assert_eq!(
                short.card_rows,
                block_rows(harness, rows),
                "{case}: in its block's place"
            );
            let (_, foot) = harness.foot();
            for line in foot.iter().filter(|l| !l.is_empty()) {
                assert!(
                    short.end.iter().any(|r| r == line.trim_end()),
                    "{case}: {line:?} gone: {:#?}",
                    short.end
                );
            }
        }
    }
}
