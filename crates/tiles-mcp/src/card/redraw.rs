//! Drawing a saved card again: in a new theme, in place or as a new card.

use std::path::PathBuf;
use std::time::Instant;

use super::draw::{draw, over_fewer_cells};
use super::save::save;
use super::{Card, Drawn, Fetched, Look, Painter, Query, Theme, cells_of};
use crate::cache::Cache;

/// Where each card of saved call `saved` got its rows: the origin Tiles
/// fetched them from, or `None` for rows the model sent. A call file
/// written before the warehouse says `omni`, and one written before
/// ADR-027 says so by the rows it holds.
fn origins(saved: &serde_json::Value) -> Vec<Option<String>> {
    let list = |k: &str| saved.get(k).and_then(serde_json::Value::as_array);
    if let Some(fetched) = list("fetched") {
        return fetched
            .iter()
            .map(|v| v.as_str().map(|o| tiles_term::sanitize::line(o, 40)))
            .collect();
    }
    let omni = |hit: fn(&serde_json::Value) -> bool, k: &str| {
        list(k).map(|a| {
            a.iter()
                .map(|v| hit(v).then(|| "Omni".to_string()))
                .collect()
        })
    };
    omni(|v| v.as_bool() == Some(true), "omni")
        .or_else(|| omni(|v| !v.is_null(), "tables"))
        .unwrap_or_default()
}

/// Whether saved call `saved` drew a card from fetched rows.
fn from_fetched(saved: &serde_json::Value) -> bool {
    origins(saved).iter().any(Option::is_some)
}

/// Whether card `id` was drawn from fetched rows this process does not
/// hold, so only the session that fetched them can draw it again (ADR-027).
#[must_use]
pub fn needs_its_session(cache: &Cache, id: &str) -> bool {
    tiles_term::block::is_card_id(id)
        && !cache.holds(id)
        && cache.read_call(id).is_some_and(|c| from_fetched(&c))
}

/// Whether `card` was drawn from fetched rows: what [`needs_its_session`]
/// reads from its saved call, whose origins are its faces' `fetched`, so
/// once the drawing process lets go of it, it needs its session.
pub(super) fn drawn_from_fetched(card: &Card) -> bool {
    card.faces.iter().any(|f| f.fetched.is_some())
}

/// The tool arguments card `id` was drawn from, as JSON text, for `tiles
/// pane <id>`. The call file holds no fetched row (ADR-027), so a card drawn
/// from Omni or a warehouse is fetched again by whoever reads it.
///
/// # Errors
///
/// `id` is not a card id, or the cache has no call for it.
pub fn saved_call(cache: &Cache, id: &str) -> Result<String, String> {
    if !tiles_term::block::is_card_id(id) {
        return Err(format!(
            "\"{}\" is not a card id (six hex digits)",
            tiles_term::sanitize::line(id, 40)
        ));
    }
    cache
        .read_call(id)
        .and_then(|saved| saved.get("call").filter(|c| c.is_object()).cloned())
        .map(|call| call.to_string())
        .ok_or_else(|| {
            format!("no card {id} in the cache, or it was drawn before Tiles kept calls")
        })
}

/// The line that says card `id`, drawn from rows fetched from `origin`, can
/// be drawn again only by the session that fetched them, for a user who
/// asked for `theme`. A source named with an article, `a local file`
/// (ADR-170), reads as rows from it; a name, `Omni`, as its rows.
#[must_use]
pub fn needs_its_session_note(id: &str, origin: &str, theme: Theme) -> String {
    let origin = tiles_term::sanitize::line(origin, 40);
    let rows = if origin.starts_with("a ") {
        format!("rows from {origin}")
    } else {
        format!("{origin} rows")
    };
    format!(
        "Card {} was drawn from {rows}, which Tiles keeps only in the memory of the session \
         that fetched them, so only that session can draw it again in another theme; ask for \
         the chart again to see it in {}.",
        tiles_term::sanitize::line(id, 6),
        theme.name()
    )
}

/// The origin card `id`'s rows were first fetched from, for
/// [`needs_its_session_note`].
fn origin_of(cache: &Cache, id: &str) -> String {
    cache
        .read_call(id)
        .and_then(|c| origins(&c).into_iter().flatten().next())
        .unwrap_or_else(|| "fetched".to_string())
}

