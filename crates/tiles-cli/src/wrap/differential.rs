//! Differential replay (ADR-150): a recorded session through two drawing
//! paths that are defined to draw the same, and each path's drawing written
//! down frame by frame so a run on main and a run on a pull request's head
//! can be compared.
//!
//! The paths are the composed screen (`tiles_term::compose::pipe::Pipe`, one
//! per sink) and the older painter ([`super::paint::Painter`], one per
//! route). Each one's bytes go to a terminal held in memory; a frame is that
//! terminal after one write. Pictures are stand-ins of one colour, so a frame
//! says where each picture went and what it showed, never its pixels.
//!
//! Where two paths agree, eleven pairs in all:
//!
//! - the composed screen and the painter, on the same picture protocol: the
//!   terminal's text outside the cards' rows (ADR-100, its gate's fifth
//!   point);
//! - the text route and each picture route of one path: the text outside the
//!   cards' rows, since the route changes how a card is drawn and never
//!   where the conversation stands.
//!
//! They are compared at the session's quiet points, when no record came for
//! [`QUIET`] and the composed screen holds nothing back: between two of
//! them each path draws at its own pace. The keys a log recorded are not
//! played; neither is `tiles replay`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, LOG_HEAD, Rec};
use tiles_term::compose::{contained, log, logged_ids, sink};
use tiles_term::detect::Route;
use tiles_term::image::Rgba;

use super::paint::{CardInfo, Painter, Pictures, TICK};

/// An entrance's engine frames, the blank first and the settled last
/// included, and milliseconds between two: main's.
const ENTRANCE: (u16, u16) = (10, 50);
/// Time with no record after which a session is quiet.
pub const QUIET: Duration = Duration::from_millis(400);
/// Time played after a log's last record.
const AFTER: Duration = Duration::from_secs(2);
/// A cell in pixels where the log does not say.
const CELL: (u16, u16) = (9, 18);

/// A drawing path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The composed screen on this sink.
    Composed(Sink),
    /// The painter on this route, with motion where the route plays it.
    Painter(Route),
}

impl Way {
    /// Every path the harness plays.
    pub const ALL: [Way; 9] = [
        Way::Composed(Sink::Text),
        Way::Composed(Sink::PlaceholderKitty),
        Way::Composed(Sink::PlaceholderSteps),
        Way::Composed(Sink::Precut),
        Way::Composed(Sink::Sixel),
        Way::Painter(Route::Text),
        Way::Painter(Route::KittyPlaceholders),
        Way::Painter(Route::KittyPrecut),
        Way::Painter(Route::Sixel),
    ];

    /// Its name in a file name and a report.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Way::Composed(Sink::Text) => "composed-text",
            Way::Composed(Sink::PlaceholderKitty) => "composed-kitty",
            Way::Composed(Sink::PlaceholderSteps) => "composed-steps",
            Way::Composed(Sink::Precut) => "composed-precut",
            Way::Composed(Sink::Sixel) => "composed-sixel",
            Way::Painter(Route::Text) => "painter-text",
            Way::Painter(Route::KittyPlaceholders) => "painter-kitty",
            Way::Painter(Route::KittyPrecut) => "painter-precut",
            Way::Painter(Route::Sixel) => "painter-sixel",
        }
    }
}

/// The pairs of paths defined to agree outside the cards' rows.
pub const AGREE: [(Way, Way); 11] = [
    // The composed screen and the painter, protocol by protocol (ADR-100).
    (Way::Painter(Route::Text), Way::Composed(Sink::Text)),
    (
        Way::Painter(Route::KittyPlaceholders),
        Way::Composed(Sink::PlaceholderKitty),
    ),
    (
        Way::Painter(Route::KittyPrecut),
        Way::Composed(Sink::Precut),
    ),
    (Way::Painter(Route::Sixel), Way::Composed(Sink::Sixel)),
    // The text route and each picture route, on each path.
    (
        Way::Composed(Sink::Text),
        Way::Composed(Sink::PlaceholderKitty),
    ),
    (
        Way::Composed(Sink::Text),
        Way::Composed(Sink::PlaceholderSteps),
    ),
    (Way::Composed(Sink::Text), Way::Composed(Sink::Precut)),
    (Way::Composed(Sink::Text), Way::Composed(Sink::Sixel)),
    (
        Way::Painter(Route::Text),
        Way::Painter(Route::KittyPlaceholders),
    ),
    (Way::Painter(Route::Text), Way::Painter(Route::KittyPrecut)),
    (Way::Painter(Route::Text), Way::Painter(Route::Sixel)),
];

