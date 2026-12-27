//! `screen-frames`: what the composed screen writes, makes and holds over a
//! long session, through the whole pipe (`compose::pipe::Pipe`: the router,
//! the memory terminal, the scene, the encoder and a picture sink).
//!
//! A made-up agent writes on its main screen, as Claude Code and Codex do:
//! lines of talk that scroll off into the kept lines, a card's block typed a
//! few rows at a time, and a line rewritten in place, as a spinner is. tear
//! decides what happens next: the agent says a line, pours hundreds, grows
//! its block or turns its spinner; the window takes another size, at once or
//! as a drag, a size every [`DRAG`]; the person scrolls Tiles' view over the
//! kept lines; the clock moves. After each step every frame the pipe says is
//! due is made, at its time, as the session's loop makes them.
//!
//! Every frame is held to bounds in units that are the same on every
//! machine: the bytes it writes, and the picture rows it asks the deck for,
//! which is a frame's work beyond text (a row cut, encoded and sent). No
//! bound has a term for the lines kept above the screen or for how long the
//! session has run, so a frame that costs more late in a session, or over a
//! long scrollback, fails:
//! - a frame writes no more text than the screen's cells allow
//!   (`frame-bytes`), no more of pictures than placing them takes and
//!   those it asked for allow, with one card's entrance carried over from
//!   earlier frames at most (`picture-bytes`), and asks for no more
//!   picture rows than the screen's rows and one new card's entrance allow
//!   (`frame-pictures`);
//! - a screen left alone until every hold, stall and entrance is over
//!   writes nothing more and asks for no frame (`a-still-screen-writes-
//!   nothing`, `a-still-screen-asks-no-frame`);
//! - one row rewritten on such a screen, with no block being typed and the
//!   agent having written since the window last took a size, writes about
//!   a row, and no picture: besides the row, only the commands that free
//!   pictures the terminal still holds, each once
//!   (`a-rewritten-row-writes-a-row`);
//!   On the cut protocol alone, a known fault is masked
//!   ([`CUT_AT_THE_NEXT_ROW`]);
//! - a scroll of such a screen asks for no picture row that was in view
//!   before it, where the terminal keeps each card's whole picture
//!   (`a-scroll-asks-for-no-row-in-view`);
//! - no more lines are kept above the screen than the kept lines' limit
//!   (`kept-lines`);
//! - the pipe never hands the session over (`never-hands-over`);
//! - the process holds no more memory than the kept lines' limit and the
//!   largest screen need, however long the session (`memory-held`).
//!
//! Time is not measured by a clock: under tear the host's clock is not the
//! machine's, and on a shared runner it would fail by chance. Bytes written
//! and picture rows made stand for a frame's time; work that neither writes
//! nor makes a picture nor keeps memory is outside these bounds, and the
//! bench job times it on the recorded sessions. Memory is the process's
//! resident and swapped pages ([`held_kib`]), held on Linux only.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World, g};
use tiles_term::compose::card_id;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::memory::KEPT;
use tiles_term::compose::pipe::{self, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::detect::Terminal;
use tiles_term::image::Rgba;

use crate::bounds::{OnThread, held_kib};

/// The host's name in the test.
const HOST: &str = "screen";
/// One cell in pixels, as the terminal answered.
const CELL: (u16, u16) = (8, 16);
/// Engine frames of an entrance, 50 ms apart: main's.
const ENTRANCE: (u8, u16) = (10, 50);
/// The smallest and the largest window: rows, columns.
const SMALLEST: (u16, u16) = (10, 40);
const LARGEST: (u16, u16) = (50, 140);
/// The time from one size of a dragged window to the next: 60 a second.
const DRAG: Duration = Duration::from_millis(16);
/// Bytes of one read of the agent's output.
const READ: usize = 4096;
/// How long after the last change a screen is still: past the stall
/// (`scene::MOST`), the agent's redraw window, an entrance and the look for
/// a card not yet in the cache.
const STILL_AFTER: Duration = Duration::from_secs(12);
/// Most frames one step may bring.
const MOST_FRAMES: usize = 4000;
/// The stand-in bytes of one row of a card's picture as PNG.
const PNG_ROW: usize = 256;

/// A known fault, masked: on the cut protocol, a block typed in pieces whose
/// card showed early (its stall) and whose last rows came in one read that
/// scrolled the screen leaves the early cut placed where the block's first
/// rows were before that scroll, over its last rows; the card is cut for its
/// place only when the agent next writes a row, however long the screen was
/// still. Only at the agent's first write after that sequence, which the
/// session follows, and only where the rewritten row's frames ask for card
/// rows that were all in view before it, and write no more than the row and
/// those rows' pictures. The trial ends there; `--masks run` shows it.
/// Token: `tpbt1_VFBCVAEBOsjexMOfmiQJAAABAAMAZQAAKQACBAABAAADAAABCAABABQAAQAAAQAAAggAAwADAAADAAAEAAMAAAMDAAEDAQEAAAMIAAABAAAAAAAHCAABAgMAAgAAAQMAAQAAAggAAwADAAADAAAEAAMAAAMDAAEDAQEAAAIIAAMAAwAAAwADBAADAAADAwABAwEBAAAHCAABAgMAAgAAAQMAAQAAAwgAAAEAAAAAmurl5w`
const CUT_AT_THE_NEXT_ROW: &str = "a-cut-card-is-cut-for-its-place-at-the-next-row";

/// The bounds. Each is a count the model reads, never a time.
mod budget {
    /// Bytes of text a frame may write before its cells: the update's own
    /// marks, the cursor and a line of words.
    pub const FRAME: usize = 4096;
    /// Bytes of text a frame may write for each cell of the screen: a full
    /// redraw of what this agent says, which has few colours. The fullest
    /// frame here used a third of it.
    pub const CELL: usize = 8;
    /// Bytes of picture commands a frame may write for each row of the
    /// screen with no picture asked for: each row's picture placed or
    /// taken away, no pixels.
    pub const PLACED: usize = 256;
    /// Bytes of picture commands the session may write for each byte of
    /// picture it asked the deck for: the picture in base64 and its
    /// command.
    pub const PICTURE: usize = 2;
    /// The most a frame may write for pictures asked for before it: one
    /// new card's whole entrance, which goes ahead of the card in pieces.
    pub const OWED: usize = PICTURE * super::PNG_ROW * NEW_CARD;
    /// Picture rows a frame may ask for, for each row of the screen: every
    /// row in view once for each step an entrance draws at once.
    pub const ROWS: usize = 4;
    /// And those it may ask for besides, for a card new to the terminal:
    /// every frame of the tallest card's entrance, sent ahead of it.
    pub const NEW_CARD: usize = 10 * 20;
    /// Bytes a row rewritten on a still screen may write: the update's
    /// marks, the cursor, and its cells. The bytes that free pictures the
    /// terminal still holds are counted apart: a sink may free a card's
    /// entrance in the first frame after the card settled.
    pub const ROW: usize = 128;
    pub const ROW_CELL: usize = 2;
    /// KiB the process may hold more than it did when the session began:
    /// the kept lines at their limit, the largest screen, and the pictures
    /// of the cards in view.
    pub const HELD_KIB: u64 = 32 * 1024;
}

/// What the deck was asked for since it was last read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Asked {
    /// Rows of pictures.
    rows: usize,
    /// Their bytes: PNG as given, pixels four bytes each.
    bytes: usize,
}

