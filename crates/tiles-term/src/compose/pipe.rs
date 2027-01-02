//! The whole pipe: the agent's bytes in, the terminal's bytes out. Pure, so
//! the loop, a replay, the hostile corpus and the fuzzer run the same code.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use super::ahead;
use super::bubble::{Bubble, Told};
use super::encode::{Encoder, Uploads};
use super::facts::Facts;
use super::frame::{self, Card, Show};
use super::memory::short;
use super::memory::{KEPT, Vt100Memory, Widths};
use super::mirror;
use super::scene::Scene;
use super::table::{Host, Now, Router};
use super::types::{Art, BandSink, CardId, Cell, Colour, Frame, Grid, Memory, Style, Text, Work};
use super::{MAX_REBUILDS, MAX_SIZE, contained};

/// Longest a frame waits for the agent's synchronized update to end.
pub const SYNC_WAIT: Duration = Duration::from_secs(1);
/// A frame this long goes in an update of its own, after the pictures
/// taken away before it.
const HEAVY: usize = 64 * 1024;
/// Shortest time between two frames that write to the terminal.
pub const FLOOR: Duration = Duration::from_millis(8);
/// Shortest time after a frame that wrote nothing: it sent the terminal no
/// bytes to space out, so the next waits only this long, not [`FLOOR`]. An
/// agent that answers a key with an update that changes nothing, then one
/// that types the key, as Codex does 2 ms apart, has the key drawn at once.
pub const GAP: Duration = Duration::from_millis(2);
/// How often a card named on screen and not in the cache is looked for, and
/// how long after a frame a replaced picture is taken away.
pub const TICK: Duration = Duration::from_millis(50);
/// How often `tiles run` looks for a card while the agent writes nothing
/// ([`Pipe::look`]): a card's place is made at most this long after its
/// tool returned.
pub const POLL: Duration = Duration::from_millis(100);
/// How long after the screen's last change such a card is looked for.
const LOOK: Duration = Duration::from_secs(10);
/// Whole updates of one chunk kept as grids.
const MAX_SNAPSHOTS: usize = 4;

/// The cards of this session.
pub trait Deck: Art {
    /// The card a block names, if it is this session's and in the cache.
    fn card(&mut self, id: &str) -> Option<Card>;
    /// Whether a card id [`Deck::card`] did not find since the last call
    /// may still arrive.
    fn missing(&mut self) -> bool;
    /// Cards that arrived in the cache, or were drawn again, since the last
    /// call.
    fn fresh(&mut self) -> Vec<CardId>;
}

/// A picture to be made away from the loop (ADR-144): [`Job::run`] makes it
/// on any thread, and [`Pipe::made`] takes what it gave.
pub struct Job {
    key: u64,
    work: Work,
}

impl Job {
    /// Makes the picture. A make that panics gives none, and says so.
    #[must_use]
    pub fn run(self) -> Made {
        let Self { key, work } = self;
        match contained(work) {
            Some(bytes) => Made {
                key,
                bytes,
                panicked: false,
                took: None,
            },
            None => Made {
                key,
                bytes: None,
                panicked: true,
                took: None,
            },
        }
    }
}

/// What a [`Job`] gave.
pub struct Made {
    key: u64,
    bytes: Option<Vec<u8>>,
    panicked: bool,
    took: Option<Duration>,
}

impl Made {
    /// What it gave, made in `took`: how long a picture takes to make.
    #[must_use]
    pub fn took(self, took: Duration) -> Self {
        Self {
            took: Some(took),
            ..self
        }
    }
}

/// What one read of the agent's output leads to outside the frame.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// Answers for the agent, in order.
    pub to_agent: Vec<u8>,
    /// Modes, titles, clipboard and bell for the terminal.
    pub to_terminal: Vec<u8>,
    /// The memory terminal was made again: the agent must redraw.
    pub redraw: bool,
}

/// The agent placed its cursor past the screen's last column at `since`, so
/// it is still drawing for an older, wider size; `rows` are the rows it has
/// placed its cursor on since. Every hold after a resize counts its
/// `SYNC_WAIT` from the first one's start, so the agent's frames are held
/// 1 s at most after a resize however its holds end. No hold begins before
/// the first resize.
struct Past {
    since: Duration,
    rows: Vec<bool>,
}

/// Everything but the router, which lends its pieces to this while it
/// feeds.
#[allow(clippy::struct_excessive_bools)] // Independent facts, none a step of another.
struct Body {
    memory: Vt100Memory,
    /// The last whole screen.
    grid: Grid,
    /// The memory terminal has changed since `grid` was read, or `grid` was
    /// read inside an update that has since ended.
    dirty: bool,
    /// `grid` has changed since the last frame.
    ready: bool,
    in_update: Option<Duration>,
    now: Duration,
    size: (u16, u16),
    /// The agent placed its cursor past the screen's last column at `since`,
    /// so it is still drawing for an older, wider size, with the rows it has
    /// placed its cursor on since. The agent's screen is its own again once
    /// it has placed its cursor on every row, outside a synchronized update,
    /// or at a resize. Every hold after a resize counts its `SYNC_WAIT` from
    /// the first one's start, so the agent's frames are held 1 s at most
    /// after a resize however its holds end. No hold begins before the first
    /// resize.
    past: Option<Past>,
    /// A hold of `past` ran out the `SYNC_WAIT` counted from the first hold's
    /// start since the last resize, so no other begins until the next one. It
    /// starts set, before the first resize, when no hold has begun.
    spent: bool,
    /// When the first hold of `past` began since the last resize; every later
    /// one counts its `SYNC_WAIT` from there. `None` until the first resize,
    /// before which no hold begins.
    began: Option<Duration>,
    /// The agent's panel right of its conversation: the width above which
    /// it shows, and the columns it takes.
    panel: Option<(u16, u16)>,
    /// The block the agent is typing at the end of its own screen when
    /// `grid` was read with the view up: the last there, its last row not
    /// yet written.
    typing: Option<String>,
    /// The blocks on the agent's own screen when `grid` was read with the
    /// view up.
    live: Vec<String>,
    /// The main-screen line under its lowest row with text when the agent's
    /// last synchronized update ended, by the memory's count: what it writes
    /// there from then on, after its last frame, is its word to the person
    /// when it stops itself. `None` before its first update, and after a
    /// resize until its next.
    after: Option<u64>,
    /// An update has ended since `after` was read: it is read again, as the
    /// update left the screen, before the first bytes drawn outside an
    /// update or a stop, so each update does not scan the screen.
    owed: bool,
    /// The main-screen lines printed when the agent stopped itself, by the
    /// memory's count, each with its row as printed: not printed again at
    /// the exit while it stands so.
    printed: Vec<(u64, Vec<Cell>)>,
}

