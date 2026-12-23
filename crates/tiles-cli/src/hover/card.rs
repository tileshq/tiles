//! One card in the conversation that answers the pointer (ADR-173): its
//! picture laid out again from the call it was drawn from, so a cell of
//! the card names the mark or legend entry under it, the hover readout is
//! drawn as two small pictures placed over the card, and a series hidden
//! through its legend gives a picture of the same size to send again under
//! the card's image id.
//!
//! Positions are in the picture's own pixels from its top left; a cell of
//! the card is the picture's width over its columns by its height over its
//! rows, as the terminal fits the picture to its cells.

use std::collections::{BTreeMap, BTreeSet};

use tiles_engine::hit::Hit;
use tiles_engine::pane::{Cue, LegendHit};
use tiles_engine::scene::{Part, Scene, Shape};
use tiles_engine::{Board, Engine, Moment, Placed};
use tiles_mcp::card::{EnginePainter, Live, Tile};

use super::series::{legend_series, series, without};

/// How far a hidden series' legend entry is mixed toward the card's
/// colour: it stays, faint, so a second click shows the series again.
const HIDDEN_FADE: f32 = 0.7;

/// A box in the picture's pixels: left, top, right, bottom.
type Box4 = (i64, i64, i64, i64);

/// What lies under one cell of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// The card of the picture: its index among [`Live::cards`].
    pub card: usize,
    /// The mark: its index in the card's hit map.
    pub hit: usize,
}

/// One picture of the hover readout: where it goes on the card, in the
/// picture's pixels, and its pixels, zlib-compressed RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Left edge.
    pub x: i64,
    /// Top edge.
    pub y: i64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, RGBA row by row, zlib-compressed.
    pub zlib: Vec<u8>,
}

/// One card of the picture as it shows now.
#[derive(Debug, Clone)]
struct Shown {
    /// The scene drawn: the call's, or with series hidden.
    scene: Scene,
    /// Its marks' boxes, from the card's top left.
    hits: Vec<Hit>,
    /// Its legend entries, from the card's top left.
    legend: Vec<LegendHit>,
    /// The card's top left on the picture.
    at: (i64, i64),
}

/// A card in the conversation, laid out again.
#[derive(Debug, Clone)]
pub struct Card {
    live: Live,
    shown: Vec<Shown>,
    hidden: BTreeMap<usize, BTreeSet<String>>,
    /// The picture's size in pixels.
    size: (u32, u32),
}

/// `v`, a whole pixel count, as `i64`.
#[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
fn px(v: f32) -> i64 {
    v.round() as i64
}

/// Whether two boxes share any pixel.
fn meet(a: Box4, b: Box4) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Twice the squared distance from `b`'s middle to the point (`x2`, `y2`),
/// itself given twice over.
fn far(b: Box4, (x2, y2): (i64, i64)) -> i64 {
    let dx = b.0 + b.2 - x2;
    let dy = b.1 + b.3 - y2;
    dx * dx + dy * dy
}

impl Card {
    /// The card `live` describes, as it was drawn.
    #[must_use]
    pub fn new(engine: &Engine, live: Live) -> Self {
        let scale = live.look.scale;
        let shown = live
            .cards
            .iter()
            .map(|c| shown(engine, c.laid.scene.clone(), (c.laid.x, c.laid.y), scale))
            .collect();
        let (w, h) = live.cards.iter().fold((0.0_f32, 0.0_f32), |(w, h), c| {
            (
                w.max(c.laid.x + c.laid.scene.width),
                h.max(c.laid.y + c.laid.scene.height),
            )
        });
        let whole = |v: f32| u32::try_from(px(v * scale)).unwrap_or(0);
        Self {
            live,
            shown,
            hidden: BTreeMap::new(),
            size: (whole(w), whole(h)),
        }
    }

    /// The columns and rows the card covers.
    #[must_use]
    pub fn cells(&self) -> (u16, u16) {
        self.live.cells
    }

    /// One cell of the card in the picture's pixels: width, height.
    #[must_use]
    pub fn cell_px(&self) -> (f64, f64) {
        let (cols, rows) = self.live.cells;
        (
            f64::from(self.size.0) / f64::from(cols.max(1)),
            f64::from(self.size.1) / f64::from(rows.max(1)),
        )
    }