/// Saved card `id`'s call, drawn again with `look` (`None`: the geometry
/// it was first drawn at, with `theme`) from the rows this process fetched
/// for it the first time, so Omni is never asked twice.
fn draw_saved(
    id: &str,
    painter: &dyn Painter,
    cache: &Cache,
    look: Option<&Look>,
    theme: Theme,
) -> Result<(serde_json::Value, Drawn, Look), String> {
    if !tiles_term::block::is_card_id(id) {
        return Err(format!(
            "\"{}\" is not a card id (six hex digits)",
            tiles_term::sanitize::line(id, 40)
        ));
    }
    let saved = cache.read_call(id).ok_or_else(|| {
        format!("no card {id} in the cache, or it was drawn before Tiles kept calls")
    })?;
    let num = |v: &serde_json::Value, k: &str| v.get(k).and_then(serde_json::Value::as_f64);
    let geometry = &saved["look"];
    let cell_px = geometry
        .get("cell_px")
        .and_then(serde_json::Value::as_array);
    let px = |i: usize| {
        cell_px
            .and_then(|c| c.get(i))
            .and_then(serde_json::Value::as_f64)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // Checked ranges, written from the u16 and f32 they came from.
    let first = || -> Option<Look> {
        let cols = num(geometry, "term_cols").filter(|c| (10.0..=1000.0).contains(c))?;
        let (w, h) = (px(0)?, px(1)?);
        let scale = num(geometry, "scale").filter(|s| (0.5..=4.0).contains(s))?;
        ((2.0..=200.0).contains(&w) && (2.0..=400.0).contains(&h)).then_some(Look {
            theme,
            term_cols: cols as u16,
            term_rows: num(geometry, "term_rows")
                .filter(|r| (2.0..=1000.0).contains(r))
                .map(|r| r as u16),
            screen_rows: None,
            chart_rows: num(geometry, "chart_rows")
                .filter(|r| (1.0..=1000.0).contains(r))
                .map(|r| r as u16),
            cell_px: (w as f32, h as f32),
            scale: scale as f32,
            frames: 0,
            entrance: tiles_engine::Entrance::Full,
            session: None,
            beside: geometry["beside"] == true,
            // Drawn anew without an entrance.
            split: 1,
            // The picture is drawn again, whatever block its text has.
            text: false,
        })
    };
    let look = match look {
        Some(l) => *l,
        None => first().ok_or_else(|| format!("card {id} was saved without its geometry"))?,
    };
    let tables = cache.held(id).unwrap_or_default();
    let from = origins(&saved);
    if tables.is_empty() && from.iter().any(Option::is_some) {
        return Err(needs_its_session_note(id, &origin_of(cache, id), theme));
    }
    let labels: Vec<Option<String>> = saved
        .get("labels")
        .and_then(serde_json::Value::as_array)
        .map(|a| a.iter().map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let held = std::cell::RefCell::new(
        tables
            .into_iter()
            .zip(from.into_iter().chain(std::iter::repeat(None)))
            .zip(labels.into_iter().chain(std::iter::repeat(None)))
            .filter_map(|((t, o), l)| Some((t?, o, l))),
    );
    let fetch = |_: Query<'_>, _: Instant| {
        held.borrow_mut()
            .next()
            .map(|(table, origin, label)| Fetched {
                table,
                origin: origin.unwrap_or_else(|| "Omni".to_string()),
                notes: Vec::new(),
                label,
            })
            .ok_or_else(|| "the rows fetched for this card are no longer held".to_string())
    };
    let call = saved["call"].clone();
    let drawn = draw(&call.to_string(), painter, &fetch, &look).map_err(|r| r.to_string())?;
    Ok((call, drawn, look))
}

/// Draws saved card `id` again as a new card with `look`, in its theme:
/// `tiles open <id>`, for a terminal where an earlier card cannot change in
/// place.
///
/// # Errors
///
/// When there is no such card, it was saved without its call, or it no
/// longer draws.
pub fn reopen(id: &str, painter: &dyn Painter, cache: &Cache, look: &Look) -> Result<Card, String> {
    let (call, drawn, _) = draw_saved(id, painter, cache, Some(look), look.theme)?;
    save(&call, drawn, cache, look).map_err(|r| r.to_person())
}

/// A saved card's picture, for a window of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The card's id: the one asked for, or the new card drawn for `theme`.
    pub id: String,
    /// Its PNG.
    pub path: PathBuf,
    /// The dashboard's title, or the card titles joined.
    pub title: String,
    /// The theme the picture is in.
    pub theme: Theme,
    /// Why the picture is not in the theme asked for: a card drawn from
    /// fetched rows this process does not hold ([`needs_its_session_note`]).
    pub note: Option<String>,
}

