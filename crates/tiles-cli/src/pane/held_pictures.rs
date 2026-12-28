//! The pictures the terminal holds, followed through the pane's own update
//! bytes: the tall dashboard in a window far shorter than its page, walked
//! by scrolls, hovers and clicks, in kitty, which frees every picture left
//! with no placement when it frees one, and in Ghostty, which keeps them.
//! After every update each card with rows in view is shown by a picture
//! the terminal holds and no other card is placed. No update places a
//! picture the terminal let go, which shows nothing; none sends a picture
//! the terminal still holds; and after the first frame none sends a
//! picture it does not place.

use std::collections::BTreeMap;
use std::time::Instant;

use tiles_term::detect::Terminal;

use super::{App, Content, FIRST_ID, TITLE_ID, Update, tip_sweep};

/// The pictures a terminal holds by image id, each placed or not, as the
/// kitty graphics commands written so far leave them.
#[derive(Debug)]
struct Pictures {
    /// Whether freeing one picture frees every picture with no placement
    /// (kitty 0.32.2), or only the one named (Ghostty 1.4.0).
    frees_unplaced: bool,
    placed: BTreeMap<u32, bool>,
}

/// What the commands of one update did.
#[derive(Debug, Default)]
struct Read {
    /// The pictures sent.
    sent: Vec<u32>,
    /// The pictures that went because they had no placement when another
    /// was freed.
    swept: Vec<u32>,
    /// Whether a picture was freed.
    freed: bool,
    /// What a terminal should never be asked: to place a picture it does
    /// not hold, or to take one it holds.
    wrong: Vec<String>,
}

impl Pictures {
    /// Takes the graphics commands of `update` in the order written.
    fn read(&mut self, update: &[u8]) -> Read {
        let text = String::from_utf8_lossy(update);
        let mut read = Read::default();
        for (at, _) in text.match_indices("\x1b_G") {
            let keys = &text[at + 3..];
            let keys = &keys[..keys.find([';', '\x1b']).unwrap_or(keys.len())];
            let key = |k: &str| keys.split(',').find_map(|kv| kv.strip_prefix(k));
            let id = key("i=").and_then(|v| v.parse::<u32>().ok());
            match (key("a="), key("d="), id) {
                // The later chunks of a picture's data name no action.
                (None, ..) => {}
                (Some("d"), Some("A"), _) => self.placed.clear(),
                (Some("d"), Some("I"), Some(id)) => {
                    read.freed = true;
                    self.placed.remove(&id);
                    if self.frees_unplaced {
                        self.placed.retain(|id, placed| {
                            if !*placed {
                                read.swept.push(*id);
                            }
                            *placed
                        });
                    }
                }
                (Some("d"), Some("i"), Some(id)) => {
                    if let Some(placed) = self.placed.get_mut(&id) {
                        *placed = false;
                    }
                }
                (Some(action @ ("t" | "T")), _, Some(id)) => {
                    if self.placed.insert(id, action == "T").is_some() {
                        read.wrong
                            .push(format!("picture {id} is sent while the terminal holds it"));
                    }
                    read.sent.push(id);
                }
                (Some("p"), _, Some(id)) => {
                    if let Some(placed) = self.placed.get_mut(&id) {
                        *placed = true;
                    } else {
                        read.wrong.push(format!(
                            "picture {id} is placed and the terminal holds none"
                        ));
                    }
                }
                _ => read.wrong.push(format!("a command not read here: {keys}")),
            }
        }
        read
    }
}

/// One thing a person does in the pane.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// The page goes this many rows down, as far as it can.
    Scroll(isize),
    /// The pointer goes to a mark in view, this one of them counted round.
    Hover(usize),
    /// The pointer leaves every card.
    Leave,
    /// A click on a mark in view that draws a row, this one of them
    /// counted round.
    Click(usize),
    /// Clicks on such marks, one after another, until a value is focused.
    Focus,
}

/// What a walk met. Each count at none would leave a rule above untried.
#[derive(Debug, Default)]
struct Seen {
    /// Cards whose pictures went, out of view, when another was freed.
    swept: usize,
    /// Cards the terminal did not hold that a scroll brought into view,
    /// and sent.
    sent_back: usize,
    /// Cards the terminal did not hold that a scroll left out of view.
    left_out: usize,
    /// Cards the terminal held that a scroll moved in view once a picture
    /// had been freed.
    placed_again: usize,
}

/// A window of `.0` (rows, columns) of cells `.1` device pixels, drawn at
/// scale `.2`.
type Window = ((u16, u16), (u16, u16), f32);

/// A window of the pane tests' cells and one of a Mac's own screen, each a
/// third as tall as the tall dashboard's page or less.
const WINDOWS: [Window; 2] = [((26, 200), (16, 32), 2.0), ((26, 100), (8, 17), 1.0)];