/// A recorded session.
pub struct Session {
    /// Its name: its path under `fixtures/compose/`, else its file's name.
    pub name: String,
    bytes: Vec<u8>,
}

impl Session {
    /// A log made in memory, as [`log::Writer`] writes one.
    #[must_use]
    pub fn new(name: &str, bytes: Vec<u8>) -> Self {
        Self {
            name: name.to_string(),
            bytes,
        }
    }

    /// The log at `path`, binary or as text.
    ///
    /// # Errors
    ///
    /// When it cannot be read or is no log.
    pub fn read(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes = log::from_text(&raw).unwrap_or(raw);
        if !bytes.starts_with(LOG_HEAD) {
            return Err(format!("{}: not a replay log", path.display()));
        }
        let parts: Vec<String> = path
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let from = parts
            .iter()
            .rposition(|p| p == "compose")
            .map_or(parts.len().saturating_sub(1), |at| at + 1);
        let name = parts[from..].join("/");
        Ok(Self { name, bytes })
    }

    fn records(&self) -> Vec<(Duration, Rec<'_>)> {
        log::read(&self.bytes)
            .map(|(t, r)| (Duration::from_micros(t), r))
            .collect()
    }
}

/// One frame: the terminal after one write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The log's clock.
    pub at: Duration,
    /// Each row's text, one character a cell.
    pub text: Vec<String>,
    /// Each row with its colours and styles, as the terminal holds it.
    pub styled: Vec<String>,
    /// The cursor: row, column, hidden.
    pub cursor: (u16, u16, bool),
    /// The pictures this write sent, in order.
    pub pictures: Vec<String>,
}

/// What one path drew.
#[derive(Debug, Default)]
pub struct Drawn {
    /// Frames drawn.
    pub frames: usize,
    /// The terminal at each quiet point.
    pub quiet: Vec<Quiet>,
    /// Every frame as [`Keep::write`] has it: each distinct row once, by a
    /// number, then each frame by its rows' numbers and its pictures.
    pub written: String,
    /// Every frame, where [`Keep::frames`] asks for them.
    pub kept: Vec<Frame>,
}

/// The terminal at a quiet point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quiet {
    /// The quiet point, on the log's clock.
    pub at: Duration,
    /// The last frame drawn before it, by its number from 0, and its text.
    pub frame: Option<(usize, Vec<String>)>,
    /// The rows the cards and their blocks take, by the path's own
    /// reckoning.
    pub cards: BTreeSet<u16>,
}

/// What a replay keeps besides the quiet points.
#[derive(Debug, Clone, Copy, Default)]
pub struct Keep {
    /// The frames, written as [`Drawn::written`].
    pub write: bool,
    /// Every frame, as [`Drawn::kept`].
    pub frames: bool,
}

/// A path's terminal and what it drew.
struct Recorder {
    term: Terminal,
    keep: Keep,
    drawn: Drawn,
    rows: HashMap<String, usize>,
    last: Option<Vec<String>>,
}

impl Recorder {
    fn new(rows: u16, cols: u16, keep: Keep) -> Self {
        Self {
            term: Terminal::new(rows, cols),
            keep,
            drawn: Drawn::default(),
            rows: HashMap::new(),
            last: None,
        }
    }