    /// Cell (`col`, `row`) of the card, from 0, as a box in the picture's
    /// pixels.
    #[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
    fn cell_box(&self, col: u16, row: u16) -> Box4 {
        let (cw, ch) = self.cell_px();
        let at = |n: u16, size: f64| (f64::from(n) * size).floor() as i64;
        let end = |n: u16, size: f64| (f64::from(n + 1) * size).ceil() as i64;
        (at(col, cw), at(row, ch), end(col, cw), end(row, ch))
    }

    /// The mark nearest the middle of cell (`col`, `row`) among those whose
    /// box meets the cell; the smaller of two as near.
    #[must_use]
    pub fn target(&self, col: u16, row: u16) -> Option<Target> {
        let cell = self.cell_box(col, row);
        let middle = (cell.0 + cell.2, cell.1 + cell.3);
        let mut best: Option<(i64, i64, Target)> = None;
        for (card, s) in self.shown.iter().enumerate() {
            if self.live.cards[card].intent.is_none() {
                continue;
            }
            for (hit, h) in s.hits.iter().enumerate() {
                let b = (
                    s.at.0 + i64::from(h.left),
                    s.at.1 + i64::from(h.top),
                    s.at.0 + i64::from(h.right),
                    s.at.1 + i64::from(h.bottom),
                );
                if !meet(b, cell) {
                    continue;
                }
                let key = (far(b, middle), (b.2 - b.0) * (b.3 - b.1));
                if best.is_none_or(|(d, a, _)| key < (d, a)) {
                    best = Some((key.0, key.1, Target { card, hit }));
                }
            }
        }
        best.map(|(_, _, t)| t)
    }

    /// The tooltip text of `target`'s mark.
    #[cfg(test)]
    #[must_use]
    pub fn tip(&self, target: Target) -> Option<&str> {
        let s = self.shown.get(target.card)?;
        s.hits.get(target.hit).map(|h| h.tip.as_str())
    }

    /// The scene card `card` of the picture shows now.
    #[cfg(test)]
    #[must_use]
    pub fn scene(&self, card: usize) -> Option<&Scene> {
        self.shown.get(card).map(|s| &s.scene)
    }

