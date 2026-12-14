//! A real wheel under an early card: the agent scrolls its own view and Tiles
//! shows that view, the card cut in it, for as long as the agent does. No row
//! is moved by Tiles after it, no line is covered, the card is never away.
#![cfg(feature = "compose")]
#![allow(
    clippy::too_many_lines,
    clippy::format_push_string,
    clippy::many_single_char_names
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

const MS: Duration = Duration::from_millis(1);
const ID: &str = "c0ffee";

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let (cols, rows) = *self.known.get(&image(id))?;
        Some(Card {
            id: image(id),
            cols,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

fn pipe(size: (u16, u16)) -> Pipe {
    let facts = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::ByDefault);
    pipe
}

/// The text of each row.
fn rows(f: &Frame) -> Vec<String> {
    let cell = |c: &str| if c.trim().is_empty() { " " } else { c }.to_string();
    (0..f.rows)
        .map(|y| {
            let cells = f.row(y).iter().filter(|c| c.width > 0);
            let row: String = cells.map(|c| cell(c.text.as_str())).collect();
            row.trim_end().to_string()
        })
        .collect()
}

/// Where a line is; the status line and the box are the agent's own.
fn at(rows: &[String], line: &str) -> Option<usize> {
    rows.iter().position(|r| r.contains(line))
}

/// One frame: the card's first row, if a piece of it shows, and the text.
#[derive(Debug, Clone)]
struct Seen {
    now: Duration,
    card: Option<i32>,
    rows: Vec<String>,
}

fn seen(p: &Pipe, card: CardId, now: Duration) -> Seen {
    let f = p.shown().expect("a frame");
    let band = f.bands.iter().find(|b| b.card == card);
    Seen {
        now,
        card: band.map(|b| i32::from(b.row) - i32::from(b.first)),
        rows: rows(f),
    }
}

/// Runs what is due before `end`, every frame seen.
fn run(p: &mut Pipe, d: &mut Cards, from: Duration, end: Duration, out: &mut Vec<Seen>) {
    let mut turns = 0;
    while let Some(due) = p.due().map(|t| t.max(from)).filter(|t| *t < end) {
        p.frame(d, due);
        out.push(seen(p, image(ID), due));
        turns += 1;
        if turns > 500 {
            break;
        }
    }
}

/// Rows of `OpenCode`'s view of the conversation; a blank row stands under
/// it, out of the scroll, over the box.
const ROOM: usize = 32;

/// `OpenCode`'s screen of 40 rows, as 1.19.6 draws it: the conversation from
/// line `top`, the person's scroll, or its last lines; the status line under
/// a reply where `status`, as once it has ended. Where `pi`, the box is
/// Pi's: two rules, the cursor between them. The box is `taller` by rows of
/// the person's own text, the view of the conversation shorter by as many.
fn screen(lines: &[String], status: bool, top: Option<usize>, pi: bool, taller: usize) -> Vec<u8> {
    let mut all = lines.to_vec();
    if status {
        all.extend([String::new(), "     ▣  Build · scripted · 9s".to_string()]);
    }
    let room = ROOM - taller;
    let most = all.len().saturating_sub(room);
    let from = top.map_or(most, |t| t.min(most));
    let mut rows = all[from..(from + room).min(all.len())].to_vec();
    rows.resize(room + 1, String::new());
    if pi {
        rows.extend(["─".repeat(80), String::new(), "─".repeat(80)]);
        rows.push(" ~/talk".to_string());
    } else {
        rows.push("  ┃".to_string());
        rows.extend((0..taller).map(|n| format!("  ┃  A line of my own, {n}")));
        rows.extend(["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from));
        rows.push(format!("  ╹{}", "▀".repeat(75)));
        rows.push("   esc interrupt".to_string());
    }
    rows.resize(40, String::new());
    let mut out = "\x1b[?2026h".to_string();
    for (y, row) in rows.iter().enumerate() {
        out += &format!("\x1b[{};1H\x1b[48;2;10;10;10m\x1b[K{row}", y + 1);
    }
    let cursor = if pi { (room + 3, 3) } else { (room + 3, 6) };
    out += &format!("\x1b[{};{}H\x1b[?2026l", cursor.0, cursor.1);
    out.into_bytes()
}

/// A block of `total` rows over a long chat. At each step: how many of its
/// rows are typed, and the lines the person's view is scrolled up by from
/// where it was at the first wheel; `None` for the view at its end.
struct Talk {
    p: Pipe,
    d: Cards,
    now: Duration,
    lines: Vec<String>,
    block: Vec<String>,
    /// The line the block begins at.
    from: usize,
    out: Vec<(Seen, Option<usize>)>,
    /// `OpenCode`'s status line stands under the block while it is typed.
    status: bool,
    /// Pi's box.
    pi: bool,
    /// Rows of the person's own text in the box.
    taller: usize,
}

impl Talk {
    fn new(said: usize, total: u16) -> Self {
        Self::with(said, total, false)
    }

    /// The talk under Pi's box where `pi`.
    fn with(said: usize, total: u16, pi: bool) -> Self {
        let mut lines = vec![String::new()];
        lines.extend((0..said).map(|n| format!("     Line {n:02} of the talk.")));
        lines.push(String::new());
        let mut talk = Self {
            p: pipe((40, 80)),
            d: Cards::default(),
            now: Duration::ZERO,
            from: lines.len(),
            lines,
            block: block::lines(ID, total, "", 60),
            out: Vec::new(),
            status: false,
            pi,
            taller: 0,
        };
        talk.p.feed(b"\x1b[?1049h", talk.now);
        talk.draw(None);
        talk.d.known.insert(image(ID), (56, total));
        talk.d.fresh.push(image(ID));
        talk
    }

    /// Rows typed so far.
    fn typed(&self) -> usize {
        self.lines.len() - self.from
    }

    fn ended(&self) -> bool {
        self.typed() >= self.block.len()
    }

    /// The line at the top of the view at its end.
    fn end(&self) -> usize {
        let status = if self.status || self.ended() { 2 } else { 0 };
        (self.lines.len() + status).saturating_sub(ROOM - self.taller)
    }

    fn draw(&mut self, top: Option<usize>) {
        let status = self.status || self.ended();
        let bytes = screen(&self.lines, status, top, self.pi, self.taller);
        self.p.feed(&bytes, self.now);
        self.p.frame(&mut self.d, self.now);
        let s = seen(&self.p, image(ID), self.now);
        self.out.push((s, top));
        let mut more = Vec::new();
        run(
            &mut self.p,
            &mut self.d,
            self.now,
            self.now + 60 * MS,
            &mut more,
        );
        self.out.extend(more.into_iter().map(|s| (s, top)));
        self.now += 60 * MS;
    }

    /// One more row of the block, the view at line `top`.
    fn row(&mut self, top: Option<usize>) {
        self.now += 120 * MS;
        let row = self.block[self.typed()].trim_end().to_string();
        self.lines.push(format!("     {row}"));
        self.draw(top);
    }
}

/// Every conversation line in the agent's view is where the agent has it,
/// and the card's first row as well.
fn same_as_agent(t: &Talk, s: &Seen, top: usize, from: usize, what: &str) {
    let card = i32::try_from(from).unwrap() - i32::try_from(top).unwrap();
    if card < i32::try_from(ROOM).unwrap() {
        assert_eq!(s.card, Some(card), "{what}: the card at {:?}", s.now);
    }
    let view = t.lines.iter().skip(top).take(ROOM).enumerate();
    for (y, line) in view.filter(|(_, l)| l.contains("Line ")) {
        assert_eq!(
            at(&s.rows, line),
            Some(y),
            "{what}: {line:?} at {:?}",
            s.now
        );
    }
}

/// The wheel up thrice and down thrice, three lines each, while the block is
/// typed; the agent stays at the line it was scrolled to, or goes on to its
/// end with more wheels.
fn wheeled(said: usize, total: u16, up_at: usize, held: usize, gap: usize) -> Talk {
    let mut t = Talk::new(said, total);
    for _ in 0..up_at {
        t.row(None);
    }
    assert!(t.out.last().unwrap().0.card.is_some(), "shown early");
    let start = t.end();
    for n in 1..=3 {
        t.draw(Some(start.saturating_sub(3 * n)));
    }
    for _ in 0..held {
        t.row(Some(start.saturating_sub(9)));
    }
    for n in (0..3).rev() {
        for _ in 0..gap {
            t.row(Some(start.saturating_sub(3 * n + 3)));
        }
        t.draw(Some(start.saturating_sub(3 * n)));
    }
    t
}

/// The frames from the first that the agent's view is scrolled in.
fn scrolled(t: &Talk, from: usize, what: &str) {
    for (s, top) in &t.out {
        if let Some(top) = top {
            same_as_agent(t, s, *top, from, what);
        }
    }
}

#[test]
fn a_wheel_the_agent_follows_is_followed_to_the_turns_end() {
    for said in [30, 40] {
        for total in [22, 41] {
            for (up_at, held, gap) in [(10, 6, 1), (10, 1, 0), (6, 3, 2), (3, 8, 1), (12, 0, 2)] {
                let what = format!("{said} {total} {up_at} {held} {gap}");
                let mut t = wheeled(said, total, up_at, held, gap);
                let from = t.from;
                let start = t.out.iter().rev().find_map(|(_, top)| *top).unwrap();
                // The view stays where it is while the rest is typed.
                while t.typed() + 1 < usize::from(total) {
                    t.row(Some(start));
                }
                scrolled(&t, from, &what);
                // The last row, and the agent back at its end.
                t.row(None);
                let mut settled = Vec::new();
                let (a, b) = (t.now, t.now + 2000 * MS);
                run(&mut t.p, &mut t.d, a, b, &mut settled);
                let s = settled
                    .last()
                    .map_or_else(|| seen(&t.p, image(ID), t.now), Clone::clone);
                same_as_agent(&t, &s, t.end(), from, &what);
            }
        }
    }
}

/// The person wheels on to the conversation's end while the block is still
/// typed: rows move with the agent's only.
#[test]
fn back_at_the_end_rows_move_only_with_the_agents() {
    for (total, up_at, held, gap) in [(22, 8, 2, 1), (41, 10, 6, 1), (41, 6, 1, 0)] {
        let what = format!("{total} {up_at} {held} {gap}");
        let mut t = wheeled(40, total, up_at, held, gap);
        let from = t.from;
        scrolled(&t, from, &what);
        let first = t.out.len();
        while t.typed() + 1 < usize::from(total) {
            let end = t.end();
            t.draw(None);
            let s = &t.out.last().unwrap().0;
            same_as_agent(&t, s, end, from, &what);
            t.row(None);
            let end = t.end();
            let s = &t.out.last().unwrap().0;
            same_as_agent(&t, s, end, from, &what);
        }
        assert!(
            t.out[first..].iter().all(|(s, _)| s.card.is_some()),
            "{what}"
        );
    }
}

/// The wheel by one, two or three lines, with fewer rows of the block typed
/// in the same update: the agent's grid from the first on. With nothing under
/// the block, as many rows as lines leave the agent's screen as it was: they
/// move nothing, and the view is told by the next wheel.
#[test]
fn a_scroll_in_the_same_update_as_new_rows_is_seen() {
    for by in 1..=3 {
        for grown in 0..by {
            for total in [22, 41] {
                let what = format!("by {by}, {grown} rows, {total}");
                let mut t = Talk::new(40, total);
                for _ in 0..8 {
                    t.row(None);
                }
                for _ in 0..grown {
                    let row = t.block[t.typed()].trim_end().to_string();
                    t.lines.push(format!("     {row}"));
                }
                let top = t.end() - by;
                t.now += 120 * MS;
                t.draw(Some(top));
                for _ in 0..6 {
                    t.row(Some(top));
                }
                let from = t.from;
                scrolled(&t, from, &what);
            }
        }
    }
}

/// The wheel by three lines in the same update as three rows of the block,
/// `OpenCode`'s status line under it, and no wheel after: the rows typed would
/// have put the block higher, so the view is scrolled. The agent's grid shows
/// from that update on, and no row is moved by Tiles as the view stays, comes
/// back to its end, and the block ends.
#[test]
fn a_scroll_by_as_many_lines_as_new_rows_is_seen() {
    for total in [22, 41] {
        let what = format!("{total}");
        let mut t = Talk::new(40, total);
        t.status = true;
        for _ in 0..8 {
            t.row(None);
        }
        assert!(
            t.out.last().unwrap().0.card.is_some(),
            "{what}: shown early"
        );
        for _ in 0..3 {
            let row = t.block[t.typed()].trim_end().to_string();
            t.lines.push(format!("     {row}"));
        }
        let top = t.end() - 3;
        t.now += 120 * MS;
        t.draw(Some(top));
        for _ in 0..4 {
            t.row(Some(top));
        }
        let from = t.from;
        scrolled(&t, from, &what);
        while t.typed() + 1 < usize::from(total) {
            t.row(None);
            let end = t.end();
            same_as_agent(&t, &t.out.last().unwrap().0, end, from, &what);
        }
        t.row(None);
        let mut settled = Vec::new();
        let (a, b) = (t.now, t.now + 2000 * MS);
        run(&mut t.p, &mut t.d, a, b, &mut settled);
        let s = settled
            .last()
            .map_or_else(|| seen(&t.p, image(ID), t.now), Clone::clone);
        same_as_agent(&t, &s, t.end(), from, &what);
    }
}

/// A card in its own place, under Pi's box, lays nothing out ahead: a scroll
/// leaves it as it is. With the view back at its end, every frame is the one
/// the same talk shows with no scroll at all.
#[test]
fn a_card_in_its_own_place_is_left_as_it_is() {
    for total in [22, 41] {
        let talk = |wheel: bool| {
            let mut t = Talk::with(40, total, true);
            for _ in 0..8 {
                t.row(None);
            }
            let start = t.end();
            for by in [3, 6, 3] {
                t.draw(wheel.then(|| start - by));
            }
            let back = t.out.len();
            t.draw(None);
            for _ in 0..4 {
                t.row(None);
            }
            (t, back)
        };
        let ((wheeled, back), (still, _)) = (talk(true), talk(false));
        assert!(still.out[back].0.card.is_some(), "{total}: shown");
        assert_eq!(wheeled.out.len(), still.out.len(), "{total}");
        for ((w, _), (s, _)) in wheeled.out.iter().zip(&still.out).skip(back) {
            assert_eq!(w.card, s.card, "{total}: the card at {:?}", w.now);
            assert_eq!(w.rows, s.rows, "{total}: the rows at {:?}", w.now);
        }
    }
}

/// The person writes two lines in the box while the block is typed, and
/// clears them: the box grows and shrinks back, and the block with the
/// conversation goes up and back down. No wheel: the block lower over a
/// lower box is no scroll, and once the box is back every frame is the one
/// the same talk shows with the box never moved.
#[test]
fn a_box_that_moves_is_no_scroll() {
    for total in [22, 41] {
        let talk = |moved: bool| {
            let mut t = Talk::new(40, total);
            for _ in 0..8 {
                t.row(None);
            }
            let grown = if moved { 2 } else { 0 };
            t.taller = grown;
            t.draw(None);
            for _ in 0..2 {
                t.row(None);
            }
            t.taller = 0;
            t.draw(None);
            let back = t.out.len();
            for _ in 0..4 {
                t.row(None);
            }
            (t, back)
        };
        let ((moved, back), (still, _)) = (talk(true), talk(false));
        assert!(still.out[back].0.card.is_some(), "{total}: shown");
        assert_eq!(moved.out.len(), still.out.len(), "{total}");
        for ((m, _), (s, _)) in moved.out.iter().zip(&still.out).skip(back) {
            assert_eq!(m.card, s.card, "{total}: the card at {:?}", m.now);
            assert_eq!(m.rows, s.rows, "{total}: the rows at {:?}", m.now);
        }
    }
}

/// A dialog over the whole screen, the input box with it, for a moment
/// while the block is typed: no scroll, and the card comes back as planned.
#[test]
fn a_dialog_over_the_box_is_no_scroll() {
    for total in [22, 41] {
        let mut t = Talk::new(40, total);
        for _ in 0..8 {
            t.row(None);
        }
        let planned = t.out.last().unwrap().0.card;
        assert!(planned.is_some(), "{total}: shown early");
        let mut dialog = "\x1b[?2026h".to_string();
        for y in 1..=40 {
            dialog += &format!("\x1b[{y};1H\x1b[48;2;30;30;30m\x1b[K");
        }
        dialog += "\x1b[12;20HSelect a model\x1b[14;20H> scripted loop\x1b[?2026l";
        t.now += 120 * MS;
        t.p.feed(dialog.as_bytes(), t.now);
        t.p.frame(&mut t.d, t.now);
        let mut skip = Vec::new();
        let (a, b) = (t.now, t.now + 300 * MS);
        run(&mut t.p, &mut t.d, a, b, &mut skip);
        t.now += 300 * MS;
        t.draw(None);
        let s = &t.out.last().unwrap().0;
        assert_eq!(s.card, planned, "{total}: back as planned");
    }
}

/// A recorded session with a wheel: from its first wheel key to three
/// seconds after the block's last row, the frames in which a row that stands
/// in the agent's view and in Tiles' is not at the agent's row, or is missing
/// from Tiles', and the frames with the card away though the agent's block is
/// in view.
fn replay(path: &Path) -> (Vec<String>, usize, usize) {
    let read = std::fs::read(path).unwrap();
    let bytes = log::from_text(&read).unwrap_or(read);
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    let mut p = pipe(size);
    let mut d = Cards::default();
    let mut direct = vt100::Parser::new(size.0, size.1, 0);
    let mut card: Option<(CardId, String)> = None;
    let (mut wheel, mut ended) = (None, None);
    let mut off = Vec::new();
    let (mut gone, mut frames) = (0, 0);
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(3), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                p.resize(*rows, *cols, *now);
                direct.screen_mut().set_size(*rows, *cols);
            }
            Rec::Card { id, cols, rows } => {
                d.known.insert(*id, (*cols, *rows));
                d.fresh.push(*id);
                card = Some((*id, String::new()));
            }
            Rec::Out(b) => {
                p.feed(b, *now);
                direct.process(b);
            }
            Rec::In(b) if b.starts_with(b"\x1b[<6") && card.is_some() => {
                wheel.get_or_insert(*now);
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        let mut turns = 0;
        while let Some(due) = p.due().map(|t| t.max(*now)).filter(|t| *t < later) {
            p.frame(&mut d, due);
            turns += 1;
            if turns > 500 {
                break;
            }
            let Some((id, _)) = &card else { continue };
            let s = seen(&p, *id, due);
            let agent: Vec<String> = direct.screen().rows(0, size.1).collect();
            // The wheel's answer may come a frame later.
            let Some(start) = wheel else { continue };
            if due < start + 150 * MS || ended.is_some_and(|e| due > e + Duration::from_secs(3)) {
                continue;
            }
            let found = agent.iter().enumerate().find_map(|(y, r)| {
                let t = block::find(&r.chars().collect::<Vec<_>>());
                t.first().map(|t| (y, t.row, t.rows))
            });
            let typed = agent
                .iter()
                .filter_map(|r| {
                    let t = block::find(&r.chars().collect::<Vec<_>>());
                    t.first().map(|t| t.row == t.rows)
                })
                .any(|last| last);
            if typed && ended.is_none() {
                ended = Some(due);
            }
            frames += 1;
            if let Some((y, first, _)) = found {
                let own = i32::try_from(y).unwrap() - i32::from(first) + 1;
                gone += usize::from(s.card.is_none());
                if s.card.is_some_and(|c| c != own) {
                    off.push(format!(
                        "{} ms card {:?}, agent {own}",
                        due.as_millis(),
                        s.card
                    ));
                }
            }
            for (y, line) in agent.iter().enumerate().take(30) {
                let t = line.trim();
                if t.len() > 8 && !t.contains("[tile:") && !s.rows[y].contains(t) {
                    let short: String = t.chars().take(18).collect();
                    let there = at(&s.rows, t);
                    off.push(format!(
                        "{} ms {short:?} {y}, Tiles {there:?}",
                        due.as_millis()
                    ));
                }
            }
        }
    }
    (off, gone, frames)
}

#[test]
#[ignore = "logs are not in the repository: TILES_WHEELED=<logs, : between>"]
fn a_wheel_in_a_recorded_session_moves_no_row() {
    let mut wrong = 0;
    for path in std::env::var("TILES_WHEELED").unwrap().split(':') {
        let (off, gone, frames) = replay(Path::new(path));
        println!(
            "{path}: {frames} frames, off {} {off:#?}, away {gone}",
            off.len()
        );
        wrong += off.len() + gone;
    }
    assert_eq!(wrong, 0);
}
