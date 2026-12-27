//! Byte-level tests of every wrapper route.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use tiles_term::detect::Route;
use tiles_term::image::Rgba;
use tiles_term::{kitty, sixel};

use super::{
    CardInfo, Cut, CutWork, FIRST_IMAGE, LAST_SESSION_IMAGE, Painter, Pictures, SESSION_IMAGES,
    SYNC_WAIT,
};
use crate::wrap::cutter::Cutter;

mod properties;

/// The image id a painter with no session sends its first card under.
const FIRST_CARD: u32 = 0x01_0101;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools)] // One thing set each.
struct Fake {
    bands: Vec<(u16, u16)>,
    /// Entrance frame bands cut: frame, first row, rows.
    frame_bands: Vec<(u16, u16, u16)>,
    /// Each frame band is larger than a tick may send, as a dashboard's.
    huge: bool,
    /// Entrance frames the card has.
    frames: u16,
    /// Rows the card covers; 3 when 0.
    rows: u16,
    /// Columns the card covers; 20 when 0.
    cols: u16,
    /// Columns [`SECOND`] covers; as the others when 0.
    second_cols: u16,
    /// Cards [`Pictures::fresh`] reports next.
    fresh: Vec<String>,
    /// Cards [`Pictures::redrawn`] reports next.
    redrawn: Vec<String>,
    /// The card's picture in place of [`PNG`], once drawn again.
    png: Option<Vec<u8>>,
    /// [`Pictures::fresh`] panics.
    broken: bool,
    /// The thread each cut of a picture (decode, cut, encode) ran on.
    cut_on: Arc<Mutex<Vec<ThreadId>>>,
    /// Each cut asked waits for this gate to open ([`Gate::open`]).
    gate: Option<Gate>,
    /// Each part cut says so after its rows: the card drawn again.
    again: bool,
    /// Each part takes this many milliseconds to cut, as a dashboard's.
    cut_ms: u64,
    /// The cards' pictures are still being made: [`Pictures::card`] has
    /// none yet.
    pending: bool,
    /// The picture of every band, in place of a white one.
    band_img: Option<Rgba>,
}

/// Holds the cuts asked while it is shut, until it opens.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<bool>, std::sync::Condvar)>);

impl Gate {
    fn pass(&self) {
        let (open, wake) = &*self.0;
        let mut open = open.lock().unwrap();
        while !*open {
            open = wake.wait(open).unwrap();
        }
    }

    fn open(&self) {
        let (open, wake) = &*self.0;
        *open.lock().unwrap() = true;
        wake.notify_all();
    }
}

impl Fake {
    /// Notes the thread a cut runs on.
    fn cutting(&self) {
        self.cut_on
            .lock()
            .unwrap()
            .push(std::thread::current().id());
    }
}

const PNG: &[u8] = b"\x89PNG whole card";

/// A second card the fake has, the same size as the first.
const SECOND: &str = "b0b0b0";

/// Two more cards the fake has, whose ids differ only in the low bit of a
/// byte.
const NEIGHBOURS: [&str; 2] = ["5fab86", "5fab87"];

/// The settled card at half resolution, the entrance's last frame: a PNG
/// header 20 pixels wide and 3 a row.
fn half(rows: u16) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(20u32.to_be_bytes());
    png.extend((u32::from(rows) * 3).to_be_bytes());
    png
}

impl Pictures for Fake {
    fn card(&mut self, id: &str) -> Option<CardInfo> {
        let rows = if self.rows == 0 { 3 } else { self.rows };
        let known = id == "a1b2c3" || id == SECOND || NEIGHBOURS.contains(&id);
        (known && !self.pending).then(|| CardInfo {
            cols: match (self.cols, self.second_cols) {
                (_, c) if c != 0 && id == SECOND => c,
                (0, _) => 20,
                (c, _) => c,
            },
            rows,
            png: Arc::new(self.png.clone().unwrap_or_else(|| PNG.to_vec())),
            size_px: (40, u32::from(rows) * 6),
            frames: self.frames,
            frame_ms: 50,
        })
    }
    fn band(&mut self, _: &str, first: u16, count: u16) -> Option<Rgba> {
        self.bands.push((first, count));
        self.cutting();
        if let Some(img) = &self.band_img {
            return Some(img.clone());
        }
        Rgba::new(2, u32::from(count) * 6, vec![255; usize::from(count) * 48])
    }
    fn band_png(&mut self, _: &str, first: u16, count: u16) -> Option<Vec<u8>> {
        self.bands.push((first, count));
        self.cutting();
        Some(format!("band {first} {count}").into_bytes())
    }
    fn frames(&mut self, _: &str) -> Vec<Vec<u8>> {
        let rows = if self.rows == 0 { 3 } else { self.rows };
        (0..self.frames)
            .map(|n| {
                if n + 1 == self.frames {
                    half(rows)
                } else {
                    format!("frame {n}").into_bytes()
                }
            })
            .collect()
    }
    fn frame_band_png(&mut self, _: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>> {
        self.frame_bands.push((n, first, count));
        if first > 0 || count < self.card("a1b2c3").map_or(0, |c| c.rows) {
            self.cutting();
        }
        if self.huge {
            return Some(vec![b'x'; 70 * 1024]);
        }
        Some(format!("frame {n} band {first} {count}").into_bytes())
    }
    /// Notes the parts asked for here, as the card cache looks at the
    /// card's geometry here, and cuts them on the cutter's thread, one PNG
    /// a row; a frame the card has not has no part, as in the card cache.
    fn cut_work(&mut self, cut: &Cut) -> Option<CutWork> {
        if cut.frame.is_some_and(|n| n >= self.frames) {
            return None;
        }
        let parts: Vec<(u16, u16)> = (cut.first..cut.first + cut.count).map(|r| (r, 1)).collect();
        for &(first, count) in &parts {
            match cut.frame {
                Some(n) => self.frame_bands.push((n, first, count)),
                None => self.bands.push((first, count)),
            }
        }
        let (frame, huge, cut_on) = (cut.frame, self.huge, Arc::clone(&self.cut_on));
        let (gate, again) = (self.gate.clone(), if self.again { " again" } else { "" });
        let takes = Duration::from_millis(self.cut_ms);
        Some(Box::new(move || {
            if let Some(gate) = gate {
                gate.pass();
            }
            std::thread::sleep(takes);
            cut_on.lock().unwrap().push(std::thread::current().id());
            let png = |(first, count): (u16, u16)| match frame {
                Some(_) if huge => vec![b'x'; 70 * 1024],
                Some(n) => format!("frame {n} band {first} {count}{again}").into_bytes(),
                None => format!("band {first} {count}{again}").into_bytes(),
            };
            Some(parts.into_iter().map(png).collect())
        }))
    }
    fn flat_png(&mut self, w: u32, h: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>> {
        Some(format!("flat {w} {h} {rgb:?}").into_bytes())
    }
    fn fresh(&mut self) -> Vec<String> {
        assert!(!self.broken, "the cache failed");
        std::mem::take(&mut self.fresh)
    }

    fn redrawn(&mut self) -> Vec<String> {
        std::mem::take(&mut self.redrawn)
    }
}

const BLOCK: &[u8] =
    b"[tile:a1b2c3 01/03] Signups dipped\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";

fn painter(route: Route) -> Painter<Fake> {
    in_cache(Painter::new(10, 40, route, Fake::default()), &["a1b2c3"])
}

/// Pre-cut: `p` once the MCP server has written cards `ids` to the cache,
/// before the harness types their blocks: each card's rows are cut ahead
/// on the cutter's thread (ADR-161), so a block's first row shows its
/// card. Other routes are as they were.
fn in_cache(mut p: Painter<Fake>, ids: &[&str]) -> Painter<Fake> {
    if p.route == Route::KittyPrecut {
        p.pictures.fresh = ids.iter().map(|id| (*id).to_string()).collect();
        let ms = u64::try_from(p.now.as_millis()).unwrap();
        cut_ahead(&mut p, ms);
    }
    p
}

/// Pre-cut: the tick at `ms` that finds new cards in the cache and asks
/// the cutter for their rows and entrance frames ahead, then, once they are
/// made, the ticks that take them and send the frames, a tick's budget at
/// a time, all at `ms`, as when the harness types the block well after the
/// MCP server wrote the card. The frames cut ahead are not among
/// [`Fake::frame_bands`], which records the bands cut for a frame placed
/// as it is sent.
fn cut_ahead(p: &mut Painter<Fake>, ms: u64) {
    let _ = p.tick(Duration::from_millis(ms));
    p.settle_cuts();
    let _ = p.tick(Duration::from_millis(ms));
    while !p.outbox.is_empty() {
        let _ = p.tick(Duration::from_millis(ms));
    }
    p.pictures.frame_bands.clear();
}

/// [`painter`] on the alternate screen, where `OpenCode` draws.
fn on_alternate(route: Route) -> Painter<Fake> {
    let mut p = painter(route);
    let _ = p.feed(ALTERNATE);
    p
}

const ALTERNATE: &[u8] = b"\x1b[?1049h";

const SYNC_ON: &[u8] = b"\x1b[?2026h";

/// The paint added to `chunk`: the harness's bytes pass through first,
/// inside the paint's own synchronized update when it opens one, so the
/// paint returned starts with that update's start.
fn added(chunk: &[u8], out: &[u8]) -> Vec<u8> {
    if let Some(rest) = out.strip_prefix(SYNC_ON)
        && rest.starts_with(chunk)
        && !chunk.is_empty()
    {
        return [SYNC_ON, &rest[chunk.len()..]].concat();
    }
    assert!(
        out.starts_with(chunk),
        "the harness's bytes pass through first"
    );
    out[chunk.len()..].to_vec()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Pre-cut: waits for the cutter to make every part of a card asked of it,
/// then the tick at `ms` that places them: a part goes up at the first
/// paint or tick once it is made.
fn cut_by<P: Pictures>(p: &mut Painter<P>, ms: u64) -> Vec<u8> {
    p.settle_cuts();
    p.tick(Duration::from_millis(ms))
}

/// `p` with a cutter that cuts on a thread of its own whatever
/// `TILES_CUT_INLINE` says ([`Cutter::new`]): for a test of what the thread
/// does, which holds a part while it is cut or asks where it was cut.
fn on_the_thread<P: Pictures>(mut p: Painter<P>) -> Painter<P> {
    p.cutter = Cutter::new();
    p
}

/// [`cut_by`] at the next tick, 50 ms on.
fn cut_soon<P: Pictures>(p: &mut Painter<P>) -> Vec<u8> {
    let ms = u64::try_from(p.now.as_millis()).unwrap() + 50;
    cut_by(p, ms)
}

/// Pre-cut: whether `paint` sends card rows `rows` (from 1) of `cols`
/// columns, one picture a row, under image ids counting up from `image`
/// by two, all at stacking order `z`.
fn sends_rows(
    paint: &[u8],
    image: u32,
    rows: std::ops::RangeInclusive<u16>,
    cols: u16,
    z: i32,
) -> bool {
    rows.zip((image..).step_by(2)).all(|(row, image)| {
        let png = format!("band {} 1", row - 1);
        contains(
            paint,
            &kitty::show_png_over(image, png.as_bytes(), cols, 1, None, z),
        )
    })
}

/// Pre-cut: whether `paint` sends the whole card, `rows` rows of `cols`
/// columns, as one picture under image id `image` at stacking order `z`.
fn sends_whole(paint: &[u8], image: u32, rows: u16, cols: u16, z: i32) -> bool {
    contains(
        paint,
        &kitty::show_png_over(image, PNG, cols, rows, None, z),
    )
}

/// [`sends_rows`] at any stacking order.
fn sends_card(paint: &[u8], image: u32, rows: std::ops::RangeInclusive<u16>, cols: u16) -> bool {
    (1..500).any(|z| sends_rows(paint, image, rows.clone(), cols, z))
}

/// The fake's bands for card rows `rows` (from 1) cut one at a time, as
/// [`Fake::bands`] records them.
fn each_row(rows: std::ops::RangeInclusive<u16>) -> Vec<(u16, u16)> {
    rows.map(|row| (row - 1, 1)).collect()
}

/// Pre-cut: the image ids of card `id`'s rows on screen, from its first.
fn row_images(p: &Painter<Fake>, id: &str) -> Vec<u32> {
    p.strips[id]
        .iter()
        .flat_map(|s| s.images.iter().copied())
        .collect()
}

#[test]
fn placeholders_upload_once_and_draw_every_row() {
    let mut p = painter(Route::KittyPlaceholders);
    let out = p.feed(BLOCK);
    let paint = added(BLOCK, &out);
    let id = FIRST_CARD;
    assert!(paint.starts_with(b"\x1b[?2026h"));
    assert!(contains(&paint, &kitty::virtual_png(id, PNG, 20, 3)));
    let rows = kitty::placeholder_rows(id, 20, 3);
    for (y, row) in rows.iter().enumerate() {
        let expected = [
            format!("\x1b[{};1H\x1b[0m", y + 1).into_bytes(),
            row.as_bytes().to_vec(),
        ]
        .concat();
        assert!(contains(&paint, &expected), "row {y}");
    }
    // The cursor goes back where the harness left it: row 4, column 1.
    assert!(paint.ends_with(b"\x1b[4;1H\x1b[?2026l"));
    // Unrelated output repaints nothing and uploads nothing again.
    let out = p.feed(b"more text");
    assert_eq!(out, b"more text");
}

#[test]
fn a_half_typed_block_draws_from_its_first_row_and_hides_partial_tokens() {
    let mut p = painter(Route::KittyPlaceholders);
    // Row 1 alone: virtual image uploads once and placeholder row 1 draws
    // immediately so no typed row stands blank over 0.3 s.
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"\x1b_Ga=T,f=100,t=d,q=2,U=1"));
    assert!(contains(&paint, "\u{10EEEE}".as_bytes()));
    assert!(!p.whole.contains("a1b2c3"));
    // Row 2 and a partial row 3: placeholder row 2 draws without re-uploading,
    // while the half-typed third token is blanked.
    let second = b"[tile:a1b2c3 02/03]\r\n[tile:a1";
    let paint = added(second, &p.feed(second));
    assert!(!contains(&paint, b"\x1b_G"), "uploaded once");
    assert!(contains(&paint, "\u{10EEEE}".as_bytes()));
    assert!(
        contains(
            &paint,
            &[b"\x1b[3;1H\x1b[0m".as_slice(), &[b' '; 8]].concat()
        ),
        "the partial token"
    );
    let rest = b"b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    assert!(contains(&paint, "\u{10EEEE}".as_bytes()));
    assert!(!contains(&paint, b"\x1b_G"), "uploaded once");
    assert!(p.whole.contains("a1b2c3"));
}

#[test]
fn nothing_is_painted_inside_an_escape_sequence() {
    let mut p = painter(Route::KittyPlaceholders);
    // The paint goes in at the last ground point, before the sequence the
    // read ends inside, and nothing goes in until that sequence ends.
    let chunk = [BLOCK, b"\x1b[3".as_slice()].concat();
    let out = p.feed(&chunk);
    assert!(out.ends_with(b"\x1b[3") && contains(&out, b"\x1b_G"));
    assert_eq!(p.feed(b"1"), b"1", "still inside it");
    assert_eq!(p.feed(b"m"), b"m", "nothing new to paint");
}

#[test]
fn the_harness_sync_frame_is_not_split() {
    let mut p = painter(Route::KittyPlaceholders);
    // Half a frame: nothing is painted from it.
    let chunk = [b"\x1b[?2026h".as_slice(), BLOCK].concat();
    assert_eq!(p.feed(&chunk), chunk, "no paint inside a half-drawn frame");
    // The frame's end: the paint goes in just before it, inside the update.
    let out = p.feed(b"\x1b[?2026l");
    assert!(
        out.ends_with(b"\x1b[?2026l"),
        "{}",
        String::from_utf8_lossy(&out)
    );
    let paint = &out[..out.len() - 8];
    assert!(
        contains(paint, "\u{10EEEE}".as_bytes()),
        "the card is drawn"
    );
    assert!(
        !contains(paint, b"\x1b[?2026"),
        "inside the harness's own update"
    );
}

#[test]
fn a_held_synchronized_update_is_painted_after_a_second() {
    let mut p = painter(Route::KittyPlaceholders);
    let chunk = [b"\x1b[?2026h".as_slice(), BLOCK].concat();
    assert_eq!(p.feed(&chunk), chunk);
    p.set_now(Duration::from_millis(1100));
    let out = p.feed(b" ");
    assert!(contains(&out, "\u{10EEEE}".as_bytes()));
}

#[test]
fn precut_places_the_whole_card_then_a_cut_under_a_new_id() {
    let mut p = in_cache(
        Painter::new(4, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let chunk = [b"\r\n".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    assert!(
        sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1),
        "a picture a row"
    );
    assert_eq!(p.pictures.bands, each_row(1..=3));
    let old = row_images(&p, "a1b2c3");
    // One more line scrolls the first card row off the top.
    let paint = added(b"x", &p.feed(b"x"));
    assert!(paint.is_empty(), "same place, nothing to redo: {paint:?}");
    let paint = added(b"\r\n", &p.feed(b"\r\n"));
    assert_eq!(p.pictures.bands, each_row(1..=3), "no row cut again");
    assert!(
        sends_rows(&paint, FIRST_IMAGE + 6, 2..=3, 20, 2),
        "over the old ones"
    );
    // The terminal scrolled the old rows with the text: the first went
    // off the top and goes now; the others stand under the same rows of
    // the new picture and stay while it shows.
    assert_eq!(deleted(&paint), [old[0]]);
    // A tick later they go.
    let paint = p.tick(Duration::from_millis(50));
    assert_eq!(
        paint,
        [kitty::delete(old[1]), kitty::delete(old[2])].concat()
    );
    // Clearing the screen removes the card.
    let paint = added(b"\x1b[2J", &p.feed(b"\x1b[2J"));
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE + 6)));
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE + 8)));
}

/// The harness clears its screen (`CSI 2J`) and draws it again with the
/// block where it stood, as Claude Code does at a resize: the clear took
/// the card's pictures off the terminal's screen (the kitty graphics
/// protocol has the clear take every image off), so the paint that draws
/// the block again places the card again, and the old pictures go. Placed
/// only at the next move, a recorded session's card stood blank 2.3 s.
#[test]
fn precut_a_card_is_placed_again_when_the_harness_clears_and_draws_its_screen() {
    let mut p = painter(Route::KittyPrecut);
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1));
    let old = row_images(&p, "a1b2c3");
    let again = [SYNC_ON, b"\x1b[2J\x1b[H", BLOCK, b"\x1b[?2026l"].concat();
    let out = p.feed(&again);
    assert!(
        sends_card(&out, FIRST_IMAGE + 6, 1..=3, 20),
        "placed again in the frame that draws its block again: {}",
        String::from_utf8_lossy(&out)
    );
    // The pictures the clear took off go once the new ones stand.
    let mut gone = deleted(&out);
    gone.extend(deleted(&p.tick(Duration::from_millis(50))));
    gone.sort_unstable();
    assert_eq!(gone, old);
    assert_eq!(
        row_images(&p, "a1b2c3"),
        [FIRST_IMAGE + 6, FIRST_IMAGE + 8, FIRST_IMAGE + 10]
    );
}

#[test]
fn sixel_draws_a_picture_and_never_reaches_the_last_row() {
    let mut p = Painter::new(4, 40, Route::Sixel, Fake::default());
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(contains(&paint, b"\x1bP0;1;0q"));
    assert_eq!(p.pictures.bands, [(0, 3)]);
    assert!(
        !contains(&paint, b"\x1b_G"),
        "no kitty commands on the sixel route"
    );
}

/// A strip of the plain theme's dark card as the engine draws its edge, 120
/// by 12 pixels: a clear margin each side, two clear rows over it, its
/// top-left corner rounded off, a shadow under half opacity beside its
/// border, the border's outer pixel anti-aliased, its background and its
/// accent bar (`tiles_term`'s `sixel_tests::edged_strip`).
fn edged_card() -> Rgba {
    let (card, border, bar) = ([0x22, 0x21, 0x1e], [0xaa, 0xa4, 0x9a], [0x41, 0xca, 0xcf]);
    let mut data = Vec::with_capacity(120 * 12 * 4);
    for y in 0..12 {
        for x in 0..120 {
            let [r, g, b] = match x {
                10..12 | 108..110 => border,
                12..24 | 96..108 => card,
                _ => bar,
            };
            let alpha = match (y, x) {
                (0..2, _) | (2..4, 0..14) => 0,
                (_, 8 | 9) => 60,
                (_, 0..10 | 110..) => 0,
                (_, 10) => 200,
                _ => 255,
            };
            let px = if alpha == 0 {
                [0, 0, 0, 0]
            } else if alpha == 60 {
                [0, 0, 0, 60]
            } else {
                [r, g, b, alpha]
            };
            data.extend_from_slice(&px);
        }
    }
    Rgba::new(120, 12, data).unwrap()
}

/// [`edged_card`] as the sixel encoder at commit f0787b4d wrote it, before
/// any pixel was filled: its margin, rounded corner and shadow clear.
const FOOT_EDGED: &[u8] = concat!(
    "\x1bP0;1;0q\"1;1;120;12#0;2;13;13;12#1;2;25;79;81#2;2;67;64;60",
    "#0!12?oo!10{!72?!12{$#1!24?!72{$#2!10?oo!96?{{-",
    "#0!12?!12~!72?!12~$#1!24?!72~$#2!10?~~!96?~~-\x1b\\",
)
.as_bytes();

#[test]
fn sixel_leaves_a_cards_clear_pixels_clear_as_before() {
    let fake = Fake {
        band_img: Some(edged_card()),
        ..Fake::default()
    };
    let mut p = Painter::new(4, 40, Route::Sixel, fake).with_motion(Some((255, 255, 255)));
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(
        contains(&paint, FOOT_EDGED),
        "{:?}",
        String::from_utf8_lossy(&paint)
    );
}

#[test]
fn sixel_for_iterm2_lays_a_cards_clear_pixels_on_the_terminals_background_else_its_own() {
    let white = (255, 255, 255);
    for (background, defined) in [(Some(white), true), (None, false)] {
        let fake = Fake {
            band_img: Some(edged_card()),
            ..Fake::default()
        };
        let mut p = Painter::new(4, 40, Route::Sixel, fake).with_sixel_fill(background);
        let paint = added(BLOCK, &p.feed(BLOCK));
        let text = String::from_utf8_lossy(&paint);
        assert!(!contains(&paint, FOOT_EDGED), "{background:?}: {text:?}");
        assert!(
            contains(&paint, &sixel::encode_filled(&edged_card(), background)),
            "{background:?}: {text:?}"
        );
        // White is in no pixel of the card: only its margin laid on the
        // terminal's background defines it.
        assert_eq!(
            contains(&paint, b";2;100;100;100#"),
            defined,
            "{background:?}: {text:?}"
        );
    }
}

#[test]
fn sixel_for_iterm2_lays_a_cards_clear_pixels_on_the_conversation_it_sits_in() {
    // A white terminal, and a harness that paints its conversation
    // near-black: the card's cells are blanked near-black, so its margin and
    // corners are too, 10 of 255 being 4 percent, never the terminal's white.
    let fake = Fake {
        band_img: Some(edged_card()),
        ..Fake::default()
    };
    let mut p = Painter::new(4, 40, Route::Sixel, fake).with_sixel_fill(Some((255, 255, 255)));
    let on = "\x1b[48;2;10;10;10m  ";
    let mut block = String::new();
    for n in 1..=3 {
        write!(block, "{on}[tile:a1b2c3 {n:02}/03]\r\n").unwrap();
    }
    let paint = p.feed(block.as_bytes());
    let text = String::from_utf8_lossy(&paint);
    assert!(contains(&paint, b"\x1bP0;1;0q"), "{text:?}");
    assert!(contains(&paint, b";2;4;4;4#"), "{text:?}");
    assert!(!contains(&paint, b";2;100;100;100#"), "{text:?}");
    assert!(
        contains(
            &paint,
            &sixel::encode_filled(&edged_card(), Some((10, 10, 10)))
        ),
        "{text:?}"
    );
}

#[test]
fn only_one_copy_of_a_card_is_drawn() {
    let mut p = in_cache(
        Painter::new(12, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let chunk = [BLOCK, b"\r\n".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    assert_eq!(rows_placed(&paint), [3], "one card, a picture a row");
}

/// Of two copies of a whole card cut by the screen's edges, the one that
/// shows more of its rows is drawn and the other is blanked: its first
/// three rows at the foot beat its last two at the top, and its last four
/// or five at the top beat its first three at the foot, wherever the rows
/// fall in the block. Each case runs in 16 painters, so it holds whatever
/// order a painter's maps hold the two copies in.
#[test]
fn of_two_cut_copies_of_a_card_the_one_showing_more_rows_is_drawn() {
    // (rows at the top, rows at the foot, the copy drawn starts at this row)
    let cases = [
        (7..=8u16, 1..=3u16, 27u16),
        (5..=8, 1..=3, 0),
        (4..=8, 1..=3, 0),
    ];
    for (top, foot, drawn) in cases.iter().cloned().cycle().take(48) {
        let fake = Fake {
            rows: 8,
            ..Fake::default()
        };
        let mut p = Painter::new(30, 60, Route::KittyPlaceholders, fake);
        let mut term = vt100::Parser::new(30, 60, 0);
        let mut block = String::new();
        for r in 1..=8u16 {
            let _ = write!(block, "\x1b[{r};1H[tile:a1b2c3 {r:02}/08]");
        }
        term.process(&p.feed(block.as_bytes()));
        assert!(p.whole.contains("a1b2c3"));
        let mut screen = String::from("\x1b[2J");
        for (y, r) in top.clone().enumerate() {
            let _ = write!(screen, "\x1b[{};1H[tile:a1b2c3 {r:02}/08]", y + 1);
        }
        for (y, r) in foot.clone().enumerate() {
            let _ = write!(screen, "\x1b[{};1H[tile:a1b2c3 {r:02}/08]", y + 28);
        }
        term.process(&p.feed(screen.as_bytes()));
        let card = |y: u16| {
            term.screen()
                .cell(y, 0)
                .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
        };
        let other = if drawn == 0 { 27 } else { 0 };
        assert!(
            card(drawn),
            "{top:?} and {foot:?}: the copy at row {drawn} drawn"
        );
        assert!(
            !card(other),
            "{top:?} and {foot:?}: not the copy at row {other}"
        );
        assert!(
            !term.screen().contents().contains("[tile:"),
            "{top:?} and {foot:?}: the other copy's tokens blanked"
        );
    }
}

#[test]
fn the_alternate_screen_drops_placements() {
    let mut p = in_cache(
        Painter::new(6, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    p.feed(BLOCK);
    let paint = added(b"\x1b[?1049h", &p.feed(b"\x1b[?1049h"));
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE)));
}

/// Pre-cut: leaving the alternate screen with two cards up deletes both,
/// on screen, and gives their ids back; the next card takes the lowest of
/// them first, the same in every painter whatever order its maps hold the
/// cards in, so a recorded session replays the same ids every run and the
/// `recorded sessions` check compares like with like (ADR-161).
#[test]
fn precut_ids_given_back_on_leaving_the_alternate_screen_are_taken_lowest_first() {
    let mut second = String::new();
    for n in 1..=3 {
        write!(second, "[tile:{SECOND} {n:02}/03]\r\n").unwrap();
    }
    let taken: Vec<(Vec<u32>, Vec<u32>)> = (0..16)
        .map(|_| {
            let mut p = in_cache(
                Painter::new(12, 40, Route::KittyPrecut, Fake::default()),
                &["a1b2c3", SECOND],
            );
            let _ = p.feed(b"\x1b[?1049h\x1b[H");
            let _ = p.feed(&[BLOCK, b"\r\n", second.as_bytes()].concat());
            let mut up = [row_images(&p, "a1b2c3"), row_images(&p, SECOND)].concat();
            up.sort_unstable();
            let _ = p.feed(b"\x1b[?1049l");
            let _ = p.feed(BLOCK);
            (up, row_images(&p, "a1b2c3"))
        })
        .collect();
    for (n, run) in taken.iter().enumerate() {
        assert_eq!(run, &taken[0], "painter {n} took other ids");
    }
    let (up, first) = &taken[0];
    assert_eq!(up.len(), 6, "both cards up, a picture a row: {up:?}");
    assert_eq!(first, &up[..3], "the lowest ids given back, in order");
}

#[test]
fn the_paint_writes_only_its_own_sequences() {
    let hostile = "[tile:a1b2c3 01/03] \x1b]52;c;ZXZpbA==\x07 \u{202e}evil\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let paint = added(hostile.as_bytes(), &p.feed(hostile.as_bytes()));
        assert!(
            !contains(&paint, b"\x1b]"),
            "{route:?}: no OSC from the painter"
        );
        assert!(!contains(&paint, "\u{202e}".as_bytes()), "{route:?}");
    }
}

#[test]
fn an_unknown_card_is_not_drawn() {
    let mut p = painter(Route::KittyPlaceholders);
    let chunk = b"[tile:ffffff 01/01] other machine\r\n";
    let paint = added(chunk, &p.feed(chunk));
    assert!(!contains(&paint, b"\x1b_G"));
}

#[test]
fn a_whole_block_whose_card_is_refused_is_blanked_and_keeps_its_title() {
    // A resumed session prints again a block whose card an earlier session
    // drew, which this session may not draw: its tokens are blanked as a
    // half-seen block's are, while its title, the text beside its rows and
    // a card drawn below it stay as they were.
    let refused =
        b"[tile:dddddd 01/03] Old chart\r\n[tile:dddddd 02/03] beside\r\n[tile:dddddd 03/03]\r\n";
    let blank = " ".repeat(20);
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(refused));
        let paint = p.feed(BLOCK);
        term.process(&paint);
        let rows = screen_rows(&term);
        let rows: Vec<&str> = rows.iter().map(|r| r.trim_end()).collect();
        assert_eq!(
            rows[..3],
            [
                format!("{blank}Old chart").as_str(),
                &format!("{blank}beside"),
                ""
            ],
            "{route:?}"
        );
        assert!(
            contains(&paint, b"\x1b_G") || contains(&paint, b"\x1bP"),
            "{route:?}: the other card is drawn"
        );
    }
    // Once the card may be drawn, it is.
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        p.pictures.pending = true;
        let mut term = vt100::Parser::new(10, 40, 0);
        let paint = p.feed(BLOCK);
        term.process(&paint);
        assert!(
            !contains(&paint, b"\x1b_G") && !contains(&paint, b"\x1bP"),
            "{route:?}: not drawn"
        );
        assert_eq!(tokens_shown(&term), Vec::<usize>::new(), "{route:?}");
        assert_eq!(
            screen_rows(&term)[0].trim_end(),
            format!("{blank}Signups dipped"),
            "{route:?}"
        );
        p.pictures.pending = false;
        p.pictures.fresh = vec!["a1b2c3".into()];
        let mut paint = p.tick(Duration::from_millis(50));
        p.settle_cuts();
        paint.extend(p.tick(Duration::from_millis(100)));
        paint.extend(p.feed(b"\x1b[?25h"));
        term.process(&paint);
        assert!(
            contains(&paint, b"\x1b_G") || contains(&paint, b"\x1bP"),
            "{route:?}: drawn once it may be"
        );
    }
}

#[test]
fn a_copy_with_more_rows_than_its_card_is_not_drawn() {
    let chunk = b"[tile:a1b2c3 01/04] t\r\n[tile:a1b2c3 02/04]\r\n[tile:a1b2c3 03/04]\r\n[tile:a1b2c3 04/04]\r\n";
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let paint = added(chunk, &p.feed(chunk));
        assert!(
            !contains(&paint, b"\x1b_G") && !contains(&paint, b"\x1bP"),
            "{route:?}"
        );
    }
}

/// The same block while it is still being typed: its first two rows say
/// the block has four, the card has three, so no row of it is drawn.
#[test]
fn a_copy_typed_with_more_rows_than_its_card_is_not_drawn_while_it_grows() {
    let chunk = b"[tile:a1b2c3 01/04] t\r\n[tile:a1b2c3 02/04]\r\n";
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let mut paint = added(chunk, &p.feed(chunk));
        for ms in [100, 200, 400] {
            paint.extend(cut_by(&mut p, ms));
        }
        assert!(!p.whole.contains("a1b2c3"), "{route:?}");
        assert!(
            !contains(&paint, b"\x1b_G") && !contains(&paint, b"\x1bP"),
            "{route:?}"
        );
    }
}

// A model that puts the block inside a code fence: Pi shows both
// fence lines and indents the block two columns.

const FENCED: &[u8] = b"Here it is:\r\n```tiles\r\n  [tile:a1b2c3 01/03] Signups dipped\r\n  [tile:a1b2c3 02/03]\r\n  [tile:a1b2c3 03/03]\r\n```\r\nW3 dipped.\r\n";

/// Each row of the user's terminal after `chunk` goes through a fresh
/// painter on `route`, trimmed at its end.
fn shown(route: Route, chunk: &[u8]) -> Vec<String> {
    let mut p = painter(route);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(chunk));
    term.screen()
        .rows(0, 40)
        .map(|r| r.trim_end().to_string())
        .collect()
}

#[test]
fn a_fence_right_above_and_below_a_block_is_blanked() {
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let rows = shown(route, FENCED);
        assert_eq!(rows[0], "Here it is:", "{route:?}");
        assert_eq!(rows[1], "", "{route:?}: the opening fence");
        assert_eq!(rows[5], "", "{route:?}: the closing fence");
        assert_eq!(rows[6], "W3 dipped.", "{route:?}");
    }
    // Any fence of three or more backticks, with or without its word.
    let chunk = b"````text\r\n[tile:a1b2c3 01/03] t\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n````  \r\n";
    let rows = shown(Route::KittyPlaceholders, chunk);
    assert_eq!((rows[0].as_str(), rows[4].as_str()), ("", ""));
}

#[test]
fn a_fence_or_text_not_right_beside_a_block_stays() {
    // A blank row between the fence and the block.
    let chunk = b"```tiles\r\n\r\n[tile:a1b2c3 01/03] t\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n\r\n```\r\n";
    let rows = shown(Route::KittyPlaceholders, chunk);
    assert_eq!((rows[0].as_str(), rows[6].as_str()), ("```tiles", "```"));
    // On the adjacent rows, but more than a fence, or right of the block.
    for (above, below) in [
        ("``` tiles now", "Use ```tiles"),
        ("``", "``x`"),
        ("  ```", "say ```"),
    ] {
        let chunk = format!(
            "{above}\r\n[tile:a1b2c3 01/03] t\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n{below}\r\n"
        );
        let rows = shown(Route::KittyPlaceholders, chunk.as_bytes());
        assert_eq!((rows[0].as_str(), rows[4].as_str()), (above, below));
    }
}

#[test]
fn a_block_with_no_fence_leaves_the_rows_around_it_alone() {
    let chunk = [b"Here it is:\r\n".as_slice(), BLOCK, b"W3 dipped.\r\n"].concat();
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let paint = added(&chunk, &p.feed(&chunk));
        assert!(
            !contains(&paint, b"\x1b[1;") && !contains(&paint, b"\x1b[5;"),
            "{route:?}: nothing painted on the text rows"
        );
        let rows = shown(route, &chunk);
        assert_eq!(
            (rows[0].as_str(), rows[4].as_str()),
            ("Here it is:", "W3 dipped.")
        );
    }
}

#[test]
fn a_fence_the_block_left_gets_its_text_back() {
    let mut p = painter(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(FENCED));
    assert_eq!(term.screen().contents_between(1, 0, 1, 40).trim(), "");
    // The harness redraws the block's rows as other text.
    let redraw = b"\x1b[3;1H\x1b[2Kone\x1b[4;1H\x1b[2Ktwo\x1b[5;1H\x1b[2Kthree\x1b[8;1H";
    term.process(&p.feed(redraw));
    assert_eq!(
        term.screen().contents_between(1, 0, 1, 40).trim(),
        "```tiles"
    );
    assert_eq!(term.screen().contents_between(5, 0, 5, 40).trim(), "```");
}

#[test]
fn a_card_that_takes_a_gone_cards_rows_in_one_paint_stays_drawn() {
    let mut p = painter(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(BLOCK));
    // One write clears the screen and types another card's block on the
    // same rows: the first card leaves as the second lands.
    let next = format!(
        "\x1b[H\x1b[2J[tile:{SECOND} 01/03] Churn rose\r\n[tile:{SECOND} 02/03]\r\n[tile:{SECOND} 03/03]\r\n"
    );
    term.process(&p.feed(next.as_bytes()));
    for y in 0..3 {
        let row = term.screen().contents_between(y, 0, y, 40);
        assert!(!row.contains("[tile:"), "row {y} shows its token: {row:?}");
        assert!(
            row.starts_with('\u{10EEEE}'),
            "row {y} is not drawn: {row:?}"
        );
    }
}

#[test]
fn a_half_typed_token_on_a_gone_cards_rows_stays_blank() {
    let mut p = painter(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(BLOCK));
    // The next card's first row lands where the first card was, and its
    // second token is still half typed on the row under it.
    let next = format!("\x1b[H\x1b[2J[tile:{SECOND} 01/03] Churn rose\r\n[tile:b0");
    term.process(&p.feed(next.as_bytes()));
    let row = term.screen().contents_between(1, 0, 1, 40);
    assert!(
        !row.contains("[tile:"),
        "the half-typed token shows: {row:?}"
    );
}

/// Two six-row cards, `top` on rows 0 to 5 and `lower` on rows 7 to 12,
/// scrolled up 3 rows by a reply: `top` keeps rows 0 to 2 and `lower` moves
/// onto rows 4 to 9, two of which `top` held. Every row either card shows
/// must be its placeholders, whichever id is drawn first.
fn two_cards_scroll_up_together(top: &str, lower: &str) {
    let mut p = Painter::new(
        16,
        40,
        Route::KittyPlaceholders,
        Fake {
            rows: 6,
            ..Fake::default()
        },
    );
    let mut term = vt100::Parser::new(16, 40, 0);
    let mut screen = String::new();
    for id in [top, lower] {
        for n in 1..=6 {
            write!(screen, "[tile:{id} {n:02}/06]\r\n").unwrap();
        }
        screen.push_str("\r\n");
    }
    term.process(&p.feed(screen.as_bytes()));
    term.process(&p.feed(b"\x1b[16;1H\r\n\r\n\r\n"));
    for y in (0..3).chain(4..10) {
        let row = term.screen().contents_between(y, 0, y, 40);
        assert!(!row.contains("[tile:"), "row {y} shows its token: {row:?}");
        assert!(
            row.starts_with('\u{10EEEE}'),
            "row {y} is not drawn: {row:?}"
        );
    }
}

#[test]
fn a_card_scrolled_onto_a_moved_cards_old_rows_stays_drawn() {
    two_cards_scroll_up_together(SECOND, "a1b2c3");
}

#[test]
fn a_moved_card_drawn_first_keeps_the_rows_it_scrolled_onto() {
    two_cards_scroll_up_together("a1b2c3", SECOND);
}

#[test]
fn a_narrower_card_on_a_gone_cards_rows_leaves_none_of_its_cells() {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPlaceholders,
        Fake {
            cols: 30,
            ..Fake::default()
        },
    );
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(BLOCK));
    // The harness types the next card's block over the first one's rows
    // without clearing them, with text at column 25 right of its second
    // token, so the second card is drawn 25 columns wide, not 30.
    let next = format!(
        "\x1b[H[tile:{SECOND} 01/03]\r\n[tile:{SECOND} 02/03]\x1b[2;26Hx\r\n[tile:{SECOND} 03/03]\r\n"
    );
    term.process(&p.feed(next.as_bytes()));
    for y in 0..3 {
        let row = term.screen().contents_between(y, 0, y, 40);
        assert!(
            row.starts_with('\u{10EEEE}'),
            "row {y} is not drawn: {row:?}"
        );
        let right = term.screen().contents_between(y, 25, y, 30);
        assert!(
            !right.contains('\u{10EEEE}'),
            "row {y} keeps the first card's cells right of the second: {right:?}"
        );
    }
}

/// Rex at 35x52, `OpenCode`: two cards 16 to 18 columns wide, narrower
/// than their 19-character tokens, stacked in one reply. Every route
/// covered a token with its card's columns only, so the last characters of
/// each token (`5]` of `[tile:a1b2c3 03/15]` for a 17-wide card) stood
/// beside the card as a column of text. The harness's own text right after
/// a token (`│` here) stays where it is. The text route draws nothing, so
/// its tokens stay whole.
#[test]
fn a_card_narrower_than_its_token_leaves_none_of_the_token_beside_it() {
    let (rows, cols) = (35, 52);
    let block = |id: &str| {
        let mut lines = String::new();
        for r in 1..=15 {
            let _ = write!(lines, "[tile:{id} {r:02}/15]\u{2502}\r\n");
        }
        lines
    };
    let chunk = format!(
        "Two charts:\r\n{}\r\n{}Under the cards.",
        block("a1b2c3"),
        block(SECOND)
    );
    // The harness drawing its screen again a row higher over the old rows,
    // as `OpenCode` does when it scrolls.
    let again = chunk
        .split("\r\n")
        .skip(1)
        .map(|line| format!("{line}\x1b[K"))
        .collect::<Vec<_>>()
        .join("\r\n");
    let again = format!("\x1b[H{again}\x1b[J");
    for width in 16..=18 {
        for route in [
            Route::KittyPlaceholders,
            Route::KittyPrecut,
            Route::Sixel,
            Route::Text,
        ] {
            let mut p = Painter::new(
                rows,
                cols,
                route,
                Fake {
                    cols: width,
                    rows: 15,
                    ..Fake::default()
                },
            );
            let mut term = vt100::Parser::new(rows, cols, 0);
            // The reply, the screen drawn again a row higher, then the same
            // screen drawn again in place, as `OpenCode` does on any change.
            let steps = [
                ("reply", 1, chunk.as_str()),
                ("scrolled", 0, again.as_str()),
                ("in place", 0, again.as_str()),
            ];
            for (step, top, bytes) in steps {
                term.process(&p.feed(bytes.as_bytes()));
                if route == Route::KittyPrecut {
                    term.process(&cut_soon(&mut p));
                }
                for (n, y) in (top..top + 15).chain(top + 16..top + 31).enumerate() {
                    let row = term.screen().contents_between(y, 0, y, cols);
                    if route == Route::Text {
                        let id = if n < 15 { "a1b2c3" } else { SECOND };
                        let token = format!("[tile:{id} {:02}/15]\u{2502}", n % 15 + 1);
                        assert_eq!(
                            row.trim_end(),
                            token,
                            "{route:?} {width} {step}: row {y} keeps its whole token"
                        );
                        continue;
                    }
                    assert!(
                        !row.contains("[tile:"),
                        "{route:?} {width} {step}: row {y} shows its token: {row:?}"
                    );
                    let beside = term.screen().contents_between(y, width, y, 19);
                    assert_eq!(
                        beside.trim(),
                        "",
                        "{route:?} {width} {step}: row {y} shows the token's end beside its card"
                    );
                    let after = term.screen().contents_between(y, 19, y, cols);
                    assert_eq!(
                        after.trim_end(),
                        "\u{2502}",
                        "{route:?} {width} {step}: row {y} keeps the text after its token"
                    );
                }
                let under = term.screen().contents_between(top + 31, 0, top + 31, cols);
                assert_eq!(
                    under.trim_end(),
                    "Under the cards.",
                    "{route:?} {width} {step}"
                );
            }
        }
    }
}

#[test]
fn a_fence_row_from_the_hostile_corpus_adds_no_sequence_of_its_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut written_back = 0;
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        let chunk = format!(
            "```{e}\r\n[tile:a1b2c3 01/03] t\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n{e}```\r\n"
        );
        // The block goes, so a fence blanked is written back.
        let gone = b"\x1b[2;1H\x1b[2Kone\x1b[3;1H\x1b[2Ktwo\x1b[4;1H\x1b[2Kthree\x1b[8;1H";
        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let out = p.feed(chunk.as_bytes());
            let paint = String::from_utf8_lossy(&added(chunk.as_bytes(), &out)).into_owned();
            assert!(
                !paint.contains("pwned") && !paint.contains("evil"),
                "{route:?} {e:?}: a blank is spaces"
            );
            // A write-back is the harness's own text, without its sequences.
            let back = String::from_utf8_lossy(&added(gone, &p.feed(gone))).into_owned();
            if back.contains("\u{1b}[1;1H\u{1b}[0m") {
                written_back += 1;
            }
            for paint in [paint, back] {
                assert!(
                    !paint.contains("\u{1b}]")
                        && !paint.contains('\u{7}')
                        && !paint.contains('\u{9b}'),
                    "{route:?} {e:?}"
                );
            }
        }
    }
    assert!(
        written_back > 10,
        "{written_back} fences reached the write-back"
    );
}

#[test]
fn a_harness_line_under_a_card_from_the_hostile_corpus_adds_no_sequence_of_its_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut written_back = 0;
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        // The block's first row, and the harness's own line under it, which
        // the card covers until the block leaves.
        let chunk = format!("[tile:a1b2c3 01/03] t\r\n{e}");
        let mut p = painter(Route::KittyPrecut);
        let out = p.feed(chunk.as_bytes());
        let paint = String::from_utf8_lossy(&added(chunk.as_bytes(), &out)).into_owned();
        assert!(
            !paint.contains("pwned") && !paint.contains("evil"),
            "{e:?}: a blank is spaces"
        );
        let gone = b"\x1b[1;1H\x1b[2K";
        let back = String::from_utf8_lossy(&added(gone, &p.feed(gone))).into_owned();
        if back.contains("\u{1b}[2;1H\u{1b}[0m") {
            written_back += 1;
        }
        for paint in [paint, back] {
            assert!(
                !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
                "{e:?}"
            );
        }
    }
    assert!(
        written_back > 10,
        "{written_back} lines reached the write-back"
    );
}

#[test]
fn the_hostile_corpus_in_harness_output_adds_no_sequence_of_its_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        let chunk =
            format!("[tile:a1b2c3 01/03] {e}\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n");
        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let out = p.feed(chunk.as_bytes());
            let paint = String::from_utf8_lossy(&out[chunk.len()..]).into_owned();
            // The painter writes only CUP, SGR, synchronized output and its
            // own graphics commands; the corpus's own text never reappears.
            assert!(
                !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
                "{route:?} {e:?}"
            );
            assert!(
                !paint.contains("pwned") && !paint.contains("evil"),
                "{route:?} {e:?}"
            );
        }
    }
}

// vt100 0.16.2 panics on these (screen.rs:870, grid.rs:683 and 689); the
// painter must contain each panic and keep passing the harness's bytes.

#[test]
fn a_wide_character_at_the_new_edge_after_a_resize_does_not_panic() {
    let mut p = Painter::new(24, 80, Route::KittyPrecut, Fake::default());
    let first = format!("{}✅", "x".repeat(58));
    assert_eq!(p.feed(first.as_bytes()), first.as_bytes());
    let _ = p.resize(24, 59);
    assert_eq!(p.feed(b"K"), b"K");
    assert_eq!(p.feed(BLOCK), BLOCK, "only pass-through once broken");
}

#[test]
fn a_cjk_character_at_the_new_edge_after_a_resize_does_not_panic() {
    let mut p = Painter::new(24, 47, Route::KittyPrecut, Fake::default());
    let _ = p.feed(format!("{}本語", "x".repeat(28)).as_bytes());
    let _ = p.resize(24, 31);
    assert_eq!(p.feed(b"K"), b"K");
}

#[test]
fn a_one_row_screen_that_wraps_does_not_panic() {
    let mut p = Painter::new(1, 80, Route::KittyPrecut, Fake::default());
    let chunk = [b'x'; 81];
    assert_eq!(p.feed(&chunk), chunk);
}

#[test]
fn a_broken_painter_removes_its_pictures_and_draws_nothing_more() {
    let mut p = in_cache(
        Painter::new(6, 80, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(contains(&paint, b"\x1b_Ga=T"));
    let _ = p.feed(format!("{}✅", "x".repeat(58)).as_bytes());
    let out = p.resize(6, 59);
    let out = [out, p.feed(b"K")].concat();
    assert!(p.broken());
    assert!(contains(&out, &kitty::delete(FIRST_IMAGE)));
    assert_eq!(p.resize(6, 40), Vec::<u8>::new());
    assert_eq!(p.feed(BLOCK), BLOCK);
}

#[test]
fn a_broken_painter_deletes_its_pictures_only_at_ground() {
    let mut p = in_cache(
        Painter::new(10, 80, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let _ = p.feed(format!("{}✅", "x".repeat(58)).as_bytes());
    let _ = p.resize(10, 59);
    let chunk = [b"\x1b[4;1H".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    assert!(contains(&paint, b"\x1b_Ga=T"));
    let images = row_images(&p, "a1b2c3");
    assert_eq!(images.len(), 3, "a picture a row");
    // The panic comes with a read that ends inside the harness's own CSI.
    assert_eq!(p.feed(b"\x1b[1;59HK\x1b[3"), b"\x1b[1;59HK\x1b[3");
    assert!(p.broken());
    assert_eq!(p.feed(b"1"), b"1");
    assert_eq!(p.feed(b"mok\xe6\x9c"), b"mok\xe6\x9c");
    assert_eq!(
        p.feed(b"\xac"),
        [
            b"\xac".as_slice(),
            &images
                .iter()
                .flat_map(|i| kitty::delete(*i))
                .collect::<Vec<u8>>()
        ]
        .concat()
    );
    assert_eq!(p.feed(BLOCK), BLOCK);
}

// Found by the painter's TLA+ model (verify/formal/painter, GaveUpCleanly):
// giving up removed the early placement under the settled card's image id,
// so an entrance placed early stayed on screen over the harness's text.
#[test]
fn a_broken_painter_removes_an_entrance_placed_early() {
    let fake = Fake {
        frames: 3,
        fresh: vec!["a1b2c3".into()],
        ..Fake::default()
    };
    let mut p = Painter::new(1, 80, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let _ = p.tick(Duration::from_millis(50));
    let anim = FIRST_IMAGE;
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    let early = format!("\x1b_Ga=p,q=2,C=1,i={anim},p=2,");
    assert!(
        contains(&paint, early.as_bytes()),
        "placed early with its entrance"
    );
    let out = p.feed(&[b'x'; 81]);
    assert!(p.broken());
    let removed = [
        kitty::delete_placement(anim, 2),
        kitty::delete(FIRST_IMAGE + 2),
        kitty::delete(anim),
    ]
    .concat();
    assert!(
        contains(&out, &removed),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

/// The bytes of `out` that are not kitty graphics commands.
fn not_graphics(out: &[u8]) -> Vec<u8> {
    let mut rest = out;
    let mut kept = Vec::new();
    while let Some(at) = rest.windows(3).position(|w| w == b"\x1b_G") {
        kept.extend_from_slice(&rest[..at]);
        let end = rest[at..]
            .windows(2)
            .position(|w| w == b"\x1b\\")
            .map_or(rest.len(), |e| at + e + 2);
        rest = &rest[end..];
    }
    kept.extend_from_slice(rest);
    kept
}

/// A harness leaves the alternate screen inside an update it opened and
/// dies. The paint the leave owes waits for the update to end, which never
/// comes; [`Painter::finish`] ends it, with the deletes of every picture
/// placed on the screen left before its end, and nothing else, not even a
/// second leave.
#[test]
fn a_harness_that_dies_inside_its_update_has_it_ended_and_its_pictures_deleted() {
    let mut p = on_alternate(Route::KittyPrecut);
    let _ = p.feed(BLOCK);
    let up = row_images(&p, "a1b2c3");
    assert_eq!(up.len(), 3, "a picture a row");
    let chunk = b"\x1b[?2026h\x1b[?1049l";
    assert_eq!(p.feed(chunk), chunk, "the paint waits for the update's end");
    let end = p.finish(true);
    let mut gone = deleted(&end);
    gone.sort_unstable();
    assert_eq!(gone, up);
    // The paint that deletes them puts the cursor back where the model
    // has it, as at any leave, and opens no update of its own.
    let rest = not_graphics(&end);
    assert!(
        rest.ends_with(b"\x1b[?2026l"),
        "{:?}",
        String::from_utf8_lossy(&rest)
    );
    assert!(!contains(&rest, b"\x1b[?2026h") && !contains(&rest, b"\x1b[?1049"));
    assert_eq!(p.finish(true), b"", "nothing is owed twice");
}

/// A harness that dies on the alternate screen, in an update of its own,
/// with kitty keys pushed there: kitty keeps a stack of key flags for each
/// screen and keeps the alternate one when the screen is left, so
/// [`Painter::finish`] empties it while that screen still shows, ends the
/// update before, and leaves only then.
#[test]
fn a_harness_that_dies_on_the_alternate_screen_has_its_keys_popped_there() {
    for route in [Route::KittyPlaceholders, Route::KittyPrecut] {
        let mut p = on_alternate(route);
        let _ = p.feed(b"\x1b[>1u");
        let _ = p.feed(BLOCK);
        let _ = p.feed(b"\x1b[?2026hhalf");
        let end = not_graphics(&p.finish(true));
        let at = |sent: &[u8]| end.windows(sent.len()).position(|w| w == sent);
        let (update, pop, leave) = (
            at(b"\x1b[?2026l"),
            at(b"\x1b[<16u\x1b[=0;1u"),
            at(b"\x1b[?1049l"),
        );
        assert!(
            matches!((update, pop, leave), (Some(u), Some(k), Some(l)) if u < k && k < l),
            "{route:?}: update end {update:?}, pop {pop:?}, leave {leave:?} in {:?}",
            String::from_utf8_lossy(&end)
        );
    }
}

/// Whether `out` sends or places a picture on any route: a kitty upload or
/// placement, a sixel, or a placeholder cell.
fn shows_a_picture(out: &[u8]) -> bool {
    [&b"a=T"[..], b"a=p", b"\x1bP", "\u{10EEEE}".as_bytes()]
        .iter()
        .any(|sent| contains(out, sent))
}

/// A harness killed on the alternate screen inside an update it holds,
/// with a card's block written in it: the leave that follows deletes
/// whatever a paint of that frame would place, so [`Painter::finish`] ends
/// the update, pops the keys and leaves the screen, in that order, and
/// sends and places no picture. So too when the harness was cut off
/// inside a title once the update was held past [`SYNC_WAIT`], when the
/// end of that title would otherwise call for the paint.
#[test]
fn a_harness_killed_inside_its_update_has_the_frame_it_held_left_unpainted() {
    let routes = [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel];
    for (route, cut) in routes.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        let mut p = on_alternate(route);
        let _ = p.feed(b"\x1b[>1u");
        let held = [SYNC_ON, BLOCK].concat();
        assert_eq!(p.feed(&held), held, "{route:?}: the paint waits");
        if cut {
            let _ = p.feed(b"\x1b]0;half a ti");
            p.set_now(SYNC_WAIT);
        }
        let end = p.finish(true);
        assert!(
            !shows_a_picture(&end),
            "{route:?} cut {cut}: {:?}",
            String::from_utf8_lossy(&end)
        );
        let at = |sent: &[u8]| end.windows(sent.len()).position(|w| w == sent);
        let (update, pop, leave) = (
            at(b"\x1b[?2026l"),
            at(b"\x1b[<16u\x1b[=0;1u"),
            at(b"\x1b[?1049l"),
        );
        assert!(
            matches!((update, pop, leave), (Some(u), Some(k), Some(l)) if u < k && k < l),
            "{route:?}: update end {update:?}, pop {pop:?}, leave {leave:?} in {:?}",
            String::from_utf8_lossy(&end)
        );
        assert!(!p.parser.screen().alternate_screen(), "{route:?}");
    }
}

/// The same frame held by a harness that exits on its own: its screen
/// stays, so [`Painter::finish`] paints the frame before it ends the update.
#[test]
fn a_harness_that_exits_inside_its_update_has_the_frame_it_held_painted() {
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = on_alternate(route);
        let held = [SYNC_ON, BLOCK].concat();
        assert_eq!(p.feed(&held), held, "{route:?}: the paint waits");
        let end = p.finish(false);
        let update = end.windows(8).position(|w| w == b"\x1b[?2026l");
        assert!(
            update.is_some_and(|u| shows_a_picture(&end[..u])),
            "{route:?}: {:?}",
            String::from_utf8_lossy(&end)
        );
        assert!(p.parser.screen().alternate_screen(), "{route:?}");
    }
}

/// A harness that exits on its own on the alternate screen, inside an
/// update of its own: [`Painter::finish`] ends the update, which the
/// terminal would otherwise hold for good, and leaves the screen and the
/// keys as the harness did.
#[test]
fn a_harness_that_exits_inside_its_update_has_only_the_update_ended() {
    for route in [Route::KittyPlaceholders, Route::KittyPrecut] {
        let mut p = on_alternate(route);
        let _ = p.feed(b"\x1b[>1u");
        let _ = p.feed(BLOCK);
        let _ = p.feed(b"\x1b[?2026hhalf");
        let end = p.finish(false);
        let rest = not_graphics(&end);
        assert!(
            contains(&rest, b"\x1b[?2026l"),
            "{route:?}: {:?}",
            String::from_utf8_lossy(&rest)
        );
        assert!(
            !contains(&rest, b"\x1b[?1049l") && !contains(&rest, b"\x1b[<"),
            "{route:?}: {:?}",
            String::from_utf8_lossy(&rest)
        );
        assert_eq!(deleted(&end), Vec::<u32>::new(), "{route:?}");
        assert!(p.parser.screen().alternate_screen(), "{route:?}");
    }
}

/// A harness that dies on the main screen while it types a card's block a
/// row at a time (`drive-kitty-stream.sh`): the card placed early over the
/// rows the block would take, and its backing, would hide whatever the
/// shell writes there next, so [`Painter::finish`] removes both, on a
/// signal or not.
#[test]
fn a_harness_that_dies_mid_block_leaves_no_early_card() {
    for killed in [true, false] {
        let mut p = animated(3);
        let id = FIRST_CARD;
        let first = b"[tile:a1b2c3 01/03] Signups\r\n";
        let paint = added(first, &p.feed(first));
        assert!(
            contains(&paint, &kitty::place(id, 2, 20, 3, 2, Some(crop(18)))),
            "placed early over the block's three rows"
        );
        let backing = FIRST_IMAGE + 2;
        assert!(
            contains(&paint, format!("a=p,q=2,C=1,i={backing},p=1,").as_bytes()),
            "its backing under it: {}",
            String::from_utf8_lossy(&paint)
        );
        let end = p.finish(killed);
        assert!(
            contains(
                &end,
                &[kitty::delete_placement(id, 2), kitty::delete(backing)].concat()
            ),
            "killed {killed}: {}",
            String::from_utf8_lossy(&end)
        );
        assert_eq!(not_graphics(&end), b"", "killed {killed}");
        assert_eq!(p.finish(killed), b"", "nothing is owed twice");
    }
}

/// Pre-cut: a harness that dies on the main screen while it types a card's
/// block a row at a time. The card went up whole over the rows the block
/// would take, one picture a row; the pictures over rows never typed would
/// hide whatever the shell writes there next, so [`Painter::finish`]
/// deletes them, on a signal or not, and keeps the typed row's beside its
/// text.
#[test]
fn a_harness_that_dies_mid_block_leaves_no_precut_row_it_never_typed() {
    for killed in [true, false] {
        let mut p = painter(Route::KittyPrecut);
        let first = b"[tile:a1b2c3 01/03] Signups\r\n";
        let paint = added(first, &p.feed(first));
        assert!(
            sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1),
            "the whole card over the block's three rows, a picture a row"
        );
        let end = p.finish(killed);
        let mut gone = deleted(&end);
        gone.sort_unstable();
        assert_eq!(
            gone,
            vec![FIRST_IMAGE + 2, FIRST_IMAGE + 4],
            "killed {killed}: rows 2 and 3, never typed, go; row 1 stays"
        );
        assert_eq!(not_graphics(&end), b"", "killed {killed}");
        assert_eq!(p.finish(killed), b"", "nothing is owed twice");
    }
}

/// Pre-cut, as above, but the harness dies once it has typed the block's
/// second row: the pictures over both typed rows stay beside their text and
/// only the third row's, never typed, goes.
#[test]
fn a_harness_that_dies_past_a_blocks_first_row_keeps_its_typed_rows() {
    for killed in [true, false] {
        let mut p = painter(Route::KittyPrecut);
        let first = b"[tile:a1b2c3 01/03] Signups\r\n";
        let paint = added(first, &p.feed(first));
        assert!(
            sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1),
            "the whole card over the block's three rows, a picture a row"
        );
        let second = b"[tile:a1b2c3 02/03]\r\n";
        let paint = p.feed(second);
        assert_eq!(deleted(&paint), Vec::<u32>::new(), "killed {killed}");
        let end = p.finish(killed);
        assert_eq!(
            deleted(&end),
            vec![FIRST_IMAGE + 4],
            "killed {killed}: row 3, never typed, goes; rows 1 and 2 stay: {}",
            String::from_utf8_lossy(&end)
        );
        assert_eq!(not_graphics(&end), b"", "killed {killed}");
        assert_eq!(p.finish(killed), b"", "nothing is owed twice");
    }
}

/// A harness that dies once its card's block is typed whole, while the
/// entrance still plays over it: the card stays beside its text, as after
/// any exit.
#[test]
fn a_harness_that_dies_after_its_block_is_whole_keeps_its_card() {
    for killed in [true, false] {
        let mut p = sent_ahead(3);
        let block =
            b"[tile:a1b2c3 01/03] Signups\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
        let paint = added(block, &p.feed(block));
        assert!(contains(&paint, b"a=p,"), "placed early");
        assert!(!p.early.is_empty(), "the entrance still plays");
        let end = p.finish(killed);
        assert_eq!(
            deleted(&end),
            Vec::<u32>::new(),
            "killed {killed}: {}",
            String::from_utf8_lossy(&end)
        );
        assert!(!contains(&end, b"a=d,"), "killed {killed}");
    }
}

/// A harness that dies, on a signal or not, on the main screen just after
/// its card moved: the card's pictures from before the move, which waited
/// a tick to go, go now. The card itself stays beside its text, as after any exit, and the
/// screen is left as the harness left it.
#[test]
fn a_harness_that_dies_after_its_card_moved_leaves_no_old_picture() {
    let before = [
        "header",
        "[tile:a1b2c3 01/03] Signups dipped",
        "[tile:a1b2c3 02/03]",
        "[tile:a1b2c3 03/03]",
        "",
    ];
    let after = [
        "[tile:a1b2c3 01/03] Signups dipped",
        "[tile:a1b2c3 02/03]",
        "[tile:a1b2c3 03/03]",
        "",
        "",
    ];
    for killed in [true, false] {
        let mut p = in_cache(
            Painter::new(10, 40, Route::KittyPrecut, Fake::default()),
            &["a1b2c3"],
        );
        let _ = p.feed(&diff_frame(&[""; 5], &before));
        let shown = row_images(&p, "a1b2c3");
        p.set_now(Duration::from_millis(100));
        let moved = deleted(&p.feed(&diff_frame(&before, &after)));
        let now = row_images(&p, "a1b2c3");
        let mut old: Vec<u32> = shown.into_iter().filter(|i| !now.contains(i)).collect();
        old.sort_unstable();
        let end = p.finish(killed);
        let at_end = deleted(&end);
        assert!(!at_end.is_empty(), "killed {killed}: an old picture waited");
        let mut gone = [moved, at_end].concat();
        gone.sort_unstable();
        assert_eq!(gone, old, "killed {killed}");
        assert_eq!(not_graphics(&end), b"", "killed {killed}");
    }
}

/// A small deterministic generator, so a failure names its seed.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).unwrap()
    }
}

const PIECES: &[&[u8]] = &[
    b"x",
    b"hello world ",
    b"\r\n",
    b"\n",
    b"\r",
    b"\t",
    b"\x08",
    "✅".as_bytes(),
    "本語".as_bytes(),
    "👍🏽".as_bytes(),
    "e\u{301}".as_bytes(),
    b"\xe6\x9c",
    b"\xac",
    b"\xff",
    b"[tile:a1b2c3 01/03] Signups\r\n",
    b"[tile:a1b2c3 02/03]\r\n",
    b"[tile:a1b2c3 03/03]\r\n",
    b"[tile:a1b2",
    b"\x1b[",
    b"\x1b[2J",
    b"\x1b[H",
    b"\x1b[5;70H",
    b"\x1b[999;999H",
    b"\x1b[K",
    b"\x1b[3L",
    b"\x1b[2M",
    b"\x1b[4@",
    b"\x1b[3P",
    b"\x1b[2;3r",
    b"\x1b[r",
    b"\x1b[S",
    b"\x1b[T",
    b"\x1b[?1049h",
    b"\x1b[?1049l",
    b"\x1b[?2026h",
    b"\x1b[?2026l",
    b"\x1b[?7l",
    b"\x1b[?7h",
    b"\x1b[31;1m",
    b"\x1b]0;title\x07",
    b"\x1b]52;c;ZXZpbA==\x1b\\",
    b"\x1bP1$q",
    b"\x1b\\",
    b"\x07",
    b"\x90",
    b"\x9b",
    b"\x9d",
    b"\x1bM",
    b"\x1bD",
    b"\x1b7",
    b"\x1b8",
    b"\x1bc",
];

#[test]
fn random_output_and_resizes_never_panic_and_always_pass_through() {
    for seed in 1..=300u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let size = |rng: &mut XorShift| {
            let rows = [1, 1, 2, 3, 24, 50][rng.below(6)];
            let cols = [1, 1, 2, 3, 31, 59, 80, 200][rng.below(8)];
            (rows, cols)
        };
        let routes = [
            Route::KittyPlaceholders,
            Route::KittyPrecut,
            Route::Sixel,
            Route::Text,
        ];
        let (rows, cols) = size(&mut rng);
        let mut p = Painter::new(rows, cols, routes[rng.below(4)], Fake::default());
        for _ in 0..80 {
            if rng.below(8) == 0 {
                let (rows, cols) = size(&mut rng);
                let _ = p.resize(rows, cols);
                continue;
            }
            let chunk: Vec<u8> = (0..=rng.below(6))
                .flat_map(|_| PIECES[rng.below(PIECES.len())].iter().copied())
                .collect();
            let owed = p.pending.clone();
            let was_broken = p.broken();
            let out = p.feed(&chunk);
            // The harness's bytes pass through whole and in order; the paint
            // goes in between them, at ground.
            let mut extra = Vec::new();
            let mut next = 0;
            for b in &out {
                if next < chunk.len() && *b == chunk[next] {
                    next += 1;
                } else {
                    extra.push(*b);
                }
            }
            assert_eq!(next, chunk.len(), "seed {seed}: bytes reordered or lost");
            let extra = extra.as_slice();
            if p.broken() && !extra.is_empty() {
                assert!(p.tracker.ground(), "seed {seed}: deletes only at ground");
                assert!(
                    !was_broken || extra.strip_prefix(super::ST).unwrap_or(extra) == owed,
                    "seed {seed}: once broken only owed deletes are added"
                );
            }
        }
    }
}

#[test]
fn blanks_and_card_rows_sit_on_the_background_beside_the_block() {
    let mut p = painter(Route::KittyPlaceholders);
    let on = "\x1b[48;2;10;10;10m  ";
    let sgr = b"\x1b[0;48;2;10;10;10m";
    let stray = format!("{on}[tile:b0b0b0 02/03]\r\n").into_bytes();
    let paint = added(&stray, &p.feed(&stray));
    assert!(
        contains(
            &paint,
            &[b"\x1b[1;3H".as_slice(), sgr, &[b' '; 19]].concat()
        ),
        "an unplaced token sits on the conversation background"
    );
    let rows = kitty::placeholder_rows(FIRST_CARD, 20, 3);
    let first = format!("{on}[tile:a1b2c3 01/03] Signups\r\n").into_bytes();
    let paint = added(&first, &p.feed(&first));
    assert!(
        contains(
            &paint,
            &[b"\x1b[2;3H".as_slice(), sgr, rows[0].as_bytes()].concat()
        ),
        "row 1 draws on the conversation background"
    );
    let second = format!("{on}[tile:a1b2c3 02/03]\r\n{on}[tile:a1").into_bytes();
    let paint = added(&second, &p.feed(&second));
    assert!(
        contains(&paint, &[b"\x1b[4;3H".as_slice(), sgr, &[b' '; 8]].concat()),
        "a half-typed token"
    );
    let rest = b"b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    for (y, row) in rows.iter().enumerate() {
        let expected = [format!("\x1b[{};3H", y + 2).as_bytes(), sgr, row.as_bytes()].concat();
        assert!(contains(&paint, &expected), "row {y}");
    }
    assert!(
        !contains(&paint, b"\x1b[0m\x1b[38;2;"),
        "no default-background card cell"
    );
}

// The entrance and the early placement (kitty).

const GREY: (u8, u8, u8) = (30, 30, 30);

fn animated(rows: u16) -> Painter<Fake> {
    let fake = Fake {
        frames: 3,
        rows,
        ..Fake::default()
    };
    Painter::new(10, 40, Route::KittyPlaceholders, fake).with_motion(Some(GREY))
}

/// [`animated`], with the card made and its entrance sent ahead, as when
/// the MCP server writes it before the harness types its block: the
/// entrance is image [`FIRST_IMAGE`], its backing the next.
fn sent_ahead(rows: u16) -> Painter<Fake> {
    let mut p = animated(rows);
    p.pictures.fresh = vec!["a1b2c3".into()];
    let _ = p.tick(Duration::from_millis(50));
    p
}

fn crop(h: u32) -> kitty::Crop {
    kitty::Crop {
        x: 0,
        y: 0,
        w: 40,
        h,
    }
}

/// [`crop`] in the entrance's half-resolution pixels.
fn half_crop(h: u32) -> kitty::Crop {
    kitty::Crop {
        x: 0,
        y: 0,
        w: 20,
        h,
    }
}

/// The entrance as the painter sends it, an image of its own: the settled
/// card at half resolution, the one visible entrance frame 40 ms on (frame
/// 0, the card at no opacity, is never sent), and the settled card again.
fn animation(rows: u16) -> Vec<u8> {
    let image = FIRST_IMAGE;
    [
        kitty::transmit_png(image, &half(rows)),
        kitty::frame_png(image, b"frame 1", 40),
        kitty::frame_png(image, &half(rows), 40),
    ]
    .concat()
}

#[test]
fn a_new_card_is_sent_settled_then_its_entrance_follows() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    p.pictures.fresh = vec!["a1b2c3".into()];
    let ahead = p.tick(Duration::from_millis(50));
    assert_eq!(
        ahead,
        [kitty::virtual_png(id, PNG, 20, 3), animation(3)].concat(),
        "the crisp card first, so it can show at once"
    );
    assert!(p.tick(Duration::from_millis(100)).is_empty(), "sent once");
}

#[test]
fn in_kitty_the_whole_card_shows_on_its_first_row_and_plays_its_entrance() {
    let mut p = sent_ahead(3);
    let id = FIRST_CARD;
    let anim = FIRST_IMAGE;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let paint = added(first, &p.feed(first));
    assert!(
        !contains(&paint, &kitty::transmit_png(anim, &half(3))) && !contains(&paint, b"a=f,"),
        "nothing sent again"
    );
    assert!(
        contains(&paint, &kitty::show_frame(anim, 2)),
        "shows the first visible entrance frame, kitty's second"
    );
    // The backing, the entrance's size in the conversation's colour, then
    // the entrance over all three rows the block will take.
    let mask = FIRST_IMAGE + 2;
    assert!(contains(
        &paint,
        &kitty::transmit_png(mask, b"flat 20 9 (30, 30, 30)")
    ));
    let placed = [
        b"\x1b[1;1H".to_vec(),
        kitty::place(mask, 1, 20, 3, 1, Some(half_crop(9))),
        kitty::place(anim, 2, 20, 3, 2, Some(half_crop(9))),
    ]
    .concat();
    assert!(
        contains(&paint, &placed),
        "{}",
        String::from_utf8_lossy(&paint)
    );
    assert!(
        contains(
            &paint,
            &[b"\x1b[1;1H\x1b[0m".as_slice(), &[b' '; 19]].concat()
        ),
        "the typed token is blanked under it"
    );
    // The rest of the block: its rows draw the crisp card, nothing is sent
    // or placed again, and the entrance stays over it while it plays.
    let rest = b"[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    assert!(contains(
        &paint,
        kitty::placeholder_rows(id, 20, 3)[2].as_bytes()
    ));
    assert!(!contains(&paint, b"a=t") && !contains(&paint, b"a=p,"));
    assert!(!contains(&paint, &kitty::delete_placement(anim, 2)));
    // Over: stopped on its settled frame (3 of 3), then the entrance and
    // its backing are deleted, leaving the crisp card in the text.
    let end = p.tick(Duration::from_secs(2));
    let handed = [
        kitty::show_frame(anim, 3),
        kitty::delete_placement(anim, 2),
        kitty::delete(mask),
        kitty::delete(anim),
    ]
    .concat();
    assert_eq!(end, handed, "{}", String::from_utf8_lossy(&end));
    assert!(p.tick(Duration::from_secs(3)).is_empty(), "nothing more");
}

#[test]
fn the_entrance_shows_the_frame_for_the_time_passed_then_stops() {
    let mut p = sent_ahead(3);
    let anim = FIRST_IMAGE;
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(
        contains(&paint, &kitty::show_frame(anim, 2)),
        "a block typed whole plays too, from its first visible frame"
    );
    // Shown at 50 ms as if begun at 0 ms: frame 2 until 100 ms, then the
    // settled card, frame 3, with no frame shown twice.
    assert!(
        p.tick(Duration::from_millis(80)).is_empty(),
        "still frame 2"
    );
    assert_eq!(
        p.tick(Duration::from_millis(100)),
        [
            kitty::show_frame(anim, 3),
            kitty::delete_placement(anim, 2),
            kitty::delete(anim + 2),
            kitty::delete(anim),
        ]
        .concat(),
        "stopped, then handed over to the crisp card"
    );
    assert!(p.tick(Duration::from_millis(150)).is_empty(), "once");
}

#[test]
fn a_late_tick_skips_to_the_frame_for_the_time_passed() {
    let fake = Fake {
        frames: 6,
        ..Fake::default()
    };
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    p.pictures.fresh = vec!["a1b2c3".into()];
    let _ = p.tick(Duration::from_millis(50));
    let anim = FIRST_IMAGE;
    let _ = p.feed(BLOCK);
    // Four visible entrance frames 50 ms apart, the first (kitty's frame 2)
    // shown at 50 ms; the settled card is frame 6, at 250 ms.
    assert_eq!(
        p.tick(Duration::from_millis(100)),
        kitty::show_frame(anim, 3)
    );
    assert_eq!(
        p.tick(Duration::from_millis(210)),
        kitty::show_frame(anim, 5),
        "frame 4 is skipped, not shown late"
    );
    assert!(contains(
        &p.tick(Duration::from_millis(250)),
        &kitty::show_frame(anim, 6)
    ));
}

#[test]
fn an_entrance_over_while_the_card_is_still_placed_early_keeps_its_frames_until_handed_over() {
    let mut p = sent_ahead(3);
    let anim = FIRST_IMAGE;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let _ = p.feed(first);
    let end = p.tick(Duration::from_secs(2));
    assert!(contains(&end, &kitty::show_frame(anim, 3)));
    assert!(
        !contains(&end, &kitty::delete(anim)),
        "the early placement still shows the image"
    );
    let rest = b"[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    assert!(contains(
        &paint,
        &[
            kitty::delete_placement(anim, 2),
            kitty::delete(anim + 2),
            kitty::delete(anim)
        ]
        .concat()
    ));
}

#[test]
fn the_run_waits_for_the_harness_to_end_its_synchronized_update() {
    let mut p = sent_ahead(3);
    let anim = FIRST_IMAGE;
    // The card goes in at the end of the harness's update, on its first
    // entrance frame; its clock starts once the update has ended.
    let chunk = [b"\x1b[?2026h".as_slice(), BLOCK].concat();
    assert_eq!(p.feed(&chunk), chunk);
    // Painted at the update's end, 350 ms on: the card shows its first
    // entrance frame, and no frame moved on while the update was held.
    assert!(!contains(&p.tick(Duration::from_millis(400)), b"a=a,"));
    let out = p.feed(b"\x1b[?2026l");
    let end = out.windows(8).position(|w| w == b"\x1b[?2026l").unwrap();
    assert!(contains(&out[..end], &kitty::show_frame(anim, 2)));
    // The clock starts at the update's end, 400 ms, one frame in.
    assert!(!contains(&p.tick(Duration::from_millis(420)), b"a=a,"));
    assert!(contains(
        &p.tick(Duration::from_millis(450)),
        &kitty::show_frame(anim, 3)
    ));
}

#[test]
fn a_block_typed_before_its_entrance_arrives_shows_the_crisp_card_settled() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, &kitty::virtual_png(id, PNG, 20, 3)));
    assert!(contains(
        &paint,
        &kitty::place(id, 2, 20, 3, 2, Some(crop(18)))
    ));
    assert!(!contains(&paint, b"a=a,"), "no entrance to run");
    // The queued entrance is dropped, never sent.
    assert!(!contains(&p.tick(Duration::from_millis(100)), b"a=f,"));
    let rest = b"[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    assert!(contains(&paint, &kitty::delete_placement(id, 2)));
}

#[test]
fn a_card_stops_short_of_text_the_harness_writes_beside_its_block() {
    let mut p = painter(Route::KittyPlaceholders);
    let id = FIRST_CARD;
    // A side panel's line at column 19, right of the block's second row,
    // inside the card's 20 columns.
    let block = "[tile:a1b2c3 01/03] T\r\n[tile:a1b2c3 02/03]\x1b[2;20H\u{2502}Context\r\n[tile:a1b2c3 03/03]\r\n";
    let paint = added(block.as_bytes(), &p.feed(block.as_bytes()));
    let cut = kitty::placeholder_rows(id, 19, 3);
    let whole = kitty::placeholder_rows(id, 20, 3);
    for (y, row) in cut.iter().enumerate() {
        assert!(contains(&paint, row.as_bytes()), "row {y} cut at the panel");
        assert!(!contains(&paint, whole[y].as_bytes()), "row {y} not whole");
    }
}

#[test]
fn a_card_stops_at_the_harness_side_panel() {
    let mut p = Painter::new(10, 140, Route::KittyPlaceholders, Fake::default())
        .with_panel(Some((120, 130)));
    let id = FIRST_CARD;
    let paint = added(BLOCK, &p.feed(BLOCK));
    // A 140-column terminal keeps 10 columns left of a 130-column panel.
    assert!(contains(
        &paint,
        kitty::placeholder_rows(id, 10, 3)[1].as_bytes()
    ));
    assert!(!contains(
        &paint,
        kitty::placeholder_rows(id, 20, 3)[1].as_bytes()
    ));
}

#[test]
fn a_cut_picture_blanks_only_the_columns_it_covers() {
    for route in [Route::KittyPrecut, Route::Sixel] {
        let mut p = Painter::new(10, 140, route, Fake::default()).with_panel(Some((120, 130)));
        let paint = added(BLOCK, &p.feed(BLOCK));
        assert!(contains(&paint, &[b' '; 10]), "{route:?}");
        assert!(
            !contains(&paint, &[b' '; 11]),
            "{route:?}: the panel's cells stay"
        );
    }
}

/// A block erased and written again inside the harness's side panel in one
/// read, right of the conversation's edge, has no column to draw in: its
/// tokens are blanked there, as a half-seen block's are, and the card it
/// showed in the conversation is taken off, not left over the harness's
/// new text.
#[test]
fn a_copy_written_inside_the_side_panel_is_blanked_and_its_card_goes() {
    // `OpenCode` at 130 columns: its panel takes the last 42, from column 88.
    let at = |col: u16| -> Vec<u8> {
        (1..=3u16)
            .flat_map(|row| format!("\x1b[{row};{col}H[tile:a1b2c3 {row:02}/03]").into_bytes())
            .collect()
    };
    let erase = b"\x1b[1;1H\x1b[2K\x1b[2;1H\x1b[2K\x1b[3;1H\x1b[2K";
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = in_cache(
            Painter::new(10, 130, route, Fake::default()).with_panel(Some((120, 42))),
            &["a1b2c3"],
        );
        let mut term = vt100::Parser::new(10, 130, 0);
        term.process(&p.feed(&at(3)));
        let images: Vec<u32> = p
            .strips
            .get("a1b2c3")
            .map(|s| s.iter().flat_map(|s| s.images.clone()).collect())
            .unwrap_or_default();
        let moved = [erase.as_slice(), &at(91)].concat();
        let paint = p.feed(&moved);
        term.process(&paint);
        let rows = screen_rows(&term);
        for (y, row) in rows[..3].iter().enumerate() {
            assert!(
                !row.contains("[tile:"),
                "{route:?}: row {y} blanked: {row:?}"
            );
        }
        assert!(!p.strips.contains_key("a1b2c3"), "{route:?}: card dropped");
        let gone = deleted(&paint);
        for image in images {
            assert!(gone.contains(&image), "{route:?}: picture {image} deleted");
        }
    }
}

#[test]
fn the_early_card_stops_at_the_harness_footer() {
    let mut p = animated(6);
    let id = FIRST_CARD;
    // Row 1 typed, then the harness's own input box four rows down.
    let chunk = "[tile:a1b2c3 01/06] T\r\n\r\n\r\n\r\n\u{256d}\u{2500}\u{2500}\u{256e}\r\n";
    let paint = added(chunk.as_bytes(), &p.feed(chunk.as_bytes()));
    assert!(contains(
        &paint,
        &kitty::place(id, 2, 20, 4, 2, Some(crop(24)))
    ));
}

#[test]
fn a_folded_copy_is_not_placed_early() {
    let mut p = animated(3);
    let chunk = "[tile:a1b2c3 01/03] T\r\n  \u{2026} +2 lines\r\n";
    let paint = added(chunk.as_bytes(), &p.feed(chunk.as_bytes()));
    assert!(
        !contains(&paint, b"a=p,"),
        "{}",
        String::from_utf8_lossy(&paint)
    );
}

#[test]
fn an_early_card_whose_block_leaves_the_screen_is_removed() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let _ = p.feed(first);
    let clear = b"\x1b[2J\x1b[H";
    let paint = added(clear, &p.feed(clear));
    assert!(contains(&paint, &kitty::delete_placement(id, 2)));
    // The backing: the card's queued entrance took the first id.
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE + 2)));
}

/// The harness clears its screen and draws it again with the block, still
/// being typed, where it stood: the clear took the early card and its
/// backing off kitty's screen, so the paint places them again.
#[test]
fn an_early_card_is_placed_again_when_the_harness_clears_and_draws_its_screen() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let placed = format!("a=p,q=2,C=1,i={id},p=2,");
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, placed.as_bytes()));
    let again = [SYNC_ON, b"\x1b[2J\x1b[H", first, b"\x1b[?2026l"].concat();
    let out = p.feed(&again);
    assert!(
        contains(&out, placed.as_bytes()),
        "placed again in the frame that draws its block again: {}",
        String::from_utf8_lossy(&out)
    );
    // On a new backing, the old one gone.
    assert!(contains(&out, &kitty::delete(FIRST_IMAGE + 2)));
    assert!(contains(
        &out,
        &kitty::transmit_png(FIRST_IMAGE + 4, b"flat 40 18 (30, 30, 30)")
    ));
}

// A resize that comes while the harness's read ended inside a sequence: the
// early card's deletes went out at once, inside the harness's `CSI 3`, so
// the colour it was setting was lost and `1m` showed as text.
#[test]
fn a_resize_inside_a_sequence_deletes_the_early_card_only_at_ground() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[3"), b"\x1b[3");
    assert_eq!(p.resize(12, 40), b"", "nothing inside the sequence");
    let out = p.feed(b"1m");
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    assert!(
        out.starts_with(&[b"1m".as_slice(), SYNC_ON, &removed].concat()),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

// The same with text after the sequence's end: the deletes go in the
// paint's update after that text, so the harness's bytes up to ground stay
// whole right after the update's start, and before any placement, which
// may use the same ids again.
#[test]
fn a_resize_inside_a_sequence_deletes_the_early_card_in_the_paint_after_the_text() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[3"), b"\x1b[3");
    assert_eq!(p.resize(12, 40), b"", "nothing inside the sequence");
    let text = b" dipped";
    let out = p.feed(&[b"1m".as_slice(), text].concat());
    let shown = String::from_utf8_lossy(&out).into_owned();
    let paint = out
        .strip_prefix(b"1m".as_slice())
        .and_then(|o| o.strip_prefix(SYNC_ON))
        .and_then(|o| o.strip_prefix(text.as_slice()))
        .unwrap_or_else(|| panic!("the harness's bytes whole and in order: {shown}"));
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    let at = paint
        .windows(removed.len())
        .position(|w| w == removed.as_slice())
        .unwrap_or_else(|| panic!("the deletes go in the paint: {shown}"));
    assert!(
        !contains(&paint[..at], b"a=p,"),
        "no placement before the deletes: {shown}"
    );
}

// The same deletes when the read that ends the sequence also ends the
// harness's synchronized update: before the paint that goes in just before
// the update's end, which places the card again under the same ids.
#[test]
fn a_resize_inside_a_held_update_deletes_the_early_card_before_the_paint() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[?2026h\x1b[3"), b"\x1b[?2026h\x1b[3");
    assert_eq!(p.resize(12, 40), b"", "nothing inside the sequence");
    let out = p.feed(b"1m\x1b[?2026l");
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    assert!(
        out.starts_with(&[b"1m".as_slice(), &removed].concat()),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

// The same deletes, when the screen model panics later in the read that
// ends the sequence, before the paint that would send them: they are owed
// still, and the painter sends them once as it gives up.
#[test]
fn deletes_owed_by_a_resize_survive_a_panic_in_the_read_that_ends_the_sequence() {
    let fake = Fake {
        frames: 3,
        ..Fake::default()
    };
    let mut p = Painter::new(10, 80, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let id = FIRST_CARD;
    let _ = p.feed(format!("{}✅\r\n", "x".repeat(58)).as_bytes());
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[3"), b"\x1b[3");
    assert_eq!(p.resize(10, 59), b"");
    let chunk = b"1m\x1b[1;59HK";
    let out = p.feed(chunk);
    assert!(p.broken());
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    assert_eq!(
        out,
        [chunk.as_slice(), &removed].concat(),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

// The same panic, after the deletes went out: the read also ends the
// harness's update, so they go right after its bytes, and the panic later in
// the read drops that output. They are owed again and go out as it gives up.
#[test]
fn deletes_owed_by_a_resize_survive_a_panic_after_they_went_out() {
    let fake = Fake {
        frames: 3,
        ..Fake::default()
    };
    let mut p = Painter::new(10, 80, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let id = FIRST_CARD;
    let _ = p.feed(format!("{}✅\r\n", "x".repeat(58)).as_bytes());
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[?2026h\x1b[3"), b"\x1b[?2026h\x1b[3");
    assert_eq!(p.resize(10, 59), b"");
    let chunk = b"1m\x1b[?2026l\x1b[1;59HK";
    let out = p.feed(chunk);
    assert!(p.broken());
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    assert!(
        out.starts_with(&[chunk.as_slice(), &removed].concat()),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

// The harness holds its update across the sequence's end, so the read
// paints nothing: the next tick at ground sends the owed deletes first, and
// the update's end does not send them again.
#[test]
fn a_resize_inside_a_held_update_deletes_the_early_card_at_the_next_tick() {
    let mut p = animated(3);
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, b"a=p,"), "placed early");
    assert_eq!(p.feed(b"\x1b[?2026h\x1b[3"), b"\x1b[?2026h\x1b[3");
    assert_eq!(p.resize(12, 40), b"", "nothing inside the sequence");
    assert_eq!(p.feed(b"1m more"), b"1m more", "nothing painted while held");
    let removed = [
        kitty::delete_placement(id, 2),
        kitty::delete(FIRST_IMAGE + 2),
    ]
    .concat();
    let tick = p.tick(Duration::from_millis(60));
    assert!(
        tick.starts_with(&removed),
        "{}",
        String::from_utf8_lossy(&tick)
    );
    let end = p.feed(b"\x1b[?2026l");
    assert!(
        !contains(&end, &removed),
        "sent once: {}",
        String::from_utf8_lossy(&end)
    );
}

#[test]
fn the_backing_takes_the_colour_beside_the_block() {
    let mut p = animated(3);
    let on = "\x1b[48;2;10;10;10m  ";
    let chunk = format!("{on}[tile:a1b2c3 01/03] Signups\r\n").into_bytes();
    let paint = added(&chunk, &p.feed(&chunk));
    assert!(contains(
        &paint,
        &kitty::transmit_png(FIRST_IMAGE + 2, b"flat 40 18 (10, 10, 10)")
    ));
}

#[test]
fn a_card_without_frames_still_shows_early_and_hands_over_when_whole() {
    let fake = Fake::default();
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/03] Signups\r\n";
    let paint = added(first, &p.feed(first));
    assert!(contains(&paint, &kitty::virtual_png(id, PNG, 20, 3)));
    assert!(contains(
        &paint,
        &kitty::place(id, 2, 20, 3, 2, Some(crop(18)))
    ));
    assert!(!contains(&paint, b"a=a,"), "no animation to run");
    let rest = b"[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
    let paint = added(rest, &p.feed(rest));
    assert!(contains(&paint, &kitty::delete_placement(id, 2)));
}

#[test]
fn a_card_drawn_again_is_swapped_in_place_under_its_image_id() {
    const DARK: &[u8] = b"\x89PNG whole card, dark";
    let fake = Fake::default();
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, fake).with_motion(Some(GREY));
    let id = FIRST_CARD;
    let _ = p.feed(BLOCK);
    let _ = p.tick(Duration::from_millis(50));
    p.pictures.png = Some(DARK.to_vec());
    p.pictures.redrawn = vec!["a1b2c3".into()];
    let swap = p.tick(Duration::from_millis(100));
    assert_eq!(
        swap,
        kitty::virtual_png(id, DARK, 20, 3),
        "the new picture under the same id, nothing else: {}",
        String::from_utf8_lossy(&swap)
    );
    assert_eq!(p.tick(Duration::from_millis(150)), b"", "sent once");
    // A card never sent is left for its block to send.
    p.pictures.redrawn = vec!["d4e5f6".into()];
    assert_eq!(p.tick(Duration::from_millis(200)), b"");
}

#[test]
fn a_card_drawn_again_mid_entrance_is_swapped_once_it_settles() {
    // The entrance reaches kitty before the block, so it plays over it.
    let mut p = sent_ahead(3);
    let id = FIRST_CARD;
    let _ = p.feed(BLOCK);
    p.pictures.png = Some(b"new".to_vec());
    p.pictures.redrawn = vec!["a1b2c3".into()];
    let during = p.tick(Duration::from_millis(60));
    assert!(!contains(&during, &kitty::virtual_png(id, b"new", 20, 3)));
    let mut later = Vec::new();
    for ms in (110..3000).step_by(50) {
        later.extend(p.tick(Duration::from_millis(ms)));
    }
    assert_eq!(
        later
            .windows(kitty::virtual_png(id, b"new", 20, 3).len())
            .filter(|w| *w == kitty::virtual_png(id, b"new", 20, 3).as_slice())
            .count(),
        1,
        "{}",
        String::from_utf8_lossy(&later)
    );
}

#[test]
fn the_hostile_corpus_adds_no_sequence_of_its_own_with_motion_on() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        for mut p in [animated(3), entering(3)] {
            let chunk = format!("[tile:a1b2c3 01/03] {e}\r\n");
            let out = p.feed(chunk.as_bytes());
            let mut paint = String::from_utf8_lossy(&added(chunk.as_bytes(), &out)).into_owned();
            for ms in [80, 100, 150, 2000] {
                paint.push_str(&String::from_utf8_lossy(&p.tick(Duration::from_millis(ms))));
            }
            assert!(
                !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
                "{e:?}"
            );
            assert!(!paint.contains("pwned") && !paint.contains("evil"), "{e:?}");
        }
    }
}

#[test]
fn cells_a_moved_block_left_get_the_harness_text_back() {
    let mut p = painter(Route::KittyPlaceholders);
    let _ = p.feed(BLOCK);
    // The harness blanks the old first token and draws the block a row
    // lower, rewriting only the cells it changed, as OpenCode does.
    let chunk = [
        b"\x1b[1;1H".as_slice(),
        &[b' '; 19],
        b"\x1b[2;1H[tile:a1b2c3 01/03] Signups\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n",
    ]
    .concat();
    let paint = added(&chunk, &p.feed(&chunk));
    let at = paint
        .windows(10)
        .position(|w| w == b"\x1b[1;1H\x1b[0m")
        .expect("row 1 written back");
    let row: Vec<u8> = paint[at + 10..]
        .split(|b| *b == 0x1b)
        .next()
        .unwrap()
        .to_vec();
    assert!(
        !String::from_utf8_lossy(&row).contains('\u{10EEEE}'),
        "no placeholder left on the row the block left"
    );
    let id = FIRST_CARD;
    assert!(contains(
        &paint,
        kitty::placeholder_rows(id, 20, 3)[0].as_bytes()
    ));
}

#[test]
fn writing_back_cells_a_block_left_adds_no_sequence_from_the_hostile_corpus() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut written_back = 0;
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        let mut p = painter(Route::KittyPlaceholders);
        let first =
            format!("[tile:a1b2c3 01/03] {e}\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n");
        let _ = p.feed(first.as_bytes());
        // The block moves a row down and the corpus stays on the row it left.
        let chunk = format!(
            "\x1b[1;1H{}\x1b[2;1H[tile:a1b2c3 01/03] T\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n",
            " ".repeat(19)
        );
        let out = p.feed(chunk.as_bytes());
        let paint = String::from_utf8_lossy(&out[chunk.len()..]).into_owned();
        // An entry that clears the screen leaves nothing to write back.
        if paint.contains("\u{1b}[1;1H\u{1b}[0m") {
            written_back += 1;
        }
        assert!(
            !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
            "{e:?}"
        );
    }
    assert!(
        written_back > 10,
        "{written_back} entries reached the write-back"
    );
}

#[test]
fn a_row_written_back_reads_as_the_harness_wrote_it() {
    for text in [
        "     Made-up example data for Nov 2025\u{2013}Oct 2026. Revenue trends up.",
        "\x1b[48;2;10;10;10m  \x1b[0m  Made-up  example \x1b[1mdata\x1b[0m end",
        "     a     b      c",
    ] {
        let mut harness = vt100::Parser::new(5, 80, 0);
        harness.process(b"\x1b[3;1H");
        harness.process(text.as_bytes());
        for start in [0u16, 5, 7] {
            let row: Vec<u8> = harness.screen().rows_formatted(start, 60).nth(2).unwrap();
            let mut term = vt100::Parser::new(5, 80, 0);
            term.process(b"\x1b[3;1H");
            term.process(text.as_bytes());
            // Scribble over the cells, then write the row back over them.
            term.process(format!("\x1b[3;{}H{}", start + 1, "#".repeat(60)).as_bytes());
            // As the painter writes it back: cleared, then the row.
            term.process(
                format!(
                    "\x1b[3;{}H\x1b[0m{}\x1b[3;{}H",
                    start + 1,
                    " ".repeat(60),
                    start + 1
                )
                .as_bytes(),
            );
            term.process(&row);
            // What shows: each cell's text, background and weight.
            let shown = |p: &vt100::Parser| -> Vec<(String, vt100::Color, bool)> {
                (0..80)
                    .map(|x| {
                        let c = p.screen().cell(2, x).unwrap();
                        let text = if c.has_contents() {
                            c.contents().to_string()
                        } else {
                            " ".to_string()
                        };
                        (text, c.bgcolor(), c.bold())
                    })
                    .collect()
            };
            assert_eq!(shown(&term), shown(&harness), "{text:?} from {start}");
        }
    }
}

#[test]
fn an_early_card_follows_its_block_when_its_top_scrolls_off() {
    let mut p = Painter::new(
        4,
        40,
        Route::KittyPlaceholders,
        Fake {
            rows: 6,
            ..Fake::default()
        },
    )
    .with_motion(Some(GREY));
    let id = FIRST_CARD;
    let first = b"[tile:a1b2c3 01/06] T\r\n[tile:a1b2c3 02/06]\r\n[tile:a1b2c3 03/06]\r\n";
    let paint = added(first, &p.feed(first));
    assert!(contains(
        &paint,
        &kitty::place(id, 2, 20, 4, 2, Some(crop(24)))
    ));
    // Two more rows scroll the first two off the top; the block is not yet
    // whole, and the card stays over it, cropped from its third row.
    let more = b"[tile:a1b2c3 04/06]\r\n[tile:a1b2c3 05/06]\r\n";
    let paint = added(more, &p.feed(more));
    assert!(
        !contains(&paint, &kitty::delete_placement(id, 2)),
        "not removed"
    );
    assert!(
        contains(
            &paint,
            &kitty::place(
                id,
                2,
                20,
                4,
                2,
                Some(kitty::Crop {
                    x: 0,
                    y: 12,
                    w: 40,
                    h: 24
                })
            )
        ),
        "{}",
        String::from_utf8_lossy(&paint)
    );
}

#[test]
fn a_blanked_cell_the_harness_does_not_rewrite_gets_its_text_back() {
    let mut p = painter(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    let typed = b"[tile:a1";
    term.process(&p.feed(typed));
    assert_eq!(term.screen().contents_between(0, 0, 0, 8).trim(), "");
    // The reply replaces the half-typed token, and the harness rewrites only
    // the cells whose letter changed: "[tile:a1" and "The example" share
    // the "e" in the fifth cell and the "a" in the seventh, as in OpenCode.
    let reply = b"\x1b[1;1HThe \x1b[1;6Hx\x1b[1;8Hmple";
    term.process(&p.feed(reply));
    assert_eq!(term.screen().contents_between(0, 0, 0, 11), "The example");
}

#[test]
fn a_line_a_block_scrolled_over_gets_back_the_letter_the_harness_skips() {
    // OpenCode writes only the cells that changed in its own model. A token
    // row scrolled over "Said." keeps the "i" in the third cell ("[tile"
    // has it there too), so that cell is skipped, and skipped again when
    // "Said." comes back, since in the harness's model the "i" never left.
    let line = b"\x1b[5;1HSaid.";
    let over = b"\x1b[4;1H[tile:a1b2c3 01/03]\x1b[5;1H[t\x1b[5;4Hle:a1b2c3 02/03]";
    let last = b"\x1b[6;1H[tile:a1b2c3 03/03]";
    let said = format!("\x1b[5;1HSa\x1b[5;4Hd.{:14}", "");
    let gone = format!("\x1b[4;1H{0:19}{said}\x1b[6;1H{0:19}", "");
    let up = format!(
        "\x1b[2;1H[tile:a1b2c3 01/03]\x1b[3;1H[tile:a1b2c3 02/03]\x1b[4;1H[tile:a1b2c3 03/03]{said}\x1b[6;1H{:19}",
        ""
    );
    for route in [Route::Sixel, Route::Text] {
        for (how, away) in [("scrolled away", &gone), ("scrolled up two rows", &up)] {
            let mut p = painter(route);
            let mut term = vt100::Parser::new(10, 40, 0);
            for chunk in [&line[..], over, last] {
                term.process(&p.feed(chunk));
            }
            let whole = if route == Route::Text {
                "[tile:a1b2c3 02/03]"
            } else {
                ""
            };
            assert_eq!(
                term.screen().contents_between(4, 0, 4, 40).trim_end(),
                whole,
                "{route:?}: the whole block's row"
            );
            term.process(&p.feed(away.as_bytes()));
            assert_eq!(
                term.screen().contents_between(4, 0, 4, 40).trim_end(),
                "Said.",
                "{route:?}, the block {how}"
            );
        }
    }
}

#[test]
fn writing_back_blanked_cells_adds_no_sequence_from_the_hostile_corpus() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut written_back = 0;
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        let mut p = painter(Route::KittyPlaceholders);
        let _ = p.feed(format!("{e}\x1b[1;1H[tile:a1").as_bytes());
        // The half-typed token gives way to the corpus text left under it.
        let chunk = format!("\x1b[1;1H{e}");
        let out = p.feed(chunk.as_bytes());
        let paint = String::from_utf8_lossy(&added(chunk.as_bytes(), &out)).into_owned();
        if paint.contains("\u{1b}[1;1H\u{1b}[0m") {
            written_back += 1;
        }
        assert!(
            !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
            "{e:?}"
        );
    }
    assert!(
        written_back > 10,
        "{written_back} entries reached the write-back"
    );
}

#[test]
fn a_block_taller_than_the_harness_viewport_draws_its_visible_band() {
    // OpenCode keeps its tab bar on screen row 0 and scrolls its messages
    // in the rows under it, so the 30-row block never reaches row 0 and is
    // never on screen whole.
    let fake = Fake {
        rows: 30,
        ..Fake::default()
    };
    let mut p = Painter::new(20, 60, Route::KittyPrecut, fake);
    p.feed(b"OpenCode  session tab bar\x1b[2;20r\x1b[2;1H");
    for row in 1..=30 {
        let line = format!("[tile:a1b2c3 {row:02}/30]\r\n");
        p.feed(line.as_bytes());
    }
    let strips = &p.strips["a1b2c3"];
    assert_eq!(
        strips.iter().map(|s| (s.lo, s.hi)).collect::<Vec<_>>(),
        [(13, 30)],
        "rows 13 to 30 are on screen and drawn as one band"
    );
    assert!(p.blanked.is_empty(), "no token left blank: {:?}", p.blanked);
}

#[test]
fn a_block_seen_only_in_part_is_never_whole_but_shows_its_visible_rows() {
    let fake = Fake {
        rows: 30,
        ..Fake::default()
    };
    let mut p = Painter::new(20, 60, Route::KittyPrecut, fake).with_trace();
    p.feed(b"OpenCode  session tab bar\x1b[2;20r\x1b[2;1H");
    // A row every 60 ms, as OpenCode types: the 19-row viewport cannot hold
    // all 30 rows, so the card shows its visible rows immediately instead of
    // blanking the whole viewport, and never counts as whole without row 30.
    for row in 1..=29u64 {
        p.set_now(Duration::from_millis(row * 60));
        let line = format!("[tile:a1b2c3 {row:02}/30]\r\n");
        let _ = p.feed(line.as_bytes());
        let _ = cut_by(&mut p, row * 60 + 50);
        assert!(
            p.strips.contains_key("a1b2c3"),
            "row {row}: card shows visible rows instead of a blank screen"
        );
    }
    assert!(!p.whole.contains("a1b2c3"), "row 30 was never typed");
    assert!(
        !p.take_trace().iter().any(|l| l.contains("whole")),
        "no trace line calls it whole"
    );
    let last = p.strips["a1b2c3"].last().unwrap();
    assert_eq!(last.hi, 30, "reaches the blank row at the viewport foot");
    // Once typing stalls for 1.5 s, the reach ends at the 29 typed rows.
    let _ = p.tick(Duration::from_millis(29 * 60 + 1600));
    let _ = cut_by(&mut p, 29 * 60 + 1650);
    let last = p.strips["a1b2c3"].last().unwrap();
    assert_eq!(last.hi, 29, "cut to typed rows once stalled");
}

/// The image ids `out` sends cards under through placeholders (`U=1`), in
/// order.
fn card_images(out: &[u8]) -> Vec<u32> {
    String::from_utf8_lossy(out)
        .split("U=1,i=")
        .skip(1)
        .filter_map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect()
}

/// Card `id`'s block of three rows.
fn block(id: &str) -> Vec<u8> {
    format!("[tile:{id} 01/03]\r\n[tile:{id} 02/03]\r\n[tile:{id} 03/03]\r\n").into_bytes()
}

#[test]
fn two_sessions_send_one_card_id_under_pictures_of_their_own() {
    // An earlier session's card in the window's scrollback keeps naming its
    // image id after that session ends; a later session sending a picture
    // under it would repaint that card.
    let sent = |session: u64| {
        let mut p = painter(Route::KittyPlaceholders).with_session(session);
        card_images(&p.feed(BLOCK))
    };
    let (a, b) = (sent(0x1111), sent(0x1112));
    assert_eq!((a.len(), b.len()), (1, 1), "{a:?} {b:?}");
    assert_ne!(a, b, "two sessions sent card a1b2c3 under one image id");
    assert_eq!(a, sent(0x1111), "the same session, the same id");
}

#[test]
fn two_cards_whose_ids_differ_in_a_low_bit_get_pictures_of_their_own() {
    let mut p = painter(Route::KittyPlaceholders).with_session(0x1111);
    let mut ids = card_images(&p.feed(&block(NEIGHBOURS[0])));
    ids.extend(card_images(&p.feed(&block(NEIGHBOURS[1]))));
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_ne!(ids[0], ids[1], "{NEIGHBOURS:?} sent under one image id");
}

#[test]
fn no_painter_image_id_is_a_cards_image_id() {
    // Every card's image id has the low bit of each byte set; a painter id
    // that did too would, once deleted, take a card's picture with it.
    let mut p = painter(Route::KittyPlaceholders);
    let first = p.take_image_id();
    assert_eq!(first, FIRST_IMAGE);
    let mut id = first;
    loop {
        assert!((FIRST_IMAGE..=0x7f_ffff).contains(&id), "{id:#x}");
        assert_ne!(id & 0x01_0101, 0x01_0101, "{id:#x} is a card's id");
        id = p.take_image_id();
        if id == first {
            break;
        }
    }
    let mut cards = kitty::CardImages::new(0x1111);
    for card in ["510101", "a1b2c3", "000000"] {
        assert_eq!(cards.id(card) & 0x01_0101, 0x01_0101);
    }
}

// The pre-cut route: the conversation's background, and the card growing
// with its block.

const DARK: vt100::Color = vt100::Color::Rgb(10, 10, 10);

/// Asserts every cell of screen rows `ys`, columns `0..cols`, of the
/// user's terminal `term` is on the dark conversation's colour.
fn all_dark(term: &vt100::Parser, ys: std::ops::Range<u16>, cols: u16, when: &str) {
    for y in ys {
        for x in 0..cols {
            let bg = term.screen().cell(y, x).map(vt100::Cell::bgcolor);
            assert_eq!(bg, Some(DARK), "{when}: row {y}, column {x}");
        }
    }
}

#[test]
fn a_typed_row_never_shows_on_the_default_background_in_a_dark_conversation() {
    // OpenCode paints its screen #0a0a0a and types a fenced block on the
    // default background, here from column 0 of the first row, so no
    // painted cell sits beside it.
    let fake = Fake {
        rows: 6,
        ..Fake::default()
    };
    let mut p = Painter::new(12, 40, Route::KittyPrecut, fake);
    // What the user's terminal shows; kitty pictures are not modelled, so
    // a cell under a card shows the blank under it.
    let mut term = vt100::Parser::new(12, 40, 0);
    let screen = b"\x1b[48;2;10;10;10m\x1b[2J\x1b[H";
    term.process(&p.feed(screen));
    for row in 1..=6u16 {
        let line = format!("\x1b[{row};1H\x1b[0m\x1b[K[tile:a1b2c3 {row:02}/06]");
        let out = p.feed(line.as_bytes());
        assert!(
            out.starts_with(&[SYNC_ON, line.as_bytes()].concat()),
            "row {row}: the harness's row and its blank share one update"
        );
        term.process(&out);
        all_dark(&term, 0..row, 20, &format!("after row {row}"));
    }
    assert!(p.whole.contains("a1b2c3"));
    // The harness clears to the default and types the next card from the
    // first row: the conversation's colour is remembered.
    let fake = Fake::default();
    let mut p = Painter::new(12, 40, Route::KittyPrecut, fake);
    let mut term = vt100::Parser::new(12, 40, 0);
    term.process(&p.feed(b"\x1b[48;2;10;10;10m\x1b[2J\x1b[H\x1b[0m[tile:a1"));
    let out = p.feed(b"\x1b[0m\x1b[2J\x1b[H[tile:a1b2c3 01/03]");
    term.process(&out);
    all_dark(&term, 0..1, 20, "a fresh screen");
}

/// The conversation's colour is also learnt from a screen that already
/// holds a whole block: `OpenCode`'s first frame paints its screen #0a0a0a and
/// types the block on default-background rows in the same update, and the
/// blank over the block takes the conversation's colour, not the default.
#[test]
fn a_first_paint_holding_a_whole_block_blanks_it_in_the_conversations_colour() {
    for route in [Route::KittyPrecut, Route::KittyPlaceholders] {
        let mut p = Painter::new(12, 40, route, Fake::default());
        let mut term = vt100::Parser::new(12, 40, 0);
        let mut frame = String::from("\x1b[48;2;10;10;10m\x1b[2J");
        for row in 1..=3u16 {
            let _ = write!(frame, "\x1b[{row};1H\x1b[0m\x1b[K[tile:a1b2c3 {row:02}/03]");
        }
        term.process(&p.feed(frame.as_bytes()));
        assert!(p.whole.contains("a1b2c3"), "{route:?}");
        assert_eq!(p.conversation, Some(DARK), "{route:?}");
        for y in 0..3u16 {
            for x in 0..19u16 {
                let cell = term.screen().cell(y, x).expect("on screen");
                assert_eq!(cell.bgcolor(), DARK, "{route:?}: row {y}, column {x}");
            }
        }
    }
}

#[test]
fn claude_codes_default_background_stays_the_default() {
    let mut p = Painter::new(12, 40, Route::KittyPrecut, Fake::default());
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(contains(
        &paint,
        &[b"\x1b[1;1H\x1b[0m".as_slice(), &[b' '; 20]].concat()
    ));
    assert_eq!(p.conversation, None);
}

#[test]
fn precut_a_tall_card_shows_whole_from_its_first_row_and_typing_changes_nothing() {
    let fake = Fake {
        rows: 48,
        ..Fake::default()
    };
    let mut p = in_cache(
        Painter::new(60, 40, Route::KittyPrecut, fake).with_trace(),
        &["a1b2c3"],
    );
    let line = b"[tile:a1b2c3 01/48]\r\n";
    let paint = added(line, &p.feed(line));
    assert!(
        sends_rows(&paint, FIRST_IMAGE, 1..=48, 20, 1),
        "the whole card over the rows its block will take"
    );
    assert_eq!(p.pictures.bands, each_row(1..=48), "a row each, once");
    for y in 1..48u16 {
        assert!(
            contains(&paint, &blank_row(y, 20)),
            "screen row {y}, not typed yet, is blank under the card"
        );
    }
    for row in 2..=48u16 {
        let line = format!("[tile:a1b2c3 {row:02}/48]\r\n");
        let paint = added(line.as_bytes(), &p.feed(line.as_bytes()));
        assert!(
            !contains(&paint, b"\x1b_G"),
            "row {row}: nothing placed again or deleted"
        );
        assert!(
            contains(&paint, &blank_row(row - 1, 20)),
            "row {row}: its token is blanked"
        );
        assert_eq!(p.whole.contains("a1b2c3"), row == 48, "row {row}");
    }
    assert_eq!(p.strips["a1b2c3"].len(), 1);
    assert!(p.blanked.is_empty(), "{:?}", p.blanked);
    let trace = p.take_trace();
    let whole: Vec<&String> = trace.iter().filter(|l| l.contains("whole")).collect();
    assert_eq!(whole.len(), 1, "{trace:#?}");
    assert!(whole[0].contains("a1b2c3 whole: rows 1 to 48"), "{whole:?}");
    // Unrelated output once it is whole changes nothing.
    assert_eq!(p.feed(b"done"), b"done");
}

#[test]
fn precut_a_dashboard_and_the_card_after_it_each_show_whole_at_once() {
    let fake = Fake {
        rows: 12,
        ..Fake::default()
    };
    let mut p = in_cache(
        Painter::new(40, 40, Route::KittyPrecut, fake),
        &["a1b2c3", SECOND],
    );
    // The harness writes the dashboard's block four rows at a time.
    for first in [1u16, 5, 9] {
        let mut chunk = String::new();
        for r in first..first + 4 {
            let _ = write!(chunk, "[tile:a1b2c3 {r:02}/12]\r\n");
        }
        let paint = added(chunk.as_bytes(), &p.feed(chunk.as_bytes()));
        if first == 1 {
            assert!(sends_rows(&paint, FIRST_IMAGE, 1..=12, 20, 1));
        } else {
            assert!(!contains(&paint, b"\x1b_G"), "rows {first} on");
        }
    }
    assert!(p.whole.contains("a1b2c3"));
    let dashboard = p.strips["a1b2c3"].clone();
    assert_eq!(dashboard.len(), 1);
    // The next card in the reply shows whole under it; the dashboard stays.
    for row in 1..=12u16 {
        let line = format!("[tile:{SECOND} {row:02}/12]\r\n");
        let paint = added(line.as_bytes(), &p.feed(line.as_bytes()));
        if row == 1 {
            assert!(sends_rows(&paint, FIRST_IMAGE + 24, 1..=12, 20, 2));
        } else {
            assert!(!contains(&paint, b"\x1b_G"), "row {row}");
        }
    }
    assert!(p.whole.contains(SECOND));
    assert_eq!(p.strips[SECOND].len(), 1);
    assert_eq!(p.strips[SECOND][0].y, 12);
    assert_eq!(p.strips["a1b2c3"], dashboard);
}

/// A pre-cut painter on a four-row screen whose card's block was typed
/// before its rows were cut ahead: it goes up whole, as one picture, and
/// its rows are asked of the cutter, which holds them at `gate`.
fn cut_held(gate: &Gate) -> Painter<Fake> {
    let mut p = on_the_thread(Painter::new(4, 40, Route::KittyPrecut, Fake::default()));
    p.pictures.gate = Some(gate.clone());
    let chunk = [b"\r\n".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    p.pictures.gate = None;
    if !sends_whole(&paint, FIRST_IMAGE, 3, 20, 1) {
        gate.open();
        panic!("{paint:?}");
    }
    assert_eq!(p.pictures.bands, each_row(1..=3));
    p
}

/// A card typed as soon as it reached the cache, before its rows were
/// cut, as `OpenCode` types one within a millisecond in two recordings:
/// it goes up whole in the write that types it, as on main, not blank for
/// a tick; once its rows are made it goes up again where it stands, a
/// picture a row, and the whole picture goes a tick later, under them.
#[test]
fn precut_a_card_typed_before_its_rows_are_cut_goes_up_whole_at_once() {
    let gate = Gate::default();
    let mut p = cut_held(&gate);
    assert_eq!(p.strips["a1b2c3"].len(), 1);
    assert!(p.strips["a1b2c3"][0].whole);
    gate.open();
    let paint = cut_by(&mut p, 50);
    assert!(
        sends_rows(&paint, FIRST_IMAGE + 2, 1..=3, 20, 2),
        "{paint:?}"
    );
    assert!(
        !contains(&paint, &kitty::delete(FIRST_IMAGE)),
        "covered a tick"
    );
    assert!(!p.strips["a1b2c3"].iter().any(|s| s.whole));
    let paint = p.tick(Duration::from_millis(100));
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE)), "{paint:?}");
}

/// A card placed whole, before its rows are cut, and moved up a row by the
/// harness while the cutter still holds them: it goes up whole again where
/// it now stands, and the old whole picture, whose bottom row stands over
/// the text the move uncovered, is gone at the next tick, as every replaced
/// picture went on main; nothing is placed again at that tick while the rows
/// are still not made (ADR-161).
#[test]
fn precut_a_whole_card_moved_before_its_rows_are_cut_leaves_its_edge_one_tick() {
    let gate = Gate::default();
    let mut p = on_the_thread(Painter::new(6, 40, Route::KittyPrecut, Fake::default()));
    p.pictures.gate = Some(gate.clone());
    let chunk = [b"\r\n".as_slice(), BLOCK].concat();
    let typed = added(&chunk, &p.feed(&chunk));
    let moved = added(b"\x1b[6;1H\r\n", &p.feed(b"\x1b[6;1H\r\n"));
    let tick = p.tick(Duration::from_millis(50));
    gate.open();
    assert!(sends_whole(&typed, FIRST_IMAGE, 3, 20, 1), "{typed:?}");
    assert!(
        sends_whole(&moved, FIRST_IMAGE + 2, 3, 20, 2),
        "whole again where it stands: {moved:?}"
    );
    assert!(
        !contains(&moved, &kitty::delete(FIRST_IMAGE)),
        "the old picture covers a tick: {moved:?}"
    );
    assert!(
        contains(&tick, &kitty::delete(FIRST_IMAGE)),
        "its edge is gone a tick on: {tick:?}"
    );
    assert!(
        !contains(&tick, b"\x1b_Ga=T"),
        "nothing placed again before the rows are made: {tick:?}"
    );
}

/// A card cut at a harness's side panel, typed before its rows are cut,
/// goes up whole with the panel's crop, its left 10 of 20 columns, as on
/// main: not the whole card squeezed into the 10 columns left of the panel.
#[test]
fn precut_a_whole_card_at_a_panel_goes_up_cropped() {
    let gate = Gate::default();
    let mut p = on_the_thread(
        Painter::new(10, 140, Route::KittyPrecut, Fake::default()).with_panel(Some((120, 130))),
    );
    p.pictures.gate = Some(gate.clone());
    let paint = added(BLOCK, &p.feed(BLOCK));
    gate.open();
    assert!(
        contains(
            &paint,
            &kitty::show_png_over(FIRST_IMAGE, PNG, 10, 3, Some(half_crop(18)), 1)
        ),
        "{paint:?}"
    );
    assert!(
        !contains(
            &paint,
            &kitty::show_png_over(FIRST_IMAGE, PNG, 10, 3, None, 1)
        ),
        "{paint:?}"
    );
}

/// A whole card's one picture gives its id back only when every row of it
/// stands on screen, as a row's does: deleted with its foot past the
/// screen's last row, it may still stand where the terminal keeps it, so
/// its id stays spent (ADR-044). No harness move the painter follows yet
/// takes a whole card's foot past the screen, so the strip is moved here.
#[test]
fn precut_a_whole_card_with_rows_off_screen_keeps_its_id_spent() {
    let gate = Gate::default();
    let mut p = cut_held(&gate);
    gate.open();
    let strip = p.strips["a1b2c3"][0].clone();
    assert!(strip.whole);
    let rows = p.parser.screen().size().0;
    let mut out = Vec::new();
    let foot_off = super::Strip {
        y: rows - 2,
        ..strip.clone()
    };
    p.delete_strip(&mut out, &foot_off, true);
    assert!(contains(&out, &kitty::delete(FIRST_IMAGE)));
    assert!(p.freed_images.is_empty(), "{:?}", p.freed_images);
    p.delete_strip(&mut out, &strip, true);
    assert_eq!(p.freed_images, [FIRST_IMAGE], "all of it on screen");
}

#[test]
fn precut_a_card_gone_while_its_rows_are_cut_never_places_them() {
    let gate = Gate::default();
    let mut p = cut_held(&gate);
    // The screen is cleared while the cutter is on the card's rows.
    let _ = p.feed(b"\x1b[2J");
    assert!(p.strips.is_empty());
    gate.open();
    let paint = cut_by(&mut p, 50);
    assert!(!contains(&paint, b"\x1b_Ga=T"), "{paint:?}");
    assert!(p.asked.is_empty());
    assert!(!p.made.contains_key("a1b2c3"), "the cut is dropped");
}

/// `OpenCode` writes only the cells that changed in its own model: its
/// token row over "Said." skips the "i" that "[tile" has in the same cell,
/// and skips it again when "Said." comes back. A card whose rows the
/// cutter still holds when its block scrolls away, or up two rows, never
/// went up, yet its rows were blanked: the "i" is given back all the same.
#[test]
fn precut_a_line_a_block_left_while_its_part_is_cut_gets_its_text_back() {
    let said = format!("\x1b[5;1HSa\x1b[5;4Hd.{:14}", "");
    let gone = format!("\x1b[4;1H{0:19}{said}\x1b[6;1H{0:19}", "");
    let up = format!(
        "\x1b[2;1H[tile:a1b2c3 01/03]\x1b[3;1H[tile:a1b2c3 02/03]\x1b[4;1H[tile:a1b2c3 03/03]{said}\x1b[6;1H{:19}",
        ""
    );
    for (how, away) in [("scrolled away", &gone), ("scrolled up two rows", &up)] {
        let gate = Gate::default();
        let mut p = on_the_thread(Painter::new(12, 50, Route::KittyPrecut, Fake::default()));
        let mut term = vt100::Parser::new(12, 50, 0);
        term.process(&p.feed(b"\x1b[2J\x1b[Hthe question\x1b[5;1HSaid."));
        p.pictures.gate = Some(gate.clone());
        p.set_now(Duration::from_millis(500));
        let block =
            b"\x1b[4;1H[tile:a1b2c3 01/03]\x1b[5;1H[t\x1b[5;4Hle:a1b2c3 02/03]\x1b[6;1H[tile:a1b2c3 03/03]";
        let paint = p.feed(block);
        p.pictures.gate = None;
        if !sends_whole(&paint, FIRST_IMAGE, 3, 20, 1) {
            gate.open();
            panic!("{how}: {paint:?}");
        }
        term.process(&paint);
        p.set_now(Duration::from_millis(1_000));
        term.process(&p.feed(away.as_bytes()));
        gate.open();
        term.process(&cut_by(&mut p, 1_050));
        term.process(&p.feed(b"\x1b[8;1H> "));
        assert_eq!(screen_rows(&term)[4].trim_end(), "Said.", "{how}");
    }
}

/// As above, for a block typed at the foot of the screen, with no room
/// for all its card's rows: only part of the card is typed, so nothing
/// goes up while the cutter holds its rows, yet its typed row was
/// blanked. When the block scrolls away, or up two rows, "Said." comes
/// back whole.
#[test]
fn precut_a_line_a_block_at_the_foot_left_while_its_part_is_cut_gets_its_text_back() {
    let said = format!("\x1b[11;1HSa\x1b[11;4Hd.{:14}", "");
    let gone = said.clone();
    let up = format!("\x1b[9;1H[tile:a1b2c3 01/03]{said}");
    for (how, away) in [("scrolled away", &gone), ("scrolled up two rows", &up)] {
        let gate = Gate::default();
        let mut p = on_the_thread(Painter::new(12, 50, Route::KittyPrecut, Fake::default()));
        let mut term = vt100::Parser::new(12, 50, 0);
        term.process(&p.feed(b"\x1b[2J\x1b[Hthe question\x1b[11;1HSaid."));
        p.pictures.gate = Some(gate.clone());
        p.set_now(Duration::from_millis(500));
        let block = b"\x1b[11;1H[t\x1b[11;4Hle:a1b2c3 01/03]";
        let paint = p.feed(block);
        p.pictures.gate = None;
        term.process(&paint);
        if contains(&added(block, &paint), b"\x1b_G") || screen_rows(&term)[10].contains("[t") {
            gate.open();
            panic!("{how}: {paint:?}");
        }
        p.set_now(Duration::from_millis(1_000));
        term.process(&p.feed(away.as_bytes()));
        gate.open();
        term.process(&cut_by(&mut p, 1_050));
        term.process(&p.feed(b"\x1b[12;1H> "));
        assert_eq!(screen_rows(&term)[10].trim_end(), "Said.", "{how}");
    }
}

#[test]
fn precut_a_card_drawn_again_while_its_part_is_cut_shows_only_its_new_picture() {
    let gate = Gate::default();
    let mut p = cut_held(&gate);
    // `tiles theme` draws the card again while the cutter is on its rows.
    p.pictures.redrawn = vec!["a1b2c3".into()];
    p.pictures.again = true;
    let paint = p.tick(Duration::from_millis(50));
    assert!(!contains(&paint, b"\x1b_Ga=T"), "{paint:?}");
    gate.open();
    // The harness's next output paints the card, which asks its part again.
    let mut paint = cut_by(&mut p, 100);
    paint.extend(added(b"x", &p.feed(b"x")));
    paint.extend(cut_by(&mut p, 150));
    let paint = String::from_utf8_lossy(&paint).into_owned();
    for row in 0..3 {
        let old = format!("band {row} 1");
        assert!(
            !paint.contains(&tiles_term::b64::encode(old.as_bytes())),
            "the old picture's rows never go up"
        );
        let new = format!("band {row} 1 again");
        assert!(
            paint.contains(&tiles_term::b64::encode(new.as_bytes())),
            "{paint:?}"
        );
    }
    assert_eq!(
        p.pictures.bands,
        [each_row(1..=3), each_row(1..=3)].concat(),
        "cut again"
    );
}

/// A card typed while its entrance's frames are still being cut ahead
/// shows settled, as on main, where one shown before its entrance was in
/// the terminal did: none of its frames is ever placed (ADR-161).
#[test]
fn precut_a_card_typed_while_its_frames_are_cut_ahead_stays_settled() {
    let gate = Gate::default();
    let fake = Fake {
        frames: 10,
        rows: 23,
        gate: Some(gate.clone()),
        ..Fake::default()
    };
    let mut p = on_the_thread(Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None));
    // The card's rows and frames are asked ahead, and the cutter holds
    // them.
    p.pictures.fresh = vec!["a1b2c3".into()];
    let _ = p.tick(Duration::from_millis(50));
    let _ = p.feed(&b"\r\n".repeat(29));
    p.set_now(Duration::from_millis(60));
    let _ = p.feed(b"[tile:a1b2c3 01/23]\r\n");
    gate.open();
    let entrance = !p.reels.is_empty();
    let mut frames = Vec::new();
    for ms in (100..=700).step_by(50) {
        let _ = cut_by(&mut p, ms);
        frames.extend(p.strips.values().flatten().map(|s| s.frame));
    }
    assert!(!entrance, "no entrance queued");
    assert!(p.reels.is_empty());
    assert!(!frames.is_empty(), "the card shows");
    assert!(frames.iter().all(Option::is_none), "{frames:?}");
}

/// A card shown in part mid-entrance, its frames cut as each is placed,
/// whose frames are gone, as `tiles theme` leaves them when it draws the
/// card again: the frame's rows cannot be had, so the entrance is dropped
/// and the new crisp card shows, the entrance's clock never left standing.
#[test]
fn precut_an_entrance_whose_frames_part_cannot_be_had_shows_the_crisp_card() {
    let fake = Fake {
        frames: 10,
        rows: 23,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_frames_each_tick();
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.feed(&b"\r\n".repeat(29));
    p.set_now(Duration::from_millis(60));
    let _ = p.feed(b"[tile:a1b2c3 01/23]\r\n");
    let _ = cut_by(&mut p, 100);
    assert_eq!(p.strips["a1b2c3"].last().unwrap().frame, Some(1));
    // `tiles theme` draws the card again and its frames go.
    p.pictures.redrawn = vec!["a1b2c3".into()];
    p.pictures.frames = 0;
    p.pictures.again = true;
    let mut paint = p.tick(Duration::from_millis(150));
    assert!(!p.reels.contains_key("a1b2c3"), "the entrance is dropped");
    paint.extend(cut_by(&mut p, 200));
    paint.extend(cut_by(&mut p, 250));
    let shown = p.strips["a1b2c3"].last().unwrap();
    assert_eq!(shown.frame, None, "the crisp card");
    let paint = String::from_utf8_lossy(&paint).into_owned();
    for row in shown.lo - 1..shown.hi {
        let crisp = format!("band {row} 1 again");
        assert!(
            paint.contains(&tiles_term::b64::encode(crisp.as_bytes())),
            "row {row}: {paint:?}"
        );
    }
}

#[test]
fn precut_a_card_typed_into_a_short_screen_is_placed_again_as_one_strip() {
    let fake = Fake {
        rows: 6,
        ..Fake::default()
    };
    let mut p = in_cache(Painter::new(6, 40, Route::KittyPrecut, fake), &["a1b2c3"]);
    for row in 1..=5u16 {
        let line = format!("[tile:a1b2c3 {row:02}/06]\r\n");
        let paint = added(line.as_bytes(), &p.feed(line.as_bytes()));
        if row == 1 {
            assert!(sends_rows(&paint, FIRST_IMAGE, 1..=6, 20, 1));
        }
    }
    assert_eq!(
        p.pictures.bands,
        each_row(1..=6),
        "the whole card, a row each"
    );
    let old = row_images(&p, "a1b2c3");
    // The harness adds a line under the block, scrolling row 1 off the
    // six-row screen.
    let paint = added(b"\r\n", &p.feed(b"\r\n"));
    let now = &p.strips["a1b2c3"];
    assert_eq!(now.len(), 1);
    assert_eq!((now[0].y, now[0].lo, now[0].hi), (0, 2, 6));
    assert_eq!(p.pictures.bands, each_row(1..=6), "no row cut again");
    assert!(contains(&paint, b"\x1b_Ga=T"));
    // Row 1 went off the top with the text and goes now; the rest stand
    // under the same rows and stay while the new ones show.
    assert_eq!(deleted(&paint), [old[0]]);
    let paint = p.tick(Duration::from_millis(50));
    for image in &old[1..] {
        assert!(
            contains(&paint, &kitty::delete(*image)),
            "gone a tick later"
        );
    }
}

#[test]
fn precut_a_typed_card_that_scrolls_each_row_is_placed_again_once_a_tick() {
    let fake = Fake {
        rows: 12,
        ..Fake::default()
    };
    let mut p = in_cache(
        Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None),
        &["a1b2c3"],
    );
    let placements = |out: &[u8]| rows_placed(out).len();
    // The harness types each row on screen row 17 and scrolls the screen up
    // a row after it, so each row typed moves the block up a row, with room
    // under it for all 12. The first row at 0 ms, the rest 20 ms apart from
    // 60 ms, a tick every 50 ms: the card is placed again, whole, at most
    // once a tick.
    let mut rows = 1..=11u16;
    let mut per_tick = vec![0usize; 6];
    for t in (0..=250u64).step_by(10) {
        let now = Duration::from_millis(t);
        let mut out = Vec::new();
        if t % 50 == 0 && t > 0 {
            out.extend(p.tick(now));
        }
        if (t == 0 || (t >= 60 && t % 20 == 0))
            && let Some(row) = rows.next()
        {
            p.set_now(now);
            let line = format!("\x1b[18;1H[tile:a1b2c3 {row:02}/12]\x1b[S");
            let paint = added(line.as_bytes(), &p.feed(line.as_bytes()));
            if row == 3 {
                assert_eq!(placements(&paint), 0, "row 3 waits for the tick");
                assert!(
                    contains(&paint, &[b' '; 20]),
                    "its token is blanked meanwhile"
                );
            }
            out.extend(paint);
        }
        per_tick[usize::try_from(t / 50).unwrap()] += placements(&out);
    }
    assert!(rows.next().is_none(), "11 rows typed");
    assert!(per_tick.iter().all(|n| *n <= 1), "{per_tick:?}");
    assert!(per_tick.iter().sum::<usize>() > 3, "{per_tick:?}");
    assert_eq!(
        p.pictures.bands,
        each_row(1..=12),
        "every placement is the whole card, each row cut once"
    );
    // A scroll with no new row waits for the tick too.
    p.set_now(Duration::from_millis(260));
    assert_eq!(placements(&added(b"\x1b[S", &p.feed(b"\x1b[S"))), 0);
    let paint = p.tick(Duration::from_millis(300));
    assert_eq!(placements(&paint), 1);
    let strip = p.strips["a1b2c3"][0].clone();
    assert!(contains(
        &paint,
        format!("i={},", strip.images[0]).as_bytes()
    ));
    // The last row, typed right under the block and scrolled with it, makes
    // the card whole: the crisp card goes up at once, though the card was
    // placed again this tick.
    p.set_now(Duration::from_millis(310));
    let line = b"\x1b[17;1H[tile:a1b2c3 12/12]\x1b[S";
    let paint = added(line, &p.feed(line));
    let crisp = p.strips["a1b2c3"][0].clone();
    assert!(
        sends_card(&paint, crisp.images[0], 1..=12, 20),
        "{}",
        String::from_utf8_lossy(&paint)
    );
    assert!(p.whole.contains("a1b2c3"));
}

/// The rows each picture `paint` places covers, in order.
fn rows_placed(paint: &[u8]) -> Vec<u16> {
    // A pre-cut picture is one a card row, those placed in one draw all at
    // one stacking order: a draw is a run of them.
    let mut placed: Vec<(i64, u16)> = Vec::new();
    for cmd in String::from_utf8_lossy(paint).split("\x1b_G").skip(1) {
        if !(cmd.starts_with("a=T") || cmd.starts_with("a=p")) {
            continue;
        }
        let Some(keys) = cmd.split([';', '\x1b']).next() else {
            continue;
        };
        let key = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
        };
        let (Some(rows), z) = (
            key("r").and_then(|r| r.parse::<u16>().ok()),
            key("z").and_then(|z| z.parse::<i64>().ok()).unwrap_or(0),
        ) else {
            continue;
        };
        match placed.last_mut() {
            Some((at, n)) if *at == z => *n += rows,
            _ => placed.push((z, rows)),
        }
    }
    placed.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn precut_a_block_at_the_foot_shows_its_typed_rows_from_row_one() {
    let fake = Fake {
        rows: 23,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None);
    let mut term = vt100::Parser::new(30, 40, 0);
    // The conversation fills the screen and a five-row input box sits at its
    // foot, as in Claude Code after a few exchanges: each row is typed above
    // the box, which is drawn again under it and scrolls the screen a row.
    term.process(&p.feed(&b"\r\n".repeat(29)));
    let mut first = None;
    for row in 1..=23u16 {
        p.set_now(Duration::from_millis(u64::from(row) * 120));
        let mut chunk = format!("\x1b[26;1H\x1b[J[tile:a1b2c3 {row:02}/23]");
        for line in ["+------+", "| > ask", "|", "|", "+------+"] {
            chunk.push_str("\r\n");
            chunk.push_str(line);
        }
        let out = p.feed(chunk.as_bytes());
        term.process(&out);
        // The rows cut so far go up at once, the rest once cut.
        for r in rows_placed(&added(chunk.as_bytes(), &out)) {
            assert!(r <= row, "row {row}: {r} rows made before it");
        }
        let out = cut_by(&mut p, u64::from(row) * 120 + 50);
        term.process(&out);
        for r in rows_placed(&out) {
            assert_eq!(
                r, row,
                "row {row}: shows its typed rows without covering the input box"
            );
            first.get_or_insert(row);
        }
        assert!(
            !term.screen().contents().contains("[tile"),
            "row {row}: every token typed is covered"
        );
        assert!(
            term.screen().contents().contains("| > ask"),
            "row {row}: the input box stays visible"
        );
    }
    assert_eq!(first, Some(1), "placed from the very first row, no hole");
    assert!(p.whole.contains("a1b2c3"));
    assert_eq!(p.strips["a1b2c3"].len(), 1);
    assert_eq!(
        (p.strips["a1b2c3"][0].lo, p.strips["a1b2c3"][0].hi),
        (1, 23)
    );
}

/// A 23-row card with an entrance typed at the foot of a full screen, a
/// row every 20 ms with a tick every 50 ms, on the clock: each paint shows
/// only the rows on screen so far, a part of the card or of its entrance
/// frame that has to be cut out of the picture, decoded and encoded again.
/// The harness's output waits for whatever a feed or a tick does, and a
/// dashboard's cut takes hundreds of milliseconds, so no cut runs on the
/// relay's thread (this test's): each is made on a thread of its own and
/// its rows go up once it is ready, and the card still ends whole.
#[test]
fn precut_a_card_arriving_at_the_foot_is_never_cut_on_the_relay_thread() {
    let fake = Fake {
        frames: 10,
        rows: 23,
        ..Fake::default()
    };
    let cut_on = Arc::clone(&fake.cut_on);
    let mut p = on_the_thread(Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None));
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.feed(&b"\r\n".repeat(29));
    let relay = std::thread::current().id();
    let started = Instant::now();
    let mut rows = 1..=23u16;
    let mut placed = Vec::new();
    let mut step = 0u64;
    while started.elapsed() < Duration::from_secs(5) {
        step += 1;
        let at = Duration::from_millis(step * 10);
        if let Some(wait) = at.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        let now = Duration::from_millis(100) + started.elapsed();
        if step.is_multiple_of(5) {
            placed.extend(rows_placed(&p.tick(now)));
        }
        if step.is_multiple_of(2)
            && let Some(row) = rows.next()
        {
            p.set_now(now);
            let mut chunk = format!("\x1b[26;1H\x1b[J[tile:a1b2c3 {row:02}/23]");
            for line in ["+------+", "| > ask", "|", "|", "+------+"] {
                chunk.push_str("\r\n");
                chunk.push_str(line);
            }
            placed.extend(rows_placed(&added(
                chunk.as_bytes(),
                &p.feed(chunk.as_bytes()),
            )));
        }
        let crisp = p
            .strips
            .get("a1b2c3")
            .is_some_and(|s| s.len() == 1 && (s[0].lo, s[0].hi, s[0].frame) == (1, 23, None));
        if rows.is_empty() && crisp {
            break;
        }
    }
    let threads = cut_on.lock().unwrap().clone();
    assert!(!threads.is_empty(), "parts of the card were cut");
    assert!(
        threads.iter().all(|t| *t != relay),
        "{} of {} cuts ran on the relay's thread",
        threads.iter().filter(|t| **t == relay).count(),
        threads.len()
    );
    assert!(rows.next().is_none(), "23 rows typed");
    assert!(
        placed.iter().any(|r| *r < 23),
        "a part of the card went up while it was typed: {placed:?}"
    );
    let strips = &p.strips["a1b2c3"];
    assert_eq!(
        strips
            .iter()
            .map(|s| (s.lo, s.hi, s.frame))
            .collect::<Vec<_>>(),
        [(1, 23, None)],
        "the crisp card, whole"
    );
}

/// A card shown in part and scrolled a row a line by the harness's output,
/// faster than its part is cut, goes up where it stands once the output
/// stops, within the part being cut then and its own cut, and a tick: it
/// never waits for the parts of the places it scrolled through.
#[test]
fn precut_a_card_scrolled_by_output_goes_up_one_cut_after_the_output_stops() {
    const CUT_MS: u64 = 150;
    let fake = Fake {
        rows: 23,
        cut_ms: CUT_MS,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None);
    let mut block = String::new();
    for row in 1..=23u16 {
        let _ = write!(block, "[tile:a1b2c3 {row:02}/23]\r\n");
    }
    let _ = p.feed(block.as_bytes());
    assert!(p.whole.contains("a1b2c3"), "typed whole at the top");
    // 26 lines under it, 20 ms apart, a tick every 50 ms: the screen fills
    // with the first 6, and each of the other 20 scrolls the card up a row,
    // leaving its rows 21 to 23 on screen.
    let started = Instant::now();
    let mut lines = 1..=26u16;
    let mut stopped = None;
    let mut step = 0u64;
    while started.elapsed() < Duration::from_secs(8) {
        step += 1;
        let at = Duration::from_millis(step * 10);
        if let Some(wait) = at.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        let now = Duration::from_millis(100) + started.elapsed();
        if step.is_multiple_of(5) {
            let _ = p.tick(now);
        }
        if step.is_multiple_of(2)
            && let Some(n) = lines.next()
        {
            p.set_now(now);
            let line = format!("line {n}\r\n");
            let _ = p.feed(line.as_bytes());
            if lines.is_empty() {
                stopped = Some(Instant::now());
            }
        }
        let placed = p.strips.get("a1b2c3").is_some_and(|s| {
            s.first().is_some_and(|f| f.lo == 21) && s.last().is_some_and(|l| l.hi == 23)
        });
        if placed && stopped.is_some() {
            break;
        }
    }
    let stopped = stopped.expect("26 lines written");
    let late = stopped.elapsed();
    let strips = &p.strips["a1b2c3"];
    assert_eq!(
        (strips[0].lo, strips.last().map(|s| s.hi), strips[0].y),
        (21, Some(23), 0),
        "rows 21 to 23 at the top"
    );
    // The part being cut when the output stopped, the card's own part and a
    // tick, with as much again to spare for a busy machine.
    let bound = Duration::from_millis(2 * (2 * CUT_MS + 50));
    assert!(
        late <= bound,
        "the card went up {late:?} after the output stopped, over {bound:?}"
    );
}

/// A card shown in part and scrolled a row a line by the harness's output
/// during its entrance, with parts that take 150 ms to cut. Its frames'
/// rows, cut ahead, go up wherever it stands (ADR-161), so its entrance
/// goes on while it scrolls, and once the output stops it ends on the
/// crisp card where it stands: it never waits behind cuts asked for the
/// places it scrolled through.
#[test]
fn precut_an_entrance_scrolled_by_output_goes_on_a_frame_a_cut_after_the_output_stops() {
    const CUT_MS: u64 = 150;
    let fake = Fake {
        rows: 23,
        frames: 12,
        cut_ms: CUT_MS,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None);
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let mut block = String::new();
    for row in 1..=23u16 {
        let _ = write!(block, "[tile:a1b2c3 {row:02}/23]\r\n");
    }
    let _ = p.feed(block.as_bytes());
    assert!(p.whole.contains("a1b2c3"), "typed whole at the top");
    // As in the card scrolled with no entrance: 26 lines 20 ms apart, the
    // last 20 scrolling the card up to its rows 21 to 23. The painter's
    // clock goes on 10 ms a step, never more, so a test thread that stalls
    // catches up a tick at a time: the entrance's clock never jumps past
    // frames whose parts it would stand and wait for.
    let started = Instant::now();
    let mut lines = 1..=26u16;
    let mut stopped = None;
    let mut last_shown = None;
    let mut changed = Vec::new();
    let mut step = 0u64;
    while started.elapsed() < Duration::from_secs(8) {
        step += 1;
        let at = Duration::from_millis(step * 10);
        if let Some(wait) = at.checked_sub(started.elapsed()) {
            std::thread::sleep(wait);
        }
        let now = Duration::from_millis(100 + step * 10);
        if step.is_multiple_of(5) {
            let _ = p.tick(now);
        }
        if step.is_multiple_of(2)
            && let Some(n) = lines.next()
        {
            p.set_now(now);
            let line = format!("line {n}\r\n");
            let _ = p.feed(line.as_bytes());
            if lines.is_empty() {
                stopped = Some(Instant::now());
            }
        }
        let shows = p
            .strips
            .get("a1b2c3")
            .and_then(|s| s.first())
            .map(|s| (s.lo, s.frame));
        if shows != last_shown {
            changed.push((Instant::now(), shows));
        }
        last_shown = shows;
        if stopped.is_some() && shows == Some((21, None)) {
            break;
        }
    }
    let stopped = stopped.expect("26 lines written");
    assert_eq!(
        last_shown,
        Some((21, None)),
        "the crisp card at rows 21 to 23"
    );
    let frames: Vec<Option<u16>> = changed.iter().filter_map(|(_, s)| s.map(|s| s.1)).collect();
    assert!(
        frames.iter().filter(|f| f.is_some()).count() > 1,
        "the entrance went on where the card stands: {frames:?}"
    );
    // Each frame where it stands waits for the part being cut, its own part
    // and a tick, with as much again to spare for a busy machine.
    let bound = Duration::from_millis(2 * (2 * CUT_MS + 50));
    let mut last = stopped;
    for (at, shows) in changed.into_iter().filter(|(at, _)| *at >= stopped) {
        let stood = at - last;
        assert!(
            stood <= bound,
            "{stood:?} before {shows:?} went up, over {bound:?}: {frames:?}"
        );
        last = at;
    }
}

/// A pre-cut painter on a 30-row screen with a 23-row card whose frame
/// bands are over a tick's budget, its 12 entrance frames sent ahead, the
/// screen filled by 29 lines.
fn waiting_for_room() -> Painter<Fake> {
    let fake = Fake {
        frames: 14,
        rows: 23,
        huge: true,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_trace();
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.feed(&b"\r\n".repeat(29));
    p
}

#[test]
fn precut_a_dashboard_at_the_foot_shows_immediately_without_waiting_for_room() {
    let mut p = waiting_for_room();
    // Each row is typed above a five-row input box at the foot of the full
    // screen, 120 ms apart, and scrolls the screen a row; a tick every 50 ms.
    let mut rows = 1..=23u16;
    for t in (100..=3600u64).step_by(10) {
        let now = Duration::from_millis(t);
        if t % 50 == 0 {
            // The test's own clock: each part asked is made by the next tick.
            p.settle_cuts();
            let _ = p.tick(now);
        }
        if t % 120 == 0
            && let Some(row) = rows.next()
        {
            p.set_now(now);
            let mut chunk = format!("\x1b[26;1H\x1b[J[tile:a1b2c3 {row:02}/23]");
            for line in ["+------+", "| > ask", "|", "|", "+------+"] {
                chunk.push_str("\r\n");
                chunk.push_str(line);
            }
            let _ = p.feed(chunk.as_bytes());
        }
    }
    assert!(rows.next().is_none(), "23 rows typed");
    let trace = p.take_trace();
    let whole = trace.iter().position(|l| l.contains("a1b2c3 whole:"));
    let first = trace.iter().position(|l| l.contains(" placed "));
    assert!(
        first < whole,
        "placed from row 1 instead of waiting 2.7 s: {trace:#?}"
    );
    assert_eq!(p.strips["a1b2c3"].len(), 1);
    assert_eq!(
        (
            p.strips["a1b2c3"][0].lo,
            p.strips["a1b2c3"][0].hi,
            p.strips["a1b2c3"][0].frame
        ),
        (1, 23, None)
    );
}

#[test]
fn precut_a_card_at_the_foot_enters_from_row_one_and_keeps_going_when_room_opens() {
    let fake = Fake {
        frames: 10,
        rows: 23,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_trace();
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.feed(&b"\r\n".repeat(29));
    // Ten rows typed at the foot of the screen, each scrolling it a row.
    for row in 1..=10u16 {
        let t = 50 + u64::from(row) * 20;
        p.set_now(Duration::from_millis(t));
        let line = format!("[tile:a1b2c3 {row:02}/23]\r\n");
        let _ = p.feed(line.as_bytes());
        if row == 1 {
            // Its first part goes up once cut.
            let _ = cut_by(&mut p, t);
        }
        assert!(
            !p.strips.is_empty(),
            "row {row}: card shows from row 1, never waiting for room"
        );
    }
    let trace = p.take_trace();
    assert!(
        trace.iter().any(|l| l.contains("a1b2c3 entrance starts")),
        "entrance starts on row 1: {trace:#?}"
    );
    assert!(
        !trace.iter().any(|l| l.contains("waiting for room")),
        "never waits for room: {trace:#?}"
    );
    // The reply scrolls the block up to screen row 4, with room for all 23.
    p.set_now(Duration::from_millis(300));
    let _ = p.feed(&b"\r\n".repeat(15));
    assert!(!p.strips.is_empty(), "card stays shown as it scrolls");
    // The rest is typed in place under it, 120 ms apart.
    let mut rows = 11..=23u16;
    for t in (310..=2500u64).step_by(10) {
        let now = Duration::from_millis(t);
        if t % 50 == 0 {
            let _ = p.tick(now);
        }
        if (t - 310) % 120 == 0
            && let Some(row) = rows.next()
        {
            p.set_now(now);
            let line = format!("\x1b[{};1H[tile:a1b2c3 {row:02}/23]", row + 4);
            let _ = p.feed(line.as_bytes());
        }
    }
    assert!(p.whole.contains("a1b2c3"));
    let strips = &p.strips["a1b2c3"];
    assert_eq!(strips.len(), 1, "merged into one whole strip: {strips:?}");
    assert_eq!(
        (strips[0].y, strips[0].lo, strips[0].hi, strips[0].frame),
        (4, 1, 23, None)
    );
}

#[test]
fn precut_an_interrupted_block_gives_the_harness_lines_under_it_back() {
    let fake = Fake {
        rows: 20,
        ..Fake::default()
    };
    let mut p = in_cache(Painter::new(40, 60, Route::KittyPrecut, fake), &["a1b2c3"]);
    let mut term = vt100::Parser::new(40, 60, 0);
    let text =
        |term: &vt100::Parser, y: u16| term.screen().rows(0, 60).nth(usize::from(y)).unwrap();
    // Claude Code types rows 1 to 4 of 20 from screen row 2, a row every
    // 120 ms, its spinner two rows under the last.
    for row in 1..=4u16 {
        p.set_now(Duration::from_millis(u64::from(row) * 120));
        let chunk = format!(
            "\x1b[{};1H\x1b[J[tile:a1b2c3 {row:02}/20]\r\n\r\n* Thinking {row}s (esc to interrupt)",
            row + 2
        );
        term.process(&p.feed(chunk.as_bytes()));
    }
    assert_eq!(
        p.strips["a1b2c3"].last().unwrap().hi,
        20,
        "the whole card while it is typed"
    );
    // The user presses Esc: Claude Code keeps the four rows and writes its
    // Interrupted line and input box under them, which stay under the card
    // until 1.5 s after row 4.
    p.set_now(Duration::from_millis(600));
    let chunk = b"\x1b[7;1H\x1b[J  Interrupted by user\r\n\r\n+------+\r\n| > next\r\n+------+";
    term.process(&p.feed(chunk));
    assert!(!text(&term, 6).contains("Interrupted"), "under the card");
    term.process(&p.tick(Duration::from_millis(1950)));
    assert!(
        !text(&term, 6).contains("Interrupted"),
        "1.47 s after row 4"
    );
    term.process(&p.tick(Duration::from_millis(1980)));
    term.process(&cut_by(&mut p, 1990));
    assert_eq!(
        p.strips["a1b2c3"].last().unwrap().hi,
        4,
        "the card cut to the typed rows"
    );
    assert!(p.blanked.is_empty(), "{:?}", p.blanked);
    assert!(text(&term, 6).contains("Interrupted by user"));
    assert!(text(&term, 9).contains("| > next"));
    // A resize, and Claude Code drawing the screen again, leave it cut.
    let _ = p.resize(40, 70);
    p.set_now(Duration::from_millis(2000));
    let mut chunk = String::from("\x1b[H\x1b[2J");
    for row in 1..=4u16 {
        let _ = write!(chunk, "\x1b[{};1H[tile:a1b2c3 {row:02}/20]", row + 2);
    }
    chunk.push_str("\x1b[7;1H  Interrupted by user\r\n\r\n+------+\r\n| > next\r\n+------+");
    let paint = added(chunk.as_bytes(), &p.feed(chunk.as_bytes()));
    assert_eq!(
        rows_placed(&paint),
        [4],
        "the typed rows only, after a resize"
    );
    // So does a switch to the alternate screen and back.
    p.set_now(Duration::from_millis(2010));
    let _ = p.feed(b"\x1b[?1049h\x1b[2J\x1b[Hless");
    p.set_now(Duration::from_millis(2020));
    let chunk = b"\x1b[?1049l";
    let paint = added(chunk, &p.feed(chunk));
    assert_eq!(
        rows_placed(&paint),
        [4],
        "the typed rows only, back on screen"
    );
    assert!(p.blanked.is_empty(), "{:?}", p.blanked);
    // So does a redraw that reaches the painter a row at a time: rows it
    // has seen before are not new rows.
    let mut chunks = vec![String::from("\x1b[H\x1b[2J")];
    for row in 1..=4u16 {
        chunks.push(format!("\x1b[{};1H[tile:a1b2c3 {row:02}/20]", row + 2));
    }
    chunks.push(String::from(
        "\x1b[7;1H  Interrupted by user\r\n\r\n+------+\r\n| > next\r\n+------+",
    ));
    for (i, chunk) in chunks.iter().enumerate() {
        p.set_now(Duration::from_millis(2030 + 10 * i as u64));
        let paint = added(chunk.as_bytes(), &p.feed(chunk.as_bytes()));
        assert!(
            rows_placed(&paint).iter().all(|r| *r <= 4),
            "the typed rows only, redrawn a row at a time: {:?}",
            rows_placed(&paint)
        );
    }
    assert_eq!(p.strips["a1b2c3"].last().unwrap().hi, 4);
    // Rows typed again reach the whole card again.
    p.set_now(Duration::from_millis(2100));
    let chunk = b"\x1b[7;1H\x1b[J[tile:a1b2c3 05/20]";
    let paint = added(chunk, &p.feed(chunk));
    // The card's rows were made whole, so rows 5 to 20 go up at once.
    assert_eq!(rows_placed(&paint), [16]);
    assert_eq!(p.strips["a1b2c3"].last().unwrap().hi, 20);
}

#[test]
fn precut_a_ticking_line_under_the_block_never_cuts_its_card() {
    let fake = Fake {
        rows: 20,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 60, Route::KittyPrecut, fake);
    // OpenCode types each row into its "Build" line, which moves down under
    // it and ticks between rows; a read can end with the next row half
    // typed.
    for row in 1..=19u16 {
        let at = u64::from(row) * 100;
        for (dt, chunk) in [
            (
                0,
                format!("\x1b[{row};1H\x1b[J[tile:a1b2\r\nBuild {row}.0s"),
            ),
            (20, format!("\x1b[{};1H\x1b[2KBuild {row}.5s", row + 1)),
            (
                40,
                format!("\x1b[{row};1H\x1b[J[tile:a1b2c3 {row:02}/20]\r\nBuild {row}.6s"),
            ),
        ] {
            let now = Duration::from_millis(at + dt);
            let mut out = p.tick(now);
            p.set_now(now);
            out.extend(added(chunk.as_bytes(), &p.feed(chunk.as_bytes())));
            for r in rows_placed(&out) {
                assert_eq!(r, 20, "row {row} at +{dt} ms: the whole card");
            }
            let hi = p.strips.get("a1b2c3").map(|s| s.last().unwrap().hi);
            assert!(hi.is_none_or(|hi| hi == 20), "row {row}: {hi:?}");
        }
    }
}

#[test]
fn precut_rows_not_typed_yet_are_blanked_and_given_back() {
    let mut p = in_cache(
        Painter::new(10, 60, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let mut term = vt100::Parser::new(10, 60, 0);
    // OpenCode's "Build" line sits right under the row being typed.
    let chunk = b"[tile:a1b2c3 01/03] Signups\r\nBuild 12.4s";
    let paint = added(chunk, &p.feed(chunk));
    term.process(&[chunk.as_slice(), &paint].concat());
    assert!(
        sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1),
        "the whole card, as wide as ever: the line under it does not cut it"
    );
    assert_eq!(p.blanked, [(1, 0, 20), (2, 0, 20)]);
    let text =
        |term: &vt100::Parser, y: u16| term.screen().rows(0, 60).nth(usize::from(y)).unwrap();
    assert_eq!(
        text(&term, 1).trim(),
        "",
        "the Build line is under the card"
    );
    // The harness erases the block before typing on: the card goes and its
    // Build line comes back.
    let chunk = b"\x1b[1;1H\x1b[2K";
    let paint = added(chunk, &p.feed(chunk));
    term.process(&[chunk.as_slice(), &paint].concat());
    assert_eq!(p.blanked, []);
    assert_eq!(text(&term, 1).trim(), "Build 12.4s");
    // Typed again in full, the Build line pushed down a row each time.
    let mut p = in_cache(
        Painter::new(10, 60, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let mut term = vt100::Parser::new(10, 60, 0);
    for (row, chunk) in [
        b"[tile:a1b2c3 01/03] Signups\r\nBuild 12.4s".as_slice(),
        b"\r[tile:a1b2c3 02/03]\x1b[K\r\nBuild 12.4s",
        b"\r[tile:a1b2c3 03/03]\x1b[K\r\nBuild 12.4s",
    ]
    .into_iter()
    .enumerate()
    {
        let paint = added(chunk, &p.feed(chunk));
        term.process(&[chunk, &paint].concat());
        assert_eq!(
            p.blanked.len(),
            2 - row,
            "row {}: the rows still to come",
            row + 1
        );
    }
    assert!(p.whole.contains("a1b2c3"));
    assert_eq!(p.strips["a1b2c3"].len(), 1, "one picture all along");
    for y in 0..3usize {
        let under: String = term.screen().rows(0, 20).nth(y).unwrap();
        assert_eq!(under.trim(), "", "row {y} under the card's 20 columns");
    }
    assert_eq!(text(&term, 3).trim(), "Build 12.4s");
}

/// ADR-044/126, as ADR-161 keeps them: a card placed again for a move or
/// a frame covers each row of the picture it replaces, so no update deletes
/// any of them; each goes a tick later. An id deleted and then sent again
/// in the same update is a new picture under an id given back.
#[test]
fn precut_no_update_deletes_a_picture_it_replaces() {
    let fake = Fake {
        rows: 23,
        frames: 6,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None);
    p.pictures.fresh = vec!["a1b2c3".into()];
    let _ = p.tick(Duration::from_millis(40));
    // A full screen: each row typed scrolls the card up while its entrance
    // plays, so it is replaced both for frames and for moves.
    let _ = p.feed(&b"\r\n".repeat(29));
    let on_screen = |p: &Painter<Fake>| -> HashSet<u32> {
        p.strips
            .values()
            .flatten()
            .flat_map(|s| s.images.iter().copied())
            .collect()
    };
    let mut left: HashMap<u32, usize> = HashMap::new();
    let mut shown: HashSet<u32> = HashSet::new();
    let mut deletes = 0;
    let mut rows = 1..=23u16;
    for (step, t) in (50..=1000u64).step_by(10).enumerate() {
        let before = on_screen(&p);
        let now = Duration::from_millis(t);
        let mut out = Vec::new();
        if t % 50 == 0 {
            out.extend(p.tick(now));
        }
        if t % 20 == 0
            && let Some(row) = rows.next()
        {
            p.set_now(now);
            let line = format!("[tile:a1b2c3 {row:02}/23]\r\n");
            out.extend(p.feed(line.as_bytes()));
        }
        let after = on_screen(&p);
        for gone in before.difference(&after) {
            left.insert(*gone, step);
        }
        shown.extend(after.iter().copied());
        let sent_again = |image: u32| {
            let delete = kitty::delete(image);
            out.windows(delete.len())
                .rposition(|w| w == delete.as_slice())
                .is_some_and(|at| contains(&out[at..], format!("i={image},").as_bytes()))
        };
        for image in deleted(&out) {
            deletes += 1;
            if shown.contains(&image) {
                assert!(
                    (!after.contains(&image) || sent_again(image))
                        && left.get(&image).is_some_and(|s| *s < step),
                    "image {image} deleted at {t} ms in the update that replaced it"
                );
            }
        }
    }
    assert!(rows.next().is_none());
    assert!(p.whole.contains("a1b2c3"));
    assert!(deletes > 0, "replaced pictures do go");
    assert!(p.doomed.is_empty(), "and none is left waiting");
}

#[test]
fn precut_a_whole_card_in_two_strips_goes_up_as_one() {
    let mut p = Painter::new(10, 40, Route::KittyPrecut, Fake::default());
    let _ = p.feed(BLOCK);
    // The harness redraws the block's last row: the card loses it a moment,
    // then gets it back.
    let _ = p.feed(b"\x1b[3;1H\x1b[2K");
    let _ = cut_by(&mut p, 50);
    assert_eq!(p.strips["a1b2c3"][0].hi, 2);
    let chunk = b"\x1b[3;1H[tile:a1b2c3 03/03]";
    let paint = added(chunk, &p.feed(chunk));
    let strips = &p.strips["a1b2c3"];
    assert_eq!(strips.len(), 1, "one picture, not a strip added under it");
    assert_eq!((strips[0].lo, strips[0].hi), (1, 3));
    assert!(sends_card(&paint, strips[0].images[0], 1..=3, 20));
}

/// `OpenCode` streaming block row `row` of 3 to screen row `y` (from 1) at
/// column 6, in its own update and colours, as `OpenCode` 1.19.3 wrote it in
/// Warp during a diagnosis of its pre-cut route.
fn opencode_row(y: u16, row: u16) -> Vec<u8> {
    let title = if row == 1 { " Signups dipped" } else { "" };
    format!(
        "\x1b[?2026h\x1b[?25l\x1b[{y};6H\x1b[38;2;238;238;238m\x1b[48;2;10;10;10m\
         [tile:a1b2c3 {row:02}/03]{title}\x1b[0m\x1b[?25h\x1b[?2026l"
    )
    .into_bytes()
}

/// A painter after `OpenCode` streamed a 3-row block a row at a time, its
/// whole card placed once.
fn opencode_streams_a_block() -> Painter<Fake> {
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_trace(),
        &["a1b2c3"],
    );
    for row in 1..=3u16 {
        let _ = p.feed(&opencode_row(row + 1, row));
    }
    assert!(p.whole.contains("a1b2c3"));
    assert_eq!(p.strips["a1b2c3"].len(), 1, "the whole card, placed once");
    p
}

/// The last trace line about card `id`.
fn last_about<'a>(trace: &'a [String], id: &str) -> &'a str {
    trace
        .iter()
        .rev()
        .find(|l| l.contains(&format!(" {id} ")))
        .map_or("", String::as_str)
}

#[test]
fn precut_an_opencode_fenced_block_keeps_its_card_when_the_reply_ends() {
    let mut p = opencode_streams_a_block();
    let image = p.strips["a1b2c3"][0].images[0];
    // OpenCode shows a fenced block's rows as code and never writes them
    // again: the reply ends with its last line and the Build line under it.
    let end = b"\x1b[?2026h\x1b[?25l\x1b[6;6H\x1b[38;2;238;238;238m\x1b[48;2;10;10;10m\
                The W3 dip is marked.\x1b[0m\x1b[8;6H\x1b[38;2;92;156;245m\
                \x1b[48;2;10;10;10m\xe2\x96\xa3 Build\x1b[0m\x1b[?25h\x1b[?2026l";
    let out = p.feed(end);
    assert!(!deleted(&out).contains(&image), "the card stays");
    assert_eq!(p.strips["a1b2c3"][0].images[0], image);
}

#[test]
fn precut_an_opencode_block_drawn_again_as_links_is_no_block() {
    let mut p = opencode_streams_a_block();
    let image = p.strips["a1b2c3"][0].images[0];
    // OpenCode's markdown draws a plain [tile:] line again as a link: teal,
    // underlined, its brackets gone, two spaces where they were. The rows
    // hold no token, so the card goes, which is why the block reaches the
    // model inside a fence (ADR-052).
    let mut links = b"\x1b[?2026h\x1b[?25l".to_vec();
    for row in 1..=3u16 {
        let y = row + 1;
        links.extend(
            format!(
                "\x1b[{y};6H\x1b[38;2;86;182;194m\x1b[48;2;10;10;10m\x1b[4mtile:a1b2c3 {row:02}/03\
                 \x1b[0m\x1b[{y};23H\x1b[38;2;255;255;255m\x1b[48;2;10;10;10m  \x1b[0m"
            )
            .into_bytes(),
        );
    }
    links.extend_from_slice(b"\x1b[?25h\x1b[?2026l");
    let out = p.feed(&links);
    assert!(deleted(&out).contains(&image), "the card is deleted");
    assert!(!p.strips.contains_key("a1b2c3"));
    let trace = p.take_trace();
    assert!(
        last_about(&trace, "a1b2c3")
            .ends_with("a1b2c3 copy lost at screen row 1; pictures deleted"),
        "{trace:#?}"
    );
}

#[test]
fn precut_a_card_scrolled_off_the_foot_says_so_in_the_trace() {
    let mut p = painter(Route::KittyPrecut).with_trace();
    let _ = p.feed(BLOCK);
    // An editor holds the screen's last two rows, under the conversation's
    // eight. The harness inserts lines at the conversation's top, as a pane
    // scrolled back does, until the card's block sits on its last rows, then
    // three more, each pushing the card down a row under the editor, until
    // none of it is left.
    let _ = p.feed(b"\x1b[9;1H> editor\x1b[10;1HBuild\x1b[1;8r\x1b[1;1H\x1b[5L");
    assert!(p.strips.contains_key("a1b2c3"));
    for ms in [50, 100, 150] {
        let _ = p.feed(b"\x1b[1;1H\x1b[L");
        let _ = cut_by(&mut p, ms);
    }
    assert!(p.parser.screen().contents().ends_with("> editor\nBuild"));
    assert!(p.strips.is_empty());
    let trace = p.take_trace();
    assert!(
        last_about(&trace, "a1b2c3").ends_with("a1b2c3 scrolled away; pictures deleted"),
        "{trace:#?}"
    );
}

#[test]
fn precut_a_card_scrolled_off_the_top_says_so_in_the_trace() {
    let mut p = painter(Route::KittyPrecut).with_trace();
    let _ = p.feed(BLOCK);
    // The harness writes a line at the foot of the screen three times, each
    // scrolling the card up a row, until none of its rows is left; each
    // part cut goes up at the tick after it.
    for ms in [50, 100, 150] {
        let _ = p.feed(b"\x1b[10;1H\r\n");
        let _ = cut_by(&mut p, ms);
    }
    assert!(p.strips.is_empty());
    let trace = p.take_trace();
    assert!(
        last_about(&trace, "a1b2c3").ends_with("a1b2c3 scrolled away; pictures deleted"),
        "{trace:#?}"
    );
}

#[test]
fn precut_sessions_number_their_pictures_apart() {
    let first = |session: u64| {
        let mut p = in_cache(
            Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_session(session),
            &["a1b2c3"],
        );
        let _ = p.feed(BLOCK);
        p.strips["a1b2c3"][0].images[0]
    };
    let (a, b) = (first(0x1111), first(0x1112));
    assert_ne!(a, b);
    for id in [a, b] {
        assert!(id >= SESSION_IMAGES && id % 2 == 0, "{id:#x}");
    }
    assert_eq!(a, first(0x1111), "the same session, the same ids");
    // A session's run of ids, thousands long, never meets its neighbour's.
    let run = |session: u64| {
        let mut p = in_cache(
            Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_session(session),
            &["a1b2c3"],
        );
        (0..5000)
            .map(|_| p.take_image_id())
            .collect::<HashSet<u32>>()
    };
    assert!(run(0x1111).is_disjoint(&run(0x1112)));
    // The ids wrap within the session range.
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_session(1),
        &["a1b2c3"],
    );
    p.next_image = LAST_SESSION_IMAGE;
    assert_eq!(p.take_image_id(), LAST_SESSION_IMAGE);
    assert_eq!(p.take_image_id(), SESSION_IMAGES);
    // In kitty the painter's ids are as before.
    let p = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default()).with_session(0x1111);
    assert_eq!(p.next_image, FIRST_IMAGE);
}

/// The highest picture id Konsole draws: it draws nothing under an id
/// above 2^31 - 1 (ADR-044).
const KONSOLE_LAST: u32 = 0x7fff_ffff;

#[test]
fn precut_every_id_a_session_can_take_is_one_konsole_draws() {
    // Where each session starts.
    for session in (0..2048).chain([1 << 31, 1 << 63, u64::MAX - 1, u64::MAX]) {
        let p = in_cache(
            Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_session(session),
            &["a1b2c3"],
        );
        assert!(
            p.next_image <= KONSOLE_LAST,
            "session {session:#x} starts at {:#x}",
            p.next_image
        );
    }
    // The picture a session sends first is the one it starts at.
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_session(0x1111),
        &["a1b2c3"],
    );
    let start = p.next_image;
    let _ = p.feed(BLOCK);
    assert_eq!(p.strips["a1b2c3"][0].images[0], start);
    // A session's ids count up from there by 2 and wrap at the range's
    // last, never past it: both ends are even, so a run reaches the last
    // and wraps from it. Walked from an even id below the top, so an odd
    // last would be stepped over.
    assert!(SESSION_IMAGES.is_multiple_of(2) && LAST_SESSION_IMAGE.is_multiple_of(2));
    p.next_image = (LAST_SESSION_IMAGE & !1) - 2;
    let walked: Vec<u32> = (0..3).map(|_| p.take_image_id()).collect();
    assert!(walked.iter().all(|id| *id <= KONSOLE_LAST), "{walked:x?}");
    assert_eq!(walked[2], SESSION_IMAGES, "{walked:x?}");
}

// The entrance on the pre-cut route: frames sent ahead, one placed per
// tick by the time passed.

/// A pre-cut painter playing entrances, with the card's `frames - 1`
/// entrance frames sent ahead at 50 ms as images [`FIRST_IMAGE`] on.
fn entering_with(fake: Fake) -> Painter<Fake> {
    let mut p = Painter::new(10, 40, Route::KittyPrecut, fake).with_motion(None);
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    p
}

fn entering(frames: u16) -> Painter<Fake> {
    entering_with(Fake {
        frames,
        ..Fake::default()
    })
}

/// The image id of entrance frame `n`'s first row, from frame 1, of the
/// fake's three-row card: frame 0, the card at no opacity, is never sent,
/// and each frame is a picture a row.
fn frame_image(n: u32) -> u32 {
    FIRST_IMAGE + 2 * 3 * (n - 1)
}

/// The image ids of entrance frame `n`'s three rows ([`frame_image`]).
fn frame_rows(n: u32) -> Vec<u32> {
    (0..3).map(|r| frame_image(n) + 2 * r).collect()
}

/// Whether `paint` places `rows` pictures sent ahead, one a row of 20
/// columns, under image ids counting up from `image` by two, at any
/// stacking order.
fn places(paint: &[u8], image: u32, rows: u16) -> bool {
    (0..u32::from(rows)).all(|r| {
        let image = image + 2 * r;
        contains(
            paint,
            format!("\x1b_Ga=p,q=2,C=1,i={image},p=1,c=20,r=1,z=").as_bytes(),
        )
    })
}

/// The image ids `paint` deletes, in order.
fn deleted(paint: &[u8]) -> Vec<u32> {
    const KEY: &[u8] = b"\x1b_Ga=d,d=I,q=2,i=";
    paint
        .windows(KEY.len())
        .enumerate()
        .filter(|(_, w)| *w == KEY)
        .map(|(at, _)| {
            let digits: String = paint[at + KEY.len()..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .map(|b| char::from(*b))
                .collect();
            digits.parse().unwrap()
        })
        .collect()
}

/// The bytes that blank screen row `y` from column 0 over `width` columns
/// on the terminal's default background.
fn blank_row(y: u16, width: usize) -> Vec<u8> {
    [
        format!("\x1b[{};1H\x1b[0m", y + 1).into_bytes(),
        vec![b' '; width],
    ]
    .concat()
}

#[test]
fn precut_sends_the_entrance_ahead_as_an_image_per_frame() {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPrecut,
        Fake {
            frames: 4,
            ..Fake::default()
        },
    )
    .with_motion(None);
    p.pictures.fresh = vec!["a1b2c3".into()];
    assert!(
        p.tick(Duration::from_millis(50)).is_empty(),
        "its frames are cut first"
    );
    p.settle_cuts();
    let ahead = p.tick(Duration::from_millis(50));
    let frame = |n: u32| -> Vec<u8> {
        frame_rows(n)
            .into_iter()
            .zip(0..)
            .flat_map(|(image, row)| {
                kitty::transmit_png(image, format!("frame {n} band {row} 1").as_bytes())
            })
            .collect()
    };
    assert_eq!(
        ahead,
        [frame(1), frame(2)].concat(),
        "a picture a row, no placement, not frame 0, and not the \
         half-resolution settled card"
    );
    assert!(p.tick(Duration::from_millis(100)).is_empty(), "sent once");
}

#[test]
fn precut_places_a_frame_per_tick_then_the_crisp_card() {
    let mut p = entering(4).with_trace();
    let paint = added(BLOCK, &p.feed(BLOCK));
    // Frame 0 is the card at no opacity: the first showing places frame 1.
    assert!(places(&paint, frame_image(1), 3));
    assert!(
        !contains(&paint, b"a=t") && !contains(&paint, b"a=T"),
        "sent ahead"
    );
    // Shown at 50 ms as if begun at 0 ms: frame 2 at 100 ms, the crisp card
    // at 150 ms, each over the one it replaces, which goes a tick later.
    assert!(!contains(&p.tick(Duration::from_millis(80)), b"\x1b_G"));
    let paint = p.tick(Duration::from_millis(100));
    assert!(places(&paint, frame_image(2), 3));
    assert!(deleted(&paint).is_empty(), "frame 1 stays under frame 2");
    let paint = p.tick(Duration::from_millis(150));
    let crisp = frame_image(3);
    assert!(sends_card(&paint, crisp, 1..=3, 20));
    assert_eq!(
        deleted(&paint),
        frame_rows(1),
        "frame 1, replaced a tick ago; frame 0 was never sent"
    );
    assert_eq!(deleted(&p.tick(Duration::from_millis(200))), frame_rows(2));
    assert!(p.tick(Duration::from_millis(250)).is_empty(), "settled");
    assert_eq!(p.feed(b"x"), b"x", "and stays so");
    let trace = p.take_trace();
    assert!(trace.iter().any(|l| l.contains("a1b2c3 entrance starts")));
    assert!(trace.iter().any(|l| l.contains("a1b2c3 entrance over")));
}

#[test]
fn precut_a_late_tick_skips_to_the_frame_for_the_time_passed() {
    let mut p = entering(6);
    let _ = p.feed(BLOCK);
    let _ = p.tick(Duration::from_millis(100));
    // Five frames, begun at 0 ms; at 210 ms it is frame 4's turn.
    let paint = p.tick(Duration::from_millis(210));
    assert!(places(&paint, frame_image(4), 3));
    assert!(!contains(
        &paint,
        format!("i={},", frame_image(3)).as_bytes()
    ));
    // Past the end: the crisp card, and the frame never placed is freed.
    let paint = p.tick(Duration::from_millis(250));
    let crisp = row_images(&p, "a1b2c3");
    assert_eq!(crisp.len(), 3);
    for (row, image) in (1..=3u16).zip(crisp) {
        assert!(sends_card(&paint, image, row..=row, 20), "row {row}");
    }
    for image in frame_rows(3) {
        assert!(contains(&paint, &kitty::delete(image)));
    }
    assert!(p.reels.is_empty());
}

#[test]
fn precut_a_card_moved_mid_entrance_keeps_its_frame_and_never_restarts() {
    let mut p = entering(6);
    let chunk = [b"\r\n".as_slice(), BLOCK].concat();
    let _ = p.feed(&chunk);
    let _ = p.tick(Duration::from_millis(150));
    // Frame 3 is on screen; the harness scrolls the block up a row.
    let paint = added(b"\x1b[10;1H\r\n", &p.feed(b"\x1b[10;1H\r\n"));
    assert!(
        p.pictures.frame_bands.is_empty(),
        "frame 3's rows, cut ahead, are sent again as they are: {:?}",
        p.pictures.frame_bands
    );
    assert!(
        !contains(&paint, b"a=p,"),
        "no frame sent ahead is placed again"
    );
    let strip = p.strips["a1b2c3"][0].clone();
    assert_eq!((strip.y, strip.frame), (0, Some(3)));
    // Frame 3 again, a picture a row under new ids: a picture placed once
    // is never placed again.
    let again = |z| {
        strip.images.iter().zip(0..).all(|(image, row)| {
            let png = format!("frame 3 band {row} 1");
            contains(
                &paint,
                &kitty::show_png_over(*image, png.as_bytes(), 20, 1, None, z),
            )
        })
    };
    assert_eq!(strip.images.len(), 3);
    assert!((1..500).any(again), "{:?}", String::from_utf8_lossy(&paint));
    assert!(!contains(&paint, &kitty::delete(frame_image(3))));
    // The next tick goes on from frame 4, sent ahead and never placed, and
    // frame 3 goes, its data kept while frame 4 still waits: kitty frees
    // with any image's data that of every image with no placement.
    let paint = p.tick(Duration::from_millis(200));
    assert!(places(&paint, frame_image(4), 3));
    assert!(contains(&paint, &kitty::unplace(frame_image(3))));
    assert!(
        deleted(&paint).is_empty(),
        "no data freed while a frame waits"
    );
    // Its data goes once the entrance is over and frame 2, skipped and
    // never placed, is deleted: no frame waits.
    let paint = p.tick(Duration::from_millis(250));
    assert!(contains(&paint, &kitty::delete(frame_image(3))));
    // Once over, a resize places the crisp card, not the entrance again.
    let _ = p.tick(Duration::from_millis(400));
    let paint = p.resize(10, 40);
    let paint = [paint, p.feed(b" ")].concat();
    assert!(contains(&paint, b"a=T"));
    assert!(!contains(&paint, b"a=p,"));
    assert_eq!(p.strips["a1b2c3"][0].frame, None);
}

/// kitty frees at a delete of any image's data (`d=I`) every image with no
/// placement: a card's entrance dropped while another card's waits, sent
/// and not shown yet, goes with its data kept (`d=i`), and its data goes at
/// the first tick none waits.
#[test]
fn an_entrance_dropped_while_another_waits_keeps_its_data_until_none_does() {
    let mut p = painter(Route::KittyPlaceholders).with_motion(None);
    let ready = |image| super::Entrance {
        image,
        size_px: (40, 30),
        last: 4,
        frame_ms: 50,
        shown: 1,
        state: super::Play::Ready,
        queued: Duration::ZERO,
    };
    p.entrances.insert("aaaaaa".into(), ready(FIRST_IMAGE));
    p.entrances.insert("bbbbbb".into(), ready(FIRST_IMAGE + 2));
    let mut out = Vec::new();
    p.settle(&mut out, "aaaaaa");
    assert_eq!(out, kitty::unplace(FIRST_IMAGE), "the other still waits");
    assert!(!contains(&p.tick(Duration::from_millis(50)), b"d=I"));
    let mut out = Vec::new();
    p.settle(&mut out, "bbbbbb");
    assert_eq!(out, kitty::delete(FIRST_IMAGE + 2), "none waits now");
    let paint = p.tick(Duration::from_millis(100));
    assert!(contains(&paint, &kitty::delete(FIRST_IMAGE)), "{paint:?}");
    assert!(p.tick(Duration::from_millis(150)).is_empty(), "freed once");
}

/// Placeholders: a narrowing that rewraps a card's copies past the new
/// width ([`super::Painter::rewrap`]) while another card's entrance is
/// sent and not shown yet deletes the card's picture with its data kept
/// (`d=i`), as kitty frees at a `d=I` every image with no placement, the
/// waiting entrance with them; the data goes at the first tick none waits.
#[test]
fn a_rewrap_while_an_entrance_waits_keeps_its_data_until_none_does() {
    let mut p = painter(Route::KittyPlaceholders).with_motion(None);
    p.entrances.insert(
        "bbbbbb".into(),
        super::Entrance {
            image: FIRST_IMAGE,
            size_px: (40, 30),
            last: 4,
            frame_ms: 50,
            shown: 1,
            state: super::Play::Ready,
            queued: Duration::ZERO,
        },
    );
    let card = p.cards.id("aaaaaa");
    p.uploaded.insert("aaaaaa".into());
    p.wide.insert(card, ("aaaaaa".into(), 41));
    let out = p.rewrap(30);
    assert!(contains(&out, &kitty::unplace(card)), "{out:?}");
    assert!(!contains(&out, b"d=I"), "the entrance waits: {out:?}");
    let mut out = Vec::new();
    p.settle(&mut out, "bbbbbb");
    let paint = p.tick(Duration::from_millis(50));
    assert!(contains(&paint, &kitty::delete(card)), "{paint:?}");
    assert!(p.tick(Duration::from_millis(100)).is_empty(), "freed once");
}

/// A card whose entrance is sent ahead and whose block is not typed:
/// while its frames wait, a delete keeps the image's data (`d=i`), and
/// [`super::AHEAD_WAIT`], 10 s, after they were queued at 50 ms the
/// entrance is dropped, its frames deleted, and the data kept goes.
#[test]
fn precut_an_entrance_whose_card_does_not_show_in_10_s_is_dropped() {
    let mut p = entering(4);
    assert!(p.reels["a1b2c3"].waits(), "frames 1 and 2 sent ahead");
    let mut out = Vec::new();
    p.delete_image(&mut out, 999);
    assert_eq!(out, kitty::unplace(999), "its frames wait");
    let paint = p.tick(Duration::from_millis(10_000));
    assert!(deleted(&paint).is_empty(), "kept within 10 s: {paint:?}");
    let paint = p.tick(Duration::from_millis(10_050));
    let mut gone = deleted(&paint);
    gone.sort_unstable();
    let mut expected = [frame_rows(1), frame_rows(2), vec![999]].concat();
    expected.sort_unstable();
    assert_eq!(gone, expected, "its frames, then the data kept");
    assert!(p.unfreed.is_empty() && p.reels.is_empty());
    assert!(
        p.tick(Duration::from_millis(10_100)).is_empty(),
        "freed once"
    );
}

/// A block typed after its entrance sent ahead was dropped
/// ([`precut_an_entrance_whose_card_does_not_show_in_10_s_is_dropped`])
/// shows the crisp card, its rows sent then, and no entrance frame.
#[test]
fn precut_a_block_typed_after_its_entrance_was_dropped_shows_the_crisp_card() {
    let mut p = entering(4);
    let _ = p.tick(Duration::from_millis(10_050));
    assert!(p.reels.is_empty());
    let paint = added(BLOCK, &p.feed(BLOCK));
    let images = row_images(&p, "a1b2c3");
    assert_eq!(images.len(), 3, "{:?}", p.strips);
    assert!(p.strips["a1b2c3"].iter().all(|s| s.frame.is_none()));
    for (row, image) in images.into_iter().enumerate() {
        let png = format!("band {row} 1");
        assert!(
            (1..500).any(|z| contains(
                &paint,
                &kitty::show_png_over(image, png.as_bytes(), 20, 1, None, z)
            )),
            "row {row} sent under {image}: {:?}",
            String::from_utf8_lossy(&paint)
        );
    }
}

/// Placeholders: an entrance sent ahead whose card has not shown in
/// [`super::AHEAD_WAIT`], 10 s, after it was queued at 50 ms is dropped
/// with the data kept meanwhile, and a block typed then shows the settled
/// card through its placeholder cells, no entrance frame cued.
#[test]
fn an_entrance_whose_card_does_not_show_in_10_s_is_dropped() {
    let mut p = sent_ahead(3);
    let anim = FIRST_IMAGE;
    let mut out = Vec::new();
    p.delete_image(&mut out, 999);
    assert_eq!(out, kitty::unplace(999), "the entrance waits");
    let paint = p.tick(Duration::from_millis(10_000));
    assert!(!contains(&paint, b"d=I"), "kept within 10 s: {paint:?}");
    let paint = p.tick(Duration::from_millis(10_050));
    assert_eq!(deleted(&paint), vec![anim, 999]);
    assert!(p.unfreed.is_empty() && p.entrances.is_empty());
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(
        !contains(&paint, &kitty::show_frame(anim, 2)),
        "no entrance"
    );
    for row in kitty::placeholder_rows(FIRST_CARD, 20, 3) {
        assert!(contains(&paint, row.as_bytes()), "{paint:?}");
    }
}

/// The entrance frames trace lines say were placed, in order.
fn frames_placed(trace: &[String]) -> Vec<u16> {
    trace
        .iter()
        .filter_map(|l| l.split(" placed frame ").nth(1))
        .filter_map(|rest| rest.split(' ').next()?.parse().ok())
        .collect()
}

/// A 38-row dashboard whose frame bands are over a tick's budget, its 12
/// entrance frames sent ahead, its block typed whole at screen row 1 of 50
/// at 50 ms, the entrance begun at 0 ms.
fn dashboard_entering() -> Painter<Fake> {
    let fake = Fake {
        frames: 14,
        rows: 38,
        huge: true,
        ..Fake::default()
    };
    let mut p = Painter::new(50, 40, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_trace();
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let mut chunk = String::from("\r\n");
    for row in 1..=38u16 {
        let _ = write!(chunk, "[tile:a1b2c3 {row:02}/38]\r\n");
    }
    let _ = p.feed(chunk.as_bytes());
    p
}

#[test]
fn precut_a_dashboard_moved_mid_entrance_goes_on_to_its_next_frame() {
    let mut p = dashboard_entering();
    for t in [100, 150, 200] {
        let _ = p.tick(Duration::from_millis(t));
    }
    assert_eq!(frames_placed(&p.take_trace()), [1, 2, 3, 4]);
    // Frame 4 is on screen; the harness scrolls the card up a row. Frame 4's
    // band is over the tick's budget and a picture placed once is never
    // placed again, so frame 5, sent ahead, goes up a tick early.
    let paint = added(b"\x1b[50;1H\r\n", &p.feed(b"\x1b[50;1H\r\n"));
    // Frame 5's first row, of a 38-row card's frames a picture a row.
    assert!(places(&paint, FIRST_IMAGE + 2 * 38 * 4, 38));
    assert_eq!(p.strips["a1b2c3"][0].y, 0);
    let mut placed = frames_placed(&p.take_trace());
    for t in (250..=650).step_by(50) {
        let paint = p.tick(Duration::from_millis(t));
        if t == 250 {
            assert!(!contains(&paint, b"a=p,"), "frame 5's turn: it is up");
        }
    }
    let trace = p.take_trace();
    placed.extend(frames_placed(&trace));
    assert_eq!(placed, [5, 6, 7, 8, 9, 10, 11, 12], "{trace:#?}");
    assert!(
        !trace.iter().any(|l| l.contains("entrance dropped")),
        "{trace:#?}"
    );
    assert_eq!(p.strips["a1b2c3"][0].frame, None, "the crisp card ends it");
}

/// A card typed while its entrance is still going to the terminal, a
/// frame a tick, shows settled: the frame not sent never reaches the
/// terminal, so the ids taken for its rows go straight back, and the card's
/// own rows take them, not new ones (ADR-044, ADR-161).
#[test]
fn precut_an_entrance_dropped_with_frames_unsent_gives_their_ids_back() {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPrecut,
        Fake {
            frames: 4,
            huge: true,
            ..Fake::default()
        },
    )
    .with_motion(None)
    .with_trace();
    p.pictures.fresh = vec!["a1b2c3".into()];
    let _ = p.tick(Duration::from_millis(50));
    p.settle_cuts();
    let _ = p.tick(Duration::from_millis(50));
    assert_eq!(p.outbox.len(), 1, "frame 1 sent, frame 2 not yet");
    let paint = added(BLOCK, &p.feed(BLOCK));
    let trace = p.take_trace();
    assert!(
        trace
            .iter()
            .any(|l| l.contains("entrance dropped: 1 of 2 frames in the terminal, 1 frames unsent")),
        "{trace:#?}"
    );
    let unsent = [FIRST_IMAGE + 6, FIRST_IMAGE + 8, FIRST_IMAGE + 10];
    let mut rows = row_images(&p, "a1b2c3");
    rows.sort_unstable();
    assert_eq!(rows, unsent, "{paint:?}");
}

#[test]
fn precut_a_dashboard_moved_on_its_last_frame_names_the_frame_it_could_not_send() {
    let mut p = dashboard_entering();
    let _ = p.tick(Duration::from_millis(600));
    assert_eq!(p.strips["a1b2c3"][0].frame, Some(12));
    let _ = p.feed(b"\x1b[50;1H\r\n");
    assert_eq!(p.strips["a1b2c3"][0].frame, None);
    let trace = p.take_trace();
    assert!(
        trace.iter().any(|l| l.ends_with(
            "a1b2c3 shown settled; entrance dropped: frame 12 is 2723840 bytes, 0 frames unsent"
        )),
        "{trace:#?}"
    );
}

#[test]
fn precut_cards_enter_on_their_own_clocks_a_tick_apart() {
    let mut p = entering(4);
    p.pictures.fresh = vec![SECOND.into()];
    cut_ahead(&mut p, 50);
    let _ = p.feed(BLOCK);
    p.set_now(Duration::from_millis(100));
    let second =
        format!("[tile:{SECOND} 01/03]\r\n[tile:{SECOND} 02/03]\r\n[tile:{SECOND} 03/03]\r\n");
    let _ = p.feed(second.as_bytes());
    let frame = |p: &Painter<Fake>, id: &str| p.strips[id][0].frame;
    assert_eq!((frame(&p, "a1b2c3"), frame(&p, SECOND)), (Some(2), Some(1)));
    let _ = p.tick(Duration::from_millis(150));
    assert_eq!((frame(&p, "a1b2c3"), frame(&p, SECOND)), (None, Some(2)));
    let _ = p.tick(Duration::from_millis(200));
    assert_eq!((frame(&p, "a1b2c3"), frame(&p, SECOND)), (None, None));
}

#[test]
fn precut_the_entrance_plays_on_the_whole_card_from_its_first_typed_row() {
    let mut p = entering(4);
    let chunk = b"[tile:a1b2c3 01/03] Signups\r\n";
    let paint = added(chunk, &p.feed(chunk));
    assert!(
        places(&paint, frame_image(1), 3),
        "the whole card's first frame, from the block's first row"
    );
    assert!(p.pictures.frame_bands.is_empty(), "the frame sent ahead");
    let chunk = b"[tile:a1b2c3 02/03]\r\n";
    let paint = added(chunk, &p.feed(chunk));
    assert!(!contains(&paint, b"\x1b_G"), "row 2 changes nothing");
    let paint = p.tick(Duration::from_millis(100));
    assert!(places(&paint, frame_image(2), 3));
    let chunk = b"[tile:a1b2c3 03/03]\r\n";
    let paint = added(chunk, &p.feed(chunk));
    assert!(!contains(&paint, b"\x1b_G"), "nor does row 3");
    assert!(p.whole.contains("a1b2c3"));
    let paint = p.tick(Duration::from_millis(150));
    let crisp = p.strips["a1b2c3"][0].clone();
    assert_eq!((p.strips["a1b2c3"].len(), crisp.frame), (1, None));
    assert!(sends_card(&paint, crisp.images[0], 1..=3, 20));
}

#[test]
fn precut_a_card_shown_before_its_entrance_arrives_stays_settled() {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPrecut,
        Fake {
            frames: 4,
            ..Fake::default()
        },
    )
    .with_motion(None);
    // Typed before its rows are cut: it goes up whole at once, then a
    // picture a row where it stands once they are made.
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(sends_whole(&paint, FIRST_IMAGE, 3, 20, 1), "{paint:?}");
    let paint = cut_by(&mut p, 20);
    assert!(
        sends_rows(&paint, FIRST_IMAGE + 2, 1..=3, 20, 2),
        "{paint:?}"
    );
    p.pictures.fresh = vec!["a1b2c3".into()];
    assert!(p.tick(Duration::from_millis(50)).is_empty(), "never sent");
    p.settle_cuts();
    assert!(p.tick(Duration::from_millis(50)).is_empty(), "never sent");
    assert!(p.reels.is_empty());
}

#[test]
fn precut_frames_sent_each_tick_and_too_large_ones_drop_the_entrance() {
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPrecut,
        Fake {
            frames: 4,
            ..Fake::default()
        },
    )
    .with_motion(None)
    .with_frames_each_tick();
    p.pictures.fresh = vec!["a1b2c3".into()];
    assert!(
        p.tick(Duration::from_millis(50)).is_empty(),
        "nothing ahead"
    );
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(!contains(&paint, b"\x1b_G"), "frame 1's rows are being cut");
    // The entrance's clock stands until frame 1 is cut (ADR-162).
    let paint = cut_by(&mut p, 50);
    let id = p.strips["a1b2c3"][0].images[0];
    let frame = |paint: &[u8], image: u32, n: u16, z: i32| {
        (0..3u32).all(|row| {
            let png = format!("frame {n} band {row} 1");
            contains(
                paint,
                &kitty::show_png_over(image + 2 * row, png.as_bytes(), 20, 1, None, z),
            )
        })
    };
    assert!(frame(&paint, id, 1, 1), "a picture a row");
    // Frame 2's rows were asked ahead with frame 1.
    let paint = cut_by(&mut p, 100);
    let next = p.strips["a1b2c3"][0].images[0];
    assert!(frame(&paint, next, 2, 2));
    assert!(!contains(&paint, &kitty::delete(id)), "a tick later");
    // A dashboard's frame is over the tick's budget: the crisp card.
    let mut p = Painter::new(
        10,
        40,
        Route::KittyPrecut,
        Fake {
            frames: 4,
            huge: true,
            ..Fake::default()
        },
    )
    .with_motion(None)
    .with_frames_each_tick()
    .with_trace();
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let paint = added(BLOCK, &p.feed(BLOCK));
    assert!(
        !contains(&paint, b"\x1b_Ga=T"),
        "frame 1's rows are being cut"
    );
    let paint = cut_by(&mut p, 60);
    assert!(
        sends_rows(&paint, FIRST_IMAGE, 1..=3, 20, 1),
        "the frames cut as placed took no ids ahead"
    );
    assert!(p.reels.is_empty());
    assert_eq!(p.strips["a1b2c3"][0].frame, None);
    let trace = p.take_trace();
    assert!(
        trace
            .iter()
            .any(|l| l.contains("entrance dropped: frame 1 is 215040 bytes")),
        "{trace:#?}"
    );
}

#[test]
fn a_block_whose_read_ends_mid_sequence_is_painted_in_that_read() {
    // The harness wrote the block in one go; the read ended inside the SGR
    // that starts the next line.
    for route in [Route::KittyPrecut, Route::KittyPlaceholders] {
        let mut p = painter(route);
        let chunk = [BLOCK, b"\x1b[3".as_slice()].concat();
        let out = p.feed(&chunk);
        assert!(out.starts_with(SYNC_ON), "{route:?}");
        let body = &out[SYNC_ON.len()..];
        assert!(
            body.starts_with(BLOCK),
            "{route:?}: the harness's bytes first"
        );
        assert!(
            contains(body, b"\x1b_G"),
            "{route:?}: the card is drawn now"
        );
        assert!(
            body.ends_with(b"\x1b[?2026l\x1b[3"),
            "{route:?}: the unfinished sequence follows the paint's update"
        );
        let rest = p.feed(b"1mok");
        assert_eq!(rest, b"1mok", "{route:?}: nothing painted twice");
    }
}

#[test]
fn a_read_that_begins_mid_sequence_paints_its_rows_in_the_update() {
    // The previous read ended inside the SGR that starts the second row;
    // this read begins with that SGR's end, then two typed rows. The
    // sequence's end passes before the paint's update, the rows go in it.
    for route in [Route::KittyPrecut, Route::KittyPlaceholders] {
        let mut p = painter(route);
        let first = b"[tile:a1b2c3 01/03] Signups dipped\r\n\x1b[48;2;10;10";
        let first_out = p.feed(first);
        assert!(
            first_out.ends_with(b"\x1b[?2026l\x1b[48;2;10;10"),
            "{route:?}: the unfinished sequence follows the paint's update"
        );
        let rows = b"[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";
        let out = p.feed(&[b";10m".as_slice(), rows].concat());
        let expected = [b";10m".as_slice(), SYNC_ON, rows].concat();
        assert!(
            out.starts_with(&expected),
            "{route:?}: the rows follow the update's start, not the sequence's end: {:?}",
            String::from_utf8_lossy(&out)
        );
        // On the pre-cut and placeholder routes the card starts on row 1;
        // rows 2..3 are blanked under the pre-cut strip or drawn as placeholders.
        let drawn = match route {
            Route::KittyPrecut => contains(&first_out, b"\x1b_G") && contains(&out, &[b' '; 20]),
            Route::KittyPlaceholders => {
                contains(&first_out, b"\x1b_G") && contains(&out, "\u{10EEEE}".as_bytes())
            }
            _ => contains(&out, b"\x1b_G"),
        };
        assert!(drawn, "{route:?}: the rows are drawn");
        assert!(out.ends_with(b"\x1b[?2026l"), "{route:?}");
    }
}

#[test]
fn precut_pi_streamed_closing_fence_is_blanked_left_of_a_growing_card() {
    // Pi streams a fenced block with its closing fence under the last row
    // typed so far, two columns left of the card's.
    let mut p = in_cache(
        Painter::new(10, 60, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let mut term = vt100::Parser::new(10, 60, 0);
    for (typed, chunk) in [
        b"```tiles\r\n  [tile:a1b2c3 01/03] Signups\r\n```".as_slice(),
        b"\r  [tile:a1b2c3 02/03]\x1b[K\r\n```",
        b"\r  [tile:a1b2c3 03/03]\x1b[K\r\n```",
    ]
    .into_iter()
    .enumerate()
    {
        term.process(&p.feed(chunk));
        let rows: Vec<String> = term
            .screen()
            .rows(0, 60)
            .map(|r| r.trim_end().to_string())
            .collect();
        assert!(
            rows.iter().all(|r| !r.contains('`')),
            "row {} typed: {rows:?}",
            typed + 1
        );
    }
    assert!(p.whole.contains("a1b2c3"));
    assert_eq!(p.strips["a1b2c3"].len(), 1, "one picture all along");
}

#[test]
fn precut_a_resize_keeps_the_card_until_it_is_placed_again() {
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()).with_trace(),
        &["a1b2c3"],
    );
    let chunk = [b"\x1b[5;1H".as_slice(), BLOCK].concat();
    let _ = p.feed(&chunk);
    let old = row_images(&p, "a1b2c3");
    let image = old[0];
    // The terminal loses three rows; the harness has not drawn yet.
    p.set_now(Duration::from_millis(100));
    let out = p.resize(7, 40);
    assert!(deleted(&out).is_empty(), "no picture deleted on the resize");
    for t in [150, 200, 250, 300] {
        let out = p.tick(Duration::from_millis(t));
        assert!(deleted(&out).is_empty(), "{t} ms: a quiet harness keeps it");
    }
    assert_eq!(p.strips["a1b2c3"][0].images[0], image);
    // The harness draws its screen again, the block three rows up: the card
    // goes up there, over the old picture, which goes a tick later.
    p.set_now(Duration::from_millis(320));
    let chunk = [b"\x1b[H\x1b[2J\x1b[2;1H".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    assert_eq!(rows_placed(&paint), [3]);
    assert!(
        deleted(&paint).iter().all(|i| !old.contains(i)),
        "not in the same update: the terminal may have moved them anywhere"
    );
    let strip = p.strips["a1b2c3"][0].clone();
    assert_eq!((strip.y, strip.lo), (1, 1));
    assert_ne!(strip.images[0], image);
    let out = p.tick(Duration::from_millis(400));
    assert_eq!(deleted(&out), old, "the old pictures go a tick later");
    let trace = p.take_trace();
    assert!(
        trace
            .iter()
            .any(|l| l.contains("resized to 7 by 40; 1 cards kept until placed again")),
        "{trace:#?}"
    );
}

#[test]
fn precut_a_resize_places_the_card_again_where_its_block_stands() {
    // The harness draws the block on the same row after the resize, but
    // the terminal may have moved the picture with its text: placed again.
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let _ = p.feed(BLOCK);
    let image = p.strips["a1b2c3"][0].images[0];
    let _ = p.resize(12, 40);
    p.set_now(Duration::from_millis(100));
    let chunk = [b"\x1b[H\x1b[2J".as_slice(), BLOCK].concat();
    let paint = added(&chunk, &p.feed(&chunk));
    assert_eq!(rows_placed(&paint), [3]);
    assert_ne!(p.strips["a1b2c3"][0].images[0], image);
    assert!(p.resized.is_empty());
    // Typed on, it stays put.
    p.set_now(Duration::from_millis(200));
    let paint = added(b"more", &p.feed(b"more"));
    assert_eq!(rows_placed(&paint), [] as [u16; 0]);
}

/// What a terminal shows of `term`'s screen, a string a row.
fn screen_rows(term: &vt100::Parser) -> Vec<String> {
    let (rows, cols) = term.screen().size();
    (0..rows)
        .map(|y| {
            (0..cols)
                .map(
                    |x| match term.screen().cell(y, x).map(vt100::Cell::contents) {
                        Some(c) if !c.is_empty() => c.to_string(),
                        _ => " ".to_string(),
                    },
                )
                .collect()
        })
        .collect()
}

/// The rows of `term` that show a token's text.
fn tokens_shown(term: &vt100::Parser) -> Vec<usize> {
    screen_rows(term)
        .iter()
        .enumerate()
        .filter(|(_, row)| row.contains("[tile:"))
        .map(|(y, _)| y)
        .collect()
}

/// `OpenCode`'s frame from screen `old` to `new`, a string a row padded
/// with spaces: only the cells that changed, in one synchronized update,
/// as its renderer writes.
fn diff_frame(old: &[&str], new: &[&str]) -> Vec<u8> {
    let mut out = b"\x1b[?2026h".to_vec();
    for (y, (a, b)) in old.iter().zip(new).enumerate() {
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        for x in 0..a.len().max(b.len()) {
            let c = b.get(x).copied().unwrap_or(' ');
            if a.get(x).copied().unwrap_or(' ') != c {
                out.extend(format!("\x1b[{};{}H{c}", y + 1, x + 1).into_bytes());
            }
        }
    }
    out.extend_from_slice(b"\x1b[?2026l");
    out
}

#[test]
fn a_token_row_the_harness_writes_again_unchanged_is_blanked_again() {
    // `OpenCode` in Rex, closing Rex's side panel: the wrapper sees the
    // terminal widen, `OpenCode` asks the window's size (`CSI 14 t`), which
    // the painter paints after, then draws its whole screen again with the
    // same rows. The tokens it wrote again showed beside and under the card
    // for good.
    let screen = [
        b"\x1b[?2026h\x1b[2;6H".as_slice(),
        b"[tile:a1b2c3 01/03] Signups dipped\x1b[3;6H[tile:a1b2c3 02/03]",
        b"\x1b[4;6H[tile:a1b2c3 03/03]\x1b[6;1HTL;DR: done\x1b[?2026l",
    ]
    .concat();
    for route in [Route::KittyPrecut, Route::KittyPlaceholders] {
        let mut p = Painter::new(10, 40, route, Fake::default());
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(&screen));
        assert_eq!(tokens_shown(&term), [] as [usize; 0], "{route:?}");
        p.set_now(Duration::from_millis(200));
        term.screen_mut().set_size(10, 50);
        term.process(&p.resize(10, 50));
        p.set_now(Duration::from_millis(210));
        term.process(&p.feed(b"\x1b[14t"));
        p.set_now(Duration::from_millis(300));
        term.process(&p.feed(&screen));
        assert_eq!(
            tokens_shown(&term),
            [] as [usize; 0],
            "{route:?}: the rows written again are blanked again"
        );
    }
}

#[test]
fn precut_rows_a_moved_card_left_get_the_harness_text_back_letter_for_letter() {
    // `OpenCode` scrolls the conversation a row up, writing only the cells
    // that changed: "Pulled" shares "le" with "[tile:", so those two cells
    // stayed as the card's blanks once the card had moved off them.
    let before = [
        "header",
        "[tile:a1b2c3 01/03] Signups dipped",
        "[tile:a1b2c3 02/03]",
        "[tile:a1b2c3 03/03]",
        "Pulled from here",
        "",
    ];
    let after = [
        "[tile:a1b2c3 01/03] Signups dipped",
        "[tile:a1b2c3 02/03]",
        "[tile:a1b2c3 03/03]",
        "Pulled from here",
        "",
        "",
    ];
    let blank = [""; 6];
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(&diff_frame(&blank, &before)));
    assert_eq!(p.strips["a1b2c3"][0].y, 1);
    let old = p.strips["a1b2c3"][0].images[0];
    p.set_now(Duration::from_millis(100));
    term.process(&p.feed(&diff_frame(&before, &after)));
    assert_eq!(p.strips["a1b2c3"][0].y, 0, "the card moved up a row");
    term.process(&p.tick(Duration::from_millis(200)));
    assert!(!p.doomed.iter().any(|d| d.image == old));
    assert_eq!(screen_rows(&term)[3].trim_end(), "Pulled from here");
    assert_eq!(tokens_shown(&term), [] as [usize; 0]);
}

#[test]
fn each_update_in_a_read_of_two_ends_painted() {
    // `OpenCode` under the wheel: two scroll steps reached the wrapper in
    // one read. Only the second update's end was painted, so the terminal
    // could show the first as the harness left it: the card's old last row
    // and old rows over the reply, and the moved rows as token text.
    let screens = [
        [
            "header",
            "",
            "[tile:a1b2c3 01/03] Signups dipped",
            "[tile:a1b2c3 02/03]",
            "[tile:a1b2c3 03/03]",
            "The reply goes on.",
            "",
        ],
        [
            "",
            "[tile:a1b2c3 01/03] Signups dipped",
            "[tile:a1b2c3 02/03]",
            "[tile:a1b2c3 03/03]",
            "The reply goes on.",
            "",
            "And on.",
        ],
        [
            "[tile:a1b2c3 01/03] Signups dipped",
            "[tile:a1b2c3 02/03]",
            "[tile:a1b2c3 03/03]",
            "The reply goes on.",
            "",
            "And on.",
            "",
        ],
    ];
    let blank = [""; 7];
    for route in [Route::KittyPlaceholders, Route::KittyPrecut] {
        let mut p = Painter::new(10, 40, route, Fake::default());
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(&diff_frame(&blank, &screens[0])));
        p.set_now(Duration::from_millis(100));
        let read = [
            diff_frame(&screens[0], &screens[1]),
            diff_frame(&screens[1], &screens[2]),
        ]
        .concat();
        let out = p.feed(&read);
        // The terminal shows each update as it ends.
        let mut frames = out.as_slice();
        for (n, card_top) in [(1, 1usize), (2, 0)] {
            let end = frames
                .windows(8)
                .position(|w| w == b"\x1b[?2026l")
                .map_or(frames.len(), |at| at + 8);
            term.process(&frames[..end]);
            frames = &frames[end..];
            let rows = screen_rows(&term);
            assert_eq!(
                tokens_shown(&term),
                [] as [usize; 0],
                "{route:?} update {n}"
            );
            assert_eq!(
                rows[card_top + 3].trim_end(),
                "The reply goes on.",
                "{route:?} update {n}: the row under the card is the reply's"
            );
            for (y, row) in rows.iter().enumerate() {
                let card = (card_top..card_top + 3).contains(&y);
                assert!(
                    card || !row.contains('\u{10EEEE}'),
                    "{route:?} update {n}: a card row left at screen row {y}: {row:?}"
                );
            }
        }
    }
}

#[test]
fn precut_a_card_scrolled_away_gives_its_rows_back() {
    let before = [
        "[tile:a1b2c3 01/03] Signups dipped",
        "[tile:a1b2c3 02/03]",
        "[tile:a1b2c3 03/03]",
    ];
    let after = ["Pulled from here", "Pulled again", "Pulled once more"];
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(&diff_frame(&["", "", ""], &before)));
    assert!(p.strips.contains_key("a1b2c3"));
    term.process(&p.feed(&diff_frame(&before, &after)));
    assert!(!p.strips.contains_key("a1b2c3"));
    assert_eq!(
        screen_rows(&term)[..3]
            .iter()
            .map(|r| r.trim_end())
            .collect::<Vec<_>>(),
        after
    );
}

#[test]
fn precut_a_replaced_picture_goes_at_the_first_paint_a_tick_on() {
    // A scroll places the card again at each step; each picture it
    // replaces went only at the next tick, up to two ticks on, so three
    // copies a scroll step apart showed at once.
    let mut p = in_cache(
        Painter::new(10, 40, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let _ = p.feed(&[b"\x1b[3;1H".as_slice(), BLOCK].concat());
    let first = p.strips["a1b2c3"][0].images[0];
    p.set_now(Duration::from_millis(20));
    let _ = p.feed(&[b"\x1b[H\x1b[2J\x1b[2;1H".as_slice(), BLOCK].concat());
    assert_ne!(p.strips["a1b2c3"][0].images[0], first);
    p.set_now(Duration::from_millis(60));
    let paint = p.feed(b"\x1b[8;1Hx");
    assert!(deleted(&paint).is_empty(), "not before a tick has passed");
    p.set_now(Duration::from_millis(75));
    let paint = p.feed(b"\x1b[8;1Hy");
    assert_eq!(deleted(&paint), [first], "the first paint after it");
}

/// A recorded log (`TILESLOG 1 text`): each harness write and resize with
/// its time in microseconds.
enum Logged {
    Out(Vec<u8>),
    Resize(u16, u16),
}

fn read_log(text: &str) -> Vec<(u64, Logged)> {
    let mut recs = Vec::new();
    for line in text.lines().skip(1) {
        let mut parts = line.splitn(3, ' ');
        let (Some(kind), Some(t)) = (parts.next(), parts.next()) else {
            continue;
        };
        let raw = parts.next().unwrap_or("").as_bytes();
        let mut bytes = Vec::new();
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'\\' && raw[i + 1] == b'\\' {
                bytes.push(b'\\');
                i += 2;
            } else if raw[i] == b'\\' {
                let hex = std::str::from_utf8(&raw[i + 1..i + 3]).unwrap();
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                i += 3;
            } else {
                bytes.push(raw[i]);
                i += 1;
            }
        }
        let t = t.parse().unwrap();
        match kind {
            "o" => recs.push((t, Logged::Out(bytes))),
            "r" => {
                let pair = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
                recs.push((t, Logged::Resize(pair(0), pair(2))));
            }
            _ => {}
        }
    }
    recs
}

/// A card of any id the log names.
struct Named(String, u16);

impl Pictures for Named {
    fn card(&mut self, id: &str) -> Option<CardInfo> {
        (id == self.0).then(|| CardInfo {
            cols: 60,
            rows: self.1,
            png: Arc::new(PNG.to_vec()),
            size_px: (540, u32::from(self.1) * 18),
            frames: 0,
            frame_ms: 50,
        })
    }
    fn band(&mut self, _: &str, _: u16, count: u16) -> Option<Rgba> {
        Rgba::new(2, u32::from(count) * 6, vec![255; usize::from(count) * 48])
    }
    fn band_png(&mut self, _: &str, first: u16, count: u16) -> Option<Vec<u8>> {
        Some(format!("band {first} {count}").into_bytes())
    }
    fn frames(&mut self, _: &str) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn frame_band_png(&mut self, _: &str, _: u16, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn flat_png(&mut self, _: u32, _: u32, _: (u8, u8, u8)) -> Option<Vec<u8>> {
        None
    }
    fn fresh(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn redrawn(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// What a terminal following `out` shows wrong, when it shows a frame:
/// rows with a token's text, and cells off the card that differ from what
/// the harness wrote. `held` follows the paint's and the harness's
/// synchronized updates, inside which the terminal shows nothing.
fn shown_wrong(
    p: &Painter<Named>,
    term: &mut vt100::Parser,
    held: &mut bool,
    out: &[u8],
) -> Option<(Vec<usize>, usize)> {
    term.process(out);
    for w in out.windows(SYNC_ON.len()) {
        if w == SYNC_ON {
            *held = true;
        } else if w == b"\x1b[?2026l" {
            *held = false;
        }
    }
    if *held {
        return None;
    }
    let shown = screen_rows(term);
    let model = screen_rows(&p.parser);
    let strips: Vec<_> = p.strips.values().flatten().cloned().collect();
    let mut lost = 0;
    for (y, (a, b)) in shown.iter().zip(&model).enumerate() {
        if b.contains("[tile:") {
            continue;
        }
        let y = u16::try_from(y).unwrap();
        for (x, (ca, cb)) in a.chars().zip(b.chars()).enumerate() {
            let x = u16::try_from(x).unwrap();
            let under = strips.iter().any(|s| {
                (s.y..=s.y + (s.hi - s.lo)).contains(&y) && (s.col..s.col + s.width).contains(&x)
            });
            if ca != cb && !under {
                lost += 1;
            }
        }
    }
    let tokens = tokens_shown(term);
    (!tokens.is_empty() || lost > 0).then_some((tokens, lost))
}

#[test]
fn recorded_opencode_sessions_never_show_a_token_or_lose_a_letter() {
    // Each log through the pre-cut painter on its own clock, ticks between,
    // then what closing Rex's side panel did: the terminal widens, `OpenCode`
    // asks its size and draws the same screen again.
    for log in [
        "konsole/opencode.txt",
        "foot/opencode.txt",
        "foot/opencode-live.txt",
        "kitty/opencode-resize-in-update.txt",
        "kitty/opencode-resize-ahead-a.txt",
        "opencode.txt",
    ] {
        let path = format!(
            "{}/../../fixtures/compose/{log}",
            env!("CARGO_MANIFEST_DIR")
        );
        let recs = read_log(&std::fs::read_to_string(path).unwrap());
        let all: Vec<u8> = recs
            .iter()
            .filter_map(|(_, r)| match r {
                Logged::Out(b) => Some(b.as_slice()),
                Logged::Resize(..) => None,
            })
            .flatten()
            .copied()
            .collect();
        let text = String::from_utf8_lossy(&all);
        let at = text.find("[tile:").unwrap();
        let id = text[at + 6..at + 12].to_string();
        let total: u16 = text[at + 16..at + 18].parse().unwrap();
        let Some((rows, cols)) = recs.iter().find_map(|(_, r)| match r {
            Logged::Resize(rows, cols) => Some((*rows, *cols)),
            Logged::Out(_) => None,
        }) else {
            panic!("{log}: no size")
        };
        let mut p = Painter::new(rows, cols, Route::KittyPrecut, Named(id.clone(), total))
            .with_panel(Some((120, 42)));
        let mut term = vt100::Parser::new(rows, cols, 0);
        let mut held = false;
        let mut tick = 50_000;
        let mut first = true;
        let mut last = 0;
        // A card's rows stand blank while its part is cut, until the paint
        // once it is made: what shows wrong then is right once the cutter
        // has made it, at the next tick.
        let made =
            |p: &mut Painter<Named>, term: &mut vt100::Parser, held: &mut bool, out: &[u8]| {
                let wrong = shown_wrong(p, term, held, out);
                if wrong.is_none() || p.asked.is_empty() {
                    return wrong;
                }
                p.settle_cuts();
                let out = p.tick(p.now);
                shown_wrong(p, term, held, &out)
            };
        for (t, rec) in &recs {
            while tick <= *t {
                let out = p.tick(Duration::from_micros(tick));
                let wrong = made(&mut p, &mut term, &mut held, &out);
                assert_eq!(wrong, None, "{log}: at a tick at {tick} us");
                tick += 50_000;
            }
            p.set_now(Duration::from_micros(*t));
            let out = match rec {
                Logged::Out(bytes) => p.feed(bytes),
                Logged::Resize(..) if first => {
                    first = false;
                    continue;
                }
                Logged::Resize(rows, cols) => {
                    term.screen_mut().set_size(*rows, *cols);
                    p.resize(*rows, *cols)
                }
            };
            let wrong = made(&mut p, &mut term, &mut held, &out);
            assert_eq!(wrong, None, "{log}: at {t} us");
            last = *t;
        }
        let (rows, cols) = p.parser.screen().size();
        let mut again = SYNC_ON.to_vec();
        for (y, row) in p.parser.screen().rows_formatted(0, cols).enumerate() {
            again.extend(format!("\x1b[{};1H", y + 1).into_bytes());
            again.extend(row);
        }
        again.extend_from_slice(b"\x1b[?2026l");
        let steps: [(u64, Option<&[u8]>); 3] = [
            (last + 100_000, None),
            (last + 110_000, Some(b"\x1b[14t")),
            (last + 210_000, Some(&again)),
        ];
        for (t, bytes) in steps {
            p.set_now(Duration::from_micros(t));
            let out = if let Some(bytes) = bytes {
                p.feed(bytes)
            } else {
                term.screen_mut().set_size(rows, cols + 10);
                p.resize(rows, cols + 10)
            };
            let wrong = made(&mut p, &mut term, &mut held, &out);
            assert_eq!(wrong, None, "{log}: {t} us, after the panel closed");
        }
    }
}

/// Takes `term` to `rows` by `cols` as Ghostty does ([`resize_as`]): a
/// grow with the cursor on the last row pulls rows back from the
/// scrollback.
fn resize_as_ghostty(term: &mut vt100::Parser, rows: u16, cols: u16) {
    resize_as(term, rows, cols, true);
}

/// Takes `term` to `rows` by `cols` as kitty 0.32.2 does ([`resize_as`]):
/// a screen that loses rows as in Ghostty, and one that grows takes blank
/// rows at its foot, never rows from the scrollback
/// (`scrollback_fill_enlarged_window` is off by default; measured live with
/// 30 lines on 20 rows, shrunk to 14 and grown back).
fn resize_as_kitty(term: &mut vt100::Parser, rows: u16, cols: u16) {
    resize_as(term, rows, cols, false);
}

/// Takes `term` to `rows` by `cols` as a terminal with placeholders does.
/// A screen that loses rows drops its blank rows at the foot under the
/// cursor's row first (the cursor's row stays even when blank: Ghostty's
/// trim of blank rows stops at the cursor's tracked pin, and kitty keeps a
/// blank cursor row at column 0 as content), then the rows at the top, as
/// many as it still loses, past the cursor's row too: the screen keeps its
/// last rows, and a cursor above them goes to the top row (Ghostty's
/// `resizeWithoutReflow` and `cursorReload`; kitty 0.32.2, measured live,
/// keeps the same rows). A placeholder cell is text, so a card moves up
/// with the rows around it.
///
/// A screen that grows with its cursor on its last row pulls rows back
/// from its scrollback, as many as it holds up to the rows grown, when
/// `pull` (Ghostty's `resizeWithoutReflow`), the text and cursor moving
/// down with them; otherwise it takes blank rows at its foot. A pulled row
/// also stays in `term`'s scrollback, so each test pulls once.
///
/// The terminal's resize does not go through its parser, so the rig's own
/// writes go to `term`'s screen through a parser of their own, and a
/// sequence `term` holds open ends on the screen they made.
fn resize_as(term: &mut vt100::Parser, rows: u16, cols: u16, pull: bool) {
    let mut beside = vt100::Parser::new(1, 1, 0);
    std::mem::swap(term.screen_mut(), beside.screen_mut());
    let (old, old_cols) = beside.screen().size();
    let (y, x) = beside.screen().cursor_position();
    let blank = (y + 1..old)
        .rev()
        .take_while(|&r| {
            (0..old_cols).all(|c| beside.screen().cell(r, c).is_none_or(|c| !c.has_contents()))
        })
        .count();
    let off = old
        .saturating_sub(rows)
        .saturating_sub(u16::try_from(blank).unwrap());
    if off > 0 {
        beside.process(format!("\x1b[{old};1H").as_bytes());
        beside.process(&b"\n".repeat(usize::from(off)));
        beside.process(format!("\x1b[{};{}H", y.saturating_sub(off) + 1, x + 1).as_bytes());
    }
    let screen = beside.screen_mut();
    screen.set_scrollback(usize::MAX);
    let kept = u16::try_from(screen.scrollback()).unwrap_or(u16::MAX);
    let n = if pull && y + 1 >= old {
        rows.saturating_sub(old).min(kept)
    } else {
        0
    };
    screen.set_scrollback(usize::from(n));
    let back: Vec<Vec<u8>> = screen
        .rows_formatted(0, u16::MAX)
        .take(usize::from(n))
        .collect();
    screen.set_scrollback(0);
    let pen = screen.attributes_formatted();
    screen.set_size(rows, cols);
    if n > 0 {
        beside.process(format!("\x1b[{n}T").as_bytes());
        for (r, row) in (1..).zip(&back) {
            beside.process(format!("\x1b[m\x1b[{r};1H").as_bytes());
            beside.process(row);
        }
        beside.process(format!("\x1b[{};{}H", y + n + 1, x + 1).as_bytes());
        beside.process(&pen);
    }
    std::mem::swap(term.screen_mut(), beside.screen_mut());
}

/// Each card row the screen shows by `image`'s placeholder cells, with the
/// screen rows it shows on: a card row on two screen rows is two cards.
fn card_rows_shown(term: &vt100::Parser, image: u32) -> HashMap<usize, Vec<u16>> {
    let marks: HashMap<char, usize> = kitty::placeholder_rows(image, 1, 200)
        .iter()
        .enumerate()
        .map(|(n, row)| {
            let mark = row.chars().skip_while(|&c| c != '\u{10EEEE}').nth(1);
            (mark.unwrap(), n)
        })
        .collect();
    let colour = vt100::Color::Rgb(
        u8::try_from((image >> 16) & 0xff).unwrap(),
        u8::try_from((image >> 8) & 0xff).unwrap(),
        u8::try_from(image & 0xff).unwrap(),
    );
    let (rows, cols) = term.screen().size();
    let mut shown: HashMap<usize, Vec<u16>> = HashMap::new();
    for y in 0..rows {
        let row = (0..cols).find_map(|x| {
            let cell = term.screen().cell(y, x)?;
            let mut chars = cell.contents().chars();
            (chars.next() == Some('\u{10EEEE}') && cell.fgcolor() == colour)
                .then(|| marks.get(&chars.next()?).copied())
                .flatten()
        });
        if let Some(n) = row {
            shown.entry(n).or_default().push(y);
        }
    }
    shown
}

/// A recorded log's records, the id and rows of the first card it types,
/// and the size it starts at.
type LoggedCard = (Vec<(u64, Logged)>, String, u16, (u16, u16));

/// The recorded log `log` in `fixtures/compose` ([`LoggedCard`]).
fn logged_card(log: &str) -> LoggedCard {
    let path = format!(
        "{}/../../fixtures/compose/{log}",
        env!("CARGO_MANIFEST_DIR")
    );
    let recs = read_log(&std::fs::read_to_string(path).unwrap());
    let all: Vec<u8> = recs
        .iter()
        .filter_map(|(_, r)| match r {
            Logged::Out(b) => Some(b.as_slice()),
            Logged::Resize(..) => None,
        })
        .flatten()
        .copied()
        .collect();
    let text = String::from_utf8_lossy(&all);
    let at = text.find("[tile:").unwrap();
    let id = text[at + 6..at + 12].to_string();
    let total: u16 = text[at + 16..at + 18].parse().unwrap();
    let size = recs.iter().find_map(|(_, r)| match r {
        Logged::Resize(rows, cols) => Some((*rows, *cols)),
        Logged::Out(_) => None,
    });
    (
        recs,
        id,
        total,
        size.unwrap_or_else(|| panic!("{log}: no size")),
    )
}

/// Each card row of `id`'s block on the model's screen, with its screen row.
fn block_rows<P: Pictures>(p: &Painter<P>, id: &str) -> HashMap<usize, Vec<u16>> {
    screen_rows(&p.parser)
        .iter()
        .zip(0..)
        .filter_map(|(row, y)| {
            let at = row.find(&format!("[tile:{id} "))? + 13;
            Some((row[at..at + 2].parse::<usize>().ok()? - 1, vec![y]))
        })
        .collect()
}

/// The offsets, screen row less card row, of the card rows on the screen,
/// each once and in order: a card drawn whole has one.
fn card_offsets(shown: &HashMap<usize, Vec<u16>>) -> Vec<i64> {
    let mut at: Vec<i64> = shown
        .iter()
        .flat_map(|(n, ys)| {
            ys.iter()
                .map(move |y| i64::from(*y) - i64::try_from(*n).unwrap())
        })
        .collect();
    at.sort_unstable();
    at.dedup();
    at
}

#[test]
fn placeholders_after_a_resize_never_show_a_second_card() {
    // Real `OpenCode` sessions that lose rows, as when a split opens
    // below, in a terminal that keeps the rows at the foot (Ghostty):
    // `OpenCode` asks its size (`CSI 14 t`) alone, then draws its screen
    // again. The screen model keeps the rows at the top, so a paint before
    // `OpenCode` draws again put a second card where the first used to be
    // (the Mac pass of 30 Nov: one frame, rows 10 to 21 of 22, under the
    // first card moved up 23 rows).
    //
    // Known and bounded: when the split opens while `OpenCode` still writes
    // the card, its frames laid out for the old size write the next rows of
    // the block where the old size had them, one more each frame, and those
    // card rows (up to five) show apart from the rest, which the terminal
    // moved up, until `OpenCode` draws again: eight frames (two of them
    // ticks) within 0.1 s in each resize-ahead log.
    let mut faults = Vec::new();
    for (log, known) in [
        ("konsole/opencode.txt", 0),
        ("foot/opencode.txt", 0),
        ("kitty/opencode-resize-ahead-a.txt", 8),
        ("kitty/opencode-resize-ahead-b.txt", 8),
    ] {
        let (recs, id, total, (rows, cols)) = logged_card(log);
        let mut p = Painter::new(
            rows,
            cols,
            Route::KittyPlaceholders,
            Named(id.clone(), total),
        );
        let image = p.cards.id(&id);
        let mut term = vt100::Parser::new(rows, cols, 0);
        let mut held = false;
        let mut tick = 50_000;
        let mut first = true;
        let mut drawn = false;
        let mut lost = 0;
        let mut split = Vec::new();
        for (t, rec) in &recs {
            let mut outs = Vec::new();
            while tick <= *t {
                outs.push((tick, p.tick(Duration::from_micros(tick))));
                tick += 50_000;
            }
            p.set_now(Duration::from_micros(*t));
            match rec {
                Logged::Out(bytes) => outs.push((*t, p.feed(bytes))),
                Logged::Resize(..) if first => first = false,
                Logged::Resize(rows, cols) => {
                    if *rows < term.screen().size().0 && drawn {
                        lost += 1;
                    }
                    resize_as_ghostty(&mut term, *rows, *cols);
                    outs.push((*t, p.resize(*rows, *cols)));
                }
            }
            for (at, out) in outs {
                term.process(&out);
                for w in out.windows(SYNC_ON.len()) {
                    if w == SYNC_ON {
                        held = true;
                    } else if w == b"\x1b[?2026l" {
                        held = false;
                    }
                }
                if held {
                    continue;
                }
                let tokens = tokens_shown(&term);
                assert!(
                    tokens.is_empty(),
                    "{log}: at {at} us a token shows on {tokens:?}"
                );
                let shown = card_rows_shown(&term, image);
                drawn |= !shown.is_empty();
                let mut twice: Vec<_> = shown.iter().filter(|(_, ys)| ys.len() > 1).collect();
                twice.sort_unstable();
                if !twice.is_empty() {
                    faults.push(format!(
                        "{log} at {at} us, card row on screen rows: {twice:?}"
                    ));
                } else if card_offsets(&shown).len() > 1 {
                    split.push(at);
                }
            }
        }
        assert!(lost > 0, "{log}: the screen never lost rows under the card");
        let span = split.last().zip(split.first()).map_or(0, |(l, f)| l - f);
        if split.len() > known || span > 100_000 {
            faults.push(format!(
                "{log}: one card at two offsets in {} frames over {span} us \
                 (known: {known} within 0.1 s): {split:?}",
                split.len()
            ));
        }
        // Once `OpenCode` has drawn again, the card stands on its block.
        let block = block_rows(&p, &id);
        assert!(
            !block.is_empty(),
            "{log}: the block is off the screen at the end"
        );
        assert_eq!(card_rows_shown(&term, image), block, "{log}: at the end");
    }
    assert!(
        faults.is_empty(),
        "the card shows twice:\n{}",
        faults.join("\n")
    );
}

#[test]
fn a_screen_that_lost_rows_inside_a_sequence_forgets_only_at_ground() {
    // The resize comes between two reads of one colour: the model ends
    // the colour first, so its rest is no text, and forgets the screen
    // before the next text, also when the read ends the harness's update
    // and reaches the model in one piece.
    for end in [&b""[..], b"\x1b[?2026l"] {
        let mut p = on_alternate(Route::KittyPlaceholders);
        let _ = p.feed(BLOCK);
        let _ = p.feed(b"\x1b[8;1Hold");
        let _ = p.feed(b"\x1b[8;1H\x1b[38;2;1");
        let _ = p.resize(8, 40);
        let _ = p.feed(&[b"0;20;30mX", end].concat());
        let rows = screen_rows(&p.parser);
        assert!(
            rows.iter()
                .all(|r| !r.contains("old") && !r.contains("[tile:")),
            "{end:?}: {rows:?}"
        );
        assert_eq!(rows[7].trim(), "X", "{end:?}: the colour is no text");
        let x = p.parser.screen().cell(7, 0).unwrap();
        assert_eq!(x.fgcolor(), vt100::Color::Rgb(10, 20, 30));
    }
}

#[test]
fn a_screen_that_lost_rows_inside_a_held_sequence_forgets_before_the_update_ends() {
    // The harness holds its update and its read ends inside a colour when
    // the screen loses rows; the next read ends the colour and the update
    // with no text between. The paint at the update's end reads the model
    // only after it forgot the block's old rows, so it draws no card there.
    // The Unicode placeholder of the kitty graphics protocol is U+10EEEE.
    let placeholder = "\u{10EEEE}".as_bytes();
    let mut p = on_alternate(Route::KittyPlaceholders);
    assert!(contains(&p.feed(BLOCK), placeholder), "the card is drawn");
    let _ = p.feed(b"\x1b[?2026h\x1b[8;1H\x1b[38;2;1");
    let _ = p.resize(8, 40);
    let out = p.feed(b"0;20;30m\x1b[?2026l");
    assert!(
        !contains(&out, placeholder),
        "a card is drawn on the block's old rows: {:?}",
        String::from_utf8_lossy(&out)
    );
    let _ = p.feed(b"X");
    let x = p.parser.screen().cell(7, 0).unwrap();
    assert_eq!(x.contents(), "X", "the colour is no text");
    assert_eq!(x.fgcolor(), vt100::Color::Rgb(10, 20, 30));
}

#[test]
fn a_forget_owed_inside_a_sequence_survives_a_second_resize() {
    // The screen loses rows while the harness's read ends inside a colour,
    // then changes only its width, as a drag does, before the colour ends:
    // the forget owed by the first resize still comes at ground.
    let mut p = on_alternate(Route::KittyPlaceholders);
    let _ = p.feed(BLOCK);
    let _ = p.feed(b"\x1b[8;1H\x1b[38;2;1");
    let _ = p.resize(8, 40);
    let _ = p.resize(8, 30);
    let _ = p.feed(b"0;20;30mX");
    let rows = screen_rows(&p.parser);
    assert!(rows.iter().all(|r| !r.contains("[tile:")), "{rows:?}");
}

#[test]
fn a_token_not_painted_yet_when_the_screen_lost_rows_is_still_blanked() {
    // The harness's update holds a typed row when the screen loses rows:
    // the row stays in the model, so the paint at the update's end covers
    // its token.
    let mut p = on_alternate(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(ALTERNATE);
    term.process(&p.feed(b"\x1b[?2026h\x1b[6;1H[tile:a1b2c3 01/03] Signups"));
    term.process(&p.resize(8, 40));
    term.screen_mut().set_size(8, 40);
    term.process(&p.feed(b"\x1b[?2026l"));
    assert_eq!(tokens_shown(&term), Vec::<usize>::new());
}

#[test]
fn the_cursor_and_colours_stay_when_the_screen_lost_rows() {
    let mut p = on_alternate(Route::KittyPlaceholders);
    let _ = p.feed(BLOCK);
    let _ = p.feed(b"\x1b[5;7H\x1b[1;38;2;9;8;7;48;2;1;2;3m");
    let _ = p.resize(8, 40);
    for (y, x) in [(0, 0), (4, 0), (7, 39)] {
        let forgotten = p.parser.screen().cell(y, x).unwrap();
        assert_eq!(
            forgotten.bgcolor(),
            vt100::Color::Default,
            "a forgotten cell at {y},{x} keeps the harness's background"
        );
    }
    let _ = p.feed(b"Q");
    let q = p.parser.screen().cell(4, 6).unwrap();
    assert_eq!(q.contents(), "Q");
    assert!(q.bold());
    assert_eq!(q.fgcolor(), vt100::Color::Rgb(9, 8, 7));
    assert_eq!(q.bgcolor(), vt100::Color::Rgb(1, 2, 3));
}

#[test]
fn placeholders_draw_the_card_again_after_a_resize_that_keeps_every_row() {
    // Taller on either screen, and wider on the alternate one, which has
    // no wrapped rows to put back together: the terminal and the model keep
    // every row where it was, so the paint at the harness's next write
    // draws the card on its block, its rows not written again. (A change of
    // width on the main screen rewraps it: `reflow`.)
    for (screen, start, sizes) in [
        (
            "main",
            painter as fn(Route) -> Painter<Fake>,
            &[(12, 40)][..],
        ),
        ("alternate", on_alternate, &[(10, 50), (12, 50)][..]),
    ] {
        for &(rows, cols) in sizes {
            let mut p = start(Route::KittyPlaceholders);
            let _ = p.feed(BLOCK);
            let _ = p.resize(rows, cols);
            let paint = added(b"\x1b[14t", &p.feed(b"\x1b[14t"));
            assert_card_rows_drawn(&paint, &format!("{screen} {rows} by {cols}"));
        }
    }
}

/// `paint` draws each of the first card's three rows on rows 1 to 3.
fn assert_card_rows_drawn(paint: &[u8], case: &str) {
    for (y, row) in kitty::placeholder_rows(FIRST_CARD, 20, 3)
        .iter()
        .enumerate()
    {
        let at = [
            format!("\x1b[{};1H\x1b[0m", y + 1).as_bytes(),
            row.as_bytes(),
        ]
        .concat();
        assert!(contains(paint, &at), "{case}: card row {y}");
    }
}

#[test]
fn leaving_the_alternate_screen_before_ground_keeps_the_main_screen() {
    // A child on the alternate screen (an editor an inline harness opened)
    // holds its update and ends a read inside a colour when a split opens
    // below; the next read ends the colour, leaves the alternate screen and
    // ends the update, so the model reaches ground only back on the main
    // screen. The forget owed to the alternate screen comes there, and the
    // main screen keeps its rows: the card's block stays in the model and
    // its card is drawn again.
    let mut p = painter(Route::KittyPlaceholders);
    let _ = p.feed(BLOCK);
    let _ = p.feed(b"\x1b[?1049h\x1b[?2026h\x1b[Hchild\x1b[38;2;1");
    let _ = p.resize(8, 40);
    let back = p.feed(b"0;20;30m\x1b[?1049l\x1b[?2026l");
    let rows = screen_rows(&p.parser);
    for (y, n) in [(0, 1), (1, 2), (2, 3)] {
        assert!(
            rows[y].starts_with(&format!("[tile:a1b2c3 0{n}/03]")),
            "row {y}: {rows:?}"
        );
    }
    let paint = [back, p.feed(b"\x1b[14t")].concat();
    assert_card_rows_drawn(&paint, "back on the main screen");
}

#[test]
fn a_card_whose_picture_comes_after_a_split_below_is_drawn_once_and_whole() {
    // An inline harness on the main screen types a block while its card's
    // picture is still being made, so no card is drawn yet; then a split
    // opens below and the terminal drops rows as Ghostty does, blank rows
    // at the foot first, then rows off its top. The main screen keeps its
    // rows in the model, so once the picture comes the harness's next
    // write draws the card once and whole, never a blank hole. Over enough
    // blank foot rows the terminal moves nothing, so the card stands on its
    // block, also when the harness then redraws its prompt with its cursor
    // placed by number, as Codex does.
    let at_top = [b"\x1b[1;1H".as_slice(), BLOCK, b"> "].concat();
    let cases: [(Vec<u8>, &[u8], Option<u16>); 4] = [
        (
            [b"\x1b[6;1H".as_slice(), BLOCK, b"> "].concat(),
            b"\x1b[?25h",
            None,
        ),
        (
            [b"\x1b[6;1H".as_slice(), BLOCK, b"\r\n> "].concat(),
            b"\x1b[?25h",
            None,
        ),
        (at_top.clone(), b"\x1b[?25h", Some(0)),
        (at_top, b"\x1b[4;1H\x1b[2K> ", Some(0)),
    ];
    for (n, (screen, next, on)) in cases.into_iter().enumerate() {
        let fake = Fake {
            pending: true,
            ..Fake::default()
        };
        let mut p = Painter::new(10, 40, Route::KittyPlaceholders, fake);
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(&screen));
        assert!(
            card_rows_shown(&term, FIRST_CARD).is_empty(),
            "{n}: no picture yet"
        );
        resize_as_ghostty(&mut term, 8, 40);
        term.process(&p.resize(8, 40));
        p.pictures.pending = false;
        p.pictures.fresh = vec!["a1b2c3".into()];
        term.process(&p.tick(Duration::from_millis(50)));
        term.process(&p.feed(next));
        let rows = screen_rows(&term);
        let shown = card_rows_shown(&term, FIRST_CARD);
        assert!(
            (0..3).all(|r| shown.get(&r).is_some_and(|ys| ys.len() == 1)),
            "{n}: every card row once: {shown:?} {rows:?}"
        );
        assert_eq!(card_offsets(&shown).len(), 1, "{n}: one card: {rows:?}");
        if let Some(block) = on {
            assert!(
                rows[usize::from(block)]
                    .trim_end()
                    .ends_with("Signups dipped"),
                "{n}: the terminal keeps the block there: {rows:?}"
            );
            let card: HashMap<usize, Vec<u16>> = (0..3u16)
                .map(|r| (usize::from(r), vec![block + r]))
                .collect();
            assert_eq!(shown, card, "{n}: on its block: {rows:?}");
            assert_eq!(tokens_shown(&term), Vec::<usize>::new(), "{n}");
        }
    }
}

#[test]
fn a_split_below_an_inline_harness_keeps_one_card_on_its_block() {
    // An inline harness on the main screen, started below a shell's lines
    // (in the middle of the screen, or on its last row), types a reply, a
    // block and some lines under it; then a split opens below and the
    // terminal drops rows as Ghostty does, blank rows at the foot first,
    // then rows off its top, moving the block and its placeholder cells up.
    // The model pushes the same rows off its top, so the paint the resize
    // owes draws the card again where the terminal moved it, never a second
    // copy on the block's old rows, and a picture that comes after the
    // split is drawn on the block instead of leaving its tokens as text.
    // Checked after the resize, after the tick that takes in a late
    // picture, and after the owed paint at the harness's next write.
    let (rows, cols, split) = (20u16, 40u16, 14u16);
    let mut faults = Vec::new();
    // The last two end on a line of their own, the cursor on a blank row:
    // the terminal keeps that row, so it is not one of the blank rows lost.
    for (pos, shell_lines, after_lines, tail) in [
        ("mid", 6, 6, "> "),
        ("last", 30, 3, "> "),
        ("last", 30, 6, "> "),
        ("mid", 6, 6, ""),
        ("last", 30, 6, ""),
    ] {
        let shell = (1..=shell_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "{n}\r\n");
            s
        });
        let after = (0..after_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "after {n}\r\n");
            s
        });
        let harness = [
            b"reply\r\n".as_slice(),
            BLOCK,
            after.as_bytes(),
            tail.as_bytes(),
        ]
        .concat();
        for late in [false, true] {
            let case = format!(
                "{pos}, {after_lines} lines after, tail {tail:?}, picture {}",
                if late { "after the split" } else { "ready" }
            );
            let mut term = vt100::Parser::new(rows, cols, 0);
            term.process(format!("{shell}$ ").as_bytes());
            let (y, x) = term.screen().cursor_position();
            let fake = Fake {
                pending: late,
                ..Fake::default()
            };
            let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, fake).with_cursor(y, x);
            term.process(&p.feed(&harness));
            resize_as_ghostty(&mut term, split, cols);
            for stage in ["after the resize", "after the tick", "after the owed paint"] {
                let out = match stage {
                    "after the resize" => p.resize(split, cols),
                    "after the tick" => {
                        if late {
                            p.pictures.pending = false;
                            p.pictures.fresh = vec!["a1b2c3".into()];
                        }
                        p.tick(Duration::from_millis(50))
                    }
                    _ => p.feed(b"\x1b[?25h"),
                };
                term.process(&out);
                let screen = screen_rows(&term);
                let block = screen
                    .iter()
                    .position(|r| r.contains("reply"))
                    .map(|y| y + 1);
                let Some(block) = block.and_then(|y| u16::try_from(y).ok()) else {
                    faults.push(format!("{case}, {stage}: the reply is off the screen"));
                    continue;
                };
                let shown = card_rows_shown(&term, FIRST_CARD);
                let tokens = tokens_shown(&term);
                let on_block: HashMap<usize, Vec<u16>> = (0..3u16)
                    .map(|r| (usize::from(r), vec![block + r]))
                    .collect();
                let mut wrong = Vec::new();
                if shown.values().any(|ys| ys.len() > 1) {
                    wrong.push("a card row on two screen rows");
                }
                if card_offsets(&shown).len() > 1 {
                    wrong.push("two copies of the card");
                }
                if !shown.is_empty() && card_offsets(&shown) != [i64::from(block)] {
                    wrong.push("a card off its block");
                }
                if !shown.is_empty() && !tokens.is_empty() {
                    wrong.push("token text beside a card");
                }
                if stage == "after the owed paint" && (shown != on_block || !tokens.is_empty()) {
                    wrong.push("not one whole card on its block");
                }
                if !wrong.is_empty() {
                    faults.push(format!(
                        "{case}, {stage}: {}; block at {block}, card {shown:?}, \
                         tokens on {tokens:?}",
                        wrong.join(", ")
                    ));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_split_below_an_inline_harness_inside_a_sequence_keeps_one_card_on_its_block() {
    // The split opens below an inline harness while its read ends inside a
    // sequence: a colour the next read ends and writes a letter in, or an
    // erase below the cursor (`CSI J`, ECMA-48 ED 0) the harness sends
    // after moving up. The terminal's resize does not go through its
    // parser: it pushes rows off its top, and the sequence then ends on the
    // rows as they stand. The model pushes as many beside its parser, so
    // the sequence acts as the harness sent it, never as text, and the card
    // is drawn once, on its block where the terminal moved it (on main the
    // model pushed nothing there and the terminal showed a second copy).
    let (rows, cols, split) = (20u16, 40u16, 14u16);
    let mut faults = Vec::new();
    for (shell_lines, after_lines) in [(6, 6), (30, 3), (30, 6)] {
        let shell = (1..=shell_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "{n}\r\n");
            s
        });
        let after = (0..after_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "after {n}\r\n");
            s
        });
        let harness = [b"reply\r\n".as_slice(), BLOCK, after.as_bytes(), b"> "].concat();
        for (open, rest) in [
            (b"\x1b[38;2;1".as_slice(), b"0;20;30mX".as_slice()),
            (b"\x1b[11;1H\x1b[".as_slice(), b"J".as_slice()),
        ] {
            let case = format!(
                "{shell_lines} shell lines, {after_lines} lines after, then {:?}",
                String::from_utf8_lossy(rest)
            );
            let mut term = vt100::Parser::new(rows, cols, 0);
            term.process(format!("{shell}$ ").as_bytes());
            let (y, x) = term.screen().cursor_position();
            let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, Fake::default())
                .with_cursor(y, x)
                .with_trace();
            term.process(&p.feed(&harness));
            term.process(&p.feed(open));
            let before = screen_rows(&p.parser);
            let by = p.parser.screen().cursor_position().0;
            let blank = before[usize::from(by) + 1..]
                .iter()
                .rev()
                .take_while(|r| r.trim().is_empty())
                .count();
            let pushed = usize::from(rows - split) - blank;
            let _ = p.take_trace();
            resize_as_ghostty(&mut term, split, cols);
            term.process(&p.resize(split, cols));
            let (cy, cx) = p.parser.screen().cursor_position();
            term.process(&p.feed(rest));
            let trace = p.take_trace();
            let line = format!("{pushed} rows pushed off the top before the resize");
            assert!(trace.iter().any(|l| l.contains(&line)), "{case}: {trace:?}");
            let model = screen_rows(&p.parser);
            assert_eq!(model.len(), usize::from(split), "{case}");
            assert_eq!(usize::from(cy), usize::from(by) - pushed, "{case}");
            assert_eq!(
                model[..usize::from(cy)],
                before[pushed..usize::from(by)],
                "{case}: the rows above the cursor moved up as the terminal's"
            );
            for (screen, name) in [(&model, "model"), (&screen_rows(&term), "terminal")] {
                assert!(
                    screen
                        .iter()
                        .all(|r| !r.contains("0;20;30m") && !r.contains('J')),
                    "{case}: the sequence is text on the {name}: {screen:?}"
                );
            }
            if rest == b"J" {
                assert!(
                    model[usize::from(cy)..].iter().all(|r| r.trim().is_empty()),
                    "{case}: the erase clears from the cursor down: {model:?}"
                );
            } else {
                let letter = p.parser.screen().cell(cy, cx).unwrap();
                assert_eq!(letter.contents(), "X", "{case}: {model:?}");
                assert_eq!(letter.fgcolor(), vt100::Color::Rgb(10, 20, 30), "{case}");
            }
            term.process(&p.tick(Duration::from_millis(50)));
            term.process(&p.feed(b"\x1b[?25h"));
            if block_rows(&p, "a1b2c3").len() == 3 {
                if let Some(wrong) = card_faults(&term, true) {
                    faults.push(format!("{case}: {wrong}"));
                }
            } else if !card_rows_shown(&term, FIRST_CARD).is_empty()
                || !tokens_shown(&term).is_empty()
            {
                // The erase cleared the block, in the terminal too.
                faults.push(format!(
                    "{case}: a card or tokens where the erase cleared the block"
                ));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// What is wrong with the card `term` shows for the block under the line
/// that says `reply`, if anything: a card row on two screen rows, two
/// copies, a card off its block, token text beside a card, and, when
/// `whole`, anything but one whole card on its block without token text.
fn card_faults(term: &vt100::Parser, whole: bool) -> Option<String> {
    let screen = screen_rows(term);
    let Some(block) = screen
        .iter()
        .position(|r| r.contains("reply"))
        .and_then(|y| u16::try_from(y + 1).ok())
    else {
        return Some("the reply is off the screen".to_string());
    };
    let shown = card_rows_shown(term, FIRST_CARD);
    let tokens = tokens_shown(term);
    let on_block: HashMap<usize, Vec<u16>> = (0..3u16)
        .map(|r| (usize::from(r), vec![block + r]))
        .collect();
    let mut wrong = Vec::new();
    if shown.values().any(|ys| ys.len() > 1) {
        wrong.push("a card row on two screen rows");
    }
    if card_offsets(&shown).len() > 1 {
        wrong.push("two copies of the card");
    }
    if !shown.is_empty() && card_offsets(&shown) != [i64::from(block)] {
        wrong.push("a card off its block");
    }
    if !shown.is_empty() && !tokens.is_empty() {
        wrong.push("token text beside a card");
    }
    if whole && (shown != on_block || !tokens.is_empty()) {
        wrong.push("not one whole card on its block");
    }
    (!wrong.is_empty()).then(|| {
        format!(
            "{}; block at {block}, card {shown:?}, tokens on {tokens:?}",
            wrong.join(", ")
        )
    })
}

#[test]
fn a_split_closed_below_an_inline_harness_keeps_one_card_on_its_block() {
    // A split opens below an inline harness and closes again: the screen
    // loses rows, then gets them back. With its cursor on its last row,
    // Ghostty pulls rows back from its scrollback as the screen grows, the
    // newest first: those the harness scrolled up while the split was
    // open, then those the shrink pushed, so the block and its card move
    // down; the model pulls back the rows that went off its top, so the
    // card is drawn there, not again rows above. kitty takes blank rows at
    // its foot instead, and so does the model of a painter not told the
    // terminal pulls rows back. With the cursor above the last row (the
    // shrink dropped only blank rows) both terminals take blank rows at the
    // foot. So does Ghostty when the harness writes a footer under its
    // prompt and puts its cursor back up a row, as a composer above a
    // status line does: the shrink pushed rows, but the cursor no longer
    // stands on the last row, and Ghostty pulls only from there
    // (`PageList.resizeWithoutReflow`). Checked after the grow, after the
    // next tick, and after the owed paint at the harness's next write.
    let (rows, cols, split) = (20u16, 40u16, 14u16);
    let mut faults = Vec::new();
    for (pos, shell_lines, after_lines, tail, between) in [
        ("mid", 6, 6, "> ", ""),
        ("mid", 6, 6, "", ""),
        ("mid", 6, 6, "> ", "\r\nmore\r\n> "),
        ("mid", 6, 0, "> ", ""),
        ("last", 30, 3, "> ", ""),
        ("last", 30, 6, "> ", ""),
        ("last", 30, 6, "> ", "\r\nmore\r\n> "),
        ("last", 30, 6, "> ", "\r\nstatus\x1b[1A\x1b[3G"),
        ("last", 30, 6, "> ", "\x1b[?1049h\x1b[2J\x1b[?1049l"),
        ("last", 30, 6, "> ", "\x1b[?1049h\x1b[3S\x1b[?1049l"),
        (
            "last",
            30,
            6,
            "> ",
            "\x1b[?1049h\x1b[14;1Hxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxyz\x1b[?1049l",
        ),
    ] {
        let shell = (1..=shell_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "{n}\r\n");
            s
        });
        let after = (0..after_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "after {n}\r\n");
            s
        });
        let harness = [
            b"reply\r\n".as_slice(),
            BLOCK,
            after.as_bytes(),
            tail.as_bytes(),
        ]
        .concat();
        for (terminal, pulls) in [("Ghostty", true), ("kitty", false)] {
            let case = format!(
                "{terminal}, {pos}, {after_lines} lines after, tail {tail:?}, then {between:?}"
            );
            let mut term = vt100::Parser::new(rows, cols, 100);
            term.process(format!("{shell}$ ").as_bytes());
            let (y, x) = term.screen().cursor_position();
            let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, Fake::default())
                .with_cursor(y, x)
                .with_pull(pulls);
            let resize = if pulls {
                resize_as_ghostty
            } else {
                resize_as_kitty
            };
            term.process(&p.feed(&harness));
            resize(&mut term, split, cols);
            term.process(&p.resize(split, cols));
            term.process(&p.tick(Duration::from_millis(50)));
            term.process(&p.feed(b"\x1b[?25h"));
            term.process(&p.feed(between.as_bytes()));
            if let Some(wrong) = card_faults(&term, true) {
                faults.push(format!("{case}, split open: {wrong}"));
                continue;
            }
            resize(&mut term, rows, cols);
            for stage in ["after the grow", "after the tick", "after the owed paint"] {
                let out = match stage {
                    "after the grow" => p.resize(rows, cols),
                    "after the tick" => p.tick(Duration::from_millis(100)),
                    _ => p.feed(b"\x1b[?25l"),
                };
                term.process(&out);
                if let Some(wrong) = card_faults(&term, stage == "after the owed paint") {
                    faults.push(format!("{case}, {stage}: {wrong}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn an_inline_harness_on_the_last_row_keeps_one_card_on_its_block_as_the_screen_grows() {
    // An inline harness started on a full screen's last row scrolls rows
    // up as it writes; then the window grows. Ghostty pulls those rows back
    // from its scrollback and the model pulls back the rows it saw go off
    // its top; kitty and a painter not told the terminal pulls take blank
    // rows at the foot. Known limit, not checked here: a grow by more rows
    // than the model saw go off its top pulls back the shell's rows too in
    // Ghostty, which the model does not know of, so the card stands off its
    // block until the harness draws it again (a reply and a block alone,
    // four rows, under a grow by six).
    let (rows, cols, tall) = (14u16, 40u16, 20u16);
    let mut faults = Vec::new();
    for after_lines in [3, 6] {
        let after = (0..after_lines).fold(String::new(), |mut s, n| {
            let _ = write!(s, "after {n}\r\n");
            s
        });
        let harness = [b"reply\r\n".as_slice(), BLOCK, after.as_bytes(), b"> "].concat();
        for (terminal, pulls) in [("Ghostty", true), ("kitty", false)] {
            let case = format!("{terminal}, {after_lines} lines after");
            let mut term = vt100::Parser::new(rows, cols, 100);
            term.process(
                (1..=30)
                    .fold(String::new(), |s, n| s + &format!("{n}\r\n"))
                    .as_bytes(),
            );
            term.process(b"$ ");
            let (y, x) = term.screen().cursor_position();
            let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, Fake::default())
                .with_cursor(y, x)
                .with_pull(pulls);
            term.process(&p.feed(&harness));
            term.process(&p.tick(Duration::from_millis(50)));
            if let Some(wrong) = card_faults(&term, true) {
                faults.push(format!("{case}, before the grow: {wrong}"));
                continue;
            }
            if pulls {
                resize_as_ghostty(&mut term, tall, cols);
            } else {
                resize_as_kitty(&mut term, tall, cols);
            }
            for stage in ["after the grow", "after the tick", "after the owed paint"] {
                let out = match stage {
                    "after the grow" => p.resize(tall, cols),
                    "after the tick" => p.tick(Duration::from_millis(100)),
                    _ => p.feed(b"\x1b[?25l"),
                };
                term.process(&out);
                if let Some(wrong) = card_faults(&term, stage == "after the owed paint") {
                    faults.push(format!("{case}, {stage}: {wrong}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn rows_whose_scroll_is_not_known_are_not_pulled_back() {
    // Text that wraps on the last row may scroll lines no sequence counts,
    // whether a terminal keeps the rows `CSI S` scrolls up or the screen
    // `CSI 2 J` erases is not known, and `CSI 3 J` and a reset clear its
    // scrollback: the model then pulls nothing back, as before it pulled at
    // all.
    for (n, after) in [
        b"\x1b[10;1Hxxxxxxxxxxxxxxxxxxxxxyz".as_slice(),
        b"\x1b[2S".as_slice(),
        b"\x1b[2J".as_slice(),
        b"\x1b[3J".as_slice(),
        b"\x1bc\x1b[10;1H".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = Painter::new(10, 20, Route::KittyPlaceholders, Fake::default())
            .with_pull(true)
            .with_trace();
        let _ = p.feed(
            &(0..10)
                .map(|n| format!("line {n}"))
                .collect::<Vec<_>>()
                .join("\r\n")
                .into_bytes(),
        );
        let _ = p.resize(7, 20);
        let _ = p.feed(after);
        let _ = p.take_trace();
        let _ = p.resize(10, 20);
        let trace = p.take_trace();
        assert!(
            trace.iter().all(|l| !l.contains("pulled back")),
            "{n}: {trace:?}"
        );
    }
}

#[test]
fn rows_scrolled_on_the_alternate_screen_leave_the_pushed_rows_to_pull_back() {
    // The alternate screen has no scrollback of its own: text that wraps on
    // its last row, `CSI S`, `CSI 2 J` and line feeds at its foot there
    // leave the main screen's scrollback as it was, so the rows the shrink
    // pushed come back, not the alternate screen's.
    for (n, alt) in [
        b"\x1b[7;1Hxxxxxxxxxxxxxxxxxxxxxyz".as_slice(),
        b"\x1b[2S".as_slice(),
        b"\x1b[2J".as_slice(),
        b"\x1b[7;1Halt a\nalt b\n".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = Painter::new(10, 20, Route::KittyPlaceholders, Fake::default())
            .with_pull(true)
            .with_trace();
        let _ = p.feed(
            &(0..10)
                .map(|n| format!("line {n}"))
                .collect::<Vec<_>>()
                .join("\r\n")
                .into_bytes(),
        );
        let _ = p.resize(7, 20);
        let _ = p.feed(&[b"\x1b[?1049h".as_slice(), alt, b"\x1b[?1049l"].concat());
        let _ = p.take_trace();
        let _ = p.resize(10, 20);
        let trace = p.take_trace();
        assert!(
            trace.iter().any(|l| l.contains("3 rows pulled back")),
            "{n}: {trace:?}"
        );
        let shown = screen_rows(&p.parser);
        for (y, row) in shown.iter().enumerate() {
            assert_eq!(row.trim_end(), format!("line {y}"), "{n}: {shown:?}");
        }
    }
}

#[test]
fn rows_pushed_by_a_resize_that_rewraps_are_not_pulled_back() {
    // A shrink that also narrows the screen pushes rows the terminal then
    // rewraps in its scrollback, to a number of rows not known: a later
    // grow at the new width pulls none of them back, the old width's rows
    // never written again across the narrower screen, and takes blank rows
    // at the foot.
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default())
        .with_pull(true)
        .with_trace();
    let lines: Vec<String> = (0..10)
        .map(|n| format!("line {n} {}", "x".repeat(25)))
        .collect();
    let _ = p.feed(lines.join("\r\n").as_bytes());
    let _ = p.resize(7, 20);
    let _ = p.take_trace();
    let _ = p.resize(10, 20);
    let trace = p.take_trace();
    assert!(
        trace.iter().all(|l| !l.contains("pulled back")),
        "{trace:?}"
    );
    let shown = screen_rows(&p.parser);
    for (y, row) in shown.iter().enumerate().take(7) {
        assert_eq!(row.trim_end(), &lines[y + 3][..20], "{shown:?}");
    }
    assert!(shown[7..].iter().all(|r| r.trim().is_empty()), "{shown:?}");
}

#[test]
fn a_grow_inside_a_sequence_of_the_harnesss_leaves_the_sequence_whole() {
    // The split closes while the harness's read ends inside a colour: the
    // rows pulled back go to the model's screen beside its parser, so the
    // colour ends as the harness sent it and colours the letter after it,
    // never shows as text.
    let mut p = Painter::new(10, 20, Route::KittyPlaceholders, Fake::default())
        .with_pull(true)
        .with_trace();
    let _ = p.feed(
        &(0..10)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\r\n")
            .into_bytes(),
    );
    let _ = p.resize(7, 20);
    let _ = p.feed(b"\x1b[38;2;10;20");
    let _ = p.take_trace();
    let _ = p.resize(10, 20);
    let trace = p.take_trace();
    assert!(
        trace.iter().any(|l| l.contains("3 rows pulled back")),
        "{trace:?}"
    );
    let _ = p.feed(b";30mX");
    let shown = screen_rows(&p.parser);
    assert!(shown.iter().all(|r| !r.contains("30m")), "{shown:?}");
    let (y, x) = p.parser.screen().cursor_position();
    let letter = p.parser.screen().cell(y, x - 1).unwrap();
    assert_eq!(letter.contents(), "X", "{shown:?}");
    assert_eq!(letter.fgcolor(), vt100::Color::Rgb(10, 20, 30), "{shown:?}");
}

#[test]
fn a_split_closed_below_an_inline_harness_gives_back_the_rows_pushed() {
    // The rows the model pushed off its top come back whole, colour and
    // all, the newest first, and its cursor and pen stand where they did
    // on its rows; a grow past them takes blank rows at the foot.
    let (rows, cols) = (10u16, 20u16);
    let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, Fake::default()).with_pull(true);
    let lines: Vec<String> = (0..10)
        .map(|n| format!("\x1b[38;2;1;2;{n}mline {n}"))
        .collect();
    let _ = p.feed(lines.join("\r\n").as_bytes());
    let _ = p.feed(b"\x1b[1;4m");
    let pen = p.parser.screen().attributes_formatted();
    let _ = p.resize(7, cols);
    let _ = p.resize(8, cols);
    let _ = p.resize(12, cols);
    let screen = p.parser.screen();
    let shown = screen_rows(&p.parser);
    for (y, row) in shown.iter().enumerate().take(10) {
        assert_eq!(row.trim_end(), format!("line {y}"), "{shown:?}");
        let cell = screen.cell(u16::try_from(y).unwrap(), 0).unwrap();
        assert_eq!(
            cell.fgcolor(),
            vt100::Color::Rgb(1, 2, u8::try_from(y).unwrap())
        );
    }
    assert!(shown[10..].iter().all(|r| r.trim().is_empty()), "{shown:?}");
    assert_eq!(screen.cursor_position(), (9, 6));
    assert_eq!(screen.attributes_formatted(), pen);
}

#[test]
fn a_split_below_text_under_a_high_cursor_keeps_one_card_on_its_block() {
    // An inline harness writes its reply, a block and lines down to the
    // screen's last row, then puts its cursor up near the top; a split
    // opens below. With no blank row to drop, the terminal keeps its last
    // rows and pushes the rest off its top, past the cursor's row: kitty
    // 0.32.2 (measured live: 20 rows of text, the cursor on row 3, 6 rows
    // lost, rows 7 to 20 kept) and Ghostty (its active area is the last
    // rows; a cursor whose row went to the scrollback goes to the top). The
    // model pushes as many, so the card is drawn on the block where the
    // terminal moved it.
    let (rows, cols, split) = (20u16, 40u16, 14u16);
    let mut faults = Vec::new();
    for up in [1u16, 3, 5] {
        let after = (0..8).fold(String::new(), |mut s, n| {
            let _ = write!(s, "\r\nafter {n}");
            s
        });
        let harness = [
            b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\nreply\r\n".as_slice(),
            BLOCK,
            &after.as_bytes()[2..],
            format!("\x1b[{up};1H").as_bytes(),
        ]
        .concat();
        let mut term = vt100::Parser::new(rows, cols, 0);
        let mut p = Painter::new(rows, cols, Route::KittyPlaceholders, Fake::default());
        term.process(&p.feed(&harness));
        assert!(
            !screen_rows(&term)[19].trim().is_empty(),
            "the text reaches the last row"
        );
        resize_as_ghostty(&mut term, split, cols);
        for stage in ["after the resize", "after the tick", "after the owed paint"] {
            let out = match stage {
                "after the resize" => p.resize(split, cols),
                "after the tick" => p.tick(Duration::from_millis(50)),
                _ => p.feed(b"\x1b[?25h"),
            };
            term.process(&out);
            if let Some(wrong) = card_faults(&term, stage == "after the owed paint") {
                faults.push(format!("cursor on row {up}, {stage}: {wrong}"));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn precut_a_block_at_the_foot_shows_no_title_and_places_its_card() {
    let mut p = waiting_for_room();
    p.pictures.cols = 36;
    let mut term = vt100::Parser::new(30, 40, 0);
    term.process(&b"\r\n".repeat(29));
    for row in 1..=3u16 {
        p.set_now(Duration::from_millis(100 + u64::from(row) * 120));
        let mut chunk = format!("\x1b[26;1H\x1b[J[tile:a1b2c3 {row:02}/23]");
        if row == 1 {
            chunk.push_str(" Weekly signups");
        }
        for line in ["+------+", "| > ask", "|", "|", "+------+"] {
            chunk.push_str("\r\n");
            chunk.push_str(line);
        }
        term.process(&p.feed(chunk.as_bytes()));
        let screen = term.screen().contents();
        assert!(!screen.contains("[tile"), "row {row}: {screen}");
        assert!(!screen.contains("Weekly"), "row {row}: {screen}");
        assert!(screen.contains("| > ask"), "row {row}: the input box stays");
        if row == 1 {
            term.process(&cut_soon(&mut p));
            assert!(!p.strips.is_empty(), "the card shows a tick after row 1");
        }
    }
}

#[test]
fn precut_a_waiting_block_keeps_the_text_right_of_its_card() {
    // A side panel's border at column 30 on every row of a block waiting
    // for room: right of a 30-column card, and inside a 36-column one,
    // which it cuts to 30. The harness redraws only its input box, so a
    // cell the painter blanks stays blank unless it is written back. Only
    // the rows under the first cut the card, and the harness scrolls the
    // first row up without writing it again when it comes alone.
    for (cols, alone) in [(30, false), (36, false), (36, true)] {
        let mut p = waiting_for_room();
        p.pictures.cols = cols;
        let mut term = vt100::Parser::new(30, 40, 0);
        let mut harness = vt100::Parser::new(30, 40, 0);
        term.process(&b"\r\n".repeat(29));
        harness.process(&b"\r\n".repeat(29));
        let mut rows = (if alone { 1 } else { 2 })..=23u16;
        for t in (100..=3720u64).step_by(10) {
            let now = Duration::from_millis(t);
            if t % 50 == 0 {
                term.process(&p.tick(now));
            }
            if t % 120 == 0
                && let Some(row) = rows.next()
            {
                p.set_now(now);
                let first = if row == 2 && !alone {
                    "[tile:a1b2c3 01/23] Signups\x1b[31G\u{2502}\r\n"
                } else {
                    ""
                };
                let title = if row == 1 { " Signups" } else { "" };
                let mut chunk = format!(
                    "\x1b[26;1H\x1b[J{first}[tile:a1b2c3 {row:02}/23]{title}\x1b[31G\u{2502}"
                );
                for line in ["+------+", "| > ask", "|", "|", "+------+"] {
                    chunk.push_str("\r\n");
                    chunk.push_str(line);
                }
                term.process(&p.feed(chunk.as_bytes()));
                harness.process(chunk.as_bytes());
            }
            let screen = term.screen().contents();
            assert!(!screen.contains("Signups"), "{cols} cols, {t} ms: {screen}");
            assert_eq!(
                screen.matches('\u{2502}').count(),
                harness.screen().contents().matches('\u{2502}').count(),
                "{cols} cols, alone {alone}, {t} ms: every border stays: {screen}"
            );
        }
        assert!(rows.next().is_none(), "23 rows typed");
        assert!(!p.strips.is_empty(), "{cols} cols: the card went up");
    }
}

// A character cut by the end of a read. The screen model's decoder joins
// the half it holds with the bytes of the next call, and drops an ASCII
// byte that stands between a two-byte character and another one.

const SYNC_OFF: &[u8] = b"\x1b[?2026l";

/// A terminal that decodes byte by byte, so that a cut changes nothing in
/// how it reads: each row's text, the whole screen with its colours and
/// cursor, and the cursor's place at each picture command.
#[derive(Debug, PartialEq)]
struct Seen {
    rows: Vec<String>,
    screen: Vec<u8>,
    pictures: Vec<(u16, u16)>,
}

/// The painter's output for `reads` on a screen of 10 rows of 40 columns,
/// ticks included; `motion` plays the entrance, sent ahead and ticked to
/// its end.
fn drawn(route: Route, motion: bool, reads: &[&[u8]]) -> Vec<u8> {
    let fake = Fake {
        frames: if motion { 3 } else { 0 },
        ..Fake::default()
    };
    let mut p = Painter::new(10, 40, route, fake);
    let mut out = Vec::new();
    if motion {
        p = p.with_motion(Some(GREY));
    }
    if motion || route == Route::KittyPrecut {
        p.pictures.fresh = vec!["a1b2c3".into()];
        out.extend(p.tick(Duration::from_millis(50)));
    }
    if route == Route::KittyPrecut {
        // Its rows and frames cut ahead (ADR-161), then taken.
        p.settle_cuts();
        out.extend(p.tick(Duration::from_millis(50)));
    }
    p.set_now(Duration::from_millis(60));
    for read in reads {
        out.extend(p.feed(read));
    }
    for ms in (100..=400).step_by(50) {
        out.extend(p.tick(Duration::from_millis(ms)));
    }
    assert!(!p.broken(), "{route:?}: {reads:?}");
    out
}

/// What [`drawn`]'s `out` leaves on the terminal.
fn seen(out: &[u8]) -> Seen {
    let mut term = vt100::Parser::new(10, 40, 0);
    let mut pictures = Vec::new();
    for (at, byte) in out.iter().enumerate() {
        if out[at..].starts_with(b"\x1b_G") || out[at..].starts_with(b"\x1bP") {
            pictures.push(term.screen().cursor_position());
        }
        term.process(std::slice::from_ref(byte));
    }
    let rows = term.screen().rows(0, 40);
    Seen {
        rows: rows.map(|r| r.trim_end().to_string()).collect(),
        screen: term.screen().contents_formatted(),
        pictures,
    }
}

/// `text` in one update of the harness's, in two reads, the first ending
/// `at` bytes into `text`.
fn cut_in_update(text: &str, at: usize) -> [Vec<u8>; 2] {
    let (a, b) = text.as_bytes().split_at(at);
    [[SYNC_ON, a].concat(), [b, SYNC_OFF].concat()]
}

/// The painter's [`Seen`] for [`cut_in_update`], cut inside the first `é`.
fn seen_cut_in_e(route: Route, motion: bool, text: &str) -> Seen {
    let [a, b] = cut_in_update(text, text.find('é').unwrap() + 1);
    seen(&drawn(route, motion, &[&a, &b]))
}

#[test]
fn a_letter_beside_a_token_stays_when_a_read_ends_inside_a_character() {
    let text = "céaéxyz[tile:a1b2c3 01/03]end of row\r\nnext row of text";
    for route in Route::ALL {
        for motion in [false, true] {
            let rows = seen_cut_in_e(route, motion, text).rows;
            assert!(
                rows[0].starts_with("céaéxyz"),
                "{route:?}, motion {motion}: {rows:#?}"
            );
            if route == Route::KittyPlaceholders && !motion {
                assert!(
                    rows[0].contains('\u{10EEEE}') && !rows[0].contains("[tile:"),
                    "{route:?}, motion {motion}, row 1 drawn over token: {rows:#?}"
                );
            } else if route == Route::Sixel {
                assert!(
                    !rows[0].contains("[tile:"),
                    "{route:?}, motion {motion}, row 1 drawn over token: {rows:#?}"
                );
            } else {
                assert!(
                    route == Route::KittyPrecut || rows[0] == format!("céaéxyz{:19}end of row", ""),
                    "{route:?}, motion {motion}, nothing left of the token: {rows:#?}"
                );
            }
        }
    }
}

#[test]
fn a_card_stays_on_its_block_when_a_read_ends_inside_a_character_above_it() {
    let block = std::str::from_utf8(BLOCK).unwrap();
    let wrapped = format!("{}énér\r\n{block}", "-".repeat(37));
    let newline = format!("café\n│\r\n{block}");
    for (text, under) in [(wrapped, "r"), (newline, "    │")] {
        for route in Route::ALL {
            for motion in [false, true] {
                let what = format!("{text:?}, {route:?}, motion {motion}");
                let Seen { rows, pictures, .. } = seen_cut_in_e(route, motion, &text);
                assert_eq!(rows[1], under, "{what}: the user's row: {rows:#?}");
                // The text route leaves a whole block as text.
                let tokens = if route == Route::Text { 3 } else { 0 };
                assert_eq!(
                    rows.concat().matches("[tile:").count(),
                    tokens,
                    "{what}: {rows:#?}"
                );
                match route {
                    Route::KittyPlaceholders => {
                        let drawn = |r: &String| r.contains('\u{10EEEE}');
                        let on: Vec<usize> = (0..10).filter(|y| drawn(&rows[*y])).collect();
                        assert_eq!(on, [2, 3, 4], "{what}: {rows:#?}");
                    }
                    Route::KittyPrecut | Route::Sixel => {
                        assert!(
                            pictures.contains(&(2, 0)) && !pictures.contains(&(1, 0)),
                            "{what}: {pictures:?}"
                        );
                    }
                    Route::Text => {}
                }
            }
        }
    }
}

#[test]
fn a_row_written_back_keeps_its_letters_when_a_read_ended_inside_a_character() {
    // A card stands on the first rows. The harness writes a line over it and
    // the block lower down: no marker stands on the line, and the painter
    // writes it back from its model as the card leaves.
    let block = std::str::from_utf8(BLOCK).unwrap();
    let text = format!("\x1b[H\x1b[Jla précédente fois\r\n\r\n\r\n\r\n{block}");
    let at = text.find('é').unwrap() + 1;
    let [a, b] = cut_in_update(&text, at);
    for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        let rows = seen(&drawn(route, motion, &[BLOCK, &a, &b])).rows;
        assert_eq!(
            rows[0], "la précédente fois",
            "{route:?}, motion {motion}: {rows:#?}"
        );
    }
}

#[test]
fn the_cursor_goes_back_where_it_was_when_a_read_ended_inside_a_character() {
    // The paint for the block puts the cursor back at the end of the line
    // under it, and the harness goes on writing there.
    let text = format!("{}la précé", std::str::from_utf8(BLOCK).unwrap());
    let [a, b] = cut_in_update(&text, text.find('é').unwrap() + 1);
    for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        let rows = seen(&drawn(route, motion, &[&a, &b, b"dente"])).rows;
        assert_eq!(
            rows[3], "la précédente",
            "{route:?}, motion {motion}: {rows:#?}"
        );
    }
}

/// The streams of the first two tests above with `c` as the character cut, and
/// one whose block is whole on a row of its own. Each has an ASCII byte and
/// a character of more bytes right after `c`.
fn cut_texts(c: char) -> [String; 4] {
    let block = std::str::from_utf8(BLOCK).unwrap();
    // Emoji and CJK take two columns.
    let wide = if c.len_utf8() > 2 { 2 } else { 1 };
    [
        format!("c{c}aéxyz[tile:a1b2c3 01/03]end of row\r\nnext row of text"),
        format!("{}{c}nér\r\n{block}", "-".repeat(38 - wide)),
        format!("caf{c}\n│\r\n{block}W3 dipped.\r\n"),
        format!("g{c}néral\r\n{block}d{c}jà vu"),
    ]
}

/// Two-byte ones with a last byte under 0xa0 and over it, and longer ones.
const CUT_CHARACTERS: [char; 8] = ['é', 'ä', 'ñ', 'ö', 'Ü', 'ß', '😀', '本'];

/// Every way to cut `text` in two and in three reads with the first cut
/// inside a `c` and the second, if any, up to five bytes on.
fn cuts_inside(text: &str, c: char) -> Vec<Vec<usize>> {
    let mut cuts = Vec::new();
    for (from, _) in text.match_indices(c) {
        for first in from + 1..from + c.len_utf8() {
            cuts.push(vec![first]);
            cuts.extend((first + 1..text.len().min(first + 6)).map(|second| vec![first, second]));
        }
    }
    cuts
}

/// `bytes` cut at `at`.
fn cut<'a>(bytes: &'a [u8], at: &[usize]) -> Vec<&'a [u8]> {
    let mut reads = Vec::new();
    let mut from = 0;
    for to in at.iter().copied().chain([bytes.len()]) {
        reads.push(&bytes[from..to]);
        from = to;
    }
    reads
}

#[test]
fn a_character_cut_in_an_update_draws_the_same_bytes_as_a_whole_one() {
    for c in CUT_CHARACTERS {
        for text in cut_texts(c) {
            let stream = [SYNC_ON, text.as_bytes(), SYNC_OFF].concat();
            for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
                let whole = drawn(route, motion, &[&stream]);
                for at in cuts_inside(&text, c) {
                    let at: Vec<usize> = at.iter().map(|a| a + SYNC_ON.len()).collect();
                    let cut = drawn(route, motion, &cut(&stream, &at));
                    // Nothing is painted before the update's end, so not
                    // only the screen is the same. The screens come first
                    // for the message.
                    if cut != whole {
                        let what = format!("{text:?} cut at {at:?}, {route:?}, motion {motion}");
                        assert_eq!(seen(&cut), seen(&whole), "{what}");
                        panic!("{what}: the same screen, not the same bytes");
                    }
                }
            }
        }
    }
}

#[test]
fn a_character_cut_outside_an_update_draws_the_same_screen_as_a_whole_one() {
    for c in CUT_CHARACTERS {
        for text in cut_texts(c) {
            for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
                let whole = seen(&drawn(route, motion, &[text.as_bytes()]));
                for at in cuts_inside(&text, c) {
                    // A read that ends inside a token is another matter: its
                    // half is blanked, and the text route does not give the
                    // blanked cells back when the rest comes.
                    let last =
                        |at: usize, b: u8| text.as_bytes()[..at].iter().rposition(|t| *t == b);
                    let inside = |at: &usize| last(*at, b'[') > last(*at, b']');
                    if at.iter().skip(1).any(inside) {
                        continue;
                    }
                    let cut = seen(&drawn(route, motion, &cut(text.as_bytes(), &at)));
                    let what = format!("{text:?} cut at {at:?}, {route:?}, motion {motion}");
                    assert_eq!(cut.rows, whole.rows, "{what}");
                    assert_eq!(cut.screen, whole.screen, "{what}");
                }
            }
        }
    }
}

#[test]
fn the_model_reads_a_cut_character_as_a_byte_at_a_time_would() {
    let streams: [[&[u8]; 2]; 5] = [
        // before an update; before the first of two; two in a row; a head at ground; in a title
        [b"c\xc3", b"\xa9a\xc3\xa9 \x1b[?2026hx\x1b[?2026l"],
        [
            b"\x1b[?2026hc\xc3",
            b"\xa9a\xc3\xa9\x1b[?2026l\x1b[?2026hx\x1b[?2026l",
        ],
        [b"\x1b[?2026hc\xc3", b"\xa9\xc3\xa9a\xc3\xa9\x1b[?2026l"],
        [b"\x1b[?2026hc", b"\xc3\xa9a\xc3\xa9\x1b[?2026l"],
        [
            b"\x1b[?2026h\x1b]0;caf\xc3",
            b"\xa9\x07\xc3\xa9a\xc3\xa9\x1b[?2026l",
        ],
    ];
    for (route, reads) in Route::ALL.into_iter().flat_map(|r| streams.map(|s| (r, s))) {
        let mut p = Painter::new(10, 40, route, Fake::default());
        let mut t = vt100::Parser::new(10, 40, 0);
        for read in reads {
            let _ = p.feed(read);
            for b in read {
                t.process(std::slice::from_ref(b));
            }
            assert_eq!(
                p.parser.screen().contents_formatted(),
                t.screen().contents_formatted(),
                "{route:?} {reads:?}"
            );
        }
    }
}

#[test]
fn the_model_reads_every_two_byte_character_cut_in_an_update() {
    for (lead, last) in [0xc2u8, 0xc3, 0xdf]
        .into_iter()
        .flat_map(|lead| (0x80..=0xbf).map(move |last| (lead, last)))
    {
        let first = [SYNC_ON, &[b'c', lead]].concat();
        let second = [&[last, b'a'], "é".as_bytes(), SYNC_OFF].concat();
        let mut p = painter(Route::KittyPlaceholders);
        let mut t = vt100::Parser::new(10, 40, 0);
        for read in [first, second] {
            let _ = p.feed(&read);
            for b in &read {
                t.process(std::slice::from_ref(b));
            }
        }
        assert_eq!(
            p.parser.screen().contents_formatted(),
            t.screen().contents_formatted(),
            "{lead:#x} {last:#x}"
        );
    }
}

/// How a harness ends a string other than by BEL or ST.
const CANCELS: [&str; 5] = ["\x18", "\x1a", "\x1b[m", "\x1b(B", "\x1b]2;t\x07"];

#[test]
fn a_letter_stays_when_the_character_cut_follows_a_cancelled_string() {
    // With and without a string that ends well before the update does: with
    // one, the paint comes and blanked the letter; with none, it never came
    // and the token stayed.
    for cancel in CANCELS {
        for string in ["\x1b]0;caf", "\x1bP1$q", "\x1b_Gq=2;AA"] {
            for later in ["", "\x1b]0;t\x07"] {
                let text = format!("{string}{cancel}céaéxyz[tile:a1b2c3 01/03]end of row{later}");
                for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)])
                {
                    let what = format!("{text:?}, {route:?}, motion {motion}");
                    let rows = seen_cut_in_e(route, motion, &text).rows;
                    assert!(rows[0].starts_with("céaéxyz"), "{what}: {rows:#?}");
                    if route == Route::KittyPlaceholders && !motion {
                        assert!(
                            rows[0].contains('\u{10EEEE}') && !rows[0].contains("[tile:"),
                            "{what}, row 1 drawn over token: {rows:#?}"
                        );
                    } else if route == Route::Sixel {
                        assert!(
                            !rows[0].contains("[tile:"),
                            "{what}, row 1 drawn over token: {rows:#?}"
                        );
                    } else {
                        assert!(
                            route == Route::KittyPrecut
                                || rows[0] == format!("céaéxyz{:19}end of row", ""),
                            "{what}, nothing left of the token: {rows:#?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_model_reads_a_character_cut_after_a_cancelled_string_as_a_byte_at_a_time_would() {
    for cancel in CANCELS {
        for string in [
            "\x1b]0;caf",
            "\x1b]0;é",
            "\x1bP1$q",
            "\x1b_Gq=2;AA",
            "\x1b[3",
        ] {
            for (route, end) in Route::ALL
                .into_iter()
                .flat_map(|r| [(r, ""), (r, "\x1b[?2026l")])
            {
                let first = [string.as_bytes(), cancel.as_bytes(), b"c\xc3"].concat();
                let second = ["\u{a9}a\u{e9} \x1b]0;t\x07", end].concat();
                // The second read begins at the second byte of its `é`.
                let reads = [first.as_slice(), &second.as_bytes()[1..]];
                let mut p = Painter::new(10, 40, route, Fake::default());
                let mut t = vt100::Parser::new(10, 40, 0);
                for read in reads {
                    let _ = p.feed(read);
                    for b in read {
                        t.process(std::slice::from_ref(b));
                    }
                    assert_eq!(
                        p.parser.screen().contents_formatted(),
                        t.screen().contents_formatted(),
                        "{route:?} {string:?} {cancel:?} {end:?}"
                    );
                }
            }
        }
    }
}

/// Streams after which the tracker and the screen model disagree on whether
/// a string is under way, so that where the model holds half a character is
/// not known from the tracker: a charset's final byte read as a string's
/// start, and a character whose last byte is the 8-bit ST.
const READ_APART: [&str; 3] = ["\x1b(]", "\x1b(P", "\x1bP1$q\u{1F4DC}"];

#[test]
fn a_letter_stays_when_the_tracker_and_the_model_read_a_sequence_apart() {
    for before in READ_APART {
        let text = format!("{before}céaéxyzX[tile:a1b2c3 01/03]end of row\x1b]0;t\x07");
        for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
            let rows = seen_cut_in_e(route, motion, &text).rows;
            assert!(
                rows[0].starts_with("céaéxyzX"),
                "{text:?}, {route:?}, motion {motion}: {rows:#?}"
            );
        }
    }
}

#[test]
fn the_model_reads_broken_streams_as_a_byte_at_a_time_would() {
    const BROKEN: &[&[u8]] = &[
        b"a",
        b"\xc3\xa9",
        b"\xc3\xa9a\xc3\xa9",
        "本📜".as_bytes(),
        b"\xc3",
        b"\xa9",
        b"\xe6\x9c",
        b"\xf0\x9f",
        b"\xff",
        b"\x9c",
        b"\xed\xa0\x80",
        b"\x1b",
        b"\x1b[3",
        b"\x1b[31m",
        b"\x1b(]",
        b"\x1b(P",
        b"\x1b]0;caf\xc3",
        b"\x1b]0;t\x9c",
        b"\x1bP1$q",
        b"\x1b\\",
        b"\x07",
        b"\x18",
        SYNC_ON,
        SYNC_OFF,
        b"\r\n",
    ];
    let mut rng = XorShift(0x2545_F491_4F6C_DD1D);
    for seed in 0..1000 {
        let mut stream = Vec::new();
        for _ in 0..4 + rng.below(16) {
            stream.extend_from_slice(BROKEN[rng.below(BROKEN.len())]);
        }
        let route = Route::ALL[seed % Route::ALL.len()];
        let mut p = Painter::new(10, 40, route, Fake::default());
        let mut t = vt100::Parser::new(10, 40, 0);
        let mut rest = stream.as_slice();
        while !rest.is_empty() {
            let (read, next) = rest.split_at((1 + rng.below(12)).min(rest.len()));
            rest = next;
            let _ = p.feed(read);
            for b in read {
                t.process(std::slice::from_ref(b));
            }
            assert_eq!(
                p.parser.screen().contents_formatted(),
                t.screen().contents_formatted(),
                "stream {seed}, {route:?}, up to {} bytes of {stream:?}",
                stream.len() - rest.len()
            );
        }
    }
}

// A string the harness ended with a CAN, a SUB or an ESC, in a terminal that
// reads a string on to its terminator.

/// How a terminal ends a string.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ends {
    /// At BEL, ST, a CAN, a SUB or an ESC, as the screen model does.
    Cancelled,
    /// At BEL or ST only.
    BelOrSt,
    /// An OSC at BEL or ST only, every other string at ST only.
    StOrOscBel,
}

/// What a terminal makes of a stream.
#[derive(Debug, Default, PartialEq)]
struct Lexed {
    /// The kitty graphics and sixel commands, each whole.
    pictures: Vec<Vec<u8>>,
    /// Every other string's body.
    strings: Vec<Vec<u8>>,
    /// The bytes outside any string.
    drawn: Vec<u8>,
    /// String terminators that ended no string.
    idle: usize,
}

fn lex(out: &[u8], ends: Ends) -> Lexed {
    const ESC: u8 = 0x1b;
    let mut seen = Lexed::default();
    let mut string: Option<Vec<u8>> = None;
    let mut i = 0;
    while i < out.len() {
        let (b, next) = (out[i], out.get(i + 1).copied());
        let st = b == ESC && next == Some(b'\\');
        if let Some(mut body) = string.take() {
            let bel = b == 0x07 && (ends != Ends::StOrOscBel || body[0] == b']');
            let cancel = ends == Ends::Cancelled && matches!(b, 0x18 | 0x1a | ESC);
            if !(st || bel || cancel) {
                body.push(b);
                string = Some(body);
            } else if !cancel || st {
                let picture = body.starts_with(b"_G") || body.starts_with(b"P");
                if picture && st {
                    seen.pictures.push(body);
                } else {
                    seen.strings.push(body);
                }
            }
            // An ESC that cancels begins what follows.
            if cancel && b == ESC && !st {
                continue;
            }
        } else if st {
            seen.idle += 1;
        } else if b == ESC && next.is_some_and(|n| b"]P_^X".contains(&n)) {
            string = Some(vec![out[i + 1]]);
            i += 2;
            continue;
        } else {
            seen.drawn.push(b);
        }
        i += if st { 2 } else { 1 };
    }
    assert!(string.is_none(), "{ends:?}: a string open at the end");
    seen
}

/// Strings a harness begins and does not end, one of each kind.
const OPENED: [&[u8]; 6] = [
    b"\x1b]0;caf",
    b"\x1b]0;caf\xc3",
    b"\x1bP1$q",
    b"\x1b_z",
    b"\x1b^x",
    b"\x1bXx",
];

/// Reads after a string ended by `end`, each with the block or what goes
/// after it: paints in a read, in an update of the harness's and in ticks.
fn after_a_string(opened: &[u8], end: &[u8], route: Route, motion: bool) -> Vec<u8> {
    let string = [opened, end].concat();
    let in_update = [SYNC_ON, &string, BLOCK, b"W3 dipped.", SYNC_OFF].concat();
    let reads: [&[&[u8]]; 3] = [
        &[&string, BLOCK, b"W3 dipped."],
        &[&[&string, BLOCK].concat(), b"\x1b]0;t\x07W3 dipped."],
        &[&in_update, b"\x1b]0;t\x07later"],
    ];
    reads
        .iter()
        .flat_map(|reads| {
            let mut out = drawn(route, motion, reads);
            // So that every terminal's strings end with the stream.
            out.extend_from_slice(b"\x1b]0;end\x1b\\");
            out
        })
        .collect()
}

#[test]
fn a_card_arrives_in_a_terminal_that_reads_a_cancelled_string_on() {
    for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        for opened in OPENED {
            let ended = after_a_string(opened, b"\x1b\\", route, motion);
            let pictures = lex(&ended, Ends::Cancelled).pictures;
            // A DCS of the harness's own counts as a picture here.
            let pictures: Vec<_> = pictures.iter().filter(|p| *p != b"P1$q").collect();
            assert_eq!(pictures.is_empty(), route == Route::Text, "{route:?}");
            for cancel in CANCELS {
                for ends in [Ends::Cancelled, Ends::BelOrSt, Ends::StOrOscBel] {
                    let out = after_a_string(opened, cancel.as_bytes(), route, motion);
                    let seen = lex(&out, ends);
                    let own = |p: &&Vec<u8>| !p.starts_with(b"P1$q");
                    let got: Vec<_> = seen.pictures.iter().filter(own).collect();
                    assert_eq!(
                        got, pictures,
                        "{opened:?} {cancel:?} {route:?}, motion {motion}, {ends:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_terminal_that_ends_a_cancelled_string_sees_the_same_screen_and_idle_terminators_only() {
    for (route, motion) in Route::ALL.into_iter().flat_map(|r| [(r, false), (r, true)]) {
        for opened in OPENED {
            let ended = after_a_string(opened, b"\x1b\\", route, motion);
            assert_eq!(lex(&ended, Ends::Cancelled).idle, 0, "{route:?}: none cut");
            for cancel in CANCELS {
                let what = format!("{opened:?} {cancel:?} {route:?}, motion {motion}");
                let out = after_a_string(opened, cancel.as_bytes(), route, motion);
                let idle = lex(&out, Ends::Cancelled).idle;
                // Each of the three streams has one cancelled string, and
                // nothing is written without a paint to write it for.
                let streams = if route == Route::Text { 0 } else { 3 };
                assert_eq!(idle, streams, "{what}");
                assert_eq!(seen(&out), seen(&ended), "{what}");
            }
        }
    }
}

/// Feeds `p` a string ended by a CAN, which calls for no paint.
fn cancel_a_string(p: &mut Painter<Fake>) {
    let string = b"\x1b]0;caf\x18";
    assert_eq!(p.feed(string), string, "no paint, so nothing of Tiles' own");
}

/// Asserts that `out` ends the string once, before anything else in it.
fn ends_the_string_first(out: &[u8]) {
    assert!(
        out.starts_with(b"\x1b\\"),
        "{:?}",
        String::from_utf8_lossy(out)
    );
    assert_eq!(lex(out, Ends::Cancelled).idle, 1, "once");
}

#[test]
fn a_tick_ends_a_cancelled_string_before_what_it_sends() {
    for precut in [false, true] {
        let mut p = if precut {
            let fake = Fake {
                frames: 4,
                ..Fake::default()
            };
            Painter::new(10, 40, Route::KittyPrecut, fake).with_motion(None)
        } else {
            animated(3)
        };
        cancel_a_string(&mut p);
        for ms in [50, 100] {
            let quiet = p.tick(Duration::from_millis(ms));
            assert_eq!(quiet, b"", "a tick with nothing to send writes nothing");
        }
        p.pictures.fresh = vec!["a1b2c3".into()];
        if precut {
            // Its rows and frames are cut ahead first (ADR-161), with
            // nothing written meanwhile.
            assert_eq!(p.tick(Duration::from_millis(150)), b"");
            p.settle_cuts();
        }
        ends_the_string_first(&p.tick(Duration::from_millis(150)));
        let next = p.feed(BLOCK);
        assert_eq!(lex(&next, Ends::Cancelled).idle, 0, "no second one");
        // Inside a string nothing is written, and it is owed only once cut.
        let _ = p.feed(b"\x1b]0;caf");
        assert_eq!(p.tick(Duration::from_millis(900)), b"");
    }
}

#[test]
fn a_precut_tick_that_deletes_and_paints_ends_a_cancelled_string_once_before_both() {
    let mut p = entering(4);
    let _ = p.feed(BLOCK);
    cancel_a_string(&mut p);
    let out = p.tick(Duration::from_millis(100));
    assert!(contains(&out, b"\x1b_G"), "a frame");
    ends_the_string_first(&out);
    assert_eq!(
        lex(&p.tick(Duration::from_millis(150)), Ends::Cancelled).idle,
        0
    );
}

#[test]
fn a_resize_ends_a_cancelled_string_before_its_deletes() {
    let mut p = sent_ahead(3);
    let early = p.feed(b"[tile:a1b2c3 01/03] Signups");
    assert!(contains(&early, b"\x1b_Ga=p"), "placed early");
    cancel_a_string(&mut p);
    let out = p.resize(10, 40);
    assert!(contains(&out, b"\x1b_Ga=d"), "its placement goes");
    ends_the_string_first(&out);
    // Pre-cut writes nothing at a resize; its next paint ends the string.
    let mut p = painter(Route::KittyPrecut);
    let _ = p.feed(BLOCK);
    cancel_a_string(&mut p);
    assert_eq!(p.resize(10, 40), b"");
    let chunk = b"\x1b[H\x1b[J";
    let out = p.feed(&[chunk.as_slice(), b"\r\n", BLOCK].concat());
    assert_eq!(lex(&out, Ends::Cancelled).idle, 1);
}

#[test]
fn a_broken_painter_ends_a_cancelled_string_before_its_deletes() {
    let mut p = in_cache(
        Painter::new(6, 80, Route::KittyPrecut, Fake::default()),
        &["a1b2c3"],
    );
    let _ = p.feed(BLOCK);
    let _ = p.feed(format!("{}✅", "x".repeat(58)).as_bytes());
    cancel_a_string(&mut p);
    let out = [p.resize(6, 59), p.feed(b"K")].concat();
    assert!(p.broken());
    let own = out.strip_prefix(b"K").unwrap();
    ends_the_string_first(own);
    assert!(contains(own, &kitty::delete(FIRST_IMAGE)));
    // The panic comes in a tick, which had taken the string's end to write.
    let mut p = painter(Route::KittyPrecut).with_motion(None);
    let _ = p.feed(BLOCK);
    cancel_a_string(&mut p);
    p.pictures.broken = true;
    let out = p.tick(Duration::from_millis(50));
    assert!(p.broken());
    ends_the_string_first(&out);
    assert!(contains(&out, b"\x1b_Ga=d"), "its picture goes");
}

#[test]
fn two_cancelled_strings_in_a_read_are_each_ended_before_the_paint_after_them() {
    let second = String::from_utf8_lossy(BLOCK).replace("a1b2c3", SECOND);
    let chunk = [
        SYNC_ON,
        b"\x1b]0;caf\x18",
        BLOCK,
        SYNC_OFF,
        b"\x1b]0;caf\x1a",
        second.as_bytes(),
    ]
    .concat();
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = in_cache(
            Painter::new(10, 40, route, Fake::default()),
            &["a1b2c3", SECOND],
        );
        let out = p.feed(&chunk);
        assert_eq!(lex(&out, Ends::Cancelled).idle, 2, "{route:?}");
        let all = lex(&out, Ends::Cancelled).pictures;
        // Pre-cut sends a picture a card row.
        let each = if route == Route::KittyPrecut { 3 } else { 1 };
        assert_eq!(all.len(), 2 * each, "{route:?}");
        for ends in [Ends::BelOrSt, Ends::StOrOscBel] {
            let mut out = out.clone();
            out.extend_from_slice(b"\x1b\\");
            assert_eq!(lex(&out, ends).pictures, all, "{route:?}, {ends:?}");
        }
    }
}

#[test]
fn a_paint_keeps_the_harness_pending_wrap_at_the_last_column() {
    let first = [b"\x1b[4;1H".as_slice(), BLOCK, b"\x1b[1;1H", &[b'a'; 40]].concat();
    let second = [&[b'b'; 40][..], b"c"].concat();
    let mut alone = vt100::Parser::new(10, 40, 0);
    alone.process(&first);
    alone.process(&second);
    assert_eq!(alone.screen().rows(0, 40).next().unwrap(), "a".repeat(40));
    assert_eq!(alone.screen().rows(0, 40).nth(1).unwrap(), "b".repeat(40));
    assert_eq!(alone.screen().rows(0, 40).nth(2).unwrap(), "c");
    assert_eq!(alone.screen().cursor_position(), (2, 1));

    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let mut term = vt100::Parser::new(10, 40, 0);
        let out1 = p.feed(&first);
        assert!(
            out1.len() > first.len(),
            "{route:?}: the first read must trigger a paint"
        );
        term.process(&out1);
        let out2 = p.feed(&second);
        term.process(&out2);
        assert_eq!(
            term.screen().rows(0, 40).next().unwrap(),
            "a".repeat(40),
            "{route:?}: row 1's last cell was overwritten instead of wrapping"
        );
        assert_eq!(
            term.screen().rows(0, 40).nth(1).unwrap(),
            "b".repeat(40),
            "{route:?}: row 2 must stay aligned with the model"
        );
        assert_eq!(
            term.screen().rows(0, 40).nth(2).unwrap(),
            "c",
            "{route:?}: row 3 must not drift a row out from the model"
        );
        assert_eq!(
            term.screen().cursor_position(),
            alone.screen().cursor_position(),
            "{route:?}: cursor position must match the harness alone"
        );
    }
}

/// A painter started where the terminal's cursor stands, below lines
/// already on the screen, draws its card on the rows the harness typed the
/// block on, and leaves the cursor where the harness alone would have; a
/// start past the screen is kept on its last row and column.
#[test]
fn a_painter_started_at_the_terminal_s_cursor_draws_and_restores_there() {
    let shell = b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\n$ ";
    let harness = [b"reply\r\n".as_slice(), BLOCK, b"done"].concat();
    let mut alone = vt100::Parser::new(10, 40, 0);
    alone.process(shell);
    let start = alone.screen().cursor_position();
    assert_eq!(start, (5, 2));
    alone.process(&harness);
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let fresh = Painter::new(10, 40, route, Fake::default()).with_cursor(start.0, start.1);
        let mut p = in_cache(fresh, &["a1b2c3"]);
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(shell);
        let out = p.feed(&harness);
        assert!(out.len() > harness.len(), "{route:?}: a paint");
        term.process(&out);
        let rows: Vec<String> = term.screen().rows(0, 40).collect();
        assert_eq!(
            &rows[..5],
            ["one", "two", "three", "four", "five"],
            "{route:?}"
        );
        assert_eq!(rows[5], "$ reply", "{route:?}");
        assert_eq!(rows[9], "done", "{route:?}");
        assert_eq!(
            term.screen().cursor_position(),
            alone.screen().cursor_position(),
            "{route:?}: the cursor is not where the harness left it"
        );
    }
    let p = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default()).with_cursor(99, 99);
    assert_eq!(p.parser.screen().cursor_position(), (9, 39));
}

#[test]
fn a_precut_clear_or_delete_paint_keeps_pending_wrap() {
    // Clearing the screen after a pre-cut card while filling row 1 to column 40.
    let enter = [b"\x1b[?1049h".as_slice(), BLOCK].concat();
    let clear = [b"\x1b[2J\x1b[H".as_slice(), &[b'a'; 40]].concat();
    let mut p = painter(Route::KittyPrecut);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(&enter));
    let out = p.feed(&clear);
    assert!(
        contains(&out, &kitty::delete(FIRST_IMAGE)),
        "clearing deletes the pre-cut picture"
    );
    term.process(&out);
    term.process(&p.feed(b"b"));
    assert_eq!(term.screen().rows(0, 40).next().unwrap(), "a".repeat(40));
    assert_eq!(term.screen().rows(0, 40).nth(1).unwrap().trim_end(), "b");
    assert_eq!(term.screen().cursor_position(), (1, 1));

    // A deletes-only bury paint triggered on a later read while wrap is pending.
    let mut p = painter(Route::KittyPrecut);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(&[b"\x1b[4;1H".as_slice(), BLOCK].concat()));
    // Move the block down a row so a picture under it is retired for a tick
    // later.
    term.process(&p.feed(&[b"\x1b[4;1H\x1b[J\x1b[5;1H".as_slice(), BLOCK].concat()));
    p.set_now(Duration::from_millis(50));
    let fill = [b"\x1b[1;1H".as_slice(), &[b'a'; 40]].concat();
    let out = p.feed(&fill);
    assert!(
        contains(&out, b"\x1b_Ga=d"),
        "the retired picture is deleted on this paint"
    );
    term.process(&out);
    term.process(&p.feed(b"b"));
    assert_eq!(term.screen().rows(0, 40).next().unwrap(), "a".repeat(40));
    assert_eq!(term.screen().rows(0, 40).nth(1).unwrap().trim_end(), "b");
    assert_eq!(term.screen().cursor_position(), (1, 1));
}

#[test]
fn a_partial_token_blank_keeps_pending_wrap_on_every_route() {
    // A partial token ending right at column 40: blanked AND keeps pending wrap.
    let chunk = [&[b' '; 32][..], b"[tile:a1"].concat();
    for route in [
        Route::KittyPlaceholders,
        Route::KittyPrecut,
        Route::Sixel,
        Route::Text,
    ] {
        let mut p = painter(route);
        let mut term = vt100::Parser::new(10, 40, 0);
        let out = p.feed(&chunk);
        assert!(out.len() > chunk.len(), "{route:?}: partial token blanked");
        term.process(&out);
        assert_eq!(
            term.screen().cell(0, 39).unwrap().contents(),
            " ",
            "{route:?}: blanked partial token cell must not leak raw text"
        );
        term.process(&p.feed(b"b"));
        assert_eq!(
            term.screen().cell(0, 39).unwrap().contents(),
            " ",
            "{route:?}: row 1's last cell stays blank"
        );
        assert_eq!(
            term.screen().rows(0, 40).nth(1).unwrap(),
            "b",
            "{route:?}: next character wraps to row 2, column 1"
        );
        assert_eq!(term.screen().cursor_position(), (1, 1), "{route:?}");
    }
}

#[test]
fn a_paint_with_pending_wrap_preserves_cell_and_active_attributes() {
    #[allow(clippy::struct_excessive_bools)]
    struct Case {
        seq: &'static [u8],
        fg: vt100::Color,
        bg: vt100::Color,
        bold: bool,
        dim: bool,
        italic: bool,
        underline: bool,
        inverse: bool,
    }
    // Distinct cell styles (16-colour, bright 8..15, 256-colour, RGB + flags)
    // and a different active SGR carried into the next wrapped line.
    let cases = [
        Case {
            seq: b"\x1b[1;3;4;7;31;44mZ\x1b[0;32m",
            fg: vt100::Color::Idx(1),
            bg: vt100::Color::Idx(4),
            bold: true,
            dim: false,
            italic: true,
            underline: true,
            inverse: true,
        },
        Case {
            seq: b"\x1b[2;91;102mZ\x1b[0;38;2;10;20;30m",
            fg: vt100::Color::Idx(9),
            bg: vt100::Color::Idx(10),
            bold: false,
            dim: true,
            italic: false,
            underline: false,
            inverse: false,
        },
        Case {
            seq: b"\x1b[38;5;200;48;5;240mZ\x1b[0;1;34m",
            fg: vt100::Color::Idx(200),
            bg: vt100::Color::Idx(240),
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            inverse: false,
        },
        Case {
            seq: b"\x1b[38;2;11;22;33;48;2;44;55;66mZ\x1b[0;35m",
            fg: vt100::Color::Rgb(11, 22, 33),
            bg: vt100::Color::Rgb(44, 55, 66),
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            inverse: false,
        },
    ];
    for case in &cases {
        let first = [
            b"\x1b[4;1H".as_slice(),
            BLOCK,
            b"\x1b[1;1H",
            &[b'a'; 39],
            case.seq,
        ]
        .concat();
        let mut alone = vt100::Parser::new(10, 40, 0);
        alone.process(&first);
        alone.process(b"b");
        let want_b = alone.screen().cell(1, 0).unwrap();

        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let mut term = vt100::Parser::new(10, 40, 0);
            term.process(&p.feed(&first));
            term.process(&p.feed(b"b"));
            let last = term.screen().cell(0, 39).unwrap();
            assert_eq!(last.contents(), "Z", "{route:?}");
            assert_eq!(last.fgcolor(), case.fg, "{route:?}");
            assert_eq!(last.bgcolor(), case.bg, "{route:?}");
            assert_eq!(last.bold(), case.bold, "{route:?}");
            assert_eq!(last.dim(), case.dim, "{route:?}");
            assert_eq!(last.italic(), case.italic, "{route:?}");
            assert_eq!(last.underline(), case.underline, "{route:?}");
            assert_eq!(last.inverse(), case.inverse, "{route:?}");

            let got_b = term.screen().cell(1, 0).unwrap();
            assert_eq!(got_b.contents(), "b", "{route:?}");
            assert_eq!(got_b.fgcolor(), want_b.fgcolor(), "{route:?}");
            assert_eq!(got_b.bgcolor(), want_b.bgcolor(), "{route:?}");
            assert_eq!(got_b.bold(), want_b.bold(), "{route:?}");
            assert_eq!(got_b.dim(), want_b.dim(), "{route:?}");
        }
    }
}

#[test]
fn a_paint_keeps_pending_wrap_after_a_wide_character_at_the_right_edge() {
    let first = [
        b"\x1b[4;1H".as_slice(),
        BLOCK,
        b"\x1b[1;1H",
        &[b'a'; 38],
        "中".as_bytes(),
    ]
    .concat();
    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(&first));
        term.process(&p.feed(b"b"));
        let wide = term.screen().cell(0, 38).unwrap();
        assert_eq!(wide.contents(), "中", "{route:?}");
        assert!(wide.is_wide(), "{route:?}");
        assert!(
            term.screen().cell(0, 39).unwrap().is_wide_continuation(),
            "{route:?}"
        );
        assert_eq!(term.screen().rows(0, 40).nth(1).unwrap(), "b", "{route:?}");
        assert_eq!(term.screen().cursor_position(), (1, 1), "{route:?}");
    }
}

#[test]
fn a_paint_keeps_pending_wrap_at_the_bottom_right_corner_without_scrolling() {
    let first = [b"\x1b[1;1H".as_slice(), BLOCK, b"\x1b[10;1H", &[b'a'; 40]].concat();
    let mut alone = vt100::Parser::new(10, 40, 0);
    alone.process(&first);
    assert_eq!(alone.screen().rows(0, 40).nth(9).unwrap(), "a".repeat(40));
    alone.process(b"b");
    assert_eq!(alone.screen().rows(0, 40).nth(8).unwrap(), "a".repeat(40));
    assert_eq!(alone.screen().rows(0, 40).nth(9).unwrap(), "b");

    for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
        let mut p = painter(route);
        let mut term = vt100::Parser::new(10, 40, 0);
        term.process(&p.feed(&first));
        // Before `b`, row 10 has the 40 `a`s and the screen has NOT scrolled.
        assert_eq!(
            term.screen().rows(0, 40).nth(9).unwrap(),
            "a".repeat(40),
            "{route:?}: restoring pending wrap at the bottom corner must not scroll"
        );
        term.process(&p.feed(b"b"));
        assert_eq!(
            term.screen().rows(0, 40).nth(8).unwrap(),
            "a".repeat(40),
            "{route:?}: `b` scrolls the filled bottom row up by one"
        );
        assert_eq!(
            term.screen().rows(0, 40).nth(9).unwrap(),
            "b",
            "{route:?}: `b` lands at column 1 of the bottom row"
        );
        assert_eq!(
            term.screen().cursor_position(),
            alone.screen().cursor_position(),
            "{route:?}"
        );
    }
}

#[test]
fn a_paint_keeps_pending_wrap_when_a_placeholder_card_covers_the_last_column() {
    // 20-column card placed at column 20 on a 40-column screen (cols 20..40).
    // Row 1's title reaches column 40 (free_cols ignores row 1 so the card
    // takes all 20 columns), leaving wrap pending on a cell the card covers.
    let (r, g, b) = (
        u8::try_from((FIRST_CARD >> 16) & 0xff).unwrap(),
        u8::try_from((FIRST_CARD >> 8) & 0xff).unwrap(),
        u8::try_from(FIRST_CARD & 0xff).unwrap(),
    );
    let mut p = painter(Route::KittyPlaceholders);
    let mut term = vt100::Parser::new(10, 40, 0);
    term.process(&p.feed(CARD_TO_THE_EDGE));
    let corner = term.screen().cell(0, 39).unwrap();
    assert!(
        corner.contents().starts_with(kitty::PLACEHOLDER),
        "placeholder cell at the card's right edge must stay intact, got {:?}",
        corner.contents()
    );
    assert_eq!(corner.fgcolor(), vt100::Color::Rgb(r, g, b));
    term.process(&p.feed(b"b"));
    assert_eq!(
        term.screen().cell(1, 0).unwrap().contents(),
        "b",
        "next character wraps to row 2, column 1"
    );
    assert_eq!(term.screen().cursor_position(), (1, 1));
}

/// A card whose first row's title ends at column 40, so the harness's wrap
/// is pending on a cell the card covers.
const CARD_TO_THE_EDGE: &[u8] =
    b"\x1b[2;21H[tile:a1b2c3 02/03]\x1b[3;21H[tile:a1b2c3 03/03]\x1b[1;21H[tile:a1b2c3 01/03]X";

#[test]
fn a_paint_prints_nothing_over_a_sixel_or_precut_picture_to_keep_a_pending_wrap() {
    // foot and WezTerm take a cell out of a sixel picture when text is
    // printed into it, and pre-cut runs on terminals the kitty protocol does
    // not bind to keep a picture under text: after the picture only control
    // sequences may follow, ending with the cursor put back at row 1, column
    // 40 and the paint's update closed.
    for route in [Route::Sixel, Route::KittyPrecut] {
        let mut p = painter(route);
        let out = p.feed(CARD_TO_THE_EDGE);
        let paint = added(CARD_TO_THE_EDGE, &out);
        let end = paint
            .windows(2)
            .rposition(|w| w == b"\x1b\\")
            .unwrap_or_else(|| panic!("{route:?}: no picture"));
        let tail = &paint[end + 2..];
        assert!(
            tail.ends_with(b"\x1b[1;40H\x1b[?2026l"),
            "{route:?}: {:?}",
            String::from_utf8_lossy(tail)
        );
        let mut printed = Vec::new();
        let mut rest = tail;
        while let Some((&first, after)) = rest.split_first() {
            if first == 0x1b && after.first() == Some(&b'[') {
                let len = after[1..]
                    .iter()
                    .position(|b| (0x40..=0x7e).contains(b))
                    .unwrap_or_else(|| panic!("{route:?}: unfinished CSI in {tail:?}"));
                rest = &after[len + 2..];
            } else {
                printed.push(first);
                rest = after;
            }
        }
        assert!(
            printed.is_empty(),
            "{route:?}: printed {:?} over the picture",
            String::from_utf8_lossy(&printed)
        );
    }
}

#[test]
fn a_paint_keeps_pending_wrap_inside_harness_sync_and_after_attribute_or_title_changes() {
    // xterm and kitty keep a pending wrap across SGR, the synchronized-output
    // and cursor-visibility modes, OSC strings and BEL, so `b` goes to column
    // 1 of the next row.
    for (before, after) in [
        (SYNC_ON, SYNC_OFF),
        (b"".as_slice(), b"\x1b[0m".as_slice()),
        (b"", b"\x1b]8;;\x1b\\"),
        (b"", b"\x1b[?25h"),
        (b"", b"\x07"),
    ] {
        let first = [
            before,
            b"\x1b[4;1H",
            BLOCK,
            b"\x1b[1;1H",
            &[b'a'; 40],
            after,
        ]
        .concat();
        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let mut term = vt100::Parser::new(10, 40, 0);
            let out = p.feed(&first);
            assert!(out.len() > first.len(), "{route:?} {after:?}: no paint");
            term.process(&out);
            term.process(&p.feed(b"b"));
            assert_eq!(
                term.screen().rows(0, 40).next().unwrap(),
                "a".repeat(40),
                "{route:?} {after:?}"
            );
            assert_eq!(
                term.screen().rows(0, 40).nth(1).unwrap(),
                "b",
                "{route:?} {after:?}"
            );
            assert_eq!(
                term.screen().cursor_position(),
                (1, 1),
                "{route:?} {after:?}"
            );
        }
    }
}

#[test]
fn a_paint_after_a_move_or_erase_that_cancelled_the_wrap_leaves_it_cancelled() {
    // 40 `a` fill row 2. In xterm and kitty each of these leaves the cursor
    // in the last column with no wrap pending, so `b` goes in that column:
    // LF, CUD and VPA to row 3, CUU to row 1, and an erase of the last cell
    // on row 2 itself. A saved cursor (DECSC) stays where it was saved.
    for (motion, row) in [
        (b"\n".as_slice(), 2),
        (b"\x1b[B", 2),
        (b"\x1b[3d", 2),
        (b"\x1b[A", 0),
        (b"\x1b[K", 1),
        (b"\x1b[2K", 1),
        (b"\x1b[1J", 1),
        (b"\x1b[X", 1),
    ] {
        let first = [
            b"\x1b[8;5H\x1b7\x1b[5;1H".as_slice(),
            BLOCK,
            b"\x1b[2;1H",
            &[b'a'; 40],
            motion,
        ]
        .concat();
        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let mut term = vt100::Parser::new(10, 40, 0);
            let out = p.feed(&first);
            assert!(out.len() > first.len(), "{route:?} {motion:?}: no paint");
            term.process(&out);
            term.process(&p.feed(b"b"));
            assert_eq!(
                term.screen().cell(row, 39).unwrap().contents(),
                "b",
                "{route:?} {motion:?}: `b` belongs in the last column"
            );
            assert_ne!(
                term.screen().cell(row + 1, 0).unwrap().contents(),
                "b",
                "{route:?} {motion:?}: nothing wraps to the next row"
            );
            term.process(&p.feed(b"\x1b8"));
            assert_eq!(
                term.screen().cursor_position(),
                (7, 4),
                "{route:?} {motion:?}"
            );
        }
    }
}

#[test]
fn a_paint_with_pending_wrap_keeps_backspace_and_carriage_return_in_step() {
    let first = [b"\x1b[4;1H".as_slice(), BLOCK, b"\x1b[1;1H", &[b'a'; 40]].concat();
    for followup in [b"\x08X".as_slice(), b"\rX".as_slice()] {
        let mut alone = vt100::Parser::new(10, 40, 0);
        alone.process(&first);
        alone.process(followup);
        let want_row0 = alone.screen().rows(0, 40).next().unwrap();
        let want_pos = alone.screen().cursor_position();

        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let mut term = vt100::Parser::new(10, 40, 0);
            term.process(&p.feed(&first));
            term.process(&p.feed(followup));
            assert_eq!(
                term.screen().rows(0, 40).next().unwrap(),
                want_row0,
                "{route:?} {followup:?}"
            );
            assert_eq!(
                term.screen().cursor_position(),
                want_pos,
                "{route:?} {followup:?}"
            );
        }
    }
}

#[test]
fn a_paint_with_pending_wrap_from_the_hostile_corpus_adds_no_sequence_of_its_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    for e in json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
    {
        // Fill to column 40 so pending-wrap restore exercises cell redraw.
        let chunk = format!(
            "\x1b[4;1H{}\x1b[1;1H{}{e}",
            String::from_utf8_lossy(BLOCK),
            "a".repeat(39)
        );
        for route in [Route::KittyPlaceholders, Route::KittyPrecut, Route::Sixel] {
            let mut p = painter(route);
            let out = p.feed(chunk.as_bytes());
            let paint = String::from_utf8_lossy(&added(chunk.as_bytes(), &out)).into_owned();
            assert!(
                !paint.contains("\u{1b}]") && !paint.contains('\u{7}') && !paint.contains('\u{9b}'),
                "{route:?} {e:?}"
            );
        }
    }
}

/// Number of typed rows `1..=typed` starting at `first_y` (column `col`) not
/// covered by any placed pre-cut strip in `strips`.
fn uncovered_precut_rows(
    strips: Option<&Vec<super::Strip>>,
    first_y: u16,
    col: u16,
    typed: u16,
) -> usize {
    (1..=typed)
        .filter(|&r| {
            let y = first_y + r - 1;
            !strips.is_some_and(|ss| {
                ss.iter().any(|s| {
                    s.col == col && y >= s.y && y <= s.y + (s.hi - s.lo) && s.lo + (y - s.y) == r
                })
            })
        })
        .count()
}

/// Replay of Event 4 from `rex-probe-result.txt` (Rex 55x99, Claude Code):
/// a 27-row card typed at screen row 48 above Claude Code's input rule at
/// row 49, scrolling up 19 times over 2,455 ms. No blank hole may last
/// longer than 300 ms, and the input rule stays intact throughout.
#[test]
#[allow(clippy::too_many_lines)] // One replay, with every check at each step.
fn precut_foot_of_screen_trace_never_shows_a_blank_hole_over_300ms() {
    let fake = Fake {
        cols: 51,
        rows: 27,
        frames: 10, // 8 entrance frames sent ahead, as in the trace
        ..Fake::default()
    };
    let mut p = Painter::new(55, 99, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_trace();
    let mut term = vt100::Parser::new(55, 99, 0);
    // Entrance frames reach the terminal ahead of the block.
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.tick(Duration::from_millis(100));
    // Fill the 55-row conversation and draw Claude Code's pinned input box
    // at rows 49..54 (row 49 = input rule, 50 = prompt, 51 = bottom rule).
    let rule = "\u{2500}".repeat(99);
    let mut init = String::new();
    for y in 0..49u16 {
        let _ = write!(init, "\x1b[{};1Hconversation line {y}", y + 1);
    }
    let _ = write!(
        init,
        "\x1b[50;1H{rule}\x1b[51;1H> ask\x1b[52;1H{rule}\x1b[53;1Hstatus\x1b[55;1Hmode"
    );
    term.process(&p.feed(init.as_bytes()));

    // Exact scroll-step timestamps (ms after first row at 151218.7) and
    // cumulative typed rows from `rex-probe-result.txt` lines 72-95.
    #[rustfmt::skip]
    let steps: &[(u64, u16)] = &[
        (0, 1), (100, 2), (251, 4), (404, 5), (554, 7), (648, 8), (800, 9),
        (955, 11), (1100, 13), (1250, 14), (1352, 15), (1504, 17), (1649, 18),
        (1800, 20), (1903, 21), (2054, 23), (2199, 24), (2350, 26), (2455, 27),
    ];
    let base = 200u64;
    let mut next_step = 0usize;
    let mut current_typed = 0u16;
    let mut blank_since: Option<u64> = None;
    let mut longest_blank = 0u64;
    // The test's own clock: each part asked is made by the next tick.
    for t in (base..=base + 3000).step_by(10) {
        let now = Duration::from_millis(t);
        if t % 50 == 0 {
            p.settle_cuts();
            term.process(&p.tick(now));
        }
        if next_step < steps.len() && t >= base + steps[next_step].0 {
            let typed = steps[next_step].1;
            next_step += 1;
            current_typed = typed;
            p.set_now(now);
            // Draw the typed rows ending at screen row 48 (rows 0..49 scroll),
            // keeping the pinned footer at rows 49..54.
            let first_y = 49u16.saturating_sub(typed);
            let mut chunk = String::from("\x1b[?2026h");
            for y in 0..first_y {
                let _ = write!(chunk, "\x1b[{};1H\x1b[2Kearlier {y}", y + 1);
            }
            for r in 1..=typed {
                let y = first_y + r - 1;
                let title = if r == 1 { " Daily visits" } else { "" };
                let _ = write!(
                    chunk,
                    "\x1b[{};1H\x1b[2K  [tile:a1b2c3 {r:02}/27]{title}",
                    y + 1
                );
            }
            let _ = write!(
                chunk,
                "\x1b[50;1H{rule}\x1b[51;1H> ask\x1b[52;1H{rule}\x1b[?2026l"
            );
            term.process(&p.feed(chunk.as_bytes()));
        }
        if current_typed == 0 {
            continue;
        }
        let first_y = 49u16.saturating_sub(current_typed);
        let uncovered = uncovered_precut_rows(p.strips.get("a1b2c3"), first_y, 2, current_typed);
        if uncovered == 0 {
            blank_since = None;
        } else {
            let since = *blank_since.get_or_insert(t);
            longest_blank = longest_blank.max(t - since);
        }
        // No token text or title leaks, and Claude's input rule at row 49 stays
        // intact and uncovered by any strip.
        let screen = term.screen().contents();
        assert!(!screen.contains("[tile"), "t={t}: token leaked: {screen}");
        assert!(
            !screen.contains("Daily visits"),
            "t={t}: title leaked: {screen}"
        );
        let row49 = term.screen().rows(0, 99).nth(49).unwrap();
        assert_eq!(row49, rule, "t={t}: input rule at row 49 was cut");
        if let Some(strips) = p.strips.get("a1b2c3") {
            for s in strips {
                assert!(
                    s.y + (s.hi - s.lo) < 49,
                    "t={t}: strip covered input rule at row 49: {s:?}"
                );
            }
        }
    }
    assert!(
        longest_blank <= 300,
        "blank hole lasted {longest_blank} ms (limit 300 ms)"
    );
    assert!(p.whole.contains("a1b2c3"));
    let strips = &p.strips["a1b2c3"];
    assert_eq!(strips.len(), 1, "merged into one whole strip: {strips:?}");
    assert_eq!((strips[0].lo, strips[0].hi, strips[0].frame), (1, 27, None));
}

/// Replay of Event 1 from `rex-video-v1/report.md` (55x202, Claude Code):
/// a 25-row card typed from screen row 26 above Claude Code's input rule at
/// row 50. The card shows immediately without blanking or covering row 50.
#[test]
fn precut_middle_of_screen_never_cuts_the_input_rule() {
    let fake = Fake {
        cols: 50,
        rows: 25,
        frames: 10,
        ..Fake::default()
    };
    let mut p = Painter::new(55, 202, Route::KittyPrecut, fake)
        .with_motion(None)
        .with_trace();
    let mut term = vt100::Parser::new(55, 202, 0);
    p.pictures.fresh = vec!["a1b2c3".into()];
    cut_ahead(&mut p, 50);
    let _ = p.tick(Duration::from_millis(100));
    let rule = "\u{2500}".repeat(202);
    let init =
        format!("\x1b[51;1H{rule}\x1b[52;1H> ask\x1b[53;1H{rule}\x1b[54;1Hstatus\x1b[55;1Hmode");
    term.process(&p.feed(init.as_bytes()));
    // Row 1 typed at screen row 26: 26 + 25 = 51 overlaps row 50 (input rule).
    p.set_now(Duration::from_millis(200));
    let first = b"\x1b[27;1H  [tile:a1b2c3 01/25] Animal visits";
    term.process(&p.feed(first));
    term.process(&cut_soon(&mut p));
    let strips = p.strips.get("a1b2c3").expect("card shows from row 1");
    assert_eq!((strips[0].y, strips[0].lo, strips[0].hi), (26, 1, 24));
    assert_eq!(
        term.screen().rows(0, 202).nth(50).unwrap(),
        rule,
        "input rule at row 50 stays intact on row 1"
    );
    // Rows 2..24 land in rows 27..49 without touching row 50.
    for r in 2..=24u16 {
        p.set_now(Duration::from_millis(200 + u64::from(r) * 80));
        let line = format!("\x1b[{};1H  [tile:a1b2c3 {r:02}/25]", 26 + r);
        term.process(&p.feed(line.as_bytes()));
        assert_eq!(
            term.screen().rows(0, 202).nth(50).unwrap(),
            rule,
            "row {r}: input rule at row 50 stays intact"
        );
    }
    // Row 25 scrolls the block up one row to rows 25..49: whole card in one strip.
    p.set_now(Duration::from_millis(2200));
    let mut final_chunk = String::from("\x1b[?2026h");
    for r in 1..=25u16 {
        let title = if r == 1 { " Animal visits" } else { "" };
        let _ = write!(
            final_chunk,
            "\x1b[{};1H\x1b[2K  [tile:a1b2c3 {r:02}/25]{title}",
            25 + r
        );
    }
    let _ = write!(final_chunk, "\x1b[51;1H{rule}\x1b[?2026l");
    term.process(&p.feed(final_chunk.as_bytes()));
    assert!(p.whole.contains("a1b2c3"));
    let strips = &p.strips["a1b2c3"];
    assert_eq!(strips.len(), 1);
    assert_eq!((strips[0].y, strips[0].lo, strips[0].hi), (25, 1, 25));
    assert_eq!(
        term.screen().rows(0, 202).nth(50).unwrap(),
        rule,
        "input rule at row 50 stays intact when whole"
    );
}

/// Ghostty / iTerm2 (`Route::KittyPlaceholders` without early placement):
/// a slow 25-row block (with a 400 ms gap after row 1, as recorded in
/// `OpenCode`, and 180 ms per later row) covers every typed row with placeholder
/// cells from row 1 so no typed row stands blank over 300 ms.
#[test]
fn placeholders_without_motion_never_shows_a_blank_hole_over_300ms() {
    let fake = Fake {
        cols: 50,
        rows: 25,
        ..Fake::default()
    };
    let mut p = Painter::new(40, 120, Route::KittyPlaceholders, fake);
    let mut term = vt100::Parser::new(40, 120, 0);
    let rule = "\u{2500}".repeat(120);
    let init = format!("\x1b[36;1H{rule}\x1b[37;1H> ask\x1b[38;1H{rule}");
    term.process(&p.feed(init.as_bytes()));

    let mut schedule: Vec<(u64, u16)> = Vec::with_capacity(25);
    schedule.push((0, 1));
    for r in 2..=25u16 {
        schedule.push((400 + u64::from(r - 2) * 180, r));
    }
    let end_t = schedule.last().unwrap().0 + 200;
    let mut next_step = 0usize;
    let mut current_typed = 0u16;
    let mut blank_since: Option<u64> = None;
    let mut longest_blank = 0u64;

    for t in (0..=end_t).step_by(10) {
        if next_step < schedule.len() && t >= schedule[next_step].0 {
            let r = schedule[next_step].1;
            next_step += 1;
            current_typed = r;
            p.set_now(Duration::from_millis(t));
            let first_y = 35u16.saturating_sub(r);
            let mut chunk = String::from("\x1b[?2026h");
            for row in 1..=r {
                let y = first_y + row - 1;
                let title = if row == 1 { " Weekly visits" } else { "" };
                let _ = write!(
                    chunk,
                    "\x1b[{};1H\x1b[2K  [tile:a1b2c3 {row:02}/25]{title}",
                    y + 1
                );
            }
            let _ = write!(chunk, "\x1b[36;1H{rule}\x1b[?2026l");
            term.process(&p.feed(chunk.as_bytes()));
        }
        if current_typed == 0 {
            continue;
        }
        let screen = term.screen().contents();
        assert!(!screen.contains("[tile"), "t={t}: token leaked");
        assert_eq!(
            term.screen().rows(0, 120).nth(35).unwrap(),
            rule,
            "t={t}: input rule intact"
        );
        let first_y = 35u16.saturating_sub(current_typed);
        let uncovered = (1..=current_typed)
            .filter(|&row| {
                let y = first_y + row - 1;
                !(2..52u16).all(|x| {
                    term.screen()
                        .cell(y, x)
                        .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
                })
            })
            .count();
        if uncovered == 0 {
            blank_since = None;
        } else {
            let since = *blank_since.get_or_insert(t);
            longest_blank = longest_blank.max(t - since);
        }
    }
    assert!(
        longest_blank <= 300,
        "Ghostty placeholder hole lasted {longest_blank} ms (limit 300 ms)"
    );
    assert!(p.whole.contains("a1b2c3"));
}

/// Narrowed pre-cut first-row width guard: a title containing a two-space gap
/// (or a delayed title tail or ellipsis) never cuts the card or drops its
/// entrance, while a panel border (`│`) after a two-space gap still bounds the
/// card; other routes never apply the pre-cut first-row width guard.
#[test]
fn precut_first_row_width_guard_keeps_panel_border_without_cutting_titles_or_other_routes() {
    for title in [
        " Animal  visits",
        "                   W3 during the outage",
        "                                  \u{2026}",
    ] {
        let fake = Fake {
            cols: 63,
            rows: 22,
            frames: 10,
            fresh: vec!["a1b2c3".into()],
            ..Fake::default()
        };
        let mut p = Painter::new(45, 140, Route::KittyPrecut, fake)
            .with_motion(None)
            .with_trace();
        cut_ahead(&mut p, 50);
        let _ = p.tick(Duration::from_millis(100));
        p.set_now(Duration::from_millis(200));
        let row1 = format!("\x1b[12;6H[tile:a1b2c3 01/22]{title}");
        let _ = p.feed(row1.as_bytes());
        let strips = p.strips.get("a1b2c3").expect("card placed");
        assert_eq!(
            strips[0].width, 63,
            "title {title:?} must not cut the card width"
        );
        let trace = p.take_trace();
        assert!(
            trace.iter().any(|l| l.contains("entrance starts")),
            "title {title:?}: entrance should start: {trace:?}"
        );
        assert!(
            !trace.iter().any(|l| l.contains("entrance dropped")),
            "title {title:?}: entrance must not drop: {trace:?}"
        );
    }
    // Pre-cut with both a two-space title AND a side-panel border: skips the
    // title text and still stops at the panel border.
    let fake = Fake {
        cols: 36,
        rows: 5,
        ..Fake::default()
    };
    let mut p = in_cache(Painter::new(20, 40, Route::KittyPrecut, fake), &["a1b2c3"]);
    let mut term = vt100::Parser::new(20, 40, 0);
    let row1 = "[tile:a1b2c3 01/05] Hi  there\x1b[31G\u{2502}";
    term.process(&p.feed(row1.as_bytes()));
    assert_eq!(p.strips["a1b2c3"][0].width, 30);
    assert!(
        term.screen().contents().contains('\u{2502}'),
        "panel border stays intact"
    );
    // Other routes (KittyPlaceholders with and without early placement) do not
    // apply the pre-cut first-row guard even when a box-drawing glyph appears
    // past two spaces on row 1.
    for motion in [false, true] {
        let fake = Fake {
            cols: 36,
            rows: 5,
            ..Fake::default()
        };
        let mut p = Painter::new(20, 40, Route::KittyPlaceholders, fake);
        if motion {
            p = p.with_motion(Some(GREY));
        }
        let mut term = vt100::Parser::new(20, 40, 0);
        let row1 = "[tile:a1b2c3 01/05] Sales  \u{2500}\u{2500} Q4";
        let out = p.feed(row1.as_bytes());
        term.process(&out);
        if motion {
            assert!(
                contains(&out, b"c=36,"),
                "early placement keeps full width 36"
            );
        } else {
            let count = (0..36u16)
                .filter(|&x| {
                    term.screen()
                        .cell(0, x)
                        .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
                })
                .count();
            assert_eq!(count, 36, "placeholder row 1 keeps full width 36");
        }
    }
}

/// A pre-cut block that starts exactly one row short of fitting on screen
/// (`lo + room == total`) still counts as having no room (`foot = true`), so
/// its untyped rows stop before a plain ASCII input box under it.
#[test]
fn precut_block_one_row_short_of_screen_keeps_ascii_input_box() {
    let fake = Fake {
        cols: 30,
        rows: 25,
        ..Fake::default()
    };
    let mut p = Painter::new(30, 60, Route::KittyPrecut, fake);
    let mut term = vt100::Parser::new(30, 60, 0);
    // Screen has 30 rows (0..29). Row 1 at y=6 leaves room=24 for a 25-row
    // card (1 + 24 == 25, one row short). ASCII input box at rows 25..29.
    let chunk =
        "\x1b[7;1H[tile:a1b2c3 01/25] Signups\x1b[26;1H+------+\x1b[27;1H| > ask\x1b[28;1H+------+";
    term.process(&p.feed(chunk.as_bytes()));
    term.process(&cut_soon(&mut p));
    let strips = p.strips.get("a1b2c3").expect("card shows from row 1");
    assert_eq!(
        (strips[0].y, strips[0].lo, strips[0].hi),
        (6, 1, 19),
        "stops above row 25 (+------+)"
    );
    let screen = term.screen().contents();
    assert!(screen.contains("+------+"), "ASCII border intact: {screen}");
    assert!(screen.contains("| > ask"), "ASCII prompt intact: {screen}");
}

/// Placeholders without early placement keep covering every visible typed row
/// when a block taller than the viewport scrolls its first rows off the top
/// before its last row arrives.
#[test]
fn placeholders_without_motion_follow_a_tall_block_scrolled_off_the_top() {
    let fake = Fake {
        cols: 30,
        rows: 30,
        ..Fake::default()
    };
    let mut p = Painter::new(20, 60, Route::KittyPlaceholders, fake);
    let mut term = vt100::Parser::new(20, 60, 0);
    let head = b"OpenCode  session tab bar\x1b[2;20r\x1b[2;1H";
    term.process(&p.feed(head));
    for row in 1..=29u16 {
        p.set_now(Duration::from_millis(u64::from(row) * 60));
        let line = format!("[tile:a1b2c3 {row:02}/30]\r\n");
        term.process(&p.feed(line.as_bytes()));
        assert!(!p.whole.contains("a1b2c3"));
        let visible = usize::from(row.min(18));
        let covered = (1..20u16)
            .filter(|&y| {
                term.screen()
                    .cell(y, 0)
                    .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
            })
            .count();
        assert!(
            covered >= visible,
            "row {row}: expected at least {visible} covered rows, got {covered}"
        );
    }
}

/// Placeholders without early placement keep covering every visible typed row
/// of a block whose first rows scrolled off the top when the terminal is
/// resized before its last row arrives (`OpenCode` resized mid-block): the
/// resize forgets what was placed, not that the block's first row was seen.
#[test]
fn placeholders_without_motion_keep_growing_after_resize_while_scrolled() {
    let fake = Fake {
        cols: 30,
        rows: 30,
        ..Fake::default()
    };
    let mut p = Painter::new(20, 60, Route::KittyPlaceholders, fake);
    let mut term = vt100::Parser::new(20, 60, 0);
    let head = b"OpenCode  session tab bar\x1b[2;20r\x1b[2;1H";
    term.process(&p.feed(head));
    let covered = |term: &vt100::Parser| {
        (1..20u16)
            .filter(|&y| {
                term.screen()
                    .cell(y, 0)
                    .is_some_and(|c| c.contents().contains('\u{10EEEE}'))
            })
            .count()
    };
    for row in 1..=29u16 {
        p.set_now(Duration::from_millis(u64::from(row) * 60));
        if row == 26 {
            term.process(&p.resize(20, 62));
            term.screen_mut().set_size(20, 62);
        }
        let line = format!("[tile:a1b2c3 {row:02}/30]\r\n");
        term.process(&p.feed(line.as_bytes()));
        assert!(!p.whole.contains("a1b2c3"));
        assert!(
            covered(&term) >= usize::from(row.min(18)),
            "row {row}: every visible typed row covered, got {}",
            covered(&term)
        );
    }
}

/// A whole card pushed up until only its last row (or down until only its
/// first) is left on screen still draws that row on every route, instead of
/// turning its token row blank.
#[test]
fn a_whole_card_with_one_visible_row_at_the_viewport_edge_stays_drawn() {
    for route in [Route::KittyPrecut, Route::KittyPlaceholders, Route::Sixel] {
        let fake = Fake {
            rows: 24,
            ..Fake::default()
        };
        let mut p = Painter::new(30, 60, route, fake);
        let mut term = vt100::Parser::new(30, 60, 0);
        let mut block = String::new();
        for r in 1..=24u16 {
            let _ = write!(block, "\x1b[{r};1H[tile:a1b2c3 {r:02}/24]");
        }
        term.process(&p.feed(block.as_bytes()));
        assert!(p.whole.contains("a1b2c3"), "{route:?}");
        let scroll = format!("\x1b[30;1H{}", "\n".repeat(23));
        term.process(&p.feed(scroll.as_bytes()));
        for ms in [100, 200] {
            term.process(&cut_by(&mut p, ms));
        }
        assert!(
            term.screen().contents().starts_with("[tile:a1b2c3 24/24]")
                || !term.screen().contents().contains("[tile:"),
            "{route:?}: no token shows beside the card"
        );
        match route {
            Route::KittyPrecut => {
                let strips = p.strips.get("a1b2c3").expect("last row still drawn");
                assert_eq!((strips[0].y, strips[0].lo, strips[0].hi), (0, 24, 24));
            }
            Route::KittyPlaceholders => assert!(
                term.screen()
                    .cell(0, 0)
                    .is_some_and(|c| c.contents().contains('\u{10EEEE}')),
                "last row still drawn"
            ),
            _ => {
                let copy = p.placed.get("a1b2c3").expect("last row still drawn").copy;
                assert_eq!((copy.y, copy.lo, copy.hi), (0, 24, 24));
            }
        }
    }
}

/// The other edge: a whole card pushed down until only its first row is
/// left on screen, above two rows the harness keeps, still draws that row on
/// every route instead of turning its token row blank.
#[test]
fn a_whole_card_with_only_its_first_row_left_on_screen_stays_drawn() {
    for route in [Route::KittyPrecut, Route::KittyPlaceholders, Route::Sixel] {
        let fake = Fake {
            rows: 24,
            ..Fake::default()
        };
        let mut p = Painter::new(30, 60, route, fake);
        let mut term = vt100::Parser::new(30, 60, 0);
        let mut block = String::new();
        for r in 1..=24u16 {
            let _ = write!(block, "\x1b[{r};1H[tile:a1b2c3 {r:02}/24]");
        }
        term.process(&p.feed(block.as_bytes()));
        assert!(p.whole.contains("a1b2c3"), "{route:?}");
        // Push the conversation (rows 1 to 28) down 27 rows: row 1 of the
        // block ends on screen row 27, the rest goes under the region.
        let push = format!("\x1b[1;28r\x1b[1;1H{}\x1b[r", "\x1bM".repeat(27));
        term.process(&p.feed(push.as_bytes()));
        for ms in [100, 200] {
            term.process(&cut_by(&mut p, ms));
        }
        assert!(
            !term.screen().contents().contains("[tile:"),
            "{route:?}: no token shows beside the card"
        );
        match route {
            Route::KittyPrecut => {
                let strips = p.strips.get("a1b2c3").expect("first row still drawn");
                assert_eq!((strips[0].y, strips[0].lo, strips[0].hi), (27, 1, 1));
            }
            Route::KittyPlaceholders => assert!(
                term.screen()
                    .cell(27, 0)
                    .is_some_and(|c| c.contents().contains('\u{10EEEE}')),
                "first row still drawn"
            ),
            _ => {
                let copy = p.placed.get("a1b2c3").expect("first row still drawn").copy;
                assert_eq!((copy.y, copy.lo, copy.hi), (27, 1, 1));
            }
        }
    }
}

/// On the sixel route (`foot`, Windows Terminal) a slow 25-row block typed at
/// the foot above a harness footer (400 ms after row 1, 180 ms per later row)
/// shows its typed rows from row 1: main kept every typed row blank until the
/// last arrived, a hole of over four seconds. No picture reaches the screen's
/// last row, and no token or footer row is touched.
#[test]
fn sixel_foot_of_screen_never_shows_a_blank_hole_over_300ms() {
    let fake = Fake {
        cols: 50,
        rows: 25,
        ..Fake::default()
    };
    let mut p = Painter::new(40, 120, Route::Sixel, fake);
    let mut term = vt100::Parser::new(40, 120, 0);
    let rule = "\u{2500}".repeat(120);
    let init = format!("\x1b[36;1H{rule}\x1b[37;1H> ask\x1b[38;1H{rule}");
    term.process(&p.feed(init.as_bytes()));

    let mut schedule: Vec<(u64, u16)> = vec![(0, 1)];
    for r in 2..=25u16 {
        schedule.push((400 + u64::from(r - 2) * 180, r));
    }
    let end_t = schedule.last().unwrap().0 + 200;
    let mut next_step = 0usize;
    let mut typed = 0u16;
    let mut blank_since: Option<u64> = None;
    let mut longest_blank = 0u64;
    let mut sixels = 0usize;

    for t in (0..=end_t).step_by(10) {
        if next_step < schedule.len() && t >= schedule[next_step].0 {
            typed = schedule[next_step].1;
            next_step += 1;
            p.set_now(Duration::from_millis(t));
            let first_y = 35 - typed;
            let mut chunk = String::from("\x1b[?2026h");
            for row in 1..=typed {
                let title = if row == 1 { " Weekly visits" } else { "" };
                let _ = write!(
                    chunk,
                    "\x1b[{};1H\x1b[2K  [tile:a1b2c3 {row:02}/25]{title}",
                    first_y + row
                );
            }
            let _ = write!(chunk, "\x1b[36;1H{rule}\x1b[?2026l");
            let out = p.feed(chunk.as_bytes());
            if contains(&out, b"\x1bP0;1;0q") {
                sixels += 1;
            }
            term.process(&out);
        }
        if typed == 0 {
            continue;
        }
        assert!(!term.screen().contents().contains("[tile"), "t={t}: token");
        let screen: Vec<String> = term.screen().rows(0, 120).collect();
        assert_eq!(screen[35], rule, "t={t}: input rule intact");
        assert_eq!(screen[36], "> ask", "t={t}: input line intact");
        assert_eq!(screen[37], rule, "t={t}: lower rule intact");
        assert_eq!(screen[39], "", "t={t}: last row untouched");
        let first_y = 35 - typed;
        let covers = |y: u16| {
            p.placed
                .get("a1b2c3")
                .map(|p| p.copy)
                .is_some_and(|c| c.y + (c.hi - c.lo) < 39 && y >= c.y && y <= c.y + (c.hi - c.lo))
        };
        let uncovered = (first_y..35).filter(|&y| !covers(y)).count();
        if uncovered == 0 {
            blank_since = None;
        } else {
            let since = *blank_since.get_or_insert(t);
            longest_blank = longest_blank.max(t - since);
        }
    }
    assert!(
        longest_blank <= 300,
        "sixel hole lasted {longest_blank} ms (limit 300 ms)"
    );
    assert!(sixels >= 25, "a sixel each row: {sixels}");
    assert!(p.whole.contains("a1b2c3"));
}

/// A sixel block typed at the very foot of a screen with no footer below it
/// never draws a picture onto the screen's last row (which would scroll it),
/// and any token row sitting on the last row stays blanked until it scrolls up.
#[test]
fn sixel_at_the_foot_with_no_footer_never_reaches_the_last_row() {
    let fake = Fake {
        cols: 30,
        rows: 12,
        ..Fake::default()
    };
    let mut p = Painter::new(10, 60, Route::Sixel, fake);
    let mut term = vt100::Parser::new(10, 60, 0);
    for typed in 1..=12u16 {
        let mut chunk = String::from("\x1b[?2026h\x1b[2J");
        let lo = typed.saturating_sub(9).max(1);
        let first_y = 10 - (typed - lo + 1);
        for row in lo..=typed {
            let y = first_y + (row - lo);
            let title = if row == 1 { " Weekly visits" } else { "" };
            let _ = write!(chunk, "\x1b[{};1H[tile:a1b2c3 {row:02}/12]{title}", y + 1);
        }
        chunk.push_str("\x1b[?2026l");
        let out = p.feed(chunk.as_bytes());
        term.process(&out);
        assert!(
            !term.screen().contents().contains("[tile"),
            "typed {typed}: last-row token must stay blanked"
        );
        if typed == 1 {
            assert!(
                p.placed.is_empty(),
                "typed 1 on last row: no sixel placed on row 9"
            );
        } else {
            let c = p.placed.get("a1b2c3").expect("rows above row 9 drawn").copy;
            assert!(
                c.y + (c.hi - c.lo) < 9,
                "typed {typed}: sixel reached last row 9: {c:?}"
            );
        }
    }
    assert!(p.whole.contains("a1b2c3"));
}

/// A folded preview (`… +N lines` directly under the block's typed rows) is
/// never drawn by `growing_typed` on the placeholder or sixel routes.
#[test]
fn growing_typed_does_not_draw_a_folded_preview() {
    for route in [Route::KittyPlaceholders, Route::Sixel] {
        let fake = Fake {
            cols: 30,
            rows: 10,
            ..Fake::default()
        };
        let mut p = Painter::new(10, 60, route, fake);
        let mut term = vt100::Parser::new(10, 60, 0);
        let chunk =
            "[tile:a1b2c3 01/10] Weekly visits\r\n[tile:a1b2c3 02/10]\r\n\u{2026} +8 lines\r\n";
        let out = p.feed(chunk.as_bytes());
        term.process(&out);
        assert!(
            p.placed.is_empty(),
            "{route:?}: folded preview must not be placed"
        );
        assert!(
            !contains(&out, b"\x1b_G") && !contains(&out, b"\x1bP"),
            "{route:?}: folded preview must emit no image command"
        );
        assert!(
            !term.screen().contents().contains('\u{10EEEE}'),
            "{route:?}: folded preview must emit no placeholder cell"
        );
    }
}

/// A whole card whose only visible edge row has a fold line (`… +N lines`)
/// directly under it is not drawn on any route.
#[test]
fn a_whole_card_with_a_fold_under_its_only_visible_row_is_not_drawn() {
    for route in [Route::KittyPrecut, Route::KittyPlaceholders, Route::Sixel] {
        let fake = Fake {
            cols: 30,
            rows: 4,
            ..Fake::default()
        };
        let mut p = Painter::new(10, 60, route, fake);
        let whole = "[tile:a1b2c3 01/04] Weekly visits\r\n[tile:a1b2c3 02/04]\r\n[tile:a1b2c3 03/04]\r\n[tile:a1b2c3 04/04]\r\n";
        let _ = p.feed(whole.as_bytes());
        assert!(p.whole.contains("a1b2c3"), "{route:?}: card is whole");
        for lone in [
            "\x1b[2J\x1b[1;1H[tile:a1b2c3 01/04] Weekly visits\r\n\u{2026} +3 lines\r\n",
            "\x1b[2J\x1b[1;1H[tile:a1b2c3 04/04]\r\n\u{2026} +3 lines\r\n",
        ] {
            let _ = p.feed(lone.as_bytes());
            assert!(
                p.strips.is_empty() && p.placed.is_empty(),
                "{route:?}: folded lone edge row must not be drawn: {lone:?}"
            );
        }
    }
}

/// A pre-cut card that started with room above a floating footer keeps all its
/// rows as the floating footer is pushed into the last two rows of the screen.
#[test]
fn precut_whole_card_above_floating_footer_stays_whole_when_footer_reaches_foot() {
    let fake = Fake {
        cols: 50,
        rows: 27,
        ..Fake::default()
    };
    let mut p = in_cache(Painter::new(55, 100, Route::KittyPrecut, fake), &["a1b2c3"]);
    let mut term = vt100::Parser::new(55, 100, 0);
    let rule = "\u{2500}".repeat(100);
    for typed in 1..=26u16 {
        p.set_now(Duration::from_millis(200 + u64::from(typed) * 100));
        let mut chunk = String::from("\x1b[?2026h\x1b[2J");
        for r in 1..=typed {
            let y = 25 + r - 1;
            let title = if r == 1 { " Weekly signups" } else { "" };
            let _ = write!(chunk, "\x1b[{};1H  [tile:a1b2c3 {r:02}/27]{title}", y + 1);
        }
        // Floating footer sits directly under the typed rows and reaches rows
        // 51..53 (within 2 rows of the foot) once row 26 is typed.
        let fy = 25 + typed;
        let _ = write!(
            chunk,
            "\x1b[{};1H{rule}\x1b[{};1H> \x1b[{};1H{rule}\x1b[?2026l",
            fy + 1,
            fy + 2,
            fy + 3
        );
        term.process(&p.feed(chunk.as_bytes()));
        let strips = p.strips.get("a1b2c3").expect("card placed");
        let last = strips.last().unwrap();
        assert_eq!(
            (strips[0].lo, last.hi),
            (1, 27),
            "typed {typed}: card stayed all 27 rows when floating footer reached row {fy}"
        );
    }
}

/// Pi near the top of a tall screen draws its editor right under the typed
/// row with blank rows below it: that floating editor is not a pinned footer,
/// so the whole card still shows from the first row (ADR-044).
#[test]
fn precut_pi_floating_editor_at_top_still_shows_whole_card_from_row_one() {
    let fake = Fake {
        cols: 50,
        rows: 25,
        ..Fake::default()
    };
    let mut p = in_cache(Painter::new(55, 100, Route::KittyPrecut, fake), &["a1b2c3"]);
    let rule = "\u{2500}".repeat(100);
    let chunk = format!(
        "```tiles\r\n  [tile:a1b2c3 01/25] Weekly signups\r\n```\r\n{rule}\r\n> \r\n{rule}"
    );
    let _ = p.feed(chunk.as_bytes());
    let strips = p.strips.get("a1b2c3").expect("card shows from row 1");
    assert_eq!(
        (strips[0].y, strips[0].lo, strips[0].hi),
        (1, 1, 25),
        "floating editor with blank rows below it does not cut the card"
    );
}

/// Claude Code's input box (rule, prompt, rule, status line) counts as a
/// pinned footer only once the screen is full, with at most two blank rows
/// below it: a card with room above it stops before the rule and leaves it on
/// screen (ADR-145). In a short session the box floats under the reply with
/// blank rows below it, and the card covers it whole from its first row like
/// any floating editor (ADR-044).
#[test]
fn precut_claude_input_rule_is_pinned_on_a_full_screen_and_covered_while_floating() {
    let fake = || Fake {
        cols: 50,
        rows: 25,
        ..Fake::default()
    };
    let rule = "\u{2500}".repeat(100);

    // Full screen: earlier lines down to the token at row 10, the input box
    // at rows 34..37, and two blank rows below it.
    let mut p = Painter::new(40, 100, Route::KittyPrecut, fake());
    let mut term = vt100::Parser::new(40, 100, 0);
    let mut chunk = String::new();
    for y in 0..10u16 {
        let _ = write!(chunk, "\x1b[{};1Hearlier {y}", y + 1);
    }
    let _ = write!(
        chunk,
        "\x1b[11;1H  [tile:a1b2c3 01/25] Weekly signups\
         \x1b[35;1H{rule}\x1b[36;1H> ask\x1b[37;1H{rule}\x1b[38;1H? for shortcuts"
    );
    term.process(&p.feed(chunk.as_bytes()));
    term.process(&cut_soon(&mut p));
    let strips = p.strips.get("a1b2c3").expect("card shows from row 1");
    assert_eq!(
        (strips[0].y, strips[0].lo, strips[0].hi),
        (10, 1, 24),
        "pinned input rule at row 34 bounds the card"
    );
    let screen: Vec<String> = term.screen().rows(0, 100).collect();
    assert_eq!(screen[34], rule, "pinned input rule stays on screen");
    assert_eq!(screen[35], "> ask", "pinned prompt stays on screen");

    // Short session: the input box sits right under the token, with 34 blank
    // rows below it.
    let mut p = Painter::new(40, 100, Route::KittyPrecut, fake());
    let mut term = vt100::Parser::new(40, 100, 0);
    let chunk = format!(
        "\x1b[1;1Hearlier\x1b[2;1H  [tile:a1b2c3 01/25] Weekly signups\
         \x1b[3;1H{rule}\x1b[4;1H> ask\x1b[5;1H{rule}\x1b[6;1H? for shortcuts"
    );
    term.process(&p.feed(chunk.as_bytes()));
    term.process(&cut_soon(&mut p));
    let strips = p.strips.get("a1b2c3").expect("card shows from row 1");
    assert_eq!(
        (strips[0].y, strips[0].lo, strips[0].hi),
        (1, 1, 25),
        "floating input box with blank rows below it is covered by the whole card"
    );
    let screen: Vec<String> = term.screen().rows(0, 100).collect();
    assert_ne!(
        screen[2], rule,
        "floating input rule is blanked under the card"
    );
    assert!(
        !screen[3].contains("> ask"),
        "floating prompt is blanked under the card: {:?}",
        screen[3]
    );
}

/// `OpenCode`'s screen, 31 rows by 100, as it draws it in one synchronized
/// update while the model types a 17-row block a row at a time: its
/// conversation scrolled to its foot on rows 0 to 22 in its own background,
/// a blank row, the input box on rows 24 to 27 with its left border `┃` two
/// columns left of the text, its `╹▀▀▀` edge on row 28 and its hints on row
/// 29. `earlier` lines come before the reply, `under` is what shows under
/// the block, and `panel` gives the box a background of its own; without
/// one, as under a theme whose panels take the conversation's colour, only
/// its left border marks the box.
fn opencode_screen(earlier: usize, typed: u16, under: Under, panel: bool) -> Vec<u8> {
    let conv = "\x1b[48;2;10;10;10m";
    let boxed = if panel { "\x1b[48;2;30;30;30m" } else { conv };
    let mut lines: Vec<String> = (0..earlier).map(|i| format!("    earlier {i}")).collect();
    lines.push("    Here is the chart.".to_string());
    lines.push(String::new());
    for row in 1..=typed {
        lines.push(format!("    [tile:a1b2c3 {row:02}/{OPENCODE_ROWS:02}]"));
    }
    if under != Under::Nothing {
        lines.push(String::new());
    }
    if under == Under::Status {
        lines.push("    \u{25a3}  Build \u{b7} scripted".to_string());
    }
    let start = lines.len().saturating_sub(23);
    let mut s = SYNC_ON.iter().map(|b| char::from(*b)).collect::<String>();
    for y in 0..23 {
        let text = lines.get(start + y).map_or("", String::as_str);
        let _ = write!(s, "\x1b[{};1H{conv}\x1b[2K{text}", y + 1);
    }
    let _ = write!(s, "\x1b[24;1H{conv}\x1b[2K");
    for y in 24..28 {
        let text = if y == 27 {
            "  Build \u{b7} scripted"
        } else {
            ""
        };
        let _ = write!(
            s,
            "\x1b[{};1H{conv}\x1b[2K  {boxed}\u{2503}\x1b[K{text}",
            y + 1
        );
    }
    let _ = write!(
        s,
        "\x1b[29;1H{conv}\x1b[2K  \u{2579}{}\x1b[30;1H{conv}\x1b[2K   esc interrupt\
         \x1b[31;1H{conv}\x1b[2K\x1b[?2026l",
        "\u{2580}".repeat(90)
    );
    s.into_bytes()
}

/// What [`opencode_screen`] shows under the block on the conversation's
/// last rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Under {
    /// The message's `▣ Build` line under a blank row, as `OpenCode` types.
    Status,
    /// A blank row.
    Blank,
    /// Nothing: the block's last typed row is the conversation's last row,
    /// two rows over the input box, as when the wheel holds the view there.
    Nothing,
}

/// Rows in [`opencode_screen`]'s card.
const OPENCODE_ROWS: u16 = 17;

/// [`opencode_screen`]'s input box's first row.
const OPENCODE_BOX: u16 = 24;

/// Each route a card can reach past its typed rows on, or follow them on:
/// pre-cut (Warp, Rex), kitty's early placement, placeholders without it
/// (Ghostty, `iTerm2`) and sixel.
const OPENCODE_ROUTES: [(&str, Route, bool); 4] = [
    ("pre-cut", Route::KittyPrecut, true),
    ("kitty", Route::KittyPlaceholders, true),
    ("placeholders", Route::KittyPlaceholders, false),
    ("sixel", Route::Sixel, false),
];

/// The screen rows card `a1b2c3` is drawn over now, first and last, on
/// `route`: its pre-cut strips, its early placement, or its placeholders or
/// sixel.
fn opencode_drawn(p: &Painter<Fake>, route: Route) -> Option<(u16, u16)> {
    let id = "a1b2c3";
    let placed = || {
        p.placed
            .get(id)
            .map(|p| (p.copy.y, p.copy.y + (p.copy.hi - p.copy.lo)))
    };
    match route {
        Route::KittyPrecut => p.strips.get(id).and_then(|s| {
            let last = s.last()?;
            Some((s.first()?.y, last.y + (last.hi - last.lo)))
        }),
        _ if p.motion => p
            .early
            .get(id)
            .map(|e| (e.at.row, e.at.row + e.at.rows - 1))
            .or_else(placed),
        _ => placed(),
    }
}

/// A moment of [`opencode_typed`]: its time in ms, the screen rows the
/// block's typed tokens show on, the rows the card is drawn over, and
/// whether a part of the card may still be being cut: on pre-cut, a moment
/// right after a feed, whose rows go up at the next tick once cut.
type Moment = (u64, std::ops::RangeInclusive<u16>, Option<(u16, u16)>, bool);

/// Types [`opencode_screen`]'s block a row each 209 ms, as `OpenCode` did in
/// the trial of ADR-160, with the 50 ms ticks between, through a painter on
/// `route`, and gives each moment's time in ms, the screen rows the block's
/// typed tokens show on, the rows the card is drawn over, and whether a
/// part may still be being cut. On pre-cut each part asked for is made
/// before the next tick.
fn opencode_typed(
    route: Route,
    motion: bool,
    (earlier, under, panel): (usize, Under, bool),
) -> Vec<Moment> {
    let fake = Fake {
        cols: 63,
        rows: OPENCODE_ROWS,
        frames: 8,
        ..Fake::default()
    };
    let mut p = Painter::new(31, 100, route, fake);
    if motion {
        p = p.with_motion(Some((10, 10, 10)));
    }
    let _ = p.feed(&opencode_screen(earlier, 0, under, panel));
    let mut seen = Vec::new();
    let mut look = |p: &Painter<Fake>, t: u64, cutting: bool| {
        let screen = p.parser.screen();
        let rows: Vec<u16> = (0..31u16)
            .filter(|y| {
                screen
                    .contents_between(*y, 0, *y, 100)
                    .contains("[tile:a1b2c3")
            })
            .collect();
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            seen.push((t, *first..=*last, opencode_drawn(p, route), cutting));
        }
    };
    let mut tick = 50;
    for typed in 1..=OPENCODE_ROWS {
        let t = u64::from(typed) * 209;
        while tick < t {
            let _ = p.tick(Duration::from_millis(tick));
            look(&p, tick, false);
            tick += 50;
        }
        p.set_now(Duration::from_millis(t));
        let _ = p.feed(&opencode_screen(earlier, typed, under, panel));
        look(&p, t, route == Route::KittyPrecut);
        p.settle_cuts();
    }
    seen
}

/// The `OpenCode` screens ADR-160's trial could have shown: a full and a
/// short conversation (the block typed at the foot, or with room for the
/// whole card), each of [`Under`] under the block, and the input box with
/// and without a background of its own.
fn opencode_cases() -> Vec<(usize, Under, bool)> {
    let mut cases = Vec::new();
    for earlier in [30, 8, 12] {
        for under in [Under::Status, Under::Blank, Under::Nothing] {
            for panel in [true, false] {
                cases.push((earlier, under, panel));
            }
        }
    }
    cases
}

#[test]
fn opencode_card_lands_above_its_input_box_from_its_first_frame() {
    // ADR-145: a card stops above a pinned footer. In ADR-160's trial the
    // card's first frames drew over OpenCode's input box for 0.23 s, then
    // vanished for 0.37 s and drew again above it.
    for (name, route, motion) in OPENCODE_ROUTES {
        for case in opencode_cases() {
            let seen = opencode_typed(route, motion, case);
            // On pre-cut a part of the card goes up at the first tick once
            // cut, so its first frame is the first tick's.
            let (t, typed, drawn, _) = seen
                .iter()
                .find(|m| !m.3)
                .cloned()
                .expect("the block shows");
            assert!(
                drawn.is_some(),
                "{name} {case:?}: nothing drawn at the first frame ({t} ms, rows {typed:?})"
            );
            for (t, typed, drawn, _) in seen {
                if let Some((top, last)) = drawn {
                    assert!(
                        last < OPENCODE_BOX,
                        "{name} {case:?}: at {t} ms the card on rows {top} to {last} covers \
                         the input box from row {OPENCODE_BOX} (typed rows {typed:?})"
                    );
                }
            }
        }
    }
}

#[test]
fn opencode_card_never_leaves_a_typed_row_blank_once_it_shows() {
    // From the card's first frame to its last row, every typed row of its
    // block is under the card at every paint and tick: no blank gap while
    // the card moves above the input box. On pre-cut a row typed may stand
    // blank until the tick after it, while its part of the card is cut.
    for (name, route, motion) in OPENCODE_ROUTES {
        for case in opencode_cases() {
            for (t, typed, drawn, cutting) in opencode_typed(route, motion, case) {
                if cutting {
                    continue;
                }
                let Some((top, last)) = drawn else {
                    panic!("{name} {case:?}: at {t} ms typed rows {typed:?} stand blank");
                };
                assert!(
                    top <= *typed.start() && *typed.end() <= last,
                    "{name} {case:?}: at {t} ms the card on rows {top} to {last} leaves \
                     part of typed rows {typed:?} blank"
                );
            }
        }
    }
}

/// The composed screen against main's painter, over the same card cache:
/// the engine frame each shows at each moment, read back from their bytes,
/// is the same (ADR-030).
#[cfg(feature = "compose")]
mod composed {
    use std::collections::HashMap;
    use std::time::Duration;

    use tiles_term::compose::facts::Facts;
    use tiles_term::compose::pipe::Pipe;
    use tiles_term::compose::route::Sink;
    use tiles_term::compose::sink;
    use tiles_term::detect::Route;
    use tiles_term::{b64, kitty};

    use super::{BLOCK, Fake, GREY, PNG, Painter, half};
    use crate::wrap::compose::art::Cards;

    const SETTLED: u16 = u16::MAX;
    const ROWS: u16 = 10;
    const COLS: u16 = 40;

    /// A terminal as the bytes say: which engine frame each picture is, and
    /// which shows.
    struct Reader {
        payloads: HashMap<String, u16>,
        frames: HashMap<u32, Vec<u16>>,
        current: HashMap<u32, usize>,
        placed: Option<u32>,
        screen: vt100::Parser,
    }

    impl Reader {
        fn new() -> Self {
            let mut payloads = HashMap::new();
            payloads.insert(b64::encode(PNG), SETTLED);
            payloads.insert(b64::encode(&half(3)), SETTLED);
            for first in 0..4 {
                for count in 0..4 {
                    let band = format!("band {first} {count}");
                    payloads.insert(b64::encode(band.as_bytes()), SETTLED);
                }
            }
            for n in 0..64 {
                payloads.insert(b64::encode(format!("frame {n}").as_bytes()), n);
                for first in 0..4 {
                    for count in 0..4 {
                        let band = format!("frame {n} band {first} {count}");
                        payloads.insert(b64::encode(band.as_bytes()), n);
                    }
                }
            }
            Self {
                payloads,
                frames: HashMap::new(),
                current: HashMap::new(),
                placed: None,
                screen: vt100::Parser::new(ROWS, COLS, 0),
            }
        }

        fn read(&mut self, bytes: &[u8]) {
            self.screen.process(bytes);
            let text = String::from_utf8_lossy(bytes);
            for command in text.split("\x1b_G").skip(1) {
                let Some(command) = command.split("\x1b\\").next() else {
                    continue;
                };
                let (keys, payload) = command.split_once(';').unwrap_or((command, ""));
                let key = |k: &str| {
                    keys.split(',')
                        .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
                };
                let Some(id) = key("i").and_then(|v| v.parse::<u32>().ok()) else {
                    continue;
                };
                let virtual_ = key("U") == Some("1");
                let drawn = self.payloads.get(payload).copied();
                match key("a") {
                    Some(a @ ("t" | "T")) => {
                        if let Some(d) = drawn {
                            self.frames.insert(id, vec![d]);
                            self.current.insert(id, 1);
                        }
                        if a == "T" && !virtual_ {
                            self.placed = Some(id);
                        }
                    }
                    Some("f") => {
                        if let Some(d) = drawn {
                            self.frames.entry(id).or_default().push(d);
                        }
                    }
                    Some("a") => {
                        if let Some(c) = key("c").and_then(|v| v.parse::<usize>().ok()) {
                            self.current.insert(id, c);
                        }
                    }
                    Some("p") if !virtual_ => self.placed = Some(id),
                    Some("d") if self.placed == Some(id) => self.placed = None,
                    _ => {}
                }
            }
        }

        fn of(&self, id: u32) -> Option<u16> {
            let at = self.current.get(&id).copied().unwrap_or(1);
            self.frames.get(&id)?.get(at.checked_sub(1)?).copied()
        }

        /// The frame on top: a picture placed at the cells, else the one the
        /// placeholder cells name.
        fn shown(&self) -> Option<u16> {
            if let Some(shown) = self.placed.and_then(|id| self.of(id)) {
                return Some(shown);
            }
            let screen = self.screen.screen();
            (0..ROWS)
                .flat_map(|y| (0..COLS).map(move |x| (y, x)))
                .filter_map(|(y, x)| screen.cell(y, x))
                .filter(|c| c.contents().contains(kitty::PLACEHOLDER))
                .find_map(|c| match c.fgcolor() {
                    vt100::Color::Rgb(r, g, b) => self.of(u32::from_be_bytes([0, r, g, b])),
                    _ => None,
                })
        }

        /// Records the frame shown at `t` if it changed.
        fn note(&self, seen: &mut Vec<(u64, u16)>, last: &mut Option<u16>, t: u64) {
            let shown = self.shown();
            if shown != *last
                && let Some(step) = shown
            {
                seen.push((t, step));
            }
            *last = shown;
        }
    }

    fn fake(frames: u16) -> Fake {
        Fake {
            frames,
            fresh: vec!["a1b2c3".into()],
            ..Fake::default()
        }
    }

    /// Times from the first showing.
    fn from_first(seen: Vec<(u64, u16)>) -> Vec<(u64, u16)> {
        let t0 = seen.first().map_or(0, |s| s.0);
        seen.into_iter().map(|(t, f)| (t - t0, f)).collect()
    }

    /// The block as a composed run asks for it: bare tokens.
    const BARE: &[u8] = b"[tile:a1b2c3 01/03]\r\n[tile:a1b2c3 02/03]\r\n[tile:a1b2c3 03/03]\r\n";

    /// Main's painter on `route`: the card sent ahead at 50 ms, its block
    /// typed whole at once, a tick every millisecond for a second. On the
    /// pre-cut route the card's frames are cut ahead before the block is
    /// typed, as a card in the cache a while before its block is; one
    /// typed sooner shows settled (ADR-161).
    fn mains(route: Route, frames: u16, block: &[u8]) -> Vec<(u64, u16)> {
        let mut p = Painter::new(ROWS, COLS, route, fake(frames)).with_motion(Some(GREY));
        let mut reader = Reader::new();
        reader.read(&p.tick(Duration::from_millis(50)));
        p.settle_cuts();
        reader.read(&p.tick(Duration::from_millis(50)));
        reader.read(&p.feed(block));
        let (mut seen, mut last) = (Vec::new(), None);
        reader.note(&mut seen, &mut last, 50);
        for t in 51..1050 {
            reader.read(&p.tick(Duration::from_millis(t)));
            reader.note(&mut seen, &mut last, t);
        }
        from_first(seen)
    }

    /// The composed screen with `which` on a terminal of `facts`, set up as
    /// `tiles run` does, the same steps.
    fn composed(which: Sink, facts: &Facts, frames: u16, block: &[u8]) -> Vec<(u64, u16)> {
        composed_board(which, facts, (frames, frames), block)
    }

    /// [`composed`] of a card of `own` frames in a session whose one card
    /// has `session`'s: a dashboard's entrance is longer, its cards
    /// staggered.
    fn composed_board(
        which: Sink,
        facts: &Facts,
        (session, own): (u16, u16),
        block: &[u8],
    ) -> Vec<(u64, u16)> {
        let none = std::env::temp_dir().join("tiles-entrance-no-cache");
        let mut deck = Cards::new(fake(own), &none, 0);
        let count = u8::try_from(session).unwrap();
        let sink = sink::make_for(which, count, 0, facts);
        let (entrance, steps) = sink::entrance(sink.as_ref(), Some((session, 50)));
        let mut pipe = Pipe::new((ROWS, COLS), facts.clone(), sink, None);
        pipe.scene.entrance(entrance, steps);
        let mut reader = Reader::new();
        reader.read(&pipe.enter());
        reader.read(&pipe.frame(&mut deck, Duration::from_millis(50)));
        pipe.feed(block, Duration::from_millis(50));
        let (mut seen, mut last) = (Vec::new(), None);
        for t in 50..1050 {
            let now = Duration::from_millis(t);
            if pipe.due().is_some_and(|d| d <= now) {
                reader.read(&pipe.frame(&mut deck, now));
                reader.note(&mut seen, &mut last, t);
            }
            while let Some(picture) = pipe.upload() {
                reader.read(&picture);
            }
        }
        from_first(seen)
    }

    fn version(v: &str) -> Facts {
        Facts {
            version: Some(v.to_string()),
            ..Facts::default()
        }
    }

    #[test]
    fn the_composed_screen_plays_the_frames_mains_painter_plays() {
        for (frames, block) in [(10, BARE), (4, BARE), (10, BLOCK), (4, BLOCK)] {
            let kitty = mains(Route::KittyPlaceholders, frames, block);
            let precut = mains(Route::KittyPrecut, frames, block);
            assert_eq!(kitty.len(), usize::from(frames) - 1, "{kitty:?}");
            assert_eq!(kitty.last(), Some(&((u64::from(frames) - 2) * 50, SETTLED)));
            assert_eq!(precut, kitty, "main's two routes agree");
            let terminals = [
                ("kitty", Sink::PlaceholderKitty, version("kitty(0.51.1)")),
                ("Ghostty", Sink::PlaceholderSteps, version("ghostty 1.2.0")),
                ("iTerm2", Sink::PlaceholderSteps, version("iTerm2 3.5.0")),
                ("Warp", Sink::Precut, Facts::default()),
            ];
            for (name, which, facts) in terminals {
                assert_eq!(
                    composed(which, &facts, frames, block),
                    kitty,
                    "{name}, {frames} frames, {}",
                    String::from_utf8_lossy(block)
                );
            }
        }
    }
    #[test]
    fn a_dashboards_entrance_plays_its_own_frames_as_mains_painter_does() {
        // A board of four cards: one card's 10 frames and 150 ms of
        // stagger, 13 frames; nine cards, 200 ms, 14. Reduced motion fades
        // every card at once: one card's 4.
        for (session, own) in [(10, 13), (10, 14), (4, 4)] {
            let kitty = mains(Route::KittyPlaceholders, own, BARE);
            assert_eq!(kitty.len(), usize::from(own) - 1, "{kitty:?}");
            let last = (u64::from(own) - 2) * 50;
            assert_eq!(kitty.last(), Some(&(last, SETTLED)), "main plays it all");
            let terminals = [
                ("kitty", Sink::PlaceholderKitty, version("kitty(0.51.1)")),
                ("Ghostty", Sink::PlaceholderSteps, version("ghostty 1.2.0")),
                ("iTerm2", Sink::PlaceholderSteps, version("iTerm2 3.5.0")),
                ("Warp", Sink::Precut, Facts::default()),
            ];
            for (name, which, facts) in terminals {
                assert_eq!(
                    composed_board(which, &facts, (session, own), BARE),
                    kitty,
                    "{name}, a board of {own} frames where one card has {session}"
                );
            }
        }
    }
}

mod edge;
mod grow;
mod reflow;
