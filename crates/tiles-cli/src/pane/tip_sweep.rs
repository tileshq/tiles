//! A scroll under a still pointer, swept through the pane's own update
//! bytes: the tall dashboard at many offsets, the pointer on each mark in
//! view, then each scroll a person can make (an arrow, a wheel step, two
//! wheel steps read together, a page key, Home and End). Wherever the same
//! mark stays under the pointer, its tooltip moves exactly with the page
//! or goes with its ring; it never takes a new spot on its tile.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::Instant;

use tiles_mcp::card::{EnginePainter, Fetch, Look};
use tiles_term::detect::Terminal;

use super::scroll::{self, Moves, Page};
use super::trace::Trace;
use super::{App, Content, Load, Not, OVERLAY_IDS, TIP_OFFSET, content, screen, wire};

const TALL: &str = include_str!("../../../../fixtures/pane/tall-dashboard.json");

/// The pane on the tall dashboard in a window `size` (rows, columns) of
/// cells `cell` device pixels, drawn at `scale`, on Ghostty's route.
fn app<'a>(fetch: &'a Fetch<'a>, size: (u16, u16), cell: (u16, u16), scale: f32) -> App<'a> {
    let painter = EnginePainter::new().unwrap();
    let content = content(TALL, &painter, fetch).unwrap();
    let mut app = App {
        painter,
        fetch,
        content,
        look: Look {
            scale,
            ..Look::default()
        },
        terminal: Terminal::Ghostty,
        cell,
        size,
        pixels: true,
        moves: Moves::of(Terminal::Ghostty),
        sizes: Vec::new(),
        slots: Vec::new(),
        ids: Vec::new(),
        lost: Vec::new(),
        overlay: None,
        help: false,
        pointer: None,
        astray: false,
        narrow: None,
        kept: None,
        kept_sent: None,
        offered: Cell::default(),
        note: None,
        focus: None,
        arrived: false,
        pressed: false,
        keeps_presses: false,
        card: String::new(),
        before: None,
        loading: None,
        drilling: None,
        opening: false,
        leaving: false,
        fence: None,
        answers_due: 0,
        // No agent and nothing written: the sweep reads each update's bytes.
        tty: &screen::Held,
        load: no_load(),
        rows: &super::no_rows,
        watch: &super::unwatched,
        clock: &super::at_914,
        by_agent: false,
        quotes_rows: Box::leak(Box::new(Cell::new(false))),
        omni: Box::leak(Box::new(RefCell::new(None))),
        order: wire::Order::default(),
        agent: Box::leak(Box::new(RefCell::new(None))),
        keeps: super::saved::Keep::new(TALL.into(), None, None, std::path::PathBuf::new()),
        trace: Arc::new(Trace::open(None, Instant::now()).unwrap()),
        update: 0,
    };
    app.lay_out().unwrap();
    app.draw_all("first").unwrap();
    app
}

/// A load that finds no card: the sweep shows no other.
fn no_load<'a>() -> &'a Load<'a> {
    Box::leak(Box::new(|_: &str| {
        Err(Not {
            why: "no card".into(),
            elsewhere: false,
        })
    }))
}

/// Each overlay picture `update` places: its image id and its top on the
/// view in device pixels, for cells `cell_height` pixels tall.
fn tops(update: &[u8], cell_height: u16) -> Vec<(u32, i64)> {
    let text = String::from_utf8_lossy(update);
    let ids = OVERLAY_IDS[0]..=OVERLAY_IDS[1] + TIP_OFFSET;
    let mut out = Vec::new();
    for (at, _) in text.match_indices("\x1b_Ga=T,") {
        let head = &text[at..];
        let head = &head[..head.find(';').unwrap_or(head.len())];
        let key = |k: &str| -> i64 {
            head.split([',', '_'])
                .find_map(|kv| kv.strip_prefix(k))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        };
        let Ok(id) = u32::try_from(key("i=")) else {
            continue;
        };
        if !ids.contains(&id) {
            continue;
        }
        let before = &text[..at];
        let mv = before.rfind("\x1b[").unwrap();
        let row: i64 = before[mv + 2..].split(';').next().unwrap().parse().unwrap();
        out.push((id, (row - 1) * i64::from(cell_height) + key("Y=")));
    }
    out
}