impl Body {
    /// Reads `after` where the last update left it, when owed.
    fn settle(&mut self) {
        if std::mem::take(&mut self.owed) {
            self.after = Some(self.memory.end());
        }
    }

    fn read(&mut self) {
        self.memory.grid(&mut self.grid);
        self.grid.in_update = self.in_update.is_some();
        self.dirty = false;
        self.ready = true;
        self.typing = None;
        self.live.clear();
        if self.grid.up > 0 {
            let mut live = Grid::default();
            self.memory.screen(&mut live);
            let look = frame::read(&live, self.edge(), &mut |_| None);
            let last = look.blocks.last().filter(|b| !b.ends());
            self.typing = last.map(|b| b.id.clone());
            self.live.extend(look.blocks.iter().map(|b| b.id.clone()));
        }
    }

    /// The conversation's last column: where the panel starts.
    fn edge(&self) -> u16 {
        let cols = self.grid.cols;
        match self.panel {
            Some((above, takes)) if cols > above => cols.saturating_sub(takes),
            _ => cols,
        }
    }
}

struct Feeding<'a> {
    body: &'a mut Body,
    effects: &'a mut Effects,
    snapshots: usize,
}

impl Host for Feeding<'_> {
    fn draw(&mut self, bytes: &[u8]) {
        if self.body.in_update.is_none() {
            self.body.settle();
        }
        self.body.dirty = true;
        self.body.memory.feed(bytes);
    }

    fn now(&mut self) -> Now {
        let (cursor, alternate) = self.body.memory.place();
        Now {
            size: self.body.size,
            cursor: (cursor.row, cursor.col),
            cursor_shown: cursor.shown,
            alternate,
        }
    }

    fn answer(&mut self, bytes: &[u8]) {
        self.effects.to_agent.extend_from_slice(bytes);
    }

    fn terminal(&mut self, bytes: &[u8]) {
        self.effects.to_terminal.extend_from_slice(bytes);
    }

    fn update(&mut self, on: bool) {
        if !on {
            self.body.in_update = None;
            self.body.dirty |= self.body.grid.in_update;
            self.body.owed = true;
            if self
                .body
                .past
                .as_ref()
                .is_some_and(|past| past.rows.iter().all(|&row| row))
            {
                self.body.past = None;
            }
            return;
        }
        if self.body.in_update.is_some() {
            return;
        }
        // Another update starts before the last whole one was shown: that
        // one is kept.
        if self.body.dirty && self.snapshots < MAX_SNAPSHOTS {
            self.snapshots += 1;
            self.body.read();
        }
        self.body.in_update = Some(self.body.now);
    }

    fn placed(&mut self, row: u16, col: u16) {
        if col > self.body.size.1 {
            if self.body.spent {
                return;
            }
            if let Some(past) = &mut self.body.past {
                past.rows = vec![false; usize::from(self.body.size.0)];
            } else {
                let since = *self.body.began.get_or_insert(self.body.now);
                self.body.past = Some(Past {
                    since,
                    rows: vec![false; usize::from(self.body.size.0)],
                });
            }
            return;
        }
        let Some(past) = &mut self.body.past else {
            return;
        };
        let index = usize::from(row).saturating_sub(1);
        if let Some(mark) = past.rows.get_mut(index) {
            *mark = true;
        }
        let all = past.rows.iter().all(|&row| row);
        if all && self.body.in_update.is_none() {
            self.body.past = None;
        }
    }
}

/// The pipe's state.
pub struct Pipe {
    /// What is done with each sequence, its ledger and its counts.
    pub router: Router,
    /// Hold, reveal and entrances.
    pub scene: Scene,
    body: Body,
    encoder: Encoder,
    /// Pictures on their way, outside any frame.
    uploads: Uploads,
    sink: Box<dyn BandSink>,
    shown: Option<Frame>,
    last_frame: Option<Duration>,
    /// When the last frame that wrote to the terminal was made.
    last_wrote: Option<Duration>,
    changed: Duration,
    missing: bool,
    seen: u32,
    /// Panics caught outside the memory terminal.
    panics: u32,
    left: bool,
    /// Whether the last frame shows lines a settle held back, or owes them.
    reveal: Reveal,
    /// Lines the view is up over a held screen: Tiles' own scroll while a
    /// block is held, which moves over what the person looks at.
    over: u16,
    /// The number of the line at the held screen's top, in the last view
    /// over it.
    top: u64,
    /// Pictures made ahead that panicked: after one none is made ahead
    /// again, and each is made in its frame.
    ahead_panics: u32,
    /// A heavy frame made while a replaced picture could not go yet, its
    /// bytes and when it can: written then, after that delete, and shown
    /// from then.
    kept: Option<(Vec<u8>, Duration, Frame)>,
    /// Since when the cards whose picture the last frame owes have waited
    /// for it: that frame's making, however long it took (ADR-144).
    owed_since: Option<Duration>,
    /// When the last frame was made, where it wrote a step's picture or the
    /// reveal's, each a whole picture, and the cards it wrote them of, until
    /// it is told it was written.
    stepped: Option<(Duration, Vec<CardId>)>,
    /// When that frame was made, when its write began and those cards:
    /// until it lands, the terminal shows the step before.
    written: Option<(Duration, Duration, Vec<CardId>)>,
}

/// What the last frame did with lines a settle held back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reveal {
    /// Nothing.
    No,
    /// The frame before it held them back, and it shows them.
    Shows,
    /// The frame that showed them was kept back when the terminal was given
    /// back, and dropped: the next frame shows them.
    Owes,
}

