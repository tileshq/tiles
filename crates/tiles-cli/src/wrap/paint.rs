//! The wrapper's paint step: the harness's bytes in, the bytes for the real
//! terminal out. Pure, so every route is tested byte for byte.
//!
//! A [`vt100`] screen follows everything the harness draws. After each chunk
//! that ends at ground state, the painter finds the placeholder blocks on
//! screen ([`tiles_term::block`]) and draws each card over its rows by the
//! route [`tiles_term::detect`] chose, then puts the harness's cursor and
//! drawing attributes back. The prototype's rules hold:
//!
//! - nothing is painted inside an escape sequence or a UTF-8 character; a
//!   read that ends inside one is painted at its last ground point;
//! - a card counts as whole only once every row of its block has been on
//!   screen, across paints, so a block taller than a harness's own
//!   scrolling viewport (`OpenCode` scrolls under its tab bar, never
//!   reaching screen row 0) still draws its visible part; one copy per
//!   card is drawn (folded tool results and previews show partial copies);
//! - on the sixel route a block still being typed shows its typed rows
//!   from its first row, a picture of them sent again as each row arrives,
//!   and no picture reaches the screen's last row, so a token there stays
//!   blanked until it scrolls up; the cells its picture leaves get the
//!   harness's text back, as on pre-cut; after a resize of the main screen,
//!   which may push rows into the terminal's scrollback or pull them back,
//!   it paints from the harness's cursor until the harness puts it on a row
//!   by number, while the alternate screen, with no scrollback, paints by
//!   row number as before;
//! - a whole card whose block shows only its first or last row (the rest
//!   off the screen or the harness's viewport) still draws that row;
//! - pre-cut: the card shows from its block's first row, never waiting for
//!   room on screen or holding back while moving; when the block has room on
//!   screen and no pinned harness footer stands in the way, the whole card
//!   goes up at once over the rows the block will take and the rows not typed
//!   yet are blanked and given back once the card leaves them (ADR-044). When
//!   the block has no room on screen for all its rows (typed at the foot or
//!   taller than the screen), or when a pinned footer sits inside its untyped
//!   rows, the card stops above the footer or non-blank lines under it and
//!   grows with its typed rows, paced at most once a tick; a block that stops
//!   being typed is cut to its typed rows and gives the rows under them back;
//! - placeholders without early placement (Ghostty, `iTerm2`, multiplexers;
//!   early placement is decided by the terminal alone, not `TILES_MOTION`): a
//!   block still being typed draws placeholder cells for its typed rows from
//!   its first row, so no typed row stands blank while the model types;
//! - in kitty ([`Painter::with_motion`]) the whole card shows as soon as the
//!   block's first row does: harnesses type a block a row at a time
//!   (`OpenCode` took about 1.3 s for 23 rows), so the card is placed over
//!   the rows the block will take, on an opaque backing in the
//!   conversation's colour, until the block is whole and its entrance has
//!   played;
//! - in kitty a card drawn again under its id (`tiles theme`, ADR-021) is
//!   sent again under its image id with its virtual placement, so every
//!   placeholder copy on screen and in scrollback shows the new picture with
//!   no new placement;
//! - in kitty the entrance is one kitty animation, sent ahead as soon as the
//!   card is in the cache: the settled card is its first frame (what shows
//!   if the animation never runs), the entrance frames from the first
//!   visible one follow (frame 0, the card at no opacity, is never sent),
//!   then the settled card again; from the card's first showing the wrapper
//!   shows the frame for the time passed, `floor(elapsed / frame_ms)` with
//!   the clock started a frame early so the first is visible, skipping any
//!   a late tick missed, and stops on the last frame once the entrance's
//!   time is up (ADR-030);
//! - pre-cut: the entrance's frames from the first visible one go to the
//!   terminal ahead as an image a card row each; from the card's first
//!   showing each paint places the frame for the time passed over the one
//!   before, then the crisp card takes over. A card placed again, moved or
//!   cut, shows its current frame or the settled card, never the entrance from
//!   the start; a moved card whose current frame is too large to send
//!   again in a tick shows the next frame sent ahead, ahead of its turn;
//! - pre-cut: no paint cuts a picture. A card's rows, and each entrance
//!   frame's, are decoded, cut a PNG a row and encoded once on the cutter's
//!   thread ([`super::cutter`]), asked for as soon as the card is in the
//!   cache; a moved, scrolled or cut card places a run of the rows made. A
//!   card typed before its rows are made is placed at the first paint or
//!   tick once they are, about a tick later; its rows stand blanked
//!   meanwhile, and an entrance's clock stands while its frame is cut. Rows
//!   of a card gone or drawn again since they were asked for are never
//!   placed (ADR-162, ADR-161);
//! - token text that is not drawn over, or is half typed, is blanked, as is
//!   the end of a token its card is too narrow to cover, and so is a code
//!   fence line (```` ```tiles ````, ```` ``` ````) on the row
//!   right above a block's first row or right below its last; any other
//!   text stays. A row the harness writes is blanked and drawn again even
//!   when its text is unchanged: `OpenCode` draws its whole screen again
//!   after a resize, which wrote every token back over its blank;
//! - blanks and card cells sit on the background of the cell beside the
//!   block, else on the conversation's, remembered from the last screen
//!   mostly painted in a colour of its own, not the terminal's default:
//!   `OpenCode` paints its conversation near-black but leaves a fenced
//!   block on the default, so default cells showed each card in a lighter
//!   box, and a block typed from column 0 flashed;
//! - the harness's bytes written outside an update of its own go in the
//!   paint's synchronized update, so a typed token never shows before its
//!   blank;
//! - pre-cut: a card goes up one picture a card row, a partly visible card
//!   as new pictures of its visible rows, and a moved card is placed under
//!   new image ids, above the old ones, since Warp ignores crop rectangles
//!   and keeps old copies; a replaced row a body row of the card's new
//!   picture overlaps is deleted in the first paint or tick a tick later,
//!   never in the update that places its cover, since Warp then showed no
//!   card until it had decoded the new one (ADR-126), and every other
//!   replaced row, which would show over the harness's text, in that update
//!   (ADR-161); the cells a card's pictures
//!   leave get the harness's text back, since `OpenCode` leaves a cell it
//!   thinks unchanged as the blank it got; a whole card in several strips
//!   goes up again as one; each
//!   session numbers its pictures from an id of its own, since Warp keeps
//!   an earlier session's pictures by id in the same tab;
//! - when the screen loses rows, as when a split opens below, the terminal
//!   keeps the rows it chooses (Ghostty those at the foot, so the cursor
//!   stays on its text) and the screen model those at the top. On the
//!   alternate screen, off the pre-cut route, where a card is cells that
//!   move with the text, the model then forgets every row a paint has had,
//!   and a card is drawn again only where the harness writes its block
//!   after the resize: a paint between the resize and `OpenCode`'s redraw
//!   drew a second card in Ghostty where the first used to be. Only the
//!   alternate screen forgets: an inline harness does not write its rows
//!   again, so a card whose picture comes after the resize is still drawn
//!   from them. On the main screen the model instead pushes rows off its
//!   top as the terminal does: with placeholders as Ghostty and kitty do
//!   (blank foot rows first, then rows off the top), beside the harness's
//!   parser so a resize inside a sequence still pushes, and a paint after
//!   the resize draws the card where the terminal moved its block, not a
//!   second copy on the block's old rows; a grow with the cursor on the
//!   last row pulls those rows back in Ghostty, as it does from its
//!   scrollback ([`Painter::with_pull`]); on the sixel route every row
//!   lost up to the cursor's;
//! - placeholders: when the terminal changes width, Ghostty and kitty
//!   rewrap the main screen's rows, on screen and in the scrollback, and
//!   the model, which keeps them where they stood, forgets every card's
//!   rows there, so a card is drawn again only where the harness writes
//!   its block again. A card whose picture is still to come when the
//!   width changes, the harness on the main screen or the alternate one,
//!   is so not drawn until the harness writes its block again; a change
//!   of rows only still draws it, once and whole. When it narrows past a
//!   card drawn there, as when a split opens beside it, the card's rows
//!   each go on under themselves, and the painter deletes its picture, so
//!   the strips stand empty, and the card's place stays blank, after a
//!   widening back too, as when the split closes, until the harness
//!   writes its block again, which sends it again, settled, under a new
//!   image id. A block written into a pane narrower than its card draws
//!   the card's left part as wide as the pane, its first row on the last
//!   row its wrapped title goes on to, so the title shows on one row, cut
//!   at the edge; at the next change of width, as when the split closes,
//!   that cut card's picture goes too (ADR-193). The alternate screen
//!   keeps its cards;
//! - a harness that erases its whole screen (`CSI 2J`), as Claude Code does
//!   at a resize, takes the pictures on it away with its text (the kitty
//!   graphics protocol has the clear take every image off): each early card
//!   and each pre-cut card is placed again by the first paint that finds its
//!   block back on screen, and one whose block does not come back goes as
//!   before;
//! - while the harness holds a synchronized update, the paint waits for the
//!   update's end and goes in just before it, so it never reads a frame the
//!   harness has half drawn; otherwise it is wrapped in synchronized output;
//! - sixel: after a taller resize of the main screen the terminal may pull
//!   rows back from its scrollback (foot and `XTerm` do, as many as the rows
//!   gained, foot more when blank rows stand under the cursor), moving its
//!   text and cursor down together while the model adds rows at the foot,
//!   and after a shorter one it pushes rows off its top (foot every row
//!   lost, `XTerm` enough to keep the cursor), which the model pushes too,
//!   every row lost up to its cursor's row; so after any resize, until the
//!   harness puts its cursor on a row of the main screen by number, every
//!   paint of the main screen moves from the harness's cursor, saved and
//!   restored around it, writes no row under the lowest that cursor has
//!   stood on, and paints nothing while the harness holds a cursor saved;
//!   once it does, the model forgets the rows written before, which the
//!   terminal keeps as it shows them; the alternate screen, with no
//!   scrollback, neither ends this nor paints under it;
//! - a panic inside the screen model (`vt100` has some on narrowing resizes
//!   and one-row screens) never reaches the harness: the painter stops
//!   drawing and passes every later byte through unchanged, adding only the
//!   deletes for pictures already placed once the stream is at ground.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::{Arc, Once};
use std::time::Duration;

use tiles_term::block::{self, Token};
#[cfg(feature = "compose")]
use tiles_term::compose::types::{Source, Work};
use tiles_term::detect::Route;
use tiles_term::image::Rgba;
use tiles_term::{kitty, sixel};

use super::cutter::Cutter;
use super::escape::Tracker;

/// The string terminator, `ESC \`: ends a string the harness cut short,
/// and at ground does nothing.
const ST: &[u8] = b"\x1b\\";

/// A card the painter can draw.
#[derive(Debug, Clone)]
pub struct CardInfo {
    /// Columns the card covers.
    pub cols: u16,
    /// Rows the card covers.
    pub rows: u16,
    /// The whole card as PNG.
    pub png: Arc<Vec<u8>>,
    /// The PNG's size in pixels: width, height.
    pub size_px: (u32, u32),
    /// Entrance frames in the cache beside it ([`Pictures::frames`]).
    pub frames: u16,
    /// Milliseconds from one entrance frame to the next.
    pub frame_ms: u16,
}

/// Pre-cut: a part of a card's picture to cut out on the cutter's thread
/// ([`super::cutter`]): rows `first` (from 0) to `first + count` of card
/// `id`, of its crisp picture or of its entrance frame `frame`, as one PNG
/// a row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cut {
    pub id: String,
    pub frame: Option<u16>,
    pub first: u16,
    pub count: u16,
}

/// The work of a [`Cut`], for the cutter's thread: its PNGs, one a row,
/// `None` when the picture cannot be had.
pub type CutWork = Box<dyn FnOnce() -> Option<Vec<Vec<u8>>> + Send>;

/// Where the painter gets cards.
pub trait Pictures {
    /// Card `id`, if it was made on this machine.
    fn card(&mut self, id: &str) -> Option<CardInfo>;
    /// Rows `first` to `first + count` (card rows, from 0) of card `id` as
    /// pixels.
    fn band(&mut self, id: &str, first: u16, count: u16) -> Option<Rgba>;
    /// [`Pictures::band`] as PNG.
    fn band_png(&mut self, id: &str, first: u16, count: u16) -> Option<Vec<u8>>;
    /// Card `id`'s entrance frames as PNG, in order; empty when any is
    /// missing.
    fn frames(&mut self, id: &str) -> Vec<Vec<u8>>;
    /// Rows `first` to `first + count` (card rows, from 0) of card `id`'s
    /// entrance frame `n` as PNG: the frame's own file when that is all of
    /// it.
    fn frame_band_png(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>>;
    /// [`Pictures::band`] for another thread to have: what is cheap had
    /// now, the reading and decoding left to whoever calls it (ADR-144).
    /// Here all had now.
    #[cfg(feature = "compose")]
    fn band_source(&mut self, id: &str, first: u16, count: u16) -> Option<Source> {
        let band = self.band(id, first, count)?;
        Some(Box::new(move || Some(band)))
    }
    /// [`Pictures::frame_band_png`]'s pixels as [`Pictures::band_source`]
    /// has the card's. Here the PNG had now.
    #[cfg(feature = "compose")]
    fn frame_source(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Source> {
        let png = self.frame_band_png(id, n, first, count)?;
        Some(Box::new(move || crate::wrap::pictures::decode(&png)))
    }
    /// [`Pictures::band_png`], or of entrance frame `frame`
    /// [`Pictures::frame_band_png`], for another thread to make, the same
    /// bytes: what is cheap had now, the reading, decoding, cutting and
    /// encoding left to the work (ADR-199). Here all had now.
    #[cfg(feature = "compose")]
    fn png_work(&mut self, id: &str, frame: Option<u16>, first: u16, count: u16) -> Option<Work> {
        let png = match frame {
            Some(n) => self.frame_band_png(id, n, first, count),
            None => self.band_png(id, first, count),
        }?;
        Some(Box::new(move || Some(png)))
    }
    /// `cut` for the cutter's thread to make: what is cheap had now (which
    /// file, which rows), the reading, decoding, cutting and encoding left
    /// to the work. Here all had now, through [`Pictures::band_png`] and
    /// [`Pictures::frame_band_png`].
    fn cut_work(&mut self, cut: &Cut) -> Option<CutWork> {
        let pngs = (cut.first..cut.first.saturating_add(cut.count))
            .map(|row| match cut.frame {
                Some(n) => self.frame_band_png(&cut.id, n, row, 1),
                None => self.band_png(&cut.id, row, 1),
            })
            .collect::<Option<Vec<_>>>();
        Some(Box::new(move || pngs))
    }
    /// A flat picture `w` by `h` pixels in one colour, as PNG.
    fn flat_png(&mut self, w: u32, h: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>>;
    /// Cards that arrived in the cache since the last call, so their
    /// pictures go to the terminal before their blocks are typed.
    fn fresh(&mut self) -> Vec<String>;
    /// Cards [`Pictures::fresh`] listed before whose picture has been drawn
    /// again under the same id since, such as in a new theme.
    fn redrawn(&mut self) -> Vec<String>;
}

/// Where a card's entrance stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Play {
    /// Sent, not shown yet.
    Ready,
    /// Its first visible frame shown; its clock waits for the harness to
    /// end its synchronized update, since kitty shows nothing new until
    /// then and the frames of that time would never be seen.
    Waiting(Duration),
    /// Running since then.
    Playing(Duration),
    /// Stopped on the settled card.
    Done,
}

/// A card's entrance, as kitty holds it: an image of its own beside the
/// settled card, drawn at half the card's resolution so it reaches the
/// terminal fast, and deleted once played.
#[derive(Debug, Clone, Copy)]
struct Entrance {
    /// Its image id.
    image: u32,
    /// Its pixel size.
    size_px: (u32, u32),
    /// Kitty's frame count: the settled card, the entrance from its first
    /// visible frame, the settled card.
    last: u32,
    /// Milliseconds from one entrance frame to the next.
    frame_ms: u32,
    /// The frame kitty shows, from 1.
    shown: u32,
    state: Play,
    /// When it was queued, from which it waits for its card to show
    /// [`AHEAD_WAIT`] at most.
    queued: Duration,
}

impl Entrance {
    /// How long the run takes, from the entrance's first frame, the card at
    /// no opacity, to the last, the settled card.
    fn length(&self) -> Duration {
        Duration::from_millis(u64::from(self.last.saturating_sub(1)) * u64::from(self.frame_ms))
    }

    /// The frame to show `elapsed` into the run: entrance frame
    /// `floor(elapsed / frame_ms)`, which is kitty's frame one higher, the
    /// settled card being kitty's first and entrance frame 0 never sent, up
    /// to the last.
    fn frame_at(&self, elapsed: Duration) -> u32 {
        let step = elapsed.as_millis() / u128::from(self.frame_ms.max(1));
        u32::try_from(step)
            .unwrap_or(u32::MAX)
            .saturating_add(1)
            .min(self.last)
    }
}

/// Where a card placed early sits, and what of it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    /// First screen row.
    row: u16,
    /// First column.
    col: u16,
    /// Rows covered.
    rows: u16,
    /// Top of the part shown, in the picture's pixels.
    crop_y: u32,
    /// Height of the part shown, in the picture's pixels.
    crop_h: u32,
    /// The backing's colour; no backing when unknown.
    color: Option<(u8, u8, u8)>,
}

/// A card placed early, over the rows its block will take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Early {
    at: Spot,
    /// The backing's image id.
    mask: u32,
    /// The image placed: the entrance's, or the settled card's when the
    /// entrance had not reached the terminal yet.
    image: u32,
}

/// A copy of a block on screen: each member's block row and screen row,
/// keyed by card id, first screen row and column.
type Copies = HashMap<(String, i32, usize), Vec<(u16, u16)>>;

/// Pre-cut: an entrance frame placed: the frame it shows, from 1, its
/// image ids, a row each, and its bytes.
type FramePlaced = (u16, Vec<u32>, Vec<u8>);

/// A kitty command waiting in the outbox: its bytes, or how to make them
/// once it is next to go, so a queued entrance is encoded a command at a
/// time, as the tick's budget sends it, never all in the tick that queues
/// it.
enum Queued {
    Made(Vec<u8>),
    Later(Box<dyn FnOnce() -> Vec<u8>>),
}

impl Queued {
    /// The command's bytes, made now if not yet.
    fn bytes(&mut self) -> &mut Vec<u8> {
        if let Self::Later(_) = self {
            let Self::Later(make) = std::mem::replace(self, Self::Made(Vec::new())) else {
                unreachable!()
            };
            *self = Self::Made(make());
        }
        match self {
            Self::Made(bytes) => bytes,
            Self::Later(_) => unreachable!(),
        }
    }
}

/// Pre-cut: a cut the cutter made, with its PNGs.
type Made = (Cut, Rc<Vec<Vec<u8>>>);

/// Pre-cut: most cuts kept for one card, the newest.
const MADE_PER_CARD: usize = 64;
/// Pre-cut: most cards whose cuts are kept; past it those of cards not on
/// screen go.
const MADE_CARDS: usize = 16;

/// Placement id of a card placed early; the backing is placement 1.
const EARLY_PLACEMENT: u32 = 2;
/// Longest the run waits for the harness's synchronized update to end.
const SYNC_WAIT: Duration = Duration::from_secs(1);
/// Most bytes of entrance frames written to the terminal per tick: kitty
/// took in about a megabyte a second on the 2017 Mac, and a larger write
/// held the harness's own output back while it drained.
const SEND_BUDGET: usize = 64 * 1024;
/// How often the painter's clock moves on without output from the harness:
/// an entrance's frame for the time passed goes up this often while it
/// plays, and a pre-cut card still being typed that moved is placed again
/// at most this often.
pub(super) const TICK: Duration = Duration::from_millis(50);
/// Pre-cut: how long a block still being typed may go without a new row
/// before its card stops reaching past its typed rows: a reply the user
/// interrupted, or a stream the network dropped, leaves a block that never
/// grows again under the harness's next lines.
const STALL: Duration = Duration::from_millis(1500);
/// Longest an entrance sent ahead waits for its card to show before it is
/// dropped, as kitty keeps the data of every image deleted meanwhile
/// ([`Painter::delete_image`]).
const AHEAD_WAIT: Duration = Duration::from_secs(10);

/// When an entrance first shown at `now` began, so that its first frame on
/// screen is its second, the first visible one: the frame at 0 ms is the
/// card at no opacity, and showing it left a tick with nothing where the
/// block had been blanked.
fn one_frame_in(now: Duration, frame_ms: u32) -> Duration {
    now.saturating_sub(Duration::from_millis(u64::from(frame_ms)))
}

/// One block copy on screen: card rows from `lo` to `hi`, the first at screen
/// row `y`, typed down to card row `typed`. On the pre-cut route a block
/// still being typed reaches past its typed rows to the rows it will take
/// on screen; everywhere else `typed` is `hi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Copy {
    y: u16,
    col: u16,
    lo: u16,
    hi: u16,
    typed: u16,
}

impl Copy {
    /// The screen rows of its card rows `lo` to `typed`, the ones its
    /// block has typed.
    fn typed_rows(&self) -> std::ops::Range<u16> {
        self.y..self.y + (self.typed.min(self.hi).saturating_sub(self.lo) + 1)
    }
}

/// Pre-cut: how far a block still being typed has got ([`Painter::growing`]).
#[derive(Debug, Clone, Copy)]
struct Typing {
    /// Its last block row typed.
    typed: u16,
    /// When that row was first seen.
    since: Duration,
    /// Whether its card has stopped reaching past its typed rows.
    stopped: bool,
    /// Whether the block started without room on screen for all its rows, so
    /// it stops before any non-blank line under its typed rows until whole.
    foot: bool,
    /// Whether the block started with room and no pinned footer in its way,
    /// so a floating editor pushed down to the foot does not shrink it later.
    unpinned: bool,
}

/// Pictures on the pre-cut route placed in one draw: card rows `lo` to
/// `hi`, the first at screen row `y`, `width` columns from `col`, one
/// picture a card row, each under an image id of its own, so that a row
/// can go while the others stay (ADR-161). A card on screen is one strip,
/// or several stacked in order down the card while its block is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Strip {
    y: u16,
    col: u16,
    lo: u16,
    hi: u16,
    width: u16,
    /// The image id of each of its rows, from `lo` down; with `whole`, the
    /// one id of the picture of all of them.
    images: Vec<u32>,
    /// Where the screen's lines stood when it went up.
    stamp: Stamp,
    /// The entrance frame it shows; `None` for the crisp card.
    frame: Option<u16>,
    /// One picture of the whole card, placed before its rows were made
    /// ([`Painter::whole_picture`]).
    whole: bool,
}

/// Pre-cut: a card's entrance, each frame a picture a card row, sent ahead.
#[derive(Debug, Clone)]
struct Reel {
    /// Each entrance frame's image ids, one a card row from its first, from
    /// frame 1, the first visible one, in order; frame 0, the card at no
    /// opacity, is never sent, and the crisp card follows the last. Empty
    /// for a frame not sent ahead.
    images: Vec<Vec<u32>>,
    /// Frames in the terminal, from the first.
    sent: usize,
    /// Frames placed once: none is placed twice, since Warp keeps the old
    /// copy of a picture placed again.
    used: Vec<bool>,
    /// The furthest frame placed, from 1: a moved card can show a frame
    /// ahead of its turn ([`Painter::frame_picture`]), and the entrance
    /// never steps back from it.
    reached: u16,
    frame_ms: u32,
    /// When the card first showed, which the frame on screen is timed from.
    since: Option<Duration>,
    /// When its frames were queued, from which they wait for the card to
    /// show [`AHEAD_WAIT`] at most.
    queued: Duration,
    /// Since when the frame on screen has waited for its cut
    /// ([`Painter::hold_reel`]): the entrance's clock stands meanwhile.
    held: Option<Duration>,
}

impl Reel {
    /// The entrance frame `elapsed` after the card first showed, never
    /// before the furthest placed, `None` once the entrance is over.
    fn frame_at(&self, elapsed: Duration) -> Option<u16> {
        let step = elapsed.as_millis() / u128::from(self.frame_ms.max(1));
        usize::try_from(step)
            .ok()
            .filter(|i| (1..=self.images.len()).contains(i))
            .and_then(|i| u16::try_from(i).ok())
            .map(|f| f.max(self.reached))
    }

    /// Whether a frame of it sent ahead is in the terminal, never placed.
    fn waits(&self) -> bool {
        self.images[..self.sent.min(self.images.len())]
            .iter()
            .zip(&self.used)
            .any(|(frame, used)| !used && !frame.is_empty())
    }

