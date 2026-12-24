//! The seeds a `composed-screen` trial may start from: the cases the
//! scene's own tests hold an early card's resize sequence to
//! (`compose::scene::tests`), and two probes of it, each look for look as
//! the test has it. Their own asserts read the scene's insides; here every
//! frame is held to the model's properties instead, and the trial goes on
//! from the seed's last screen. The agent is kept typed as far as each
//! screen shows, so what it has typed is its own at every look.

use std::time::Duration;

use tear_host::Failure;
use tiles_term::compose::scene::{MOST, REDRAW, When};

use crate::compose::{Agent, Layout, Screen, token};

const MS: Duration = Duration::from_millis(1);
/// The card's rows in the scene's tests.
const N: u16 = 22;
/// The row of `OpenCode`'s input on its 40-row screen.
const INPUT: u16 = 36;
/// The wheel's moves in the scene's wheel tests: lines up from the end.
const UPS: [usize; 12] = [2, 4, 6, 8, 10, 12, 12, 10, 8, 6, 4, 2];

/// The seeds, by number.
pub const NAMES: &[&str] = &[
    "resized while the person reads above, by default",
    "resized while the person reads above, always",
    "rows in the looks of resizes, by default",
    "rows in the looks of resizes, always",
    "a resize seen only by a look",
    "rows back in view where they stood",
    "half a row cut off and back, under row 10",
    "half a row cut off and back, its second half",
    "half a row typed slowly",
    "half a row typed slowly in the looks of resizes",
    "a screen drawn for the new size with the block still cut",
    "wheeled in the agent's view while it types",
    "a resize that cut nothing, then the wheel",
    "a drag in width alone, row 10, by default",
    "a drag in width alone, half of row 11, by default",
    "a drag in width alone, more of row 11, by default",
    "a drag in width alone, row 10, always",
    "a drag in width alone, half of row 11, always",
    "a drag in width alone, more of row 11, always",
    "resized to 38 rows while wheeled up, by default",
    "resized to 38 rows while wheeled up, always",
    "resized to 40 rows while wheeled up, by default",
    "resized to 40 rows while wheeled up, always",
    "wheeled up and held still, by default",
    "wheeled up and held still, always",
    "wheeled up as the card first shows, by default",
    "wheeled up as the card first shows, always",
    "wheeled up as a card first shows in its own place (Pi)",
    "half a row begun in the look of a resize, by default",
    "half a row begun in the look of a resize, always",
    "a change in view is the resize's up to the redraw, by default",
    "a change in view is the resize's up to the redraw, always",
    "probe: a matching half row after scrollback and a resize",
    "probe: row 11 clipped and restored in the first look",
    "probe: row 11 clipped and restored after a kept frame",
];

/// Runs seed `seed` on a fresh trial.
pub fn run(s: &mut Screen, seed: usize) -> Result<(), Failure> {
    let when = |always: bool| {
        if always {
            When::Always
        } else {
            When::ByDefault
        }
    };
    match seed {
        0 | 1 => resized_reading_above(s, when(seed == 1)),
        2 | 3 => rows_in_resize_looks(s, when(seed == 3)),
        4 => seen_only_by_a_look(s),
        5 => dragged_over(s, 34, 30),
        6 => dragged_over(s, 35, 33),
        7 => dragged_over(s, 36, 33),
        8 => typed_slowly(s, false),
        9 => typed_slowly(s, true),
        10 => drawn_still_cut(s),
        11 => wheeled(s, false),
        12 => wheeled(s, true),
        13..=18 => {
            let k = seed - 13;
            dragged_across(s, when(k >= 3), 34 + k % 3)
        }
        19..=22 => {
            let k = seed - 19;
            wheeled_and_resized(s, when(k % 2 == 1), if k < 2 { 38 } else { 40 })
        }
        23 | 24 => held_still(s, when(seed == 24)),
        25 | 26 => first_shows(s, when(seed == 26)),
        27 => pi_first_shows(s),
        28 | 29 => begun_in_a_resize(s, when(seed == 29)),
        30 | 31 => change_in_view(s, when(seed == 31)),
        32 => equal_prefix(s),
        33 | 34 => restored(s, seed == 33),
        _ => Err(Failure::assert("seed", format!("no seed {seed}"))),
    }
}