impl Pipe {
    /// A pipe for a screen of `rows` by `cols` whose agent keeps `panel`
    /// right of its conversation, as the width above which it shows and the
    /// columns it takes.
    #[must_use]
    pub fn new(
        (rows, cols): (u16, u16),
        facts: Facts,
        sink: Box<dyn BandSink>,
        panel: Option<(u16, u16)>,
    ) -> Self {
        let size = (rows.clamp(1, MAX_SIZE.0), cols.clamp(1, MAX_SIZE.1));
        let mut memory = Vt100Memory::new(size.0, size.1);
        memory.widths(Widths::of(facts.version.as_deref()));
        let mut scene = Scene::default();
        scene.whole_steps(sink.whole_late());
        Self {
            router: Router::new(facts),
            scene,
            body: Body {
                memory,
                grid: Grid::blank(size.0, size.1),
                dirty: true,
                ready: false,
                in_update: None,
                now: Duration::ZERO,
                size,
                past: None,
                spent: true,
                began: None,
                panel,
                typing: None,
                live: Vec::new(),
                after: None,
                owed: false,
                printed: Vec::new(),
            },
            encoder: Encoder::default(),
            uploads: Uploads::default(),
            sink,
            shown: None,
            last_frame: None,
            last_wrote: None,
            changed: Duration::ZERO,
            missing: false,
            seen: 0,
            panics: 0,
            left: false,
            reveal: Reveal::No,
            over: 0,
            top: 0,
            ahead_panics: 0,
            kept: None,
            owed_since: None,
            stepped: None,
            written: None,
        }
    }

    /// The bytes that take the terminal's screen.
    #[must_use]
    pub fn enter(&self) -> Vec<u8> {
        mirror::enter(&self.router.facts)
    }