    /// Whether the entrance is over at `now`: never while a frame waits
    /// for its cut.
    fn over(&self, now: Duration) -> bool {
        self.since.is_some_and(|since| {
            self.frame_at(self.held.unwrap_or(now).saturating_sub(since))
                .is_none()
        })
    }
}

/// What a byte of the harness's did to the screen's lines
/// ([`Painter::scroll_from`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scroll {
    /// A line feed, an index or a next line: a scroll up a line where the
    /// cursor stands on the bottom margin.
    Feed,
    /// A reverse index: a scroll down where the cursor stands on the top
    /// margin.
    Reverse,
    /// `CSI n S`.
    Up(u16),
    /// `CSI n T`.
    Down(u16),
    /// `CSI n L`: lines inserted at the cursor.
    Insert(u16),
    /// `CSI n M`: lines deleted at the cursor.
    Delete(u16),
    /// `CSI t ; b r`, the margins, from 1; none for the screen's edge.
    Margins(Option<u16>, Option<u16>),
    /// `ESC c`.
    Reset,
    /// `CSI 2 J`: the whole screen erased, which a terminal may move to its
    /// scrollback.
    Erased,
    /// `CSI 3 J`: the scrollback erased.
    ScrollbackErased,
}

/// Pre-cut: where the screen's lines stood when a picture went up: the
/// lines the whole screen had scrolled up by, which take every picture up
/// with their text, and how many other moves of lines there had been
/// ([`Painter::moves`]), each followed from there ([`Painter::now_at`]).
type Stamp = (i64, u64);

/// Pre-cut: a move of the screen's lines other than a scroll of the whole
/// screen up, which takes the pictures on them along (ADR-194).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    /// Lines `top` to `bottom` moved up `up` lines, down when negative: a
    /// scroll inside the margins (a line feed at the bottom margin, a
    /// reverse index at the top one, `CSI S` or `T`), a reverse index or
    /// `CSI T` over the whole screen, or lines inserted or deleted from the
    /// cursor's to the bottom margin (`CSI L`, `M`). A picture's row on one
    /// of them goes with its text, and leaves the screen with it, as the
    /// kitty graphics protocol asks of a scroll and as a terminal that
    /// keeps a picture on its cells does for any move of lines (`WezTerm`,
    /// VS Code's xterm.js); one in the scrollback stays there.
    Lines { top: u16, bottom: u16, up: i32 },
    /// A reset (`ESC c`) cleared every picture on screen.
    Cleared,
    /// A move not followed: a resize, or text that may wrap past the last
    /// column and ends on the bottom margin. Where each picture up before
    /// it stands is not known.
    Unknown,
}

/// Pre-cut: the moves of lines kept ([`Painter::moves`]); a picture that
/// went up before the oldest kept stands where is not known.
const MOVES_KEPT: usize = 1024;

/// Pre-cut: where [`Painter::now_at`] puts a picture's row that a move took
/// off the screen for good: out of the margins it scrolled in, or cleared
/// by a reset. Far above the screen, so it is neither on screen nor under
/// any picture.
const GONE: i64 = -(1 << 40);

/// Pre-cut: a picture replaced on screen, deleted once its time comes: its
/// image id, when, and for a row of a card's picture, where it went up, so
/// that a later move can take it away sooner where nothing of its card
/// covers it any more (ADR-161).
#[derive(Debug, Clone)]
struct Doomed {
    image: u32,
    due: Duration,
    row: Option<DoomedRow>,
}

/// Pre-cut: where a row of a card's replaced picture went up
/// ([`Doomed`]).
#[derive(Debug, Clone)]
struct DoomedRow {
    card: String,
    /// The card row it shows, from 1.
    row: u16,
    y: u16,
    col: u16,
    width: u16,
    stamp: Stamp,
}

impl Strip {
    /// The screen row of the card's first row, above the screen when
    /// negative.
    fn top(&self) -> i32 {
        i32::from(self.y) - i32::from(self.lo) + 1
    }

    /// Each of its pictures: the screen row of its first row, its rows,
    /// and its image id.
    fn pictures(&self) -> Vec<(u16, u16, u32)> {
        if self.whole {
            let rows = self.hi - self.lo + 1;
            return self
                .images
                .iter()
                .map(|&image| (self.y, rows, image))
                .collect();
        }
        (self.y..)
            .zip(self.images.iter().map(|&image| (1, image)))
            .map(|(y, (n, image))| (y, n, image))
            .collect()
    }
}

/// A card drawn on screen on the placeholder or sixel route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    copy: Copy,
    image: u32,
    /// Columns covered, after any panel or text cut.
    width: u16,
    /// The card's full width in columns, for [`Painter::surround`].
    card_cols: u16,
}

/// One screen read: each row's characters and signature, the tokens on it,
/// and where a half-typed token starts.
struct Scan {
    cells: Vec<Vec<char>>,
    sigs: Vec<u64>,
    found: Vec<(u16, Token)>,
    partials: Vec<(u16, usize)>,
}

/// The paint state.
#[allow(clippy::struct_excessive_bools)] // Independent switches and facts, not a state machine.
pub struct Painter<P: Pictures> {
    parser: vt100::Parser,
    tracker: Tracker,
    /// Follows exactly the bytes the screen model reads, so
    /// [`Painter::follow`] can tell the harness's text from its sequences.
    reader: Tracker,
    /// Screen rows the harness has written text on since the last paint,
    /// whether or not the text changed: a harness drawing its whole screen
    /// again writes a row's tokens over its blanks with the row's text,
    /// and so the row's signature, unchanged.
    written: HashSet<u16>,
    route: Route,
    pictures: P,
    whole: HashSet<String>,
    /// The block rows of each card not yet whole that some copy has shown.
    seen: HashMap<String, HashSet<u16>>,
    placed: HashMap<String, Placed>,
    uploaded: HashSet<String>,
    /// The image id each card is sent and drawn under: the session's own.
    cards: kitty::CardImages,
    /// Placeholders: each image id copies of a card were drawn under on
    /// the main screen, with the card and the column past the right edge of
    /// its widest copy, or of the harness's text on its rows, whose cells
    /// the terminal rewraps when it narrows past it, the card's rows going
    /// apart ([`Painter::rewrap`]).
    wide: HashMap<u32, (String, u16)>,
    /// Placeholders: the image ids of [`Painter::wide`] a copy of which was
    /// drawn cut at the screen's right edge, narrower than its card, as in
    /// a pane a split opened beside it. At any change of width the
    /// terminal moves those cells, and the card is not the one a wider
    /// screen draws, so its picture goes ([`Painter::rewrap`]).
    edge_cut: HashSet<u32>,
    /// Placeholders: the terminal changed width, so Ghostty and kitty
    /// rewrapped the main screen's rows, which the model keeps where they
    /// stood. It forgets every card's rows there at its next ground point
    /// on it ([`Painter::forget_screen`]).
    rewrapped: bool,
    painted: HashMap<u16, u64>,
    /// The cells the last paint blanked: row, first column, length.
    blanked: Vec<(u16, u16, u16)>,
    next_image: u32,
    alternate: bool,
    broken: bool,
    /// Deletes owed until the stream is at ground: [`Painter::pass`] sends
    /// them, or the next paint or tick first.
    pending: Vec<u8>,
    motion: bool,
    default_bg: Option<(u8, u8, u8)>,
    /// Sixel: no pixel of a picture is left clear ([`Painter::with_sixel_fill`]).
    sixel_fill: bool,
    now: Duration,
    entrances: HashMap<String, Entrance>,
    early: HashMap<String, Early>,
    preload: Vec<String>,
    redrawn: Vec<String>,
    /// What happened when, under `TILES_TRACE`; `None` when off.
    trace: Option<Vec<String>>,
    /// The harness's side panel ([`crate::harness::Harness::side_panel`]).
    panel: Option<(u16, u16)>,
    /// Entrance frames waiting to go to the terminal, a kitty command each.
    outbox: std::collections::VecDeque<(String, Queued)>,
    /// Entrances whose frames are still in the outbox.
    sending: HashMap<String, Entrance>,
    /// Cards shown before their entrance reached the terminal: they stay
    /// settled, and their entrance is dropped.
    shown: HashSet<String>,
    /// Since when the harness has held its synchronized update, while the
    /// paint waits for it.
    sync_since: Option<Duration>,
    /// The conversation's background, from the last screen mostly painted
    /// in a colour of its own ([`screen_background`]): a blank with no
    /// painted cell beside it takes it, never the terminal's default.
    conversation: Option<vt100::Color>,
    /// Pre-cut: each card's strips on screen, a run of its rows each, a
    /// picture a row (ADR-161), in order down the card.
    strips: HashMap<String, Vec<Strip>>,
    /// Pre-cut: plays entrances ([`Painter::with_motion`]).
    precut: bool,
    /// Pre-cut: sends each entrance's frames ahead; otherwise each frame
    /// is sent as it is placed ([`Painter::with_frames_each_tick`]).
    ahead: bool,
    /// Pre-cut: each card's entrance.
    reels: HashMap<String, Reel>,
    /// Pre-cut: cuts the cutter made for each card, oldest first, a few at
    /// most ([`MADE_PER_CARD`]), sent again as they are when the card only
    /// moved.
    made: HashMap<String, Vec<Made>>,
    /// Pre-cut: the thread that makes every cut ([`super::cutter`]).
    cutter: Cutter,
    /// Pre-cut: the cuts asked of the cutter and not back yet, by ticket.
    asked: HashMap<u64, Cut>,
    /// Pre-cut: the tick in which each card still being typed was last
    /// placed again for a move; its next move waits for the next tick.
    replaced: HashMap<String, u128>,
    /// Pre-cut: a moved card waits for the tick to be placed again.
    deferred: bool,
    /// Pre-cut: bytes of cards placed again for a move since the last
    /// [`Painter::flush`], which they share [`SEND_BUDGET`] with.
    spent: usize,
    /// Pre-cut: pictures replaced on screen, each deleted once its time
    /// comes, a tick after its replacement went up: Warp shows nothing in
    /// place of a picture deleted in the update that places the new one
    /// until it has decoded the new one, 33 to 100 ms in a recording.
    doomed: Vec<Doomed>,
    /// Pre-cut: the stacking order of the next picture placed, so each
    /// draws over the one it replaces.
    next_z: i32,
    /// Pre-cut: how far each block still being typed has got, and each
    /// stalled block not yet whole, kept across a resize or a switch of
    /// screen so only a new row restarts its reach.
    typing: HashMap<String, Typing>,
    /// Pre-cut: cards whose pictures were on screen when the terminal
    /// changed size, when a reset cleared them, or when the harness
    /// cleared the screen ([`Painter::screen_cleared`]). They stay until the
    /// next paint places each again over them, wherever its block now is,
    /// since the terminal may have moved a picture with its text, or
    /// cleared it.
    resized: HashSet<String>,
    /// The alternate screen lost rows on a route that places cards by its
    /// cells: the terminal kept the rows it chose (Ghostty those at the
    /// foot, with the cursor), the screen model those at the top, so what
    /// the harness wrote before is no longer where the model has it. The
    /// model forgets it at its next ground point
    /// ([`Painter::forget_screen`]).
    forget: bool,
    /// Where the painter's own image ids wrap back to.
    first_image: u32,
    /// Sixel: the model's rows may stand above the terminal's, by a count
    /// the model cannot know: after a taller resize of the main screen the
    /// terminal may pull rows back from its scrollback, as many as it holds
    /// up to the rows gained, and foot more when blank rows stand under the
    /// cursor, moving its text and its cursor down together, while the model
    /// adds its rows at the foot; after a shorter one the model pushes at
    /// least as many rows off its top as the terminal
    /// ([`Painter::push_lost_rows`]). After any resize of the main screen,
    /// until the harness puts its cursor on a row of the main screen by
    /// number, a paint of the main screen moves from the harness's cursor,
    /// which stands as far from every row of text in both
    /// ([`Painter::goto`]), and writes no row under the lowest the cursor
    /// has stood on the main screen since the last resize, kept here: the
    /// terminal's cursor is on screen, so that row is too. The alternate
    /// screen has no scrollback to pull from: what happens there leaves this
    /// as it is, and a paint there moves by row number as before
    /// ([`Painter::drifting`]).
    drift: Option<u16>,
    /// The harness's top and bottom margins, from 0, when not the screen's.
    margins: Option<(u16, u16)>,
    /// Lines the whole screen has scrolled up by ([`Painter::scrolled`]).
    scroll_lines: i64,
    /// Pre-cut: the other moves of the screen's lines, the newest
    /// [`MOVES_KEPT`], each with [`Painter::scroll_lines`] when it came
    /// ([`Painter::now_at`]).
    moves: std::collections::VecDeque<(i64, Moved)>,
    /// How many moves came before the oldest in [`Painter::moves`].
    moves_dropped: u64,
    /// Pre-cut: image ids of rows deleted while on screen in an earlier
    /// write, taken again before any new id ([`Painter::take_image_id`]).
    free_images: Vec<u32>,
    /// Pre-cut: image ids of rows deleted while on screen in this write,
    /// free from the next ([`Painter::delete_row`]).
    freed_images: Vec<u32>,
    /// The terminal pulls rows back from its scrollback when its main
    /// screen grows with the cursor on its last row (Ghostty), so the model
    /// pulls back the rows that went off its top
    /// ([`Painter::pull_rows_as_ghostty`]).
    pulls: bool,
    /// Placeholders, while [`Painter::pulls`]: the rows that went off the
    /// main screen's top, pushed by a resize or scrolled up by a line feed
    /// on the last row, newest last, as the terminal keeps them in its
    /// scrollback: each as the bytes that write it again from its first
    /// column, the newest [`ABOVE_KEPT`] ([`Painter::keep_above`]). On the
    /// main screen, text that may have scrolled lines no sequence counts, a
    /// scroll by sequence or an erase of the whole screen, and anywhere an
    /// erase of the scrollback, a reset, the alternate screen's resize or
    /// one that rewraps empties it: the rows the terminal keeps are no
    /// longer known.
    above: Vec<Vec<u8>>,
    /// Image ids deleted while a picture sent ahead waited for its
    /// placement, so with their data kept: each one's data goes at the
    /// first tick nothing waits ([`Painter::delete_image`]).
    unfreed: BTreeSet<u32>,
}

/// The most rows the model keeps of those that went off its top
/// ([`Painter::above`]): a grow by more pulls back no more.
const ABOVE_KEPT: usize = 512;

/// First image id the painter's own pictures use (pre-cut and sixel
/// pictures, entrances, backings); ids count up from here over even ids
/// only. Every card's image id ([`kitty::CardImages`]) has the low bit of
/// each byte set, so it is odd and never one of them.
const FIRST_IMAGE: u32 = 0x50_0000;
/// Last image id before the painter's own ids wrap.
const LAST_IMAGE: u32 = 0x7f_fffe;
/// Pre-cut: first image id a session's own ids may take, above every
/// card's image id ([`kitty::CardImages`], 24 bits).
const SESSION_IMAGES: u32 = 0x0100_0000;
/// Pre-cut: last image id a session's own ids may take: 2^31 - 2, since
/// Konsole draws no picture whose id is above 2^31 - 1 (ADR-044).
const LAST_SESSION_IMAGE: u32 = 0x7fff_fffe;

/// Pre-cut: the first image id of session `session`. Warp keeps a picture
/// by its id across sessions in one tab, and sending an id again repaints
/// every placement of it, an earlier session's card in scrollback included;
/// so each session starts at a point of its own, drawn from its token, in
/// a range of a billion ids. A card goes up a picture a row (ADR-161), and
/// a row deleted on screen gives its id back to be taken again
/// ([`Painter::delete_row`]), so a session spends about the rows its cards
/// have, a few thousand, however often they move.
fn session_first_image(session: u64) -> u32 {
    // splitmix64's finaliser: neighbouring tokens land far apart.
    let mut z = session.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let even = u64::from((LAST_SESSION_IMAGE - SESSION_IMAGES) / 2 + 1);
    let step = u32::try_from(z % even).unwrap_or(0);
    SESSION_IMAGES + 2 * step
}

/// The bytes that scroll `pushed` rows off a screen's top and move its
/// cursor up with them ([`Painter::push_rows`]).
fn push_bytes(pushed: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = write!(Sink(&mut bytes), "\x1b[{pushed}S\x1b[{pushed}A");
    bytes
}

fn cup(out: &mut Vec<u8>, y: u16, x: u16) {
    let _ = write!(Sink(out), "\x1b[{};{}H", y + 1, x + 1);
}

struct Sink<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for Sink<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f`, returning `None` if it panics. The panic message is not printed:
/// the terminal is in raw mode under the harness, and the wrapper carries on.
fn contained<R>(f: impl FnOnce() -> R) -> Option<R> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.get() {
                previous(info);
            }
        }));
    });
    QUIET.set(true);
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    QUIET.set(false);
    result.ok()
}

/// The SGR that resets attributes and sets background `color`; `\x1b[0m`
/// for the default.
fn sgr_background(color: vt100::Color) -> Vec<u8> {
    match color {
        vt100::Color::Default => b"\x1b[0m".to_vec(),
        vt100::Color::Idx(i) => format!("\x1b[0;48;5;{i}m").into_bytes(),
        vt100::Color::Rgb(red, green, blue) => {
            format!("\x1b[0;48;2;{red};{green};{blue}m").into_bytes()
        }
    }
}

/// The screen's own background: the colour most of its cells are on, when
/// that is not the terminal's default. `OpenCode` paints its whole screen
/// near-black; Claude Code leaves it on the default.
fn screen_background(screen: &vt100::Screen) -> Option<vt100::Color> {
    let (rows, cols) = screen.size();
    let mut counts: Vec<(vt100::Color, usize)> = Vec::new();
    for y in 0..rows {
        for x in 0..cols {
            let Some(bg) = screen.cell(y, x).map(vt100::Cell::bgcolor) else {
                continue;
            };
            match counts.iter_mut().find(|(c, _)| *c == bg) {
                Some((_, n)) => *n += 1,
                None => counts.push((bg, 1)),
            }
        }
    }
    let default = counts
        .iter()
        .find(|(c, _)| *c == vt100::Color::Default)
        .map_or(0, |(_, n)| *n);
    counts
        .into_iter()
        .filter(|(c, n)| *c != vt100::Color::Default && *n > default)
        .max_by_key(|(_, n)| *n)
        .map(|(c, _)| c)
}

/// The background of the cell just left of `col`, else just right of
/// `col + width`.
fn beside(screen: &vt100::Screen, row: u16, col: u16, width: usize) -> vt100::Color {
    let cell = if col > 0 {
        screen.cell(row, col - 1)
    } else {
        u16::try_from(usize::from(col) + width)
            .ok()
            .and_then(|right| screen.cell(row, right))
    };
    cell.map_or(vt100::Color::Default, vt100::Cell::bgcolor)
}

/// A colour as RGB: the 256-colour cube and grey ramp by their standard
/// values, the default as the terminal reported it. `None` for the 16
/// themed colours and an unreported default.
fn rgb(color: vt100::Color, default: Option<(u8, u8, u8)>) -> Option<(u8, u8, u8)> {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Some((r, g, b)),
        vt100::Color::Idx(n) if n >= 232 => {
            let v = 8 + 10 * (n - 232);
            Some((v, v, v))
        }
        vt100::Color::Idx(n) if n >= 16 => {
            const LEVEL: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let n = usize::from(n - 16);
            Some((LEVEL[n / 36], LEVEL[n / 6 % 6], LEVEL[n % 6]))
        }
        vt100::Color::Idx(_) => None,
    }
}

/// Whether a row says the harness folded the lines above it, such as
/// `… +20 lines` or `... (+3 more lines)`.
fn folded(row: &[char]) -> bool {
    let text: String = row.iter().collect::<String>().to_lowercase();
    let Some(at) = text.find('…').or_else(|| text.find("...")) else {
        return false;
    };
    let rest = text[at..].trim_start_matches(['…', '.', ' ', '(', '+']);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let rest = rest[digits..].trim_start();
    digits > 0
        && rest
            .strip_prefix("more ")
            .unwrap_or(rest)
            .starts_with("line")
}

/// Where `row` holds a code fence line left of column `edge`: three or more
/// backticks and at most one word after them (```` ```tiles ````), with
/// nothing else on the row; its first column and width. A model that puts
/// the block inside a fence leaves one on the row above the block's first
/// row and one below its last, and Pi shows both.
fn fence(row: &[char], edge: usize) -> Option<(usize, usize)> {
    let row = &row[..edge.min(row.len())];
    let start = row.iter().position(|c| *c != ' ')?;
    let end = row.iter().rposition(|c| *c != ' ')? + 1;
    let text = &row[start..end];
    let ticks = text.iter().take_while(|c| **c == '`').count();
    let word = text[ticks..]
        .iter()
        .all(|c| c.is_alphanumeric() || (c.is_ascii_punctuation() && *c != '`'));
    (ticks >= 3 && word).then_some((start, end - start))
}

/// The first screen row from `from` up to `end` that is the harness's own
/// footer over `cols` (first column, width): a box border or a background
/// other than `bg` and the default over those columns, or a box border left
/// of them, as `OpenCode`'s input box draws its left edge (`┃`, `╹`) two
/// columns left of the conversation's text; `end` when there is none.
fn footer(
    screen: &vt100::Screen,
    (col, width): (u16, u16),
    bg: vt100::Color,
    from: i32,
    end: i32,
) -> i32 {
    let border = |c: &vt100::Cell| {
        c.contents()
            .chars()
            .next()
            .is_some_and(|ch| ('\u{2500}'..='\u{257f}').contains(&ch))
    };
    (from..end)
        .find(|y| {
            let y = u16::try_from(*y).unwrap_or(u16::MAX);
            (0..col).any(|x| screen.cell(y, x).is_some_and(border))
                || (col..col.saturating_add(width)).any(|x| {
                    screen.cell(y, x).is_some_and(|c| {
                        border(c) || (c.bgcolor() != bg && c.bgcolor() != vt100::Color::Default)
                    })
                })
        })
        .unwrap_or(end)
}

/// The first screen row from `from` up to `end` that begins a harness footer
/// pinned near the foot of the screen (at most two trailing blank rows below
/// it within `edge`), over `cols` (first column, width); `end` when none.
/// Pi's editor floats under a short conversation with blank rows below it and
/// is not pinned, so the card still covers it as ADR-044 set.
fn pinned_footer(
    screen: &vt100::Screen,
    cells: &[Vec<char>],
    edge: usize,
    (col, width): (u16, u16),
    bg: vt100::Color,
    from: u16,
    end: u16,
) -> u16 {
    let trailing = cells
        .iter()
        .rev()
        .take_while(|row| row[..edge.min(row.len())].iter().all(|c| *c == ' '))
        .count();
    if trailing > 2 {
        return end;
    }
    let found = footer(screen, (col, width), bg, i32::from(from), i32::from(end));
    u16::try_from(found).unwrap_or(end).min(end)
}

/// A finite pixel count rounded to a whole number, 0 for anything else.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to u32 first.
fn whole_px(v: f64) -> u64 {
    if v.is_finite() {
        v.round().clamp(0.0, f64::from(u32::MAX)) as u64
    } else {
        0
    }
}

/// The columns text `bytes` takes at most, as the screen model writes it:
/// each character's own width, a wide one 2, and 1 for a byte that is no
/// part of one.
fn columns(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| unicode_width::UnicodeWidthChar::width(c).unwrap_or(1))
        .sum()
}

/// The pixel rows card rows `first` (from 0) to `first + count` take of a
/// picture `height` pixels high of a card of `rows` rows: the first and how
/// many. Card row `k` starts at `round(k * height / rows)`, so every pixel
/// row is in exactly one card row and the last ends at `height`.
pub(crate) fn row_span(height: u32, rows: u16, first: u16, count: u16) -> (u32, u32) {
    let rows = u64::from(rows.max(1));
    let at = |k: u16| {
        let k = u64::from(k).min(rows);
        u32::try_from((2 * k * u64::from(height) + rows) / (2 * rows)).unwrap_or(height)
    };
    let top = at(first);
    (top, at(first.saturating_add(count)) - top)
}

/// Pre-cut: the part of card row `row` (from 1) of `card` a picture
/// `width` columns wide shows, for a card cut at a column; `None` for the
/// whole row.
fn row_crop(card: &CardInfo, width: u16, row: u16) -> Option<kitty::Crop> {
    let (_, h) = row_span(card.size_px.1, card.rows, row - 1, 1);
    left_crop(card, width, h)
}

