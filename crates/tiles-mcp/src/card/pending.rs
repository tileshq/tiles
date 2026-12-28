//! A call's cards before any of their rows is here (ADR-220): what the
//! interactive pane draws in each card's place while it asks for the rows,
//! and where each card's rows come from, read from the call alone.

use tiles_engine::pane::Wait;
use tiles_intent::{IntentError, Request};

use super::{EnginePainter, Heading, Laid, LaidCard, Look, PANE_MARGIN, request, within};
use crate::board;

/// Where a card's rows come from, as the call names it. None of it is a
/// fetched value: a topic and a file's name are the call's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowsFrom {
    /// The call holds them.
    Call,
    /// An Omni topic, by its name.
    Omni(String),
    /// A warehouse query.
    Warehouse,
    /// A file in the working folder, by its name without its folders.
    File(String),
}

/// One card of a call that waits for its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCard {
    /// Its headline, as the call wrote it, cut to a title's length.
    pub title: String,
    /// Its form's name.
    pub form: String,
    /// Where its rows come from.
    pub from: RowsFrom,
}

/// A call read without asking any source: its cards in the order asked,
/// and its heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// The cards, in the order asked.
    pub cards: Vec<PendingCard>,
    /// The dashboard heading, when the call asks for one.
    pub heading: Option<Heading>,
    shape: Vec<usize>,
}

/// The least a waiting card's box holds under its words, in rows of the
/// terminal, where its form draws a plot: enough to stand roughly where the
/// chart will.
const PLOT_ROWS: u16 = 8;

impl Pending {
    /// Reads call `json` as the chart tool reads a call it saved, asking no
    /// source: the cards whose rows the call holds are read with them.
    ///
    /// # Errors
    ///
    /// The call breaks a rule, the rows it holds too.
    pub fn read(json: &str) -> Result<Self, IntentError> {
        let asked = request::requests(json)?;
        for (key, r) in asked.rows.iter().flatten() {
            if from(r) == RowsFrom::Call {
                r.clone().into_intent().map_err(|e| within(key, e))?;
            }
        }
        let shape = asked.rows.iter().map(Vec::len).collect();
        let cards = asked
            .rows
            .iter()
            .flatten()
            .map(|(_, r)| PendingCard {
                // As long as a card's title may be, and nothing a picture
                // should not draw: the card itself mends its title later.
                title: tiles_intent::text::sanitize_truncated(
                    &r.title,
                    tiles_intent::MAX_TITLE_CHARS,
                ),
                form: r.form.clone(),
                from: from(r),
            })
            .collect();
        Ok(Self {
            cards,
            heading: asked.heading,
            shape,
        })
    }

    /// Whether a card's rows come from a source, so the call is read only
    /// once that source answered.
    #[must_use]
    pub fn fetches(&self) -> bool {
        self.cards.iter().any(|c| c.from != RowsFrom::Call)
    }

    /// Whether a card's rows come from a warehouse.
    #[must_use]
    pub fn asks_warehouse(&self) -> bool {
        self.cards.iter().any(|c| c.from == RowsFrom::Warehouse)
    }

    /// What the pane's arrangement asks of each card, a line of the call
    /// at a time: its form's own widths, since a call without its rows
    /// cannot say more. A form the engine does not know asks as a chart.
    fn asks(&self, engine: &tiles_engine::Engine) -> Vec<Vec<board::Ask>> {
        let among = self.cards.len() > 1;
        let mut cards = self.cards.iter();
        let ask = |c: &PendingCard| {
            let form = engine.form(&c.form).ok();
            let width = form.map(|f| f.width).unwrap_or_default();
            let scorecard = form.is_some_and(tiles_engine::Form::is_scorecard);
            // A scorecard among other cards is a tile, as narrow as its
            // form goes.
            let most = if among && scorecard {
                width.min
            } else {
                width.max
            };
            board::Ask {
                fit: super::Fit {
                    min: width.min,
                    ideal: most,
                    max: most,
                    wide: width.wide_single,
                },
                scorecard,
                table: form.is_some_and(tiles_engine::Form::is_table),
                trend: form.is_some_and(tiles_engine::Form::is_trend),
                tile: 0,
                alone: false,
            }
        };
        self.shape
            .iter()
            .map(|n| cards.by_ref().take(*n).map(ask).collect())
            .collect()
    }

