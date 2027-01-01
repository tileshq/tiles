//! Cards drawn again for a window that changed: when, and by whom. While a
//! drag goes on the terminal scales the last picture; a fresh one is drawn
//! from the card's saved call beside the loop, which never waits for it.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, refit};
use tiles_term::compose::contained;

/// How long a size stands still before it is drawn for.
pub const STILL: Duration = Duration::from_millis(100);
/// Longest a drag goes on without a fresh drawing.
pub const EVERY: Duration = Duration::from_millis(250);

/// What the window is: a change of either is a resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// The window's columns.
    pub cols: u16,
    /// One cell in pixels, as the window says; zeros when it does not.
    pub cell: (u16, u16),
}

impl Size {
    /// How many times larger a cell is than at `start`.
    #[must_use]
    pub fn zoom(self, start: Self) -> (f32, f32) {
        let by = |now: u16, then: u16| {
            if now == 0 || then == 0 {
                1.0
            } else {
                f32::from(now) / f32::from(then)
            }
        };
        (by(self.cell.0, start.cell.0), by(self.cell.1, start.cell.1))
    }
}

/// When to look for cards to draw: [`STILL`] after the last reason to, in a
/// longer drag every [`EVERY`]. Pure.
#[derive(Debug)]
pub struct Clock {
    size: Size,
    /// The first and the last reason since cards were last looked for.
    asked: Option<(Duration, Duration)>,
    /// When they were.
    last: Option<Duration>,
}

impl Clock {
    /// A clock for a window of `size`.
    #[must_use]
    pub fn new(size: Size) -> Self {
        Self {
            size,
            asked: None,
            last: None,
        }
    }

    /// The window is `size` at `now`.
    pub fn resized(&mut self, size: Size, now: Duration) {
        if size != self.size {
            self.size = size;
            self.want(now, true);
        }
    }

    /// A card on screen at `now` is not drawn for what it is shown at.
    pub fn missed(&mut self, now: Duration) {
        self.want(now, false);
    }

    fn want(&mut self, now: Duration, again: bool) {
        let (first, last) = self.asked.unwrap_or((now, now));
        self.asked = Some((first, if again { now } else { last }));
    }

    /// When to call [`Clock::take`].
    #[must_use]
    pub fn due(&self) -> Option<Duration> {
        let (first, last) = self.asked?;
        let from = self.last.map_or(first, |l| l.max(first));
        Some((last + STILL).min(from + EVERY))
    }

    /// The window to draw cards for at `now`, when it is time.
    pub fn take(&mut self, now: Duration) -> Option<Size> {
        if self.due()? > now {
            return None;
        }
        self.asked = None;
        self.last = Some(now);
        Some(self.size)
    }

    /// The window as it is.
    #[must_use]
    pub fn size(&self) -> Size {
        self.size
    }
}

/// A card to draw: its id, the columns it is shown at and its block's rows.
pub type Wanted = (String, u16, u16, Zoom);

/// How many times larger a cell is than another, width first.
pub type Zoom = (f32, f32);

/// One card drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// Its id.
    pub id: String,
    /// The request it was drawn for.
    pub turn: u64,
    /// Its picture and the columns it covers; its rows are the block's.
    /// `None` when it cannot be drawn again: the last picture stays.
    pub picture: Option<(Vec<u8>, u16)>,
    /// The block's rows it was drawn for.
    pub rows: u16,
    /// How many times larger a cell is than the one it was made for.
    pub zoom: Zoom,
}

/// Draws cards beside the loop, the newest request first.
pub struct Refit {
    ask: mpsc::Sender<(u64, Vec<Wanted>)>,
    turn: u64,
    done: mpsc::Receiver<Drawn>,
}

impl Refit {
    /// A drawer over the cache at `dir`. `woke` is called after each card.
    pub fn start(dir: PathBuf, woke: impl Fn() + Send + 'static) -> Self {
        let drawer = move || {
            // Made on the thread that uses it, with the first card asked for.
            let mut tools: Option<(EnginePainter, Cache)> = None;
            move |(id, cols, rows, zoom): &Wanted| {
                if tools.is_none() {
                    tools = EnginePainter::new().ok().zip(Cache::open(&dir).ok());
                }
                let (painter, cache) = tools.as_ref()?;
                draw(id, painter, cache, *zoom, (*cols, *rows))
            }
        };
        Self::start_with(drawer, woke)
    }

    /// [`Refit::start`] with what makes a drawer of cards.
    fn start_with<D>(
        drawer: impl FnOnce() -> D + Send + 'static,
        woke: impl Fn() + Send + 'static,
    ) -> Self
    where
        D: FnMut(&Wanted) -> Option<(Vec<u8>, u16)>,
    {
        let (ask, asked) = mpsc::channel::<(u64, Vec<Wanted>)>();
        let (tell, done) = mpsc::channel();
        std::thread::spawn(move || {
            let mut draw = drawer();
            let mut next = asked.recv().ok();
            while let Some((turn, cards)) = next.take() {
                for card in cards {
                    // A size already left is not drawn to its end.
                    if let Some(newer) = asked.try_iter().last() {
                        next = Some(newer);
                        break;
                    }
                    // A card that panics is one that cannot be drawn again.
                    let picture = contained(|| draw(&card)).flatten();
                    let (id, _, rows, zoom) = card;
                    let drawn = Drawn {
                        id,
                        turn,
                        picture,
                        rows,
                        zoom,
                    };
                    if tell.send(drawn).is_err() {
                        return;
                    }
                    woke();
                }
                if next.is_none() {
                    next = asked.recv().ok();
                }
            }
        });
        Self { ask, turn: 0, done }
    }

