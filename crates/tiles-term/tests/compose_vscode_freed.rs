//! A picture the cut-picture route deletes leaves no pattern in VS Code.
//!
//! VS Code's terminal, xterm.js, keeps a picture a cell: a kitty placement
//! gives each cell it covers a tile of the picture, a character written to
//! a cell takes its tile away, and a kitty delete drops the picture but
//! keeps the tiles, which then draw a hatched placeholder. kitty, Ghostty,
//! Warp, `WezTerm` and Rex drop a deleted picture's placement whole.
//!
//! `fixtures/vscode/dashboard-moves-line-card.txt`: a session recorded in
//! VS Code 1.150 on a Mac (xterm.js 6.1, images on, 55 by 188) with a
//! scripted stand-in agent: a line card of 64 by 27 at row 2, then a
//! dashboard of 42 by 43 whose block moves every row up 24, the line card's
//! tail at row 1 as a cut of 5 rows, then 4, then filler lines. The line
//! card's old picture is deleted where no text was written, as are the
//! dashboard's entrance copies and the cuts that went. It was recorded
//! before the route placed a cut card as its whole picture with a source
//! rectangle in VS Code (ADR-245), so each case runs both ways.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};

const SESSION: &str = "vscode/dashboard-moves-line-card.txt";

fn log_text(name: &str) -> Vec<u8> {
    let path = format!("{}/../../fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    /// A PNG's signature and size, 10 by 20 pixels a cell: enough for a
    /// source rectangle to be cut from it.
    fn png(&mut self, card: CardId, _: u8, _: u16, rows: u16) -> Option<Vec<u8>> {
        let (cols, _) = *self.known.get(&card)?;
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&(u32::from(cols) * 10).to_be_bytes());
        png.extend_from_slice(&(u32::from(rows) * 20).to_be_bytes());
        Some(png)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        tiles_term::compose::logged_ids(id).find_map(|id| {
            let (cols, rows) = *self.known.get(&id)?;
            Some(Card { id, cols, rows })
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// xterm.js's image addon, as far as Tiles' bytes reach it: each cell's
/// tile, the pictures deleted, and where each picture still placed was
/// placed last.
#[derive(Default)]
struct Xterm {
    at: (u16, u16),
    tiles: BTreeMap<(u16, u16), u32>,
    deleted: BTreeSet<u32>,
    placed: BTreeMap<u32, (u16, u16, u16, u16)>,
    /// Pictures deleted while placed.
    deleted_placed: usize,
}

impl Xterm {
    fn feed(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if b == 0x1b {
                i = self.escape(bytes, i);
                continue;
            }
            match b {
                b'\r' => self.at.1 = 0,
                b'\n' => self.at.0 += 1,
                0x08 => self.at.1 = self.at.1.saturating_sub(1),
                0..0x20 | 0x80..0xc0 => {}
                _ => {
                    // A character: one cell, its tile gone.
                    self.tiles.remove(&self.at);
                    self.at.1 += 1;
                }
            }
            i += 1;
        }
    }

    /// The escape at `i`; where the next byte is.
    fn escape(&mut self, bytes: &[u8], i: usize) -> usize {
        let Some(&kind) = bytes.get(i + 1) else {
            return bytes.len();
        };
        let to_st = |from: usize| {
            bytes[from..]
                .windows(2)
                .position(|w| w == b"\x1b\\")
                .map_or(bytes.len(), |p| from + p)
        };
        match kind {
            b'[' => {
                let end = bytes[i + 2..]
                    .iter()
                    .position(|c| (0x40..=0x7e).contains(c))
                    .map_or(bytes.len() - 1, |p| i + 2 + p);
                self.csi(&bytes[i + 2..end], bytes[end]);
                end + 1
            }
            b'_' => {
                let end = to_st(i + 2);
                self.apc(&bytes[i + 2..end]);
                end + 2
            }
            b'P' | b']' => to_st(i + 2) + 2,
            _ => i + 2,
        }
    }

    fn csi(&mut self, params: &[u8], fin: u8) {
        let private = params
            .first()
            .is_some_and(|c| !c.is_ascii_digit() && *c != b';');
        let text = String::from_utf8_lossy(params);
        let ns: Vec<u16> = text
            .trim_start_matches(['?', '>', '='])
            .split(';')
            .map(|n| n.parse().unwrap_or(0))
            .collect();
        let n = |k: usize| ns.get(k).copied().filter(|n| *n > 0).unwrap_or(1);
        match (private, fin) {
            (false, b'H') => self.at = (n(0) - 1, n(1) - 1),
            (false, b'G') => self.at.1 = n(0) - 1,
            (false, b'J') if ns.first().is_some_and(|m| *m >= 2) => self.clear(),
            (true, b'h' | b'l') if ns.iter().any(|m| [47, 1047, 1049].contains(m)) => {
                self.clear();
            }
            _ => {}
        }
    }

    fn clear(&mut self) {
        self.tiles.clear();
        self.placed.clear();
    }

    fn apc(&mut self, body: &[u8]) {
        let Some(body) = body.strip_prefix(b"G") else {
            return;
        };
        let control = body.split(|c| *c == b';').next().unwrap_or_default();
        let control = String::from_utf8_lossy(control);
        let keys: BTreeMap<&str, &str> = control
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .collect();
        let num = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let image = num("i");
        match keys.get("a").copied().unwrap_or("t") {
            "T" | "p" => {
                let cells = |k: &str| u16::try_from(num(k)).unwrap_or(u16::MAX);
                let (cols, rows) = (cells("c"), cells("r"));
                self.deleted.remove(&image);
                for y in self.at.0..self.at.0 + rows {
                    for x in self.at.1..self.at.1 + cols {
                        self.tiles.insert((y, x), image);
                    }
                }
                self.placed
                    .insert(image, (self.at.0, self.at.1, rows, cols));
            }
            "d" if matches!(keys.get("d").copied(), Some("i" | "I")) => {
                if self.placed.remove(&image).is_some() {
                    self.deleted_placed += 1;
                }
                self.deleted.insert(image);
            }
            _ => {}
        }
    }

    /// The cells that show a deleted picture's placeholder.
    fn hatched(&self) -> Vec<(u16, u16)> {
        self.tiles
            .iter()
            .filter(|(_, image)| self.deleted.contains(image))
            .map(|(cell, _)| *cell)
            .collect()
    }

    /// The cells of a picture still placed that show no picture: text was
    /// written over them after it.
    fn holes(&self) -> usize {
        self.placed
            .values()
            .map(|&(row, col, rows, cols)| {
                (row..row + rows)
                    .flat_map(|y| (col..col + cols).map(move |x| (y, x)))
                    .filter(|cell| !self.tiles.contains_key(cell))
                    .count()
            })
            .sum()
    }
}

/// The session through the pipe on the cut-picture route, as the session's
/// loop runs it, every frame fed to `screen`, with the terminal named
/// `version`, placing a cut card as its whole picture with a source
/// rectangle where `crops`.
struct Run {
    screen: Xterm,
    /// The most cells hatched after a frame.
    worst: Vec<(u16, u16)>,
    /// After each frame, the cells of pictures still placed that show none.
    holes: Vec<usize>,
    bytes: usize,
}

fn run(version: &str, crops: bool) -> Run {
    let log = log_text(SESSION);
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&log)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let mut facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .expect("facts");
    facts.version = Some(version.to_string());
    facts.source_rect = crops;
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let made = sink::make(Sink::Precut, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    let mut cards = Cards::default();
    let mut out = Run {
        screen: Xterm::default(),
        worst: Vec::new(),
        holes: Vec::new(),
        bytes: 0,
    };
    let enter = pipe.enter();
    out.screen.feed(&enter);
    let frame = |pipe: &mut Pipe, cards: &mut Cards, out: &mut Run, now: Duration| {
        let bytes = pipe.frame(cards, now);
        pipe.landed(now);
        if bytes.is_empty() {
            return;
        }
        out.bytes += bytes.len();
        out.screen.feed(&bytes);
        let hatched = out.screen.hatched();
        if hatched.len() > out.worst.len() {
            out.worst = hatched;
        }
        out.holes.push(out.screen.holes());
    };
    // A card's record comes after the frame that looked for it, so its
    // picture is known from the start, told with its block's first row, as
    // `tiles replay` tells it.
    let mut later = Vec::new();
    for (_, rec) in &recs {
        if let Rec::Card { id, cols, rows } = *rec
            && cards.known.insert(id, (cols, rows)).is_none()
        {
            later.push(id);
        }
    }
    let mut now = Duration::ZERO;
    let until = |pipe: &mut Pipe, cards: &mut Cards, out: &mut Run, now: &mut Duration, at| {
        while let Some(due) = pipe.due().filter(|d| *d < at) {
            *now = (*now).max(due);
            frame(pipe, cards, out, *now);
            if pipe.due() == Some(due) {
                break;
            }
        }
    };
    for (at, rec) in &recs {
        until(&mut pipe, &mut cards, &mut out, &mut now, *at);
        now = now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(rows, cols, *at);
            }
            Rec::Out(b) => {
                if b.windows(6).any(|w| w == b"[tile:") {
                    cards.fresh.append(&mut later);
                }
                let _ = pipe.feed(b, *at);
                let _ = pipe.mouse();
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    until(&mut pipe, &mut cards, &mut out, &mut now, end);
    out
}

const XTERM_JS: &str = "xterm.js(6.1.0-beta.337)";

/// In VS Code every cell of a deleted picture that no later picture covers
/// is written again in the update that deletes it, before that update's
/// pictures: no cell ever shows the placeholder.
#[test]
fn no_cell_of_a_deleted_picture_shows_its_placeholder_in_vs_code() {
    for crops in [true, false] {
        let vs = run(XTERM_JS, crops);
        assert!(
            vs.screen.deleted_placed >= 3,
            "crops {crops}: the session deletes pictures placed: {}",
            vs.screen.deleted_placed
        );
        let rows: BTreeSet<u16> = vs.worst.iter().map(|c| c.0 + 1).collect();
        assert_eq!(
            vs.worst.len(),
            0,
            "crops {crops}: {} cells hatched, rows {rows:?}",
            vs.worst.len()
        );
    }
}

/// Every other terminal on the route drops a deleted picture whole, so no
/// cell is written again there: in an xterm.js the old pictures would show
/// as VS Code showed them before. In VS Code the cells written again are never a
/// picture's still placed: after each frame as many of those cells show
/// no picture as where none is written again.
#[test]
fn elsewhere_no_cell_is_written_again() {
    for crops in [true, false] {
        let wezterm = run("WezTerm 20240203-110809-5046fc22", crops);
        let vs = run(XTERM_JS, crops);
        assert!(
            wezterm.worst.len() > 600,
            "crops {crops}: the line card's old cells, as VS Code showed them: {}",
            wezterm.worst.len()
        );
        assert_eq!(vs.holes, wezterm.holes, "crops {crops}: each frame");
        assert!(
            vs.bytes > wezterm.bytes,
            "crops {crops}: only VS Code writes them"
        );
    }
}