    /// The legend entries of the card, each as the card's index, the
    /// series it names and its box in the picture's pixels.
    fn entries(&self) -> impl Iterator<Item = (usize, String, Box4)> + '_ {
        self.shown.iter().enumerate().flat_map(move |(card, s)| {
            let intent = self.live.cards[card].intent.as_ref();
            s.legend.iter().filter_map(move |l| {
                let name = legend_series(intent?, &l.label)?;
                let b = (
                    s.at.0 + i64::from(l.left),
                    s.at.1 + i64::from(l.top),
                    s.at.0 + i64::from(l.right),
                    s.at.1 + i64::from(l.bottom),
                );
                Some((card, name, b))
            })
        })
    }

    /// The legend entry under cell (`col`, `row`): the nearest whose box
    /// meets the cell, as its card and the series it names.
    #[must_use]
    pub fn legend_at(&self, col: u16, row: u16) -> Option<(usize, String)> {
        let cell = self.cell_box(col, row);
        let middle = (cell.0 + cell.2, cell.1 + cell.3);
        self.entries()
            .filter(|(_, _, b)| meet(*b, cell))
            .min_by_key(|(_, _, b)| far(*b, middle))
            .map(|(card, name, _)| (card, name))
    }

    /// The cells a press on would toggle a legend entry: each as its
    /// columns and rows from 0, ends not included.
    #[must_use]
    pub fn legend_cells(&self) -> Vec<(std::ops::Range<u16>, std::ops::Range<u16>)> {
        let (cw, ch) = self.cell_px();
        let (cols, rows) = self.live.cells;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        // Card coordinates are far below 2^52, and clamped to its cells.
        let cell = |v: i64, size: f64, most: u16, up: bool| {
            let n = v as f64 / size;
            let n = if up { n.ceil() } else { n.floor() };
            n.clamp(0.0, f64::from(most)) as u16
        };
        self.entries()
            .map(|(_, _, b)| {
                (
                    cell(b.0, cw, cols, false)..cell(b.2, cw, cols, true),
                    cell(b.1, ch, rows, false)..cell(b.3, ch, rows, true),
                )
            })
            .filter(|(c, r)| !c.is_empty() && !r.is_empty())
            .collect()
    }

    /// The hover readout for `target` with the pointer on cell column
    /// `col`: the mark's ring and its tooltip, each a picture placed over
    /// the card.
    ///
    /// # Errors
    ///
    /// When the engine fails to draw them.
    pub fn overlay(&self, engine: &Engine, target: Target, col: u16) -> Result<[Piece; 2], String> {
        let s = self
            .shown
            .get(target.card)
            .ok_or("no such card on the picture")?;
        let hit = s.hits.get(target.hit).ok_or("no such mark on the card")?;
        let scale = self.live.look.scale;
        let (cw, _) = self.cell_px();
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        // Card coordinates are far below 2^24.
        let pointer_x = ((f64::from(col) + 0.5) * cw - s.at.0 as f64) as f32 / scale;
        let cue = Cue {
            pointer_x: Some(pointer_x),
            hint: None,
            focused: false,
        };
        let overlay = engine.hover(&s.scene, hit, scale, cue);
        let piece = |p: &tiles_engine::pane::Piece| -> Result<Piece, String> {
            let frame = engine
                .frame_at(&p.scene, scale, Moment::FINAL)
                .map_err(|e| e.to_string())?;
            Ok(Piece {
                x: s.at.0 + i64::from(p.left),
                y: s.at.1 + i64::from(p.top),
                width: u32::try_from(frame.width).map_err(|e| e.to_string())?,
                height: u32::try_from(frame.height).map_err(|e| e.to_string())?,
                zlib: zlib(&frame.rgba),
            })
        };
        Ok([piece(&overlay.ring)?, piece(&overlay.tip)?])
    }

    /// Hides series `name` on card `card`, or shows it again when hidden,
    /// and gives the whole picture as it now shows, as PNG: the same size
    /// and cells as before. A card keeps at least one series.
    ///
    /// # Errors
    ///
    /// The series is the card's last, the card would not keep its size, or
    /// a label left would stay where its series no longer is; then nothing
    /// changes.
    pub fn toggle(
        &mut self,
        painter: &EnginePainter,
        card: usize,
        name: &str,
    ) -> Result<Vec<u8>, String> {
        let live = self.live.cards.get(card).ok_or("no such card")?;
        let intent = live.intent.as_ref().ok_or("the heading has no series")?;
        let align = live.laid.align.ok_or("the heading has no series")?;
        let mut hidden = self.hidden.get(&card).cloned().unwrap_or_default();
        if !hidden.remove(name) {
            let left = series(intent)
                .iter()
                .filter(|s| !hidden.contains(*s))
                .count();
            if left <= 1 {
                return Err(format!("{name} is the last series on its card"));
            }
            hidden.insert(name.to_string());
        }
        let engine = painter.engine();
        let look = self.live.look;
        let scene = if hidden.is_empty() {
            live.laid.scene.clone()
        } else {
            let shown_intent = without(intent, &hidden);
            let tile = Tile {
                intent: &shown_intent,
                cols: live.cols,
                key: "",
            };
            let align = tiles_engine::Align {
                min_height: f32::from(live.laid.cells.1) * look.cell_height_css(),
                ..align
            };
            let scene = painter
                .lay_card_keeping(&tile, intent, &look, align)
                .map_err(|e| e.to_string())?;
            faded(engine, scene, &live.laid.scene, intent, &hidden, look.scale)?
        };
        let full = &live.laid.scene;
        if (scene.width, scene.height) != (full.width, full.height) {
            return Err(format!(
                "the card would change size without {name}, so it stays as it is"
            ));
        }
        let at = (live.laid.x, live.laid.y);
        let mut next = self.shown.clone();
        next[card] = shown(engine, scene, at, look.scale);
        let board = Board {
            width: self
                .live
                .cards
                .iter()
                .fold(0.0, |w: f32, c| w.max(c.laid.x + c.laid.scene.width)),
            height: self
                .live
                .cards
                .iter()
                .fold(0.0, |h: f32, c| h.max(c.laid.y + c.laid.scene.height)),
            tiles: self
                .live
                .cards
                .iter()
                .zip(&next)
                .map(|(c, s)| Placed {
                    scene: s.scene.clone(),
                    x: c.laid.x,
                    y: c.laid.y,
                })
                .collect(),
        };
        let png = engine
            .board_png(&board, look.scale)
            .map_err(|e| e.to_string())?;
        if tiles_term::image::png_size(&png) != Some(self.size) {
            return Err("the card was drawn at another size".to_string());
        }
        self.shown = next;
        if hidden.is_empty() {
            self.hidden.remove(&card);
        } else {
            self.hidden.insert(card, hidden);
        }
        Ok(png)
    }
}