    /// The terminal takes `bytes` at `at`.
    fn write(&mut self, bytes: &[u8], at: Duration) {
        let Some(frame) = self.term.write(bytes, at, self.keep.write) else {
            return;
        };
        let n = self.drawn.frames;
        self.drawn.frames += 1;
        if self.keep.write {
            let out = &mut self.drawn.written;
            let mut ids = Vec::with_capacity(frame.styled.len());
            for row in &frame.styled {
                let next = self.rows.len();
                let id = *self.rows.entry(row.clone()).or_insert_with(|| {
                    let _ = writeln!(out, "row {next} {row}");
                    next
                });
                ids.push(id.to_string());
            }
            let (y, x, hidden) = frame.cursor;
            let _ = writeln!(
                out,
                "frame {n} {} cursor {y},{x}{} rows {}",
                frame.at.as_micros(),
                if hidden { " hidden" } else { "" },
                ids.join(",")
            );
            for picture in &frame.pictures {
                let _ = writeln!(out, "picture {}", escape(picture.as_bytes()));
            }
        }
        self.last = Some(frame.text.clone());
        if self.keep.frames {
            self.drawn.kept.push(frame);
        }
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        self.term.resize(rows, cols);
    }

    /// A quiet point at `at`, the cards on `cards`.
    fn quiet(&mut self, at: Duration, cards: BTreeSet<u16>) {
        let frame = self.drawn.frames.checked_sub(1).zip(self.last.clone());
        self.drawn.quiet.push(Quiet { at, frame, cards });
    }
}

/// The terminal held in memory, and the pictures sent to it.
struct Terminal {
    screen: vt100::Parser,
    ids: HashMap<String, usize>,
    /// A sized text a write cut short, for the next.
    carry: Vec<u8>,
}

impl Terminal {
    fn new(rows: u16, cols: u16) -> Self {
        Self {
            screen: vt100::Parser::new(rows, cols, 0),
            ids: HashMap::new(),
            carry: Vec::new(),
        }
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        if contained(|| self.screen.screen_mut().set_size(rows, cols)).is_none() {
            self.screen = vt100::Parser::new(rows, cols, 0);
        }
    }

    /// Takes `bytes`; the frame they leave, unless they are none.
    fn write(&mut self, bytes: &[u8], at: Duration, styled: bool) -> Option<Frame> {
        if bytes.is_empty() {
            return None;
        }
        let mut pictures: Vec<String> = Vec::new();
        // Where the deletes sent back to back up to the last picture start.
        let mut deletes = None;
        let mut rest = bytes;
        while let Some((before, start, kind)) = next_picture(rest) {
            self.process(&rest[..before]);
            let end = string_end(&rest[start..]).map_or(rest.len(), |e| start + e);
            let (row, col) = self.screen.screen().cursor_position();
            let picture = self.picture(&rest[start..end], kind, row, col);
            // Deleting one image never changes another, so deletes sent
            // back to back are put in one order: the painter sends them in
            // the order its maps hold them, which varies from run to run.
            let delete = picture
                .strip_prefix("G ")
                .and_then(|p| p.split(' ').next())
                .is_some_and(|keys| keys.split(',').any(|k| k == "a=d"));
            deletes = match (delete, deletes) {
                (true, Some(from)) if before == 0 => Some(from),
                (true, _) => Some(pictures.len()),
                (false, _) => None,
            };
            pictures.push(picture);
            if let Some(from) = deletes {
                pictures[from..].sort();
            }
            rest = &rest[end..];
        }
        self.process(rest);
        let screen = self.screen.screen();
        let (rows, cols) = screen.size();
        let text = (0..rows)
            .map(|y| {
                (0..cols)
                    .map(|x| {
                        screen
                            .cell(y, x)
                            .and_then(|c| c.contents().chars().next())
                            .unwrap_or(' ')
                    })
                    .collect()
            })
            .collect();
        let styled = if styled {
            screen.rows_formatted(0, cols).map(|r| escape(&r)).collect()
        } else {
            Vec::new()
        };
        let (row, col) = screen.cursor_position();
        Some(Frame {
            at,
            text,
            styled,
            cursor: (row, col, screen.hide_cursor()),
            pictures,
        })
    }