/// Saved card `id` in `theme` as it was drawn, for `tiles open` to show in
/// a window of its own (ADR-023): its own PNG when it was drawn in `theme`,
/// else its call drawn again in `theme` at the geometry it was first drawn
/// at, so a dashboard keeps its layout, and saved as a new card. A card
/// drawn from fetched rows this process does not hold is shown as it was
/// drawn, with a note saying why (ADR-027).
///
/// # Errors
///
/// When there is no such card, or it must be drawn again and was saved
/// without its call or no longer draws.
pub fn shown(
    id: &str,
    painter: &dyn Painter,
    cache: &Cache,
    theme: Theme,
) -> Result<Shown, String> {
    if !tiles_term::block::is_card_id(id) {
        return Err(format!(
            "\"{}\" is not a card id (six hex digits)",
            tiles_term::sanitize::line(id, 40)
        ));
    }
    let meta = cache
        .read_meta(id)
        .ok_or_else(|| format!("no card {id} in the cache"))?;
    let path = cache.card_path(id);
    let drawn_in = meta
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .and_then(Theme::from_name);
    let kept = drawn_in.filter(|t| *t == theme || needs_its_session(cache, id));
    if let Some(drawn_in) = kept
        && path.is_file()
    {
        let title = meta
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        return Ok(Shown {
            id: id.to_string(),
            path,
            title,
            theme: drawn_in,
            note: (drawn_in != theme)
                .then(|| needs_its_session_note(id, &origin_of(cache, id), theme)),
        });
    }
    let (call, drawn, look) = draw_saved(id, painter, cache, None, theme)?;
    let card = save(&call, drawn, cache, &look).map_err(|r| r.to_person())?;
    Ok(Shown {
        id: card.id,
        path: card.path,
        title: card.title,
        theme,
        note: None,
    })
}

/// Draws saved card `id` again in `theme`, under the same id: its call
/// again, with the rows this process fetched for it the first time and the
/// geometry it was drawn at, so it covers the same cells. The picture is written first
/// and the geometry last, with no entrance, so the wrapper sends the new
/// picture under the card's kitty image id and every copy on screen and in
/// scrollback changes in place.
///
/// # Errors
///
/// When the card was saved without its call, was drawn from fetched rows this
/// process does not hold, or its call no longer draws the same size.
pub fn redraw(id: &str, painter: &dyn Painter, cache: &Cache, theme: Theme) -> Result<(), String> {
    let meta = cache
        .read_meta(id)
        .ok_or_else(|| format!("card {id} has no geometry"))?;
    let (_, drawn, _) = draw_saved(id, painter, cache, None, theme)?;
    let cells = cells_of(&drawn.art);
    let num = |k: &str| meta.get(k).and_then(serde_json::Value::as_u64);
    if (num("cols"), num("rows")) != (Some(u64::from(cells.0)), Some(u64::from(cells.1))) {
        return Err(format!("card {id} would change size in {}", theme.name()));
    }
    cache
        .write_card(id, &drawn.art.png)
        .map_err(|e| e.to_person())?;
    cache.remove_frames(id);
    let mut meta = meta;
    if let Some(m) = meta.as_object_mut() {
        m.insert("frames".into(), 0.into());
        m.insert("theme".into(), theme.name().into());
    }
    cache.write_meta(id, &meta).map_err(|e| e.to_person())
}