/// The session's cards: flat stand-ins of each card's size, so what is
/// counted is the pipe's own work and not the drawing of a chart.
struct Deck {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
    asked: Asked,
    /// Each card row asked for since the step began.
    rows: BTreeSet<(CardId, u16)>,
}

impl Deck {
    /// The rows `first..first + count` of `card` that it has.
    fn rows(&self, card: CardId, first: u16, count: u16) -> Option<(u16, u16)> {
        let (cols, rows) = *self.known.get(&card)?;
        Some((cols, count.min(rows.checked_sub(first)?)))
    }

    /// Counts `count` rows of `card` from `first` asked for, `bytes` in all.
    fn ask(&mut self, card: CardId, first: u16, count: u16, bytes: usize) {
        self.asked.rows += usize::from(count);
        self.asked.bytes += bytes;
        self.rows
            .extend((first..first + count).map(|row| (card, row)));
    }
}

impl Art for Deck {
    fn png(&mut self, card: CardId, _: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let (_, count) = self.rows(card, first, count)?;
        let png = vec![1; PNG_ROW * usize::from(count)];
        self.ask(card, first, count, png.len());
        Some(png)
    }

    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }

    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let (cols, count) = self.rows(card, first, count)?;
        let w = u32::from(cols) * u32::from(CELL.0);
        let h = u32::from(count) * u32::from(CELL.1);
        let colour = [40 + step.min(35) * 6, 90, 200, 255];
        let pixels = colour.repeat(usize::try_from(w * h).ok()?);
        self.ask(card, first, count, pixels.len());
        Rgba::new(w, h, pixels)
    }
}

