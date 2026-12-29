//! `tiles replay <log>`: a log of `TILES_COMPOSE_RECORD` through the same
//! pipe a session runs, on the log's own clock, and its numbers. Pictures
//! are stand-ins of a fixed size, so the bytes out count cells and commands
//! and not the cards' pixels.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use tiles_term::block;
use tiles_term::compose::contained;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::log;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId, LOG_HEAD, Rec};
use tiles_term::image::Rgba;

pub const USAGE: &str = "tiles replay <log> [--sink <kitty|steps|precut|sixel>] [--no-motion] [--out <file>] [--text <file>] [--frames]";

/// Bytes of a stand-in picture.
const PICTURE: usize = 64;
/// Most frames written after the log's last record.
const LAST: usize = 200;

/// The log's cards.
#[derive(Default)]
struct Logged {
    cards: HashMap<CardId, Card>,
    fresh: Vec<CardId>,
    /// One cell in pixels, as the log's terminal said.
    cell: Option<(u16, u16)>,
}

impl Art for Logged {
    fn png(&mut self, card: CardId, step: u8, first: u16, _: u16) -> Option<Vec<u8>> {
        self.cards.get(&card)?;
        let mut png = vec![step; PICTURE];
        png[..4].copy_from_slice(&card.to_le_bytes());
        png[4..6].copy_from_slice(&first.to_le_bytes());
        Some(png)
    }

    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.cards.get(&card).map(|c| (c.cols, c.rows))
    }

    /// One colour by step, at the log's cells or 8 by 16.
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let c = self.cards.get(&card)?;
        let count = count.min(c.rows.checked_sub(first)?);
        let (w, h) = self.cell.unwrap_or((8, 16));
        let (w, h) = (
            u32::from(c.cols) * u32::from(w),
            u32::from(count) * u32::from(h),
        );
        Rgba::new(
            w,
            h,
            [step, 90, 200, 255].repeat(usize::try_from(w * h).ok()?),
        )
    }
}

impl Deck for Logged {
    fn card(&mut self, id: &str) -> Option<Card> {
        tiles_term::compose::logged_ids(id).find_map(|c| self.cards.get(&c).copied())
    }

    fn missing(&mut self) -> bool {
        false
    }

    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// One frame written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sent {
    /// The log's clock.
    at: Duration,
    bytes: usize,
    held: bool,
    /// Rows whose cells or cards differ from the frame before.
    changed: Vec<u16>,
    /// Rows of the terminal with marker text once it is drawn.
    bare: usize,
    /// Rows under a card.
    cards: usize,
}

/// What a replay gives.
#[derive(Debug, Default)]
struct Replay {
    /// Every byte for the terminal, in order.
    out: Vec<u8>,
    sent: Vec<Sent>,
    /// Real time each frame took to compose and encode.
    took: Vec<Duration>,
    /// Each block whose last row came: that time, and its card's first frame.
    blocks: Vec<(String, Duration, Option<Duration>)>,
    records: usize,
    failures: u32,
}

/// Plays `bytes` as a log. `frames` is a card's entrance, `None` for none.
fn replay(bytes: &[u8], which: Sink, frames: Option<(u16, u16)>) -> Result<Replay, String> {
    if !bytes.starts_with(LOG_HEAD) {
        return Err("not a Tiles replay log".into());
    }
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(t, r)| (Duration::from_micros(t), r))
        .collect();
    let facts = recs.iter().find_map(|(_, r)| match r {
        Rec::Facts(json) => Facts::from_json(json),
        _ => None,
    });
    let size = recs.iter().find_map(|(_, r)| match r {
        Rec::Resize { rows, cols } => Some((*rows, *cols)),
        _ => None,
    });
    let (Some(facts), Some(size)) = (facts, size) else {
        return Err("the log names no terminal or no size".into());
    };
    let mut play = Play::new(facts, size, which, frames);
    let mut later: Vec<CardId> = Vec::new();
    // A card's record comes after the frame that looked for it, so its picture
    // is known from the start. The log says nothing of when it was made: it
    // is told to the scene with its block's first row, the latest a session
    // could.
    for (_, rec) in &recs {
        if let Rec::Card { id, cols, rows } = *rec {
            let card = Card { id, cols, rows };
            if play.deck.cards.insert(id, card).is_none() {
                later.push(id);
            }
        }
    }
    play.out.records = recs.len();
    let mut first = true;
    for (at, rec) in &recs {
        play.until(*at);
        play.clock = play.clock.max(*at);
        match *rec {
            Rec::Out(chunk) => {
                if !later.is_empty() && chunk.windows(6).any(|w| w == b"[tile:") {
                    play.deck.fresh.append(&mut later);
                }
                play.feed(chunk, *at);
            }
            // The first is the size the pipe was made for.
            Rec::Resize { .. } if std::mem::take(&mut first) => {}
            Rec::Resize { rows, cols } => play.resize(rows, cols, *at),
            Rec::Facts(_) | Rec::In(_) | Rec::Card { .. } | Rec::Exit(_) => {}
        }
        play.until(*at + Duration::from_micros(1));
    }
    play.end(recs.last().map_or(Duration::ZERO, |r| r.0));
    Ok(play.out)
}