    /// Asks the terminal its cell's size again, outside any frame.
    #[must_use]
    pub fn ask_cell(&self) -> &'static [u8] {
        b"\x1b[16t"
    }

    /// What a light or dark switch leads to: questions for the terminal, and
    /// what the agent is told once they are answered. Called when the router
    /// is due and after each answer.
    pub fn themes(&mut self, now: Duration) -> (Vec<u8>, Vec<u8>) {
        let (ask, told) = self.router.themes(now);
        if let (false, Some(page)) = (told.is_empty(), self.router.facts.colours[1]) {
            self.sink.page(page);
        }
        (ask, told)
    }

    /// Takes one read of the agent's output.
    pub fn feed(&mut self, bytes: &[u8], now: Duration) -> Effects {
        self.body.now = now;
        self.changed = now;
        let mut effects = Effects::default();
        let (router, body) = (&mut self.router, &mut self.body);
        let mut host = Feeding {
            body,
            effects: &mut effects,
            snapshots: 0,
        };
        if contained(|| router.feed(bytes, &mut host)).is_none() {
            self.panics += 1;
            self.body.dirty = true;
            effects.redraw = true;
        }
        effects.redraw |= self.rebuilt();
        effects
    }

    fn rebuilt(&mut self) -> bool {
        let n = self.body.memory.rebuilds();
        let new = n > self.seen;
        self.seen = n;
        new
    }

    /// Whether the pipe kept failing and the session goes to another path.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.failures() > MAX_REBUILDS
    }

    /// Panics caught.
    #[must_use]
    pub fn failures(&self) -> u32 {
        self.body.memory.rebuilds().saturating_add(self.panics)
    }

    /// Follows the terminal's size: the next frame is drawn whole. `true`
    /// when the agent must redraw. A screen the agent is still writing in
    /// its synchronized update is read when the update ends, or has been
    /// held [`SYNC_WAIT`], as for any frame; till then none is drawn.
    ///
    /// A resize to the size the pipe has already, as a signal that repeats
    /// it or a drag that ends where it began, changes nothing: what is kept
    /// stays, as if it never came.
    pub fn resize(&mut self, rows: u16, cols: u16, now: Duration) -> bool {
        let (rows, cols) = (rows.clamp(1, MAX_SIZE.0), cols.clamp(1, MAX_SIZE.1));
        if (rows, cols) == self.body.size {
            return false;
        }
        self.body.size = (rows, cols);
        self.body.now = now;
        self.body.past = None;
        self.body.spent = false;
        self.body.began = None;
        self.body.after = None;
        self.body.owed = false;
        self.body.memory.resize(rows, cols);
        self.scene.resized();
        self.over = 0;
        self.encoder.reset();
        if self.body.in_update.is_none() {
            self.body.read();
        } else {
            self.body.dirty = true;
        }
        self.rebuilt()
    }

    /// Whether the agent's synchronized update holds the next frame back.
    fn held(&self, now: Duration) -> bool {
        self.body
            .in_update
            .is_some_and(|since| now.saturating_sub(since) < SYNC_WAIT)
    }

    /// Whether the last screen read is of another size than the terminal's:
    /// a resize came inside the agent's update, and it is not drawn.
    fn stale(&self) -> bool {
        (self.body.grid.rows, self.body.grid.cols) != self.body.size
    }

    /// Scrolls the main screen's view by `lines`, up first. While a block
    /// is held the view moves over the held screen the person looks at, the
    /// lines above it first; the agent's own rows stay at their end.
    pub fn scroll(&mut self, lines: i32) {
        let up = self.body.grid.up;
        let held = self.scene.held_view().map(|h| self.held_top(h));
        if up == 0 && (self.over > 0 || held.is_some()) {
            let most = held.unwrap_or(self.top).min(KEPT as u64);
            let most = i64::try_from(most).unwrap_or(i64::MAX);
            let over = (i64::from(self.over) + i64::from(lines)).clamp(0, most);
            self.over = u16::try_from(over).unwrap_or(u16::MAX);
            self.body.ready = true;
            return;
        }
        if lines < 0 && up == 0 {
            return;
        }
        self.body.memory.scroll(lines);
        if self.body.in_update.is_none() {
            self.body.read();
        } else {
            self.body.dirty = true;
        }
    }

    /// The person typed: the view goes back to its end.
    pub fn typed(&mut self) {
        if self.over > 0 {
            self.over = 0;
            self.body.ready = true;
        }
        if self.body.grid.up > 0 {
            self.scroll(-i32::try_from(self.body.grid.up).unwrap_or(i32::MAX));
        }
    }

    /// The person pressed a key, pasted or clicked, and its bytes go to the
    /// agent next. `true` when the frame on screen holds lines a settle
    /// keeps back, or a block under which the agent drew text in its hold:
    /// the next frame shows them, and is written first, so that no answer
    /// is given to text that is not on screen.
    pub fn touched(&mut self, now: Duration) -> bool {
        self.scene.touched(now);
        let held = self.scene.settles() || self.reveal == Reveal::Owes;
        self.body.ready |= held;
        held
    }

    /// The person's wheel went to the agent, which asked for the mouse: a
    /// held block's rows that go soon after are that wheel's.
    pub fn wheel(&mut self, now: Duration) {
        let edge = self.body.edge();
        self.scene.wheel_over(&self.body.grid, edge, now);
    }

    /// Whether a key typed while the last frame is written waits for its
    /// end: that frame holds lines a settle keeps back, or shows them.
    #[must_use]
    pub fn holding(&self) -> bool {
        self.scene.settles() || self.reveal != Reveal::No
    }

    /// Whether what the person sends waits though no frame is written: the
    /// frame that shows the lines a settle held, or still holds them, is
    /// kept back for the pictures it replaces, a tick at most; or the
    /// agent's update holds a screen of another size, which no frame draws,
    /// [`SYNC_WAIT`] at most; or the agent placed its cursor past the last
    /// column after a resize, which no frame draws, [`SYNC_WAIT`] at most
    /// from the first such placement. No answer is given to text that is not
    /// on screen.
    #[must_use]
    pub fn withholds(&self, now: Duration) -> bool {
        let settles = self.scene.settles() || self.reveal == Reveal::Owes;
        let kept = self.kept.is_some() && (settles || self.reveal != Reveal::No);
        let past_holds = self
            .body
            .past
            .as_ref()
            .is_some_and(|past| now.saturating_sub(past.since) < SYNC_WAIT);
        kept || (settles && ((self.held(now) && self.stale()) || past_holds))
    }

    /// A card was drawn again: a frame is due.
    pub fn again(&mut self) {
        self.body.ready = true;
    }

    /// Whether mouse reports are Tiles' own: the agent is on its main
    /// screen and asked for none.
    #[must_use]
    pub fn owns_mouse(&self) -> bool {
        self.router.ledger.owns_mouse()
    }

    /// Whether the agent's own screen shows `text` left of its panel on a
    /// row from the top of its input box down, where its footer tells what
    /// a key does, not in the conversation over it: the screen as it stands
    /// when the agent has drawn since its last whole screen was read and is
    /// not inside an update, else that last whole screen.
    pub fn footer_shows(&mut self, text: &str) -> bool {
        let edge = self.body.edge();
        let mut fresh = Grid::default();
        let grid = if self.body.dirty && self.body.in_update.is_none() {
            self.body.memory.screen(&mut fresh);
            &fresh
        } else {
            &self.body.grid
        };
        ahead::box_of(grid, edge).is_some_and(|top| {
            (top..grid.rows).any(|y| {
                let row: String = grid.chars(y).into_iter().take(usize::from(edge)).collect();
                row.contains(text)
            })
        })
    }

    /// The bytes that take the mouse for Tiles' own scroll, or give it
    /// back, when that has changed.
    pub fn mouse(&mut self) -> Vec<u8> {
        let want = !self.body.grid.alternate;
        self.router.ledger.own_mouse(want)
    }

    /// Shows `bubble` over its card from the next frame, or takes the one
    /// shown away (ADR-173): written in that frame's own update, and gone
    /// in the write of any frame that no longer shows its band as it was
    /// drawn for. Nothing for a sink that places no bubble.
    pub fn hover(&mut self, bubble: Option<Bubble>) {
        if bubble.is_some() && !self.sink.bubbles() {
            return;
        }
        if self.encoder.layer().want(bubble) {
            self.body.ready = true;
        }
    }

    /// Whether this session's sink can place a hover bubble.
    #[must_use]
    pub fn bubbles(&self) -> bool {
        self.sink.bubbles()
    }

    /// Counts each time the bubble was asked away: an answer to an ask
    /// made before it changed comes too late.
    #[must_use]
    pub fn hover_epoch(&self) -> u64 {
        self.encoder.layer_ref().epoch()
    }

    /// What became of bubbles since the last call, for the trace.
    pub fn hover_told(&mut self) -> Vec<Told> {
        self.encoder.layer().told()
    }

    /// Shows the Copy and Download pill over its card from the next frame,
    /// or takes the one shown away (ADR-247): written in that frame's own
    /// update, after the bubble, and gone in the write of any frame that no
    /// longer shows its band. Nothing for a sink that places no bubble.
    pub fn buttons(&mut self, buttons: Option<super::buttons::Buttons>) {
        if buttons.is_some() && !self.sink.bubbles() {
            return;
        }
        if self.encoder.buttons().want(buttons) {
            self.body.ready = true;
        }
    }

    /// Whether the Copy and Download pill is wanted or on screen: neither
    /// once it was taken away, or a whole repaint cleared it (ADR-247).
    #[must_use]
    pub fn buttons_wanted(&self) -> bool {
        self.encoder.buttons_ref().any()
    }

    /// The cells each button on screen now takes: where a press is kept
    /// from the agent (ADR-247).
    #[must_use]
    pub fn buttons_at(&self) -> Vec<super::buttons::Target> {
        self.encoder
            .buttons_ref()
            .shown()
            .map(|b| b.laid.targets.clone())
            .unwrap_or_default()
    }

    /// Whether a picture waits to be made: ahead, so that a step of an
    /// entrance is only a write (ADR-114), or owed by a frame (ADR-144).
    /// `Some(true)` where a frame owes it or the next step writes it,
    /// `Some(false)` a later one's.
    #[must_use]
    pub fn making(&self) -> Option<bool> {
        if self.ahead_panics > 0 {
            return None;
        }
        self.sink.making()
    }

    /// Whether every picture is made by a [`Job`] the caller runs on another
    /// thread (ADR-144): a frame's text goes at once, and a picture not made
    /// yet goes in a later frame, its entrance waiting for it; a frame makes
    /// only one whose card has waited one make of its own for it, unless the
    /// maker has begun that very picture. Off after a picture panicked as it was
    /// made: each is made in its frame again.
    pub fn owing(&mut self, on: bool) {
        self.sink.owing(on && self.ahead_panics == 0);
    }

    /// Takes what a [`Job`] made: a picture a frame owes makes the next frame
    /// due, which writes it.
    pub fn made(&mut self, made: Made) {
        if made.panicked {
            self.made_panicked();
            return;
        }
        if let Some(took) = made.took {
            self.sink.took(made.key, took);
        }
        let sink = &mut self.sink;
        match contained(|| sink.made(made.key, made.bytes)) {
            Some(true) => self.body.ready = true,
            Some(false) => {}
            None => self.panics += 1,
        }
    }

    /// A picture panicked as it was made: none is made ahead again, and
    /// each is made in its frame, the next frame first.
    fn made_panicked(&mut self) {
        self.panics += 1;
        self.ahead_panics += 1;
        self.sink.owing(false);
        self.body.ready = true;
    }

    /// The making of the picture [`Pipe::making`] names, for the caller to
    /// run as a [`Job`] and give back by [`Pipe::made`]. A frame that is due
    /// goes before it.
    pub fn ahead(&mut self, deck: &mut dyn Deck) -> Option<Job> {
        // A card not shown yet will likely sit on the colour most of the
        // screen is on.
        let ground = self
            .shown
            .as_ref()
            .map_or(Colour::Default, |f| frame::page_of(&f.cells));
        if self.ahead_panics > 0 {
            return None;
        }
        let sink = &mut self.sink;
        let Some(job) = contained(|| sink.ahead(deck, ground)) else {
            self.made_panicked();
            return None;
        };
        job.map(|(key, work)| Job { key, work })
    }

    /// The last frame's bytes were made by `at`, before they were written.
    /// Where each step writes a whole picture and the frame wrote a step's
    /// picture or the reveal's, the terminal shows the step before until
    /// they land: the entrance of each card it wrote such a picture of
    /// waits for as long as the frame took to make, however long that took,
    /// and every other entrance begun only as far as that ran past its next
    /// step, but a card's whose picture the frame owes, which waits from its
    /// making already. A frame held in its making is no loop away, and no
    /// step is lost to it. A frame that wrote no such picture, or none
    /// made, puts no entrance back (ADR-144).
    pub fn drawn(&mut self, at: Duration) {
        if let Some((made, wrote)) = self.stepped.take() {
            self.stalled(made, (made, at), &wrote);
            self.written = Some((made, at, wrote));
        }
    }

    /// The frame made at `made`, which wrote a step of each of `wrote`, was
    /// held over `held` ([`Scene::stalled`]).
    fn stalled(&mut self, made: Duration, held: (Duration, Duration), wrote: &[CardId]) {
        let owed = self.sink.owed();
        let moved = self.scene.stalled(made, held, wrote, &owed);
        self.moved(moved);
    }

    /// The next step's due time moved from `before` to `after`.
    fn moved(&mut self, (before, after): (Option<Duration>, Option<Duration>)) {
        // The frame's own wake was that step's: it moves with it.
        if let Some(shown) = &mut self.shown
            && before.is_some()
            && shown.next == before
        {
            shown.next = after;
        }
    }

    /// Whether a picture waits and may be written now: not while a frame
    /// stands ready for its floor's end, or an update of the agent's is half
    /// read, or that frame would wait for one picture after another, or a
    /// replaced picture waits to be taken away.
    #[must_use]
    pub fn sending(&self) -> bool {
        self.uploads.waiting()
            && !self.body.dirty
            && !self.body.ready
            && !self.sink.going()
            && self.kept.is_none()
    }

    /// The next such picture. A frame that is due goes before it.
    pub fn upload(&mut self) -> Option<Vec<u8>> {
        if !self.sending() {
            return None;
        }
        self.uploads.piece()
    }

    /// When the next frame may be written; `None` when nothing waits.
    #[must_use]
    pub fn due(&self) -> Option<Duration> {
        let floor = self.last_wrote.map_or(Duration::ZERO, |t| t + FLOOR);
        let floor = floor.max(self.last_frame.map_or(Duration::ZERO, |t| t + GAP));
        if let Some((_, until, _)) = &self.kept {
            return Some((*until).max(floor));
        }
        let after = |t: Duration| self.last_frame.unwrap_or_default() + t;
        let ready = self.body.ready.then_some(floor);
        let dirty = self.body.dirty.then(|| match self.body.in_update {
            Some(since) => floor.max(since + SYNC_WAIT),
            None => floor,
        });
        if let Some(past) = &self.body.past {
            return (self.body.ready || self.body.dirty)
                .then_some(floor.max(past.since + SYNC_WAIT));
        }
        if self.stale() {
            return dirty;
        }
        let step = self
            .shown
            .as_ref()
            .and_then(|f| f.next)
            .map(|t| t.max(floor));
        let gone = self.sink.wake(after(TICK)).map(|t| t.max(floor));
        let card = (self.missing && self.body.now < self.changed + LOOK).then(|| after(TICK));
        [ready, dirty, step, gone, card].into_iter().flatten().min()
    }

    /// The last frame's bytes were all written by `at`: a slow terminal took
    /// them in after the frame was made. An entrance it revealed counts its
    /// moving frames from then, where a step is lighter than the reveal.
    /// Where each step writes a whole picture and the frame wrote a step's
    /// picture or the reveal's, the entrance of each card it wrote such a
    /// picture of waits for as long as the write took to land, every other
    /// only as far as that ran past its next step, but a card's whose
    /// picture the frame owes, which waits from its making: a terminal slow
    /// to take a step is no loop away, and no step is lost to it (ADR-144).
    pub fn landed(&mut self, at: Duration) {
        // A frame kept is told when it is written.
        if self.kept.is_some() {
            return;
        }
        self.sink.landed(at);
        if let Some(made) = self.last_frame
            && self.sink.light_steps()
        {
            let moved = self.scene.landed(made, at);
            self.moved(moved);
        }
        if let Some((made, from, wrote)) = self.written.take() {
            self.stalled(made, (from, at), &wrote);
        }
    }

    /// Looks for cards that came to the cache while the agent wrote
    /// nothing: its tool returned and the model is still thinking. A card
    /// that came is expected, and the next frame makes its place
    /// (ADR-238), or, in reading order, the frame its block's first row
    /// lands (ADR-246). `tiles run` calls it every [`POLL`]; it costs a look
    /// at the folder's time when nothing came.
    pub fn look(&mut self, deck: &mut dyn Deck) {
        let fresh = deck.fresh();
        if !fresh.is_empty() {
            self.arrived(deck, fresh);
            self.body.ready = true;
        }
    }

    /// Cards `fresh` came to the cache, or were drawn again.
    fn arrived(&mut self, deck: &mut dyn Deck, fresh: Vec<CardId>) {
        for card in fresh {
            // Its block comes next: no space may open above it.
            self.scene.expect(card);
            let own = deck.frames(card);
            self.scene.frames_of(card, own);
            let sink = &mut self.sink;
            let mut pictures = Vec::new();
            if contained(|| sink.prepare(card, deck, &mut pictures)).is_none() {
                self.panics += 1;
            }
            self.uploads.push(card, &pictures, false);
            let later = self.sink.later();
            self.uploads.push(card, &later, true);
        }
    }

    /// The bytes that bring the terminal to the screen as it stands at
    /// `now`.
    pub fn frame(&mut self, deck: &mut dyn Deck, now: Duration) -> Vec<u8> {
        let out = self.make(deck, now);
        if !out.is_empty() {
            self.last_wrote = Some(now);
        }
        out
    }

    fn make(&mut self, deck: &mut dyn Deck, now: Duration) -> Vec<u8> {
        if let Some((kept, _, frame)) = self.kept.take() {
            self.body.now = now;
            self.sink.at(now);
            self.shown = Some(frame);
            let mut gone = Vec::new();
            self.sink.freed(&mut gone);
            self.sink.expired(&mut gone);
            return first(gone, kept);
        }
        self.stepped = None;
        let held = self.held(now);
        if self
            .body
            .past
            .as_ref()
            .is_some_and(|past| now.saturating_sub(past.since) >= SYNC_WAIT)
        {
            self.body.past = None;
            self.body.spent = true;
        }
        if (held && self.stale()) || self.body.past.is_some() {
            return Vec::new();
        }
        self.body.now = now;
        self.last_frame = Some(now);
        // A card whose picture is not on screen yet waits for it, its
        // entrance from when it is written (ADR-144).
        if let Some(since) = self.owed_since.take() {
            for card in self.sink.owed() {
                self.scene.wait(card, now.saturating_sub(since));
            }
        }
        let mut out = Vec::new();
        self.sink.at(now);
        // What may go as the terminal stands, before this frame's draw.
        let mut gone = Vec::new();
        self.sink.expired(&mut gone);
        let (rows, cols) = self.body.size;
        self.sink.screen(rows, cols, self.router.facts.cell_px);
        let fresh = deck.fresh();
        self.arrived(deck, fresh);
        // A card whose pictures are not all in the terminal by its reveal
        // plays main's frames, which went first (ADR-104).
        self.scene.unready(&self.uploads.cards());
        if self.body.dirty && !held {
            self.body.read();
        }
        self.body.ready = false;
        let settled = self.scene.settles() || self.reveal == Reveal::Owes;
        let composed = self.compose(deck, now);
        self.reveal = if settled && !self.scene.settles() {
            Reveal::Shows
        } else {
            Reveal::No
        };
        let Some(frame) = composed else {
            self.panics += 1;
            self.encoder.reset();
            return first(gone, out);
        };
        self.missing = deck.missing();
        // Only a card shown before its pictures went ahead waits for them.
        out.extend(self.uploads.of(&frame.bands));
        let (encoder, sink) = (&mut self.encoder, &mut self.sink);
        if let Some(bytes) = contained(|| encoder.frame(&frame, sink.as_mut(), deck)) {
            out.extend(bytes);
        } else {
            self.panics += 1;
            self.encoder.reset();
        }
        let mut wrote = self.sink.wrote();
        wrote.retain(|c| self.scene.entering(*c));
        self.stepped = (!wrote.is_empty() && self.sink.whole_late()).then_some((now, wrote));
        self.owed_since = (!self.sink.owed().is_empty()).then_some(now);
        // A slow terminal would read the deletes of the replaced pictures
        // only after a heavy frame: it waits until they may go, a tick at
        // most, and they go first.
        let holds = self.sink.holds().filter(|t| *t > now);
        if let Some(until) = holds.filter(|_| out.len() >= HEAVY) {
            self.kept = Some((out, until, frame));
            return first(gone, Vec::new());
        }
        self.shown = Some(frame);
        first(gone, out)
    }

    fn compose(&mut self, deck: &mut dyn Deck, now: Duration) -> Option<Frame> {
        let edge = self.body.edge();
        self.scene.typing(self.body.typing.clone(), &self.body.live);
        let (scene, grid) = (&mut self.scene, &self.body.grid);
        let frame = contained(|| frame::compose(grid, scene, edge, &mut |id| deck.card(id), now))?;
        let mut frame = if self.over > 0 {
            self.over_held(&frame, deck, edge, now)?
        } else {
            frame
        };
        let up = self.body.grid.up;
        let (shape, blink, colour) = self.router.ledger.cursor();
        frame.cursor.shape = shape;
        frame.cursor.blink = blink;
        frame.cursor.colour = colour;
        let up = if self.over > 0 {
            u32::from(self.over)
        } else {
            up
        };
        if up > 0 {
            frame.cursor.shown = false;
            say(&mut frame, &scrolled(up));
        }
        Some(frame)
    }

    /// `frame`, the held screen at its end, seen with the view [`over`]
    /// lines up: the lines above the held screen, then its rows, its cards
    /// with them. Once the hold is over the agent's screen shows as it
    /// does with no wheel, the card's entrance with it, and the view stays
    /// as many lines up from its end.
    ///
    /// [`over`]: Self::over
    fn over_held(
        &mut self,
        frame: &Frame,
        deck: &mut dyn Deck,
        edge: u16,
        now: Duration,
    ) -> Option<Frame> {
        let size = self.body.size;
        let held = self.scene.held_view();
        let Some(held) = held.filter(|h| (h.rows, h.cols) == size) else {
            let up = std::mem::take(&mut self.over);
            self.body.memory.scroll(i32::from(up));
            self.body.read();
            self.scene.typing(self.body.typing.clone(), &self.body.live);
            let (scene, grid) = (&mut self.scene, &self.body.grid);
            return contained(|| frame::compose(grid, scene, edge, &mut |id| deck.card(id), now));
        };
        let mut grid = held.clone();
        let (rows, cols) = (grid.rows, usize::from(grid.cols));
        let over = self.over.min(rows);
        let top = self.held_top(held);
        let mut cells = self.body.memory.above(top, over);
        cells.extend_from_slice(held.cells.get(..usize::from(rows - over) * cols)?);
        short::expand(&mut cells, cols);
        self.top = top;
        grid.cells = cells;
        grid.cursor.shown = false;
        let scene = &self.scene;
        let mut shown = contained(|| {
            frame::place(&grid, edge, &mut |id| deck.card(id), &mut |b| {
                scene.show_moved(b, over, now)
            })
        })?;
        (shown.held, shown.next) = (frame.held, frame.next);
        Some(shown)
    }

    /// The memory's number of the line the held screen's top row is: where
    /// the most of its rows with text are the agent's lines in order, kept
    /// or on its screen, the nearest its screen's top of those; that top
    /// when none is.
    fn held_top(&self, held: &Grid) -> u64 {
        let cols = usize::from(held.cols);
        let key = |row: &[Cell]| {
            if row.iter().all(|c| c.text.is_blank()) {
                return None;
            }
            let mut hash = DefaultHasher::new();
            for c in row {
                c.text.as_str().hash(&mut hash);
            }
            Some(hash.finish())
        };
        let live = self.body.memory.lines();
        let back = held.rows.saturating_mul(2);
        let from = live.saturating_sub(u64::from(back));
        let back = u16::try_from(live - from).unwrap_or(back);
        let mut cells = self.body.memory.above(live, back);
        short::expand(&mut cells, cols);
        let mut lines: Vec<Option<u64>> = cells.chunks(cols).map(key).collect();
        lines.extend((0..self.body.grid.rows).map(|y| key(self.body.grid.row(y))));
        let rows: Vec<Option<u64>> = (0..held.rows).map(|y| key(held.row(y))).collect();
        let mut best = (0, 0, live);
        for (start, n) in (from..).take(lines.len()).enumerate() {
            let alike = rows.iter().enumerate();
            let alike = alike.filter(|(y, k)| k.is_some() && lines.get(start + y) == Some(*k));
            let near = u64::MAX - n.abs_diff(live);
            let score = (alike.count(), near, n);
            if (score.0, score.1) > (best.0, best.1) {
                best = score;
            }
        }
        if best.0 == 0 { live } else { best.2 }
    }

    /// The cards the last frame shows, each once, with the columns and rows
    /// it shows them at: what a picture drawn anew is drawn for.
    #[must_use]
    pub fn wanted(&self) -> Vec<(CardId, u16, u16)> {
        let mut out: Vec<(CardId, u16, u16)> = Vec::new();
        for b in self.shown.iter().flat_map(|f| f.bands.iter().rev()) {
            if !out.iter().any(|(card, _, _)| *card == b.card) {
                out.push((b.card, b.card_cols, b.card_rows));
            }
        }
        out
    }

    /// The last frame, for checks and replays.
    #[must_use]
    pub fn shown(&self) -> Option<&Frame> {
        self.shown.as_ref()
    }

    /// How many lines are kept above the main screen, for checks.
    #[must_use]
    pub fn kept_lines(&self) -> usize {
        self.body.memory.kept()
    }

    /// How many lines have left the main screen since it began, for checks.
    #[must_use]
    pub fn lines_left(&self) -> u64 {
        self.body.memory.lines()
    }

    /// Attributes the memory terminal cannot hold, with how often each was
    /// asked for.
    #[must_use]
    pub fn lost(&self) -> &std::collections::BTreeMap<&'static str, u64> {
        &self.body.memory.lost
    }

    /// The screen size modelled.
    #[must_use]
    pub fn size(&self) -> (u16, u16) {
        self.body.size
    }

    /// Gives the terminal back: every mode undone, every picture freed, and
    /// the agent's main screen printed once, marker text blank, but for the
    /// rows a stop printed that stand as they were. Nothing the second time.
    /// All in one synchronized update: a terminal that reads it in pieces
    /// shows the last frame until the print is whole, never a print half
    /// done, such as a lone rule of the agent's input box.
    pub fn leave(&mut self) -> Vec<u8> {
        if std::mem::replace(&mut self.left, true) {
            return Vec::new();
        }
        let mut out = b"\x1b[?2026h".to_vec();
        out.extend(self.let_go());
        out.extend_from_slice(mirror::give_back());
        let memory = &mut self.body.memory;
        let size = self.body.size;
        let done = &self.body.printed;
        let tail = contained(|| {
            let (first, lines) = memory.numbered_tail(size.0);
            let mut notice = false;
            let mut kept: Vec<Vec<Cell>> = (first..)
                .zip(lines)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .filter(|(n, row)| {
                    let stands = done.iter().any(|(m, was)| m == n && was == row);
                    let text = row.iter().any(|c| !c.text.is_blank());
                    notice = stands && (text || notice);
                    !notice
                })
                .map(|(_, row)| row)
                .collect();
            kept.reverse();
            printed(&kept, size.1)
        });
        out.extend(tail.unwrap_or_default());
        out.extend_from_slice(b"\x1b[?2026l");
        out
    }

    /// Gives the terminal back for a while: the agent has stopped itself.
    /// The agent sets its modes again when it goes on, so none are kept.
    /// What it wrote on its main screen below its last frame, its word on
    /// how to come back, is printed there as it wrote it, blank rows
    /// included, marker text blank; a full-screen agent that writes no text
    /// there prints nothing (ADR-200).
    pub fn suspend(&mut self) -> Vec<u8> {
        if self.left {
            return Vec::new();
        }
        self.scene.suspend();
        // A frame kept back that shows held lines is not written after the
        // stop: the first frame after `fg` shows them, before any key goes.
        if self.kept.is_some() && self.reveal == Reveal::Shows {
            self.reveal = Reveal::Owes;
        }
        let mut out = self.let_go();
        out.extend_from_slice(mirror::give_back());
        self.body.settle();
        if let Some(after) = self.body.after {
            let memory = &mut self.body.memory;
            let (rows, cols) = self.body.size;
            let words = contained(|| {
                let (first, lines) = memory.since(after, rows);
                let words = printed(&lines, cols);
                (words, (first..).zip(lines).collect::<Vec<_>>())
            });
            if let Some((words, lines)) = words.filter(|(words, _)| !words.is_empty()) {
                out.extend(words);
                self.body.printed.extend(lines);
            }
            // Printed once: a second stop with no frame between prints only
            // what came after this one.
            self.body.after = Some(self.body.memory.end());
        }
        out
    }

    /// Takes the terminal again after [`Pipe::suspend`]: the next frame is
    /// drawn whole, its pictures sent again.
    pub fn resume(&mut self) -> Vec<u8> {
        if self.left {
            return Vec::new();
        }
        self.encoder.reset();
        self.body.read();
        self.enter()
    }

    /// Clears the screen for another writer, which goes on with the modes
    /// as they are: the pictures are freed, and an agent on its main screen
    /// is back on the terminal's. Nothing is written after it.
    pub fn hand_over(&mut self) -> Vec<u8> {
        if std::mem::replace(&mut self.left, true) {
            return Vec::new();
        }
        let mut out = Vec::new();
        out.extend(self.router.ledger.own_mouse(false));
        out.extend_from_slice(b"\x1b[m");
        self.sink_leave(&mut out);
        out.extend_from_slice(b"\x1b[?7h\x1b[?25h\x1b[H\x1b[2J");
        if !self.body.grid.alternate {
            out.extend_from_slice(b"\x1b[23;0t\x1b[?1049l");
        }
        out
    }

    fn let_go(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let ledger = &mut self.router.ledger;
        out.extend(contained(|| mirror::leave(ledger)).unwrap_or_else(|| mirror::RESTORE.to_vec()));
        self.sink_leave(&mut out);
        out
    }

    fn sink_leave(&mut self, out: &mut Vec<u8>) {
        // What was not sent yet is not sent after the rest was deleted.
        self.kept = None;
        self.uploads.clear();
        self.encoder.layer().leave(out);
        self.encoder.buttons().leave(out);
        let sink = &mut self.sink;
        let _ = contained(|| sink.leave(out));
    }
}

