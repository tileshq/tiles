//! A card drawn from fetched rows, drawn again for a window that changed
//! (ADR-227). Its rows are only in the memory of the process that fetched
//! them (ADR-027), so `tiles run`, which draws every other card again
//! itself, asks that process: it writes the size it needs beside the card,
//! numbers only, and the process puts the picture there. No row and no
//! value goes either way.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::{EnginePainter, Painter, refit};
use crate::cache::Cache;

/// How often the process that holds rows looks for what is asked of it.
pub const EVERY: Duration = Duration::from_millis(50);

/// Largest file read as what is asked or answered.
pub const MAX_ASK_BYTES: u64 = 1024;

/// What is asked for a card: the cells it is shown at and how many times
/// larger a cell is than those it was made for, width first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ask {
    /// The columns it is shown at.
    pub cols: u16,
    /// Its block's rows.
    pub rows: u16,
    /// The cell's growth.
    pub zoom: (f32, f32),
}

impl Ask {
    fn to_json(self) -> Value {
        json!({ "cols": self.cols, "rows": self.rows, "zoom": [self.zoom.0, self.zoom.1] })
    }

    /// What `said` asks for, when that is a size a card is shown at.
    fn from_json(said: &Value) -> Option<Self> {
        let cells = |key: &str| {
            let n = u16::try_from(said.get(key)?.as_u64()?).ok()?;
            (1..=1000).contains(&n).then_some(n)
        };
        #[allow(clippy::cast_possible_truncation)] // Checked first.
        let zoom = |i: usize| {
            let z = said.get("zoom")?.get(i)?.as_f64()?;
            (0.1..=10.0).contains(&z).then_some(z as f32)
        };
        Some(Self {
            cols: cells("cols")?,
            rows: cells("rows")?,
            zoom: (zoom(0)?, zoom(1)?),
        })
    }
}

/// Asks the process that holds card `id`'s rows for the card's picture as
/// `ask` says, in place of anything asked for it before. Whether it was
/// asked: a size no card is shown at is not.
#[must_use]
pub fn ask(cache: &Cache, id: &str, ask: Ask) -> bool {
    cache.remove_fit(id);
    let said = ask.to_json();
    Ask::from_json(&said) == Some(ask) && cache.write_fit_ask(id, &said).is_ok()
}

/// What `said`, read from [`Cache::fit_ask_path`], answers to `ask`: the
/// columns and rows the picture at [`Cache::fit_path`] covers, or `None`
/// inside when the card cannot be drawn so. `None` while `ask` is not
/// answered.
#[must_use]
pub fn answer(said: &[u8], ask: Ask) -> Option<Option<(u16, u16)>> {
    let said: Value = serde_json::from_slice(said).ok()?;
    let drawn = said.get("drawn")?;
    (Ask::from_json(&said)? == ask).then_some(())?;
    let cells = |i: usize| u16::try_from(drawn.get(i)?.as_u64()?).ok();
    let covered = cells(0).zip(cells(1));
    Some(
        covered
            .filter(|(cols, rows)| (1..=ask.cols).contains(cols) && (1..=ask.rows).contains(rows)),
    )
}

/// Whether `said`, read from [`Cache::fit_ask_path`], is `ask`, answered or
/// not. An answer to what was asked before can be written over a request:
/// whoever still waits for `ask` then asks again.
#[must_use]
pub fn stands(said: &[u8], ask: Ask) -> bool {
    let said = serde_json::from_slice(said).ok();
    said.as_ref().and_then(Ask::from_json) == Some(ask)
}

/// What is asked of card `id` and not yet answered. Only a plain file of
/// a request's size is opened, and no more of it is read.
fn asked(cache: &Cache, id: &str) -> Option<Ask> {
    use std::io::Read as _;
    let path = cache.fit_ask_path(id);
    let plain = std::fs::symlink_metadata(&path).ok()?;
    (plain.is_file() && plain.len() <= MAX_ASK_BYTES).then_some(())?;
    let mut bytes = Vec::new();
    let file = std::fs::File::open(&path).ok()?;
    file.take(MAX_ASK_BYTES).read_to_end(&mut bytes).ok()?;
    let said: Value = serde_json::from_slice(&bytes).ok()?;
    said.get("drawn").is_none().then(|| Ask::from_json(&said))?
}

