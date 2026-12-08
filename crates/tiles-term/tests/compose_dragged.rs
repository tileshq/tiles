//! A drag under a card. An agent draws a frame of its old width while the
//! screen is narrow, and what wraps stays on rows its block then passes:
//! Tiles moves no row of its own, and no row of the card is taken back. The
//! screen is drawn with each agent's own input box, the card shown early by
//! default and never.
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

fn pipe(size: (u16, u16), early: When) -> Pipe {
    let facts = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(early);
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

/// One frame: the card's first row, if a piece of it shows; its rows in view
/// that are not drawn between two that are, text over them or not, and those
/// over the box that are blank and not drawn; all its rows over the box that
/// are not drawn; and the text.
#[derive(Debug, Clone)]
struct Seen {
    now: Duration,
    card: Option<i32>,
    holes: usize,
    blank: usize,
    undrawn: Vec<u16>,
    rows: Vec<String>,
}

fn seen(p: &Pipe, card: CardId, now: Duration) -> Seen {
    let f = p.shown().expect("a frame");
    let rows = rows(f);
    let mine: Vec<_> = f.bands.iter().filter(|b| b.card == card).collect();
    let top = mine.first().map(|b| i32::from(b.row) - i32::from(b.first));
    let total = mine.first().map_or(0, |b| i32::from(b.card_rows));
    let from = top.unwrap_or(0);
    // Under the conversation's last row is the box.
    let foot = rows
        .iter()
        .position(|r| r.contains('▣') && r.ends_with("scripted"));
    let foot = foot.unwrap_or(rows.len());
    let drawn = |y: &u16| mine.iter().any(|b| (b.row..b.row + b.rows).contains(y));
    let undrawn: Vec<u16> = (from.max(0)..from + total)
        .filter_map(|y| u16::try_from(y).ok())
        .filter(|y| usize::from(*y) < foot)
        .filter(|y| !drawn(y))
        .collect();
    let last = mine.iter().map(|b| b.row + b.rows).max().unwrap_or(0);
    let first = mine.iter().map(|b| b.row).min().unwrap_or(0);
    let holes = undrawn
        .iter()
        .filter(|y| (first..last).contains(*y))
        .count();
    let blank = undrawn
        .iter()
        .filter(|y| rows[usize::from(**y)].trim().is_empty());
    Seen {
        now,
        card: top,
        holes,
        blank: blank.count(),
        undrawn,
        rows,
    }
}

/// Where a line is, when it is there once.
fn once(rows: &[String], line: &str) -> Option<i32> {
    let mut y = rows.iter().enumerate().filter(|(_, r)| r.trim() == line);
    let first = y.next().map(|(y, _)| y);
    let first = first.filter(|_| y.next().is_none())?;
    i32::try_from(first).ok()
}

/// The lines that Tiles moved from one frame to the next: not as far as the
/// agent did, or the other way.
fn moved(was: &(Seen, Vec<String>), now: &(Seen, Vec<String>)) -> Vec<String> {
    let mut out = Vec::new();
    for line in &was.0.rows {
        let t = line.trim();
        if t.len() < 4 || t.contains("Build") || t.contains('╹') {
            continue;
        }
        let places = (once(&was.0.rows, t), once(&now.0.rows, t));
        let (Some(a), Some(b)) = places else { continue };
        let by = match (once(&was.1, t), once(&now.1, t)) {
            (Some(a), Some(b)) => b - a,
            _ => 0,
        };
        if b != a && !(by.min(0)..=by.max(0)).contains(&(b - a)) {
            let short: String = t.chars().take(18).collect();
            out.push(format!("{} ms {short:?} {a} > {b}", now.0.now.as_millis()));
        }
    }
    out
}

/// What was wrong in a session.
#[derive(Debug, Default)]
struct Judged {
    frames: usize,
    moves: Vec<String>,
    /// Frames with no piece of the card, or a row of it lost: one inside it
    /// not drawn, one the agent has its token on not drawn, or once the agent
    /// has its last row a blank one.
    gone: usize,
    lost: Vec<(u128, usize)>,
    /// Where the card's first row was, at each change.
    tops: Vec<(u128, Option<i32>)>,
    /// Its moves that are not the agent's.
    jumps: Vec<String>,
}

/// The screen row of the card's first row as the agent has it, and whether
/// its last row is on the screen.
fn agent_top(rows: &[String]) -> (Option<i32>, bool) {
    let mut top = None;
    let mut ends = false;
    for (y, row) in rows.iter().enumerate() {
        for t in block::find(&row.chars().collect::<Vec<_>>()) {
            let y = i32::try_from(y).unwrap_or(i32::MAX);
            top.get_or_insert(y - i32::from(t.row) + 1);
            ends |= t.row == t.rows;
        }
    }
    (top, ends)
}

impl Judged {
    fn see(&mut self, was: &mut Option<(Seen, Vec<String>)>, now: (Seen, Vec<String>)) {
        if now.0.card.is_none() && was.is_none() {
            return;
        }
        let ms = now.0.now.as_millis();
        self.frames += 1;
        self.gone += usize::from(now.0.card.is_none());
        let (agent, ends) = agent_top(&now.1);
        let token = |y: &&u16| {
            let row = now.1.get(usize::from(**y)).map_or("", String::as_str);
            !block::find(&row.chars().collect::<Vec<_>>()).is_empty()
        };
        let held = now.0.undrawn.iter().filter(token).count();
        let lost = now.0.holes + held + if ends { now.0.blank } else { 0 };
        if lost > 0 {
            self.lost.push((ms, lost));
        }
        if self.tops.last().is_none_or(|t| t.1 != now.0.card) {
            self.tops.push((ms, now.0.card));
        }
        if let Some(was) = was {
            self.moves.extend(moved(was, &now));
            let by = agent.zip(agent_top(&was.1).0).map_or(0, |(a, b)| a - b);
            if let (Some(a), Some(b)) = (was.0.card, now.0.card)
                && b != a
                && !(by.min(0)..=by.max(0)).contains(&(b - a))
            {
                self.jumps
                    .push(format!("{ms} ms {a} > {b}, the agent's by {by}"));
            }
        }
        *was = Some(now);
    }

    /// The card showed, and no row of it was lost.
    fn whole(&self) -> bool {
        self.frames > 0 && self.gone == 0 && self.lost.is_empty()
    }

    fn good(&self) -> bool {
        self.whole() && self.moves.is_empty() && self.jumps.is_empty()
    }
}

/// A recorded session with a drag, from the card's first frame to 500 ms
/// after its block's last row: the reply pushes it after that.
fn replay(path: &Path) -> Judged {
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
    let mut p = pipe(size, When::ByDefault);
    let mut d = Cards::default();
    let mut direct = vt100::Parser::new(size.0, size.1, 0);
    let (mut card, mut ended) = (None, None);
    let mut out = Judged::default();
    let mut was = None;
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
                card = Some(*id);
            }
            Rec::Out(b) => {
                p.feed(b, *now);
                direct.process(b);
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        let w = direct.screen().size().1;
        let agent: Vec<String> = direct.screen().rows(0, w).collect();
        if card.is_some() && ended.is_none() {
            let last = |r: &String| {
                let found = block::find(&r.chars().collect::<Vec<_>>());
                found.iter().any(|t| t.row == t.rows)
            };
            ended = agent.iter().any(last).then_some(*now);
        }
        let mut turns = 0;
        while let Some(due) = p.due().map(|t| t.max(*now)).filter(|t| *t < later) {
            p.frame(&mut d, due);
            turns += 1;
            if turns > 500 {
                break;
            }
            let over = ended.is_some_and(|e| due > e + Duration::from_millis(500));
            let Some(card) = card.filter(|_| !over) else {
                continue;
            };
            let s = seen(&p, card, due);
            out.see(&mut was, (s, agent.clone()));
        }
    }
    out
}

