//! [`EnginePainter`], the engine behind [`Painter`].

use tiles_intent::schema::{FormEntry, RoleEntry};
use tiles_intent::{Intent, IntentError};

use super::{Face, Fit, Heading, Look, Painted, Painter, Refusal, Tile, whole, within};
use crate::board;

/// The engine behind [`Painter`].
#[derive(Debug)]
pub struct EnginePainter {
    engine: tiles_engine::Engine,
}

impl EnginePainter {
    /// Loads the engine's tokens, forms and fonts.
    ///
    /// # Errors
    ///
    /// When an embedded asset fails to load.
    pub fn new() -> Result<Self, String> {
        tiles_engine::Engine::new()
            .map(|engine| Self { engine })
            .map_err(|e| e.to_string())
    }

    /// The engine itself, for a surface that draws each card on its own
    /// (`tiles pane`, ADR-063).
    #[must_use]
    pub fn engine(&self) -> &tiles_engine::Engine {
        &self.engine
    }

    /// Lays out one card, lined up with its row by `align`, and describes
    /// it.
    fn face(
        &self,
        tile: &Tile<'_>,
        look: &Look,
        align: tiles_engine::Align,
        all: Option<&Intent>,
    ) -> Result<(tiles_engine::Scene, Face), Refusal> {
        // A scorecard among others may be a tile narrower than a card.
        let least = if align.compact {
            tiles_engine::MIN_TILE
        } else {
            tiles_engine::MIN_WIDTH
        };
        let opts = tiles_engine::Options {
            width: look
                .width_css(tile.cols)
                .clamp(least, tiles_engine::MAX_WIDTH),
            theme: look.theme,
            cell_height: Some(look.cell_height_css().clamp(1.0, 200.0)),
        };
        let intent = tile.intent;
        let notes = intent.notes.clone();
        let refusal = |e| match e {
            tiles_engine::RenderError::Intent(i) => Refusal::Intent(within(tile.key, i)),
            tiles_engine::RenderError::Engine(e) => Refusal::Internal(e),
        };
        let mut notes = notes;
        let lay = |intent: &Intent| match all {
            Some(all) => self.engine.scene_keeping(intent, all, &opts, align),
            None => self.engine.scene_aligned(intent, &opts, align),
        };
        let scene = match lay(intent) {
            // A note with no room beside its mark is left out, not refused.
            Err(tiles_engine::RenderError::Intent(e)) if e.key == "note" => {
                notes.push("The note found no room beside its mark, so Tiles left it out.".into());
                let bare = Intent {
                    note: None,
                    ..intent.clone()
                };
                lay(&bare).map_err(refusal)?
            }
            other => other.map_err(refusal)?,
        };
        let mut seen = std::collections::HashSet::new();
        let mut values = Vec::new();
        let hover = |i: &&tiles_engine::scene::Item| {
            matches!(
                i.part,
                tiles_engine::scene::Part::Mark | tiles_engine::scene::Part::Hit
            )
        };
        // A flow's last-stage node bar has a tip but no row (ADR-169), and no
        // other value states its count and share, so a flow lists it too.
        let listed = |i: &tiles_engine::scene::Item| i.datum.is_some() || scene.form == "flow";
        for item in scene.items.iter().filter(hover) {
            if let Some(tip) = &item.tip
                && listed(item)
                && seen.insert((item.datum, tip.clone()))
            {
                values.push(tip.replace('\n', " · "));
            }
        }
        values.dedup();
        let face = Face {
            title: intent.title.clone(),
            form: scene.form.clone(),
            values,
            notes,
            fetched: None,
        };
        Ok((scene, face))
    }
}