/// Pre-cut: the left `width` columns of a picture of `card` `h` pixels
/// tall, for a card cut at a column; `None` for its whole width.
fn left_crop(card: &CardInfo, width: u16, h: u32) -> Option<kitty::Crop> {
    let px_w = card.size_px.0;
    let w = u32::try_from(whole_px(
        f64::from(width) * f64::from(px_w) / f64::from(card.cols.max(1)),
    ))
    .unwrap_or(px_w)
    .min(px_w);
    (width < card.cols).then_some(kitty::Crop { x: 0, y: 0, w, h })
}

/// The left `cols` of a band `of` columns wide, for a card cut at a
/// harness's panel.
fn left_part(band: Rgba, cols: u16, of: u16) -> Rgba {
    if cols >= of || of == 0 {
        return band;
    }
    let w = (u64::from(band.width) * u64::from(cols) / u64::from(of)).max(1);
    let w = u32::try_from(w).unwrap_or(band.width);
    let row = band.width as usize * 4;
    let keep = w as usize * 4;
    let data = band
        .data
        .chunks(row)
        .flat_map(|r| &r[..keep])
        .copied()
        .collect();
    Rgba::new(w, band.height, data).unwrap_or(band)
}

/// Columns left of a harness's side `panel`
/// ([`crate::harness::Harness::side_panel`]) in a terminal `cols` wide:
/// where its conversation ends.
#[must_use]
pub fn conversation_cols(panel: Option<(u16, u16)>, cols: u16) -> u16 {
    match panel {
        Some((above, width)) if cols > above => cols.saturating_sub(width),
        _ => cols,
    }
}

/// The tokens of `found` left of the conversation's `edge`
/// ([`conversation_cols`]): a block written at or right of a side panel's
/// edge has no column to draw in, so it makes no copy, its tokens are
/// blanked as a half-seen block's are, and a card it showed goes.
fn left_of(found: &[(u16, Token)], edge: u16) -> impl Iterator<Item = &(u16, Token)> {
    found.iter().filter(move |(_, t)| t.col < usize::from(edge))
}

impl<P: Pictures> Painter<P> {
    /// A painter for a screen of `rows` by `cols`.
    pub fn new(rows: u16, cols: u16, route: Route, pictures: P) -> Self {
        Self {
            parser: vt100::Parser::new(rows, cols, 0),
            tracker: Tracker::default(),
            reader: Tracker::default(),
            written: HashSet::new(),
            route,
            pictures,
            whole: HashSet::new(),
            seen: HashMap::new(),
            placed: HashMap::new(),
            uploaded: HashSet::new(),
            wide: HashMap::new(),
            edge_cut: HashSet::new(),
            rewrapped: false,
            cards: kitty::CardImages::default(),
            painted: HashMap::new(),
            blanked: Vec::new(),
            next_image: FIRST_IMAGE,
            alternate: false,
            broken: false,
            pending: Vec::new(),
            motion: false,
            default_bg: None,
            sixel_fill: false,
            now: Duration::ZERO,
            entrances: HashMap::new(),
            early: HashMap::new(),
            preload: Vec::new(),
            redrawn: Vec::new(),
            trace: None,
            panel: None,
            outbox: std::collections::VecDeque::new(),
            sending: HashMap::new(),
            shown: HashSet::new(),
            sync_since: None,
            conversation: None,
            strips: HashMap::new(),
            precut: false,
            ahead: true,
            reels: HashMap::new(),
            made: HashMap::new(),
            cutter: Cutter::for_painter(),
            asked: HashMap::new(),
            replaced: HashMap::new(),
            deferred: false,
            spent: 0,
            doomed: Vec::new(),
            next_z: 1,
            typing: HashMap::new(),
            resized: HashSet::new(),
            forget: false,
            first_image: FIRST_IMAGE,
            drift: None,
            margins: None,
            scroll_lines: 0,
            moves: std::collections::VecDeque::new(),
            moves_dropped: 0,
            free_images: Vec::new(),
            freed_images: Vec::new(),
            pulls: false,
            above: Vec::new(),
            unfreed: BTreeSet::new(),
        }
    }

    /// Sends and draws cards under session `session`'s image ids
    /// ([`kitty::CardImages`]) and, pre-cut, numbers the painter's own
    /// pictures from the session's first image id ([`session_first_image`]),
    /// so no earlier session's card in the same tab shares an id with this
    /// one's.
    #[must_use]
    pub fn with_session(mut self, session: u64) -> Self {
        self.cards = kitty::CardImages::new(session);
        if self.route == Route::KittyPrecut {
            self.first_image = SESSION_IMAGES;
            self.next_image = session_first_image(session);
        }
        self
    }

    /// Starts the screen model's cursor at `row` and `col` (from 0, kept on
    /// the screen), where the terminal's cursor stood as the harness started:
    /// the lines already on the screen, a shell's and Tiles' own, are above
    /// it. The model knows nothing of them but their rows, which no card is
    /// drawn on until the harness writes there.
    #[must_use]
    pub fn with_cursor(mut self, row: u16, col: u16) -> Self {
        let (rows, cols) = self.parser.screen().size();
        let row = row.min(rows.saturating_sub(1));
        let col = col.min(cols.saturating_sub(1));
        self.parser
            .process(format!("\x1b[{};{}H", u32::from(row) + 1, u32::from(col) + 1).as_bytes());
        self
    }

    /// Pulls back the rows that went off the screen model's top when the
    /// main screen grows with the cursor on its last row, as the terminal
    /// does when `pulls` (Ghostty; [`Painter::pull_rows_as_ghostty`]).
    #[must_use]
    pub fn with_pull(mut self, pulls: bool) -> Self {
        self.pulls = pulls;
        self
    }

    /// Keeps every card left of the harness's side `panel`
    /// ([`crate::harness::Harness::side_panel`]).
    #[must_use]
    pub fn with_panel(mut self, panel: Option<(u16, u16)>) -> Self {
        self.panel = panel;
        self
    }

    /// Columns a card may take from column `col` on screen rows `ys`, each
    /// with its block row: up to the harness's side panel, and short of any
    /// text the harness wrote right of a token on those rows (a panel's
    /// lines), within the screen. The first block row is left out once later
    /// rows exist, since the title follows its token; on the pre-cut route,
    /// when only the first row is typed, a panel border (box-drawing) or a
    /// distinct non-default background past a gap of two spaces still bounds
    /// the card's width without cutting the card's own title.
    fn free_cols(&self, col: u16, ys: impl Iterator<Item = (u16, u16)>) -> u16 {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let mut edge = conversation_cols(self.panel, cols);
        let start = col.saturating_add(u16::try_from(block::TOKEN_LEN).unwrap_or(u16::MAX));
        let mut first_row = None;
        let mut later = false;
        for (y, row) in ys {
            if y >= rows {
                continue;
            }
            if row == 1 {
                first_row = Some(y);
                continue;
            }
            later = true;
            if let Some(x) = (start..edge).find(|x| {
                screen
                    .cell(y, *x)
                    .is_some_and(|c| !c.contents().trim().is_empty())
            }) {
                edge = x;
            }
        }
        if !later
            && self.route == Route::KittyPrecut
            && let Some(y) = first_row
        {
            let token_bg = screen
                .cell(y, col)
                .map_or(vt100::Color::Default, vt100::Cell::bgcolor);
            let blank = |x: u16| {
                screen
                    .cell(y, x)
                    .is_none_or(|c| c.contents().trim().is_empty())
            };
            let chrome = |x: u16| {
                screen.cell(y, x).is_some_and(|c| {
                    c.contents()
                        .chars()
                        .next()
                        .is_some_and(|ch| ('\u{2500}'..='\u{257f}').contains(&ch))
                        || (c.bgcolor() != token_bg && c.bgcolor() != vt100::Color::Default)
                })
            };
            if let Some(gap) = (start..edge).find(|&x| x > start && blank(x - 1) && blank(x))
                && let Some(x) = (gap + 1..edge).find(|&x| chrome(x))
            {
                edge = x;
            }
        }
        edge.saturating_sub(col)
    }

    /// The conversation's colour around a block on screen row `row` from
    /// column `col`, `width` columns: the background of the cell just left
    /// of it, else just right of it, else the conversation's remembered
    /// background, else the terminal's default.
    fn around(&self, row: u16, col: u16, width: usize) -> vt100::Color {
        match beside(self.parser.screen(), row, col, width) {
            vt100::Color::Default => self.conversation.unwrap_or(vt100::Color::Default),
            color => color,
        }
    }

    /// The SGR that resets attributes and sets [`Painter::around`].
    fn surround(&self, row: u16, col: u16, width: usize) -> Vec<u8> {
        sgr_background(self.around(row, col, width))
    }

    /// Keeps a line per card event (sent, placed early, entrance started,
    /// run, stopped, handed over; on pre-cut also entrance dropped and why,
    /// copy lost or scrolled away), for `TILES_TRACE`.
    #[must_use]
    pub fn with_trace(mut self) -> Self {
        self.trace = Some(Vec::new());
        self
    }

    /// The event lines kept since the last call.
    pub fn take_trace(&mut self) -> Vec<String> {
        self.trace.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn note(&mut self, event: impl FnOnce() -> String) {
        let ms = self.now.as_secs_f64() * 1000.0;
        if let Some(t) = &mut self.trace {
            t.push(format!("{ms:9.1} {}", event()));
        }
    }

    /// Plays entrances: in kitty, places cards early, with the terminal's
    /// default background as it reported it for the backing; on the pre-cut
    /// route, a frame per tick.
    #[must_use]
    pub fn with_motion(mut self, default_bg: Option<(u8, u8, u8)>) -> Self {
        self.motion = self.route == Route::KittyPlaceholders;
        self.precut = self.route == Route::KittyPrecut;
        self.default_bg = default_bg;
        self
    }

    /// Sixel, for a terminal that paints the pixels a picture leaves clear
    /// (iTerm2): every pixel not wholly opaque is laid on the colour its
    /// cells are blanked on ([`Painter::around`]), the default as the
    /// terminal reported it, `default_bg`; where that colour is not known
    /// as RGB, on the card's own ([`sixel::encode_filled`]).
    #[must_use]
    pub fn with_sixel_fill(mut self, default_bg: Option<(u8, u8, u8)>) -> Self {
        self.sixel_fill = true;
        self.default_bg = default_bg;
        self
    }

    /// Pre-cut: sends each entrance frame as it is placed instead of ahead,
    /// for a terminal that will not place a picture sent earlier
    /// (`TILES_PRECUT_SEND=tick`). A frame over [`SEND_BUDGET`], such as a
    /// dashboard's, drops the entrance for the crisp card.
    #[must_use]
    pub fn with_frames_each_tick(mut self) -> Self {
        self.ahead = false;
        self
    }

    /// Moves the painter's clock to `now`, from any fixed start.
    pub fn set_now(&mut self, now: Duration) {
        self.now = self.now.max(now);
    }

    /// Time passed: sends the pictures of new cards ahead, runs, keeps
    /// running and stops entrances, places a moved pre-cut card again, and
    /// cuts a pre-cut card whose block stopped being typed.
    /// Writes only at ground state.
    pub fn tick(&mut self, now: Duration) -> Vec<u8> {
        self.set_now(now);
        self.free_freed();
        if self.route == Route::KittyPrecut && !self.broken {
            self.take_cuts();
        }
        let due = self.deferred || !self.doomed.is_empty() || self.stalled();
        let precut = self.route == Route::KittyPrecut;
        if self.broken || !(self.motion || precut || due) {
            return self.pass(&[]);
        }
        let cut = self.tracker.take_cut();
        let owed = self.pending.clone();
        let out = contained(|| {
            let mut out = Vec::new();
            let fresh = self.pictures.fresh();
            for id in &fresh {
                self.note(|| format!("{id} in the cache"));
            }
            self.preload.extend(fresh);
            if precut && !self.precut {
                // No entrance plays: each new card's rows are only cut
                // ahead, so its first row shows it (ADR-161).
                for id in std::mem::take(&mut self.preload) {
                    if let Some(card) = self.pictures.card(&id) {
                        let _ = self.made_rows(&id, &card, None, false);
                    }
                }
                if !due {
                    return out;
                }
            }
            if !self.tracker.ground() {
                return out;
            }
            // Owed deletes before anything that may place a card again.
            out.append(&mut self.pending);
            self.expire_ahead(&mut out);
            self.free_unfreed(&mut out, false);
            if self.precut || due {
                self.tick_precut(&mut out);
                return out;
            }
            for id in std::mem::take(&mut self.preload) {
                if let Some(card) = self.pictures.card(&id) {
                    self.upload(&mut out, &id, &card);
                }
            }
            self.redrawn.extend(self.pictures.redrawn());
            self.swap(&mut out);
            self.flush(&mut out);
            self.step(&mut out);
            out
        });
        if out.is_none() {
            self.pending = owed;
        }
        self.after_cut(cut, out)
    }

    /// What was written with none of the harness's bytes, after the end of a
    /// string the harness cut short, if one was when it began (`cut`, from
    /// [`Tracker::take_cut`]); `None` for a panic.
    fn after_cut(&mut self, cut: bool, out: Option<Vec<u8>>) -> Vec<u8> {
        match out {
            Some(out) if cut && !out.is_empty() => [ST, &out].concat(),
            out => {
                self.tracker.still_cut(cut);
                out.unwrap_or_else(|| self.give_up(&[]))
            }
        }
    }

    /// Whether a panic stopped the painter; it passes bytes through since.
    #[must_use]
    pub fn broken(&self) -> bool {
        self.broken
    }

    /// The harness's bytes, then whatever paint they call for.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.feed_by(chunk, Self::feed_painted)
    }

    /// [`Painter::feed`], with the bytes read by `read`.
    fn feed_by(&mut self, chunk: &[u8], read: fn(&mut Self, &[u8]) -> Vec<u8>) -> Vec<u8> {
        self.free_freed();
        if self.broken {
            self.tracker.feed(chunk);
            return self.pass(chunk);
        }
        // A panic can come after part of the chunk was read, and the deletes
        // owed go out only at ground, so the tracker reads all of it first.
        // Deletes owed from before that went out in the lost output are owed
        // still.
        let before = self.tracker.clone();
        let owed = self.pending.clone();
        contained(|| read(self, chunk)).unwrap_or_else(|| {
            self.tracker = before;
            self.pending = owed;
            self.tracker.feed(chunk);
            self.give_up(chunk)
        })
    }

