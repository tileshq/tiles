//! Drawing a call as one picture, fitted to the terminal.

use tiles_intent::{Intent, IntentError};

use super::request::{asks, label, load, new_requests, requests};
use super::{
    Asked, Drawn, Fetch, Heading, Look, MIN_SCALE, Painted, Painter, Refusal, Tile, whole,
};
use crate::board;

/// The sentence for each asked row that went on more lines than one.
fn split_note(split: &[board::Split], rows: usize, term_cols: u16) -> Option<String> {
    let notes: Vec<String> = split
        .iter()
        .map(|s| {
            let which = if rows > 1 {
                format!("Row {}'s {} cards", s.row + 1, s.cards)
            } else {
                format!("The {} cards", s.cards)
            };
            let how = if s.lines == s.cards {
                "stacked them one above the other".to_string()
            } else {
                format!("put them on {} lines", s.lines)
            };
            format!(
                "{which} need at least {} columns side by side and this terminal has \
                 {term_cols}, so Tiles {how}.",
                s.need
            )
        })
        .collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

/// Parses a call Tiles drew and saved, fetches its rows, sizes and draws it
/// again. Several cards under `row` and `rows` come out as one picture,
/// packed to the terminal's width ([`board::plan`]), with the `dashboard`
/// heading above them when the call has one.
pub(super) fn draw(
    json: &str,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
    look: &Look,
) -> Result<Drawn, Refusal> {
    drawn(
        requests(json).map_err(Refusal::Intent)?,
        painter,
        fetch,
        look,
    )
}

/// Parses a new call and draws it as [`draw`] does: several cards always
/// under their `dashboard` title ([`new_requests`], ADR-202).
pub(super) fn draw_new(
    json: &str,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
    look: &Look,
) -> Result<Drawn, Refusal> {
    drawn(
        new_requests(json).map_err(Refusal::Intent)?,
        painter,
        fetch,
        look,
    )
}

/// Fetches the rows of the cards `asked` for, sizes and draws them.
fn drawn(
    mut asked: Asked,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
    look: &Look,
) -> Result<Drawn, Refusal> {
    let shape: Vec<usize> = asked.rows.iter().map(Vec::len).collect();
    let rows = std::mem::take(&mut asked.rows);
    let (keys, mut intents, tables) = load(rows, painter, fetch)?;
    let noted = asked.heading.as_ref().is_some_and(|h| h.note.is_some());
    label(&mut intents, asked.heading.as_mut(), &tables);
    let among = intents.len() > 1;
    // A lone card of a form whose floors are set in columns is laid out at
    // least `COLUMN_CSS` a column, whatever the terminal's cell.
    let floored = look.in_columns();
    let look = match intents.as_slice() {
        [one] if painter.fit(one, false).is_ok_and(|f| f.wide) => &floored,
        _ => look,
    };
    let headed = asked.heading.is_some();
    let lay = |intents: &[Intent], heading: Option<&Heading>| {
        picture(intents, &keys, &shape, heading, painter, look)
    };
    let (mut plan, mut art, dropped) = lay(&intents, asked.heading.as_ref())?;
    let mut heading = asked.heading;
    let dashboard = heading.as_ref().map(|h| h.title.clone());
    let mut unheaded = None;
    if let Some(tall) = dropped {
        let mut moved = false;
        if let Some(build) = heading.take().and_then(|h| h.note).filter(|_| !noted) {
            for (intent, fetched) in intents.iter_mut().zip(&tables) {
                if fetched.is_some() && intent.subtitle.is_none() {
                    intent.subtitle = Some(build.clone());
                    moved = true;
                }
            }
            // The build stays in the picture, or the dashboard is refused
            // as with its heading whole.
            if !moved {
                return Err(too_tall(&shape, tall));
            }
            (plan, art, _) = lay(&intents, None)?;
        }
        unheaded = Some(format!(
            "The dashboard's heading took it over the {} rows a picture may cover in this \
             terminal, so Tiles drew its cards without it{}.",
            tiles_term::block::MAX_ROWS,
            if moved {
                ", and put its note, the build their rows were read from, as the subtitle \
                 of each card read from that build that had none"
            } else {
                ""
            }
        ));
    }
    let order: Vec<usize> = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
    for (face, i) in art.faces.iter_mut().zip(&order) {
        face.fetched = tables[*i].as_ref().map(|f| f.origin.clone());
    }
    if (among || headed) && art.cells.1 > tiles_term::block::MAX_ROWS {
        return Err(too_tall(&shape, art.cells.1));
    }
    let mut stacked = split_note(
        &plan.split,
        if plan.moved { 2 } else { shape.len() },
        look.term_cols,
    );
    if plan.moved {
        let note = "Tiles put the scorecards in a row of their own above the charts, so each \
                    card keeps its own height."
            .to_string();
        stacked = Some(stacked.map_or_else(|| note.clone(), |s| format!("{note} {s}")));
    }
    Ok(Drawn {
        art,
        stacked,
        notes: asked.notes,
        unheaded,
        dashboard,
        tables,
        heading: heading.map(|h| h.title),
        lines: plan.rows.len(),
    })
}

/// The refusal of a call whose cards stack `rows` tall, over the rows a
/// picture may cover.
fn too_tall(shape: &[usize], rows: u16) -> Refusal {
    Refusal::Intent(IntentError::new(
        if shape.len() > 1 { "rows" } else { "row" },
        format!(
            "the cards stack {rows} rows tall in this terminal, over {}",
            tiles_term::block::MAX_ROWS
        ),
        "draw fewer cards in this call",
    ))
}

/// The cards packed to the terminal's width and painted, on fewer cells
/// where the picture is taller than the rows it may take
/// ([`Look::most_rows`]), with `heading`
/// above them where it keeps the picture within the rows it may cover
/// (ADR-138): its bar gives back the rows it is over, and no more, and
/// where even its least bar cannot, the cards are painted without it.
/// Where they were, the rows the picture with its heading whole took come
/// last.
fn picture(
    intents: &[Intent],
    keys: &[String],
    shape: &[usize],
    heading: Option<&Heading>,
    painter: &dyn Painter,
    look: &Look,
) -> Result<(board::Plan, Painted, Option<u16>), Refusal> {
    let asks = asks(intents, keys, shape, painter, look)?;
    let plan = board::plan(&asks, look);
    let rows: Vec<Vec<Tile<'_>>> = plan
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|(i, cols)| Tile {
                    intent: &intents[*i],
                    cols: *cols,
                    key: &keys[*i],
                })
                .collect()
        })
        .collect();
    let charts: usize = rows.iter().map(Vec::len).sum();
    let fitted = |tall: u16, heading: Option<&Heading>| match look.most_rows(charts) {
        Some(most) => fit_rows(tall, &rows, heading, painter, look, most),
        None => Ok((tall, 1.0)),
    };
    let unfitted = painter.cells(&rows, heading, look)?.1;
    let (tall, zoom) = fitted(unfitted, heading)?;
    let Some(whole) = heading.filter(|_| tall > tiles_term::block::MAX_ROWS) else {
        return Ok((plan, paint_at(&rows, heading, painter, look, zoom)?, None));
    };
    let short = |over: u16| Heading {
        give: over.saturating_sub(tiles_term::block::MAX_ROWS),
        ..whole.clone()
    };
    // The rows over at the terminal's own cells, so that a dashboard its
    // bar brings within 99 rows is drawn with no fit to the window at all.
    let crisp = short(unfitted);
    if painter.cells(&rows, Some(&crisp), look)?.1 <= tiles_term::block::MAX_ROWS {
        return Ok((plan, painter.paint(&rows, Some(&crisp), look)?, None));
    }
    // Else the rows over at the cells it was fitted to: the same cards on
    // the same cells, under a heading that many rows shorter.
    if zoom > 1.0 {
        let (fewer, larger) = zoomed(&rows, look, zoom);
        let tight = short(tall);
        if painter.cells(&fewer, Some(&tight), &larger)?.1 <= tiles_term::block::MAX_ROWS {
            return Ok((plan, painter.paint(&fewer, Some(&tight), &larger)?, None));
        }
    }
    let (_, zoom) = fitted(painter.cells(&rows, None, look)?.1, None)?;
    Ok((
        plan,
        paint_at(&rows, None, painter, look, zoom)?,
        Some(tall),
    ))
}