impl pipe::Deck for Deck {
    fn card(&mut self, id: &str) -> Option<Card> {
        let id = card_id(id)?;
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

/// The picture protocols a trial may start with.
const SINKS: [Sink; 4] = [
    Sink::PlaceholderKitty,
    Sink::PlaceholderSteps,
    Sink::Precut,
    Sink::Sixel,
];

/// The terminal the pipe composes for: one that answered everything.
fn facts() -> Facts {
    Facts {
        da1: Some("62;4;22".into()),
        da2: Some("1;4000;32".into()),
        version: Some("kitty(0.32.2)".into()),
        keyboard: true,
        colours: [Some((1, 2, 3)), Some((4, 5, 6)), Some((7, 8, 9))],
        cell_px: Some(CELL),
        sync: true,
        graphemes: true,
        sixel: true,
        answered: true,
        ..Facts::default()
    }
}

/// One step.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FrameAction {
    /// The session begins: the picture protocol (`SINKS[sink]`) and the
    /// window's size.
    Start { sink: usize, rows: u16, cols: u16 },
    /// The agent says `lines` lines of talk.
    Say { lines: u16 },
    /// The agent pours `hundreds` hundred lines, read [`READ`] bytes at a
    /// time a millisecond apart.
    Pour { hundreds: u16 },
    /// The agent types `rows` more rows of its block, beginning a block of
    /// `of` rows for a card `cols` wide when it has none open.
    Grow { rows: u16, of: u16, cols: u16 },
    /// The agent rewrites its last line in place: the line under its block
    /// when it has one open.
    Spin,
    /// The window takes this size at once.
    Resize { rows: u16, cols: u16 },
    /// The window is dragged to this size, a row and two columns every
    /// [`DRAG`].
    Drag { rows: u16, cols: u16 },
    /// The person scrolls Tiles' view `by` lines up the kept lines, down
    /// when negative.
    Scroll { by: i32 },
    /// The clock moves `ms` on.
    Tick { ms: u64 },
}

/// The block the agent is typing.
struct Block {
    id: String,
    of: u16,
    typed: u16,
}

/// What a trial shows the test between steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// The session has begun.
    pub started: bool,
    /// The agent has a block open.
    pub typing: bool,
    /// The screen is still: left alone for [`STILL_AFTER`].
    pub still: bool,
    /// Lines the agent has said.
    pub said: u64,
    /// Cards it has drawn a block for.
    pub cards: u32,
    /// The window's rows and columns.
    pub size: (u16, u16),
    /// Frames made, and those that wrote.
    pub frames: u64,
    pub wrote: u64,
    /// The most bytes one frame wrote, and the most picture rows one asked
    /// for.
    pub most_bytes: usize,
    pub most_rows: usize,
    /// The clock, in ms.
    pub now_ms: u64,
}

/// One trial: the agent, the pipe and the clock.
#[allow(clippy::struct_excessive_bools)] // Each flag is a fact a check reads.
struct Session {
    pipe: Pipe,
    /// The terminal keeps each card's whole picture, and the cells name its
    /// rows: the placeholder protocols. The cut one cuts a card's rows again
    /// when the screen's edge takes more or fewer of them, and sixel draws
    /// into the cells.
    whole: bool,
    /// The cut protocol.
    cut: bool,
    deck: Deck,
    now: Duration,
    /// When the screen last changed by anything but a rewritten row.
    changed: Duration,
    block: Option<Block>,
    spun: u64,
    /// The window took a size the agent has written nothing since: what it
    /// writes next is its drawing for that size.
    unanswered: bool,
    /// A block whose card showed early ended in a read that scrolled the
    /// screen, and the agent has written nothing since: the known fault's
    /// sequence ([`CUT_AT_THE_NEXT_ROW`]).
    cut_left: bool,
    /// What the process held when the session began.
    held: Option<u64>,
    /// Bytes of pictures the deck was asked for and the terminal has not
    /// been sent yet: a picture asked for in one frame may go in a later.
    owed: usize,
    /// The images the terminal was sent and has not been told to free.
    pictures: BTreeSet<u32>,
    view: View,
}

/// What a frame wrote: its text, and its picture commands (kitty's `APC G`
/// and sixel's `DCS`), each to its end; and those of its picture commands
/// that free a picture the terminal held.
#[derive(Clone, Copy, Debug, Default)]
struct Wrote {
    text: usize,
    pictures: usize,
    frees: usize,
}

/// What a picture command does to the images the terminal holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// It sends this image (kitty's `a=t` and `a=T`).
    Sent(u32),
    /// It frees this image (kitty's `a=d,d=I`).
    Freed(u32),
    /// Neither: a placement, a frame of an animation, a later piece of a
    /// picture, or sixel.
    Same,
}

impl Held {
    /// What `command` does: one whole sequence.
    fn of(command: &[u8]) -> Self {
        let Some(keys) = command.strip_prefix(b"\x1b_G") else {
            return Self::Same;
        };
        let keys = keys.split(|b| matches!(b, b';' | 0x1b)).next();
        let key = |name: u8| {
            keys?.split(|b| *b == b',').find_map(|k| match k {
                [n, b'=', value @ ..] if *n == name => Some(value),
                _ => None,
            })
        };
        let id = key(b'i').and_then(|v| std::str::from_utf8(v).ok()?.parse().ok());
        match (key(b'a'), key(b'd'), id) {
            (Some(b"d"), Some(b"I"), Some(id)) => Self::Freed(id),
            (Some(b"t" | b"T"), _, Some(id)) => Self::Sent(id),
            _ => Self::Same,
        }
    }
}

impl Wrote {
    fn all(self) -> usize {
        self.text + self.pictures
    }