/// A replay under way.
struct Play {
    pipe: Pipe,
    deck: Logged,
    /// The agent's own screen, and the one the terminal shows.
    agent: vt100::Parser,
    terminal: vt100::Parser,
    before: Option<tiles_term::compose::Frame>,
    whole: HashSet<String>,
    /// The log's clock.
    clock: Duration,
    out: Replay,
}

impl Play {
    fn new(facts: Facts, size: (u16, u16), which: Sink, frames: Option<(u16, u16)>) -> Self {
        let steps = frames.map_or(0, |(n, _)| u8::try_from(n).unwrap_or(u8::MAX));
        let sink = sink::make(which, steps, &facts);
        let (entrance, sink_steps) = sink::entrance(sink.as_ref(), frames);
        let mut pipe = Pipe::new(size, facts, sink, None);
        pipe.scene.entrance(entrance, sink_steps);
        let (rows, cols) = pipe.size();
        let mut play = Self {
            deck: Logged {
                cell: pipe.router.facts.cell_px,
                ..Logged::default()
            },
            pipe,
            agent: vt100::Parser::new(rows, cols, 0),
            terminal: vt100::Parser::new(rows, cols, 0),
            before: None,
            whole: HashSet::new(),
            clock: Duration::ZERO,
            out: Replay::default(),
        };
        let enter = play.pipe.enter();
        play.write(&enter);
        play
    }

    fn write(&mut self, bytes: &[u8]) {
        self.out.out.extend_from_slice(bytes);
        process(&mut self.terminal, bytes);
    }

    fn feed(&mut self, chunk: &[u8], at: Duration) {
        let effects = self.pipe.feed(chunk, at);
        self.write(&effects.to_terminal);
        let mouse = self.pipe.mouse();
        self.write(&mouse);
        process(&mut self.agent, chunk);
        let screen = self.agent.screen();
        for id in rows_of(screen)
            .iter()
            .flat_map(|row| block::find(row))
            .filter(|t| t.row == t.rows)
            .map(|t| t.id)
            .collect::<Vec<_>>()
        {
            if self.whole.insert(id.clone()) {
                self.out.blocks.push((id, at, None));
            }
        }
    }

    fn resize(&mut self, rows: u16, cols: u16, at: Duration) {
        self.pipe.resize(rows, cols, at);
        let (rows, cols) = self.pipe.size();
        for parser in [&mut self.agent, &mut self.terminal] {
            if contained(|| parser.screen_mut().set_size(rows, cols)).is_none() {
                *parser = vt100::Parser::new(rows, cols, 0);
            }
        }
    }