    /// The terminal changed size: follow it and place every card again.
    /// Pre-cut pictures stay on screen until the next paint places their
    /// cards again over them, and go a tick later as on any move: deleted
    /// here, every card blinked out for about 70 ms in Warp before the
    /// harness drew the screen again, and a card whose harness stayed
    /// quiet never came back.
    ///
    /// The deletes of the other routes go out at ground, as any write: a
    /// resize can come while the harness's last read ended inside a
    /// sequence, and a delete inside it lost the colour it set and showed
    /// the rest of it as text.
    ///
    /// On the other routes an alternate screen that lost rows also forgets
    /// what the harness wrote on it ([`Painter::forget`]), so a card is
    /// drawn again only where the harness writes its block after the
    /// resize: a paint before `OpenCode` drew its screen again, at its size
    /// question (`CSI 14 t`), drew a second card in Ghostty where the first
    /// had been, under the first moved up with its text. The main screen
    /// keeps its rows, as an inline harness does not write them again; with
    /// placeholders it pushes off its top the rows Ghostty and kitty do
    /// ([`Painter::push_rows_as_ghostty`]), so the block stands where the
    /// terminal moved its card, and in Ghostty a taller one pulls them back
    /// ([`Painter::pull_rows_as_ghostty`]). Both go to the model's screen
    /// beside its parser ([`Painter::feed_beside`]), so a sequence of the
    /// harness's that the resize came inside ends on the rows as they then
    /// stand, as in the terminal.
    ///
    /// Placeholders: a change of width, which Ghostty and kitty rewrap the
    /// main screen at, makes the model forget every card's rows there, so a
    /// card is drawn again only where the harness writes its block again
    /// ([`Painter::forget_screen`]), a card whose picture is still to come
    /// too, on the main screen or the alternate one, which is so not drawn
    /// until then; a narrowing past a card drawn there also deletes its
    /// picture, with the other deletes ([`Painter::rewrap`]).
    ///
    /// Sixel: a resize of the main screen starts [`Painter::drift`], or
    /// during one starts its lowest row again from the cursor's, once a
    /// shorter one has pushed the rows lost off the model's top. Those rows
    /// then stand as in the terminal, so the model forgets nothing there.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Vec<u8> {
        if self.broken {
            return self.pass(&[]);
        }
        let cut = self.tracker.take_cut();
        let out = contained(|| {
            let screen = self.parser.screen();
            let main = !screen.alternate_screen();
            let sixel = self.route == Route::Sixel && main;
            let (old, old_cols) = screen.size();
            let shorter = rows < old;
            let lost = shorter && !main;
            self.rewrapped |= self.route == Route::KittyPlaceholders && cols != old_cols;
            let placeholders = main && self.route == Route::KittyPlaceholders;
            let at_foot = screen.cursor_position().0 + 1 >= old;
            if !placeholders {
                self.above.clear();
            }
            if sixel {
                self.push_lost_rows(rows);
            } else if shorter && placeholders {
                self.push_rows_as_ghostty(rows);
            }
            if cols != old_cols {
                // A wider or narrower screen rewraps the terminal's
                // scrollback too.
                self.above.clear();
            }
            self.parser.screen_mut().set_size(rows, cols);
            if placeholders && rows > old && at_foot {
                self.pull_rows_as_ghostty(rows - old);
            }
            self.reader.after_text = false;
            if sixel {
                let y = self.parser.screen().cursor_position().0;
                self.drift = Some(y);
                self.note(|| {
                    format!("resized to {rows} by {cols}; painting from the cursor, rows to {y}")
                });
            }
            self.painted.clear();
            self.margins = None;
            self.moved(Moved::Unknown);
            if self.route != Route::KittyPrecut {
                self.forget |= lost;
                if lost {
                    self.note(|| {
                        format!(
                            "resized to {rows} by {cols}; rows lost, \
                             painted rows to be forgotten at ground"
                        )
                    });
                }
                let mut owed = self.forget_placements();
                owed.extend(self.rewrap(cols));
                self.forget_screen();
                self.pending.append(&mut owed);
                return self.pass(&[]);
            }
            self.blanked.clear();
            self.resized.extend(self.strips.keys().cloned());
            let kept = self.resized.len();
            self.note(|| {
                format!("resized to {rows} by {cols}; {kept} cards kept until placed again")
            });
            Vec::new()
        });
        self.after_cut(cut, out)
    }

    /// Sixel, before a resize of the main screen to `rows`: a shorter
    /// terminal pushes rows off its top into its scrollback, foot every row
    /// lost and `XTerm` just enough to keep the cursor on the screen, the
    /// text and the cursor moving up together. The model, whose screen drops
    /// rows at its foot and pulls its cursor up onto the last row, scrolls
    /// as many rows off its top first, every row lost up to the cursor's
    /// row, and moves its cursor up with them, so the cursor stands as far
    /// from every row of text as in the terminal ([`Painter::goto`]). It
    /// pushes at least as many rows as either terminal, so a row it keeps
    /// is still on the terminal's screen.
    fn push_lost_rows(&mut self, rows: u16) {
        let screen = self.parser.screen();
        let lost = screen.size().0.saturating_sub(rows);
        let pushed = lost.min(screen.cursor_position().0);
        self.push_rows(pushed);
    }

    /// Kitty placeholders, before a resize of the main screen to `rows`:
    /// the terminal drops the blank rows at its foot first, then pushes rows
    /// off its top into its scrollback, its text, placeholder cells and
    /// cursor moving up together, while the model's screen drops rows at its
    /// foot. The model pushes as many rows off its top first, so the block
    /// stands where the terminal moved its card and a paint draws the card
    /// there, not again on the block's old rows. A blank row counts as lost
    /// only under the cursor's row, which the terminal keeps. The terminal
    /// keeps its last rows, so text under a cursor high on the screen pushes
    /// rows off past the cursor's own: Ghostty's active area is its last
    /// rows (`PageList.resizeWithoutReflow`) and a cursor whose row went to
    /// the scrollback goes to the top row (`Screen.cursorReload`); kitty
    /// 0.32.2, measured live with text to the last of 20 rows and the
    /// cursor on row 3, kept rows 7 to 20 of a split 6 rows high.
    fn push_rows_as_ghostty(&mut self, rows: u16) {
        let screen = self.parser.screen();
        let (old, cols) = screen.size();
        let cursor = screen.cursor_position().0;
        let blank = (cursor.saturating_add(1)..old)
            .rev()
            .take_while(|&y| (0..cols).all(|x| screen.cell(y, x).is_none_or(|c| !c.has_contents())))
            .count();
        let pushed = old
            .saturating_sub(rows)
            .saturating_sub(u16::try_from(blank).unwrap_or(u16::MAX));
        if pushed == 0 {
            return;
        }
        self.keep_above(pushed);
        self.feed_beside(&push_bytes(pushed));
        self.note(|| format!("{pushed} rows pushed off the top before the resize"));
    }

    /// Kitty placeholders in Ghostty ([`Painter::pulls`]), after a resize of
    /// the main screen `grown` rows taller with the cursor on its last row:
    /// Ghostty pulls rows back from its scrollback, as many as it holds up
    /// to the rows grown (`PageList.resizeWithoutReflow`), its text,
    /// placeholder cells and cursor moving down together, while the model's
    /// screen adds rows at its foot. The model pulls back the newest of the
    /// rows that went off its top ([`Painter::above`]), those a shorter
    /// screen pushed first when a split closes again, so the block stands
    /// where the terminal moved its card. kitty adds blank rows at its foot
    /// (`scrollback_fill_enlarged_window` is off by default; measured live in
    /// 0.32.2), as the model of a painter not told otherwise does. Rows the
    /// terminal held before the harness started are not known: a terminal
    /// pulling those too moves the block further than the model, until the
    /// harness draws it again.
    fn pull_rows_as_ghostty(&mut self, grown: u16) {
        let pulled = usize::from(grown).min(self.above.len());
        if !self.pulls || pulled == 0 {
            return;
        }
        let back = self.above.split_off(self.above.len() - pulled);
        let n = u16::try_from(pulled).unwrap_or(u16::MAX);
        self.feed_beside(format!("\x1b[{n}T\x1b[{n}B").as_bytes());
        let screen = self.parser.screen();
        let state = [
            screen.cursor_state_formatted(),
            screen.attributes_formatted(),
        ];
        let mut bytes = Vec::new();
        for (y, row) in (0..).zip(&back) {
            bytes.extend_from_slice(b"\x1b[m");
            cup(&mut bytes, y, 0);
            bytes.extend_from_slice(row);
        }
        bytes.extend(state.concat());
        self.feed_beside(&bytes);
        self.note(|| format!("{n} rows pulled back to the top after the resize"));
    }

    /// Keeps the model's top `count` rows, about to go off the main screen's
    /// top into the terminal's scrollback, in [`Painter::above`] while
    /// [`Painter::pulls`], on the placeholder route.
    fn keep_above(&mut self, count: u16) {
        let screen = self.parser.screen();
        if !self.pulls || self.route != Route::KittyPlaceholders || screen.alternate_screen() {
            return;
        }
        // Each row on its own (a width past the screen's keeps it from
        // following on from a wrapped row above), to be written again from
        // its first column on any row.
        self.above
            .extend(screen.rows_formatted(0, u16::MAX).take(usize::from(count)));
        let over = self.above.len().saturating_sub(ABOVE_KEPT);
        self.above.drain(..over);
    }

    /// Feeds the screen model `bytes` of the painter's own beside the
    /// harness's: through a parser of their own, at ground, so a sequence
    /// the harness's last read left open goes on where it stopped and ends
    /// on the screen they made. A terminal's resize does not go through its
    /// parser either: a push into the model's own ended the sequence there
    /// and showed the rest of it as text.
    fn feed_beside(&mut self, bytes: &[u8]) {
        let mut beside = vt100::Parser::new(1, 1, 0);
        std::mem::swap(self.parser.screen_mut(), beside.screen_mut());
        beside.process(bytes);
        std::mem::swap(self.parser.screen_mut(), beside.screen_mut());
    }

    /// Scrolls `pushed` rows off the model's top and moves its cursor up
    /// with them.
    fn push_rows(&mut self, pushed: u16) {
        if pushed == 0 {
            return;
        }
        self.parser.process(&push_bytes(pushed));
        self.note(|| format!("{pushed} rows pushed off the top before the resize"));
    }

    /// The screen model panicked, so its picture of the screen is no longer
    /// trusted: remove the pictures placed so far and draw nothing again.
    /// The tracker has already read `chunk`.
    fn give_up(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.broken = true;
        // The same removal as a hand-over: an early placement may be the
        // entrance's image rather than the card's.
        let mut owed = Vec::new();
        for id in self.early.keys().cloned().collect::<Vec<_>>() {
            self.unplace_early(&mut owed, &id);
        }
        self.pending.append(&mut owed);
        for strip in self.strips.drain().flat_map(|(_, s)| s) {
            for image in strip.images {
                self.pending.extend_from_slice(&kitty::delete(image));
            }
        }
        for Doomed { image, .. } in std::mem::take(&mut self.doomed) {
            self.pending.extend_from_slice(&kitty::delete(image));
        }
        for reel in std::mem::take(&mut self.reels).into_values() {
            for image in reel.images[..reel.sent].iter().flatten() {
                self.pending.extend_from_slice(&kitty::delete(*image));
            }
        }
        let mut freed = Vec::new();
        self.free_unfreed(&mut freed, true);
        self.pending.append(&mut freed);
        self.placed.clear();
        self.pass(chunk)
    }

    /// The harness ended and left the terminal as its last bytes did. When
    /// it was `killed` by a signal: ends a sequence or string it cut short,
    /// then its synchronized update, then its kitty keys and its alternate
    /// screen, through the painter, so the pictures placed there go as at
    /// any leave. A frame it held in that update is not painted, as the
    /// leave deletes whatever the paint would place. On any exit: ends an
    /// update it held, and deletes the pictures a move replaced that still
    /// wait their tick to go, each card placed early over rows its block
    /// never reached and, pre-cut, each picture of a card over rows past
    /// its block's last typed row, ending a sequence it cut short first
    /// only so those are not swallowed. A card whose block was typed whole
    /// stays beside its text, as do a pre-cut card's typed rows and every
    /// picture of a screen the harness did not leave.
    pub fn finish(&mut self, killed: bool) -> Vec<u8> {
        /// Ends a picture or a title cut in two, which would swallow what
        /// follows, as the invisible screen's guard does.
        const UNCUT: &[u8] = b"\x18\x1b\\";
        let end: &[u8] = if self.tracker.harness_sync {
            b"\x1b[?2026l"
        } else {
            b""
        };
        let mut leave = Vec::new();
        if killed && self.parser.screen().alternate_screen() {
            // kitty keeps a stack of key flags for each screen and keeps the
            // alternate one after the leave, for the next program there.
            leave.extend_from_slice(b"\x1b[<16u\x1b[=0;1u\x1b[?1049l");
        }
        let owed = killed
            || !end.is_empty()
            || !leave.is_empty()
            || !self.pending.is_empty()
            || !self.doomed.is_empty()
            || self.early.keys().any(|id| !self.whole.contains(id))
            || !self.untyped().is_empty();
        let read = if end.is_empty() || leave.is_empty() {
            Self::feed_painted
        } else {
            Self::feed_unpainted
        };
        let mut out = Vec::new();
        if owed && !self.tracker.ground() {
            out.extend(self.feed_by(UNCUT, read));
        }
        if !end.is_empty() {
            out.extend(self.feed_by(end, read));
        }
        if !leave.is_empty() {
            out.extend(self.feed(&leave));
        }
        let mut cut_short: Vec<String> = self
            .early
            .keys()
            .filter(|id| !self.whole.contains(*id))
            .cloned()
            .collect();
        cut_short.sort_unstable();
        let mut removed = Vec::new();
        for id in cut_short {
            self.unplace_early(&mut removed, &id);
        }
        for (id, typed) in self.untyped() {
            self.cut_to_typed(&mut removed, &id, typed);
        }
        for Doomed { image, .. } in std::mem::take(&mut self.doomed) {
            removed.extend_from_slice(&kitty::delete(image));
        }
        // Nothing is placed after the harness's end: the data kept for a
        // picture sent ahead goes too.
        self.free_unfreed(&mut removed, true);
        self.pending.append(&mut removed);
        out.extend(self.pass(&[]));
        out
    }

    /// Pre-cut: each card not yet whole with a picture over rows past its
    /// block's last typed row, and that row, in id order.
    fn untyped(&self) -> Vec<(String, u16)> {
        let mut out: Vec<(String, u16)> = self
            .strips
            .iter()
            .filter(|(id, _)| !self.whole.contains(*id))
            .filter_map(|(id, strips)| {
                let typed = self.typing.get(id)?.typed;
                strips
                    .iter()
                    .any(|s| s.hi > typed)
                    .then(|| (id.clone(), typed))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Pre-cut: deletes card `id`'s pictures of rows past `typed`, its
    /// block's last typed row: a picture of the whole card goes whole.
    fn cut_to_typed(&mut self, out: &mut Vec<u8>, id: &str, typed: u16) {
        let mut kept = Vec::new();
        for mut strip in self.strips.remove(id).unwrap_or_default() {
            if strip.hi <= typed {
                kept.push(strip);
            } else if strip.whole || strip.lo > typed {
                self.delete_strip(out, &strip, false);
            } else {
                let past = strip.images.split_off(usize::from(typed - strip.lo + 1));
                for image in past {
                    self.delete_row(out, image, false);
                }
                strip.hi = typed;
                kept.push(strip);
            }
        }
        self.note(|| format!("{id} pictures past typed row {typed} deleted"));
        self.keep_strips(id, kept);
    }

    /// `chunk` unchanged, then the deletes still owed once the stream is at
    /// ground.
    fn pass(&mut self, chunk: &[u8]) -> Vec<u8> {
        let mut out = chunk.to_vec();
        if self.tracker.ground() && !self.pending.is_empty() {
            if self.tracker.take_cut() {
                out.extend_from_slice(ST);
            }
            out.append(&mut self.pending);
        }
        out
    }

    /// The harness's bytes, read with no paint.
    fn feed_unpainted(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.tracker.feed(chunk);
        self.follow(chunk);
        chunk.to_vec()
    }

    /// While the harness holds a synchronized update its frame is half
    /// drawn, and the screen model shows parts of two frames: a paint then
    /// cut a card at text from the next frame and blanked letters the
    /// harness had just written. So the paint goes in just before each
    /// update ends, inside it, or once the update has been held for
    /// [`SYNC_WAIT`].
    ///
    /// Bytes the harness wrote outside an update of its own go in the
    /// paint's own update with it, so the terminal never shows a token
    /// typed and not yet blanked: a row of `[tile:` text on the default
    /// background flashed before its blank in Warp.
    fn feed_painted(&mut self, chunk: &[u8]) -> Vec<u8> {
        const END: &[u8] = b"\x1b[?2026l";
        let mut out = Vec::with_capacity(chunk.len());
        let mut rest = chunk;
        // Every update that ends in the read is painted before its end: under
        // the wheel `OpenCode`'s steps reached the wrapper two and three to a
        // read, and painting only before the last left the others as the
        // harness wrote them, the card's old rows over the reply and its moved
        // rows as token text, for as long as the terminal showed them.
        while let Some(at) = rest.windows(END.len()).position(|w| w == END) {
            let head = &rest[..at];
            out.extend_from_slice(head);
            self.tracker.feed(head);
            self.follow(head);
            out.extend(self.pass(&[]));
            if self.tracker.ground() && self.tracker.harness_sync {
                self.sync_since = None;
                out.extend(self.paint_now(&[]));
            }
            let (end, after) = rest[at..].split_at(END.len());
            out.extend_from_slice(end);
            self.tracker.feed(end);
            self.follow(end);
            rest = after;
        }
        // A read that ends inside a sequence is painted at its last ground
        // point, and the unfinished sequence follows the paint: a block
        // written in one go reached the wrapper in reads that ended mid
        // sequence, and its typed rows showed unblanked until the next.
        // The next read then begins inside that sequence: its end passes
        // before the paint's update and the rows after it go in the update,
        // else they showed unblanked too.
        let mut probe = self.tracker.clone();
        let mut ground = if probe.ground() { Some(0) } else { None };
        let mut first = ground;
        for (i, b) in rest.iter().enumerate() {
            probe.feed(std::slice::from_ref(b));
            if probe.ground() {
                first.get_or_insert(i + 1);
                ground = Some(i + 1);
            }
        }
        let (rest, tail) = rest.split_at(ground.unwrap_or(0));
        if rest.is_empty() && !tail.is_empty() {
            out.extend_from_slice(tail);
            self.tracker.feed(tail);
            self.follow(tail);
            return out;
        }
        let (open, rest) = rest.split_at(first.unwrap_or(0));
        out.extend_from_slice(open);
        self.tracker.feed(open);
        self.follow(open);
        out.extend(self.feed_at_ground(rest));
        out.extend_from_slice(tail);
        self.tracker.feed(tail);
        self.follow(tail);
        out
    }

    /// [`Painter::feed_painted`] for bytes that end at ground: they, then
    /// the paint, unless the harness holds its update.
    fn feed_at_ground(&mut self, rest: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        // Held back for the paint's own update only from ground with no
        // update of the harness's open, so the update's start never lands
        // inside one of the harness's sequences.
        let free = self.tracker.ground() && !self.tracker.harness_sync;
        self.tracker.feed(rest);
        self.follow(rest);
        if self.tracker.harness_sync {
            out.extend_from_slice(rest);
            let since = *self.sync_since.get_or_insert(self.now);
            if self.now.saturating_sub(since) < SYNC_WAIT {
                return out;
            }
        } else {
            self.sync_since = None;
            if !free {
                out.extend_from_slice(rest);
            }
        }
        let before = if free && !self.tracker.harness_sync {
            rest
        } else {
            &[]
        };
        out.extend(self.paint_now(before));
        out
    }

    /// Feeds the screen model. The bytes that end a character cut by the end
    /// of the read before go in a call of their own: given more in the same
    /// call, the model drops the ASCII byte between a two-byte character it
    /// held half of and the next one, and the paint then landed a column or
    /// a row off. The tracker cannot say where that is: it and the model
    /// differ on some broken sequences.
    ///
    /// Each run of text goes in a call of its own too, so the rows it was
    /// written on are known ([`Painter::written`]), and a run of sequences
    /// ends with one that puts the cursor on a row by number, so the screen
    /// it was put on is known.
    fn follow(&mut self, bytes: &[u8]) {
        let rest = bytes.iter().position(|b| !(0x80..0xc0).contains(b));
        let (half, rest) = bytes.split_at(rest.unwrap_or(bytes.len()));
        self.reader.feed(half);
        if !half.is_empty() {
            self.written
                .insert(self.parser.screen().cursor_position().0);
            // It ends a character begun before, at most 2 columns wide.
            self.write_text(half, columns(half).max(2));
        }
        let text = |reader: &Tracker, b: u8| reader.in_text() && b >= 0x20 && b != 0x7f;
        let mut at = 0;
        while at < rest.len() {
            self.forget_screen();
            let is_text = text(&self.reader, rest[at]);
            let start = at;
            if !is_text {
                // A control or a sequence: the screen model reads up to it
                // first, so a scroll it makes is seen from where the
                // cursor stood. The run ends with one that puts the cursor
                // on a row by number.
                let mut placed = false;
                while !placed && at < rest.len() && !text(&self.reader, rest[at]) {
                    let scroll = self.scroll_from(rest[at]);
                    let clear = self.clears_screen(rest[at]);
                    self.reader.feed(&rest[at..=at]);
                    if let Some(scroll) = scroll {
                        self.scrolled(scroll);
                    }
                    self.parser.process(&rest[at..=at]);
                    if clear {
                        self.screen_cleared();
                    }
                    at += 1;
                    placed = self.reader.take_placed();
                }
                if placed && !self.parser.screen().alternate_screen() {
                    self.placed_by_harness();
                }
                continue;
            }
            while at < rest.len() && text(&self.reader, rest[at]) {
                self.reader.feed(&rest[at..=at]);
                at += 1;
            }
            let from = self.parser.screen().cursor_position().0;
            self.write_text(&rest[start..at], columns(&rest[start..at]));
            let to = self.parser.screen().cursor_position().0;
            self.written.extend(from.min(to)..=from.max(to));
        }
        self.forget_screen();
    }

    /// Feeds the screen model text at most `width` columns wide. Text that
    /// may wrap past the last column and ends on the bottom margin may have
    /// scrolled lines no sequence counts, so where each picture stands is
    /// no longer known ([`Painter::scrolled`]).
    fn write_text(&mut self, bytes: &[u8], width: usize) {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let col = screen.cursor_position().1;
        self.parser.process(bytes);
        let bottom = self.margins.map_or(rows.saturating_sub(1), |(_, b)| b);
        if usize::from(col) + width > usize::from(cols)
            && self.parser.screen().cursor_position().0 >= bottom
        {
            self.moved(Moved::Unknown);
            if !self.parser.screen().alternate_screen() {
                self.above.clear();
            }
        }
    }

    /// The scroll byte `b` makes, read next at the reader's state, if any:
    /// a line feed, an index or a next line, a reverse index, the scroll,
    /// insert and delete line sequences, margins set, a reset, an erase of
    /// the whole screen or the scrollback.
    fn scroll_from(&self, b: u8) -> Option<Scroll> {
        if self.reader.in_text() {
            return matches!(b, 0x0a..=0x0c).then_some(Scroll::Feed);
        }
        if self.reader.in_escape() {
            return match b {
                b'D' | b'E' => Some(Scroll::Feed),
                b'M' => Some(Scroll::Reverse),
                b'c' => Some(Scroll::Reset),
                _ => None,
            };
        }
        let csi = self.reader.csi()?;
        if !(0x40..=0x7e).contains(&b) || csi.first().is_some_and(|c| (b'<'..=b'?').contains(c)) {
            return None;
        }
        // The first parameter, 1 when none or 0, as many as a `u16` holds.
        let count = || {
            std::str::from_utf8(csi)
                .ok()
                .and_then(|n| n.split(';').next()?.parse::<u32>().ok())
                .map_or(1, |n| u16::try_from(n).unwrap_or(u16::MAX))
                .max(1)
        };
        if csi.iter().any(|c| !(b'0'..=b';').contains(c)) {
            // An intermediate byte, as in `CSI SP @`: another sequence.
            return None;
        }
        match b {
            b'S' => Some(Scroll::Up(count())),
            b'T' => Some(Scroll::Down(count())),
            b'L' => Some(Scroll::Insert(count())),
            b'M' => Some(Scroll::Delete(count())),
            b'J' => std::str::from_utf8(csi)
                .ok()
                .and_then(|n| n.split(';').next()?.parse::<u32>().ok())
                .and_then(|n| match n {
                    2 => Some(Scroll::Erased),
                    3 => Some(Scroll::ScrollbackErased),
                    _ => None,
                }),
            b'r' => {
                let mut n = std::str::from_utf8(csi).unwrap_or("").split(';');
                let mut at = || {
                    n.next()
                        .and_then(|v| v.parse::<u16>().ok())
                        .filter(|v| *v > 0)
                };
                Some(Scroll::Margins(at(), at()))
            }
            _ => None,
        }
    }

    /// Whether byte `b`, read next at the reader's state, ends an erase of
    /// the whole screen (`CSI 2J`).
    fn clears_screen(&self, b: u8) -> bool {
        b == b'J'
            && self
                .reader
                .csi()
                .and_then(|csi| std::str::from_utf8(csi).ok())
                .and_then(|n| n.parse::<u16>().ok())
                == Some(2)
    }

    /// The harness erased the whole screen (`CSI 2J`), which takes the
    /// pictures placed on it away with its text: the kitty graphics protocol
    /// has the clear take every image off, and Rex does so too. Each early
    /// card and its backing are removed, their deletes owed to the next
    /// paint, and each pre-cut card stays on record until the next paint
    /// places it again wherever its block now is, as after a resize; a card
    /// whose block the harness does not draw again goes then, as before.
    /// Kept as placed, a card whose block came back where it stood was
    /// placed again only at its next move: Claude Code clears its screen and
    /// draws it again at a resize, and a recorded session's card stood blank
    /// 2.3 s, until the next one.
    fn screen_cleared(&mut self) {
        let mut owed = Vec::new();
        let mut early: Vec<String> = self.early.keys().cloned().collect();
        early.sort_unstable();
        for id in &early {
            self.unplace_early(&mut owed, id);
        }
        self.pending.append(&mut owed);
        if self.route == Route::KittyPrecut {
            self.resized.extend(self.strips.keys().cloned());
        }
        let cards = early.len() + self.resized.len();
        if cards > 0 {
            self.note(|| format!("the harness cleared the screen; {cards} cards to place again"));
        }
    }

    /// Follows `scroll`, at the cursor where the screen model stands: the
    /// lines the whole screen has scrolled up by, which move every picture
    /// with its text, and every other move of lines, each picture on them
    /// moved with them ([`Moved`]).
    fn scrolled(&mut self, scroll: Scroll) {
        let screen = self.parser.screen();
        let rows = screen.size().0;
        let y = screen.cursor_position().0;
        let (top, bottom) = self.margins.unwrap_or((0, rows.saturating_sub(1)));
        let whole = top == 0 && bottom + 1 >= rows;
        let main = !screen.alternate_screen();
        let inside = (top..=bottom).contains(&y);
        let lines = |top: u16, up: i32| Moved::Lines { top, bottom, up };
        match scroll {
            Scroll::Feed if y == bottom && whole => {
                self.keep_above(1);
                self.scroll_lines += 1;
            }
            Scroll::Up(n) if whole => {
                // Whether the terminal keeps these rows is not known.
                if main {
                    self.above.clear();
                }
                self.scroll_lines += i64::from(n);
            }
            Scroll::Feed if y == bottom => self.moved(lines(top, 1)),
            Scroll::Reverse if y == top => self.moved(lines(top, -1)),
            Scroll::Up(n) => self.moved(lines(top, i32::from(n))),
            Scroll::Down(n) => self.moved(lines(top, -i32::from(n))),
            Scroll::Insert(n) if inside => self.moved(lines(y, -i32::from(n))),
            Scroll::Delete(n) if inside => self.moved(lines(y, i32::from(n))),
            Scroll::Feed | Scroll::Reverse | Scroll::Insert(_) | Scroll::Delete(_) => {}
            Scroll::Margins(t, b) => {
                let t = t.map_or(0, |t| t - 1);
                let b = b.map_or(rows.saturating_sub(1), |b| {
                    (b - 1).min(rows.saturating_sub(1))
                });
                self.margins = (t < b && !(t == 0 && b + 1 >= rows)).then_some((t, b));
            }
            Scroll::Erased => {
                if main {
                    self.above.clear();
                }
            }
            Scroll::ScrollbackErased => self.above.clear(),
            Scroll::Reset => {
                self.above.clear();
                self.margins = None;
                self.moved(Moved::Cleared);
                // The reset cleared every picture: each card goes up again,
                // even where its block stands as it did.
                self.resized.extend(self.strips.keys().cloned());
            }
        }
    }

    /// Notes `moved`, a move of the screen's lines ([`Painter::now_at`]),
    /// keeping the newest [`MOVES_KEPT`].
    fn moved(&mut self, moved: Moved) {
        self.moves.push_back((self.scroll_lines, moved));
        if self.moves.len() > MOVES_KEPT {
            self.moves.pop_front();
            self.moves_dropped += 1;
        }
    }

    /// Pre-cut: where the screen's lines stand now, for a picture going up
    /// ([`Stamp`]).
    fn stamp(&self) -> Stamp {
        let moves = u64::try_from(self.moves.len()).unwrap_or(u64::MAX);
        (self.scroll_lines, self.moves_dropped + moves)
    }

    /// The harness put its cursor on a row of the main screen by number (the
    /// alternate screen has no scrollback to pull from, so a placement there
    /// does not end the main screen's drift): the model's cursor is the
    /// terminal's again, so [`Painter::drift`] ends, but the rows written
    /// before may still stand where the terminal pulled them. The model
    /// forgets them, cleared, so their cards are neither drawn nor blanked
    /// until the harness writes them again; the terminal keeps what it shows
    /// there. It runs once the harness's move is read and before anything
    /// after it, so the rows the harness writes next are kept.
    fn placed_by_harness(&mut self) {
        if self.drift.take().is_none() {
            return;
        }
        let attributes = self.parser.screen().attributes_formatted();
        self.parser.process(b"\x1b[0m\x1b[2J");
        self.parser.process(&attributes);
        let mut owed = self.forget_placements();
        self.pending.append(&mut owed);
        self.note(|| {
            "the harness placed its cursor; rows written before are forgotten".to_string()
        });
    }

    /// [`Painter::drift`] while the model is on the main screen: the
    /// alternate screen has no scrollback to pull from, so its rows are the
    /// terminal's.
    fn drifting(&self) -> Option<u16> {
        self.drift
            .filter(|_| !self.parser.screen().alternate_screen())
    }

    /// Moves to row `y`, column `x` of the model: by its number, or while the
    /// rows drift ([`Painter::drifting`]) from the harness's cursor, which
    /// [`Painter::paint_now`] saved: back to it, then up or down as many rows
    /// as the model has between them, then to the column.
    fn goto(&self, out: &mut Vec<u8>, y: u16, x: u16) {
        if self.drifting().is_none() {
            cup(out, y, x);
            return;
        }
        let cy = self.parser.screen().cursor_position().0;
        out.extend_from_slice(b"\x1b8");
        let _ = match y.cmp(&cy) {
            std::cmp::Ordering::Less => write!(Sink(out), "\x1b[{}A", cy - y),
            std::cmp::Ordering::Greater => write!(Sink(out), "\x1b[{}B", y - cy),
            std::cmp::Ordering::Equal => Ok(()),
        };
        let _ = write!(Sink(out), "\x1b[{}G", x + 1);
    }

    /// The last row a paint may write: while the rows drift
    /// ([`Painter::drifting`]), the lowest the cursor has stood on.
    fn reach(&self) -> u16 {
        self.drifting().unwrap_or(u16::MAX)
    }

    /// Erases the rows of the screen model the paint has had, once the
    /// model is at ground, when the screen lost rows since
    /// ([`Painter::forget`]), and puts its cursor and attributes back: an
    /// erase inside one of the harness's sequences would end it for the
    /// model and show the rest as text. The erase is in default colours,
    /// since `vt100` erases in the current ones and the painter reads the
    /// background beside a block from these cells. No text of the harness's
    /// reaches the model before it, since a run of text starts at ground.
    /// It runs again at the end of [`Painter::follow`], so a paint at the
    /// end of the harness's update never reads the rows it lost. A row the
    /// harness wrote since the last paint stays: its tokens are on the
    /// terminal unblanked, and the next paint blanks them. A harness that
    /// left the alternate screen before ground is back on the main screen,
    /// which keeps its rows.
    ///
    /// Placeholders: on the main screen, after a change of width
    /// ([`Painter::rewrapped`]), it erases every row holding a token or a
    /// half-typed one, so a card is drawn again only where the harness
    /// writes its block again, and no token is blanked where the terminal
    /// no longer has it. They wait while the harness is on the alternate
    /// screen.
    fn forget_screen(&mut self) {
        if !self.reader.ground() {
            return;
        }
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let forgotten: Vec<u16> = if screen.alternate_screen() {
            if !std::mem::take(&mut self.forget) {
                return;
            }
            (0..rows).filter(|y| !self.written.contains(y)).collect()
        } else {
            self.forget = false;
            if !std::mem::take(&mut self.rewrapped) {
                return;
            }
            (0..rows)
                .filter(|&y| {
                    let row = Self::row_cells(screen, y, cols);
                    !block::find(&row).is_empty() || block::partial(&row).is_some()
                })
                .collect()
        };
        let back = [
            screen.cursor_state_formatted(),
            screen.attributes_formatted(),
        ]
        .concat();
        let mut erase = b"\x1b[m".to_vec();
        for y in forgotten {
            cup(&mut erase, y, 0);
            erase.extend_from_slice(b"\x1b[2K");
        }
        self.parser.process(&erase);
        self.parser.process(&back);
    }

    /// The paint for the screen as it stands, with the harness's cursor and
    /// drawing attributes put back, in a synchronized update of its own
    /// unless the harness holds one, after `before`, the harness's bytes
    /// that update holds too.
    ///
    /// While the rows drift ([`Painter::drifting`]) the paint saves the
    /// harness's cursor first and restores it last, and paints nothing while
    /// the harness holds a cursor saved, which that save would overwrite.
    fn paint_now(&mut self, before: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let drift = self.drifting().is_some();
        if drift && self.tracker.saved {
            self.note(|| "not painted: the harness has a cursor saved".to_string());
            out.extend_from_slice(before);
            return out;
        }
        if self.route == Route::KittyPrecut {
            self.take_cuts();
        }
        let mut paint = self.paint();
        if self.motion {
            self.step(&mut paint);
        }
        if paint.is_empty() {
            out.extend_from_slice(before);
            return out;
        }
        let sync = !self.tracker.harness_sync;
        if sync {
            out.extend_from_slice(b"\x1b[?2026h");
        }
        out.extend_from_slice(before);
        if self.tracker.take_cut() {
            out.extend_from_slice(ST);
        }
        if drift {
            out.extend_from_slice(b"\x1b7");
        }
        out.extend_from_slice(&paint);
        if drift {
            out.extend_from_slice(b"\x1b8");
            out.extend_from_slice(&self.parser.screen().attributes_formatted());
        } else {
            self.restore_cursor(&mut out);
        }
        if sync {
            out.extend_from_slice(b"\x1b[?2026l");
        }
        out
    }

    /// The placeholder or sixel card drawn on top at screen cell `(y, x)`,
    /// if any.
    fn placed_at(&self, y: u16, x: u16) -> Option<&Placed> {
        self.placed
            .iter()
            .filter(|(_, p)| {
                let rows = p.copy.hi - p.copy.lo + 1;
                y >= p.copy.y
                    && y < p.copy.y.saturating_add(rows)
                    && x >= p.copy.col
                    && x < p.copy.col.saturating_add(p.width)
            })
            .max_by_key(|(id, _)| *id)
            .map(|(_, p)| p)
    }

    /// Whether a sixel picture or a pre-cut strip covers screen cell
    /// `(y, x)`: text printed there takes the cell out of the picture on
    /// terminals such as foot and `WezTerm`.
    fn pictured_at(&self, y: u16, x: u16) -> bool {
        match self.route {
            Route::Sixel => self.placed_at(y, x).is_some(),
            Route::KittyPrecut => self.strips.values().flatten().any(|s| {
                let rows = s.hi - s.lo + 1;
                y >= s.y
                    && y < s.y.saturating_add(rows)
                    && x >= s.col
                    && x < s.col.saturating_add(s.width)
            }),
            Route::KittyPlaceholders | Route::Text => false,
        }
    }

    /// Puts the harness's drawing attributes and cursor back. A plain CUP
    /// cancels a pending wrap, after which the harness's next character
    /// would overwrite the last cell and every later cell fall out of step
    /// with the screen model; so while the harness's text has left the wrap
    /// pending, the last cell is written again instead, which leaves it
    /// pending. Where a sixel picture or a pre-cut strip covers that cell,
    /// writing it would cut a hole in the picture, so the plain CUP stays.
    fn restore_cursor(&self, out: &mut Vec<u8>) {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let (y, x) = screen.cursor_position();
        let pending = self.reader.after_text && cols > 0 && y < rows && x >= cols;
        if pending && self.rewrite_last_cell(out, y) {
            out.extend_from_slice(&screen.attributes_formatted());
            return;
        }
        out.extend_from_slice(&screen.attributes_formatted());
        cup(out, y, x.min(cols.saturating_sub(1)));
    }

    /// Writes the last cell of row `y` again as the terminal shows it: a
    /// card's placeholder, a blank, or the harness's character. False, with
    /// nothing written, when the cell is empty or under a picture
    /// ([`Painter::pictured_at`]).
    fn rewrite_last_cell(&self, out: &mut Vec<u8>, y: u16) -> bool {
        let screen = self.parser.screen();
        let cols = screen.size().1;
        let last = cols - 1;
        let wide = last > 0
            && screen
                .cell(y, last)
                .is_some_and(vt100::Cell::is_wide_continuation);
        let col = if wide { last - 1 } else { last };
        if (col..cols).any(|x| self.pictured_at(y, x)) {
            return false;
        }
        if self.route == Route::KittyPlaceholders
            && let Some(p) = self.placed_at(y, last)
            && let Some(cell) = kitty::placeholder_cell(
                p.image,
                p.copy.lo.saturating_sub(1).saturating_add(y - p.copy.y),
                last - p.copy.col,
            )
        {
            cup(out, y, last);
            out.extend(self.surround(y, p.copy.col, usize::from(p.card_cols)));
            out.extend_from_slice(cell.as_bytes());
            return true;
        }
        if let Some(&(_, col, len)) = self
            .blanked
            .iter()
            .find(|&&(by, bx, blen)| by == y && last >= bx && last < bx.saturating_add(blen))
        {
            cup(out, y, last);
            out.extend(self.surround(y, col, usize::from(len)));
            out.push(b' ');
            return true;
        }
        if !screen.cell(y, col).is_some_and(vt100::Cell::has_contents) {
            return false;
        }
        let Some(row) = screen.rows_formatted(col, cols - col).nth(usize::from(y)) else {
            return false;
        };
        cup(out, y, col);
        out.extend_from_slice(b"\x1b[0m");
        out.extend_from_slice(&row);
        true
    }

    fn forget_placements(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for id in self.early.keys().cloned().collect::<Vec<_>>() {
            self.unplace_early(&mut out, &id);
        }
        self.placed.clear();
        // Pictures of the alternate screen just left have no scrollback to
        // stand in; the main screen's may stand in the terminal's history.
        let left_alternate = !self.alternate;
        // In card order, not the map's, so a replay deletes them the same
        // way every run.
        let mut strips: Vec<_> = std::mem::take(&mut self.strips).into_iter().collect();
        strips.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        for strip in strips.into_iter().flat_map(|(_, strips)| strips) {
            self.delete_strip(&mut out, &strip, left_alternate);
        }
        for Doomed { image, row, .. } in std::mem::take(&mut self.doomed) {
            let at = row.and_then(|r| self.now_at(r.y, r.stamp));
            let free = left_alternate && self.on_screen(at);
            self.delete_row(&mut out, image, free);
        }
        self.resized.clear();
        self.painted.clear();
        self.blanked.clear();
        out
    }

    /// Placeholders, at a resize to `cols` columns, what the pictures of
    /// copies drawn on the main screen need. Ghostty and kitty rewrap the
    /// main screen's rows when it narrows, the placeholder cells too, so a
    /// card row longer than the new width goes on under itself, its right
    /// part under its left, on screen and in the scrollback, and every cell
    /// still draws its part of the picture. A harness that does not write
    /// those rows again (an inline one in its scrollback, a quiet one
    /// anywhere) would leave the card in strips (the Mac pass of 23 Dec, a
    /// split opened beside a dashboard). A row of the harness's text
    /// beside the card that goes past the new width pushes the card's rows
    /// under it apart the same way. So each picture with a copy, or text
    /// on its rows, wider than `cols` is deleted ([`Painter::delete_image`]:
    /// its data kept while an entrance sent ahead waits), and the strips
    /// stand empty, as they do once the terminal puts the rows back
    /// together at a widening, as when the split closes. The card's
    /// entrance is dropped. A later paint
    /// of its block written again, the only place it is drawn again
    /// ([`Painter::forget_screen`]), sends it again, settled, under a new
    /// image id, so the strips stay empty. A card no copy of which is
    /// wider than `cols` keeps its picture: its cells stand where the
    /// terminal moved them, unless a copy was drawn cut at the screen's
    /// edge ([`Painter::edge_cut`]): at any change of width, a widening too,
    /// as when the split closes, that picture goes, so no card cut to a
    /// pane's width stays once the pane is gone.
    ///
    /// The alternate screen keeps its cards: a full-screen harness writes
    /// its screen again at a resize and has no scrollback, and the card is
    /// placed again there with no picture sent.
    fn rewrap(&mut self, cols: u16) -> Vec<u8> {
        let mut out = Vec::new();
        if self.route != Route::KittyPlaceholders {
            return out;
        }
        // In id order, not the map's, so a replay deletes them the same way
        // every run.
        let mut cut: Vec<u32> = self
            .wide
            .iter()
            .filter(|(image, (_, reach))| {
                *reach > cols || (self.rewrapped && self.edge_cut.contains(*image))
            })
            .map(|(image, _)| *image)
            .collect();
        cut.sort_unstable();
        for image in cut {
            let Some((id, _)) = self.wide.remove(&image) else {
                continue;
            };
            self.edge_cut.remove(&image);
            self.delete_image(&mut out, image);
            if self.uploaded.contains(&id) && self.cards.id(&id) == image {
                self.settle(&mut out, &id);
                self.cards.forget(&id);
                self.uploaded.remove(&id);
            }
            self.note(|| format!("{id} deleted: rewrapped past {cols} columns"));
        }
        out
    }

    /// The next image id for a picture of the painter's own: one a row
    /// deleted in an earlier write gave back ([`Painter::delete_row`]),
    /// else the next of the session's run.
    fn take_image_id(&mut self) -> u32 {
        let id = self.free_images.pop().unwrap_or_else(|| {
            let id = self.next_image;
            let last = if self.first_image == SESSION_IMAGES {
                LAST_SESSION_IMAGE
            } else {
                LAST_IMAGE
            };
            self.next_image = if id >= last { self.first_image } else { id + 2 };
            id
        });
        // Sent again, its data is the new picture's, which a free of the
        // old data owed would take.
        self.unfreed.remove(&id);
        id
    }

    /// Whether a picture the painter sent ahead is in the terminal with no
    /// placement yet: a pre-cut entrance frame never placed, or an entrance
    /// image not shown yet.
    fn sent_ahead(&self) -> bool {
        self.reels.values().any(Reel::waits)
            || !self.sending.is_empty()
            || self.entrances.values().any(|e| e.state == Play::Ready)
    }

    /// Deletes image `image` and every placement of it. Its data goes too
    /// (`d=I`), unless a picture sent ahead waits for its placement: kitty
    /// 0.32.2 frees at such a delete every image that has no placement, so
    /// the entrance's frames sent ahead went and the block stood empty
    /// from the next frame's turn. Then the data is kept (`d=i`) until the
    /// first tick nothing waits ([`Painter::free_unfreed`]), which an
    /// entrance whose card has not shown in [`AHEAD_WAIT`] no longer does
    /// ([`Painter::expire_ahead`]).
    fn delete_image(&mut self, out: &mut Vec<u8>, image: u32) {
        if self.sent_ahead() {
            out.extend_from_slice(&kitty::unplace(image));
            self.unfreed.insert(image);
        } else {
            out.extend_from_slice(&kitty::delete(image));
            self.unfreed.remove(&image);
        }
    }

    /// Drops each entrance sent ahead whose card has not shown in
    /// [`AHEAD_WAIT`], as one shown before its entrance is in the terminal
    /// is: the card shows settled once its block is typed.
    fn expire_ahead(&mut self, out: &mut Vec<u8>) {
        let now = self.now;
        let late = |queued: Duration| now.saturating_sub(queued) >= AHEAD_WAIT;
        let mut reels: Vec<String> = self
            .reels
            .iter()
            .filter(|(_, r)| r.since.is_none() && r.waits() && late(r.queued))
            .map(|(id, _)| id.clone())
            .collect();
        reels.sort();
        let why = format!("not shown in {} s", AHEAD_WAIT.as_secs());
        for id in reels {
            self.drop_reel(out, &id, &why);
        }
        let mut entrances: Vec<String> = self
            .sending
            .iter()
            .chain(&self.entrances)
            .filter(|(_, e)| e.state == Play::Ready && late(e.queued))
            .map(|(id, _)| id.clone())
            .collect();
        entrances.sort();
        for id in entrances {
            self.settle(out, &id);
        }
    }

    /// Frees the data of each image deleted while a picture sent ahead
    /// waited ([`Painter::delete_image`]), once none waits or, with
    /// `all`, now, as nothing is placed again.
    fn free_unfreed(&mut self, out: &mut Vec<u8>, all: bool) {
        if self.unfreed.is_empty() || (!all && self.sent_ahead()) {
            return;
        }
        for image in std::mem::take(&mut self.unfreed) {
            out.extend_from_slice(&kitty::delete(image));
        }
    }

    /// Pre-cut: the stacking order for the next picture placed, above every
    /// one placed before it.
    fn take_z(&mut self) -> i32 {
        let z = self.next_z;
        self.next_z = z.saturating_add(1);
        z
    }

    /// Pre-cut: deletes `image` a tick from now, once the picture that
    /// replaces it has had time to show.
    fn retire(&mut self, image: u32) {
        self.doomed.push(Doomed {
            image,
            due: self.now + TICK,
            row: None,
        });
    }

    /// Pre-cut: [`Painter::retire`] for `image`, a row of a card's picture.
    fn retire_row(&mut self, image: u32, row: DoomedRow) {
        self.doomed.push(Doomed {
            image,
            due: self.now + TICK,
            row: Some(row),
        });
    }

    /// Pre-cut: the screen row a picture's row at `y` when it went up, with
    /// the screen's lines at `stamp`, stands at now, above the screen when
    /// negative, [`GONE`] when a move took it off the screen for good;
    /// `None` when it may have moved in a way not followed. Each move of
    /// lines since takes it with its text ([`Moved`]).
    fn now_at(&self, y: u16, (lines, moves): Stamp) -> Option<i64> {
        let since = usize::try_from(moves.checked_sub(self.moves_dropped)?).ok()?;
        let mut at = i64::from(y);
        let mut scrolled = lines;
        for &(when, moved) in self.moves.iter().skip(since) {
            at -= when - scrolled;
            scrolled = when;
            match moved {
                Moved::Lines { top, bottom, up } => {
                    let region = i64::from(top)..=i64::from(bottom);
                    if region.contains(&at) {
                        at -= i64::from(up);
                        if !region.contains(&at) {
                            return Some(GONE);
                        }
                    }
                }
                Moved::Cleared => return Some(GONE),
                Moved::Unknown => return None,
            }
        }
        Some(at - (self.scroll_lines - scrolled))
    }

    /// Pre-cut: deletes `image`, a row of a picture, giving its id back
    /// for the next write to take ([`Painter::take_image_id`]) when `free`:
    /// when no placement of it may be left anywhere, as for a row known to
    /// stand on screen ([`Painter::on_screen`]) or a frame never placed. So
    /// a session's ids are bounded by the rows on screen at once, not by
    /// its moves (ADR-044); a row that may stand in the scrollback keeps
    /// its id spent, since Warp repaints every placement of an id sent
    /// again there.
    fn delete_row(&mut self, out: &mut Vec<u8>, image: u32, free: bool) {
        self.delete_image(out, image);
        if free {
            self.freed_images.push(image);
        }
    }

    /// Pre-cut: deletes every picture of `strip`, giving back, when `free`
    /// allows, the ids of those whose every row stands on screen.
    fn delete_strip(&mut self, out: &mut Vec<u8>, strip: &Strip, free: bool) {
        for (y, rows, image) in strip.pictures() {
            let ends = [y, y + (rows - 1)];
            let on = ends
                .iter()
                .all(|&y| self.on_screen(self.now_at(y, strip.stamp)));
            self.delete_row(out, image, free && on);
        }
    }

    /// Pre-cut: whether screen row `at` (`None` when not known) is on
    /// screen.
    fn on_screen(&self, at: Option<i64>) -> bool {
        let rows = i64::from(self.parser.screen().size().0);
        at.is_some_and(|y| (0..rows).contains(&y))
    }

    /// Pre-cut: the ids [`Painter::delete_row`] gave back in the last
    /// write, whose deletes have gone out, free to take from this one, the
    /// lowest first: the ids a write takes then follow from the ids given
    /// back, not from the order a hash map deleted their rows in, so a
    /// recorded session replays the same ids every run.
    fn free_freed(&mut self) {
        self.freed_images.sort_unstable_by(|a, b| b.cmp(a));
        self.free_images.append(&mut self.freed_images);
    }

    /// Pre-cut: deletes now the rows of card `id`'s pictures waiting for
    /// their tick that `keep` (the row, where it stands now) no longer
    /// keeps; one whose place is not known waits.
    fn bury_rows(&mut self, out: &mut Vec<u8>, id: &str, keep: impl Fn(&DoomedRow, i64) -> bool) {
        let doomed = std::mem::take(&mut self.doomed);
        for d in doomed {
            if let Some(row) = &d.row
                && row.card == id
                && let Some(y) = self.now_at(row.y, row.stamp)
                && !keep(row, y)
            {
                let free = self.on_screen(Some(y));
                self.delete_row(out, d.image, free);
                continue;
            }
            self.doomed.push(d);
        }
    }

    /// Pre-cut: deletes the replaced pictures whose time has come.
    fn bury(&mut self, out: &mut Vec<u8>) {
        let now = self.now;
        let (due, wait) = std::mem::take(&mut self.doomed)
            .into_iter()
            .partition::<Vec<_>, _>(|d| d.due <= now);
        self.doomed = wait;
        for Doomed { image, row, .. } in due {
            let free = self.on_screen(row.and_then(|r| self.now_at(r.y, r.stamp)));
            self.delete_row(out, image, free);
        }
    }

    fn row_cells(screen: &vt100::Screen, y: u16, cols: u16) -> Vec<char> {
        (0..cols)
            .map(|x| match screen.cell(y, x) {
                Some(c) if c.is_wide_continuation() => ' ',
                Some(c) => {
                    let mut chars = c.contents().chars();
                    match (chars.next(), chars.next()) {
                        (None, _) => ' ',
                        (Some(ch), None) => ch,
                        (Some(_), Some(_)) => '\0',
                    }
                }
                None => ' ',
            })
            .collect()
    }

    /// Placeholders, on the main screen: the screen row a copy's first
    /// block row is drawn on, its token standing on row `y`. A first row
    /// longer than the screen, its title past the edge, as a block written
    /// again into a pane narrower than its card, goes on over the rows
    /// under it, and the block's other rows follow those. The card's first
    /// row is drawn on the last of them, over the title's end, so the title
    /// shows on one row, cut at the edge, and the card stands whole over
    /// its block (the Mac pass of 24 Dec, Ghostty 1.4.0, where the title
    /// showed on two rows and the card from its second). The wrapped rows
    /// count as the title's only when the row under the last of them holds
    /// the block's second row, its token in the same column: a harness that
    /// writes on past the first row's end wraps it too, its own text on the
    /// rows under it, and the card's first row stays on its token's row.
    fn under_title(&self, y: u16, t: &Token, found: &[(u16, Token)]) -> u16 {
        let screen = self.parser.screen();
        if t.row != 1 || self.route != Route::KittyPlaceholders || screen.alternate_screen() {
            return y;
        }
        let mut at = y;
        while at + 1 < screen.size().0 && screen.row_wrapped(at) {
            at += 1;
        }
        let second = found
            .iter()
            .any(|(row, n)| *row == at + 1 && n.id == t.id && n.row == 2 && n.col == t.col);
        if second { at } else { y }
    }

    fn scan(screen: &vt100::Screen, rows: u16, cols: u16) -> Scan {
        let mut scan = Scan {
            cells: Vec::new(),
            sigs: Vec::new(),
            found: Vec::new(),
            partials: Vec::new(),
        };
        for y in 0..rows {
            let row = Self::row_cells(screen, y, cols);
            let mut h = std::collections::hash_map::DefaultHasher::new();
            row.hash(&mut h);
            scan.sigs.push(h.finish());
            scan.found
                .extend(block::find(&row).into_iter().map(|t| (y, t)));
            if let Some(at) = block::partial(&row) {
                scan.partials.push((y, at));
            }
            scan.cells.push(row);
        }
        scan
    }

    /// [`Painter::scan`] of the screen as it stands, its tokens and half-typed
    /// tokens only on the rows a paint may write ([`Painter::reach`]), once
    /// the lowest row the cursor has stood on the main screen is brought up
    /// to date.
    fn scan_reach(&mut self, rows: u16, cols: u16) -> Scan {
        if let Some(lowest) = self.drifting() {
            self.drift = Some(lowest.max(self.parser.screen().cursor_position().0));
        }
        let mut scan = Self::scan(self.parser.screen(), rows, cols);
        let reach = self.reach();
        scan.found.retain(|(y, _)| *y <= reach);
        scan.partials.retain(|(y, _)| *y <= reach);
        scan
    }

    fn paint(&mut self) -> Vec<u8> {
        // The deletes a resize inside a sequence owed go first, in the
        // paint's update after the harness's bytes at ground: before them
        // they split the harness's bytes, and after a placement they
        // removed a card placed again under the same ids.
        let mut out = std::mem::take(&mut self.pending);
        // A row the harness wrote shows what it wrote, whatever this paint
        // last drew or blanked there.
        for y in std::mem::take(&mut self.written) {
            self.painted.remove(&y);
        }
        if self.route == Route::KittyPrecut {
            self.bury(&mut out);
        }
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        if screen.alternate_screen() != self.alternate {
            self.alternate = screen.alternate_screen();
            self.conversation = None;
            out.extend(self.forget_placements());
        }
        let Scan {
            cells,
            sigs,
            found,
            partials,
        } = self.scan_reach(rows, cols);
        if (!found.is_empty() || !partials.is_empty())
            && let Some(bg) = screen_background(self.parser.screen())
        {
            self.conversation = Some(bg);
        }
        // Group tokens into copies: same card, same first screen row, same column.
        let mut copies: Copies = HashMap::new();
        let mut totals: HashMap<String, u16> = HashMap::new();
        for (y, t) in left_of(&found, conversation_cols(self.panel, cols)) {
            let y = self.under_title(*y, t, &found);
            let top = i32::from(y) - i32::from(t.row) + 1;
            copies
                .entry((t.id.clone(), top, t.col))
                .or_default()
                .push((t.row, y));
            totals.insert(t.id.clone(), t.rows);
        }
        let mut best: HashMap<String, Copy> = HashMap::new();
        for ((id, _, col), members) in &mut copies {
            members.sort_unstable();
            let total = totals[id.as_str()];
            let (lo, first_y) = members[0];
            let (hi, last_y) = members[members.len() - 1];
            let contiguous = members
                .windows(2)
                .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 == w[0].1 + 1);
            if contiguous {
                self.see(id, (lo, hi), total, first_y);
            }
            let edge_row = (lo == total || hi == 1)
                && !(last_y + 1 < rows && folded(&cells[usize::from(last_y + 1)]));
            if !contiguous
                || !self.whole.contains(id)
                || (members.len() < usize::from(total.min(2)) && !edge_row)
            {
                continue;
            }
            let copy = Copy {
                y: first_y,
                col: u16::try_from(*col).unwrap_or(u16::MAX),
                lo,
                hi,
                typed: hi,
            };
            let better = best.get(id).is_none_or(|b| copy.hi - copy.lo > b.hi - b.lo);
            if better {
                best.insert(id.clone(), copy);
            }
        }
        let early = if self.motion {
            self.early_copies(&copies, &best, &cells, rows)
        } else {
            HashMap::new()
        };
        if self.route == Route::KittyPrecut {
            let growing = self.growing(&copies, &totals, &cells, rows);
            best.extend(growing);
        } else if (self.route == Route::KittyPlaceholders && !self.motion)
            || self.route == Route::Sixel
        {
            best.extend(self.growing_typed(&copies, &totals, &cells, rows));
        }
        self.above_last_row(&mut best, rows.min(self.reach().saturating_add(1)));
        // A block whose card this session may not draw (another session's,
        // or one this machine has not made) is blanked like a half-seen
        // one: its markers go and its title stays as the harness wrote it.
        best.retain(|id, _| self.pictures.card(id).is_some());
        self.give_back_left(&mut out, &best);
        self.give_back_placed(&mut out, &best);
        self.blank_tokens(&mut out, &best, (&cells, &sigs), &found, &partials);
        let mut ids: Vec<String> = best.keys().cloned().collect();
        ids.sort();
        for id in &ids {
            let copy = best[id];
            if let Some(card) = self.pictures.card(id) {
                if !self.whole.contains(id) && totals.get(id) != Some(&card.rows) {
                    continue;
                }
                self.draw(&mut out, id, copy, &card, &sigs);
            }
        }
        self.place_all_early(&mut out, &early, &totals);
        self.drop_gone(&mut out, &best);
        out
    }

    /// Sixel: cuts each copy in `best` short of the screen's last row, since
    /// a sixel reaching it would scroll the screen, and drops a copy that
    /// starts there, so its token stays blanked. While the rows drift
    /// ([`Painter::drifting`]), `rows` ends at the lowest row the cursor has
    /// stood on, which is as far as the terminal's last row may be.
    fn above_last_row(&self, best: &mut HashMap<String, Copy>, rows: u16) {
        if self.route != Route::Sixel {
            return;
        }
        best.retain(|_, c| c.y + 1 < rows);
        for c in best.values_mut() {
            c.hi = c.hi.min(c.lo + (rows - c.y - 2));
            c.typed = c.typed.min(c.hi);
        }
    }

    /// The cells of each token in `found` that its copy in `best` is drawn
    /// over but too narrow to cover: a card narrower than its 19-character
    /// token covers only the token's first columns, and the rest, left as
    /// they are, stand beside it as a column of each token's end (`5]`).
    /// The text route draws no card, so its tokens stay whole.
    fn token_ends(
        &mut self,
        best: &HashMap<String, Copy>,
        found: &[(u16, Token)],
    ) -> Vec<(u16, usize, usize)> {
        if self.route == Route::Text {
            return Vec::new();
        }
        let mut ends = Vec::new();
        let mut ids: Vec<&String> = best.keys().collect();
        ids.sort();
        for id in ids {
            let copy = best[id];
            let Some(card) = self.pictures.card(id).filter(|c| c.rows >= copy.hi) else {
                continue;
            };
            let width = usize::from(self.drawn_width(copy, &card));
            if width == 0 || width >= block::TOKEN_LEN {
                continue;
            }
            let whole = self.whole.contains(id);
            ends.extend(
                found
                    .iter()
                    .filter(|(y, t)| {
                        t.id == *id
                            && usize::from(copy.col) == t.col
                            && (copy.y..=copy.y + (copy.hi - copy.lo)).contains(y)
                            && (whole || t.rows == card.rows)
                    })
                    .map(|(y, t)| (*y, t.col + width, block::TOKEN_LEN - width)),
            );
        }
        ends
    }

    /// Blanks every token that is not drawn over by a copy in `best`, the
    /// end of a token its card is too narrow to cover, half-typed tokens and
    /// a fence line right above a block or below any of its rows
    /// ([`fence`]), and gives cells blanked last time back.
    fn blank_tokens(
        &mut self,
        out: &mut Vec<u8>,
        best: &HashMap<String, Copy>,
        (cells, sigs): (&[Vec<char>], &[u64]),
        found: &[(u16, Token)],
        partials: &[(u16, usize)],
    ) {
        let drawn = |y: u16, t: &Token| {
            best.get(&t.id).is_some_and(|c| {
                y >= c.y && y <= c.y + (c.hi - c.lo) && usize::from(c.col) == t.col
            })
        };
        let edge = usize::from(conversation_cols(
            self.panel,
            u16::try_from(cells.first().map_or(0, Vec::len)).unwrap_or(u16::MAX),
        ));
        let mut blanks: Vec<(u16, usize, usize)> = found
            .iter()
            .filter(|(y, t)| !drawn(*y, t))
            .map(|(y, t)| (*y, t.col, block::TOKEN_LEN))
            .collect();
        blanks.extend(partials.iter().map(|(y, at)| {
            let end = cells[usize::from(*y)]
                .iter()
                .rposition(|c| *c != ' ')
                .map_or(*at, |e| e + 1);
            (*y, *at, end - at)
        }));
        // Pre-cut: the rows a card covers that its block has not typed yet
        // hold the harness's own lines (Pi's editor, `OpenCode`'s "Build"
        // line): blanked like tokens, on the background beside the block,
        // so none shows through the card's margins or its fading frames,
        // and given back once the card leaves them.
        let mut ids: Vec<&String> = best.keys().collect();
        ids.sort();
        for id in ids {
            let copy = best[id];
            if copy.typed >= copy.hi {
                continue;
            }
            let Some(card) = self.pictures.card(id).filter(|c| c.rows >= copy.hi) else {
                continue;
            };
            let typed = copy.typed_rows().map(|y| (y, copy.lo + (y - copy.y)));
            let width = usize::from(card.cols.min(self.free_cols(copy.col, typed)));
            if width == 0 {
                continue;
            }
            for y in copy.typed_rows().end..copy.y + (copy.hi - copy.lo + 1) {
                blanks.push((y, usize::from(copy.col), width));
            }
        }
        // Left unmarked as painted: the card is drawn on those rows after.
        let tails = self.token_ends(best, found);
        blanks.extend(&tails);
        // Pi draws a closing fence under the last row typed so far while
        // the block streams, so the row under any token row may hold one;
        // otherwise that row holds the next token.
        for (y, t) in found {
            let above = (t.row == 1).then(|| y.checked_sub(1)).flatten();
            let below = Some(y + 1);
            for fy in [above, below].into_iter().flatten() {
                let Some(row) = cells.get(usize::from(fy)) else {
                    continue;
                };
                if let Some((x, len)) = fence(row, edge).filter(|(x, _)| *x <= t.col)
                    && !blanks.contains(&(fy, x, len))
                {
                    blanks.push((fy, x, len));
                }
            }
        }
        let reach = self.reach();
        blanks.retain(|(y, _, _)| *y <= reach);
        // A row a card covers is drawn over this paint: writing its old
        // text back first would only be blanked again.
        let text = self.route == Route::Text;
        let covered = |y: u16, x: u16| {
            !text
                && best
                    .values()
                    .any(|c| x == c.col && y >= c.y && y <= c.y + (c.hi - c.lo))
        };
        self.unblank(out, &blanks, covered);
        // A row can take several blanks in one paint, as a fence left of
        // the rows a card covers that its block has not typed yet.
        let done: HashSet<u16> = blanks
            .iter()
            .map(|(y, _, _)| *y)
            .filter(|y| self.painted.get(y) == Some(&sigs[usize::from(*y)]))
            .collect();
        for (y, x, len) in blanks {
            if done.contains(&y) {
                continue;
            }
            let x = u16::try_from(x).unwrap_or(0);
            self.goto(out, y, x);
            out.extend(self.surround(y, x, len));
            out.extend(std::iter::repeat_n(b' ', len));
            if !tails.contains(&(y, usize::from(x), len)) {
                self.painted.insert(y, sigs[usize::from(y)]);
            }
        }
    }

    /// Pre-cut: cards still being typed, each as the copy typed furthest
    /// that starts at its block's first row, unless the harness folded it
    /// ("… +20 lines" right under it). A card already on screen follows its
    /// block when the harness scrolls the block's first rows away before
    /// its last is typed, off the top or under its own header (`OpenCode`'s
    /// tab bar): a copy typed at least as far that starts lower in the
    /// block. When the block has room on screen and no pinned footer sits in
    /// its untyped rows, the copy reaches all the rows its block will take
    /// (ADR-044). When it has no room on screen for all its rows (typed at
    /// the foot or taller than the screen), or when a pinned footer sits in
    /// its untyped rows, the card shows from its first row stopping above the
    /// footer or non-blank lines under it, so no blank hole grows and no
    /// input rule is cut. The reach ends, the card cut to the typed rows,
    /// once the block has gone [`STALL`] without a new row, until it grows
    /// again. A card counts as whole only once every row has been seen
    /// ([`Painter::see`]).
    fn growing(
        &mut self,
        copies: &Copies,
        totals: &HashMap<String, u16>,
        cells: &[Vec<char>],
        rows: u16,
    ) -> HashMap<String, Copy> {
        let mut out: HashMap<String, Copy> = HashMap::new();
        let mut foot_seen: HashSet<String> = HashSet::new();
        let mut unpinned_seen: HashSet<String> = HashSet::new();
        let edge = usize::from(conversation_cols(
            self.panel,
            u16::try_from(cells.first().map_or(0, Vec::len)).unwrap_or(u16::MAX),
        ));
        for ((id, _, col), members) in copies {
            if self.whole.contains(id) {
                continue;
            }
            let (lo, first_y) = members[0];
            let (hi, last_y) = members[members.len() - 1];
            let contiguous = members
                .windows(2)
                .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 == w[0].1 + 1);
            let scrolled = lo > 1
                && self.strips.contains_key(id)
                && self.typing.get(id).is_some_and(|t| hi >= t.typed);
            let Some(total) = totals.get(id).copied().filter(|t| hi <= *t) else {
                continue;
            };
            if (lo != 1 && !scrolled)
                || !contiguous
                || (last_y + 1 < rows && folded(&cells[usize::from(last_y + 1)]))
            {
                continue;
            }
            let room = rows.saturating_sub(first_y);
            let no_room = lo + room <= total;
            let foot = no_room || self.typing.get(id).is_some_and(|t| t.foot);
            if foot {
                foot_seen.insert(id.clone());
            }
            let unpinned = !foot && self.typing.get(id).is_some_and(|t| t.unpinned);
            let col_u16 = u16::try_from(*col).unwrap_or(u16::MAX);
            let screen_hi = lo.saturating_add(room).saturating_sub(1).min(total);
            let end = first_y.saturating_add(screen_hi - lo + 1).min(rows);
            let limit = if unpinned {
                end
            } else {
                self.reach_limit(
                    id,
                    cells,
                    edge,
                    (first_y, last_y + 1, end),
                    (*col, col_u16),
                    members,
                    foot,
                )
            };
            let reach_hi = lo
                .saturating_add(limit.saturating_sub(first_y))
                .saturating_sub(1)
                .max(hi)
                .min(screen_hi);
            if !foot && lo == 1 && reach_hi == total {
                unpinned_seen.insert(id.clone());
            }
            let copy = Copy {
                y: first_y,
                col: col_u16,
                lo,
                hi: reach_hi,
                typed: hi,
            };
            if out.get(id).is_none_or(|c| copy.typed > c.typed) {
                out.insert(id.clone(), copy);
            }
        }
        self.record_typing(&mut out, &foot_seen, &unpinned_seen);
        out
    }

    /// Pre-cut: updates [`Painter::typing`] for each growing copy in `out`,
    /// cutting any stalled block's reach back to its typed rows.
    fn record_typing(
        &mut self,
        out: &mut HashMap<String, Copy>,
        foot_seen: &HashSet<String>,
        unpinned_seen: &HashSet<String>,
    ) {
        let now = self.now;
        for (id, copy) in out.iter_mut() {
            let foot = foot_seen.contains(id);
            let unpinned = !foot && unpinned_seen.contains(id);
            let fresh = Typing {
                typed: copy.typed,
                since: now,
                stopped: false,
                foot,
                unpinned,
            };
            let t = self.typing.entry(id.clone()).or_insert(fresh);
            t.foot |= foot;
            t.unpinned = !t.foot && (t.unpinned || unpinned);
            // A stalled block drawn again row by row shows rows already
            // seen, not new ones.
            if copy.typed > t.typed || (!t.stopped && copy.typed != t.typed) {
                *t = Typing {
                    foot: t.foot,
                    unpinned: t.unpinned,
                    ..fresh
                };
            } else if now.saturating_sub(t.since) >= STALL {
                t.stopped = true;
            }
            if t.stopped {
                copy.hi = copy.typed;
            }
        }
        let whole = &self.whole;
        self.typing
            .retain(|id, t| out.contains_key(id) || (t.stopped && !whole.contains(id)));
    }

    /// Pre-cut: the exclusive screen row a growing block stops at within
    /// `after..end` (`first_y` is its top row). A block started without room
    /// on screen stops before any non-blank cell under it; one with room
    /// stops only before a pinned harness footer.
    #[allow(clippy::too_many_arguments)]
    fn reach_limit(
        &mut self,
        id: &str,
        cells: &[Vec<char>],
        edge: usize,
        (first_y, after, end): (u16, u16, u16),
        (col, col_u16): (usize, u16),
        members: &[(u16, u16)],
        foot: bool,
    ) -> u16 {
        if after >= end {
            return end;
        }
        let free = self.free_cols(col_u16, members.iter().map(|&(row, y)| (y, row)));
        let width = self.pictures.card(id).map_or(free, |c| c.cols.min(free));
        let screen = self.parser.screen();
        let bg = match beside(screen, first_y, col_u16, usize::from(width)) {
            vt100::Color::Default => self.conversation.unwrap_or(vt100::Color::Default),
            bg => bg,
        };
        if foot {
            // Blank cells of a box (`OpenCode`'s input box, a blank row in
            // its own background or under its left border) are the box,
            // not room for the card.
            let to = (col + usize::from(width)).min(edge);
            let blank = (after..end)
                .find(|&y| {
                    let row = &cells[usize::from(y)];
                    let to = to.min(row.len());
                    row[col.min(to)..to].iter().any(|c| *c != ' ')
                })
                .unwrap_or(end);
            let boxed = footer(
                screen,
                (col_u16, width),
                bg,
                i32::from(after),
                i32::from(end),
            );
            blank.min(u16::try_from(boxed).unwrap_or(end))
        } else {
            pinned_footer(screen, cells, edge, (col_u16, width), bg, after, end)
        }
    }

    /// Placeholders without early placement (Ghostty, `iTerm2`, multiplexers;
    /// early placement is decided by the terminal alone) and sixel (`foot`,
    /// Windows Terminal): cards still being typed draw their typed rows from
    /// the block's first row, so no typed row stands blank over 0.3 s while
    /// the model types. A block whose first rows scrolled off the top keeps
    /// following once its first row has been seen, even after a resize
    /// forgot what was placed.
    fn growing_typed(
        &self,
        copies: &Copies,
        totals: &HashMap<String, u16>,
        cells: &[Vec<char>],
        rows: u16,
    ) -> HashMap<String, Copy> {
        let mut out: HashMap<String, Copy> = HashMap::new();
        for ((id, _, col), members) in copies {
            if self.whole.contains(id) {
                continue;
            }
            let (lo, first_y) = members[0];
            let (hi, last_y) = members[members.len() - 1];
            let contiguous = members
                .windows(2)
                .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 == w[0].1 + 1);
            let scrolled = lo > 1 && self.seen.get(id).is_some_and(|s| s.contains(&1));
            if totals.get(id).is_none_or(|t| hi > *t) {
                continue;
            }
            if (lo != 1 && !scrolled)
                || !contiguous
                || (last_y + 1 < rows && folded(&cells[usize::from(last_y + 1)]))
            {
                continue;
            }
            let copy = Copy {
                y: first_y,
                col: u16::try_from(*col).unwrap_or(u16::MAX),
                lo,
                hi,
                typed: hi,
            };
            if out.get(id).is_none_or(|c| copy.typed > c.typed) {
                out.insert(id.clone(), copy);
            }
        }
        out
    }

    /// Pre-cut: whether a block still being typed has gone [`STALL`]
    /// without a new row and its card still reaches past its typed rows.
    fn stalled(&self) -> bool {
        self.typing
            .values()
            .any(|t| !t.stopped && self.now.saturating_sub(t.since) >= STALL)
    }

    /// Records that one copy of card `id` showed its block rows `lo` to
    /// `hi` of `total`, the first at screen row `first_y`, and marks the
    /// card whole once every row has been seen, or once a copy ending on the
    /// last row starts at the top of the screen.
    fn see(&mut self, id: &str, (lo, hi): (u16, u16), total: u16, first_y: u16) {
        if self.whole.contains(id) {
            return;
        }
        let seen = self.seen.entry(id.to_string()).or_default();
        seen.extend(lo..=hi);
        let typed = (1..=total).all(|r| seen.contains(&r));
        if typed || (hi == total && first_y == 0) {
            self.seen.remove(id);
            self.whole.insert(id.to_string());
            self.note(|| format!("{id} whole: rows {lo} to {hi} from screen row {first_y}"));
        }
    }

    /// Gives the cells blanked last time and not in `blanks` (row, first
    /// column, length) the harness's text back. A harness that redraws only
    /// the cells it changed (`OpenCode`) leaves a blanked cell blank when its
    /// new text has the same letter there ("[tile" and "The example" share
    /// the fifth).
    fn unblank(
        &mut self,
        out: &mut Vec<u8>,
        blanks: &[(u16, usize, usize)],
        covered: impl Fn(u16, u16) -> bool,
    ) {
        let blanked: Vec<(u16, u16, u16)> = blanks
            .iter()
            .map(|(y, x, len)| {
                let x = u16::try_from(*x).unwrap_or(u16::MAX);
                (*y, x, u16::try_from(*len).unwrap_or(u16::MAX))
            })
            .collect();
        for (y, x, len) in std::mem::take(&mut self.blanked) {
            if !blanked.contains(&(y, x, len)) && !covered(y, x) {
                self.write_back(out, y, x, len);
            }
        }
        self.blanked = blanked;
    }

    /// Writes back what the harness last wrote in the `len` cells of row
    /// `y` from column `x`, cleared to the terminal's default first.
    fn write_back(&mut self, out: &mut Vec<u8>, y: u16, x: u16, len: u16) {
        let screen = self.parser.screen();
        let (rows, cols) = screen.size();
        let len = len.min(cols.saturating_sub(x));
        if y >= rows || len == 0 {
            return;
        }
        let Some(row) = screen.rows_formatted(x, len).nth(usize::from(y)) else {
            return;
        };
        self.goto(out, y, x);
        out.extend_from_slice(b"\x1b[0m");
        out.extend(std::iter::repeat_n(b' ', usize::from(len)));
        self.goto(out, y, x);
        out.extend_from_slice(b"\x1b[0m");
        out.extend_from_slice(&row);
        self.painted.remove(&y);
        self.note(|| format!("row {y} written back from column {x} over {len} columns"));
    }

    /// Writes back what the harness last wrote in the cells a card's
    /// placeholders took on the rows of `old` not `kept`: a harness that
    /// redraws only the cells it changed (`OpenCode`) never rewrites cells it
    /// thinks blank, so a block that moved left pieces of its card there.
    fn restore(&mut self, out: &mut Vec<u8>, old: Copy, cols: u16, kept: impl Fn(u16) -> bool) {
        let screen = self.parser.screen();
        let (rows, screen_cols) = screen.size();
        let width = cols.min(screen_cols.saturating_sub(old.col));
        if width == 0 {
            return;
        }
        let gone: Vec<u16> = (old.y..old.y + (old.hi - old.lo + 1))
            .filter(|y| *y < rows && !kept(*y))
            .collect();
        if gone.is_empty() {
            return;
        }
        // The formatted row stops at its last written cell, so the cells are
        // cleared to the terminal's default first.
        let formatted: Vec<Vec<u8>> = screen.rows_formatted(old.col, width).collect();
        let (first, last) = (gone[0], gone[gone.len() - 1]);
        for y in gone {
            cup(out, y, old.col);
            out.extend_from_slice(b"\x1b[0m");
            out.extend(std::iter::repeat_n(b' ', usize::from(width)));
            cup(out, y, old.col);
            out.extend_from_slice(&formatted[usize::from(y)]);
            self.painted.remove(&y);
        }
        self.note(|| {
            format!(
                "rows {first} to {last} written back from column {} over {width} columns",
                old.col
            )
        });
    }

    /// Pre-cut and sixel: writes back what the harness last wrote in the
    /// cells a card's pictures cover on the rows no copy in `best` will
    /// cover this paint: the rows a moved card left, or all of a card that
    /// left the screen. Its pictures blanked them, and a harness that
    /// redraws only the cells it changed (`OpenCode`) left a cell blank
    /// wherever the line scrolled there has the token's letter ("Pulled"
    /// lost "le" to "[tile:", "Said." its "i"). Runs before the blanks,
    /// which win on any row they take.
    fn give_back_left(&mut self, out: &mut Vec<u8>, best: &HashMap<String, Copy>) {
        if !matches!(self.route, Route::KittyPrecut | Route::Sixel) {
            return;
        }
        let rows = self.parser.screen().size().0;
        let covers: Vec<(u16, u16, u16, u16)> = best
            .iter()
            .filter_map(|(id, c)| {
                let cols = self.pictures.card(id)?.cols;
                Some((c.y, c.y + (c.hi - c.lo), c.col, c.col.saturating_add(cols)))
            })
            .collect();
        // Each picture on screen: first row, last row, column, width.
        let mut on: Vec<(u16, u16, u16, u16)> = self
            .strips
            .values()
            .flatten()
            .map(|s| (s.y, s.y + (s.hi - s.lo), s.col, s.width))
            .collect();
        if self.route == Route::Sixel {
            for (id, Placed { copy: c, .. }) in &self.placed {
                if let Some(card) = self.pictures.card(id) {
                    on.push((c.y, c.y + (c.hi - c.lo), c.col, card.cols));
                }
            }
        }
        let mut left: Vec<(u16, u16, u16)> = Vec::new();
        for (top, last, col, width) in on {
            let end = col.saturating_add(width);
            for y in top..=last {
                let covered = covers.iter().any(|&(top, last, from, to)| {
                    (top..=last).contains(&y) && col < to && from < end
                });
                if y < rows && !covered {
                    left.push((y, col, width));
                }
            }
        }
        left.sort_unstable();
        left.dedup();
        for (y, x, len) in left {
            self.write_back(out, y, x, len);
        }
    }

    /// Writes back the harness's cells under the placeholders of every
    /// placed card that left the screen or moved, on the rows no copy in
    /// `best` covers, and forgets the cards that left. Runs before the
    /// blanks and the draws, which win on any row they take: a card that
    /// lands on another card's old rows in the same paint keeps its
    /// placeholders rather than showing its block's tokens again.
    fn give_back_placed(&mut self, out: &mut Vec<u8>, best: &HashMap<String, Copy>) {
        let mut covers: Vec<(u16, u16, u16, u16)> = Vec::new();
        for (id, c) in best {
            if let Some(card) = self.pictures.card(id).filter(|card| card.rows >= c.hi) {
                let width = self.drawn_width(*c, &card);
                covers.push((c.y, c.y + (c.hi - c.lo), c.col, c.col.saturating_add(width)));
            }
        }
        let left: Vec<(String, Copy)> = self
            .placed
            .iter()
            .filter(|(id, p)| best.get(*id) != Some(&p.copy))
            .map(|(id, p)| (id.clone(), p.copy))
            .collect();
        for (id, old) in left {
            if !best.contains_key(&id) {
                self.placed.remove(&id);
            }
            if self.route == Route::KittyPlaceholders
                && let Some(card) = self.pictures.card(&id)
            {
                let end = old.col.saturating_add(card.cols);
                self.restore(out, old, card.cols, |y| {
                    covers.iter().any(|&(top, last, from, to)| {
                        (top..=last).contains(&y) && from <= old.col && end <= to
                    })
                });
            }
        }
    }

    /// Forgets the cards that left the screen, deleting their pre-cut
    /// pictures, with a trace line for each.
    fn drop_gone(&mut self, out: &mut Vec<u8>, best: &HashMap<String, Copy>) {
        let mut gone: Vec<String> = self
            .strips
            .keys()
            .filter(|k| !best.contains_key(*k))
            .cloned()
            .collect();
        // In card order, not the map's, as in `forget_placements`.
        gone.sort_unstable();
        for id in gone {
            let strips = self.strips.remove(&id).unwrap_or_default();
            for s in &strips {
                self.delete_strip(out, s, true);
            }
            // Its replaced rows still waiting have nothing left to stand
            // in for.
            self.bury_rows(out, &id, |_, _| false);
            // A card whose first rows had already left the conversation's
            // top, or a whole one whose last rows had left its foot, scrolled
            // away; one that had all of them lost its block's tokens on
            // screen, as when `OpenCode` drew the rows again as links.
            let total = self.pictures.card(&id).map_or(0, |c| c.rows);
            let foot = self.whole.contains(&id) && strips.last().is_some_and(|s| s.hi < total);
            if let Some(s) = strips.first() {
                let y = s.y;
                if s.lo > 1 || foot {
                    self.note(|| format!("{id} scrolled away; pictures deleted"));
                } else {
                    self.note(|| format!("{id} copy lost at screen row {y}; pictures deleted"));
                }
            }
        }
        // A cut still being made of a card gone is never placed; one made
        // is kept, should the card come back. A card not shown yet keeps
        // the cuts asked ahead for it (ADR-161).
        let gone: HashSet<String> = self
            .asked
            .values()
            .map(|c| &c.id)
            .chain(self.reels.keys())
            .filter(|id| !best.contains_key(*id) && self.shown.contains(*id))
            .cloned()
            .collect();
        for id in gone {
            self.drop_asked(&id);
        }
        self.replaced.retain(|id, _| best.contains_key(id));
        let strips = &self.strips;
        self.resized.retain(|id| strips.contains_key(id));
    }

    /// Places each of `early` (first screen row, column, last typed row)
    /// whose block is as tall as its card, and removes the early
    /// placements no longer called for.
    fn place_all_early(
        &mut self,
        out: &mut Vec<u8>,
        early: &HashMap<String, (i32, u16, u16)>,
        totals: &HashMap<String, u16>,
    ) {
        let mut ids: Vec<&String> = early.keys().collect();
        ids.sort();
        for id in ids {
            let (top, col, last) = early[id];
            if let Some(card) = self.pictures.card(id)
                && totals.get(id) == Some(&card.rows)
            {
                self.place_early(out, id, &card, top, col, last);
            }
        }
        let left: Vec<String> = self
            .early
            .keys()
            .filter(|k| !early.contains_key(*k))
            .cloned()
            .collect();
        for id in left {
            self.unplace_early(out, &id);
        }
    }

    /// Cards still being typed: the copy that starts at the block's first
    /// row, unless the harness folded it ("… +20 lines" right under it),
    /// as its first screen row, column and last typed row. A whole card
    /// whose entrance still plays keeps its early placement, following its
    /// block, since handing over mid-entrance left the prototype's picture
    /// stuck on an early frame.
    fn early_copies(
        &self,
        copies: &Copies,
        best: &HashMap<String, Copy>,
        cells: &[Vec<char>],
        rows: u16,
    ) -> HashMap<String, (i32, u16, u16)> {
        let mut early: HashMap<String, (i32, u16, u16)> = HashMap::new();
        for ((id, _, col), members) in copies {
            let (lo, first_y) = members[0];
            let (hi, last_y) = members[members.len() - 1];
            let contiguous = members
                .windows(2)
                .all(|w| w[1].0 == w[0].0 + 1 && w[1].1 == w[0].1 + 1);
            // A card placed early follows its block when the harness scrolls
            // the block's first rows off the top before its last is typed.
            let scrolled = lo > 1 && first_y == 0 && self.early.contains_key(id);
            if self.whole.contains(id)
                || (lo != 1 && !scrolled)
                || !contiguous
                || (last_y + 1 < rows && folded(&cells[usize::from(last_y + 1)]))
            {
                continue;
            }
            let col = u16::try_from(*col).unwrap_or(u16::MAX);
            let top = i32::from(first_y) - i32::from(lo) + 1;
            // The copy typed furthest wins.
            if early
                .get(id)
                .is_none_or(|(t, _, l)| i32::from(*l) - t < i32::from(hi) - 1)
            {
                early.insert(id.clone(), (top, col, last_y));
            }
        }
        for (id, copy) in best {
            // A block typed whole in one go plays its entrance over it too.
            let ready = !self.early.contains_key(id)
                && copy.lo == 1
                && self
                    .entrances
                    .get(id)
                    .is_some_and(|e| e.state == Play::Ready);
            if ready || (self.early.contains_key(id) && self.playing(id)) {
                let top = i32::from(copy.y) - i32::from(copy.lo) + 1;
                early.insert(id.clone(), (top, copy.col, copy.y + (copy.hi - copy.lo)));
            }
        }
        early
    }

    /// Sends card `id` to kitty once, with a virtual placement its
    /// placeholder cells draw through, and in kitty queues its entrance as
    /// an animation of its own (the settled card, the entrance from its
    /// first visible frame, the settled card) for [`Painter::flush`] to
    /// send a frame at a time.
    fn upload(&mut self, out: &mut Vec<u8>, id: &str, card: &CardInfo) {
        if !self.uploaded.insert(id.to_string()) {
            return;
        }
        let at = out.len();
        out.extend(kitty::virtual_png(
            self.cards.id(id),
            &card.png,
            card.cols,
            card.rows,
        ));
        let bytes = out.len() - at;
        self.note(|| format!("{id} sent settled, {bytes} bytes"));
        if !self.motion || card.frames < 3 || self.shown.contains(id) {
            return;
        }
        let frames = self.pictures.frames(id);
        let Some((settled, [_, entrance @ ..])) = frames.split_last() else {
            return;
        };
        let Some(size_px) = tiles_term::image::png_size(settled) else {
            return;
        };
        // Kitty moves on one frame per redraw once a frame's time has
        // passed; a gap 10 ms short of it moves on at every redraw
        // (prototype, open/render/motion.py).
        let gap = u32::from(card.frame_ms).saturating_sub(10).max(1);
        let image = self.take_image_id();
        let made = |bytes| (id.to_string(), Queued::Made(bytes));
        self.outbox
            .push_back(made(kitty::transmit_png(image, settled)));
        for frame in entrance {
            self.outbox
                .push_back(made(kitty::frame_png(image, frame, gap)));
        }
        self.outbox
            .push_back(made(kitty::frame_png(image, settled, gap)));
        let last = u32::try_from(entrance.len()).unwrap_or(u32::MAX - 2) + 2;
        self.sending.insert(
            id.to_string(),
            Entrance {
                image,
                size_px,
                last,
                frame_ms: u32::from(card.frame_ms.max(1)),
                shown: 1,
                state: Play::Ready,
                queued: self.now,
            },
        );
    }

    /// Sends each card drawn again under its id, once it is no longer
    /// placed early or playing its entrance: the new picture and its
    /// virtual placement under the card's image id, which kitty puts in
    /// place of the old under every placeholder cell already drawn. A card
    /// not sent yet goes out new when its block shows.
    fn swap(&mut self, out: &mut Vec<u8>) {
        let mut wait = Vec::new();
        for id in std::mem::take(&mut self.redrawn) {
            if !self.uploaded.contains(&id) {
                continue;
            }
            if self.early.contains_key(&id) || self.playing(&id) {
                wait.push(id);
                continue;
            }
            self.settle(out, &id);
            if let Some(card) = self.pictures.card(&id) {
                out.extend(kitty::virtual_png(
                    self.cards.id(&id),
                    &card.png,
                    card.cols,
                    card.rows,
                ));
            }
        }
        self.redrawn = wait;
    }

    /// Writes queued entrance frames, about [`SEND_BUDGET`] bytes less what
    /// pre-cut cards placed again for a move took since the last call, and
    /// at least one frame when nothing did; a card whose last frame goes
    /// out can play.
    fn flush(&mut self, out: &mut Vec<u8>) {
        let mut budget = SEND_BUDGET.saturating_sub(std::mem::take(&mut self.spent));
        while let Some((_, queued)) = self.outbox.front_mut() {
            let bytes = queued.bytes();
            if budget < SEND_BUDGET && bytes.len() > budget {
                break;
            }
            let bytes = std::mem::take(bytes);
            let Some((id, _)) = self.outbox.pop_front() else {
                break;
            };
            budget = budget.saturating_sub(bytes.len());
            out.extend(bytes);
            if let Some(r) = self.reels.get_mut(&id) {
                r.sent += 1;
            }
            if self.outbox.iter().any(|(i, _)| *i == id) {
                continue;
            }
            if self.reels.contains_key(&id) {
                self.note(|| format!("{id} entrance in the terminal"));
            }
            if let Some(e) = self.sending.remove(&id) {
                self.note(|| format!("{id} entrance in the terminal"));
                self.entrances.insert(id, e);
            }
        }
    }

    /// Card `id` shows settled: its entrance, sent or not, is dropped.
    fn settle(&mut self, out: &mut Vec<u8>, id: &str) {
        if !self.shown.insert(id.to_string()) {
            return;
        }
        let queued = self.outbox.len();
        self.outbox.retain(|(i, _)| i != id);
        let dropped = queued - self.outbox.len();
        if let Some(e) = self.sending.remove(id).or_else(|| {
            self.entrances
                .get(id)
                .filter(|e| e.state == Play::Ready)
                .copied()
        }) {
            self.entrances.remove(id);
            self.delete_image(out, e.image);
            self.note(|| format!("{id} shown settled; entrance dropped, {dropped} frames unsent"));
        }
    }

    /// Starts card `id`'s entrance the first time the card shows: on its
    /// first visible frame ([`one_frame_in`]), its clock running now or once
    /// the harness's synchronized update ends, since kitty shows nothing new
    /// until then.
    fn start(&mut self, out: &mut Vec<u8>, id: &str) {
        let (now, sync) = (self.now, self.tracker.harness_sync);
        let Some(e) = self.entrances.get_mut(id) else {
            return;
        };
        if e.state != Play::Ready {
            return;
        }
        let first = e.frame_at(Duration::from_millis(u64::from(e.frame_ms)));
        out.extend(kitty::show_frame(e.image, first));
        e.shown = first;
        e.state = if sync {
            Play::Waiting(now)
        } else {
            Play::Playing(one_frame_in(now, e.frame_ms))
        };
        self.note(|| format!("{id} entrance cued, harness sync {sync}"));
    }

    fn playing(&self, id: &str) -> bool {
        self.entrances
            .get(id)
            .is_some_and(|e| matches!(e.state, Play::Waiting(_) | Play::Playing(_)))
    }

    /// Starts the clocks of entrances waiting on the harness, shows each
    /// playing entrance's frame for the time passed, stops those over on
    /// the settled card, and hands each card placed early over to its block
    /// once the block is whole and the entrance has played; handing over
    /// deletes the entrance's image, so kitty keeps one picture per card.
    fn step(&mut self, out: &mut Vec<u8>) {
        let (now, sync) = (self.now, self.tracker.harness_sync);
        let mut ids: Vec<&String> = self.entrances.keys().collect();
        ids.sort();
        let ids: Vec<String> = ids.into_iter().cloned().collect();
        for id in &ids {
            let Some(e) = self.entrances.get_mut(id) else {
                continue;
            };
            let image = e.image;
            let event = match e.state {
                Play::Waiting(since) if !sync || now.saturating_sub(since) >= SYNC_WAIT => {
                    e.state = Play::Playing(one_frame_in(now, e.frame_ms));
                    Some("entrance runs".to_string())
                }
                Play::Playing(since) if now.saturating_sub(since) >= e.length() => {
                    out.extend(kitty::show_frame(image, e.last));
                    e.state = Play::Done;
                    Some("entrance stopped on the settled card".to_string())
                }
                Play::Playing(since) => {
                    let frame = e.frame_at(now.saturating_sub(since));
                    (frame != e.shown).then(|| {
                        out.extend(kitty::show_frame(image, frame));
                        e.shown = frame;
                        format!("entrance frame {frame}")
                    })
                }
                _ => None,
            };
            if let Some(event) = event {
                self.note(|| format!("{id} {event}"));
            }
        }
        let over: Vec<String> = self
            .early
            .keys()
            .filter(|id| self.whole.contains(*id) && !self.playing(id))
            .cloned()
            .collect();
        for id in over {
            self.unplace_early(out, &id);
        }
    }

    /// Places the whole of card `id` over the rows its block will take,
    /// from screen row `top` (above the screen when negative) at column
    /// `col`, the block typed down to row `last`. Under it goes a backing
    /// in the conversation's colour, the card's exact size: its corners
    /// and margins are transparent, and the harness's line under the typed
    /// row (`OpenCode`'s "Build" line) showed through, stepping down a row
    /// at a time. It stops at the harness's own footer: the first row,
    /// from the third under the typed row, with a box border or a
    /// background of its own.
    fn place_early(
        &mut self,
        out: &mut Vec<u8>,
        id: &str,
        card: &CardInfo,
        top: i32,
        col: u16,
        last: u16,
    ) {
        let first = u16::try_from(top.max(0)).unwrap_or(u16::MAX);
        let typed = (first..=last).map(|y| {
            let row = i32::from(y) - top + 1;
            (y, u16::try_from(row).unwrap_or(0))
        });
        let width = card.cols.min(self.free_cols(col, typed));
        let screen = self.parser.screen();
        let (rows, _) = screen.size();
        if width == 0 || card.rows == 0 || first >= rows {
            return;
        }
        let bg = beside(screen, first, col, usize::from(card.cols));
        let end = i32::from(rows).min(top + i32::from(card.rows));
        let bottom = footer(screen, (col, width), bg, i32::from(last) + 1, end);
        let covered = u16::try_from(bottom - i32::from(first)).unwrap_or(0);
        if covered == 0 {
            return;
        }
        self.upload(out, id, card);
        let before = self.early.get(id).copied();
        // The entrance when it is in the terminal, else the settled card,
        // which then stays: an entrance arriving later is dropped.
        let (image, (px_w, px_h)) = match (before, self.entrances.get(id)) {
            (Some(e), Some(a)) if e.image == a.image => (a.image, a.size_px),
            (None, Some(a)) if a.state == Play::Ready => (a.image, a.size_px),
            _ => (self.cards.id(id), card.size_px),
        };
        if image == self.cards.id(id) {
            self.settle(out, id);
        }
        let per_row = f64::from(px_h) / f64::from(card.rows);
        let px = |v: f64| u32::try_from(whole_px(v)).unwrap_or(0);
        let crop_y = px(f64::from(i32::from(first) - top) * per_row).min(px_h);
        let crop_h = px(f64::from(bottom - top) * per_row)
            .min(px_h)
            .saturating_sub(crop_y);
        let crop_w = px(f64::from(width) * f64::from(px_w) / f64::from(card.cols)).min(px_w);
        let color = rgb(bg, self.default_bg);
        let at = Spot {
            row: first,
            col,
            rows: covered,
            crop_y,
            crop_h,
            color,
        };
        if image != self.cards.id(id) {
            self.start(out, id);
        }
        if before.is_some_and(|e| e.at == at) {
            return;
        }
        if before.is_none() {
            let what = if image == self.cards.id(id) {
                "settled"
            } else {
                "with its entrance"
            };
            self.note(|| {
                format!(
                    "{id} placed early {what} at row {first}, {covered} rows by {width} columns"
                )
            });
        }
        let mask = before.map_or_else(|| self.take_image_id(), |e| e.mask);
        let backing = match color {
            Some(c) if before.map(|e| e.at.color) != Some(color) => self
                .pictures
                .flat_png(px_w, px_h, c)
                .map(|png| kitty::transmit_png(mask, &png)),
            _ => None,
        };
        let crop = kitty::Crop {
            x: 0,
            y: crop_y,
            w: crop_w,
            h: crop_h,
        };
        if let Some(bytes) = backing {
            // Its data is the new backing's now.
            self.unfreed.remove(&mask);
            out.extend(bytes);
        } else if color.is_none() && before.is_some() {
            self.delete_image(out, mask);
        }
        cup(out, first, col);
        if color.is_some() {
            out.extend(kitty::place(mask, 1, width, covered, 1, Some(crop)));
        }
        out.extend(kitty::place(
            image,
            EARLY_PLACEMENT,
            width,
            covered,
            2,
            Some(crop),
        ));
        self.early.insert(id.to_string(), Early { at, mask, image });
    }

    /// Removes card `id`'s early placement and its backing, and the
    /// entrance's image once it has played.
    fn unplace_early(&mut self, out: &mut Vec<u8>, id: &str) {
        if let Some(early) = self.early.remove(id) {
            self.note(|| format!("{id} early placement removed"));
            out.extend(kitty::delete_placement(early.image, EARLY_PLACEMENT));
            self.delete_image(out, early.mask);
            if early.image != self.cards.id(id) {
                self.entrances.remove(id);
                self.delete_image(out, early.image);
            }
        }
    }

    /// Card `id`'s rows `copy.lo` to `copy.hi` as a sixel picture of its
    /// own, its left `width` columns, and the image id it goes under.
    fn picture(
        &mut self,
        id: &str,
        card: &CardInfo,
        copy: Copy,
        width: u16,
    ) -> Option<(u32, Vec<u8>)> {
        let count = copy.hi - copy.lo + 1;
        let image = self.take_image_id();
        let fill = self.sixel_fill;
        let under = rgb(
            self.around(copy.y, copy.col, usize::from(card.cols)),
            self.default_bg,
        );
        let bytes = self
            .pictures
            .band(id, copy.lo - 1, count)
            .map(|b| left_part(b, width, card.cols))
            .map(|b| {
                if fill {
                    sixel::encode_filled(&b, under)
                } else {
                    sixel::encode(&b)
                }
            })?;
        Some((image, bytes))
    }

    /// Pre-cut: the cut `cut` as made, if it is; else asks the cutter for
    /// it, once, before the cuts ahead when `owed`, in place of the card's
    /// owed cuts still waiting and its cuts ahead still waiting for other
    /// rows: a card moved since needs only this one and those ahead of it.
    /// Owed, one asked ahead and still waiting becomes owed. A cut that gave
    /// nothing is had as no PNG and not asked for again.
    fn cut(&mut self, cut: &Cut, owed: bool) -> Option<Rc<Vec<Vec<u8>>>> {
        if let Some((_, pngs)) = self
            .made
            .get(&cut.id)
            .and_then(|m| m.iter().rev().find(|(c, _)| c == cut))
        {
            return Some(Rc::clone(pngs));
        }
        if let Some(ticket) = self
            .asked
            .iter()
            .find_map(|(t, c)| (c == cut).then_some(*t))
        {
            if owed {
                for ticket in self.cutter.supersede(cut, Some(ticket)) {
                    self.asked.remove(&ticket);
                }
            }
            return None;
        }
        let Some(work) = self.pictures.cut_work(cut) else {
            self.keep_made(cut.clone(), Vec::new());
            return Some(Rc::new(Vec::new()));
        };
        if owed {
            for ticket in self.cutter.supersede(cut, None) {
                self.asked.remove(&ticket);
            }
        }
        if let Some(ticket) = self.cutter.ask(cut, owed, work) {
            self.asked.insert(ticket, cut.clone());
            let (rows, frame) = (cut.first + 1..=cut.first + cut.count, cut.frame);
            self.note(|| format!("{} rows {rows:?} of {frame:?} asked of the cutter", cut.id));
        }
        None
    }

    /// Pre-cut: keeps `pngs`, cut `cut` as made, the card's oldest made
    /// going past [`MADE_PER_CARD`].
    fn keep_made(&mut self, cut: Cut, pngs: Vec<Vec<u8>>) {
        if self.made.len() >= MADE_CARDS && !self.made.contains_key(&cut.id) {
            let strips = &self.strips;
            self.made.retain(|id, _| strips.contains_key(id));
        }
        let made = self.made.entry(cut.id.clone()).or_default();
        made.retain(|(c, _)| *c != cut);
        if made.len() >= MADE_PER_CARD {
            made.remove(0);
        }
        made.push((cut, Rc::new(pngs)));
    }

    /// Pre-cut: takes the cuts the cutter has made since the last call into
    /// [`Painter::made`]. One no longer asked for, its card gone or drawn
    /// again since, is dropped, never placed. Any taken calls for a paint
    /// at the next tick, which places its rows.
    fn take_cuts(&mut self) {
        for (ticket, pngs) in self.cutter.take() {
            let Some(cut) = self.asked.remove(&ticket) else {
                continue;
            };
            let (rows, frame) = (cut.first + 1..=cut.first + cut.count, cut.frame);
            self.note(|| format!("{} rows {rows:?} of {frame:?} cut", cut.id));
            self.keep_made(cut, pngs.unwrap_or_default());
            self.deferred = true;
        }
    }

    /// Waits until the cutter has made every cut asked of it; the next paint
    /// or tick takes them.
    #[cfg(test)]
    fn settle_cuts(&self) {
        self.cutter.settle();
    }

    /// Pre-cut: forgets card `id`'s cuts, made and asked: it was drawn
    /// again, so none of its old picture is placed.
    fn forget_cuts(&mut self, id: &str) {
        self.made.remove(id);
        self.drop_asked(id);
    }

    /// Pre-cut: drops the cuts of card `id` still being made, so none is
    /// placed, and lets its entrance's clock go on: the card left the
    /// screen.
    fn drop_asked(&mut self, id: &str) {
        if let Some(r) = self.reels.get_mut(id) {
            r.held = None;
        }
        for ticket in self.cutter.forget(Some(id)) {
            self.asked.remove(&ticket);
        }
        self.asked.retain(|_, c| c.id != id);
    }

    /// Pre-cut: every row of card `id`'s picture, or of its entrance frame
    /// `frame`, a PNG a row, cut once on the cutter's thread; `None` until
    /// made or when it cannot be had.
    fn made_rows(
        &mut self,
        id: &str,
        card: &CardInfo,
        frame: Option<u16>,
        owed: bool,
    ) -> Option<Rc<Vec<Vec<u8>>>> {
        self.rows_cut(id, card, frame, owed).ok().flatten()
    }

    /// As [`Painter::made_rows`], with `Err` when the rows cannot be had:
    /// the card's files are gone or are not the card's size.
    fn rows_cut(
        &mut self,
        id: &str,
        card: &CardInfo,
        frame: Option<u16>,
        owed: bool,
    ) -> Result<Option<Rc<Vec<Vec<u8>>>>, ()> {
        let cut = Cut {
            id: id.to_string(),
            frame,
            first: 0,
            count: card.rows,
        };
        match self.cut(&cut, owed) {
            Some(rows) if rows.len() == usize::from(card.rows) => Ok(Some(rows)),
            Some(_) => Err(()),
            None => Ok(None),
        }
    }

    /// Pre-cut: card `id`'s rows `piece.lo` to `piece.hi`, its left `width`
    /// columns, as one picture a row, each under an image id of its own,
    /// placed from screen row `piece.y` down, all at one stacking order
    /// above every picture placed before: the image ids, from `piece.lo`
    /// down, and the bytes, which move the cursor to each row. A row is
    /// encoded once and sent again as it is while the card moves or is cut.
    fn rows_picture(
        &mut self,
        id: &str,
        card: &CardInfo,
        piece: Copy,
        width: u16,
    ) -> Option<(Vec<u32>, Vec<u8>)> {
        let all = self.made_rows(id, card, None, true)?;
        let z = self.take_z();
        let mut images = Vec::new();
        let mut out = Vec::new();
        for (y, row) in (piece.y..).zip(piece.lo..=piece.hi) {
            let png = all.get(usize::from(row - 1))?;
            let image = self.take_image_id();
            self.goto(&mut out, y, piece.col);
            let cut = row_crop(card, width, row);
            out.extend(kitty::show_png_over(image, png, width, 1, cut, z));
            images.push(image);
        }
        Some((images, out))
    }

    /// Pre-cut: the crisp card's rows `piece.lo` to `piece.hi`, a picture a
    /// row ([`Painter::rows_picture`]), or, before they are made, the
    /// whole card as one ([`Painter::whole_picture`]): their image ids, the
    /// bytes, and whether it is the one picture of the whole card.
    fn settled_picture(
        &mut self,
        id: &str,
        card: &CardInfo,
        piece: Copy,
        width: u16,
    ) -> Option<(Vec<u32>, Vec<u8>, bool)> {
        match self.rows_picture(id, card, piece, width) {
            Some((images, bytes)) => Some((images, bytes, false)),
            None => self.whole_picture(card, piece, width),
        }
    }

    /// Pre-cut: the whole card as one picture, `width` columns of it, at
    /// screen row `piece.y`, when `piece` is every row of the card and its
    /// rows are not made yet, as for a card typed as soon as it reached the
    /// cache: so it shows at once, as before ADR-161, and goes up a picture
    /// a row from its next placement. Its image id, as the one of a strip
    /// `whole`, and the bytes; `None` for any other piece.
    fn whole_picture(
        &mut self,
        card: &CardInfo,
        piece: Copy,
        width: u16,
    ) -> Option<(Vec<u32>, Vec<u8>, bool)> {
        if piece.lo != 1 || piece.hi != card.rows {
            return None;
        }
        let cut = left_crop(card, width, card.size_px.1);
        let image = self.take_image_id();
        let z = self.take_z();
        let mut out = Vec::new();
        self.goto(&mut out, piece.y, piece.col);
        out.extend(kitty::show_png_over(
            image, &card.png, width, card.rows, cut, z,
        ));
        Some((vec![image], out, true))
    }

    /// [`Painter::draw`] on the placeholder route: the card's placeholder
    /// cells over the copy's rows, `width` columns of them.
    #[allow(clippy::too_many_arguments)] // The draw's own state, passed on whole.
    fn draw_placeholders(
        &mut self,
        out: &mut Vec<u8>,
        id: &str,
        copy: Copy,
        card: &CardInfo,
        sigs: &[u64],
        width: u16,
        moved: bool,
    ) {
        let visible = copy.hi - copy.lo + 1;
        if !self.placed.contains_key(id) {
            self.note(|| format!("{id} drawn in its block at row {}", copy.y));
        }
        self.upload(out, id, card);
        let ready = self
            .entrances
            .get(id)
            .is_some_and(|e| e.state == Play::Ready);
        if !self.early.contains_key(id) && (!self.motion || !ready || copy.lo != 1) {
            self.settle(out, id);
        }
        // Cells past `width` are the harness's own: a card cut there
        // shows its left part rather than drawing over a panel.
        let lines = kitty::placeholder_rows(self.cards.id(id), width, card.rows);
        for i in 0..visible {
            let y = copy.y + i;
            if self.painted.get(&y) == Some(&sigs[usize::from(y)]) && !moved {
                continue;
            }
            cup(out, y, copy.col);
            out.extend(self.surround(y, copy.col, usize::from(card.cols)));
            out.extend_from_slice(lines[usize::from(copy.lo + i - 1)].as_bytes());
            self.painted.insert(y, sigs[usize::from(y)]);
        }
        let screen = self.parser.screen();
        if !screen.alternate_screen() {
            let text = (copy.y..copy.y + visible)
                .filter_map(|y| {
                    (0..screen.size().1)
                        .rev()
                        .find(|&x| screen.cell(y, x).is_some_and(vt100::Cell::has_contents))
                })
                .map(|x| x + 1)
                .max()
                .unwrap_or(0);
            let reach = copy.col.saturating_add(width).max(text);
            let image = self.cards.id(id);
            let (_, widest) = self.wide.entry(image).or_insert((id.to_string(), 0));
            *widest = (*widest).max(reach);
            if width < card.cols && copy.col.saturating_add(width) >= screen.size().1 {
                self.edge_cut.insert(image);
            }
        }
        // Remembered so an unchanged card is not repainted; placeholder
        // images are deleted only when a narrowing cuts them
        // ([`Painter::rewrap`]), since scrollback still shows them.
        self.placed.insert(
            id.to_string(),
            Placed {
                copy,
                image: self.cards.id(id),
                width,
                card_cols: card.cols,
            },
        );
    }

    /// Pre-cut, per tick: queues the entrances of new cards, sends queued
    /// frames, and while an entrance plays, a moved card waits or a block
    /// has just stalled paints the screen again, so the frame for the time
    /// passed, the card in its new place, or the card cut to its typed rows
    /// goes up.
    fn tick_precut(&mut self, out: &mut Vec<u8>) {
        self.bury(out);
        self.split_whole();
        for id in std::mem::take(&mut self.preload) {
            if let Some(card) = self.pictures.card(&id) {
                self.send_reel(&id, &card);
            }
        }
        // Cards drawn again under their id change only in kitty (ADR-021);
        // a cut of one, made or being made, is of its old picture.
        for id in self.pictures.redrawn() {
            self.forget_cuts(&id);
        }
        self.flush(out);
        let now = self.now;
        let gone: Vec<String> = self
            .reels
            .iter()
            .filter(|(id, r)| r.over(now) && !self.strips.contains_key(*id))
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            self.retire_reel(out, &id);
        }
        let playing = self.reels.values().any(|r| r.since.is_some());
        if (playing || self.deferred || self.stalled()) && !self.tracker.harness_sync {
            self.deferred = false;
            out.extend(self.paint_now(&[]));
        }
        // An entrance that ended in the paint deleted its last frames.
        self.free_unfreed(out, false);
    }

    /// Pre-cut: a card placed whole ([`Painter::whole_picture`]) whose rows
    /// are now made goes up again where it stands, a picture a row, at the
    /// tick's paint, and the whole picture a tick later under them: so a
    /// move from then on leaves no edge (ADR-161).
    fn split_whole(&mut self) {
        let whole: Vec<String> = self
            .strips
            .iter()
            .filter(|(_, s)| s.iter().any(|s| s.whole))
            .map(|(id, _)| id.clone())
            .collect();
        for id in whole {
            if let Some(card) = self.pictures.card(&id)
                && self.made_rows(&id, &card, None, true).is_some()
            {
                self.resized.insert(id);
                self.deferred = true;
            }
        }
    }

    /// Pre-cut: gives card `id`'s entrance frames from the first visible
    /// one image ids of their own and queues them for [`Painter::flush`],
    /// once, unless the card has already shown settled. Sending each frame
    /// as it is placed, they count as in the terminal now and none is
    /// placed from ahead.
    fn send_reel(&mut self, id: &str, card: &CardInfo) {
        if self.shown.contains(id) || self.reels.contains_key(id) {
            return;
        }
        // The crisp card's rows, cut ahead (ADR-161): a card in the cache
        // before its block is typed goes up at its first row, and one shown
        // before its entrance is in the terminal at once.
        let _ = self.made_rows(id, card, None, false);
        if card.frames < 3 {
            return;
        }
        let n = usize::from(card.frames) - 2;
        // Each frame's rows, cut ahead on the cutter's thread; the entrance
        // is queued once all are made.
        let mut frames = Vec::with_capacity(n);
        if self.ahead {
            let mut ready = true;
            for f in 1..=n {
                let Ok(f) = u16::try_from(f) else { return };
                match self.rows_cut(id, card, Some(f), false) {
                    Ok(Some(rows)) => frames.push(rows),
                    Ok(None) => ready = false,
                    // A frame that cannot be had: the card shows settled.
                    Err(()) => return,
                }
            }
            if !ready {
                self.preload.push(id.to_string());
                return;
            }
        }
        self.queue_reel(id, card, self.ahead.then_some(frames));
    }

    /// Pre-cut: gives card `id`'s entrance frames image ids of their own,
    /// with `frames`, each frame's rows made, queued for
    /// [`Painter::flush`]; with none, each frame is cut and placed at its
    /// tick under ids taken then ([`Painter::frame_picture`]), so none is
    /// taken here.
    fn queue_reel(&mut self, id: &str, card: &CardInfo, frames: Option<Vec<Rc<Vec<Vec<u8>>>>>) {
        let n = usize::from(card.frames).saturating_sub(2);
        let rows = if frames.is_some() { card.rows } else { 0 };
        let images: Vec<Vec<u32>> = (0..n)
            .map(|_| (0..rows).map(|_| self.take_image_id()).collect())
            .collect();
        let ahead = frames.is_some();
        let sent = if let Some(frames) = frames {
            // Encoded as the tick's budget sends each, not all now.
            for (frame, rows) in images.iter().cloned().zip(frames) {
                let make = move || {
                    frame
                        .iter()
                        .zip(rows.iter())
                        .flat_map(|(image, png)| kitty::transmit_png(*image, png))
                        .collect()
                };
                self.outbox
                    .push_back((id.to_string(), Queued::Later(Box::new(make))));
            }
            0
        } else {
            n
        };
        self.reels.insert(
            id.to_string(),
            Reel {
                images,
                sent,
                used: vec![!ahead; n],
                reached: 0,
                frame_ms: u32::from(card.frame_ms.max(1)),
                since: None,
                queued: self.now,
                held: None,
            },
        );
        self.note(|| format!("{id} entrance of {n} frames queued"));
    }

    /// Pre-cut: the entrance frame card `id` shows now, `None` for the
    /// crisp card. The card's first showing starts its entrance's clock,
    /// or, when its frames have not all reached the terminal, drops the
    /// entrance; a card with no entrance then never gets one.
    fn reel_frame(&mut self, out: &mut Vec<u8>, id: &str) -> Option<u16> {
        let now = self.now;
        if !self.shown.contains(id)
            && !self.reels.contains_key(id)
            && let Some(at) = self.preload.iter().position(|p| p == id)
        {
            // Shown before its entrance is in the terminal: it stays
            // settled, and its frames are never placed.
            self.preload.remove(at);
            self.note(|| format!("{id} shown settled before its entrance was cut"));
        }
        self.shown.insert(id.to_string());
        let r = self.reels.get_mut(id)?;
        if let Some(since) = r.since {
            return r.frame_at(r.held.unwrap_or(now).saturating_sub(since));
        }
        if r.sent < r.images.len() {
            let why = format!("{} of {} frames in the terminal", r.sent, r.images.len());
            self.drop_reel(out, id, &why);
            return None;
        }
        let since = one_frame_in(now, r.frame_ms);
        r.since = Some(since);
        let frame = r.frame_at(now.saturating_sub(since));
        self.note(|| format!("{id} entrance starts"));
        frame
    }

    /// Pre-cut: card `id`'s entrance frame waits for its cut: the
    /// entrance's clock stands from now until that frame goes up, so every
    /// frame still shows its time, as on foot (ADR-144).
    fn hold_reel(&mut self, id: &str) {
        let now = self.now;
        if let Some(r) = self.reels.get_mut(id)
            && r.since.is_some()
            && r.held.is_none()
        {
            r.held = Some(now);
            self.note(|| format!("{id} entrance waits for its cut"));
        }
    }

    /// Pre-cut: card `id`'s entrance frame went up: a clock that stood for
    /// its cut goes on from where it stood.
    fn resume_reel(&mut self, id: &str) {
        let now = self.now;
        if let Some(r) = self.reels.get_mut(id)
            && let Some(held) = r.held.take()
        {
            r.since = r.since.map(|since| since + now.saturating_sub(held));
        }
    }

    /// Pre-cut: drops card `id`'s entrance, for the reason `why` the trace
    /// gives: its unsent frames, and those in the terminal never placed,
    /// whose ids go back ([`Painter::delete_row`]); one placed goes with
    /// its strip, as the crisp card replaces it ([`Painter::replace`]).
    fn drop_reel(&mut self, out: &mut Vec<u8>, id: &str, why: &str) {
        let queued = self.outbox.len();
        self.outbox.retain(|(i, _)| i != id);
        let unsent = queued - self.outbox.len();
        if let Some(r) = self.reels.remove(id) {
            for (frame, used) in r.images[..r.sent].iter().zip(&r.used) {
                if !used {
                    for image in frame {
                        self.delete_row(out, *image, true);
                    }
                }
            }
            // Frames taken off the queue never reached the terminal: their
            // ids go straight back.
            self.free_images
                .extend(r.images[r.sent..].iter().flatten().copied());
        }
        self.note(|| {
            format!("{id} shown settled; entrance dropped: {why}, {unsent} frames unsent")
        });
    }

    /// Pre-cut: forgets card `id`'s entrance once it is over, deleting
    /// every frame in the terminal never placed, whose ids go back
    /// ([`Painter::delete_row`]); those placed went with their strips.
    fn retire_reel(&mut self, out: &mut Vec<u8>, id: &str) {
        if let Some(r) = self.reels.remove(id) {
            if self.ahead {
                for (frame, used) in r.images[..r.sent].iter().zip(&r.used) {
                    if !used {
                        for image in frame {
                            self.delete_row(out, *image, true);
                        }
                    }
                }
            }
            self.note(|| format!("{id} entrance over"));
        }
    }

    /// Pre-cut: the pictures of card rows `piece.lo` to `piece.hi` showing
    /// entrance frame `frame`, `width` columns, one a row from screen row
    /// `piece.y` down: the frame they show, their image ids and their
    /// bytes. The frame sent ahead is placed when it is
    /// the whole card and has not been placed before; else the frame's rows
    /// are sent now. A whole card's frame already placed whose rows are too
    /// large to send in a tick, as a moved dashboard's are, gives way to
    /// the next frame sent ahead and never placed, ahead of its turn, so
    /// the entrance goes on. Else why the frame cannot be shown.
    fn frame_picture(
        &mut self,
        id: &str,
        card: &CardInfo,
        piece: Copy,
        width: u16,
        frame: u16,
    ) -> Result<Option<FramePlaced>, String> {
        let whole = piece.lo == 1 && piece.hi == card.rows;
        let missing = || format!("frame {frame} cannot be had");
        let i = usize::from(frame).checked_sub(1).ok_or_else(missing)?;
        // The first frame from `from` sent ahead and never placed.
        let free = |r: &Reel, from: usize| (from..r.sent.min(r.used.len())).find(|j| !r.used[*j]);
        if whole && self.reels.get(id).and_then(|r| free(r, i)) == Some(i) {
            return self
                .place_frame(id, i, piece, width)
                .map(Some)
                .ok_or_else(missing);
        }
        // Every row of the frame, cut on the cutter's thread a PNG a row;
        // the next frame's ahead.
        if let Some(next) = (frame.saturating_add(2) < card.frames).then_some(frame + 1) {
            let _ = self.made_rows(id, card, Some(next), false);
        }
        let Some(all) = self
            .rows_cut(id, card, Some(frame), true)
            .map_err(|()| missing())?
        else {
            return Ok(None);
        };
        let rows = &all[usize::from(piece.lo - 1)..usize::from(piece.hi)];
        let size: usize = rows.iter().map(Vec::len).sum();
        if size <= SEND_BUDGET {
            let z = self.take_z();
            let mut images = Vec::with_capacity(rows.len());
            let mut out = Vec::new();
            for (y, png) in (piece.y..).zip(rows) {
                let image = self.take_image_id();
                self.goto(&mut out, y, piece.col);
                out.extend(kitty::show_png_over(image, png, width, 1, None, z));
                images.push(image);
            }
            return Ok(Some((frame, images, out)));
        }
        let next = self
            .reels
            .get(id)
            .filter(|_| whole)
            .and_then(|r| free(r, i + 1));
        match next.and_then(|j| self.place_frame(id, j, piece, width)) {
            Some(placed) => Ok(Some(placed)),
            None => Err(format!("frame {frame} is {size} bytes")),
        }
    }

    /// Pre-cut: places card `id`'s entrance frame `i` (from 0), sent ahead,
    /// a row a picture from screen row `piece.y` down, `width` columns, and
    /// records it placed: the frame it shows, from 1, its image ids and its
    /// bytes.
    fn place_frame(&mut self, id: &str, i: usize, piece: Copy, width: u16) -> Option<FramePlaced> {
        let frame = u16::try_from(i + 1).ok()?;
        let z = self.take_z();
        let r = self.reels.get_mut(id)?;
        let images = r.images.get(i)?.clone();
        r.used[i] = true;
        r.reached = r.reached.max(frame);
        let mut out = Vec::new();
        for (y, image) in (piece.y..).zip(&images) {
            self.goto(&mut out, y, piece.col);
            out.extend(kitty::place(*image, 1, width, 1, z, None));
        }
        Some((frame, images, out))
    }

    /// Blanks screen rows `ys` from column `col`, `width` columns, on the
    /// background around a card `cols` wide.
    fn blank_rows(
        &mut self,
        out: &mut Vec<u8>,
        ys: std::ops::Range<u16>,
        col: u16,
        cols: u16,
        width: u16,
        sigs: &[u64],
    ) {
        for y in ys {
            self.goto(out, y, col);
            out.extend(self.surround(y, col, usize::from(cols)));
            out.extend(std::iter::repeat_n(b' ', usize::from(width)));
            self.painted.insert(y, sigs[usize::from(y)]);
        }
    }

    /// Pre-cut: notes screen rows `ys`, blanked from column `col` over
    /// `width` columns where no strip of their card stands, as while its
    /// rows are cut or its move waits for the tick, among the cells the
    /// paint blanked, so they are given back as soon as no copy covers
    /// them ([`Painter::unblank`]): a card that leaves before it goes up
    /// has no strip to give them back by ([`Painter::give_back_left`]).
    fn blanked_bare(&mut self, ys: std::ops::Range<u16>, col: u16, width: u16) {
        self.blanked.extend(ys.map(|y| (y, col, width)));
    }

    /// Pre-cut: card `id`, moved again in a tick it was placed in, waits
    /// for the tick's paint, which places it; its rows of frame `frame` are
    /// asked for now, so that they are made by then.
    fn defer(&mut self, id: &str, card: &CardInfo, frame: Option<u16>) {
        self.deferred = true;
        let _ = self.made_rows(id, card, frame, true);
    }

    /// [`Painter::draw`] on the pre-cut route: the copy's rows as strips.
    /// A block still being typed reaches the rows it will take on screen
    /// ([`Painter::growing`]), so its first row places the whole card and
    /// the rows typed under it place nothing; a copy that reaches further
    /// than the strips in place gets one more under them. When the card
    /// moved, lost rows off the top, changed width, moved on to its
    /// entrance's next frame, or the terminal changed size, one strip of
    /// its visible rows goes up, a picture a row under new image ids, over
    /// the old ones, since Warp keeps old copies of a moved picture; an old
    /// row a body row of the new strip overlaps goes a tick later, since Warp
    /// shows nothing until it has decoded a new picture, and any other old
    /// row goes at once ([`Painter::replace`], ADR-161). A whole
    /// card in several strips goes up again as one. A card still being
    /// typed is placed again for a move at most once a [`TICK`]: a second
    /// move within the tick blanks its new rows, keeps its strips where
    /// they are and waits for the tick's paint; what a move sends counts
    /// against the frames' [`SEND_BUDGET`].
    fn draw_precut(
        &mut self,
        out: &mut Vec<u8>,
        id: &str,
        copy: Copy,
        card: &CardInfo,
        sigs: &[u64],
        width: u16,
    ) {
        let mut frame = if self.precut && width == card.cols {
            self.reel_frame(out, id)
        } else {
            if self.reels.contains_key(id) {
                let why = format!("cut to {width} of {} columns", card.cols);
                self.drop_reel(out, id, &why);
            }
            self.shown.insert(id.to_string());
            None
        };
        let top = i32::from(copy.y) - i32::from(copy.lo) + 1;
        let old = self.strips.remove(id).unwrap_or_default();
        // A whole card in several strips, or about to gain one, goes up
        // again as one strip once its entrance is over, at one stacking
        // order and from one place on screen.
        let grows = old.last().is_some_and(|s| copy.hi > s.hi);
        let merge = (old.len() > 1 || grows) && frame.is_none() && self.whole.contains(id);
        let stays = !old.is_empty()
            && !merge
            && !self.resized.contains(id)
            && old.first().is_some_and(|s| s.lo == copy.lo)
            && old.iter().all(|s| {
                s.top() == top
                    && s.col == copy.col
                    && s.width == width
                    && s.hi <= copy.hi
                    && s.frame == frame
            });
        let moved = !old.is_empty() && !stays && old.iter().all(|s| s.frame == frame);
        let paced = moved && !self.whole.contains(id);
        let tick = self.now.as_millis() / TICK.as_millis();
        let waits = paced && self.replaced.get(id) == Some(&tick);
        let from = match old.last() {
            Some(last) if stays => last.hi + 1,
            _ if waits => copy.hi + 1,
            _ => copy.lo,
        };
        // Typed rows under a strip already in place whose text the harness
        // rewrote are blanked again; the strip stands. Rows not typed yet
        // were blanked with the tokens ([`Painter::blank_tokens`]).
        let typed = copy.typed_rows();
        for y in copy.y..copy.y + (from - copy.lo) {
            if typed.contains(&y) && self.painted.get(&y) != Some(&sigs[usize::from(y)]) {
                self.blank_rows(out, y..y + 1, copy.col, card.cols, width, sigs);
            }
        }
        if from > copy.hi {
            if waits {
                self.defer(id, card, frame);
                self.blanked_bare(typed, copy.col, width);
            }
            return self.keep_strips(id, old);
        }
        let piece = Copy {
            y: copy.y + (from - copy.lo),
            lo: from,
            ..copy
        };
        let rows = piece.y.max(typed.start)..(piece.y + (piece.hi - piece.lo + 1)).min(typed.end);
        self.blank_rows(out, rows.clone(), copy.col, card.cols, width, sigs);
        let shot = if let Some(f) = frame {
            match self.frame_picture(id, card, piece, width, f) {
                Ok(Some((shown, images, bytes))) => {
                    self.resume_reel(id);
                    frame = Some(shown);
                    Some((images, bytes, false))
                }
                Ok(None) => {
                    self.hold_reel(id);
                    None
                }
                Err(why) => {
                    // A frame that cannot be sent in a tick, with none
                    // free to take its place: the crisp card, and no
                    // entrance.
                    self.drop_reel(out, id, &why);
                    self.keep_strips(id, old);
                    return self.draw_precut(out, id, copy, card, sigs, width);
                }
            }
        } else {
            self.settled_picture(id, card, piece, width)
        };
        let Some((images, bytes, whole)) = shot else {
            self.blanked_bare(rows, copy.col, width);
            return self.keep_strips(id, old);
        };
        if paced {
            // Placed again for this tick; one still being cut keeps the
            // tick's place for a paint once it is made.
            self.replaced.insert(id.to_string(), tick);
            self.spent += bytes.len();
        }
        out.extend(bytes);
        let strip = Strip {
            y: piece.y,
            col: piece.col,
            lo: piece.lo,
            hi: piece.hi,
            width,
            images,
            stamp: self.stamp(),
            frame,
            whole,
        };
        let kept = if stays {
            old
        } else {
            self.replace(out, id, old, &strip, card.rows)
        };
        self.put_strip(out, id, strip, kept);
    }

    /// Pre-cut: takes away `old`, the strips `new` has just gone up over,
    /// and keeps none of them, a row at a time (ADR-161). A row of `old`
    /// any of whose columns a row of `new` overlaps that shows a row of the
    /// card's body, not its first or last row (`rows` in all), whose
    /// margins its shadow and corners leave clear, goes a tick later
    /// ([`Painter::retire`]), even where it stands past the new row's
    /// edge, as when the card is placed again narrower: Warp
    /// showed no card for up to 100 ms when a picture was deleted in the
    /// update that placed what replaced it, since it shows a new picture
    /// only once it has decoded it, and until then the old row stands in
    /// for the new. Every other row of `old` goes in this update, after
    /// `new`: it would show over the harness's text, or through the edge of
    /// the card, and nothing new comes in its place there. A row whose
    /// place is not known, as after a resize, goes a tick later
    /// ([`Painter::now_at`]).
    fn replace(
        &mut self,
        out: &mut Vec<u8>,
        id: &str,
        old: Vec<Strip>,
        new: &Strip,
        rows: u16,
    ) -> Vec<Strip> {
        let (top, last) = (i64::from(new.y), i64::from(new.y + (new.hi - new.lo)));
        let (left, right) = (new.col, new.col + new.width);
        let (lo, rows) = (i64::from(new.lo), i64::from(rows));
        // Whether `new` keeps a row of an older picture, showing card row
        // `row.row`, at screen row `y` now: it overlaps it with a row of the
        // card's body, or with the same row, as when the screen scrolled
        // both with the text.
        let keeps = move |row: &DoomedRow, y: i64| {
            let shown = lo + (y - top);
            (top..=last).contains(&y)
                && row.col < right
                && left < row.col + row.width
                && ((2..rows).contains(&shown) || shown == i64::from(row.row))
        };
        // Rows replaced by an earlier move and still waiting go now where
        // this one leaves them bare.
        self.bury_rows(out, id, keeps);
        for gone in old {
            if gone.whole {
                // The card placed whole at its arrival goes a tick later,
                // as every replaced picture did before ADR-161.
                for image in gone.images {
                    self.retire(image);
                }
                continue;
            }
            for ((y, row), image) in (gone.y..).zip(gone.lo..).zip(gone.images) {
                let doomed = DoomedRow {
                    card: id.to_string(),
                    row,
                    y,
                    col: gone.col,
                    width: gone.width,
                    stamp: gone.stamp,
                };
                match self.now_at(y, gone.stamp) {
                    None => self.retire(image),
                    Some(at) if keeps(&doomed, at) => self.retire_row(image, doomed),
                    at => {
                        let free = self.on_screen(at);
                        self.delete_row(out, image, free);
                    }
                }
            }
        }
        Vec::new()
    }

    /// Pre-cut: records `strip`, just placed, under the strips `kept` for
    /// card `id`, now placed since any resize, and forgets the card's
    /// entrance once it is over.
    fn put_strip(&mut self, out: &mut Vec<u8>, id: &str, strip: Strip, kept: Vec<Strip>) {
        self.resized.remove(id);
        let frame = strip.frame;
        self.note(|| {
            let what = frame.map_or_else(|| "settled".to_string(), |f| format!("frame {f}"));
            format!(
                "{id} rows {} to {} placed {what} at screen row {}",
                strip.lo, strip.hi, strip.y
            )
        });
        self.strips
            .insert(id.to_string(), [kept, vec![strip]].concat());
        if frame.is_none() && self.reels.get(id).is_some_and(|r| r.over(self.now)) {
            self.retire_reel(out, id);
        }
    }

    /// Pre-cut: keeps card `id`'s strips `old` on record, none when empty.
    fn keep_strips(&mut self, id: &str, old: Vec<Strip>) {
        if !old.is_empty() {
            self.strips.insert(id.to_string(), old);
        }
    }

    /// The columns [`Painter::draw`] gives `copy` of `card`. Rows not typed
    /// yet hold the harness's own lines, which the card covers, so only the
    /// typed rows bound its width.
    fn drawn_width(&self, copy: Copy, card: &CardInfo) -> u16 {
        card.cols.min(self.free_cols(
            copy.col,
            copy.typed_rows().map(|y| (y, copy.lo + (y - copy.y))),
        ))
    }

    fn draw(&mut self, out: &mut Vec<u8>, id: &str, copy: Copy, card: &CardInfo, sigs: &[u64]) {
        if copy.hi > card.rows {
            return;
        }
        let visible = copy.hi - copy.lo + 1;
        let width = self.drawn_width(copy, card);
        if width == 0 {
            self.note(|| format!("{id} not drawn: no free column at {}", copy.col));
            return;
        }
        let touched =
            (copy.y..copy.y + visible).any(|y| self.painted.get(&y) != Some(&sigs[usize::from(y)]));
        let moved = self.placed.get(id).is_none_or(|p| p.copy != copy);
        match self.route {
            Route::KittyPlaceholders => {
                self.draw_placeholders(out, id, copy, card, sigs, width, moved);
            }
            Route::KittyPrecut => self.draw_precut(out, id, copy, card, sigs, width),
            Route::Sixel => {
                if !moved && !touched {
                    return;
                }
                let count = copy.hi - copy.lo + 1;
                self.blank_rows(
                    out,
                    copy.y..copy.y + count,
                    copy.col,
                    card.cols,
                    width,
                    sigs,
                );
                let Some((image, bytes)) = self.picture(id, card, copy, width) else {
                    return;
                };
                self.goto(out, copy.y, copy.col);
                out.extend(bytes);
                self.placed.insert(
                    id.to_string(),
                    Placed {
                        copy,
                        image,
                        width,
                        card_cols: card.cols,
                    },
                );
            }
            Route::Text => {}
        }
    }
}

#[cfg(test)]
mod tests;