/// A fresh trial as the scene's tests open it: 40 by 60, the cursor in
/// `OpenCode`'s input.
fn lab(s: &mut Screen, when: When) {
    s.begin(when, Agent::new(Layout::OpenCode, 80, 2, N, 40), 60);
    s.term.cursor = (INPUT, true);
}

/// The states of `OpenCode`'s reply on `rows` rows, its block of [`N`]
/// rows typed in pieces, as the scene's tests make them; the last is the
/// first with the block whole.
fn typed(rows: u16) -> Vec<Vec<String>> {
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    let mut out = Vec::new();
    let mut tick = 0;
    let mut draw = |talk: &[String]| {
        tick += 1;
        out.push(Layout::OpenCode.draw(rows, talk, tick));
    };
    draw(&talk);
    talk.push("  Here is".into());
    draw(&talk);
    talk.pop();
    talk.push("  Here is the chart.".into());
    draw(&talk);
    talk.push("  ```ti".into());
    draw(&talk);
    talk.pop();
    talk.push("  ```tiles".into());
    draw(&talk);
    for k in 1..=N {
        let line = token(k, N);
        for cut in [5, 15] {
            talk.push(line[..cut].into());
            draw(&talk);
            talk.pop();
        }
        talk.push(line);
        draw(&talk);
    }
    out
}

/// The agent as typed to state `state` of [`typed`], drawing for `rows`.
fn sync(s: &mut Screen, state: usize, rows: u16) {
    let (at, part) = match state {
        0 => (0, 0),
        1 => (0, 9),
        2 => (1, 0),
        3 => (1, 7),
        4 => (2, 0),
        _ => {
            let (k, phase) = ((state - 5) / 3, (state - 5) % 3);
            match phase {
                0 => (2 + k, 5),
                1 => (2 + k, 15),
                _ => (3 + k, 0),
            }
        }
    };
    let mut agent = Agent::new(Layout::OpenCode, 80, 2, N, rows);
    agent.goto(at, part);
    s.agent = agent;
}

/// The first `states` states of the reply, 45 ms apart.
fn half(s: &mut Screen, states: usize) -> Result<Vec<Vec<String>>, Failure> {
    let all = typed(40);
    for (i, state) in all[..states].iter().enumerate() {
        sync(s, i, 40);
        s.step(state)?;
    }
    Ok(all)
}

/// `OpenCode`'s 40-row screen of `talk`.
fn screen(rows: u16, talk: &[String], tick: usize) -> Vec<String> {
    Layout::OpenCode.draw(rows, talk, tick)
}

/// 80 lines and the sentence, as the wheel tests begin.
fn talk() -> Vec<String> {
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    talk
}

/// The agent of the wheel tests, `rows` of its block typed, its view `up`
/// lines off its end.
fn sync_talk(s: &mut Screen, rows: u16, typed: u16, view: Option<usize>) {
    let mut agent = Agent::new(Layout::OpenCode, 80, 1, N, rows);
    agent.goto(1 + usize::from(typed), 0);
    agent.hold_view(view);
    s.agent = agent;
}

fn resized_reading_above(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    half(s, 5 + 30)?;
    s.term.up = 5;
    s.resized();
    s.term.rows = 36;
    s.term.cursor.0 = Layout::OpenCode.input(36);
    let all = typed(36);
    let mut t = s.now;
    for (i, state) in all.iter().enumerate().skip(35) {
        if i == 61 {
            s.term.up = 0;
        }
        t += 200 * MS;
        sync(s, i, 36);
        s.at(t, state)?;
    }
    Ok(())
}