/// `scene` drawn at `at` (CSS pixels) on a picture at `scale`, with its
/// marks' and legend entries' boxes.
fn shown(engine: &Engine, scene: Scene, at: (f32, f32), scale: f32) -> Shown {
    Shown {
        hits: tiles_engine::hit::hit_map(&scene, scale),
        legend: engine.legend(&scene, scale),
        at: (px(at.0 * scale), px(at.1 * scale)),
        scene,
    }
}

/// `scene`, the card without the series `hidden`, given the legend entries
/// of those series back from `full`, the card with every series, faded
/// toward the card's colour, so a click can show each again. They keep the
/// place they had on `full`; where one would cover an entry `scene` draws,
/// the whole legend is `full`'s, the hidden entries faded.
///
/// # Errors
///
/// `full`'s legend would come back while a label drawn with no swatch,
/// which names the marks it sits by, has another place on `scene`: it
/// would name marks that are not its series'.
fn faded(
    engine: &Engine,
    mut scene: Scene,
    full: &Scene,
    intent: &tiles_intent::Intent,
    hidden: &BTreeSet<String>,
    scale: f32,
) -> Result<Scene, String> {
    let card = engine.tokens().palette(full.theme).card;
    let gone = |label: &str| legend_series(intent, label).is_some_and(|n| hidden.contains(&n));
    // Each legend item of `full`, with whether it belongs to a hidden
    // entry: a label, and the swatch drawn just before it.
    let items = &full.items;
    let mut fade = vec![false; items.len()];
    let mut swatched = BTreeSet::new();
    for (i, item) in items.iter().enumerate() {
        let (Part::Legend, Shape::Text { text, .. }) = (item.part, &item.shape) else {
            continue;
        };
        let swatch = i > 0
            && items[i - 1].part == Part::Legend
            && !matches!(items[i - 1].shape, Shape::Text { .. });
        if swatch {
            swatched.insert(text.as_str());
        }
        if gone(text) {
            fade[i] = true;
            if swatch {
                fade[i - 1] = true;
            }
        }
    }
    // Each legend entry: the series it names, whether it is a label with
    // no swatch, and its box.
    let entries = |s: &Scene, hide: bool| -> Vec<(String, bool, Box4)> {
        let mut out: Vec<_> = engine
            .legend(s, scale)
            .into_iter()
            .filter(|l| gone(&l.label) == hide)
            .map(|l| {
                let b = (
                    i64::from(l.left),
                    i64::from(l.top),
                    i64::from(l.right),
                    i64::from(l.bottom),
                );
                let tied = !swatched.contains(l.label.as_str());
                (legend_series(intent, &l.label).unwrap_or(l.label), tied, b)
            })
            .collect();
        out.sort();
        out
    };
    let kept = entries(&scene, false);
    let back = entries(full, true);
    let clash = back
        .iter()
        .any(|(.., b)| kept.iter().any(|(.., k)| meet(*b, *k)));
    if clash {
        let was = entries(full, false);
        if was.iter().filter(|e| e.1).ne(kept.iter().filter(|e| e.1)) {
            return Err(
                "the labels left would stay where their series no longer are, so it stays as it is"
                    .to_string(),
            );
        }
        scene.items.retain(|i| i.part != Part::Legend);
    }
    for (item, fade) in items.iter().zip(fade) {
        if item.part != Part::Legend || !(fade || clash) {
            continue;
        }
        let mut item = item.clone();
        if fade {
            item.color = item.color.mix(card, HIDDEN_FADE);
        }
        scene.items.push(item);
    }
    Ok(scene)
}

/// `data` zlib-compressed, as kitty takes RGBA with `o=z`.
fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::fast(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}