impl EnginePainter {
    /// [`EnginePainter::row_layout`] without the aligns.
    #[cfg(test)]
    pub(super) fn row_faces(
        &self,
        row: &[Tile<'_>],
        look: &Look,
        among: bool,
    ) -> Result<Vec<(tiles_engine::Scene, Face)>, Refusal> {
        Ok(self
            .row_layout(
                row,
                look,
                Set {
                    among,
                    ..Set::default()
                },
                &super::compare::shared(&[row.to_vec()]).concat(),
            )?
            .into_iter()
            .map(|(scene, face, _)| (scene, face))
            .collect())
    }

    /// Lays out one row's cards so their parts line up across it: alone
    /// first, then each with the row's most title and subtitle lines, then
    /// each as tall as the tallest. A card among others (`among`) has no
    /// default subtitle, and a scorecard among them is compact. Each card
    /// comes with the [`tiles_engine::Align`] it was laid out with, so it
    /// can be laid out again the same way. `set` is how the line is set.
    fn row_layout(
        &self,
        row: &[Tile<'_>],
        look: &Look,
        set: Set,
        shared: &[super::compare::Shared],
    ) -> Result<Line, Refusal> {
        let Set {
            among,
            dense,
            shorter,
            height,
        } = set;
        let compact: Vec<bool> = row
            .iter()
            .map(|t| {
                among
                    && self
                        .engine
                        .form(&t.intent.form)
                        .is_ok_and(tiles_engine::Form::is_scorecard)
            })
            .collect();
        // What a change is against stands under it in every tile of a row
        // where one tile is too narrow: for it beside the change on a
        // pane's page (ADR-221), for a card that stands alone elsewhere.
        let narrow = |t: &Tile<'_>| {
            let least = if dense {
                self.engine
                    .tile_width_beside(t.intent, &tiles_engine::Options::default())
                    .unwrap_or(tiles_engine::MIN_WIDTH)
            } else {
                tiles_engine::MIN_WIDTH
            };
            look.width_css(t.cols) < least
        };
        let under = row.iter().zip(&compact).any(|(t, c)| *c && narrow(t));
        // A plot's card takes the height asked; a table or a scorecard
        // beside it is only as tall as the line.
        let asked = |t: &Tile<'_>| {
            height.filter(|_| {
                self.engine
                    .form(&t.intent.form)
                    .is_ok_and(tiles_engine::Form::has_plot)
            })
        };
        let mut align: Vec<tiles_engine::Align> = row
            .iter()
            .zip(&compact)
            .map(|(t, compact)| tiles_engine::Align {
                compact: *compact,
                under,
                among,
                dense,
                shorter,
                height: asked(t),
                ..tiles_engine::Align::default()
            })
            .collect();
        for (a, shared) in align.iter_mut().zip(shared) {
            shared.set(a);
        }
        let lay = |align: &[tiles_engine::Align]| {
            row.iter()
                .zip(align)
                .map(|(t, a)| self.face(t, look, *a, None).map(|(s, f)| (s, f, *a)))
                .collect::<Result<Vec<_>, Refusal>>()
        };
        let faces = lay(&align)?;
        if row.len() < 2 {
            return Ok(faces);
        }
        let lines = |part: tiles_engine::scene::Part| {
            faces
                .iter()
                .map(|(s, _, _)| s.items.iter().filter(|i| i.part == part).count())
                .max()
                .unwrap_or(0)
        };
        let (title, subtitle) = (
            lines(tiles_engine::scene::Part::Title),
            lines(tiles_engine::scene::Part::Subtitle),
        );
        for a in &mut align {
            a.title_lines = title;
            a.subtitle_lines = subtitle;
        }
        let faces = lay(&align)?;
        let faces = if look.beside {
            let foot = |((s, _, _), t): (&(tiles_engine::Scene, Face, _), &Tile<'_>)| {
                super::compare::stands(&t.intent.form).then_some(s.plot.bottom)
            };
            let feet: Vec<Option<f32>> = faces.iter().zip(row).map(foot).collect();
            for (a, drop) in align.iter_mut().zip(super::compare::drops(&feet)) {
                a.drop = drop;
            }
            lay(&align)?
        } else {
            faces
        };
        let tallest = faces.iter().map(|(s, _, _)| s.height).fold(0.0, f32::max);
        if faces.iter().all(|(s, _, _)| tallest - s.height < 0.5) {
            return Ok(faces);
        }
        for a in &mut align {
            a.min_height = tallest;
        }
        lay(&align)
    }
}

/// A line's cards laid out, each with what it shows and how it lined up.
type Line = Vec<(tiles_engine::Scene, Face, tiles_engine::Align)>;

/// The fewest rows a pane keeps of a plot it shortens to fit its page:
/// of a card that stands alone (ADR-204), and of one on a page of several
/// (ADR-221).
const PLOT_ROWS: f32 = 6.0;
const DENSE_PLOT_ROWS: f32 = 4.0;