/// `frame`'s bytes after `gone`, the deletes of replaced pictures, so that a
/// slow terminal reads them first: at the start of a light frame's update;
/// before a heavy frame, or with nothing else to write, in an update of their
/// own, which the terminal shows before it reads the frame's pictures.
fn first(gone: Vec<u8>, frame: Vec<u8>) -> Vec<u8> {
    const BEGIN: &[u8] = b"\x1b[?2026h";
    const END: &[u8] = b"\x1b[?2026l";
    if gone.is_empty() {
        return frame;
    }
    let heavy = frame.len() >= HEAVY;
    let mut out = Vec::with_capacity(gone.len() + frame.len() + 16);
    out.extend_from_slice(BEGIN);
    out.extend(gone);
    match frame.strip_prefix(BEGIN) {
        Some(rest) if !heavy => out.extend_from_slice(rest),
        _ => {
            out.extend_from_slice(END);
            out.extend(frame);
        }
    }
    out
}

/// Main-screen rows, as [`Memory::tail`] gives them, as plain lines, marker
/// text blank. The agent's own blank lines stay; a card's rows at the end do
/// not.
fn printed(lines: &[Vec<Cell>], cols: u16) -> Vec<u8> {
    if lines.is_empty() {
        return Vec::new();
    }
    let rows = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let mut grid = Grid::blank(rows, cols);
    let w = usize::from(cols);
    for (row, line) in grid.cells.chunks_mut(w).zip(lines) {
        for (cell, from) in row.iter_mut().zip(line) {
            *cell = *from;
        }
    }
    let frame = frame::place(&grid, cols, &mut |_| None, &mut |_| Show::Blank);
    let mut rows: Vec<Vec<Cell>> = frame.cells.chunks(w).map(<[Cell]>::to_vec).collect();
    let blank = |row: &[Cell]| row.iter().all(|c| c.text.is_blank());
    while rows
        .last()
        .zip(lines.get(rows.len().saturating_sub(1)))
        .is_some_and(|(shown, drawn)| blank(shown) && !blank(drawn))
    {
        rows.pop();
    }
    if rows.iter().all(|row| blank(row)) {
        return Vec::new();
    }
    Encoder::lines(&rows)
}

fn scrolled(up: u32) -> String {
    let lines = if up == 1 { "line" } else { "lines" };
    format!("{up} {lines} up · any key returns")
}

/// Puts `text` on the frame's last row, dim, over what is there.
fn say(frame: &mut Frame, text: &str) {
    let (rows, cols) = (frame.rows, usize::from(frame.cols));
    let Some(last) = rows.checked_sub(1) else {
        return;
    };
    let at = usize::from(last) * cols;
    let Some(row) = frame.cells.get_mut(at..at + cols) else {
        return;
    };
    row.fill(Cell::blank(Colour::Default));
    for (cell, c) in row.iter_mut().zip(text.chars()) {
        if c != ' ' {
            cell.text = Text::new(c.encode_utf8(&mut [0; 4]));
        }
        cell.style = Style {
            attrs: super::types::DIM,
            ..Style::default()
        };
    }
    frame.bands.retain_mut(|band| {
        band.rows = band.rows.min(last.saturating_sub(band.row));
        band.rows > 0
    });
}

#[cfg(test)]
#[path = "pipe_tests.rs"]
mod tests;