fn rows_in_resize_looks(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    half(s, 5 + 30)?;
    let screens = [typed(40), typed(39)];
    let mut t = s.now;
    for n in 35..screens[0].len() {
        let rows = if n % 2 == 0 { 40 } else { 39 };
        s.resized();
        s.term.rows = rows;
        s.term.cursor.0 = Layout::OpenCode.input(rows);
        t += 200 * MS;
        sync(s, n, rows);
        s.at(t, &screens[n % 2][n])?;
    }
    Ok(())
}

fn seen_only_by_a_look(s: &mut Screen) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let all = half(s, 5 + 30)?;
    let last = s.now;
    (s.term.rows, s.term.cursor) = (30, (29, false));
    let cut = &all[34][..30];
    s.at(last + 100 * MS, cut)?;
    s.at((last + MOST).saturating_sub(MS), cut)?;
    s.at(last + MOST, cut)?;
    sync(s, 34, 40);
    Ok(())
}

/// The window dragged every 500 ms between `cut` rows and its own, the
/// agent drawing state `state` again at each.
fn dragged_over(s: &mut Screen, state: usize, cut: u16) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let all = half(s, state + 1)?;
    let last = s.now;
    let on = &all[state];
    for n in 1..=8u32 {
        let t = if n < 8 {
            last + 500 * MS * n
        } else {
            last + MOST
        };
        s.resized();
        if n % 2 == 1 {
            (s.term.rows, s.term.cursor) = (cut, (cut - 1, false));
            s.at(t, &on[..usize::from(cut)])?;
        } else {
            (s.term.rows, s.term.cursor) = (40, (INPUT, true));
            s.at(t, on)?;
        }
    }
    sync(s, state, 40);
    Ok(())
}

fn typed_slowly(s: &mut Screen, resize: bool) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let all = half(s, 5 + 30)?;
    let row = token(11, N);
    let y = all[35]
        .iter()
        .position(|l| l.contains(&format!("10/{N:02}]")))
        .map_or(0, |y| y + 1);
    let mut t = s.now;
    for cut in 5..row.len() {
        let mut on = all[35].clone();
        row[..cut].clone_into(&mut on[y]);
        t += 700 * MS;
        if resize {
            s.resized();
        }
        sync(s, 35, 40);
        s.agent.goto(12, cut);
        s.at(t, &on)?;
    }
    Ok(())
}

fn drawn_still_cut(s: &mut Screen) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let all = half(s, 5 + 30)?;
    let last = s.now;
    s.resized();
    (s.term.rows, s.term.cursor) = (30, (29, false));
    s.at(last + 100 * MS, &all[34][..30])?;
    let drawn = &all[34][1..31];
    s.at(last + 210 * MS, drawn)?;
    s.at((last + MOST).saturating_sub(MS), drawn)?;
    s.at(last + MOST, drawn)?;
    sync(s, 34, 40);
    Ok(())
}

fn wheeled(s: &mut Screen, resize: bool) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let mut talk = talk();
    sync_talk(s, 40, 0, None);
    s.step(&screen(40, &talk, 1))?;
    for r in 1..=10 {
        talk.push(token(r, N));
        sync_talk(s, 40, r, None);
        s.step(&screen(40, &talk, 2))?;
    }
    if resize {
        s.resized();
        s.step(&screen(40, &talk, 2))?;
    }
    let at = talk.len();
    let mut r = 11;
    for up in UPS {
        if r <= N - 2 {
            talk.push(token(r, N));
            r += 1;
        }
        sync_talk(s, 40, r - 1, Some(at - up));
        s.at(s.now + 400 * MS, &screen(40, &talk[..at - up], 3))?;
    }
    for r in r..=N {
        talk.push(token(r, N));
        sync_talk(s, 40, r, None);
        s.at(s.now + 400 * MS, &screen(40, &talk, 4))?;
    }
    Ok(())
}