    /// Adds `bytes`, which hold whole sequences, and keeps `held`, the
    /// images the terminal holds, as they leave it.
    fn add(&mut self, bytes: &[u8], held: &mut BTreeSet<u32>) {
        let mut rest = bytes;
        while let Some(at) = rest.windows(2).position(|w| w == b"\x1b_" || w == b"\x1bP") {
            let body = &rest[at..];
            let end = body.windows(2).position(|w| w == b"\x1b\\");
            let len = end.map_or(body.len(), |e| e + 2);
            self.text += at;
            self.pictures += len;
            match Held::of(&body[..len]) {
                Held::Sent(image) => {
                    held.insert(image);
                }
                Held::Freed(image) if held.remove(&image) => self.frees += len,
                Held::Freed(_) | Held::Same => {}
            }
            rest = &body[len..];
        }
        self.text += rest.len();
    }
}

/// What one step's frames wrote and asked for.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    frames: usize,
    bytes: usize,
    /// Those of its bytes that freed pictures the terminal held.
    frees: usize,
    rows: usize,
    /// Bytes of the pictures it asked for.
    asked: usize,
}

impl Step {
    fn add(&mut self, more: Self) {
        self.frames += more.frames;
        self.bytes += more.bytes;
        self.frees += more.frees;
        self.rows += more.rows;
        self.asked += more.asked;
    }
}

impl Session {
    fn new(sink: usize, rows: u16, cols: u16) -> Self {
        let facts = facts();
        let which = SINKS[sink % SINKS.len()];
        let made = sink::make_paced(
            which,
            ENTRANCE.0,
            sink::split(which, &facts),
            0,
            &facts,
            Terminal::Unknown,
        );
        let frames = Some((u16::from(ENTRANCE.0), ENTRANCE.1));
        let (entrance, steps) = sink::entrance(made.as_ref(), frames);
        let size = clamp(rows, cols);
        let mut pipe = Pipe::new(size, facts, made, None);
        pipe.scene.entrance(entrance, steps);
        Self {
            pipe,
            whole: matches!(which, Sink::PlaceholderKitty | Sink::PlaceholderSteps),
            cut: which == Sink::Precut,
            deck: Deck {
                known: BTreeMap::new(),
                fresh: Vec::new(),
                asked: Asked::default(),
                rows: BTreeSet::new(),
            },
            now: Duration::ZERO,
            changed: Duration::ZERO,
            block: None,
            spun: 0,
            unanswered: false,
            cut_left: false,
            held: held_kib(),
            owed: 0,
            pictures: BTreeSet::new(),
            view: View {
                started: true,
                size,
                ..View::default()
            },
        }
    }

    fn cells(&self) -> usize {
        let (rows, cols) = self.pipe.size();
        usize::from(rows) * usize::from(cols)
    }

    /// The facts of every frame, whatever brought it.
    fn frame_facts(&mut self, wrote: Wrote, asked: Asked) -> Result<(), Failure> {
        let (rows, cols) = self.pipe.size();
        let most = budget::FRAME + budget::CELL * self.cells();
        if wrote.text > most {
            return Err(Failure::assert(
                "frame-bytes",
                format!(
                    "a frame wrote {} bytes of text on {rows}x{cols}: over {most}",
                    wrote.text
                ),
            ));
        }
        // What it wrote of pictures beyond placing them is paid from the
        // pictures asked for, in this frame or before it.
        self.owed = (self.owed + budget::PICTURE * asked.bytes).min(budget::OWED);
        let free = budget::FRAME + budget::PLACED * usize::from(rows);
        let sent = wrote.pictures.saturating_sub(free);
        if sent > self.owed {
            return Err(Failure::assert(
                "picture-bytes",
                format!(
                    "a frame wrote {} bytes of pictures on {rows}x{cols}, {} more than those \
                     asked for allow",
                    wrote.pictures,
                    sent - self.owed
                ),
            ));
        }
        self.owed -= sent;
        let most = budget::ROWS * usize::from(rows) + budget::NEW_CARD;
        if asked.rows > most {
            return Err(Failure::assert(
                "frame-pictures",
                format!(
                    "a frame asked for {} picture rows on {rows} rows: over {most}",
                    asked.rows
                ),
            ));
        }
        Ok(())
    }

    /// Makes every frame due by `until`, as the session's loop does, and
    /// moves the clock there.
    fn run(&mut self, until: Duration) -> Result<Step, Failure> {
        let mut step = Step::default();
        while let Some(due) = self.pipe.due().filter(|d| *d <= until) {
            if step.frames >= MOST_FRAMES {
                return Err(Failure::assert(
                    "frames-end",
                    format!("over {MOST_FRAMES} frames in one step, the last due at {due:?}"),
                ));
            }
            self.now = self.now.max(due);
            self.deck.asked = Asked::default();
            let mut wrote = Wrote::default();
            let frame = self.pipe.frame(&mut self.deck, self.now);
            wrote.add(&frame, &mut self.pictures);
            self.pipe.landed(self.now);
            // Pictures on their way go between frames, once none is due.
            while let Some(piece) = self.pipe.upload() {
                wrote.add(&piece, &mut self.pictures);
            }
            let asked = self.deck.asked;
            self.frame_facts(wrote, asked)?;
            step.add(Step {
                frames: 1,
                bytes: wrote.all(),
                frees: wrote.frees,
                rows: asked.rows,
                asked: asked.bytes,
            });
            let wrote = wrote.all();
            self.view.frames += 1;
            self.view.wrote += u64::from(wrote > 0);
            self.view.most_bytes = self.view.most_bytes.max(wrote);
            self.view.most_rows = self.view.most_rows.max(asked.rows);
        }
        self.now = self.now.max(until);
        Ok(step)
    }