    fn process(&mut self, bytes: &[u8]) {
        let mut all = std::mem::take(&mut self.carry);
        all.extend_from_slice(bytes);
        let (bytes, carry) = sized_as_text(&all);
        self.carry = carry;
        if contained(|| self.screen.process(&bytes)).is_none() {
            let (rows, cols) = self.screen.screen().size();
            self.screen = vt100::Parser::new(rows, cols, 0);
        }
    }

    /// One picture command at the cursor, its image and placement ids named
    /// by the order they came in, so a path that numbers its pictures from
    /// another id draws the same.
    fn picture(&mut self, cmd: &[u8], kind: u8, row: u16, col: u16) -> String {
        let body = &cmd[2..cmd.len().saturating_sub(2)];
        let (keys, payload) = if kind == b'G' {
            let at = body.iter().position(|b| *b == b';').unwrap_or(body.len());
            (&body[1..at], body.get(at + 1..).unwrap_or_default())
        } else {
            let at = body.iter().position(|b| *b == b'q').unwrap_or(body.len());
            (&body[..at], body.get(at + 1..).unwrap_or_default())
        };
        let keys = String::from_utf8_lossy(keys);
        let mut named = Vec::new();
        for key in keys.split(',') {
            match key.split_once('=') {
                Some((k @ ("i" | "p" | "I"), v)) if kind == b'G' => {
                    let next = self.ids.len();
                    let n = *self.ids.entry(format!("{k}{v}")).or_insert(next);
                    named.push(format!("{k}=#{n}"));
                }
                _ => named.push(key.to_string()),
            }
        }
        let sum = payload.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
        });
        format!(
            "{} {} at {row},{col} payload {} {sum:016x}",
            char::from(kind),
            named.join(","),
            payload.len()
        )
    }
}

/// `bytes` with each sized text (`OSC 66`) as its own text, as a terminal
/// that draws them shows it and `vt100`, which drops them, would not: the
/// composed screen writes them so (`compose::table`). A text with nothing
/// to read draws nothing; an ASCII text narrower than it says is followed by
/// blanks. The second part is a sized text cut short at the end.
fn sized_as_text(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    const HEAD: &[u8] = b"\x1b]66;";
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(at) = rest.windows(HEAD.len()).position(|w| w == HEAD) {
        out.extend_from_slice(&rest[..at]);
        let body = &rest[at + HEAD.len()..];
        let Some(end) = body.iter().position(|b| *b == 0x07 || *b == 0x1b) else {
            return (out, rest[at..].to_vec());
        };
        let skip = if body[end] == 0x07 { 1 } else { 2 };
        if body[end] == 0x1b && body.get(end + 1).is_none() {
            return (out, rest[at..].to_vec());
        }
        let inner = String::from_utf8_lossy(&body[..end]);
        if let Some((meta, text)) = inner.split_once(';') {
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            if !text.trim().is_empty() {
                out.extend_from_slice(text.as_bytes());
                let width = meta
                    .split(':')
                    .filter_map(|p| p.strip_prefix("w="))
                    .find_map(|n| n.parse::<usize>().ok())
                    .unwrap_or(0);
                if text.is_ascii() {
                    let blanks = width.min(7).saturating_sub(text.len());
                    out.extend(std::iter::repeat_n(b' ', blanks));
                }
            }
        }
        rest = body.get(end + skip..).unwrap_or_default();
    }
    // A sequence's start at the very end may still become one.
    let keep = (1..HEAD.len())
        .rev()
        .find(|n| rest.ends_with(&HEAD[..*n]))
        .unwrap_or(0);
    out.extend_from_slice(&rest[..rest.len() - keep]);
    (out, rest[rest.len() - keep..].to_vec())
}

/// Where the next picture command in `bytes` starts: the bytes before it,
/// its start, and `G` for kitty or `q` for sixel.
fn next_picture(bytes: &[u8]) -> Option<(usize, usize, u8)> {
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|b| *b == 0x1b) {
        let at = from + at;
        match bytes.get(at + 1..at + 3) {
            Some([b'_', b'G']) => return Some((at, at, b'G')),
            Some([b'P', _]) => {
                let head = &bytes[at + 2..];
                let q = head
                    .iter()
                    .position(|b| !(b.is_ascii_digit() || *b == b';'));
                if q.is_some_and(|q| head[q] == b'q') {
                    return Some((at, at, b'q'));
                }
            }
            _ => {}
        }
        from = at + 1;
    }
    None
}

