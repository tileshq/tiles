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
    let text = text_of(&title, &id, look);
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
        drawn_as_text: look.text && !text_route,
        window: look.window,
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

/// The card as one line of text, for a terminal that shows no picture: its
/// title and where the card is (ADR-244). Fetched rows' values are never
/// written to the cache (ADR-027).
fn text_of(title: &str, id: &str, look: &Look) -> Vec<String> {
    let place = if look.companion {
        "in the Tiles window beside this terminal".to_string()
    } else if look.window {
        format!("tiles open {id} shows it in a window of its own")
    } else {
        format!("tiles open {id} prints its file's path")
    };
    vec![tiles_term::fallback::line(title, &place)]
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

/// `saved` with that its charts stand beside each other and that its cards
/// take the buttons' room, where they do: it is drawn the same way by whoever
/// reads it.
fn beside(mut saved: serde_json::Value, look: &Look) -> serde_json::Value {
    if look.beside {
        saved["look"]["beside"] = true.into();
    }
    if look.buttons {
        saved["look"]["buttons"] = true.into();
    }
    saved
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_blocks_cells_are_its_widest_row_and_its_rows() {
        let rows = ["▍ Signups", "  W1: 120"].map(String::from);
        assert_eq!(super::text_cells(&rows), (9, 2));
        assert_eq!(super::text_cells(&[]), (1, 1));
    }

    /// One line, its title and where it is; no fetched value in it.
    #[test]
    fn a_cards_text_is_one_line_of_its_title_and_where_it_is() {
        let id = "a1b2c3";
        let place = if cfg!(target_os = "macos") {
            format!("tiles open {id} shows it in a window of its own")
        } else {
            format!("tiles open {id} prints its file's path")
        };
        let title = "Signups dipped in W3 · Orders by week";
        assert_eq!(
            super::text_of(title, id, &super::Look::default()),
            [format!("▍ {title} · {place}")]
        );
        let with_window = super::Look {
            companion: true,
            ..super::Look::default()
        };
        assert_eq!(
            super::text_of(title, id, &with_window),
            [format!(
                "▍ {title} · in the Tiles window beside this terminal"
            )]
        );
    }
}