/// Card `id` drawn again for a window that changed: its saved call `cols`
/// columns wide and at most `rows` rows tall, on cells `zoom` times as large
/// as those it was made for, settled, in the theme it has. The picture and the cells it covers; nothing is saved.
/// Narrower than the engine draws it is the narrowest drawing over fewer
/// cells; a single chart that was held to rows ([`Look::chart_rows`]) is
/// painted smaller for them instead, with the pixels of the cells it covers.
///
/// # Errors
///
/// When the card was saved without its call or geometry, was drawn from
/// fetched rows this process does not hold (ADR-027), no longer draws, or
/// does not fit `cols` and `rows`.
pub fn refit(
    id: &str,
    painter: &dyn Painter,
    cache: &Cache,
    cols: u16,
    zoom: (f32, f32),
    rows: u16,
) -> Result<(Vec<u8>, (u16, u16)), String> {
    /// Drawings tried for the width asked.
    const TRIES: usize = 6;
    let theme = cache
        .read_meta(id)
        .and_then(|m| Theme::from_name(m.get("theme")?.as_str()?))
        .unwrap_or_default();
    let saved = cache
        .read_call(id)
        .ok_or_else(|| format!("no card {id} in the cache"))?;
    let geometry = &saved["look"];
    #[allow(clippy::cast_possible_truncation)] // Checked first.
    let number = |v: &serde_json::Value, from: f64, to: f64| {
        v.as_f64()
            .filter(|n| (from..=to).contains(n))
            .map(|n| n as f32)
            .ok_or_else(|| format!("card {id} was saved without its geometry"))
    };
    let scale = number(&geometry["scale"], 0.5, 4.0)?;
    let cell_px = (
        (number(&geometry["cell_px"][0], 2.0, 200.0)? * zoom.0).clamp(2.0, 200.0),
        (number(&geometry["cell_px"][1], 2.0, 400.0)? * zoom.1).clamp(2.0, 400.0),
    );
    let mut look = Look {
        theme,
        // The engine leaves a margin of the window, and a narrow window is
        // drawn as if it were wider.
        term_cols: cols.saturating_add(8).clamp(10, 1000),
        cell_px,
        scale,
        beside: geometry["beside"] == true,
        ..Look::default()
    };
    let held = geometry.get("chart_rows").is_some();
    let mut best = None;
    for _ in 0..TRIES {
        let (_, drawn, _) = draw_saved(id, painter, cache, Some(&look), theme)?;
        let art = drawn.art;
        let (wide, tall) = cells_of(&art);
        if wide == cols && tall <= rows {
            return Ok((art.png, (wide, tall)));
        }
        if wide > cols || tall > rows {
            // The same layout over fewer cells, as on larger ones; a single
            // chart held to rows keeps the pixels of its cells.
            let zoom = (f32::from(wide) / f32::from(cols.max(1)))
                .max(f32::from(tall) / f32::from(rows.max(1)));
            look = over_fewer_cells(&look, zoom, held && art.faces.len() == 1);
            continue;
        }
        // Narrower: the widest it is drawn, or a window to widen.
        let more = look.term_cols.saturating_add(cols - wide).min(1000);
        best = Some((art.png, (wide, tall)));
        if more == look.term_cols || usize::from(more) > usize::from(cols) * 2 + 16 {
            break;
        }
        look.term_cols = more;
    }
    best.ok_or_else(|| format!("card {id} does not fit {cols} by {rows}"))
}

/// What [`retheme`] did to a session's cards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rethemed {
    /// Cards drawn again in the new theme.
    pub done: usize,
    /// Cards that could not be drawn again.
    pub failed: usize,
    /// Cards whose rows another process fetched and holds, so
    /// they keep their theme (ADR-027).
    pub kept: usize,
}

/// Draws every card the `tiles run` session `session` made again in
/// `theme`, oldest first.
#[must_use]
pub fn retheme(painter: &dyn Painter, cache: &Cache, session: u64, theme: Theme) -> Rethemed {
    let mut out = Rethemed::default();
    for id in cache.session_cards(session) {
        if cache.read_meta(&id).is_some_and(|m| {
            m.get("theme").and_then(serde_json::Value::as_str) == Some(theme.name())
        }) {
            continue;
        }
        if needs_its_session(cache, &id) {
            out.kept += 1;
            continue;
        }
        match redraw(&id, painter, cache, theme) {
            Ok(()) => out.done += 1,
            Err(_) => out.failed += 1,
        }
    }
    out
}