/// What a sweep saw: scrolls that kept the mark under the pointer, and of
/// those, the ones that moved the tooltip and the ones that took it away.
#[derive(Debug, Default)]
struct Seen {
    kept: usize,
    moved: usize,
    cleared: usize,
}

/// Sweeps the window `size` of cells `cell` at `scale`, the page at every
/// `every`th offset; panics at the first scroll that moves a tooltip by
/// other than the page's move.
fn sweep(size: (u16, u16), cell: (u16, u16), scale: f32, every: usize) -> Seen {
    let fetch = |_: tiles_mcp::card::Query<'_>, _: Instant| Err("no fetch".to_string());
    let mut app = app(&fetch, size, cell, scale);
    let (rows, view) = (scroll::page_rows(&app.slots), app.card_rows());
    let most = Page::most(rows, view);
    assert!(most > 0, "the dashboard is taller than the view");
    let page = isize::try_from(view - 1).unwrap();
    let steps = [1, -1, 3, -3, 6, -6, page, -page, isize::MIN, isize::MAX];
    let (cw, ch) = (i64::from(cell.0), i64::from(cell.1));
    let mut seen = Seen::default();
    for offset in (0..=most).step_by(every) {
        let stand = |app: &mut App<'_>| {
            if let Content::Dashboard { page, .. } = &mut app.content {
                *page = Page {
                    offset,
                    foot: offset == most,
                };
            }
        };
        for s in 0..app.slots.len() {
            let tile = i64::from(app.slots[s].at.1) - i64::from(offset);
            for h in 0..app.slots[s].hits.len() {
                let hit = &app.slots[s].hits[h];
                // The middle of the mark's part in view.
                let top = (tile * ch + i64::from(hit.top)).max(0);
                let foot = (tile * ch + i64::from(hit.bottom)).min(i64::from(view) * ch);
                if top >= foot {
                    continue;
                }
                let x = i64::from(app.slots[s].at.0) * cw
                    + i64::from(i32::midpoint(hit.left, hit.right));
                let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(i64::midpoint(top, foot)))
                else {
                    continue;
                };
                stand(&mut app);
                if app.target(x, y) != Some((s, h)) {
                    continue;
                }
                app.overlay = None;
                app.pointer = Some((x, y));
                let hover = app.hover(x, y).unwrap().expect("a hover");
                let hovered = tops(&hover.bytes, cell.1);
                let Some(ring) = hovered.iter().map(|t| t.0).min() else {
                    continue;
                };
                let Some(&(_, tip)) = hovered.iter().find(|t| t.0 == ring + TIP_OFFSET) else {
                    continue;
                };
                let held = app.overlay;
                for step in steps {
                    // Only a scroll that keeps this mark under the pointer:
                    // one that brings another chooses afresh, and costs a
                    // drawing the sweep can spare.
                    let mut next = Page {
                        offset,
                        foot: offset == most,
                    };
                    if !next.by(step, rows, view)
                        || scroll::hit(&app.slots, cell, next, view, x, y) != Some((s, h))
                    {
                        continue;
                    }
                    stand(&mut app);
                    app.overlay = held;
                    app.lost.fill(false);
                    let Some(update) = app.scroll_page(step).unwrap() else {
                        continue;
                    };
                    let moved = i64::from(app.page().offset) - i64::from(offset);
                    assert_eq!(app.target(x, y), Some((s, h)));
                    seen.kept += 1;
                    let after = tops(&update.bytes, cell.1);
                    let other = OVERLAY_IDS[usize::from(ring == OVERLAY_IDS[0])];
                    if let Some(&(_, now)) = after.iter().find(|t| t.0 == other + TIP_OFFSET) {
                        assert_eq!(
                            now,
                            tip - moved * ch,
                            "card {s} mark {h} at ({x}, {y}), offset {offset}, \
                             scroll {step}: the page moved {moved} rows; \
                             hover {hovered:?}, after {after:?}"
                        );
                        seen.moved += 1;
                    } else {
                        assert!(
                            after.is_empty(),
                            "card {s} mark {h}, offset {offset}, scroll {step}: \
                             a ring without its tooltip {after:?}"
                        );
                        seen.cleared += 1;
                    }
                }
            }
        }
    }
    seen
}