    /// Writes the frames due before `at`.
    fn until(&mut self, at: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < at) {
            // Never before what made it due.
            self.clock = self.clock.max(due);
            if !self.frame(self.clock) {
                break;
            }
        }
    }

    /// The frames left once the agent is done, and the way out.
    fn end(&mut self, at: Duration) {
        let mut now = at;
        for _ in 0..LAST {
            let Some(due) = self.pipe.due() else { break };
            now = now.max(due);
            self.frame(now);
        }
        self.out.failures = self.pipe.failures();
        let bytes = self.pipe.leave();
        self.write(&bytes);
    }

    /// Writes the frame of `now`; `false` when the next is due no later,
    /// so it makes no progress.
    fn frame(&mut self, now: Duration) -> bool {
        let start = Instant::now();
        let bytes = self.pipe.frame(&mut self.deck, now);
        self.out.took.push(start.elapsed());
        self.write(&bytes);
        self.pipe.landed(now);
        let after = self.pipe.due();
        let Some(shown) = self.pipe.shown().cloned() else {
            return after.is_none_or(|d| d > now);
        };
        for (id, _, first) in self.out.blocks.iter_mut().filter(|b| b.2.is_none()) {
            let ids: Vec<CardId> = tiles_term::compose::logged_ids(id).collect();
            if shown.bands.iter().any(|b| ids.contains(&b.card)) {
                *first = Some(now);
            }
        }
        let under = |f: &tiles_term::compose::Frame, y: u16| {
            f.bands
                .iter()
                .filter(|b| (b.row..b.row + b.rows).contains(&y))
                .map(|b| (b.card, b.first + (y - b.row), b.col, b.step))
                .collect::<Vec<_>>()
        };
        let changed = (0..shown.rows)
            .filter(|y| {
                self.before
                    .as_ref()
                    .filter(|b| (b.rows, b.cols) == (shown.rows, shown.cols))
                    .is_none_or(|b| b.row(*y) != shown.row(*y) || under(b, *y) != under(&shown, *y))
            })
            .collect();
        let bare = bare(self.terminal.screen());
        let cards = (0..shown.rows).filter(|y| !under(&shown, *y).is_empty());
        self.out.sent.push(Sent {
            at: now,
            bytes: bytes.len(),
            held: shown.held,
            changed,
            bare,
            cards: cards.count(),
        });
        self.before = Some(shown);
        after.is_none_or(|d| d > now)
    }
}

/// Feeds a screen that is only looked at; one that panics starts again.
fn process(parser: &mut vt100::Parser, bytes: &[u8]) {
    if contained(|| parser.process(bytes)).is_none() {
        let (rows, cols) = parser.screen().size();
        *parser = vt100::Parser::new(rows, cols, 0);
    }
}

/// Rows of `screen` that show a block's mark, whole or short.
fn bare(screen: &vt100::Screen) -> usize {
    rows_of(screen)
        .iter()
        .map(|row| row.iter().collect::<String>())
        .filter(|text| {
            text.contains("[tile:")
                || text
                    .split_whitespace()
                    .any(|w| block::short_row(w).is_some() || block::short_typed(w))
        })
        .count()
}

/// A screen's rows, one character a column.
fn rows_of(screen: &vt100::Screen) -> Vec<Vec<char>> {
    let (rows, cols) = screen.size();
    (0..rows)
        .map(|y| {
            (0..cols)
                .map(|x| {
                    let cell = screen.cell(y, x);
                    cell.and_then(|c| c.contents().chars().next())
                        .unwrap_or(' ')
                })
                .collect()
        })
        .collect()
}

impl Replay {
    /// The numbers, one a line.
    fn report(&self) -> String {
        let mut s = String::new();
        let count = |f: &dyn Fn(&Sent) -> bool| self.sent.iter().filter(|x| f(x)).count();
        let _ = writeln!(s, "records {}", self.records);
        let _ = writeln!(s, "frames {}", self.sent.len());
        let _ = writeln!(
            s,
            "frames with nothing to write {}",
            count(&|x| x.bytes == 0)
        );
        let _ = writeln!(s, "bare marker frames {}", count(&|x| x.bare > 0));
        let _ = writeln!(s, "held frames {}", count(&|x| x.held));
        let held = self.sent.windows(2).filter(|w| w[0].held && w[1].held);
        let most = held.map(|w| w[1].changed.len()).max().unwrap_or(0);
        let _ = writeln!(s, "most rows changed between two held frames {most}");
        // Below the conversation an agent's own foot goes on.
        let held = self.sent.windows(2).filter(|w| w[0].held && w[1].held);
        let top = held.flat_map(|w| &w[1].changed).min();
        let _ = writeln!(
            s,
            "highest row changed between two held frames {}",
            top.map_or("none".into(), ToString::to_string)
        );
        let _ = writeln!(s, "bytes out {}", self.out.len());
        let biggest = self.sent.iter().map(|x| x.bytes).max().unwrap_or(0);
        let _ = writeln!(s, "largest frame {biggest} bytes");
        let mut took = self.took.clone();
        took.sort_unstable();
        let at = |p: usize| {
            let i = (took.len() * p / 100).min(took.len().saturating_sub(1));
            took.get(i).copied().unwrap_or_default().as_secs_f64() * 1000.0
        };
        let _ = writeln!(
            s,
            "compose and encode, ms: p50 {:.3} p95 {:.3} p99 {:.3} most {:.3}",
            at(50),
            at(95),
            at(99),
            at(100)
        );
        for (id, last, first) in &self.blocks {
            let Some(first) = first else {
                let _ = writeln!(s, "block {id} never shown as a card");
                continue;
            };
            let gap = first.saturating_sub(*last).as_secs_f64() * 1000.0;
            let size = self.sent.iter().find(|x| x.at == *first);
            let bytes = size.map_or(0, |x| x.bytes);
            let _ = writeln!(
                s,
                "block {id} last row to its card {gap:.1} ms, that frame {bytes} bytes"
            );
        }
        let _ = writeln!(s, "failures caught {}", self.failures);
        s
    }