/// The end of the string `bytes` starts, its terminator included.
fn string_end(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(2)
        .position(|w| w == b"\x1b\\")
        .map(|at| at + 2)
}

/// `bytes` as one printable line.
fn escape(bytes: &[u8]) -> String {
    let mut s = String::new();
    for c in String::from_utf8_lossy(bytes).chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(s, "\\x{:02x}", u32::from(c));
            }
            c => s.push(c),
        }
    }
    s
}

/// The cards of a log, as both paths ask for them.
#[derive(Default)]
struct Cards {
    known: HashMap<CardId, Card>,
    fresh: Vec<CardId>,
    cell: (u16, u16),
}

impl Cards {
    fn find(&self, id: &str) -> Option<Card> {
        logged_ids(id).find_map(|c| self.known.get(&c).copied())
    }
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.known.get(&card)?;
        Some(format!("card {card:06x} step {step} rows {first}+{count}").into_bytes())
    }

    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).map(|c| (c.cols, c.rows))
    }

    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let c = self.known.get(&card)?;
        let count = count.min(c.rows.checked_sub(first)?);
        let w = u32::from(c.cols) * u32::from(self.cell.0);
        let h = u32::from(count) * u32::from(self.cell.1);
        Rgba::new(
            w,
            h,
            [step, 90, 200, 255].repeat(usize::try_from(w * h).ok()?),
        )
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.find(id)
    }

    fn missing(&mut self) -> bool {
        false
    }

    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// [`Cards`] as the painter asks for them, by the id a block names.
struct Painted {
    cards: Cards,
    named: Rc<RefCell<Vec<String>>>,
}

impl Pictures for Painted {
    fn card(&mut self, id: &str) -> Option<CardInfo> {
        let c = self.cards.find(id)?;
        let (w, h) = self.cards.cell;
        Some(CardInfo {
            cols: c.cols,
            rows: c.rows,
            png: Arc::new(format!("card {id}").into_bytes()),
            size_px: (
                u32::from(c.cols) * u32::from(w),
                u32::from(c.rows) * u32::from(h),
            ),
            frames: ENTRANCE.0,
            frame_ms: ENTRANCE.1,
        })
    }

    fn band(&mut self, id: &str, first: u16, count: u16) -> Option<Rgba> {
        let c = self.cards.find(id)?;
        self.cards.rgba(c.id, u8::MAX, first, count)
    }

    fn band_png(&mut self, id: &str, first: u16, count: u16) -> Option<Vec<u8>> {
        self.cards.find(id)?;
        Some(format!("card {id} rows {first}+{count}").into_bytes())
    }

    fn frames(&mut self, id: &str) -> Vec<Vec<u8>> {
        (0..ENTRANCE.0)
            .map(|n| format!("card {id} frame {n}").into_bytes())
            .collect()
    }