/// The window dragged in width every 500 ms, the agent drawing state
/// `state` again at each.
fn dragged_across(s: &mut Screen, when: When, state: usize) -> Result<(), Failure> {
    lab(s, when);
    let all = half(s, state + 1)?;
    let on = &all[state];
    let last = s.now;
    for n in 1..8u32 {
        s.resized();
        s.term.cols = if n % 2 == 1 { 58 } else { 60 };
        s.at(last + 500 * MS * n, on)?;
    }
    s.resized();
    s.term.cols = 60;
    s.at(last + MOST, on)?;
    sync(s, state, 40);
    Ok(())
}

fn wheeled_and_resized(s: &mut Screen, when: When, rows: u16) -> Result<(), Failure> {
    lab(s, when);
    let mut talk = talk();
    sync_talk(s, 40, 0, None);
    s.step(&screen(40, &talk, 1))?;
    for r in 1..=10 {
        talk.push(token(r, N));
        sync_talk(s, 40, r, None);
        s.step(&screen(40, &talk, 2))?;
    }
    let end = talk.len();
    let mut size = 40;
    let mut r = 11;
    for (i, up) in UPS.into_iter().enumerate() {
        if r <= N - 2 {
            talk.push(token(r, N));
            r += 1;
        }
        if i == 0 {
            s.resized();
            size = rows;
            s.term.rows = rows;
            s.term.cursor.0 = Layout::OpenCode.input(rows);
        }
        sync_talk(s, size, r - 1, Some(end - up));
        s.at(s.now + 400 * MS, &screen(size, &talk[..end - up], 3))?;
    }
    for r in r..=N {
        talk.push(token(r, N));
        sync_talk(s, size, r, None);
        s.at(s.now + 400 * MS, &screen(size, &talk, 4))?;
    }
    Ok(())
}

fn held_still(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    let mut talk = talk();
    sync_talk(s, 40, 0, None);
    s.step(&screen(40, &talk, 1))?;
    for r in 1..=10 {
        talk.push(token(r, N));
        sync_talk(s, 40, r, None);
        s.step(&screen(40, &talk, 2))?;
    }
    sync_talk(s, 40, 10, Some(talk.len() - 4));
    let moved = s.now + 300 * MS;
    let up = screen(40, &talk[..talk.len() - 4], 3);
    s.at(moved, &up)?;
    let mut t = moved;
    while t + 250 * MS < moved + MOST {
        t += 250 * MS;
        s.at(t, &up)?;
    }
    s.at(moved + MOST, &up)?;
    Ok(())
}

fn first_shows(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    let mut talk = talk();
    sync_talk(s, 40, 0, None);
    s.step(&screen(40, &talk, 1))?;
    let mut r = 0;
    let mut shown = false;
    while r < 2 || !shown {
        if r >= N - 1 {
            return Err(Failure::assert("seed", "the card never shown"));
        }
        r += 1;
        talk.push(token(r, N));
        sync_talk(s, 40, r, None);
        s.step(&screen(40, &talk, 2))?;
        shown |= s.card_shown();
    }
    let last = s.now;
    let moved = last + 100 * MS;
    let up = screen(40, &talk[..talk.len() - 1], 3);
    sync_talk(s, 40, r, Some(talk.len() - 1));
    s.at(moved, &up)?;
    s.at(last + MOST, &up)?;
    s.at(moved + MOST, &up)?;
    Ok(())
}