/// The zoom at which a picture `tall` rows is drawn smaller when it is
/// more than `most` rows tall: the same layout over fewer cells, as if
/// each cell were larger, so the terminal shows it whole. The pixels stay
/// as sharp; only the cells change (a single chart held to rows has the
/// pixels of its cells, [`zoomed`]). The rows it covers at that zoom come
/// first; the zoom is 1 where it was not drawn smaller. Only its layout is
/// measured; nothing is painted.
fn fit_rows(
    tall: u16,
    rows: &[Vec<Tile<'_>>],
    heading: Option<&Heading>,
    painter: &dyn Painter,
    look: &Look,
    most: u16,
) -> Result<(u16, f32), Refusal> {
    let mut tall = tall;
    let mut zoom = 1.0_f32;
    // The engine snaps a height up to whole cells, so a first try can come
    // out a row over; a few more always settle it.
    for _ in 0..4 {
        if tall <= most {
            break;
        }
        zoom *= f32::from(tall) / f32::from(most);
        let (fewer, larger) = zoomed(rows, look, zoom);
        tall = painter.cells(&fewer, heading, &larger)?.1;
    }
    Ok((tall, zoom))
}

/// `rows` under `heading` painted at `zoom`, as [`fit_rows`] measured it.
fn paint_at(
    rows: &[Vec<Tile<'_>>],
    heading: Option<&Heading>,
    painter: &dyn Painter,
    look: &Look,
    zoom: f32,
) -> Result<Painted, Refusal> {
    if zoom > 1.0 {
        let (fewer, larger) = zoomed(rows, look, zoom);
        painter.paint(&fewer, heading, &larger)
    } else {
        painter.paint(rows, heading, look)
    }
}

/// `rows` and `look` at `zoom`: each cell that much larger, and each card
/// that many fewer columns. A single chart the session holds to rows
/// ([`Look::chart_rows`]) is painted smaller instead
/// ([`over_fewer_cells`]), on the same cells.
fn zoomed<'a>(rows: &[Vec<Tile<'a>>], look: &Look, zoom: f32) -> (Vec<Vec<Tile<'a>>>, Look) {
    let fewer = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|t| Tile {
                    cols: smaller(t.cols, zoom),
                    ..*t
                })
                .collect()
        })
        .collect();
    let held = look.chart_rows.is_some() && rows.iter().map(Vec::len).sum::<usize>() == 1;
    (fewer, over_fewer_cells(look, zoom, held))
}

/// `look` for the same layout over cells `zoom` times as large, so over
/// that many fewer of them: as sharp as it was, for the terminal to scale
/// to its cells. With `finer` it is painted at a scale that much smaller
/// instead, as far as the engine paints ([`MIN_SCALE`]), and only what is
/// left of `zoom` goes to larger cells: the picture then has the pixels of
/// the cells it covers, so a terminal that scales none shows it whole.
pub(super) fn over_fewer_cells(look: &Look, zoom: f32, finer: bool) -> Look {
    let by = if finer {
        zoom.min(look.scale / MIN_SCALE).max(1.0)
    } else {
        1.0
    };
    let larger = zoom / by;
    Look {
        scale: (look.scale / by).max(MIN_SCALE),
        cell_px: (look.cell_px.0 * larger, look.cell_px.1 * larger),
        ..*look
    }
}

/// `cols` over `zoom`, rounded up so the card keeps at least its width.
fn smaller(cols: u16, zoom: f32) -> u16 {
    let fewer = whole(
        f64::from(f32::from(cols) / zoom).ceil(),
        u32::from(u16::MAX),
    );
    u16::try_from(fewer).unwrap_or(cols).max(1)
}