    fn frame_band_png(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>> {
        self.cards.find(id)?;
        Some(format!("card {id} frame {n} rows {first}+{count}").into_bytes())
    }

    fn flat_png(&mut self, w: u32, h: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>> {
        Some(format!("flat {w} {h} {rgb:?}").into_bytes())
    }

    fn fresh(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.named.borrow_mut())
    }

    fn redrawn(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// What a log holds before it is played.
struct Setup<'a> {
    recs: Vec<(Duration, Rec<'a>)>,
    facts: Facts,
    size: (u16, u16),
    cards: Cards,
    /// The quiet points: the times after which no record comes for
    /// [`QUIET`].
    quiet: Vec<Duration>,
}

fn setup(session: &Session) -> Result<Setup<'_>, String> {
    let recs = session.records();
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(json) => Facts::from_json(json),
            _ => None,
        })
        .ok_or("the log names no terminal")?;
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .ok_or("the log names no size")?;
    let mut cards = Cards {
        cell: facts.cell_px.unwrap_or(CELL),
        ..Cards::default()
    };
    // A card's record comes after the frame that looked for it, so its
    // picture is known from the start, as `tiles replay` has it.
    for (_, rec) in &recs {
        if let Rec::Card { id, cols, rows } = *rec {
            cards.known.insert(id, Card { id, cols, rows });
        }
    }
    // From the agent's first output: before it neither path drew.
    let from = recs
        .iter()
        .position(|(_, r)| matches!(r, Rec::Out(_)))
        .unwrap_or(recs.len());
    let mut quiet: Vec<Duration> = recs[from..]
        .windows(2)
        .filter(|w| w[1].0.saturating_sub(w[0].0) >= QUIET)
        .map(|w| w[0].0 + QUIET)
        .collect();
    quiet.extend(recs.last().map(|r| r.0 + AFTER));
    Ok(Setup {
        recs,
        facts,
        size,
        cards,
        quiet,
    })
}

/// The ids of the blocks named in `chunk` that the path has not been told
/// of yet, told once each.
fn named(chunk: &[u8], told: &mut BTreeSet<String>) -> Vec<String> {
    let text = String::from_utf8_lossy(chunk);
    text.match_indices("[tile:")
        .filter_map(|(at, _)| text.get(at + 6..at + 12))
        .filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit()))
        .filter(|id| told.insert((*id).to_string()))
        .map(str::to_string)
        .collect()
}

/// Rows of `screen` a block's token stands on, with the row over and under
/// each block, where a fence goes.
fn block_rows(screen: &vt100::Screen) -> BTreeSet<u16> {
    let (rows, cols) = screen.size();
    let mut out = BTreeSet::new();
    for y in 0..rows {
        let line: Vec<char> = (0..cols)
            .map(|x| {
                screen
                    .cell(y, x)
                    .and_then(|c| c.contents().chars().next())
                    .unwrap_or(' ')
            })
            .collect();
        if !block::find(&line).is_empty() {
            out.extend([y.saturating_sub(1), y, y.saturating_add(1)]);
        }
    }
    out
}

/// The log through the composed screen on `which`.
fn composed(session: &Session, which: Sink, keep: Keep) -> Result<Drawn, String> {
    let Setup {
        recs,
        facts,
        size,
        mut cards,
        quiet,
    } = setup(session)?;
    let made = sink::make(which, u8::try_from(ENTRANCE.0).unwrap_or(u8::MAX), &facts);
    let (entrance, steps) = sink::entrance(made.as_ref(), Some(ENTRANCE));
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(entrance, steps);
    let (rows, cols) = pipe.size();
    let mut out = Recorder::new(rows, cols, keep);
    let mut agent = vt100::Parser::new(rows, cols, 0);
    let mut told = BTreeSet::new();
    let mut clock = Duration::ZERO;
    let mut quiet = quiet.into_iter().peekable();
    out.write(&pipe.enter(), Duration::ZERO);
    let mut first = true;
    let end = recs.last().map_or(Duration::ZERO, |r| r.0) + AFTER;
    let records = recs.iter().map(|(t, r)| (*t, Some(r)));
    for (at, rec) in records.chain([(end, None)]) {
        // Every frame due before this record, and the quiet points passed,
        // in order. A frame due again at once makes no progress: the rest
        // wait for the record, as in `tiles replay`, but the points do not.
        let mut stuck = false;
        loop {
            let due = pipe.due().filter(|d| *d < at && !stuck);
            let mark = quiet.peek().copied().filter(|q| *q <= at);
            match (due, mark) {
                (Some(d), m) if m.is_none_or(|m| d < m) => {
                    clock = clock.max(d);
                    let bytes = pipe.frame(&mut cards, clock);
                    out.write(&bytes, clock);
                    pipe.landed(clock);
                    stuck = pipe.due().is_some_and(|n| n <= clock);
                }
                (_, Some(m)) => {
                    quiet.next();
                    if pipe.holding() || pipe.shown().is_some_and(|f| f.held) {
                        continue;
                    }
                    let mut rows = block_rows(agent.screen());
                    if let Some(shown) = pipe.shown() {
                        for b in &shown.bands {
                            rows.extend(b.row..b.row.saturating_add(b.rows));
                        }
                    }
                    out.quiet(m, rows);
                }
                _ => break,
            }
        }
        clock = clock.max(at);
        let Some(rec) = rec else { break };
        match *rec {
            Rec::Out(chunk) => {
                let fresh: Vec<CardId> = named(chunk, &mut told)
                    .iter()
                    .filter_map(|id| cards.find(id).map(|c| c.id))
                    .collect();
                cards.fresh.extend(fresh);
                let effects = pipe.feed(chunk, at);
                out.write(&effects.to_terminal, at);
                out.write(&pipe.mouse(), at);
                if contained(|| agent.process(chunk)).is_none() {
                    agent = vt100::Parser::new(rows, cols, 0);
                }
            }
            Rec::Resize { .. } if std::mem::take(&mut first) => {}
            Rec::Resize { rows, cols } => {
                pipe.resize(rows, cols, at);
                let (rows, cols) = pipe.size();
                out.resize(rows, cols);
                if contained(|| agent.screen_mut().set_size(rows, cols)).is_none() {
                    agent = vt100::Parser::new(rows, cols, 0);
                }
            }
            _ => {}
        }
    }
    out.write(&pipe.leave(), clock);
    Ok(out.drawn)
}