    /// One read of the agent's output, and the frames due in the `ms` after
    /// it.
    fn write(&mut self, bytes: &[u8], ms: u64) -> Result<Step, Failure> {
        let _ = self.pipe.feed(bytes, self.now);
        self.run(self.now + Duration::from_millis(ms))
    }

    fn say(&mut self, lines: u16) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..lines {
            self.view.said += 1;
            let line = format!("\r\x1b[2Kline {:06} of the talk\r\n", self.view.said);
            out.extend_from_slice(line.as_bytes());
        }
        out
    }

    fn grow(&mut self, rows: u16, of: u16, cols: u16) -> Vec<u8> {
        let block = self.block.get_or_insert_with(|| {
            self.view.cards += 1;
            let id = format!("{:06x}", 0x00a1_0000 + self.view.cards);
            if let Some(card) = card_id(&id) {
                self.deck.known.insert(card, (cols.clamp(30, 60), of));
                self.deck.fresh.push(card);
            }
            Block { id, of, typed: 0 }
        });
        let mut out = b"\r\x1b[2K".to_vec();
        for _ in 0..rows.min(block.of - block.typed) {
            block.typed += 1;
            let row = format!(
                "  [tile:{} {:02}/{:02}]\r\n",
                block.id, block.typed, block.of
            );
            out.extend_from_slice(row.as_bytes());
        }
        if block.typed == block.of {
            self.block = None;
        }
        out
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        let (rows, cols) = clamp(rows, cols);
        let _ = self.pipe.resize(rows, cols, self.now);
        self.unanswered = true;
        self.view.size = self.pipe.size();
    }

    /// The card rows the last frame shows.
    fn in_view(&self) -> BTreeSet<(CardId, u16)> {
        let bands = self.pipe.shown().into_iter().flat_map(|f| &f.bands);
        bands
            .flat_map(|b| (b.first..b.first + b.rows).map(|row| (b.card, row)))
            .collect()
    }

    fn act(&mut self, action: FrameAction) -> Result<(), Failure> {
        let still = self.now >= self.changed + STILL_AFTER;
        let shown = self.in_view();
        self.deck.rows.clear();
        let writes = matches!(
            action,
            FrameAction::Say { .. }
                | FrameAction::Pour { .. }
                | FrameAction::Grow { .. }
                | FrameAction::Spin
        );
        let answers = writes && std::mem::take(&mut self.unanswered);
        let cut_left = writes && std::mem::take(&mut self.cut_left);
        let open = self.block.as_ref().and_then(|b| card_id(&b.id));
        let left_before = self.pipe.lines_left();
        let step = match action {
            FrameAction::Start { .. } => Step::default(),
            FrameAction::Say { lines } => {
                let bytes = self.say(lines);
                self.write(&bytes, 30)?
            }
            FrameAction::Pour { hundreds } => {
                let bytes = self.say(hundreds * 100);
                let mut all = Step::default();
                for read in bytes.chunks(READ) {
                    all.add(self.write(read, 1)?);
                }
                all
            }
            FrameAction::Grow { rows, of, cols } => {
                let bytes = self.grow(rows, of, cols);
                let step = self.write(&bytes, 30)?;
                let ended = open.filter(|_| self.block.is_none());
                let showed = ended.is_some_and(|card| shown.iter().any(|(c, _)| *c == card));
                self.cut_left = showed && self.pipe.lines_left() > left_before;
                step
            }
            FrameAction::Spin => {
                self.spun += 1;
                let bytes = format!("\r\x1b[2Kworking {}", self.spun);
                self.write(bytes.as_bytes(), 120)?
            }
            FrameAction::Resize { rows, cols } => {
                self.resize(rows, cols);
                self.run(self.now + DRAG)?
            }
            FrameAction::Drag { rows, cols } => {
                let to = clamp(rows, cols);
                let mut all = Step::default();
                while self.pipe.size() != to {
                    let (r, c) = self.pipe.size();
                    self.resize(toward(r, to.0, 1), toward(c, to.1, 2));
                    all.add(self.run(self.now + DRAG)?);
                }
                all
            }
            FrameAction::Scroll { by } => {
                self.pipe.scroll(by);
                self.run(self.now + DRAG)?
            }
            FrameAction::Tick { ms } => self.run(self.now + Duration::from_millis(ms))?,
        };
        match action {
            // A row written under a block still being typed is the block's
            // change, as a row of it is: the card shown ahead of it may be
            // drawn again or given up. And the agent's first words after the
            // window took a new size are its drawing for that size: what the
            // screen kept from the old size ends there, which is the
            // resize's work.
            FrameAction::Spin if self.block.is_some() || answers => self.changed = self.now,
            FrameAction::Tick { .. } if still => self.still(step)?,
            FrameAction::Spin if still => self.rewritten(step, &shown, cut_left)?,
            FrameAction::Tick { .. } | FrameAction::Spin => {}
            FrameAction::Scroll { .. } => {
                if still && self.whole {
                    self.scrolled(&shown)?;
                }
                self.changed = self.now;
            }
            _ => self.changed = self.now,
        }
        let kept = self.pipe.kept_lines();
        if kept > KEPT {
            return Err(Failure::assert(
                "kept-lines",
                format!("{kept} lines are kept above the screen: over {KEPT}"),
            ));
        }
        if self.pipe.failed() || self.pipe.failures() > 0 {
            return Err(Failure::assert(
                "never-hands-over",
                format!("{} panics caught in the pipe", self.pipe.failures()),
            ));
        }
        self.memory()?;
        self.view.typing = self.block.is_some();
        self.view.still = self.now >= self.changed + STILL_AFTER;
        self.view.now_ms = u64::try_from(self.now.as_millis()).unwrap_or(u64::MAX);
        Ok(())
    }

    /// The clock alone moved over a still screen.
    fn still(&self, step: Step) -> Result<(), Failure> {
        if step.bytes > 0 || step.rows > 0 {
            return Err(Failure::assert(
                "a-still-screen-writes-nothing",
                format!(
                    "{} frames wrote {} bytes and asked for {} picture rows, {:?} after the \
                     last change",
                    step.frames,
                    step.bytes,
                    step.rows,
                    self.now.saturating_sub(self.changed)
                ),
            ));
        }
        if let Some(due) = self.pipe.due() {
            return Err(Failure::assert(
                "a-still-screen-asks-no-frame",
                format!("a frame is due at {due:?}, now {:?}", self.now),
            ));
        }
        Ok(())
    }

    /// The agent rewrote one row of a still screen, which showed the card
    /// rows `shown` before it; `cut_left` after the known fault's sequence.
    fn rewritten(
        &self,
        step: Step,
        shown: &BTreeSet<(CardId, u16)>,
        cut_left: bool,
    ) -> Result<(), Failure> {
        let (_, cols) = self.pipe.size();
        let most = budget::ROW + budget::ROW_CELL * usize::from(cols);
        let wrote = step.bytes - step.frees;
        // The known fault, after its sequence, cuts rows that were in view,
        // and writes nothing else beyond the row.
        let owed = !self.deck.rows.is_empty() && self.deck.rows.is_subset(shown);
        let beyond = wrote.saturating_sub(budget::PICTURE * step.asked);
        if self.cut && cut_left && owed && beyond <= most {
            return Err(Failure::known_bug(CUT_AT_THE_NEXT_ROW));
        }
        if wrote > most || step.rows > 0 {
            return Err(Failure::assert(
                "a-rewritten-row-writes-a-row",
                format!(
                    "{} frames wrote {wrote} bytes (over {most}) besides {} that freed pictures \
                     the terminal held, and asked for {} picture rows",
                    step.frames, step.frees, step.rows
                ),
            ));
        }
        Ok(())
    }

    /// The person scrolled a still screen, which showed the card rows
    /// `shown` before, on a terminal that keeps each card's whole picture.
    fn scrolled(&self, shown: &BTreeSet<(CardId, u16)>) -> Result<(), Failure> {
        let again = self.deck.rows.intersection(shown).count();
        if again > 0 {
            return Err(Failure::assert(
                "a-scroll-asks-for-no-row-in-view",
                format!(
                    "a scroll asked for {again} picture rows that were in view before it, of \
                     {} asked for",
                    self.deck.rows.len()
                ),
            ));
        }
        Ok(())
    }

    /// What the process holds, against what it held when the session began.
    fn memory(&self) -> Result<(), Failure> {
        let (Some(began), Some(now)) = (self.held, held_kib()) else {
            return Ok(());
        };
        let more = now.saturating_sub(began);
        if more > budget::HELD_KIB {
            return Err(Failure::assert(
                "memory-held",
                format!(
                    "the process holds {more} KiB more than when the session began, after {} \
                     frames: over {}",
                    self.view.frames,
                    budget::HELD_KIB
                ),
            ));
        }
        Ok(())
    }
}