/// The cards whose rows `cache` holds that something is asked of.
fn waiting(cache: &Cache) -> Vec<(String, Ask)> {
    let cards = cache.held_cards().into_iter();
    cards
        .filter_map(|id| asked(cache, &id).map(|ask| (id, ask)))
        .collect()
}

/// Answers what is asked of each card whose rows `cache` holds: the card
/// drawn by `painter` from those rows is put at [`Cache::fit_path`], and
/// then the cells it covers beside what was asked. A card that cannot be
/// drawn so is answered with no cells, and one whose request was taken
/// back or changed meanwhile is not answered. `false` when an answer could
/// be neither written nor its request removed, so it would be drawn for
/// ever.
#[must_use]
pub fn serve(cache: &Cache, painter: &dyn Painter) -> bool {
    waiting(cache).into_iter().all(|(id, ask)| {
        let drawn = tiles_term::compose::contained(|| {
            refit(&id, painter, cache, ask.cols, ask.zoom, ask.rows)
        });
        tell(cache, &id, ask, drawn.and_then(Result::ok))
    })
}

/// Answers `ask` for card `id` with `drawn`, its picture and the cells it
/// covers, unless something else is asked of the card by now.
fn tell(cache: &Cache, id: &str, ask: Ask, drawn: Option<(Vec<u8>, (u16, u16))>) -> bool {
    if asked(cache, id) != Some(ask) {
        return true;
    }
    let cells = drawn.and_then(|(png, cells)| cache.write_fit(id, &png).ok().map(|()| cells));
    let mut said = ask.to_json();
    said["drawn"] = cells.map_or(Value::Null, |(cols, rows)| json!([cols, rows]));
    let told = cache.write_fit_ask(id, &said).is_ok();
    if !told {
        cache.remove_fit(id);
    }
    told || !cache.fit_ask_path(id).exists()
}

/// A process's watch for what is asked of the cards whose rows it holds.
/// Dropping it ends the watch: it waits for a card being drawn, and no
/// other is begun.
pub struct Watch(Arc<(Mutex<()>, AtomicBool)>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.1.store(true, Ordering::SeqCst);
        drop(self.0.0.lock());
    }
}