/// The two terminals a scroll places pictures again in, and whether each
/// frees every picture left with no placement when it frees one.
const TERMINALS: [(Terminal, bool); 2] = [(Terminal::Kitty, true), (Terminal::Ghostty, false)];

/// The pane on the tall dashboard, and the pictures its terminal holds.
struct Walk<'a> {
    app: App<'a>,
    held: Pictures,
    /// Whether a picture was freed in an update before this one.
    freed: bool,
    seen: Seen,
}

/// Where the pointer stands on each mark in view the pane reads there, in
/// device pixels on the pane: the middle of the mark's part in view. With
/// `rows`, only the marks that draw a row, which a click can pick.
fn marks(app: &App<'_>, rows: bool) -> Vec<(u32, u32)> {
    let (cw, ch) = (i64::from(app.cell.0), i64::from(app.cell.1));
    let (offset, view) = (i64::from(app.page().offset), i64::from(app.card_rows()));
    let mut out = Vec::new();
    for (s, slot) in app.slots.iter().enumerate() {
        let tile = (i64::from(slot.at.1) - offset) * ch;
        for (h, hit) in slot.hits.iter().enumerate() {
            let top = (tile + i64::from(hit.top)).max(0);
            let foot = (tile + i64::from(hit.bottom)).min(view * ch);
            if top >= foot || (rows && hit.row.is_none()) {
                continue;
            }
            let x = i64::from(slot.at.0) * cw + i64::from(i32::midpoint(hit.left, hit.right));
            let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(i64::midpoint(top, foot))) else {
                continue;
            };
            if app.target(x, y) == Some((s, h)) {
                out.push((x, y));
            }
        }
    }
    out
}

/// Whether a click has focused a value.
fn focused(app: &App<'_>) -> bool {
    matches!(&app.content, Content::Dashboard { state, .. } if state.focus.is_some())
}

impl Walk<'_> {
    /// Each card with rows in view is shown by the picture the pane names
    /// for it, no other card's picture is placed, and the title is placed
    /// only while the page is off its top.
    fn check(&self, what: &str) {
        let app = &self.app;
        let placed = |id: u32| self.held.placed.get(&id).copied().unwrap_or(false);
        for i in 0..app.slots.len() {
            assert_eq!(
                placed(app.ids[i]),
                app.rect(i).is_some(),
                "{what}: card {i}, picture {}, held {:?}",
                app.ids[i],
                self.held.placed.get(&app.ids[i])
            );
        }
        for (id, on) in &self.held.placed {
            assert!(
                !*on || *id < FIRST_ID || app.ids.contains(id),
                "{what}: picture {id}, no card's now, is still placed"
            );
        }
        assert_eq!(
            placed(TITLE_ID),
            app.kept_rows(app.page().offset) > 0,
            "{what}: the title, held {:?}",
            self.held.placed.get(&TITLE_ID)
        );
    }

    /// Hands `update` to the terminal and holds the pane to the rules.
    fn take(&mut self, what: &str, update: &Update) -> Read {
        let read = self.held.read(&update.bytes);
        assert!(read.wrong.is_empty(), "{what}: {:?}", read.wrong);
        for id in &read.sent {
            assert_eq!(
                self.held.placed.get(id),
                Some(&true),
                "{what}: picture {id} is sent and not placed"
            );
        }
        let cards = read.sent.iter().filter(|id| **id >= FIRST_ID).count();
        assert_eq!(update.cards, cards, "{what}: the cards counted as sent");
        self.check(what);
        self.seen.swept += read.swept.iter().filter(|id| **id >= FIRST_ID).count();
        self.freed |= read.freed;
        read
    }

    /// The page goes `by` rows down, and what the scroll sent is counted.
    fn scroll(&mut self, what: &str, by: isize) {
        let was: Vec<_> = (0..self.app.slots.len())
            .map(|i| {
                let held = self.held.placed.contains_key(&self.app.ids[i]);
                (self.app.shown(i), held)
            })
            .collect();
        let freed = self.freed;
        let Some(update) = self.app.scroll_page(by).unwrap() else {
            return;
        };
        let read = self.take(what, &update);
        for (i, (shown, held)) in was.into_iter().enumerate() {
            let now = self.app.shown(i);
            let sent = read.sent.contains(&self.app.ids[i]);
            match (held, now.is_some()) {
                (false, true) => self.seen.sent_back += usize::from(sent),
                (false, false) => self.seen.left_out += 1,
                (true, true) if freed && now != shown => self.seen.placed_again += 1,
                _ => {}
            }
        }
    }

    /// The pointer goes to device pixel `at`.
    fn point(&mut self, what: &str, at: (u32, u32)) {
        self.app.pointer = Some(at);
        if let Some(update) = self.app.hover(at.0, at.1).unwrap() {
            self.take(what, &update);
        }
    }

    /// A click at device pixel `at`.
    fn click(&mut self, what: &str, at: (u32, u32)) {
        self.app.pointer = Some(at);
        if let Some(update) = self.app.click(at.0, at.1).unwrap() {
            self.take(what, &update);
        }
    }

    fn step(&mut self, n: usize, step: Step) {
        let what = format!(
            "{:?}, step {n}, {step:?} with the page {} rows down",
            self.app.terminal,
            self.app.page().offset
        );
        match step {
            Step::Scroll(by) => self.scroll(&what, by),
            Step::Hover(nth) => {
                let marks = marks(&self.app, false);
                if let Some(at) = marks.get(nth % marks.len().max(1)) {
                    self.point(&what, *at);
                }
            }
            Step::Leave => self.point(&what, (0, 0)),
            Step::Click(nth) => {
                let marks = marks(&self.app, true);
                if let Some(at) = marks.get(nth % marks.len().max(1)) {
                    self.click(&what, *at);
                }
            }
            Step::Focus => {
                for at in marks(&self.app, true) {
                    if focused(&self.app) {
                        break;
                    }
                    self.click(&what, at);
                }
            }
        }
    }
}