    /// Every frame, one a line.
    fn frames(&self) -> String {
        let mut s = String::new();
        for x in &self.sent {
            let _ = writeln!(
                s,
                "{:10.1} {} {} bytes, {} card rows, rows {:?}",
                x.at.as_secs_f64() * 1000.0,
                if x.held { "held" } else { "live" },
                x.bytes,
                x.cards,
                x.changed
            );
        }
        s
    }
}

/// `tiles replay`.
pub fn main(args: &[String]) -> ExitCode {
    let args = match parse(args) {
        Ok(args) => args,
        Err(why) => return crate::help::Misuse::of("replay", why).exit(),
    };
    match run(&args) {
        Ok(said) => {
            print!("{said}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("tiles: {}", tiles_term::sanitize::line(&why, 300));
            ExitCode::FAILURE
        }
    }
}

/// A parsed `tiles replay`.
struct Args<'a> {
    path: &'a str,
    out: Option<&'a str>,
    text: Option<&'a str>,
    list: bool,
    which: Sink,
    motion: bool,
}

fn parse(args: &[String]) -> Result<Args<'_>, String> {
    let (mut path, mut out, mut text, mut list) = (None, None, None, false);
    let (mut which, mut motion) = (Sink::PlaceholderKitty, true);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--sink" => {
                which = match it.next().map(String::as_str) {
                    Some("kitty") => Sink::PlaceholderKitty,
                    Some("steps") => Sink::PlaceholderSteps,
                    Some("precut") => Sink::Precut,
                    Some("sixel") => Sink::Sixel,
                    _ => return Err("--sink needs kitty, steps, precut or sixel".into()),
                }
            }
            "--no-motion" => motion = false,
            "--frames" => list = true,
            "--out" => out = Some(it.next().ok_or("--out needs a file")?.as_str()),
            "--text" => text = Some(it.next().ok_or("--text needs a file")?.as_str()),
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(crate::help::unexpected("replay", flag));
            }
            a if path.is_none() => path = Some(a),
            _ => return Err("replay takes one log".into()),
        }
    }
    Ok(Args {
        path: path.ok_or("replay needs a log")?,
        out,
        text,
        list,
        which,
        motion,
    })
}

fn run(args: &Args<'_>) -> Result<String, String> {
    let Args {
        path,
        out,
        text,
        list,
        which,
        motion,
    } = *args;
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let bytes = log::from_text(&bytes).unwrap_or(bytes);
    if let Some(text) = text {
        std::fs::write(text, log::to_text(&bytes))
            .map_err(|e| format!("cannot write {text}: {e}"))?;
    }
    let frames = motion.then(|| crate::motion::Motion::On.frames()).flatten();
    let played = replay(&bytes, which, frames)?;
    if let Some(out) = out {
        std::fs::write(out, &played.out).map_err(|e| format!("cannot write {out}: {e}"))?;
    }
    let list = if list { played.frames() } else { String::new() };
    Ok(list + &played.report())
}

#[cfg(test)]
mod tests {
    use super::bare;

    fn screen(text: &str) -> vt100::Parser {
        let mut parser = vt100::Parser::new(6, 40, 0);
        parser.process(text.as_bytes());
        parser
    }

    #[test]
    fn a_leaked_row_of_either_block_is_counted() {
        let leaked = screen("[tile:a1b2c3 01/22]\r\n[t02]\r\n  [t03]\r\n[t0");
        assert_eq!(bare(leaked.screen()), 4);
        let clean = screen("Signups dipped in W3\r\nsee [t] and t02");
        assert_eq!(bare(clean.screen()), 0);
    }
}
