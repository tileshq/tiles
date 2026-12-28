//! Saving a drawn picture as a new card in the cache.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{Card, Drawn, Look, Refusal, cells_of};
use crate::cache::Cache;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh card id: FNV-1a over the PNG, the time, the process and a counter,
/// so two identical charts in one conversation still get their own ids.
pub(super) fn card_id(png: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let salt = format!(
        "{nanos}:{}:{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    for b in png.iter().chain(salt.as_bytes()) {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:06x}", h & 0x00ff_ffff)
}

/// A fresh card id with `png` saved under it. An id the cache already holds
/// is never reused, so an older block naming it keeps showing its own card.
fn add(cache: &Cache, png: &[u8]) -> Result<(String, PathBuf), Refusal> {
    for _ in 0..16 {
        let id = card_id(png);
        if let Some(path) = cache.add_card(&id, png).map_err(Refusal::Cache)? {
            return Ok((id, path));
        }
    }
    Err(Refusal::Internal("no free card id in the cache".into()))
}

/// Saves a drawn picture as a new card, with its call beside it. The call
/// file says which cards' rows were fetched and from where; the rows go
/// only to [`Cache::hold`].
pub(super) fn save(
    call: &serde_json::Value,
    drawn: Drawn,
    cache: &Cache,
    look: &Look,
) -> Result<Card, Refusal> {
    let Drawn {
        art,
        stacked,
        notes,
        unheaded,
        dashboard,
        tables,
        heading,
        lines,
    } = drawn;
    let (id, path) = add(cache, &art.png)?;
    cache
        .write_frames(&id, &art.frames)
        .map_err(Refusal::Cache)?;
    let title = heading.clone().unwrap_or_else(|| {
        let titles: Vec<&str> = art.faces.iter().map(|f| f.title.as_str()).collect();
        titles.join(" · ")
    });
    let cells = cells_of(&art);
    let text = text_of(&art.faces, &path.display().to_string());
    // Where the session draws the card as text, its block is its text's,
    // unless the text card cannot show its text whole.
    let (text, block, text_route) = if look.text {
        let rows = tiles_term::fallback::block(&text, usize::from(look.room().max(10)));
        if shown_whole(&rows) {
            let size = text_cells(&rows);
            (rows, size, false)
        } else {
            (rows, cells, true)
        }
    } else {
        (text, cells, false)
    };
    macro_rules! saved {
        () => {
            serde_json::json!({
                "call": call,
                "omni": tables.iter().map(|t| t.as_ref().is_some_and(|f| f.origin == "Omni")).collect::<Vec<_>>(),
                "fetched": tables.iter().map(|t| t.as_ref().map(|f| f.origin.clone())).collect::<Vec<_>>(),
                "labels": tables.iter().map(|t| t.as_ref().and_then(|f| f.label.clone())).collect::<Vec<_>>(),
                "look": {
                    "term_cols": look.term_cols,
                    "term_rows": look.term_rows,
                    "cell_px": [look.cell_px.0, look.cell_px.1],
                    "scale": look.scale,
                },
            })
        };
    }
    // Drawn again by whoever reads it, it is drawn the same way.
    cache
        .write_call(&id, &beside(saved!(), look))
        .map_err(Refusal::Cache)?;
    if tables.iter().any(Option::is_some) {
        cache.hold(
            &id,
            tables.into_iter().map(|t| t.map(|f| f.table)).collect(),
        );
    }
    let mut meta = serde_json::json!({
        "cols": cells.0,
        "rows": cells.1,
        "title": title,
        "frames": art.frames.len(),
        "frame_ms": art.frame_ms,
        "session": look.session.map(|s| format!("{s:016x}")),
        "theme": look.theme.name(),
        "text": text,
    });
    if text_route {
        // No block is typed for it, so the screen draws it nowhere.
        meta["text_route"] = true.into();
    } else if look.text {
        // What a session that draws text covers: `cols` and `rows` stay
        // the picture's, for whoever shows the picture.
        meta["block"] = serde_json::json!([block.0, block.1]);
    }
    cache.write_meta(&id, &meta).map_err(Refusal::Cache)?;
    Ok(Card {
        id,
        path,
        title,
        cells,
        block,
        text_route,
        size_px: (art.width_px, art.height_px),
        png: art.png,
        faces: art.faces,
        heading,
        lines,
        stacked,
        notes,
        unheaded,
        dashboard,
    })
}

/// The card as lines of text, for a terminal that shows no picture: each
/// face's title and values ([`tiles_term::fallback::summary`]), then where
/// the picture was saved. A face drawn from fetched rows gives its title
/// alone: those values are never written to the cache (ADR-027).
fn text_of(faces: &[super::Face], png: &str) -> Vec<String> {
    let mut out = Vec::new();
    for face in faces {
        let values: &[String] = if face.fetched.is_some() {
            &[]
        } else {
            &face.values
        };
        let mut lines = tiles_term::fallback::summary(&face.title, values, png);
        lines.pop();
        out.extend(lines);
    }
    out.extend(tiles_term::fallback::summary("", &[], png).pop());
    out
}

/// The columns and rows a block of `rows` takes, a character a column: its
/// widest row and their count, at least one by one.
fn text_cells(rows: &[String]) -> (u16, u16) {
    let wide = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    let small = |n: usize| u16::try_from(n.max(1)).unwrap_or(u16::MAX);
    (small(wide), small(rows.len()))
}

/// Whether the text card shows every character of `rows` as itself.
fn shown_whole(rows: &[String]) -> bool {
    rows.iter()
        .all(|r| r.chars().all(tiles_term::compose::sink::text::kept))
}

/// `saved` with that its charts stand beside each other, where they do, and
/// with the rows a single chart was held to, where it was
/// ([`Look::chart_rows`]): it is drawn the same way by whoever reads it.
fn beside(mut saved: serde_json::Value, look: &Look) -> serde_json::Value {
    if look.beside {
        saved["look"]["beside"] = true.into();
    }
    if let Some(rows) = look.chart_rows {
        saved["look"]["chart_rows"] = rows.into();
    }
    saved
}

#[cfg(test)]
mod tests {
    use super::super::Face;

    fn face(title: &str, values: &[&str], fetched: Option<&str>) -> Face {
        Face {
            title: title.into(),
            form: "bar".into(),
            values: values.iter().map(|v| (*v).to_string()).collect(),
            notes: Vec::new(),
            fetched: fetched.map(String::from),
        }
    }

    #[test]
    fn a_text_blocks_cells_are_its_widest_row_and_its_rows() {
        let rows = ["▍ Signups", "  W1: 120"].map(String::from);
        assert_eq!(super::text_cells(&rows), (9, 2));
        assert_eq!(super::text_cells(&[]), (1, 1));
    }

    /// Each face's title and values, then the picture's path once; a face
    /// drawn from fetched rows gives its title alone.
    #[test]
    fn a_cards_text_is_its_faces_and_its_path_and_no_fetched_value() {
        let faces = [
            face("Signups dipped in W3", &["W1: 120", "W2: 96"], None),
            face("Orders by week", &["W1: 4,210"], Some("Omni")),
        ];
        assert_eq!(
            super::text_of(&faces, "/c/cards/a1b2c3.png"),
            [
                "▍ Signups dipped in W3",
                "  W1: 120",
                "  W2: 96",
                "▍ Orders by week",
                "  PNG: /c/cards/a1b2c3.png",
            ]
        );
    }
}