/// A window's size, within the smallest and the largest.
fn clamp(rows: u16, cols: u16) -> (u16, u16) {
    (
        rows.clamp(SMALLEST.0, LARGEST.0),
        cols.clamp(SMALLEST.1, LARGEST.1),
    )
}

/// `from`, at most `by` nearer `to`.
fn toward(from: u16, to: u16, by: u16) -> u16 {
    if from < to {
        from.saturating_add(by).min(to)
    } else {
        from.saturating_sub(by).max(to)
    }
}

/// A trial's session on its own thread: the pipe's sink is not `Send`.
pub type Trial = OnThread<FrameAction, View>;

/// The session's thread: nothing until the trial starts, then each step.
fn serve(actions: &Receiver<FrameAction>, replies: &Sender<Result<View, Failure>>) {
    let mut session: Option<Session> = None;
    for action in actions {
        let reply = match (&mut session, action) {
            (None, FrameAction::Start { sink, rows, cols }) => {
                let made = session.insert(Session::new(sink, rows, cols));
                Ok(made.view)
            }
            (None, _) => Err(Failure::assert("start", "a step before the session began")),
            (Some(s), action) => s.act(action).map(|()| s.view),
        };
        if replies.send(reply).is_err() {
            return;
        }
    }
}

/// The pipe, opened fresh for each trial.
pub struct FrameHost;