/// Starts answering what is asked of the cards whose rows `cache` holds
/// ([`serve`]), every [`EVERY`], on a thread of its own with an engine of
/// its own, made with the first card asked for.
#[must_use]
pub fn watch(cache: Cache) -> Watch {
    let state = Arc::new((Mutex::new(()), AtomicBool::new(false)));
    let watch = Watch(Arc::clone(&state));
    std::thread::spawn(move || {
        // Never dropped: the process may be ending around this thread, and
        // the engine with it.
        let mut painter = std::mem::ManuallyDrop::new(None::<EnginePainter>);
        while !state.1.load(Ordering::SeqCst) {
            std::thread::sleep(EVERY);
            if waiting(&cache).is_empty() {
                continue;
            }
            // The engine is entered only under the lock the watch's end
            // takes: a process that ends while a thread draws can crash in
            // the engine's own exit.
            let Ok(_drawing) = state.0.lock() else { break };
            if state.1.load(Ordering::SeqCst) {
                break;
            }
            if painter.is_none() {
                *painter = EnginePainter::new().ok();
            }
            if !painter.as_ref().is_some_and(|p| serve(&cache, p)) {
                break;
            }
        }
    });
    watch
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::{Ask, EVERY, answer, ask, serve, tell, watch};
    use crate::cache::Cache;
    use crate::card::{EnginePainter, Fetched, Look, Query, make, needs_its_session, refit};

    /// A cache folder with a column card drawn from rows a stand-in fetched
    /// for the file the call names: the folder, the cache of the process
    /// that drew the card and so holds its rows, the card's id and cells,
    /// and how often rows were fetched.
    struct Made {
        dir: PathBuf,
        holder: Cache,
        id: String,
        cells: (u16, u16),
        fetched: Cell<u32>,
    }

    impl Drop for Made {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Made {
        /// The cache as any other process opens it: with no rows.
        fn other(&self) -> Cache {
            Cache::open(&self.dir).unwrap()
        }

        fn said(&self) -> Vec<u8> {
            std::fs::read(self.holder.fit_ask_path(&self.id)).unwrap_or_default()
        }

        fn picture(&self) -> Option<Vec<u8>> {
            std::fs::read(self.holder.fit_path(&self.id)).ok()
        }
    }

    fn made(name: &str, painter: &EnginePainter) -> Made {
        let dir = std::env::temp_dir().join(format!("tiles-again-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let holder = Cache::open(&dir).unwrap();
        let fetched = Cell::new(0);
        let fetch = |query: Query<'_>, _: Instant| {
            assert!(matches!(query, Query::File(_)));
            fetched.set(fetched.get() + 1);
            let rows = (1..=6).map(|week| {
                serde_json::from_value(
                    serde_json::json!({ "week": format!("Zeta-{week}"), "signups": 918_270 + week }),
                )
                .unwrap()
            });
            let table =
                tiles_intent::source::Table::from_json_rows(rows.collect(), None, "data.file")
                    .map_err(|e| e.to_string())?;
            Ok(Fetched {
                table,
                origin: "a local file".into(),
                notes: Vec::new(),
                label: None,
            })
        };
        let call = serde_json::json!({
            "v": 1, "form": "column", "title": "Weekly signups",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "week", "y": "signups" },
            "data": { "file": { "path": "signups.csv" } },
        });
        let look = Look {
            term_cols: 120,
            cell_px: (18.0, 36.0),
            ..Look::default()
        };
        let card = make(&call.to_string(), painter, &fetch, &holder, &look).unwrap();
        assert_eq!(fetched.get(), 1);
        Made {
            dir,
            holder,
            id: card.id,
            cells: card.cells,
            fetched,
        }
    }

    const SAME: (f32, f32) = (1.0, 1.0);

    #[test]
    fn the_process_that_holds_a_cards_rows_draws_it_for_the_size_asked_and_fetches_nothing() {
        let painter = EnginePainter::new().unwrap();
        let made = made("drawn", &painter);
        let (other, (own, rows)) = (made.other(), made.cells);
        assert!(own > 40, "{own} columns");
        // Any other process has no rows to draw it from (ADR-027).
        assert!(needs_its_session(&other, &made.id));
        assert!(refit(&made.id, &painter, &other, 40, SAME, rows).is_err());
        let narrow = Ask {
            cols: 40,
            rows,
            zoom: SAME,
        };
        assert!(ask(&other, &made.id, narrow));
        // Numbers only.
        let asked = format!(r#"{{"cols":40,"rows":{rows},"zoom":[1.0,1.0]}}"#);
        assert_eq!(String::from_utf8(made.said()).unwrap(), asked);
        assert_eq!(answer(&made.said(), narrow), None, "not yet");
        // A process without the rows answers nothing.
        assert!(serve(&other, &painter));
        assert_eq!((answer(&made.said(), narrow), made.picture()), (None, None));
        assert!(serve(&made.holder, &painter));
        let (cols, tall) = answer(&made.said(), narrow).unwrap().unwrap();
        assert_eq!(cols, 40);
        assert!((1..=rows).contains(&tall), "{tall} rows of {rows}");
        let png = made.picture().unwrap();
        let (width, _) = tiles_term::image::png_size(&png).unwrap();
        assert_eq!(width, 40 * 18, "drawn for its 40 columns");
        assert_eq!(made.fetched.get(), 1, "from the rows it holds");
        // Answered once: nothing is drawn for it again.
        let told = made.said();
        std::fs::remove_file(made.holder.fit_path(&made.id)).unwrap();
        assert!(serve(&made.holder, &painter));
        assert_eq!((made.said(), made.picture()), (told, None));
        // No row is in any file but the pictures.
        for entry in std::fs::read_dir(made.dir.join("cards")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "png") {
                continue;
            }
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            assert!(
                !text.contains("Zeta") && !text.contains("9182"),
                "{}: {text}",
                path.display()
            );
        }
    }

    #[test]
    fn a_cell_of_another_size_is_drawn_for_and_a_card_that_no_longer_draws_is_answered_so() {
        let painter = EnginePainter::new().unwrap();
        let made = made("zoom", &painter);
        let (other, (cols, rows)) = (made.other(), made.cells);
        let twice = Ask {
            cols,
            rows,
            zoom: (2.0, 2.0),
        };
        // What the process that holds the rows draws itself for each cell.
        let own = |zoom| refit(&made.id, &painter, &made.holder, cols, zoom, rows).unwrap();
        assert_ne!(own(twice.zoom), own(SAME));
        assert!(ask(&other, &made.id, twice));
        assert!(serve(&made.holder, &painter));
        let (png, cells) = own(twice.zoom);
        assert_eq!(answer(&made.said(), twice), Some(Some(cells)));
        assert_eq!(made.picture(), Some(png), "on cells twice as large");
        // Its call is gone: it is answered at once, with no picture.
        std::fs::remove_file(made.holder.call_path(&made.id)).unwrap();
        let whole = Ask {
            zoom: SAME,
            ..twice
        };
        assert!(ask(&other, &made.id, whole));
        assert_eq!(
            made.picture(),
            None,
            "the last picture went with its request"
        );
        assert!(serve(&made.holder, &painter));
        assert_eq!(answer(&made.said(), whole), Some(None));
        assert_eq!(answer(&made.said(), twice), None, "another size's answer");
        assert_eq!(made.picture(), None);
    }

    #[test]
    fn a_request_taken_back_or_changed_while_its_card_was_drawn_is_not_answered() {
        let painter = EnginePainter::new().unwrap();
        let made = made("changed", &painter);
        let (other, rows) = (made.other(), made.cells.1);
        let size = |cols| Ask {
            cols,
            rows,
            zoom: SAME,
        };
        let drawn = || Some((b"picture".to_vec(), (40, rows)));
        // Asked anew for another size: that one stands, unanswered.
        assert!(ask(&other, &made.id, size(40)));
        assert!(ask(&other, &made.id, size(50)));
        assert!(tell(&made.holder, &made.id, size(40), drawn()));
        assert_eq!(made.picture(), None);
        assert_eq!(answer(&made.said(), size(50)), None);
        assert!(serve(&made.holder, &painter));
        assert_eq!(answer(&made.said(), size(40)), None);
        assert!(matches!(
            answer(&made.said(), size(50)),
            Some(Some((50, _)))
        ));
        // Taken back: nothing is left beside the card.
        assert!(ask(&other, &made.id, size(40)));
        other.remove_fit(&made.id);
        assert!(tell(&made.holder, &made.id, size(40), drawn()));
        assert_eq!((made.said(), made.picture()), (Vec::new(), None));
        // As asked, it is told: the picture first, then its cells.
        assert!(ask(&other, &made.id, size(40)));
        assert!(tell(&made.holder, &made.id, size(40), drawn()));
        assert_eq!(made.picture(), Some(b"picture".to_vec()));
        assert_eq!(answer(&made.said(), size(40)), Some(Some((40, rows))));
    }

    #[test]
    fn what_is_no_request_is_left_alone_and_an_answer_is_read_only_as_one() {
        let painter = EnginePainter::new().unwrap();
        let made = made("hostile", &painter);
        let (other, rows) = (made.other(), made.cells.1);
        let path = made.holder.fit_ask_path(&made.id);
        let size = Ask {
            cols: 40,
            rows,
            zoom: SAME,
        };
        // A size no card is shown at is not asked for.
        for none in [
            Ask { cols: 0, ..size },
            Ask { cols: 1001, ..size },
            Ask { rows: 0, ..size },
            Ask {
                zoom: (0.0, 1.0),
                ..size
            },
            Ask {
                zoom: (1.0, 11.0),
                ..size
            },
            Ask {
                zoom: (f32::NAN, 1.0),
                ..size
            },
            Ask {
                zoom: (1.0, f32::INFINITY),
                ..size
            },
        ] {
            assert!(!ask(&other, &made.id, none), "{none:?}");
            assert!(!path.exists(), "{none:?}");
        }
        // Nor is one written by anyone else read as a request.
        let long = format!(
            r#"{{"cols":40,"rows":9,"zoom":[1,1],"pad":"{}"}}"#,
            "x".repeat(2000)
        );
        for planted in [
            "",
            "[]",
            "not json",
            r#"{"cols":0,"rows":9,"zoom":[1,1]}"#,
            r#"{"cols":40,"rows":70000,"zoom":[1,1]}"#,
            r#"{"cols":40,"rows":9,"zoom":[1e9,1]}"#,
            r#"{"cols":40,"rows":9,"zoom":[1]}"#,
            r#"{"cols":"40","rows":9,"zoom":[1,1]}"#,
            r#"{"cols":40.5,"rows":9,"zoom":[1,1]}"#,
            r#"{"cols":40,"rows":9,"zoom":[1,1],"drawn":null}"#,
            long.as_str(),
        ] {
            std::fs::write(&path, planted).unwrap();
            assert!(serve(&made.holder, &painter), "{planted}");
            assert_eq!(made.said(), planted.as_bytes());
            assert_eq!(made.picture(), None, "{planted}");
        }
        // A link to a request is not followed, and a folder is none.
        std::fs::remove_file(&path).unwrap();
        let real = made.dir.join("request");
        std::fs::write(&real, r#"{"cols":40,"rows":9,"zoom":[1,1]}"#).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(serve(&made.holder, &painter));
        assert_eq!(made.picture(), None, "a link");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(serve(&made.holder, &painter));
        assert_eq!(made.picture(), None, "a folder");
        std::fs::remove_dir(&path).unwrap();
        // An answer counts for the size it names, with cells inside it.
        let said = |drawn: &str| {
            format!(r#"{{"cols":40,"rows":{rows},"zoom":[1.0,1.0],"drawn":{drawn}}}"#).into_bytes()
        };
        assert_eq!(answer(&said("[38,3]"), size), Some(Some((38, 3))));
        assert_eq!(answer(&said("null"), size), Some(None));
        for outside in [
            "[41,3]",
            "[0,3]",
            "[38,0]",
            "[38,70000]",
            "[38]",
            "\"38\"",
            "{}",
        ] {
            assert_eq!(answer(&said(outside), size), Some(None), "{outside}");
        }
        assert_eq!(answer(&said("[38,3]"), Ask { cols: 41, ..size }), None);
        assert_eq!(
            answer(
                &said("[38,3]"),
                Ask {
                    zoom: (2.0, 2.0),
                    ..size
                }
            ),
            None
        );
        assert_eq!(answer(b"not json", size), None);
    }

    #[test]
    fn a_watch_answers_what_is_asked_until_it_is_dropped() {
        let painter = EnginePainter::new().unwrap();
        let made = made("watch", &painter);
        let (other, rows) = (made.other(), made.cells.1);
        let size = Ask {
            cols: 40,
            rows,
            zoom: SAME,
        };
        let watching = watch(made.holder.clone());
        assert!(ask(&other, &made.id, size));
        let end = Instant::now() + Duration::from_secs(60);
        while answer(&made.said(), size).is_none() {
            assert!(Instant::now() < end, "never answered");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(answer(&made.said(), size), Some(Some((40, _)))));
        assert!(made.picture().is_some());
        assert_eq!(made.fetched.get(), 1);
        drop(watching);
        assert!(ask(&other, &made.id, size));
        std::thread::sleep(EVERY * 6);
        assert_eq!(answer(&made.said(), size), None, "no longer watched");
    }
}