    /// Asks for `cards`, each on cells so many times as large as those it
    /// was made for, in place of what was asked before.
    pub fn ask(&mut self, cards: Vec<Wanted>) {
        self.turn += 1;
        if !cards.is_empty() {
            let _ = self.ask.send((self.turn, cards));
        }
    }

    /// The cards drawn since the last call for the last request; one drawn
    /// for another is dropped.
    pub fn take(&self) -> Vec<Drawn> {
        self.done
            .try_iter()
            .filter(|d| d.turn == self.turn)
            .collect()
    }
}

/// Card `id` at `cols` by `rows` cells.
fn draw(
    id: &str,
    painter: &EnginePainter,
    cache: &Cache,
    zoom: (f32, f32),
    (cols, rows): (u16, u16),
) -> Option<(Vec<u8>, u16)> {
    let (png, cells) = refit(id, painter, cache, cols, zoom, rows).ok()?;
    let png = if cells.1 == rows {
        png
    } else {
        padded(&png, cells.1, rows)?
    };
    Some((png, cells.0))
}

/// Rows `first` to `first + count` of `png`, a picture of `rows`.
#[must_use]
pub fn band(png: &[u8], rows: u16, first: u16, count: u16) -> Option<Vec<u8>> {
    if first == 0 && count == rows {
        return Some(png.to_vec());
    }
    let image = crate::wrap::pictures::decode(png)?;
    let line = |row: u16| u64::from(image.height) * u64::from(row) / u64::from(rows.max(1));
    let (from, to) = (line(first), line(first.checked_add(count)?));
    let at = |line: u64| usize::try_from(line * u64::from(image.width) * 4).ok();
    tiles_engine::frame_png(&tiles_engine::Frame {
        width: i32::try_from(image.width).ok()?,
        height: i32::try_from(to.checked_sub(from)?).ok()?,
        rgba: image.data.get(at(from)?..at(to)?)?.to_vec(),
    })
}