/// How a line of cards is set.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Set {
    /// One of several cards: no default subtitle, a scorecard compact.
    among: bool,
    /// On a pane's page of several cards, on its closer measures
    /// ([`tiles_engine::Align::dense`]).
    dense: bool,
    /// The CSS pixels each plot is shorter by
    /// ([`tiles_engine::Align::shorter`]).
    shorter: f32,
    /// The height each plot's card is asked to stand at
    /// ([`tiles_engine::Align::height`]).
    height: Option<f32>,
}

/// What a call's cards are laid out on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    /// The chat: the heading gives rows to its cards.
    Chat,
    /// The interactive pane, with `view` rows for its page where the
    /// page is to fit them ([`EnginePainter::fit_page`]).
    Pane {
        /// The rows the pane has for its page.
        view: Option<u16>,
    },
}

/// One card of a call laid out and placed, not yet drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidCard {
    /// The card's scene.
    pub scene: tiles_engine::Scene,
    /// How it lined up with its row; `None` for the dashboard's heading.
    pub align: Option<tiles_engine::Align>,
    /// What it shows, for the result text; `None` for the heading.
    pub face: Option<Face>,
    /// Its left edge in CSS pixels.
    pub x: f32,
    /// Its top edge in CSS pixels.
    pub y: f32,
    /// Its top-left cell: column, row.
    pub at: (u16, u16),
    /// Columns and rows it covers.
    pub cells: (u16, u16),
}

/// A call's cards laid out and placed: the heading first when there is
/// one, then row by row, left to right.
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    /// The cards.
    pub cards: Vec<LaidCard>,
    /// Columns and rows the whole picture covers.
    pub cells: (u16, u16),
}

impl EnginePainter {
    /// Lays out one card again as it was laid out among its row, with
    /// `align` from [`LaidCard::align`].
    ///
    /// # Errors
    ///
    /// The intent breaks a form rule.
    pub fn lay_card(
        &self,
        tile: &Tile<'_>,
        look: &Look,
        align: tiles_engine::Align,
    ) -> Result<tiles_engine::Scene, Refusal> {
        self.face(tile, look, align, None).map(|(scene, _)| scene)
    }

    /// [`EnginePainter::lay_card`] for a card that hides some of the
    /// series of `all`, the intent it was drawn from, through its legend:
    /// each series left keeps the colour it has on `all` (ADR-214).
    ///
    /// # Errors
    ///
    /// The intent breaks a form rule.
    pub fn lay_card_keeping(
        &self,
        tile: &Tile<'_>,
        all: &Intent,
        look: &Look,
        align: tiles_engine::Align,
    ) -> Result<tiles_engine::Scene, Refusal> {
        self.face(tile, look, align, Some(all))
            .map(|(scene, _)| scene)
    }