/// The log through the painter on `route`.
fn painted(session: &Session, route: Route, keep: Keep) -> Result<Drawn, String> {
    let Setup {
        recs,
        facts,
        size,
        cards,
        quiet,
    } = setup(session)?;
    let names = Rc::new(RefCell::new(Vec::new()));
    let pictures = Painted {
        cards,
        named: Rc::clone(&names),
    };
    let mut painter = Painter::new(size.0, size.1, route, pictures).with_session(0);
    if matches!(route, Route::KittyPlaceholders | Route::KittyPrecut) {
        painter = painter.with_motion(facts.colours[1]);
    }
    let mut out = Recorder::new(size.0, size.1, keep);
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let mut told = BTreeSet::new();
    let mut tick = TICK;
    let mut quiet = quiet.into_iter().peekable();
    let mut first = true;
    let end = recs.last().map_or(Duration::ZERO, |r| r.0) + AFTER;
    let records = recs.iter().map(|(t, r)| (*t, Some(r)));
    for (at, rec) in records.chain([(end, None)]) {
        loop {
            let mark = quiet.peek().copied().filter(|q| *q <= at);
            if tick < at && mark.is_none_or(|m| tick < m) {
                let bytes = painter.tick(tick);
                out.write(&bytes, tick);
                tick += TICK;
            } else if let Some(m) = mark {
                quiet.next();
                out.quiet(m, block_rows(agent.screen()));
            } else {
                break;
            }
        }
        let Some(rec) = rec else { break };
        painter.set_now(at);
        let bytes = match *rec {
            Rec::Out(chunk) => {
                names.borrow_mut().extend(named(chunk, &mut told));
                if contained(|| agent.process(chunk)).is_none() {
                    let (rows, cols) = agent.screen().size();
                    agent = vt100::Parser::new(rows, cols, 0);
                }
                painter.feed(chunk)
            }
            Rec::Resize { .. } if std::mem::take(&mut first) => continue,
            Rec::Resize { rows, cols } => {
                out.resize(rows, cols);
                if contained(|| agent.screen_mut().set_size(rows, cols)).is_none() {
                    agent = vt100::Parser::new(rows, cols, 0);
                }
                painter.resize(rows, cols)
            }
            _ => continue,
        };
        out.write(&bytes, at);
    }
    Ok(out.drawn)
}

/// The log through `way`.
///
/// # Errors
///
/// When the log names no terminal or no size.
pub fn draw(session: &Session, way: Way, keep: Keep) -> Result<Drawn, String> {
    match way {
        Way::Composed(which) => composed(session, which, keep),
        Way::Painter(route) => painted(session, route, keep),
    }
}