#[test]
fn a_scroll_under_a_still_pointer_moves_the_tooltip_with_its_mark_or_takes_it_away() {
    // Ghostty at 1x, as a Mac's own screen shows a 100 by 39 window, and
    // the pane tests' Retina window.
    let windows = [((39, 100), (8, 17), 1.0, 2), ((40, 200), (16, 32), 2.0, 3)];
    for (size, cell, scale, every) in windows {
        let seen = sweep(size, cell, scale, every);
        assert!(
            seen.moved > 0 && seen.kept > 100,
            "{size:?}: the sweep moves tooltips with their marks: {seen:?}"
        );
    }
}

#[test]
#[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
fn a_tooltip_on_a_card_cut_at_its_top_stays_inside_the_cards_border() {
    // Both sweep windows: every card the view cuts at its top alone, the
    // pointer on each mark whose tooltip the engine puts inside the card's
    // border, on a card whose part in view has room for it there.
    let windows = [((39, 100), (8, 17), 1.0), ((40, 200), (16, 32), 2.0)];
    for (size, cell, scale) in windows {
        let fetch = |_: tiles_mcp::card::Query<'_>, _: Instant| Err("no fetch".to_string());
        let mut app = app(&fetch, size, cell, scale);
        let (rows, view) = (scroll::page_rows(&app.slots), app.card_rows());
        let border = app.engine().tokens().card.border;
        let ch = i64::from(cell.1);
        let mut held = 0;
        for offset in 0..=Page::most(rows, view) {
            if let Content::Dashboard { page, .. } = &mut app.content {
                *page = Page {
                    offset,
                    foot: false,
                };
            }
            // The cards show under the title kept at the top (ADR-204).
            let kept = app.kept_rows(offset);
            let view = view - kept;
            for s in 0..app.slots.len() {
                let slot = &app.slots[s];
                let tile = i64::from(slot.at.1) - i64::from(offset) - i64::from(kept);
                if !slot.scene.boxed
                    || tile >= 0
                    || tile + i64::from(slot.cells.1) > i64::from(view)
                {
                    continue;
                }
                let card = slot.scene.card;
                let inside = (
                    ((card.top + border) * scale).ceil() as i64,
                    ((card.bottom - border) * scale).floor() as i64,
                );
                let shown = ((-tile * ch).max(inside.0), inside.1);
                for h in 0..slot.hits.len() {
                    let (hint, focused) = app.hint(slot, &slot.hits[h]);
                    let cue = tiles_engine::pane::Cue {
                        pointer_x: None,
                        hint: hint.as_deref(),
                        focused,
                    };
                    let tip = app
                        .engine()
                        .hover(&slot.scene, &slot.hits[h], scale, cue)
                        .tip;
                    let (top, height) = (
                        i64::from(tip.top),
                        (tip.scene.height * scale).round() as i64,
                    );
                    if top < inside.0 || top + height > inside.1 || height > shown.1 - shown.0 {
                        continue;
                    }
                    let Some((_, placed)) = app
                        .overlay_bytes(s, h, OVERLAY_IDS[0], "hover", super::TipAt::Any)
                        .unwrap()
                    else {
                        continue;
                    };
                    assert!(
                        placed >= shown.0 && placed + height <= shown.1,
                        "{size:?} card {s} mark {h}, offset {offset}: the tooltip at \
                         {placed}..{} leaves the card's inside in view, {shown:?}",
                        placed + height,
                    );
                    held += usize::from(placed == shown.1 - height);
                }
            }
        }
        assert!(
            held > 0,
            "{size:?}: some tooltip is held at its card's foot"
        );
    }
}