fn pi_first_shows(s: &mut Screen) -> Result<(), Failure> {
    s.begin(When::ByDefault, Agent::new(Layout::Pi, 30, 0, N, 36), 60);
    s.term.cursor = (32, true);
    let draw = |k: u16| {
        let mut talk: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
        talk.extend((1..=k).map(|r| token(r, N)));
        Layout::Pi.draw(36, &talk, 0)
    };
    // The agent with `k` rows typed, its view held `up` rows short of them.
    let agent = |k: u16, up: Option<u16>| {
        let mut agent = Agent::new(Layout::Pi, 30, 0, N, 36);
        agent.goto(usize::from(k), 0);
        agent.hold_view(up.map(|up| 30 + usize::from(k - up)));
        agent
    };
    s.step(&draw(0))?;
    let mut k = 0;
    let mut shown = false;
    while k < 2 || !shown {
        if k >= N - 1 {
            return Err(Failure::assert("seed", "the card never shown"));
        }
        k += 1;
        s.agent = agent(k, None);
        s.step(&draw(k))?;
        shown |= s.card_shown();
    }
    let last = s.now;
    let moved = last + 100 * MS;
    let up = draw(k - 1);
    s.agent = agent(k, Some(1));
    s.at(moved, &up)?;
    s.at(last + MOST, &up)?;
    s.at(moved + MOST, &up)?;
    Ok(())
}

fn begun_in_a_resize(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    let all = half(s, 35)?;
    let last = s.now;
    s.resized();
    sync(s, 35, 40);
    s.at(last + 700 * MS, &all[35])?;
    s.at(last + MOST, &all[35])?;
    Ok(())
}

fn change_in_view(s: &mut Screen, when: When) -> Result<(), Failure> {
    lab(s, when);
    let all = half(s, 5 + 30)?;
    let last = s.now;
    s.resized();
    (s.term.rows, s.term.cursor) = (30, (29, false));
    let first = last + 100 * MS;
    s.at(first, &all[34][..30])?;
    s.at((first + REDRAW).saturating_sub(MS), &all[34][1..31])?;
    s.at(first + REDRAW, &all[34][2..32])?;
    sync(s, 34, 40);
    Ok(())
}

/// Probe: after scrollback and a resize the half row under row 16 reads as
/// the one under row 10 did: the rows past the most are growth all the
/// same, and the card stands whole.
fn equal_prefix(s: &mut Screen) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    half(s, 36)?;
    let last = s.now;
    let small = typed(36);
    let after = 4 + 3 * 16 + 1;
    s.term.up = 5;
    s.resized();
    s.term.rows = 36;
    s.term.cursor.0 = INPUT - 4;
    sync(s, 37, 36);
    s.at(last + 2 * MS, &small[37])?;
    sync(s, after, 36);
    s.at(last + MOST, &small[after])?;
    s.term.up = 0;
    s.at(last + MOST + MS, &small[after])?;
    sync(s, 4 + 3 * 17, 36);
    s.at(last + MOST + 200 * MS, &small[4 + 3 * 17])?;
    Ok(())
}

/// Probe: row 11 typed on the old screen after a resize kept the card,
/// clipped by a second resize and back by a third: back in view where it
/// stood, it is not typed again.
fn restored(s: &mut Screen, in_first: bool) -> Result<(), Failure> {
    lab(s, When::ByDefault);
    let all = half(s, 5 + 30)?;
    s.resized();
    s.term.rows = 36;
    s.term.cursor.0 = 35;
    let cut = all[34][..36].to_vec();
    let mut on = cut.clone();
    let y = on
        .iter()
        .position(|l| l.contains(&format!("10/{N:02}]")))
        .map_or(0, |y| y + 1);
    on[y] = token(11, N);
    let last = s.now;
    if !in_first {
        s.at(last + 45 * MS, &cut)?;
    }
    let row = last + 100 * MS;
    sync(s, 37, 40);
    s.at(row, &on)?;
    s.resized();
    s.term.rows = 34;
    s.term.cursor.0 = 33;
    s.at(row + 100 * MS, &on[..34])?;
    s.resized();
    s.term.rows = 36;
    s.term.cursor.0 = 35;
    s.at(row + 200 * MS, &on)?;
    s.at(row + MOST, &on)?;
    s.at(row + 200 * MS + MOST, &on)?;
    Ok(())
}
