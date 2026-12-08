//! Drawing a call as one picture, fitted to the terminal.

use tiles_intent::{Intent, IntentError};

use super::request::{asks, label, load, requests};
use super::{Drawn, Fetch, Heading, Look, Painted, Painter, Refusal, Tile, whole};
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

/// Parses the call, fetches its rows, sizes and draws it. Several
/// cards under `row` and `rows` come out as one picture, packed to the
/// terminal's width ([`board::plan`]), with the `dashboard` heading above
/// them.
pub(super) fn draw(
    json: &str,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
    look: &Look,
) -> Result<Drawn, Refusal> {
    let mut asked = requests(json).map_err(Refusal::Intent)?;
    let shape: Vec<usize> = asked.rows.iter().map(Vec::len).collect();
    let rows = std::mem::take(&mut asked.rows);
    let (keys, mut intents, tables) = load(rows, painter, fetch)?;
    let noted = asked.heading.as_ref().is_some_and(|h| h.note.is_some());
    label(&mut intents, asked.heading.as_mut(), &tables);
    let among = intents.len() > 1;
    let headed = asked.heading.is_some();
    let lay = |intents: &[Intent], heading: Option<&Heading>| {
        picture(intents, &keys, &shape, heading, painter, look)
    };
    let (mut plan, mut art, dropped) = lay(&intents, asked.heading.as_ref())?;
    let mut heading = asked.heading;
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
        asked.notes.push(format!(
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

/// The cards packed to the terminal's width and painted, with `heading`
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
    let asks = asks(
        intents,
        keys,
        shape,
        painter,
        #[cfg(feature = "compose")]
        look,
    )?;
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
    let fitted = |art: Painted, heading: Option<&Heading>| match look.card_rows() {
        Some(most) => fit_rows(art, &rows, heading, painter, look, most),
        None => Ok((art, 1.0)),
    };
    let first = painter.paint(&rows, heading, look)?;
    let unfitted = first.cells.1;
    let (art, zoom) = fitted(first, heading)?;
    let Some(whole) = heading.filter(|_| art.cells.1 > tiles_term::block::MAX_ROWS) else {
        return Ok((plan, art, None));
    };
    let short = |over: u16, rows: &[Vec<Tile<'_>>], look: &Look| {
        let give = over.saturating_sub(tiles_term::block::MAX_ROWS);
        painter.paint(
            rows,
            Some(&Heading {
                give,
                ..whole.clone()
            }),
            look,
        )
    };
    // The rows over at the terminal's own cells, so that a dashboard its
    // bar brings within 99 rows is drawn with no fit to the window at all.
    let crisp = short(unfitted, &rows, look)?;
    if crisp.cells.1 <= tiles_term::block::MAX_ROWS {
        return Ok((plan, crisp, None));
    }
    // Else the rows over at the cells it was fitted to: the same cards on
    // the same cells, under a heading that many rows shorter.
    if zoom > 1.0 {
        let (fewer, larger) = zoomed(&rows, look, zoom);
        let tight = short(art.cells.1, &fewer, &larger)?;
        if tight.cells.1 <= tiles_term::block::MAX_ROWS {
            return Ok((plan, tight, None));
        }
    }
    let (bare, _) = fitted(painter.paint(&rows, None, look)?, None)?;
    Ok((plan, bare, Some(art.cells.1)))
}

/// `art` drawn smaller when it is more than `most` rows tall: the same
/// layout over fewer cells, as if each cell were larger, so the terminal
/// shows it whole. The pixels stay as sharp; only the cells change. The
/// zoom it was drawn at comes last, 1 where it was not.
fn fit_rows(
    art: Painted,
    rows: &[Vec<Tile<'_>>],
    heading: Option<&Heading>,
    painter: &dyn Painter,
    look: &Look,
    most: u16,
) -> Result<(Painted, f32), Refusal> {
    let mut art = art;
    let mut zoom = 1.0_f32;
    // The engine snaps a height up to whole cells, so a first try can come
    // out a row over; a few more always settle it.
    for _ in 0..4 {
        if art.cells.1 <= most {
            break;
        }
        zoom *= f32::from(art.cells.1) / f32::from(most);
        let (fewer, larger) = zoomed(rows, look, zoom);
        art = painter.paint(&fewer, heading, &larger)?;
    }
    Ok((art, zoom))
}

/// `rows` and `look` at `zoom`: each cell that much larger, and each card
/// that many fewer columns.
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
    let larger = Look {
        cell_px: (look.cell_px.0 * zoom, look.cell_px.1 * zoom),
        ..*look
    };
    (fewer, larger)
}

/// `cols` over `zoom`, rounded up so the card keeps at least its width.
fn smaller(cols: u16, zoom: f32) -> u16 {
    let fewer = whole(
        f64::from(f32::from(cols) / zoom).ceil(),
        u32::from(u16::MAX),
    );
    u16::try_from(fewer).unwrap_or(cols).max(1)
}