    /// The waiting cards of one line of the pane, `row` giving each card's
    /// place in the call and its columns: each says `says` of it under its
    /// title, and all end on one edge.
    fn line<'a>(
        &self,
        engine: &tiles_engine::Engine,
        look: &Look,
        row: &[(usize, u16)],
        says: &impl Fn(usize) -> Wait<'a>,
    ) -> Vec<tiles_engine::Scene> {
        let among = self.cards.len() > 1;
        let cell_height = look.cell_height_css();
        let opts = |width: f32| tiles_engine::Options {
            width,
            theme: look.theme,
            cell_height: Some(cell_height.clamp(1.0, 200.0)),
        };
        let mut line: Vec<tiles_engine::Scene> = row
            .iter()
            .map(|(i, cols)| {
                let card = &self.cards[*i];
                let form = engine.form(&card.form).ok();
                let least = if among && form.is_some_and(tiles_engine::Form::is_scorecard) {
                    tiles_engine::MIN_TILE
                } else {
                    tiles_engine::MIN_WIDTH
                };
                let width = look.width_css(*cols).clamp(least, tiles_engine::MAX_WIDTH);
                let min_height = if form.is_none_or(tiles_engine::Form::has_plot) {
                    f32::from(PLOT_ROWS) * cell_height
                } else {
                    0.0
                };
                engine.pane_waiting(&card.title, says(*i), min_height, &opts(width))
            })
            .collect();
        let tallest = line.iter().map(|s| s.height).fold(0.0, f32::max);
        for (scene, (i, _)) in line.iter_mut().zip(row) {
            if tallest - scene.height >= 0.5 {
                let title = &self.cards[*i].title;
                *scene = engine.pane_waiting(title, says(*i), tallest, &opts(scene.width));
            }
        }
        line
    }

    /// Lays the waiting cards out for the interactive pane, where
    /// [`super::Call::lay_out_pane`] will lay the cards themselves out as
    /// nearly as a call without its rows can say: on the pane's own
    /// arrangement by kind, each card as wide as its form asks, the heading
    /// as the pane draws it. `says` gives what each card says under its
    /// title, by its place in [`Pending::cards`].
    #[must_use]
    pub fn lay_out_pane<'a>(
        &self,
        painter: &EnginePainter,
        look: &Look,
        says: impl Fn(usize) -> Wait<'a>,
    ) -> Laid {
        let engine = painter.engine();
        let room = look.term_cols.saturating_sub(2 * PANE_MARGIN).max(1);
        let plan = board::plan_pane(&self.asks(engine), look, room);
        let cell = (look.width_css(1), look.cell_height_css());
        let rows_of = |height: f32| -> u16 {
            let rows = (height / cell.1 - 0.01).ceil();
            if rows.is_finite() && rows >= 1.0 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
                let rows = rows.min(f32::from(u16::MAX)) as u16;
                rows
            } else {
                1
            }
        };
        let mut scenes = Vec::new();
        let mut sizes = Vec::new();
        if let Some(h) = &self.heading {
            let widths = |row: &Vec<(usize, u16)>| row.iter().map(|(_, c)| *c).collect::<Vec<_>>();
            let cols = plan
                .rows
                .iter()
                .map(|r| board::span(&widths(r)))
                .max()
                .unwrap_or(0);
            let opts = tiles_engine::Options {
                width: look
                    .width_css(cols)
                    .clamp(tiles_engine::MIN_WIDTH, tiles_engine::MAX_BOARD),
                theme: look.theme,
                cell_height: Some(cell.1.clamp(1.0, 200.0)),
            };
            let scene = engine.pane_heading(&h.title, h.note.as_deref(), None, &opts);
            sizes.push(vec![(cols, rows_of(scene.height))]);
            scenes.push(scene);
        }
        for row in &plan.rows {
            let line = self.line(engine, look, row, &says);
            sizes.push(
                row.iter()
                    .zip(&line)
                    .map(|((_, cols), s)| (*cols, rows_of(s.height)))
                    .collect(),
            );
            scenes.extend(line);
        }
        let (at, cells) = board::place(&sizes);
        // Each a margin in from the pane's left edge, as the pane lays a
        // call out.
        let cards = scenes
            .into_iter()
            .zip(at.into_iter().flatten())
            .zip(sizes.into_iter().flatten())
            .map(|((scene, (col, row)), size)| LaidCard {
                x: f32::from(col) * cell.0 + look.width_css(PANE_MARGIN),
                y: f32::from(row) * cell.1,
                scene,
                align: None,
                face: None,
                at: (col.saturating_add(PANE_MARGIN), row),
                cells: size,
            })
            .collect();
        Laid {
            cards,
            cells: (cells.0.saturating_add(2 * PANE_MARGIN), cells.1),
        }
    }
}

/// Where `request`'s rows come from.
fn from(request: &Request) -> RowsFrom {
    let clean =
        |name: &str| tiles_intent::text::sanitize_truncated(name, tiles_intent::MAX_SUBTITLE_CHARS);
    if let Some(omni) = request.omni() {
        RowsFrom::Omni(clean(&omni.topic))
    } else if request.warehouse().is_some() {
        RowsFrom::Warehouse
    } else if let Some(file) = request.file() {
        RowsFrom::File(clean(
            file.path.rsplit(['/', '\\']).next().unwrap_or_default(),
        ))
    } else {
        RowsFrom::Call
    }
}