/// Where two paths first draw different text outside the cards' rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub session: String,
    pub a: Way,
    pub b: Way,
    /// The quiet point, on the log's clock.
    pub at: Duration,
    /// Each path's frame there, by its number from 0.
    pub frames: (usize, usize),
    /// The rows that differ: row, `a`'s text, `b`'s.
    pub rows: Vec<(u16, String, String)>,
}

impl std::fmt::Display for Difference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            f,
            "{}: {} (frame {}) and {} (frame {}) differ at {:.3} s",
            self.session,
            self.a.name(),
            self.frames.0,
            self.b.name(),
            self.frames.1,
            self.at.as_secs_f64()
        )?;
        for (row, a, b) in &self.rows {
            writeln!(f, "  row {row:3} {:>15}: {}", self.a.name(), a.trim_end())?;
            writeln!(f, "  row {row:3} {:>15}: {}", self.b.name(), b.trim_end())?;
        }
        Ok(())
    }
}

/// How two paths compared over one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    /// Quiet points compared, up to the first difference or to the end.
    pub points: usize,
    /// The first difference.
    pub difference: Option<Difference>,
}

/// The first quiet point at which `a` and `b` show different text outside
/// the rows either one's cards and blocks take, and the points compared.
/// A point where either path has drawn nothing yet, or where the two
/// screens differ in size, is not compared.
#[must_use]
pub fn compare(session: &str, a: (Way, &Drawn), b: (Way, &Drawn)) -> Compared {
    let theirs: BTreeMap<Duration, &Quiet> = b.1.quiet.iter().map(|q| (q.at, q)).collect();
    let mut points = 0;
    for ours in &a.1.quiet {
        let Some(other) = theirs.get(&ours.at) else {
            continue;
        };
        let (Some((fa, x)), Some((fb, y))) = (&ours.frame, &other.frame) else {
            continue;
        };
        if x.len() != y.len() {
            continue;
        }
        points += 1;
        let rows: Vec<(u16, String, String)> = x
            .iter()
            .zip(y)
            .enumerate()
            .filter_map(|(r, (p, q))| Some((u16::try_from(r).ok()?, p, q)))
            .filter(|(r, p, q)| p != q && !ours.cards.contains(r) && !other.cards.contains(r))
            .map(|(r, p, q)| (r, p.clone(), q.clone()))
            .collect();
        if !rows.is_empty() {
            return Compared {
                points,
                difference: Some(Difference {
                    session: session.to_string(),
                    a: a.0,
                    b: b.0,
                    at: ours.at,
                    frames: (*fa, *fb),
                    rows,
                }),
            };
        }
    }
    Compared {
        points,
        difference: None,
    }
}

/// One session through every path of [`Way::ALL`], keeping `keep`; each
/// path's drawing, and each pair of [`AGREE`] compared.
///
/// # Errors
///
/// When the log cannot be played.
pub fn replay(session: &Session, keep: Keep) -> Result<(Vec<Drawn>, Vec<Compared>), String> {
    let drawn = Way::ALL
        .iter()
        .map(|way| draw(session, *way, keep))
        .collect::<Result<Vec<Drawn>, String>>()?;
    let of = |way: Way| {
        let at = Way::ALL.iter().position(|w| *w == way).unwrap_or(0);
        (way, &drawn[at])
    };
    let compared = AGREE
        .iter()
        .map(|(a, b)| compare(&session.name, of(*a), of(*b)))
        .collect();
    Ok((drawn, compared))
}

/// The logs `TILES_DIFF_LOGS` names, colon-separated, else those under
/// `fixtures/compose/`.
#[must_use]
pub fn logs() -> Vec<PathBuf> {
    if let Ok(named) = std::env::var("TILES_DIFF_LOGS") {
        return named
            .split(':')
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .collect();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/compose");
    let mut out = Vec::new();
    let mut dirs = vec![root];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "txt") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
#[path = "differential_tests.rs"]
mod tests;