/// Walks `steps` through the pane in `terminal`, which frees pictures as
/// `frees_unplaced` says, in `window`; panics at the first update that
/// breaks a rule.
fn walk(terminal: Terminal, frees_unplaced: bool, window: Window, steps: &[Step]) -> Seen {
    let fetch = |_: tiles_mcp::card::Query<'_>, _: Instant| Err("no fetch".to_string());
    let (size, cell, scale) = window;
    let mut app = tip_sweep::app(&fetch, size, cell, scale);
    app.terminal = terminal;
    let first = app.draw_all("first").unwrap();
    let mut pane = Walk {
        app,
        held: Pictures {
            frees_unplaced,
            placed: BTreeMap::new(),
        },
        freed: false,
        seen: Seen::default(),
    };
    let what = format!("{terminal:?}, the first frame");
    let read = pane.held.read(&first.bytes);
    assert!(read.wrong.is_empty(), "{what}: {:?}", read.wrong);
    pane.check(&what);
    for (n, step) in steps.iter().enumerate() {
        pane.step(n, *step);
    }
    pane.seen
}

const HOME: Step = Step::Scroll(isize::MIN);
const END: Step = Step::Scroll(isize::MAX);
const UP: Step = Step::Scroll(-1);
const DOWN: Step = Step::Scroll(1);

// A second hover at the page's foot frees the first one's overlay, and in
// kitty the cards out of view go with it. One row up sends nothing: the
// cards in view are held, and those that went are still out of view. Home
// sends each card that went as it comes back, once: a row down they move
// with no pixels. A click at the foot then draws cards again out of view,
// never sent then, in Ghostty too, and the same holds for them.
#[test]
fn a_scroll_sends_each_card_the_terminal_let_go_once_as_it_comes_back_and_no_other() {
    let steps = [
        END,
        Step::Hover(0),
        Step::Hover(1),
        UP,
        HOME,
        DOWN,
        END,
        Step::Focus,
        UP,
        HOME,
        DOWN,
    ];
    for window in WINDOWS {
        for (terminal, frees) in TERMINALS {
            let seen = walk(terminal, frees, window, &steps);
            assert!(
                seen.sent_back > 0 && seen.left_out > 0 && seen.placed_again > 0,
                "{terminal:?} in {window:?}: cards come back, stay out and move: {seen:?}"
            );
            assert_eq!(
                seen.swept > 0,
                frees,
                "{terminal:?} in {window:?}: {seen:?}"
            );
        }
    }
}

/// `count` steps chosen by `seed`, the same on every run.
fn wander(seed: u64, count: usize) -> Vec<Step> {
    let mut state = seed;
    let mut below = |n: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((state >> 33) % n).unwrap_or(0)
    };
    (0..count)
        .map(|_| match below(12) {
            0 => HOME,
            1 => END,
            2 => UP,
            3 => DOWN,
            4 => Step::Scroll(3),
            5 => Step::Scroll(-3),
            6 => Step::Scroll(12),
            7 => Step::Scroll(-12),
            8 | 9 => Step::Hover(below(64)),
            10 => Step::Click(below(64)),
            _ => Step::Leave,
        })
        .collect()
}

// The same rules through walks no test wrote out: scrolls of every size,
// hovers, clicks that focus a value and clear it, and the pointer leaving,
// in any order.
#[test]
fn any_walk_of_scrolls_hovers_and_clicks_keeps_each_card_in_view_on_a_picture_held() {
    let window = WINDOWS[1];
    for seed in [1, 2] {
        let steps = wander(seed, 36);
        for (terminal, frees) in TERMINALS {
            let seen = walk(terminal, frees, window, &steps);
            assert!(
                seen.sent_back > 0,
                "{terminal:?}, walk {seed}: a card comes back: {seen:?}"
            );
        }
    }
}