/// The agent whose input box is under the talk.
#[derive(Debug, Clone, Copy)]
enum Agent {
    OpenCode,
    Claude,
    Codex,
    Pi,
}

impl Agent {
    /// Its input box: four rows.
    fn input(self) -> Vec<String> {
        let rule = "─".repeat(78);
        match self {
            Self::OpenCode => {
                let rows = ["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from);
                let foot = format!("  ╹{}", "▀".repeat(75));
                rows.into_iter().chain([foot]).collect()
            }
            Self::Claude => vec![rule.clone(), "❯ ".into(), String::new(), rule],
            Self::Pi => vec![rule.clone(), " ".into(), String::new(), rule],
            Self::Codex => vec!["› ".into(), String::new(), String::new(), String::new()],
        }
    }
}

/// `agent`'s screen of 40 rows and 80 columns as it draws it again: each row
/// from its text's own column, blank to the 80th.
fn screen(lines: &[String], agent: Agent) -> Vec<u8> {
    let mut all = lines.to_vec();
    all.extend([String::new(), "     ▣  Build · scripted".into()]);
    let from = all.len().saturating_sub(33);
    let mut rows = all[from..].to_vec();
    rows.resize(34, String::new());
    rows.extend(agent.input());
    rows.push("   esc interrupt".into());
    let mut out = "\x1b[?2026h\x1b[48;2;10;10;10m".to_string();
    for (y, row) in rows.iter().enumerate() {
        let from = row.len() - row.trim_start().len();
        let from = if row.is_empty() { 5 } else { from.min(5) };
        let text: String = row.chars().skip(from).collect();
        out += &format!("\x1b[{};{}H{text:75}", y + 1, from + 1);
    }
    out += "\x1b[36;6H\x1b[?2026l";
    out.into_bytes()
}

/// How the last line said and the line before the block end: what of each
/// wraps at 60 columns to the start of the row under it, where the agent
/// never draws again. None; a tail with a blank column before the block's;
/// one right up to it; and one beside each of two rows.
const TAILS: [(&str, &str); 4] = [
    ("", "]"),
    ("", "title=Signups dipped in W3]"),
    ("", "title=Signups fell in W3]"),
    (
        ", which runs on past where a narrower window wraps it",
        "title=Signups fell in W3]",
    ),
];

/// A block of 22 rows under `said` lines, the window dragged to 60 columns
/// and back at its 8th row, the agent drawing for 80 at 60; the last line
/// said and the line before the block end with `tails`.
fn dragged(
    (agent, early): (Agent, When),
    said: usize,
    to: usize,
    (last, tail): (&str, &str),
) -> Judged {
    let mut p = pipe((40, 80), early);
    let mut d = Cards::default();
    let mut direct = vt100::Parser::new(40, 80, 0);
    let mut now = Duration::ZERO;
    let mut lines = vec![String::new()];
    lines.extend((0..said).map(|n| {
        let end = if n + 1 == said { last } else { "" };
        format!("     Line {n:02} of the talk{end}.")
    }));
    lines.push(format!(
        "     * tiles_tiles_chart [v=1, form=column, {tail}"
    ));
    lines.push(String::new());
    let mut out = Judged::default();
    let mut was = None;
    p.feed(b"\x1b[?1049h", now);
    direct.process(b"\x1b[?1049h");
    d.known.insert(image(ID), (50, 22));
    // The agent's own screen is as wide as the window.
    let mut step = |p: &mut Pipe, bytes: &[u8], now: Duration, until: Duration| {
        let (rows, cols) = p.size();
        direct.screen_mut().set_size(rows, cols);
        p.feed(bytes, now);
        direct.process(bytes);
        let agent: Vec<String> = direct.screen().rows(0, cols).collect();
        let mut at = now;
        let mut turns = 0;
        while let Some(due) = p.due().map(|t| t.max(at)).filter(|t| *t < until) {
            p.frame(&mut d, due);
            at = due;
            out.see(&mut was, (seen(p, image(ID), due), agent.clone()));
            turns += 1;
            assert!(turns < 500);
        }
    };
    step(&mut p, &screen(&lines, agent), now, now + 180 * MS);
    for (n, row) in block::lines(ID, 22, "", 60).iter().enumerate().take(to) {
        now += 180 * MS;
        lines.push(format!("     {}", row.trim_end()));
        if n == 8 {
            // The agent has not heard of the size when it draws.
            for cols in [70, 60] {
                p.resize(40, cols, now);
                step(&mut p, b"", now, now + 30 * MS);
                now += 30 * MS;
            }
            step(&mut p, &screen(&lines, agent), now, now + 60 * MS);
            now += 60 * MS;
            for cols in [70, 80] {
                p.resize(40, cols, now);
                step(&mut p, b"", now, now + 30 * MS);
                now += 30 * MS;
            }
        }
        step(&mut p, &screen(&lines, agent), now, now + 180 * MS);
    }
    now += 180 * MS;
    step(&mut p, b"", now, now + 600 * MS);
    out
}

/// Text that stays on rows the block passes parts it: the card is not given
/// back, and no row of it is lost when its block ends; `judge` says what else
/// must hold. A card held till its block is whole may not show in a case at
/// all; it shows in some.
fn drags(agent: Agent, early: When, judge: fn(&Judged) -> bool) {
    let mut wrong = String::new();
    let mut shown = 0;
    for said in [8, 14, 20, 40] {
        for to in [12, 22] {
            for tails in TAILS {
                let j = dragged((agent, early), said, to, tails);
                shown += usize::from(j.frames > 0);
                let held = early == When::Never && j.frames == 0;
                let right = j.whole() && judge(&j);
                if !right && !held {
                    wrong += &format!("{said} {to} {tails:?}: {j:?}\n");
                }
            }
        }
    }
    assert!(shown > 0, "{agent:?} {early:?}: the card never showed");
    assert!(wrong.is_empty(), "{agent:?} {early:?}:\n{wrong}");
}

#[test]
#[ignore = "OpenCode's early card is off by default on main; its moved leftover text is cured \
            when the early card stands at the agent's own place (planned after v0.3.1)"]
fn a_drag_under_an_early_card_moves_no_row() {
    drags(Agent::OpenCode, When::ByDefault, Judged::good);
}

/// The early card in `OpenCode`'s box shows and loses no row of itself under a
/// drag. This does not judge moved text: `a_drag_under_an_early_card_moves_no_row`
/// does.
#[test]
fn a_drag_under_opencodes_early_card_loses_no_card_row() {
    drags(Agent::OpenCode, When::ByDefault, Judged::whole);
}

#[test]
fn a_drag_under_an_early_card_in_claudes_box_moves_no_row() {
    drags(Agent::Claude, When::ByDefault, Judged::good);
}

#[test]
fn a_drag_under_an_early_card_in_codexs_box_moves_no_row() {
    drags(Agent::Codex, When::ByDefault, Judged::good);
}

#[test]
fn a_drag_under_an_early_card_in_pis_box_moves_no_row() {
    drags(Agent::Pi, When::ByDefault, Judged::good);
}

#[test]
fn a_drag_under_a_held_card_moves_no_row() {
    for agent in [Agent::OpenCode, Agent::Claude, Agent::Codex, Agent::Pi] {
        drags(agent, When::Never, Judged::good);
    }
}

/// A notice over one row of the block is on screen in every frame: where a
/// layout of ours would take its row over the top, the agent's own shows.
#[test]
fn a_notice_over_an_early_cards_row_is_never_off_the_screen() {
    for total in [22, 40] {
        for said in [2, 14] {
            for typed in [6, 28] {
                for at in (1..typed - 1).step_by(3) {
                    let Some((before, after)) = noticed(said, (total, typed), at) else {
                        continue;
                    };
                    let case = format!("{total} {said} {typed} {at}");
                    assert!(before.card.is_some(), "{case}: shown early");
                    assert!(
                        after.rows.iter().any(|r| r.contains("Update ready")),
                        "{case}: {:?}",
                        after.rows
                    );
                    assert!(after.card.is_some(), "{case}: gone");
                }
            }
        }
    }
}

/// The frame before and after a notice is drawn over row `at` of a block of
/// `total` rows, `typed` of them in; `None` when it is out of view, or the
/// card was not early.
fn noticed(said: usize, (total, typed): (usize, usize), at: usize) -> Option<(Seen, Seen)> {
    let mut p = pipe((40, 80), When::ByDefault);
    let mut d = Cards::default();
    let mut now = Duration::ZERO;
    let mut lines = vec![String::new()];
    lines.extend((0..said).map(|n| format!("     Line {n:02} of the talk.")));
    lines.push(String::new());
    p.feed(b"\x1b[?1049h", now);
    p.feed(&screen(&lines, Agent::OpenCode), now);
    p.frame(&mut d, now);
    let rows = u16::try_from(total).ok()?;
    d.known.insert(image(ID), (50, rows));
    for row in block::lines(ID, rows, "", 60).iter().take(typed) {
        now += 180 * MS;
        lines.push(format!("     {}", row.trim_end()));
        p.feed(&screen(&lines, Agent::OpenCode), now);
        p.frame(&mut d, now);
    }
    let before = seen(&p, image(ID), now);
    before.card?;
    let y = said + 2 + at;
    let off = (lines.len() + 2).saturating_sub(33);
    if y < off {
        return None;
    }
    let mut direct = vt100::Parser::new(40, 80, 0);
    direct.process(&screen(&lines, Agent::OpenCode));
    let row = direct.screen().rows(0, 80).nth(y - off)?;
    if !row.contains("[tile:") {
        return None;
    }
    now += 180 * MS;
    let note = format!(
        "\x1b[?2026h\x1b[{};1HUpdate ready{:60}\x1b[?2026l",
        y - off + 1,
        ""
    );
    p.feed(note.as_bytes(), now);
    p.frame(&mut d, now);
    Some((before, seen(&p, image(ID), now)))
}

#[test]
#[ignore = "logs are not in the repository: TILES_DRAG=<logs, : between>"]
fn a_drag_in_a_recorded_session_moves_no_row() {
    let mut wrong = 0;
    for path in std::env::var("TILES_DRAG").unwrap().split(':') {
        let j = replay(Path::new(path));
        println!("{path}: {j:?}");
        wrong += usize::from(!j.good());
    }
    assert_eq!(wrong, 0);
}