impl Host for FrameHost {
    type App = Trial;
    type Action = FrameAction;
    type Reply = ();
    type Snap = Value;

    fn open(&self, _ctx: &HostCtx) -> Result<Trial, Failure> {
        OnThread::start(View::default(), |actions, replies| {
            serve(&actions, &replies);
        })
    }

    fn act(&self, app: &mut Trial, action: FrameAction, _ctx: &HostCtx) -> Result<(), Failure> {
        app.step(action)
    }

    fn observe(&self, app: &Trial, _ctx: &HostCtx) -> Option<Value> {
        let v = app.view;
        Some(json!({
            "size": v.size,
            "said": v.said,
            "cards": v.cards,
            "typing": v.typing,
            "still": v.still,
            "frames": v.frames,
            "wrote": v.wrote,
            "mostBytes": v.most_bytes,
            "mostPictureRows": v.most_rows,
            "nowMs": v.now_ms,
        }))
    }
}

/// The test.
pub struct FrameTest;

/// A window's size.
fn size() -> [(&'static str, tear_host::GenDesc); 2] {
    [
        ("rows", g::int(i64::from(SMALLEST.0), i64::from(LARGEST.0))),
        ("cols", g::int(i64::from(SMALLEST.1), i64::from(LARGEST.1))),
    ]
}

/// A choice of `kind` with `fields`.
fn choice<const N: usize>(
    kind: &'static str,
    fields: [(&'static str, tear_host::GenDesc); N],
) -> Choice<FrameAction> {
    let fields = std::iter::once(("kind", g::constant(kind))).chain(fields);
    Choice::generated(kind, g::object(fields))
}

impl Test for FrameTest {
    type State = ();
    type Action = FrameAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "screen-frames".to_owned(),
            description: Some(
                "what the composed screen writes, makes and holds over a long session".to_owned(),
            ),
            max_steps: Some(60),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            concurrency: None,
            allow_pending: None,
            processes: None,
            cover: None,
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, FrameHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<FrameAction>> {
        let view = w.app::<Trial>(HOST).view;
        if !view.started {
            let [rows, cols] = size();
            let sinks = i64::try_from(SINKS.len()).map_or(0, |n| n - 1);
            return vec![choice("start", [("sink", g::int(0, sinks)), rows, cols])];
        }
        let grow = [
            ("rows", g::int(1, 4)),
            ("of", g::element([6, 12, 20])),
            ("cols", g::element([30, 44, 60])),
        ];
        vec![
            choice("say", [("lines", g::int(1, 3))]).weight(4),
            choice("pour", [("hundreds", g::int(1, 20))]).weight(3),
            choice("grow", grow).weight(if view.typing { 8 } else { 3 }),
            choice("spin", []).weight(if view.still { 6 } else { 1 }),
            choice("resize", size()).weight(2),
            choice("drag", size()).weight(2),
            choice("scroll", [("by", g::int(-40, 40))]).weight(2),
            choice(
                "tick",
                [(
                    "ms",
                    g::frequency([
                        (3, g::int(1, 300)),
                        (2, g::int(300, 5000)),
                        (3, g::constant(13_000)),
                    ]),
                )],
            )
            .weight(if view.still { 2 } else { 5 }),
        ]
    }

    fn act(&self, w: &mut World<'_, ()>, action: FrameAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use tiles_term::kitty;

    use super::{FrameAction, Session, View, Wrote};

    /// The bytes that free a picture are counted apart only when the
    /// terminal held it: once for each picture sent, in pieces or whole.
    #[test]
    fn a_free_is_counted_apart_once_for_a_picture_the_terminal_holds() {
        let (mut wrote, mut held) = (Wrote::default(), BTreeSet::new());
        let free = kitty::delete(7);
        wrote.add(&free, &mut held);
        assert_eq!((wrote.frees, wrote.pictures), (0, free.len()));
        let mut bytes = kitty::transmit_png(7, &[1; 9000]);
        bytes.extend(kitty::virtual_png(8, &[1; 10], 30, 6));
        bytes.extend(kitty::place(7, 1, 30, 6, 0, None));
        bytes.extend(b"words");
        wrote.add(&bytes, &mut held);
        assert_eq!(held, BTreeSet::from([7, 8]));
        assert_eq!(wrote.frees, 0);
        let mut bytes = free.clone();
        bytes.extend(kitty::delete_placement(8, 1));
        bytes.extend(kitty::delete(8));
        bytes.extend(&free);
        let before = wrote.pictures;
        wrote.add(&bytes, &mut held);
        assert!(held.is_empty(), "{held:?}");
        assert_eq!(wrote.frees, free.len() + kitty::delete(8).len());
        assert_eq!(wrote.pictures - before, bytes.len());
        assert_eq!(wrote.text, 5);
    }

    /// A session of `actions` on the test's own thread.
    fn session(sink: usize, actions: &[FrameAction]) -> View {
        let mut s = Session::new(sink, 30, 100);
        for action in actions {
            if let Err(f) = s.act(*action) {
                panic!("{action:?}: {f:?}");
            }
        }
        s.view
    }

    /// On the smallest screen, a spinner after a card settled writes a row
    /// on every picture protocol, whatever the frame frees of the card's
    /// entrance; one under a block still being typed, and the first after
    /// the window took a new size, are held to no row.
    #[test]
    fn a_spinner_on_the_smallest_screen_writes_a_row() {
        let (rows, cols) = super::SMALLEST;
        let grow = |rows| FrameAction::Grow {
            rows,
            of: 6,
            cols: 30,
        };
        let rest = FrameAction::Tick { ms: 13_000 };
        let settled = [grow(4), grow(2), rest, FrameAction::Spin];
        let typing = [grow(1), rest, FrameAction::Spin, rest, FrameAction::Spin];
        let ended = [grow(4), grow(1), rest, FrameAction::Spin];
        // The first row after each new size is the agent's drawing for it;
        // the row after that is a row again.
        let size = |rows| FrameAction::Resize { rows, cols };
        let sized = [size(rows + 1), rest, FrameAction::Spin, rest];
        let back = [FrameAction::Spin, size(rows), rest, FrameAction::Spin, rest];
        let sized = sized.iter().chain(&back).chain(&settled[3..]);
        for sink in 0..super::SINKS.len() {
            let mut s = Session::new(sink, rows, cols);
            for action in settled
                .iter()
                .chain(&typing)
                .chain(&ended)
                .chain(sized.clone())
            {
                if let Err(f) = s.act(*action) {
                    panic!("sink {sink}, {action:?}: {f:?}");
                }
            }
            assert_eq!(s.view.cards, 2, "{:?}", s.view);
        }
    }

    /// The cut protocol's known fault is masked on that protocol alone, and
    /// only for the stalled block whose last rows scrolled the screen: the
    /// other protocols write a row there.
    #[test]
    fn a_cut_left_where_a_stalled_block_began_is_the_known_fault() {
        let grow = |rows| FrameAction::Grow {
            rows,
            of: 6,
            cols: 30,
        };
        let rest = FrameAction::Tick { ms: 13_000 };
        let (rows, cols) = super::SMALLEST;
        let actions = [
            FrameAction::Pour { hundreds: 1 },
            grow(1),
            FrameAction::Spin,
            rest,
            grow(1),
            grow(4),
            rest,
        ];
        for sink in 0..super::SINKS.len() {
            let mut s = Session::new(sink, rows, cols);
            for action in actions {
                if let Err(f) = s.act(action) {
                    panic!("sink {sink}, {action:?}: {f:?}");
                }
            }
            let spun = s.act(FrameAction::Spin);
            if super::SINKS[sink] == super::Sink::Precut {
                let f = spun.expect_err("the known fault shows");
                assert!(f.known_bug, "{f:?}");
                assert_eq!(f.name.as_deref(), Some(super::CUT_AT_THE_NEXT_ROW));
            } else if let Err(f) = spun {
                panic!("sink {sink}: {f:?}");
            }
        }
    }

    /// A long session on every picture protocol keeps to every bound: ten
    /// thousand lines and more kept, cards grown, the window resized and
    /// dragged, the view scrolled, and the screen left still between.
    #[test]
    fn a_long_session_keeps_to_the_bounds() {
        let rest = FrameAction::Tick { ms: 13_000 };
        let mut actions = Vec::new();
        for round in 0..6u16 {
            actions.extend([
                FrameAction::Pour { hundreds: 20 },
                FrameAction::Grow {
                    rows: 4,
                    of: 12,
                    cols: 44,
                },
                FrameAction::Grow {
                    rows: 4,
                    of: 12,
                    cols: 44,
                },
                FrameAction::Say { lines: 2 },
                FrameAction::Grow {
                    rows: 4,
                    of: 12,
                    cols: 44,
                },
                FrameAction::Say { lines: 3 },
                rest,
                FrameAction::Spin,
                FrameAction::Tick { ms: 200 },
                FrameAction::Drag {
                    rows: 20 + round,
                    cols: 70 + 8 * round,
                },
                FrameAction::Scroll { by: 30 },
                FrameAction::Scroll { by: -30 },
                FrameAction::Resize {
                    rows: 30,
                    cols: 100,
                },
                rest,
                FrameAction::Spin,
                rest,
            ]);
        }
        for sink in 0..super::SINKS.len() {
            let view = session(sink, &actions);
            assert!(view.said > 12_000, "{view:?}");
            assert_eq!(view.cards, 6, "{view:?}");
            eprintln!("sink {sink}: {view:?}");
        }
    }
}