    /// Lays out and places a call's cards as [`Painter::paint`] does, without
    /// drawing them, for a surface that draws each card on its own.
    ///
    /// # Errors
    ///
    /// An intent breaks a form rule.
    pub fn lay_out(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<Laid, Refusal> {
        self.place(rows, heading, look, On::Chat)
    }

    /// [`EnginePainter::lay_out`] for the interactive pane, its heading
    /// laid out as the pane draws it, with room for a focused value's chip
    /// (ADR-070). A page of several cards is set dense (ADR-221), and a
    /// page too tall for `view` rows has its plots shortened until it fits
    /// where they have the rows to give ([`EnginePainter::fit_page`]).
    ///
    /// # Errors
    ///
    /// An intent breaks a form rule.
    pub fn lay_out_pane(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
        view: Option<u16>,
    ) -> Result<Laid, Refusal> {
        self.place(rows, heading, look, On::Pane { view })
    }

    /// Shortens the plots of `lines` so a pane's page fits `view` rows,
    /// where its plots have the rows to give: a row at a time off the
    /// tallest line that has one, so the lines end as even as they can;
    /// every plot of a line by the same, and no text smaller. A page of
    /// several cards is fitted however far it is over, no plot under
    /// [`DENSE_PLOT_ROWS`] rows, and each of its shortened lines then
    /// stands at its whole rows, its plots taking what the rows leave
    /// (ADR-211, ADR-221). A card that stands alone is only shortened,
    /// where it is over by a quarter of the view at the most, its plot
    /// never under [`PLOT_ROWS`] rows (ADR-204). A page its plots cannot
    /// bring to fit is left whole and scrolls. `above` is the rows over the
    /// first line.
    fn fit_page(
        &self,
        rows: &[Vec<Tile<'_>>],
        lines: &mut [Line],
        (look, set): (&Look, Set),
        (above, view): (u16, u16),
        shared: &[Vec<super::compare::Shared>],
    ) {
        let cell = look.cell_height_css();
        let rows_of = |line: &Line| {
            line.iter()
                .map(|(s, _, _)| cell_rows(s.height, cell))
                .max()
                .unwrap_or(0)
        };
        let now: Vec<u16> = lines.iter().map(rows_of).collect();
        let total = now.iter().fold(above, |a, r| a.saturating_add(*r));
        let over = total.saturating_sub(view);
        let (floor, far) = if set.dense {
            (
                (DENSE_PLOT_ROWS * cell).max(tiles_engine::DENSE_PLOT),
                false,
            )
        } else {
            (
                (PLOT_ROWS * cell).max(tiles_engine::MIN_PLOT),
                over > view / 4,
            )
        };
        let most = self.engine.plot_height() - floor;
        if over == 0 || far || most <= 0.0 {
            return;
        }
        let lay = |i: usize, shorter: f32, height: Option<f32>| {
            let set = Set {
                shorter,
                height,
                ..set
            };
            self.row_layout(
                &rows[i],
                look,
                set,
                shared.get(i).map_or(&[], Vec::as_slice),
            )
            .ok()
        };
        let plots = |row: &[Tile<'_>]| {
            row.iter().any(|t| {
                self.engine
                    .form(&t.intent.form)
                    .is_ok_and(tiles_engine::Form::has_plot)
            })
        };
        // The fewest rows each line can take: with its plots at their
        // shortest.
        let least: Vec<u16> = (0..rows.len())
            .map(
                |i| match plots(&rows[i]).then(|| lay(i, most, None)).flatten() {
                    Some(line) => rows_of(&line).min(now[i]),
                    None => now[i],
                },
            )
            .collect();
        let mut want = now.clone();
        for _ in 0..over {
            let tallest = (0..want.len())
                .filter(|&i| want[i] > least[i])
                .max_by_key(|&i| (want[i], std::cmp::Reverse(i)));
            let Some(i) = tallest else {
                return;
            };
            want[i] -= 1;
        }
        let mut fitted = Vec::new();
        for i in (0..rows.len()).filter(|&i| want[i] < now[i]) {
            // A plot shorter by the rows to lose can leave its card a row
            // over, where the card had rounded up to its cells by less: a
            // line of a page of several is then laid out a row shorter.
            let mut shorter = (f32::from(now[i] - want[i]) * cell).min(most);
            let line = loop {
                match lay(i, shorter, None) {
                    Some(line) if rows_of(&line) <= want[i] => break line,
                    Some(_) if set.dense && shorter < most => {
                        shorter = (shorter + cell).min(most);
                    }
                    _ => return,
                }
            };
            // A line of a page of several at its whole rows: its plots take
            // what they leave.
            let exact = set
                .dense
                .then(|| lay(i, shorter, Some(f32::from(want[i]) * cell)))
                .flatten()
                .filter(|exact| rows_of(exact) == want[i]);
            fitted.push((i, exact.unwrap_or(line)));
        }
        for (i, line) in fitted {
            lines[i] = line;
        }
    }

    /// What each card of a call shares with others. Where bars begin, and
    /// how long they can be from there, take a layout each to know.
    fn shared(
        &self,
        rows: &[Vec<Tile<'_>>],
        look: &Look,
        set: Set,
    ) -> Result<Vec<Vec<super::compare::Shared>>, Refusal> {
        use super::compare;
        if !look.beside {
            return Ok(Vec::new());
        }
        let mut shared = compare::shared(rows);
        if !compare::any_bars(rows, &shared) {
            return Ok(shared);
        }
        for pass in 0..2 {
            let mut plots = Vec::new();
            for (row, shared) in rows.iter().zip(&shared) {
                for (scene, _, _) in self.row_layout(row, look, set, shared)? {
                    let long = if pass == 0 {
                        f32::MAX
                    } else {
                        scene.plot.width()
                    };
                    plots.push((scene.plot.left, long));
                }
            }
            compare::bars(rows, &mut shared, &plots);
        }
        Ok(shared)
    }

    fn place(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
        on: On,
    ) -> Result<Laid, Refusal> {
        let cell = (look.width_css(1), look.cell_height_css());
        let theme = look.theme;
        let mut cards = Vec::new();
        let mut sizes = Vec::new();
        let among = rows.iter().map(Vec::len).sum::<usize>() > 1;
        // A pane's page of several cards is set dense (ADR-221).
        let set = Set {
            among,
            dense: among && matches!(on, On::Pane { .. }),
            ..Set::default()
        };
        let cell_rows = |height: f32| cell_rows(height, cell.1);
        if let Some(h) = heading {
            let cols = rows
                .iter()
                .map(|r| board::span(&r.iter().map(|t| t.cols).collect::<Vec<_>>()))
                .max()
                .unwrap_or(0);
            let opts = tiles_engine::Options {
                width: rows
                    .iter()
                    .map(|r| cards_right(r, look))
                    .fold(0.0, f32::max)
                    .clamp(tiles_engine::MIN_WIDTH, tiles_engine::MAX_BOARD),
                theme,
                cell_height: Some(look.cell_height_css().clamp(1.0, 200.0)),
            };
            let scene = if matches!(on, On::Pane { .. }) {
                self.engine
                    .pane_heading(&h.title, h.note.as_deref(), None, &opts)
            } else {
                let give = f32::from(h.give) * cell.1;
                self.engine
                    .short_heading(&h.title, h.note.as_deref(), give, &opts)
            };
            sizes.push(vec![(cols, cell_rows(scene.height))]);
            cards.push((scene, None, None));
        }
        let shared = self.shared(rows, look, set)?;
        let mut lines = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            lines.push(self.row_layout(
                row,
                look,
                set,
                shared.get(i).map_or(&[], Vec::as_slice),
            )?);
        }
        if let On::Pane { view: Some(view) } = on {
            let above = sizes.iter().flatten().map(|(_, r)| *r).sum();
            self.fit_page(rows, &mut lines, (look, set), (above, view), &shared);
        }
        for (row, laid) in rows.iter().zip(lines) {
            let mut size = Vec::new();
            for (tile, (scene, face, align)) in row.iter().zip(laid) {
                size.push((tile.cols, cell_rows(scene.height)));
                cards.push((scene, Some(face), Some(align)));
            }
            sizes.push(size);
        }
        let (at, cells) = board::place(&sizes);
        let cards = cards
            .into_iter()
            .zip(at.into_iter().flatten())
            .zip(sizes.into_iter().flatten())
            .map(|(((scene, face, align), (col, row)), size)| LaidCard {
                x: f32::from(col) * cell.0,
                y: f32::from(row) * cell.1,
                scene,
                align,
                face,
                at: (col, row),
                cells: size,
            })
            .collect();
        Ok(Laid { cards, cells })
    }
}

/// The rows a card `height` CSS pixels tall covers in cells `cell` tall:
/// the engine snaps a height to whole cells.
fn cell_rows(height: f32, cell: f32) -> u16 {
    let rows = whole(f64::from(height / cell - 0.01).ceil(), u32::from(u16::MAX));
    u16::try_from(rows).unwrap_or(u16::MAX)
}

/// Where a row's last card ends, in CSS pixels: a card is drawn no wider
/// than [`tiles_engine::MAX_WIDTH`], however many columns it has.
fn cards_right(row: &[Tile<'_>], look: &Look) -> f32 {
    let Some((last, before)) = row.split_last() else {
        return 0.0;
    };
    let before: u16 = before.iter().map(|t| t.cols + board::GAP_COLS).sum();
    look.width_css(before) + look.width_css(last.cols).min(tiles_engine::MAX_WIDTH)
}

/// The engine's forms as the tool lists them, read without loading a font
/// or a token ([`tiles_engine::listed_forms`]): the same entries, in the
/// same order, as [`EnginePainter::forms`] gives, for a caller that draws
/// nothing. `tiles run` lists them before it starts a harness, and an
/// engine made only for that loaded the system's fonts at every start.
///
/// # Errors
///
/// When a form fails to parse or check.
pub fn forms() -> Result<Vec<FormEntry>, String> {
    tiles_engine::listed_forms()
        .map(|forms| entries(&forms))
        .map_err(|e| e.to_string())
}

/// `forms` as the tool lists them.
fn entries(forms: &[tiles_engine::Form]) -> Vec<FormEntry> {
    forms
        .iter()
        .map(|f| FormEntry {
            name: f.name.clone(),
            summary: f.summary.clone(),
            roles: f
                .roles
                .iter()
                .map(|r| RoleEntry {
                    name: r.name.clone(),
                    required: r.required,
                    doc: r.doc.clone(),
                })
                .collect(),
        })
        .collect()
}

impl Painter for EnginePainter {
    fn forms(&self) -> Vec<FormEntry> {
        entries(self.engine.forms())
    }

    fn mend(&self, intent: &mut Intent) {
        self.engine.mend(intent);
    }

    fn scorecard(&self, intent: &Intent) -> bool {
        self.engine
            .form(&intent.form)
            .is_ok_and(tiles_engine::Form::is_scorecard)
    }

    fn table(&self, intent: &Intent) -> bool {
        self.engine
            .form(&intent.form)
            .is_ok_and(tiles_engine::Form::is_table)
    }

    fn trend(&self, intent: &Intent) -> bool {
        self.engine
            .form(&intent.form)
            .is_ok_and(tiles_engine::Form::is_trend)
    }

    fn tile(&self, intent: &Intent) -> u16 {
        if !self.scorecard(intent) {
            return 0;
        }
        let width = self
            .engine
            .tile_width(intent, &tiles_engine::Options::default())
            .unwrap_or(tiles_engine::MIN_WIDTH);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Under MAX_WIDTH.
        let px = width.ceil().clamp(0.0, tiles_engine::MAX_WIDTH) as u16;
        px
    }

    fn fit(&self, intent: &Intent, among: bool) -> Result<Fit, IntentError> {
        self.engine.form(&intent.form).map(|f| {
            let fit = f.fit(intent);
            if among && f.is_scorecard() {
                Fit {
                    ideal: fit.min,
                    max: fit.min,
                    ..fit
                }
            } else {
                fit
            }
        })
    }

    fn paint(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<Painted, Refusal> {
        let laid = self.lay_out(rows, heading, look)?;
        let cells = laid.cells;
        let faces = laid.cards.iter().filter_map(|c| c.face.clone()).collect();
        let tiles: Vec<tiles_engine::Placed> = laid
            .cards
            .into_iter()
            .map(|c| tiles_engine::Placed {
                scene: c.scene,
                x: c.x,
                y: c.y,
            })
            .collect();
        let board = tiles_engine::Board {
            width: tiles
                .iter()
                .map(|t| t.x + t.scene.width)
                .fold(0.0, f32::max),
            height: tiles
                .iter()
                .map(|t| t.y + t.scene.height)
                .fold(0.0, f32::max),
            tiles,
        };
        let png = self
            .engine
            .board_png(&board, look.scale)
            .map_err(|e| Refusal::Internal(e.to_string()))?;
        // The entrance is drawn at half the card's resolution, a quarter of
        // its bytes, so it reaches the terminal fast; it plays for under a
        // second before the crisp card takes over. Its last frame is the
        // settled picture at that resolution.
        let frames = if look.frames >= 2 {
            let scale = (look.scale / 2.0).max(0.5);
            // At 60 fps three frames to each of main's (ADR-104).
            let drawn = self
                .engine
                .board_entrance_paced(&board, scale, look.entrance, look.split);
            let mut frames = drawn.map_err(|e| Refusal::Internal(e.to_string()))?;
            frames.push(
                self.engine
                    .board_png(&board, scale)
                    .map_err(|e| Refusal::Internal(e.to_string()))?,
            );
            frames
        } else {
            Vec::new()
        };
        let frame_ms = whole(
            f64::from(self.engine.tokens().motion.frame_ms) / f64::from(look.split.max(1)),
            1000,
        );
        Ok(Painted {
            png,
            width_px: whole(f64::from(board.width * look.scale), 1 << 16),
            height_px: whole(f64::from(board.height * look.scale), 1 << 16),
            cells,
            faces,
            frames,
            frame_ms,
        })
    }

    fn cells(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<(u16, u16), Refusal> {
        self.lay_out(rows, heading, look).map(|l| l.cells)
    }
}