/// `png` of `from` rows with transparent ones under it, `to` in all.
pub fn padded(png: &[u8], from: u16, to: u16) -> Option<Vec<u8>> {
    let image = crate::wrap::pictures::decode(png)?;
    let height = u64::from(image.height) * u64::from(to) / u64::from(from.max(1));
    let height = u32::try_from(height).ok()?;
    let mut rgba = image.data;
    let bytes = usize::try_from(u64::from(image.width) * u64::from(height) * 4).ok()?;
    rgba.resize(bytes, 0);
    tiles_engine::frame_png(&tiles_engine::Frame {
        width: i32::try_from(image.width).ok()?,
        height: i32::try_from(height).ok()?,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::{Clock, Drawn, EVERY, Refit, STILL, Size};
    use std::time::{Duration, Instant};
    use tiles_mcp::cache::Cache;
    use tiles_mcp::card::{EnginePainter, Look, Query, make};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn at(cols: u16) -> Size {
        Size {
            cols,
            cell: (18, 36),
        }
    }

    #[test]
    fn a_size_is_drawn_for_once_it_stood_still() {
        let mut c = Clock::new(at(120));
        assert_eq!((c.due(), c.take(ms(5))), (None, None));
        c.resized(at(100), ms(10));
        assert_eq!(c.due(), Some(ms(10) + STILL));
        assert_eq!(c.take(ms(109)), None);
        assert_eq!(c.take(ms(110)), Some(at(100)));
        assert_eq!((c.due(), c.take(ms(900))), (None, None), "once");
        c.resized(at(100), ms(950));
        assert_eq!(c.due(), None, "the same size is no change");
        // Another cell size is another size, as with a new font.
        let font = Size {
            cols: 100,
            cell: (9, 18),
        };
        c.resized(font, ms(1000));
        assert_eq!(c.take(ms(1100)), Some(font));
    }

    #[test]
    fn a_drag_is_drawn_for_every_250_ms_and_at_its_end() {
        let mut c = Clock::new(at(120));
        let mut drawn = Vec::new();
        // A step every 16 ms for a second, a column each.
        for i in 0..63u16 {
            let now = ms(16 * u64::from(i));
            c.resized(at(119 - i), now);
            if let Some(size) = c.take(now) {
                drawn.push((now, size.cols));
            }
        }
        let gaps: Vec<_> = drawn
            .windows(2)
            .map(|w| w[1].0.saturating_sub(w[0].0))
            .collect();
        assert!(gaps.iter().all(|g| *g >= EVERY), "{drawn:?}");
        assert!((3..=4).contains(&drawn.len()), "{drawn:?}");
        let end = c.due().expect("the last size");
        assert!(end <= ms(16 * 62) + STILL);
        assert_eq!(c.take(end), Some(at(57)));
        assert_eq!(c.due(), None);
    }

    #[test]
    fn a_card_shown_undrawn_is_looked_for_through_the_same_clock() {
        let mut c = Clock::new(at(120));
        // Every frame says so: it is not put off.
        for i in 0..10 {
            c.missed(ms(8 * i));
        }
        assert_eq!(c.due(), Some(STILL));
        assert_eq!(c.take(ms(100)), Some(at(120)));
        // In a drag it waits as the drag does.
        c.resized(at(90), ms(120));
        c.missed(ms(125));
        assert_eq!(c.due(), Some(ms(120) + STILL));
    }

    /// A column card and a dashboard made in a cache of their own.
    fn made(name: &str) -> (std::path::PathBuf, Vec<(String, u16, u16)>) {
        let dir = std::env::temp_dir().join(format!("tiles-refit-{name}-{}", std::process::id()));
        let cache = Cache::open(&dir).unwrap();
        let painter = EnginePainter::new().unwrap();
        let look = Look {
            term_cols: 120,
            cell_px: (18.0, 36.0),
            ..Look::default()
        };
        let no = |_: Query<'_>, _: Instant| Err("no rows".to_string());
        let column = include_str!("../../../../tiles-engine/tests/intents/column.json").to_string();
        let mut board: serde_json::Value = serde_json::from_str(&column).unwrap();
        board["row"] =
            serde_json::json!([serde_json::from_str::<serde_json::Value>(&column).unwrap()]);
        board["dashboard"] = serde_json::json!({ "title": "Signups, twice" });
        let cards = [column, board.to_string()]
            .map(|call| {
                let card = make(&call, &painter, &no, &cache, &look).unwrap();
                (card.id, card.cells.0, card.cells.1)
            })
            .to_vec();
        (dir, cards)
    }

    fn until(refit: &Refit, n: usize) -> Vec<Drawn> {
        let end = Instant::now() + Duration::from_secs(60);
        let mut got = Vec::new();
        while got.len() < n && Instant::now() < end {
            got.extend(refit.take());
            std::thread::sleep(ms(10));
        }
        got
    }

    const CELL: (f32, f32) = (1.0, 1.0);

    #[test]
    fn a_card_is_drawn_again_at_exactly_its_columns_and_rows() {
        let (dir, cards) = made("widths");
        let mut refit = Refit::start(dir.clone(), || ());
        for cols in [30, 31, 32, 40, 47, 55, 61] {
            for (id, wide, rows) in &cards {
                let cols = cols.min(*wide);
                refit.ask(vec![(id.clone(), cols, *rows, CELL)]);
                let got = until(&refit, 1);
                let (png, w) = got[0]
                    .picture
                    .clone()
                    .unwrap_or_else(|| panic!("{cols}: {id}"));
                assert_eq!(w, cols, "{id} of {wide} by {rows}");
                // The picture covers the block's rows to the pixel.
                let (pw, ph) = tiles_term::image::png_size(&png).unwrap();
                let tall = f64::from(ph) / f64::from(*rows);
                let broad = f64::from(pw) / f64::from(w);
                let shape = tall / broad;
                assert!(
                    (1.8..=2.2).contains(&shape),
                    "{cols}: cells {broad:.1} by {tall:.1}"
                );
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_newest_request_is_drawn_to_its_end() {
        let (dir, cards) = made("newest");
        let mut refit = Refit::start(dir.clone(), || ());
        for cols in (35..=60).rev() {
            let wanted = cards
                .iter()
                .map(|(id, w, rows)| (id.clone(), cols.min(*w), *rows, CELL));
            refit.ask(wanted.collect());
        }
        let got = until(&refit, cards.len());
        assert_eq!(got.len(), cards.len());
        assert!(
            got.iter()
                .all(|d| d.picture.as_ref().is_some_and(|p| p.1 == 35))
        );
        assert_eq!(refit.take(), []);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_drawing_that_panics_is_one_card_s_and_not_the_session_s() {
        let draw = |card: &super::Wanted| {
            assert_ne!(card.0, "aaaaaa", "the engine panics");
            Some((b"png".to_vec(), card.1))
        };
        let mut refit = Refit::start_with(move || draw, || ());
        for turn in 0..2 {
            let wanted = ["aaaaaa", "bbbbbb"].map(|id| (id.to_string(), 40, 9, CELL));
            refit.ask(wanted.to_vec());
            let got = until(&refit, 2);
            assert_eq!(got.len(), 2, "{turn}");
            assert!(got[0].picture.is_none());
            assert_eq!(got[1].picture, Some((b"png".to_vec(), 40)));
        }
    }

    #[test]
    fn a_card_that_cannot_be_drawn_again_says_so() {
        let (dir, _) = made("gone");
        let mut refit = Refit::start(dir.clone(), || ());
        refit.ask(vec![("ffffff".to_string(), 40, 9, CELL)]);
        let got = until(&refit, 1);
        assert!(got.len() == 1 && got[0].picture.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
