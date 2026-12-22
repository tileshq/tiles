//! The wrapper's painter on the recorded sessions, on each picture route:
//! every read of the harness's output fed as it came, a tick every 50 ms
//! as `tiles run` ticks, each resize, and two seconds of ticks after the
//! last read so the entrances end. The painter is compiled from
//! `crates/tiles-cli/src/wrap/` itself, as the `terminal_stream` fuzz
//! target compiles it, so this times the shipped code.
//!
//! The cards are stand-ins of each card's real size: the painter's own work
//! (the screen model, finding tokens, placing, cutting and encoding) is
//! what is timed, not drawing a chart.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use tiles_bench::session::Session;
use tiles_bench::{Settings, bench};
use tiles_term::compose::types::Rec;
use tiles_term::detect::Route;
use tiles_term::image::Rgba;

/// The wrapper's own modules, read from the binary crate's source.
#[allow(dead_code, unused_imports)]
#[path = "../../../tiles-cli/src/wrap"]
mod wrap {
    pub mod cutter;
    pub mod escape;
    pub mod paint;

    /// The card cache's decoder, which only the composed screen's pictures
    /// call. The bench does not compose, and its cards' bytes are stand-ins
    /// that no decoder reads, so it needs no Skia.
    pub mod pictures {
        pub fn decode(_png: &[u8]) -> Option<tiles_term::image::Rgba> {
            None
        }
    }
}

use wrap::paint::{CardInfo, Painter, Pictures};

/// The routes that draw pictures, by bench name. The text route only
/// passes the harness's bytes through.
const ROUTES: [(&str, Route); 3] = [
    ("kitty", Route::KittyPlaceholders),
    ("precut", Route::KittyPrecut),
    ("sixel", Route::Sixel),
];

/// Columns every card covers, as the painter's own recorded-session test
/// gives them.
const CARD_COLS: u16 = 60;
/// Entrance frames each card has, 50 ms apart.
const FRAMES: u16 = 4;
/// The tick `tiles run` gives the painter.
const TICK: Duration = Duration::from_millis(50);

/// A PNG signature and header for a picture `w` by `h`, then `len` bytes,
/// so the bytes sent are about a real picture's.
fn png(w: u32, h: u32, len: usize) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend((0..len).map(|i| u8::try_from(i % 251).unwrap_or(0)));
    out
}

/// The session's cards: every card a token names, of the rows its token
/// gives, in the cache once the session's log says so.
struct Cards {
    rows: BTreeMap<String, u16>,
    cell: (u32, u32),
    /// Cards that arrived since the painter last asked, shared with the
    /// replay, which reads the log's arrivals.
    fresh: Rc<RefCell<Vec<String>>>,
}

impl Cards {
    fn size_px(&self, rows: u16) -> (u32, u32) {
        (
            u32::from(CARD_COLS) * self.cell.0,
            u32::from(rows) * self.cell.1,
        )
    }
}

impl Pictures for Cards {
    fn card(&mut self, id: &str) -> Option<CardInfo> {
        let rows = *self.rows.get(id)?;
        let (w, h) = self.size_px(rows);
        Some(CardInfo {
            cols: CARD_COLS,
            rows,
            png: Arc::new(png(w, h, 16 * 1024)),
            size_px: (w, h),
            frames: FRAMES,
            frame_ms: 50,
        })
    }
    fn band(&mut self, _: &str, first: u16, count: u16) -> Option<Rgba> {
        let (w, h) = self.size_px(count);
        // Bands of two colours, a row of cells each, as a card's rows are
        // not one flat colour.
        let row = usize::try_from(w).ok()? * 4;
        let px = (0..h)
            .flat_map(|y| {
                let shade = if (u32::from(first) + y / self.cell.1).is_multiple_of(2) {
                    [24, 28, 36, 255]
                } else {
                    [210, 120, 80, 255]
                };
                shade.repeat(row / 4)
            })
            .collect();
        Rgba::new(w, h, px)
    }
    fn band_png(&mut self, _: &str, _: u16, count: u16) -> Option<Vec<u8>> {
        let (w, h) = self.size_px(count);
        Some(png(w, h, usize::from(count) * 1024))
    }
    fn frames(&mut self, id: &str) -> Vec<Vec<u8>> {
        let Some(rows) = self.rows.get(id).copied() else {
            return Vec::new();
        };
        let (w, h) = self.size_px(rows);
        (0..FRAMES).map(|_| png(w / 2, h / 2, 4 * 1024)).collect()
    }
    fn frame_band_png(&mut self, _: &str, _: u16, _: u16, count: u16) -> Option<Vec<u8>> {
        let (w, h) = self.size_px(count);
        Some(png(w, h, usize::from(count) * 512))
    }
    fn flat_png(&mut self, w: u32, h: u32, _: (u8, u8, u8)) -> Option<Vec<u8>> {
        Some(png(w, h, 64))
    }
    fn fresh(&mut self) -> Vec<String> {
        self.fresh.take()
    }
    fn redrawn(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// `session` through a painter on `route`: the bytes it wrote.
fn replay(session: &Session, route: Route) -> usize {
    let (rows, cols) = session.size;
    let cell = session.facts.cell_px.unwrap_or((9, 18));
    let fresh = Rc::new(RefCell::new(Vec::new()));
    let cards = Cards {
        rows: session.cards.clone(),
        cell: (u32::from(cell.0), u32::from(cell.1)),
        fresh: Rc::clone(&fresh),
    };
    // OpenCode's side panel, as `tiles run` names it for that harness.
    let panel = session.name.starts_with("opencode").then_some((120, 42));
    let mut painter = Painter::new(rows, cols, route, cards)
        .with_panel(panel)
        .with_session(7)
        .with_motion(Some((16, 20, 24)));
    let mut out = 0;
    let mut tick = TICK;
    let mut sized = false;
    for (at, rec) in &session.records {
        while tick <= *at {
            out += painter.tick(tick).len();
            tick += TICK;
        }
        painter.set_now(*at);
        out += match *rec {
            Rec::Out(bytes) => painter.feed(bytes).len(),
            // The first size is the one the painter was made with.
            Rec::Resize { .. } if !sized => {
                sized = true;
                0
            }
            Rec::Resize { rows, cols } => painter.resize(rows, cols).len(),
            // The card arrived in the cache: the painter sends it ahead at
            // its next tick.
            Rec::Card { id, .. } => {
                let id = format!("{id:06x}");
                if session.cards.contains_key(&id) {
                    fresh.borrow_mut().push(id);
                }
                0
            }
            _ => 0,
        };
    }
    let end = session.records.last().map_or(Duration::ZERO, |(at, _)| *at) + Duration::from_secs(2);
    while tick <= end {
        out += painter.tick(tick).len();
        tick += TICK;
    }
    assert!(!painter.broken(), "{}: the painter panicked", session.name);
    out
}

fn main() {
    let settings = Settings::from_args();
    for session in Session::all() {
        for (route_name, route) in ROUTES {
            let name = format!("paint/{}/{route_name}", session.name);
            let _ = bench(&settings, &name, || replay(&session, route));
        }
    }
}
