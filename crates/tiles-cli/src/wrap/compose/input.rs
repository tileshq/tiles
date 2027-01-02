//! What the person types, on its way to the agent.
//!
//! Every byte goes on untouched but three kinds. A mouse report's row is
//! mapped while a held block has the rows on screen out of the agent's
//! order. A report the agent never asked for is taken out: Tiles turns
//! the mouse on for itself while the agent is on its main screen, to hear
//! the wheel. And a whole left press with no modifier on a card's button is
//! kept, with its drag and release ([`Input::buttons`], ADR-247).

use std::time::Duration;

use tiles_term::compose::buttons::{Button, Target};
use tiles_term::compose::pipe::Pipe;
use tiles_term::detect::{Answer, answer};

/// Rows one notch of the wheel scrolls.
const NOTCH: i32 = 3;
/// Longest key or report waited for across two reads.
const MAX_HELD: usize = 64;
/// Longest answer string, an OSC, DCS, APC or PM, waited for across two
/// reads: kitty's XTGETTCAP answers run past [`MAX_HELD`].
const MAX_STRING: usize = 256;
/// How long the rest of a cut sequence is waited for.
const CUT: Duration = Duration::from_millis(50);
/// What a read of the keys holds at most (`wrap::read_keys`).
const BUFFER: usize = 4096;
const PASTE_END: &[u8] = b"\x1b[201~";
/// The modes that report the mouse.
const TRACKING: [u16; 4] = [9, 1000, 1002, 1003];
/// What `OpenCode`'s footer reads while one Escape is counted toward its
/// interrupt.
const INTERRUPT_HINT: &str = "esc again to interrupt";

/// Who hears the mouse, and how its reports are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Mouse {
    /// Nobody asked: a report still on its way goes nowhere.
    #[default]
    Off,
    /// Tiles, for the wheel.
    Own,
    /// The agent, in the three bytes of `CSI M`.
    Bytes,
    /// The agent, the same as UTF-8 characters (1005).
    Utf8,
    /// The agent, `CSI <` in cells (1006).
    Cells,
    /// The agent, `CSI <` in pixels (1016), with a cell's height.
    Pixels(u16),
}

/// What the input needs to know of the screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct View {
    /// Who hears the mouse.
    mouse: Mouse,
    /// The agent's row under each row on screen, `None` where the screen
    /// shows a row the agent no longer has; empty when they are the same.
    rows: Vec<Option<u16>>,
    /// Focus reports are Tiles' own, set with its mouse for the hover
    /// bubble: none reaches the agent, which asked for none (ADR-173).
    focus: bool,
    /// A cell's width in pixels, for a pixel report's column; 0 unknown.
    cell_w: u16,
}

/// What the pointer did, for the hover bubble (ADR-173). Read beside the
/// bytes, which go on as they would without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pointer {
    /// It moved onto screen cell (column, row), from 0, no button held.
    At(u16, u16),
    /// A key, a paste, the wheel, a press or a focus change: the bubble
    /// goes.
    Away,
    /// A whole left press with no modifier on a card's button, kept from
    /// the agent with its drag and release (ADR-247).
    Click(Button),
}

impl View {
    /// The view for an agent whose modes are `set`. `own` says Tiles hears
    /// the mouse if the agent does not, `cell_h` is a cell's height in
    /// pixels, and `row` gives the agent's row under each of `rows` rows.
    fn of(
        own: bool,
        set: impl Fn(u16) -> bool,
        cell_h: u16,
        rows: u16,
        row: impl Fn(u16) -> Option<u16>,
    ) -> Self {
        let mouse = if TRACKING.iter().any(|n| set(*n)) {
            if set(1016) && cell_h > 0 {
                Mouse::Pixels(cell_h)
            } else if set(1006) {
                Mouse::Cells
            } else if set(1005) {
                Mouse::Utf8
            } else {
                Mouse::Bytes
            }
        } else if own {
            Mouse::Own
        } else {
            Mouse::Off
        };
        // Only the agent's own reports are mapped to its rows: Tiles' own
        // and none need no map, so a pointer's motion costs no row walk.
        let mapped = !matches!(mouse, Mouse::Own | Mouse::Off);
        let same = !mapped || (0..rows).all(|r| row(r) == Some(r));
        let rows = if same { 0 } else { rows };
        Self {
            mouse,
            rows: (0..rows).map(row).collect(),
            focus: false,
            cell_w: 0,
        }
    }
}

/// What typed bytes lead to, in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Act {
    /// Bytes for the agent.
    Agent(Vec<u8>),
    /// The person scrolled by this many rows, up above zero.
    Scroll(i32),
    /// A key while scrolled up: the view goes back to its end.
    Live,
    /// The terminal answers, late, what Tiles asked it.
    Answer(Vec<u8>),
    /// Esc or Ctrl-C: the person may have stopped the agent in a block.
    Interrupt(Stop),
    /// The wheel's report goes to the agent, which moves its own view.
    Wheel,
}

/// One sequence of the input.
enum Seq {
    /// It ends past the bytes there are.
    Cut,
    /// Its length, and what it is.
    Whole(usize, What),
}

/// The key that may stop the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Esc,
    CtrlC,
}

enum What {
    Key,
    /// A key that moves the view of an agent that scrolls its own:
    /// `OpenCode`'s Page Up, Home and Ctrl-Alt-U up, Page Down, End and
    /// Ctrl-Alt-D down.
    Scroll,
    Interrupt(Stop),
    /// A focus report, a key's release, a late answer: not a key press.
    Quiet,
    /// A focus report, `CSI I` or `CSI O`: as [`What::Quiet`], told to the
    /// hover bubble.
    Focus,
    Paste,
    Report(Report),
    /// A report with numbers of no mouse.
    Unread,
}

/// A mouse report, its place from 0.
struct Report {
    button: u16,
    x: u32,
    y: u32,
    release: bool,
}

/// The input's state between reads.
// Each flag is one fact a later read needs; they change apart.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Default)]
pub struct Input {
    /// The start of a sequence the last read cut.
    held: Vec<u8>,
    /// Inside a bracketed paste, with how much of its end was seen.
    paste: Option<usize>,
    /// The person scrolled up and pressed no key since.
    scrolled: bool,
    /// A key, a paste, or a mouse press or drag went to the agent in this
    /// read: any may scroll its view. Pointer motion with no button, a
    /// focus report and a key's release do not.
    pressed: bool,
    /// Buttons pressed on a row the agent does not have.
    lost: u16,
    /// When the rest of `held` is waited for no more.
    until: Duration,
    /// The cell's size in pixels, as the terminal answered late.
    cell: Option<(u16, u16)>,
    /// What the person sent for the agent that waits for a frame kept back,
    /// one that shows the lines a settle held ([`Pipe::withholds`]).
    waiting: Vec<u8>,
    /// The agent stops at an Escape only when its screen asks for another,
    /// as `OpenCode`'s "esc again to interrupt" does, and its scroll keys
    /// move its own view, as its wheel does.
    twice: bool,
    /// What the pointer did in the read, in order (ADR-173).
    pointer: Vec<Pointer>,
    /// The cell the pointer last moved onto, since the loop last asked.
    pointed: Option<(u16, u16)>,
    /// The cells each card button shown takes (ADR-247).
    buttons: Vec<Target>,
    /// A left press on a button was kept: its drag and release are kept too.
    kept: bool,
    /// The button pressed since the loop last asked.
    clicked: Option<Button>,
}

impl Input {
    /// The input for an agent that stops at an Escape only when its screen
    /// asks for another, as `OpenCode`, whose scroll keys are told as its
    /// wheel.
    #[must_use]
    pub fn twice() -> Self {
        Self {
            twice: true,
            ..Self::default()
        }
    }

    /// Whether `stop` is told as a stop: every stop of another agent; of
    /// one that stops at an Escape only when its screen asks for another
    /// ([`Input::twice`]), an Escape only when `again` says its footer shows
    /// "esc again to interrupt", and never Ctrl-C. A stop the agent never
    /// takes would cut a card while its rows still come. The footer shows
    /// that hint only for an Escape the agent counts, so one that closes a
    /// list or a dialog, or comes at an idle prompt, is not told, nor is
    /// Ctrl-C, which clears its prompt or quits it. Two Escapes in one read,
    /// or a second before the agent has drawn the hint, are left to the 4 s
    /// stall.
    fn stops(&self, stop: Stop, again: impl FnOnce() -> bool) -> bool {
        if !self.twice {
            return true;
        }
        stop == Stop::Esc && again()
    }

    /// When the loop must come back though nothing is typed, with
    /// [`Input::take`] of no bytes: the rest of a cut sequence did not come.
    #[must_use]
    pub fn due(&self) -> Option<Duration> {
        (!self.held.is_empty()).then_some(self.until)
    }

    /// The cell's size, width first, when the terminal has answered it since
    /// the last call.
    pub fn cell(&mut self) -> Option<(u16, u16)> {
        self.cell.take()
    }

    /// The screen cell, column then row, the pointer last moved onto with
    /// no button held and nothing else after it, since the last call: where
    /// the hover bubble is asked for (ADR-173).
    pub fn pointed(&mut self) -> Option<(u16, u16)> {
        self.pointed.take()
    }

    /// The Copy and Download buttons shown, each with the screen cells it
    /// takes; none where the slice is empty. A whole left press with
    /// no modifier on one is kept from the agent, with its drag and release,
    /// and told by [`Input::clicked`] (ADR-247).
    pub fn buttons(&mut self, at: &[Target]) {
        self.buttons = at.to_vec();
    }

    /// The button pressed since the last call, if any (ADR-247).
    pub fn clicked(&mut self) -> Option<Button> {
        self.clicked.take()
    }

    /// Keeps `bytes` for the agent until the pipe withholds no frame.
    pub fn wait(&mut self, bytes: Vec<u8>) {
        self.waiting.extend(bytes);
    }

    /// What waited, to go to the agent before anything sent after it.
    pub fn waited(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.waiting)
    }

    /// Takes one read of the person's input: scrolls the view, tells the
    /// scene, and gives the bytes for the agent.
    pub fn take(&mut self, bytes: &[u8], pipe: &mut Pipe, now: Duration) -> Vec<u8> {
        let mut out = Vec::new();
        if bytes.is_empty() && (self.held.is_empty() || now < self.until) {
            return out;
        }
        let mut view = View::of(
            pipe.owns_mouse(),
            |n| pipe.router.ledger.is_set(n),
            pipe.router.facts.cell_px.map_or(0, |(_, h)| h),
            pipe.size().0,
            |row| pipe.scene.mouse_row(row),
        );
        view.focus = pipe.router.ledger.owns_focus();
        view.cell_w = pipe.router.facts.cell_px.map_or(0, |(w, _)| w);
        let acts = if bytes.is_empty() {
            self.flush(&view)
        } else {
            self.until = now + CUT;
            self.feed(bytes, bytes.len() >= BUFFER, &view)
        };
        for act in acts {
            match act {
                Act::Agent(bytes) => {
                    pipe.scene.sent(&bytes);
                    out.extend(bytes);
                }
                Act::Scroll(lines) => pipe.scroll(lines),
                Act::Live => pipe.typed(),
                Act::Interrupt(stop) => {
                    if self.stops(stop, || pipe.footer_shows(INTERRUPT_HINT)) {
                        pipe.scene.interrupt(now);
                    }
                }
                Act::Wheel => pipe.wheel(now),
                // A theme report, or the colours the router asked after one.
                Act::Answer(bytes) if pipe.router.hear(&bytes, now) => {}
                // Nothing of Tiles' asked for it.
                Act::Answer(bytes) if matches!(answer(&bytes), Some(Answer::Status(_))) => {
                    out.extend(bytes);
                }
                Act::Answer(bytes) => {
                    pipe.router.facts.read(&bytes);
                    if let Some(cell) = cell_of(&bytes) {
                        pipe.router.facts.cell_px = Some(cell);
                        self.cell = Some(drawn_cell(cell, crate::wrap::winsize_cell_px()));
                    }
                }
            }
        }
        // The bubble goes in the next frame, written before any bytes of
        // what took it away reach the agent's screen.
        for p in std::mem::take(&mut self.pointer) {
            match p {
                Pointer::At(col, row) => self.pointed = Some((col, row)),
                Pointer::Away => {
                    self.pointed = None;
                    pipe.hover(None);
                }
                Pointer::Click(button) => self.clicked = Some(button),
            }
        }
        if std::mem::take(&mut self.pressed) {
            pipe.scene.pressed();
        }
        out
    }

    /// Takes one read. `full` says the read filled its buffer, so its last
    /// sequence may go on in the next.
    fn feed(&mut self, bytes: &[u8], full: bool, view: &View) -> Vec<Act> {
        // Most reads hold nothing back: read them where they are.
        if self.held.is_empty() {
            return self.read(bytes, Some(full), view);
        }
        let mut data = std::mem::take(&mut self.held);
        data.extend_from_slice(bytes);
        self.read(&data, Some(full), view)
    }

    /// The rest of a cut sequence did not come: what there is goes on.
    fn flush(&mut self, view: &View) -> Vec<Act> {
        let data = std::mem::take(&mut self.held);
        self.read(&data, None, view)
    }

    /// `full` is `None` when nothing more is waited for.
    fn read(&mut self, data: &[u8], full: Option<bool>, view: &View) -> Vec<Act> {
        let mut acts = Vec::new();
        let mut i = 0;
        while let Some(rest) = data.get(i..).filter(|r| !r.is_empty()) {
            if let Some(seen) = self.paste {
                let n = self.pasted(rest, seen);
                agent(&mut acts, &rest[..n]);
                i += n;
                continue;
            }
            let (n, what) = match sequence(rest, full == Some(true), view.mouse) {
                Seq::Whole(n, what) => (n, what),
                Seq::Cut if full.is_some() && rest.len() <= most(rest) => {
                    self.held = rest.to_vec();
                    break;
                }
                Seq::Cut => (1, What::Key),
            };
            let bytes = &rest[..n];
            i += n;
            if matches!(
                what,
                What::Key | What::Scroll | What::Interrupt(_) | What::Paste | What::Focus
            ) {
                self.pointer.push(Pointer::Away);
            }
            let what = match what {
                // Tiles' own: the agent asked for none.
                What::Focus if view.focus => continue,
                What::Focus => What::Quiet,
                what => what,
            };
            match what {
                What::Report(report) => self.report(bytes, &report, view, &mut acts),
                What::Unread if matches!(view.mouse, Mouse::Off | Mouse::Own) => {}
                // The agent's own questions never reach the terminal, so
                // an answer is to Tiles'.
                What::Quiet
                    if matches!(answer(bytes), Some(Answer::Own(_) | Answer::Status(_))) =>
                {
                    acts.push(Act::Answer(bytes.to_vec()));
                }
                What::Quiet | What::Unread | What::Focus => agent(&mut acts, bytes),
                What::Key | What::Scroll | What::Interrupt(_) | What::Paste => {
                    self.pressed = true;
                    if std::mem::take(&mut self.scrolled) {
                        acts.push(Act::Live);
                    }
                    if self.twice && matches!(what, What::Scroll) {
                        acts.push(Act::Wheel);
                    }
                    agent(&mut acts, bytes);
                    match what {
                        What::Interrupt(stop) => acts.push(Act::Interrupt(stop)),
                        What::Paste => self.paste = Some(0),
                        _ => {}
                    }
                }
            }
        }
        acts
    }

    /// How many bytes of `rest` are still the paste's, its end included.
    fn pasted(&mut self, rest: &[u8], mut seen: usize) -> usize {
        for (n, b) in rest.iter().enumerate() {
            // The end's first byte is in it once, so a mismatch starts over.
            seen = if PASTE_END.get(seen) == Some(b) {
                seen + 1
            } else {
                usize::from(*b == 0x1b)
            };
            if seen == PASTE_END.len() {
                self.paste = None;
                return n + 1;
            }
        }
        self.paste = Some(seen);
        rest.len()
    }

    /// The button under a report, where a whole left press with no modifier
    /// would press it.
    fn button_at(&self, report: &Report, view: &View) -> Option<Button> {
        if self.buttons.is_empty() || view.mouse == Mouse::Off {
            return None;
        }
        let (col, row) = match view.mouse {
            Mouse::Pixels(h) => (
                report.x / u32::from(view.cell_w.max(1)),
                report.y / u32::from(h.max(1)),
            ),
            _ => (report.x, report.y),
        };
        let (cell_col, cell_row) = (u16::try_from(col).ok()?, u16::try_from(row).ok()?);
        self.buttons
            .iter()
            .find(|t| t.contains(cell_col, cell_row))
            .map(|t| t.button)
    }

    fn report(&mut self, bytes: &[u8], report: &Report, view: &View, acts: &mut Vec<Act>) {
        if self.kept {
            // The drag and release of a press kept for a button reach nobody.
            let motion = report.button & 32 != 0;
            let named = matches!(view.mouse, Mouse::Cells | Mouse::Pixels(_));
            // A new left press ends the kept press and goes on.
            if !report.release && report.button & (32 | 64 | 3) == 0 {
                self.kept = false;
            }
            // A named release ends it only on the left button's own release.
            let release = if named {
                report.release && matches!(report.button & 3, 0)
            } else {
                report.release || (!motion && report.button & 3 == 3)
            };
            if release {
                self.kept = false;
                return;
            }
            // The left button's drag: no other button, no wheel.
            if motion && report.button & (64 | 3) == 0 {
                return;
            }
        }
        if !report.release
            && report.button == 0
            && let Some(button) = self.button_at(report, view)
        {
            self.kept = true;
            self.pointer.push(Pointer::Click(button));
            return;
        }
        let wheel = report.button & 64 != 0 && report.button < 128;
        self.told(report, view, wheel);
        let press = !wheel && !report.release && report.button & 3 != 3;
        match view.mouse {
            Mouse::Off => {}
            Mouse::Own => {
                let by = match report.button & 3 {
                    0 => NOTCH,
                    1 => -NOTCH,
                    _ => return,
                };
                if !wheel || report.release {
                    return;
                }
                self.scrolled |= by > 0;
                match acts.last_mut() {
                    Some(Act::Scroll(n)) => *n = n.saturating_add(by),
                    _ => acts.push(Act::Scroll(by)),
                }
            }
            _ if view.rows.is_empty() => {
                if wheel && !report.release {
                    acts.push(Act::Wheel);
                }
                self.pressed |= press;
                agent(acts, bytes);
            }
            mouse => {
                let cell = match mouse {
                    Mouse::Pixels(h) => u32::from(h.max(1)),
                    _ => 1,
                };
                let row = usize::try_from(report.y / cell).unwrap_or(usize::MAX);
                let Some((to, exact)) = nearest(&view.rows, row) else {
                    return;
                };
                if !self.reaches(report, wheel, exact, mouse) {
                    return;
                }
                let y = u32::from(to) * cell + report.y % cell;
                if wheel && !report.release {
                    acts.push(Act::Wheel);
                }
                self.pressed |= press;
                agent(acts, &encode(report, y, mouse, bytes));
            }
        }
    }

    /// Tells the hover bubble what report `report` is: a move with no
    /// button held, at its screen cell; or the wheel or a press, which take
    /// the bubble away. A release, a drag or a report of nobody's tells
    /// nothing.
    fn told(&mut self, report: &Report, view: &View, wheel: bool) {
        if view.mouse == Mouse::Off || report.release || report.button >= 128 {
            return;
        }
        let motion = report.button & 32 != 0;
        if motion && !wheel && report.button & 3 == 3 {
            let (x, y) = match view.mouse {
                Mouse::Pixels(h) => (
                    report.x / u32::from(view.cell_w.max(1)),
                    report.y / u32::from(h.max(1)),
                ),
                _ => (report.x, report.y),
            };
            if let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) {
                self.pointer.push(Pointer::At(x, y));
            }
        } else if wheel || (!motion && report.button & 3 != 3) {
            // `CSI M` writes a release as a press of no button.
            self.pointer.push(Pointer::Away);
        }
    }

    /// Whether the agent hears a report: not of a press on a row it does
    /// not have, nor of that press's drag and release.
    fn reaches(&mut self, report: &Report, wheel: bool, exact: bool, mouse: Mouse) -> bool {
        if wheel {
            return true;
        }
        let motion = report.button & 32 != 0;
        let which = (report.button & 3) | ((report.button & 0xc0) >> 4);
        let bit = 1u16 << (which & 15);
        // `CSI M` names no button on a release, only "none".
        let named = matches!(mouse, Mouse::Cells | Mouse::Pixels(_));
        if report.release || (!motion && !named && report.button & 3 == 3) {
            let was = if named { self.lost & bit } else { self.lost };
            self.lost &= !was;
            return was == 0;
        }
        if motion {
            return if report.button & 3 == 3 {
                exact
            } else {
                self.lost & bit == 0
            };
        }
        if !exact {
            self.lost |= bit;
        }
        exact
    }
}

/// Adds bytes for the agent, joined to those before them.
fn agent(acts: &mut Vec<Act>, bytes: &[u8]) {
    match acts.last_mut() {
        Some(Act::Agent(b)) => b.extend_from_slice(bytes),
        _ => acts.push(Act::Agent(bytes.to_vec())),
    }
}

/// The agent's row under `row`, or the nearest row that has one; whether it
/// is the row itself. `None` when the agent has no row on screen.
fn nearest(rows: &[Option<u16>], row: usize) -> Option<(u16, bool)> {
    let row = row.min(rows.len().checked_sub(1)?);
    (0..rows.len()).find_map(|d| {
        let at = |i: usize| rows.get(i).copied().flatten();
        row.checked_sub(d)
            .and_then(at)
            .or_else(|| at(row + d))
            .map(|to| (to, d == 0))
    })
}

/// The report at row `y`, from 0, written as it came.
fn encode(report: &Report, y: u32, mouse: Mouse, bytes: &[u8]) -> Vec<u8> {
    match mouse {
        Mouse::Bytes => match u8::try_from(y + 33) {
            Ok(y) => [&bytes[..bytes.len() - 1], &[y]].concat(),
            Err(_) => bytes.to_vec(),
        },
        Mouse::Utf8 => {
            let mut out = b"\x1b[M".to_vec();
            let mut buf = [0; 4];
            for n in [u32::from(report.button) + 32, report.x + 33, y + 33] {
                let c = char::from_u32(n).unwrap_or(' ');
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
            out
        }
        _ => format!(
            "\x1b[<{};{};{}{}",
            report.button,
            report.x + 1,
            y + 1,
            if report.release { 'm' } else { 'M' }
        )
        .into_bytes(),
    }
}

/// The sequence `data` starts with. `data` is not empty.
fn sequence(data: &[u8], full: bool, mouse: Mouse) -> Seq {
    match data {
        // Alone or with `[`, Esc is a key, or the start of what a whole
        // buffer still owes.
        [0x1b] | [0x1b, b'['] if full => Seq::Cut,
        // Two Escs, or Alt with one: the second may start a sequence.
        [0x03, ..] => Seq::Whole(1, What::Interrupt(Stop::CtrlC)),
        [0x1b] | [0x1b, 0x1b, ..] => Seq::Whole(1, What::Interrupt(Stop::Esc)),
        [0x1b, b'['] => Seq::Whole(2, What::Key),
        [0x1b, b'[', b'M', rest @ ..] if matches!(mouse, Mouse::Bytes | Mouse::Utf8) => {
            legacy(rest, mouse)
        }
        [0x1b, b'[', rest @ ..] => csi(rest),
        // An answer that came late, whole; the start of one whose end the
        // next read brings; else Alt with that letter.
        [0x1b, b']' | b'P' | b'_' | b'^', body @ ..] => {
            match tiles_term::detect::string_len(data) {
                Some(n) => Seq::Whole(n, What::Quiet),
                None if owed(body, full) => Seq::Cut,
                None => Seq::Whole(2, What::Key),
            }
        }
        // Ctrl-Alt with u, d, b, f, y, e or g: `OpenCode`'s half page,
        // page, line and last-message keys.
        [0x1b, 0x15 | 0x04 | 0x02 | 0x06 | 0x19 | 0x05 | 0x07, ..] => Seq::Whole(2, What::Scroll),
        [0x1b, b'O', b'H' | b'F', ..] => Seq::Whole(3, What::Scroll),
        [0x1b, _, ..] => Seq::Whole(2, What::Key),
        // Ctrl-G: `OpenCode`'s first-message key.
        [0x07, ..] => Seq::Whole(1, What::Scroll),
        _ => {
            let n = data.iter().position(|b| matches!(b, 0x03 | 0x07 | 0x1b));
            Seq::Whole(n.unwrap_or(data.len()), What::Key)
        }
    }
}

/// The longest cut sequence at the start of `rest` that is waited for.
fn most(rest: &[u8]) -> usize {
    match rest {
        [0x1b, b']' | b'P' | b'_' | b'^', ..] => MAX_STRING,
        _ => MAX_HELD,
    }
}

/// Whether `body`, what follows `ESC ]`, `P`, `_` or `^` with no BEL or ST
/// yet, may be an answer whose rest the next read brings: text, with the
/// ST's Esc perhaps last. The terminal answers in one write, but the pty
/// can hand it over in two reads, and its rest would be typed into the
/// agent. Alt with that letter is still a key: alone, it goes at once, as
/// Esc and `[` do, unless a read that filled its buffer ends with it; with
/// a byte after it that no answer has, an arrow, Enter or Ctrl-C, at once;
/// with text after it in the same read, once no read comes for [`CUT`],
/// each read of more text waiting [`CUT`] again, or the text runs past
/// [`MAX_STRING`].
fn owed(body: &[u8], full: bool) -> bool {
    let text = |b: &u8| matches!(b, 0x20..=0x7e | 0x80..=0xff);
    match body.split_last() {
        None => full,
        Some((last, before)) => before.iter().all(text) && (text(last) || *last == 0x1b),
    }
}

/// A report in the three characters after `CSI M`.
fn legacy(rest: &[u8], mouse: Mouse) -> Seq {
    let mut at = 0;
    let mut n = [0u32; 3];
    for slot in &mut n {
        let Some(first) = rest.get(at) else {
            return Seq::Cut;
        };
        let len = match first {
            0xc2..=0xdf if mouse == Mouse::Utf8 => 2,
            _ => 1,
        };
        let Some(bytes) = rest.get(at..at + len) else {
            return Seq::Cut;
        };
        *slot = match std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.chars().next())
        {
            Some(c) if mouse == Mouse::Utf8 => u32::from(c),
            _ => u32::from(*first),
        };
        at += len;
    }
    let [button, x, y] = n;
    Seq::Whole(
        at + 3,
        What::Report(Report {
            button: u16::try_from(button.saturating_sub(32)).unwrap_or(0),
            x: x.saturating_sub(33),
            y: y.saturating_sub(33),
            release: false,
        }),
    )
}

/// The sequence after `CSI`, at least one byte of it.
fn csi(rest: &[u8]) -> Seq {
    let Some(end) = rest.iter().position(|b| !matches!(b, 0x20..=0x3f)) else {
        return Seq::Cut;
    };
    let (body, last) = (&rest[..end], rest[end]);
    if !matches!(last, 0x40..=0x7e) {
        // Cut off by a control byte: what came goes on as it is, and the
        // control byte is read on its own.
        return Seq::Whole(end + 2, What::Key);
    }
    let what = match (body, last) {
        ([b'<', p @ ..], b'M' | b'm') => match report(p, last == b'm') {
            Some(r) => What::Report(r),
            None => What::Unread,
        },
        (b"", b'I' | b'O') => What::Focus,
        // Late answers to what Tiles asked.
        (b"0", b'n') | ([b'6', b';', ..], b't') | ([b'?' | b'>' | b'<' | b'=', ..], _) => {
            What::Quiet
        }
        (b"200", b'~') => What::Paste,
        _ => key(body, last),
    };
    Seq::Whole(end + 3, what)
}

fn report(p: &[u8], release: bool) -> Option<Report> {
    let mut n = p
        .split(|b| *b == b';')
        .map(|n| std::str::from_utf8(n).ok()?.parse::<u16>().ok());
    let (button, x, y) = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then(|| Report {
        button,
        x: u32::from(x.saturating_sub(1)),
        y: u32::from(y.saturating_sub(1)),
        release,
    })
}

/// A key in its long form: whether it is a press, and Esc or Ctrl-C.
fn key(body: &[u8], last: u8) -> What {
    // `code:alternates;modifiers:event;text`
    let part = |i: usize, j: usize| {
        let text = body.split(|b| *b == b';').nth(i)?;
        let text = text.split(|b| *b == b':').nth(j)?;
        std::str::from_utf8(text).ok()?.parse::<u32>().ok()
    };
    let code = part(0, 0).unwrap_or(0);
    if part(1, 1) == Some(3) {
        return What::Quiet;
    }
    if last == b'u' && (57441..=57454).contains(&code) {
        // A modifier on its own.
        return What::Quiet;
    }
    // Modifiers are written one up, with the locks above 63.
    let mods = part(1, 0).unwrap_or(1).saturating_sub(1) & 63;
    match last {
        b'u' if code == 27 && mods == 0 => What::Interrupt(Stop::Esc),
        b'u' if code == 99 && mods == 4 => What::Interrupt(Stop::CtrlC),
        // modifyOtherKeys: `CSI 27 ; modifiers ; code ~`
        b'~' if code == 27 && part(2, 0) == Some(99) && mods == 4 => What::Interrupt(Stop::CtrlC),
        // `OpenCode`'s scroll keys: Ctrl-Alt with u, d, b, f, y, e or g,
        // Ctrl-G, the page and line keys, and Home or Alt-Home and End.
        b'~' if code == 27 && part(2, 0).is_some_and(scroll_letter) && mods == 6 => What::Scroll,
        b'~' if code == 27 && part(2, 0) == Some(103) && mods == 4 => What::Scroll,
        b'~' if matches!(code, 1 | 4..=8) && mods == 0 => What::Scroll,
        b'H' | b'F' if code <= 1 && mods == 0 => What::Scroll,
        b'H' if code <= 1 && mods == 2 => What::Scroll,
        b'u' if scroll_letter(code) && mods == 6 => What::Scroll,
        b'u' if code == 103 && mods == 4 => What::Scroll,
        _ => What::Key,
    }
}

/// Whether `code` is a letter `OpenCode` scrolls its view with under
/// Ctrl-Alt: b, d, e, f, g, u or y.
fn scroll_letter(code: u32) -> bool {
    matches!(code, 98 | 100 | 101 | 102 | 103 | 117 | 121)
}

/// The cell's size, width first, in an answer to `CSI 16 t`.
pub fn cell_of(bytes: &[u8]) -> Option<(u16, u16)> {
    tiles_term::detect::Replies::parse(bytes)
        .cell_px
        .filter(|(w, h)| (4..=1000).contains(w) && (8..=1000).contains(h))
}

/// The cell the cards are drawn for, in device pixels, from the terminal's
/// answer `cell` to `CSI 16 t` in a window of `window` pixels a cell, when
/// the terminal reports them: an answer in points, as iTerm2's on a Retina
/// display, is the window's cell ([`tiles_term::detect::reply_cell`]). The
/// terminal's own answer stays its facts': the agent is answered, and pixel
/// mouse reports are counted, in the terminal's own unit.
#[must_use]
pub fn drawn_cell(cell: (u16, u16), window: Option<(u16, u16)>) -> (u16, u16) {
    tiles_term::detect::reply_cell(cell, window).0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a read of the live stream keeps as keys ([`tiles_term::detect::typed`]).
    fn typed(read: &[u8]) -> Vec<u8> {
        tiles_term::detect::typed(read, tiles_term::detect::Wait::Live)
    }

    fn view(mouse: Mouse) -> View {
        View {
            mouse,
            rows: Vec::new(),
            ..View::default()
        }
    }

    /// A held block: rows 0 and 1 are the agent's 0 and 1, rows 2 and 3 are
    /// kept from before, row 4 is the agent's row 2.
    fn held(mouse: Mouse) -> View {
        View {
            mouse,
            rows: vec![Some(0), Some(1), None, None, Some(2)],
            ..View::default()
        }
    }

    fn feed(bytes: &[u8], view: &View) -> Vec<Act> {
        Input::default().feed(bytes, false, view)
    }

    fn to_agent(acts: &[Act]) -> Vec<u8> {
        acts.iter()
            .filter_map(|a| match a {
                Act::Agent(b) => Some(b.as_slice()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .concat()
    }

    #[test]
    fn the_wheel_scrolls_and_the_agent_sees_no_byte_of_it() {
        let own = view(Mouse::Own);
        assert_eq!(feed(b"\x1b[<64;10;5M", &own), [Act::Scroll(3)]);
        assert_eq!(feed(b"\x1b[<65;10;5M", &own), [Act::Scroll(-3)]);
        assert_eq!(feed(b"\x1b[<64;1;1M\x1b[<64;1;1M", &own), [Act::Scroll(6)]);
        // With Shift, and what is not the wheel.
        assert_eq!(feed(b"\x1b[<68;1;1M", &own), [Act::Scroll(3)]);
        for other in [
            "<0;3;4M",
            "<0;3;4m",
            "<35;3;4M",
            "<66;1;1M",
            "<67;1;1M",
            "<;1M",
            "<99999;1;1M",
            "<128;1;1M",
        ] {
            assert_eq!(
                feed(format!("\x1b[{other}").as_bytes(), &own),
                [],
                "{other}"
            );
        }
        // In among typed text.
        let acts = feed(b"a\x1b[<64;1;1Mb", &own);
        assert_eq!(
            acts,
            [
                Act::Agent(b"a".to_vec()),
                Act::Scroll(3),
                Act::Live,
                Act::Agent(b"b".to_vec())
            ]
        );
    }

    #[test]
    fn a_report_cut_at_any_byte_reaches_nobody_twice() {
        let own = view(Mouse::Own);
        let whole = b"\x1b[<64;100;50M";
        for at in 3..whole.len() {
            let mut input = Input::default();
            assert_eq!(input.feed(&whole[..at], false, &own), [], "{at}");
            assert_eq!(
                input.feed(&whole[at..], false, &own),
                [Act::Scroll(3)],
                "{at}"
            );
        }
        // A read that filled its buffer may end in the first two bytes.
        for at in 1..3 {
            let mut input = Input::default();
            assert_eq!(input.feed(&whole[..at], true, &own), [], "{at}");
            assert_eq!(
                input.feed(&whole[at..], false, &own),
                [Act::Scroll(3)],
                "{at}"
            );
        }
        // The rest never comes: what there is goes on.
        let mut input = Input::default();
        assert_eq!(input.feed(b"\x1b[2", false, &own), []);
        assert!(input.due().is_some());
        assert_eq!(to_agent(&input.flush(&own)), b"\x1b[2");
        assert!(input.due().is_none());
    }

    #[test]
    fn a_report_nobody_asked_for_goes_nowhere() {
        let off = view(Mouse::Off);
        assert_eq!(feed(b"\x1b[<64;1;1M\x1b[<0;1;1m", &off), []);
    }

    #[test]
    fn the_agents_own_reports_pass_untouched() {
        let odd: &[u8] = b"\x1b[<00;07;9M\x1b[M !!\x1b[<999999;1;1M";
        for mouse in [Mouse::Bytes, Mouse::Utf8, Mouse::Cells, Mouse::Pixels(20)] {
            assert_eq!(to_agent(&feed(odd, &view(mouse))), odd, "{mouse:?}");
        }
    }

    #[test]
    fn a_row_below_a_held_block_is_the_agents_row() {
        let cells = held(Mouse::Cells);
        assert_eq!(to_agent(&feed(b"\x1b[<0;7;5M", &cells)), b"\x1b[<0;7;3M");
        assert_eq!(to_agent(&feed(b"\x1b[<0;7;2M", &cells)), b"\x1b[<0;7;2M");
        let px = held(Mouse::Pixels(20));
        // Pixel 91 from 1 is 10 into row 4, so 10 into row 2.
        assert_eq!(to_agent(&feed(b"\x1b[<0;7;91M", &px)), b"\x1b[<0;7;51M");
        let bytes = held(Mouse::Bytes);
        assert_eq!(to_agent(&feed(b"\x1b[M !%", &bytes)), b"\x1b[M !#");
        let utf8 = held(Mouse::Utf8);
        let wide = "\x1b[M \u{100}%".as_bytes();
        assert_eq!(to_agent(&feed(wide, &utf8)), "\x1b[M \u{100}#".as_bytes());
    }

    #[test]
    fn a_press_on_a_row_the_agent_does_not_have_is_not_heard() {
        let cells = held(Mouse::Cells);
        let mut input = Input::default();
        // The press, its drag and its release, though they end on a row.
        let all = b"\x1b[<0;1;3M\x1b[<32;1;5M\x1b[<0;1;5m";
        assert_eq!(input.feed(all, false, &cells), []);
        // A press that was heard is released, wherever that is.
        let all = b"\x1b[<0;1;5M\x1b[<32;1;4M\x1b[<0;1;3m";
        assert_eq!(
            to_agent(&input.feed(all, false, &cells)),
            b"\x1b[<0;1;3M\x1b[<32;1;3M\x1b[<0;1;2m"
        );
        // The wheel goes to the nearest row, a hover nowhere.
        assert_eq!(to_agent(&feed(b"\x1b[<64;1;4M", &cells)), b"\x1b[<64;1;3M");
        assert_eq!(feed(b"\x1b[<35;1;4M", &cells), []);
        // No row of the agent's at all.
        let none = View {
            mouse: Mouse::Cells,
            rows: vec![None, None],
            ..View::default()
        };
        assert_eq!(feed(b"\x1b[<64;1;1M", &none), []);
    }

    /// The scene is told of each wheel the agent hears, before its bytes go:
    /// rows of a held block that go soon after are that wheel's.
    #[test]
    fn a_wheel_the_agent_hears_is_told_and_nothing_else_is() {
        let wheel = |acts: &[Act]| acts.iter().filter(|a| **a == Act::Wheel).count();
        for mouse in [Mouse::Cells, Mouse::Pixels(20)] {
            let acts = feed(b"\x1b[<64;1;1M\x1b[<65;1;1M", &view(mouse));
            assert_eq!(
                acts,
                [
                    Act::Wheel,
                    Act::Agent(b"\x1b[<64;1;1M".to_vec()),
                    Act::Wheel,
                    Act::Agent(b"\x1b[<65;1;1M".to_vec())
                ],
                "{mouse:?}"
            );
            // On a held block's row, it goes to the nearest row, told.
            assert_eq!(wheel(&feed(b"\x1b[<64;1;4M", &held(mouse))), 1, "{mouse:?}");
            // A press, a release, a drag or a hover is no wheel.
            let others = b"\x1b[<0;1;1M\x1b[<0;1;1m\x1b[<32;1;1M\x1b[<35;1;1M";
            assert_eq!(wheel(&feed(others, &view(mouse))), 0, "{mouse:?}");
        }
        // Tiles' own wheel, or one nobody hears, is not the agent's.
        assert_eq!(feed(b"\x1b[<64;1;1M", &view(Mouse::Own)), [Act::Scroll(3)]);
        assert_eq!(feed(b"\x1b[<64;1;1M", &view(Mouse::Off)), []);
        let none = View {
            mouse: Mouse::Cells,
            rows: vec![None, None],
            ..View::default()
        };
        assert_eq!(feed(b"\x1b[<64;1;1M", &none), []);
    }

    /// What may scroll the agent's view is told the scene once a read: a
    /// key, a paste, a mouse press or drag. Not the wheel, which is told as
    /// itself, nor what moves nothing: pointer motion with no button, focus,
    /// a key's release, a lone modifier, a mouse release.
    #[test]
    fn a_key_a_paste_or_a_press_is_told_as_pressed_and_a_hover_is_not() {
        let pressed = |bytes: &[u8], view: &View| {
            let mut input = Input::default();
            input.feed(bytes, false, view);
            input.pressed
        };
        for mouse in [Mouse::Off, Mouse::Cells, Mouse::Pixels(20)] {
            for key in [
                &b"x"[..],
                b"\x1b[6~",
                b"\x1b[A",
                b"\x1b",
                b"\x03",
                b"\x1b[200~a\x1b[201~",
                b"\x1b[97;5u",
            ] {
                assert!(pressed(key, &view(mouse)), "{mouse:?} {key:?}");
            }
            for quiet in ["\x1b[I", "\x1b[O", "\x1b[97;1:3u", "\x1b[57441;2u"] {
                assert!(
                    !pressed(quiet.as_bytes(), &view(mouse)),
                    "{mouse:?} {quiet:?}"
                );
            }
        }
        for mouse in [Mouse::Cells, Mouse::Pixels(20)] {
            for (report, press) in [
                ("<0;1;1M", true),
                ("<2;1;1M", true),
                ("<32;1;1M", true),
                ("<0;1;1m", false),
                ("<35;1;1M", false),
                ("<64;1;1M", false),
            ] {
                let bytes = format!("\x1b[{report}");
                for at in [view(mouse), held(mouse)] {
                    assert_eq!(pressed(bytes.as_bytes(), &at), press, "{mouse:?} {report}");
                }
            }
        }
        // Tiles' own wheel, and a press nobody hears.
        assert!(!pressed(b"\x1b[<64;1;1M", &view(Mouse::Own)));
        assert!(!pressed(b"\x1b[<0;1;1M", &view(Mouse::Off)));
    }

    #[test]
    fn a_key_while_scrolled_up_returns_to_live_and_reaches_the_agent() {
        let own = view(Mouse::Own);
        let mut input = Input::default();
        input.feed(b"\x1b[<64;1;1M", false, &own);
        // Not keys: focus, a release, a lone modifier, a late answer, and
        // the wheel itself.
        for quiet in ["\x1b[I", "\x1b[O", "\x1b[97;1:3u", "\x1b[57441;2u"] {
            assert_eq!(
                input.feed(quiet.as_bytes(), false, &own),
                [Act::Agent(quiet.into())],
                "{quiet:?}"
            );
        }
        assert_eq!(
            input.feed(b"x", false, &own),
            [Act::Live, Act::Agent(b"x".to_vec())]
        );
        // Once.
        assert_eq!(input.feed(b"y", false, &own), [Act::Agent(b"y".to_vec())]);
        // An arrow and a paste are keys too.
        for key in [
            &b"\x1b[A"[..],
            b"\x1bOA",
            b"\x1b[200~a\x1b[201~",
            b"\xc3\xa9",
            b"\x1b[97;5u",
        ] {
            input.feed(b"\x1b[<64;1;1M", false, &own);
            assert_eq!(
                input.feed(key, false, &own),
                [Act::Live, Act::Agent(key.to_vec())],
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_paste_passes_untouched_whatever_is_in_it() {
        let own = view(Mouse::Own);
        let paste = b"\x1b[200~a\x1b[<64;1;1M\x03\x1b\x1b[20\x1b[201~";
        for at in 6..paste.len() {
            let mut input = Input::default();
            let mut acts = input.feed(&paste[..at], false, &own);
            acts.extend(input.feed(&paste[at..], false, &own));
            assert_eq!(to_agent(&acts), paste, "{at}");
            assert!(acts.iter().all(|a| matches!(a, Act::Agent(_))), "{acts:?}");
            // And the wheel is Tiles' again after it.
            assert_eq!(input.feed(b"\x1b[<64;1;1M", false, &own), [Act::Scroll(3)]);
        }
    }

    #[test]
    fn esc_and_ctrl_c_are_told_in_every_form_and_reach_the_agent() {
        let none = view(Mouse::Off);
        for (stop, key) in [
            ("\x1b", Stop::Esc),
            ("\x03", Stop::CtrlC),
            ("\x1b[27u", Stop::Esc),
            ("\x1b[27;1u", Stop::Esc),
            ("\x1b[99;5u", Stop::CtrlC),
            ("\x1b[27;129u", Stop::Esc),
            ("\x1b[27;1:1u", Stop::Esc),
            ("\x1b[27;5;99~", Stop::CtrlC),
        ] {
            assert_eq!(
                feed(stop.as_bytes(), &none),
                [Act::Agent(stop.into()), Act::Interrupt(key)],
                "{stop:?}"
            );
        }
        for other in [
            "\x1b[A",
            "c",
            "\x1b[99u",
            "\x1b[27;2u",
            "\x1b[27;1:3u",
            "\x1bx",
            "\x1b[27;2;13~",
        ] {
            assert_eq!(
                feed(other.as_bytes(), &none),
                [Act::Agent(other.into())],
                "{other:?}"
            );
        }
    }

    /// Every stop is told for another agent, whatever its screen; for
    /// `OpenCode`, an Escape only when its screen shows "esc again to
    /// interrupt", and never Ctrl-C.
    #[test]
    fn opencodes_escape_is_a_stop_only_when_its_screen_asks_for_again_and_its_ctrl_c_never() {
        for again in [true, false] {
            let once = Input::default();
            assert!(once.stops(Stop::Esc, || again), "another agent's Escape");
            assert!(once.stops(Stop::CtrlC, || again), "another agent's Ctrl-C");
            let twice = Input::twice();
            assert_eq!(twice.stops(Stop::Esc, || again), again, "OpenCode's Escape");
            assert!(
                !twice.stops(Stop::CtrlC, || again),
                "OpenCode's Ctrl-C, hint {again}"
            );
        }
    }

    /// `OpenCode` moves its own view at Page Up, Page Down, Home, End,
    /// Ctrl-Alt-U and Ctrl-Alt-D, in every form: each is told as its wheel,
    /// and reaches it as typed. Another agent's are keys only, as is every
    /// other key, and a release.
    #[test]
    fn opencodes_scroll_keys_are_told_as_its_wheel_and_reach_it() {
        let base: &[&[u8]] = &[
            b"\x1b[5~",
            b"\x1b[6~",
            b"\x1b[H",
            b"\x1b[F",
            b"\x1b[1~",
            b"\x1b[4~",
            b"\x1b[7~",
            b"\x1b[8~",
            b"\x1bOH",
            b"\x1bOF",
            b"\x1b\x15",
            b"\x1b\x04",
            b"\x1b[5;1:2~",
            b"\x1b[1;1H",
            b"\x1b[117;7u",
            b"\x1b[100;7u",
            b"\x1b[27;7;117~",
        ];
        let keys: Vec<&[u8]> = base
            .iter()
            .copied()
            .chain(
                OPENCODE_SCROLLS
                    .iter()
                    .flat_map(|(_, up, down)| [*up, *down]),
            )
            .collect();
        let others: &[&[u8]] = &[
            b"\x1b[A",
            b"\x1b[3~",
            b"\x1b[5;5~",
            b"\x1b[117;5u",
            b"\x15",
            b"\x1bu",
            b"\x1bO",
            b"\x1b[5;1:3~",
        ];
        for mouse in [Mouse::Cells, Mouse::Off] {
            let view = view(mouse);
            for key in &keys {
                assert_eq!(
                    Input::twice().feed(key, false, &view),
                    [Act::Wheel, Act::Agent(key.to_vec())],
                    "{key:?}"
                );
                assert_eq!(feed(key, &view), [Act::Agent(key.to_vec())], "{key:?}");
            }
            for other in others {
                assert_eq!(
                    Input::twice().feed(other, false, &view),
                    [Act::Agent(other.to_vec())],
                    "{other:?}"
                );
            }
        }
    }

    /// The card `a1b2c3`, 30 columns by 22 rows.
    struct Tall;

    impl tiles_term::compose::types::Art for Tall {
        fn png(&mut self, _: u32, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            Some(vec![1; 16])
        }
        fn size(&mut self, _: u32) -> Option<(u16, u16)> {
            Some((30, 22))
        }
    }

    impl tiles_term::compose::pipe::Deck for Tall {
        fn card(&mut self, id: &str) -> Option<tiles_term::compose::frame::Card> {
            (id == "a1b2c3").then(|| tiles_term::compose::frame::Card {
                id: tiles_term::kitty::image_id(0x00a1_b2c3),
                cols: 30,
                rows: 22,
            })
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<u32> {
            Vec::new()
        }
    }

    /// `OpenCode`'s footer while it works.
    const WORKING: &str = "  esc interrupt";
    /// `OpenCode`'s footer once it has counted one Escape toward its
    /// interrupt.
    const AGAIN: &str = "  esc again to interrupt";
    /// A line `OpenCode` writes under its reply's block.
    const THINKING: &str = "  thinking";

    /// `OpenCode`'s screen, 40 rows, its reply's block of 22 rows typed to
    /// row `k`, `under` on the row right under it, and its box pinned to
    /// the foot with the cursor in it and `foot` under it.
    fn opencode(k: u16, under: &str, foot: &str) -> Vec<u8> {
        let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        talk.push("  ```tiles".into());
        talk.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/22]")));
        let mut rows: Vec<String> = talk.split_off(talk.len() - 34);
        rows.push(under.into());
        rows.extend(["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", foot].map(String::from));
        let mut out = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            out.extend(format!("\x1b[{};1H\x1b[2K{row}", y + 1).into_bytes());
        }
        out.extend(b"\x1b[37;7H\x1b[?25h");
        out
    }

    /// The rows of the card the frame shows once `OpenCode`'s screen is
    /// typed to the block's row `k` with `under` under it and `foot` under
    /// its box.
    fn rows(pipe: &mut Pipe, k: u16, under: &str, foot: &str, now: Duration) -> Option<u16> {
        pipe.feed(&opencode(k, under, foot), now);
        let _ = pipe.frame(&mut Tall, now);
        pipe.shown().and_then(|f| f.bands.first()).map(|b| b.rows)
    }

    /// A pipe for `OpenCode`'s screen with its early card shown ahead, its
    /// block typed to row 10, at the time returned.
    fn shown_ahead() -> (Pipe, Duration) {
        use tiles_term::compose::{facts::Facts, route::Sink, scene::When, sink};
        let facts = Facts::default();
        let sink = sink::make(Sink::PlaceholderKitty, 0, &facts);
        let mut pipe = super::Pipe::new((40, 60), facts, sink, None);
        pipe.scene.early(When::Always);
        let mut now = Duration::ZERO;
        for k in 1..=10 {
            now += Duration::from_millis(45);
            rows(&mut pipe, k, "", WORKING, now);
        }
        assert_eq!(
            rows(&mut pipe, 10, "", WORKING, now),
            Some(22),
            "shown ahead"
        );
        (pipe, now)
    }

    /// An early `OpenCode` card stays whole while its rows come over the
    /// "esc again to interrupt" its first Escape writes in its footer, and
    /// the second Escape, told as that hint shows, cuts it at its typed
    /// rows: `OpenCode` stops at the second only. An agent any Escape stops
    /// has its card cut at once.
    #[test]
    fn opencodes_first_escape_typed_leaves_its_early_card_whole_and_the_second_cuts_it() {
        for twice in [true, false] {
            let (mut pipe, mut now) = shown_ahead();
            let mut input = if twice {
                Input::twice()
            } else {
                Input::default()
            };
            assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
            now += Duration::from_millis(45);
            let first = rows(&mut pipe, 10, THINKING, AGAIN, now);
            if !twice {
                assert_eq!(first, Some(10), "any Escape a stop: cut at once");
                continue;
            }
            assert_eq!(first, Some(22), "the first Escape");
            for k in 11..=15 {
                now += Duration::from_millis(45);
                assert_eq!(
                    rows(&mut pipe, k, THINKING, AGAIN, now),
                    Some(22),
                    "row {k}"
                );
            }
            now += Duration::from_secs(1);
            assert_eq!(
                rows(&mut pipe, 15, THINKING, AGAIN, now),
                Some(22),
                "no stop"
            );
            assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
            now += Duration::from_millis(45);
            assert_eq!(
                rows(&mut pipe, 15, THINKING, AGAIN, now),
                Some(15),
                "the second"
            );
        }
    }

    /// An Escape that `OpenCode` does not count (one that closed its list),
    /// and one with "esc again to interrupt" only in the conversation over
    /// its box, as a reply that quotes it, leave the card whole; only an
    /// Escape with that hint in its footer cuts it at its typed rows.
    #[test]
    fn an_escape_opencode_does_not_count_does_not_make_the_next_one_cut_its_early_card() {
        let (mut pipe, mut now) = shown_ahead();
        let mut input = Input::twice();
        assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
        now += Duration::from_millis(45);
        for k in 11..=13 {
            now += Duration::from_millis(45);
            assert_eq!(rows(&mut pipe, k, "", WORKING, now), Some(22), "row {k}");
        }
        now += Duration::from_secs(1);
        assert_eq!(rows(&mut pipe, 13, AGAIN, WORKING, now), Some(22), "quoted");
        assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
        now += Duration::from_millis(45);
        assert_eq!(
            rows(&mut pipe, 13, THINKING, WORKING, now),
            Some(22),
            "the Escape OpenCode does not count leaves the card whole"
        );
        now += Duration::from_millis(45);
        assert_eq!(
            rows(&mut pipe, 14, THINKING, AGAIN, now),
            Some(22),
            "row 14"
        );
        assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
        now += Duration::from_millis(45);
        assert_eq!(
            rows(&mut pipe, 14, THINKING, AGAIN, now),
            Some(14),
            "the Escape OpenCode stops at cuts it"
        );
    }

    /// A second Escape that comes once `OpenCode` has drawn "esc again to
    /// interrupt" in its footer, before Tiles has made a frame of that
    /// screen, is told as the stop it is, and cuts the card at its typed
    /// rows.
    #[test]
    fn opencodes_second_escape_before_the_frame_of_its_hint_cuts_its_early_card() {
        let (mut pipe, mut now) = shown_ahead();
        let mut input = Input::twice();
        assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
        now += Duration::from_millis(45);
        assert_eq!(rows(&mut pipe, 11, "", WORKING, now), Some(22), "row 11");
        now += Duration::from_millis(45);
        pipe.feed(&opencode(11, THINKING, AGAIN), now);
        assert_eq!(input.take(b"\x1b", &mut pipe, now), b"\x1b");
        let _ = pipe.frame(&mut Tall, now);
        assert_eq!(
            pipe.shown().and_then(|f| f.bands.first()).map(|b| b.rows),
            Some(11),
            "the second Escape cuts it"
        );
    }

    /// `OpenCode`'s Ctrl-C clears its prompt or quits it and stops no turn,
    /// so it reaches the agent and cuts no card; another agent's cuts at
    /// once.
    #[test]
    fn opencodes_ctrl_c_does_not_cut_its_early_card() {
        for twice in [true, false] {
            let (mut pipe, mut now) = shown_ahead();
            let mut input = if twice {
                Input::twice()
            } else {
                Input::default()
            };
            assert_eq!(input.take(b"\x03", &mut pipe, now), b"\x03");
            now += Duration::from_millis(45);
            let cut = rows(&mut pipe, 10, THINKING, WORKING, now);
            if !twice {
                assert_eq!(cut, Some(10), "another agent's Ctrl-C cuts at once");
                continue;
            }
            assert_eq!(cut, Some(22), "OpenCode's Ctrl-C cuts no card");
            for k in 11..=12 {
                now += Duration::from_millis(45);
                assert_eq!(
                    rows(&mut pipe, k, THINKING, WORKING, now),
                    Some(22),
                    "row {k}"
                );
            }
        }
    }

    /// The card `a1b2c3` of 4 rows, its tool returned once `fresh` is
    /// set.
    #[derive(Default)]
    struct Due {
        fresh: Vec<u32>,
    }

    impl tiles_term::compose::types::Art for Due {
        fn png(&mut self, _: u32, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            Some(vec![1; 16])
        }
        fn size(&mut self, _: u32) -> Option<(u16, u16)> {
            Some((30, 4))
        }
    }

    impl tiles_term::compose::pipe::Deck for Due {
        fn card(&mut self, id: &str) -> Option<tiles_term::compose::frame::Card> {
            (id == "a1b2c3").then_some(tiles_term::compose::frame::Card {
                id: 0x00a1_b2c3,
                cols: 30,
                rows: 4,
            })
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<u32> {
            std::mem::take(&mut self.fresh)
        }
    }

    /// `OpenCode`'s screen, 40 rows, its view `scroll` lines up from the
    /// end of its talk, and its box pinned to the foot with the cursor in
    /// it.
    fn opencode_at(scroll: usize) -> Vec<u8> {
        let mut talk: Vec<String> = (1..=60).map(|i| format!("     line {i}")).collect();
        talk.extend(["", "     Here it is.", "", "     ▣  Build · scripted"].map(String::from));
        let end = talk.len() - scroll;
        let mut rows = talk[end - 36..end].to_vec();
        rows.extend(
            [
                "  ┃",
                "  ┃  Build · scripted loop",
                "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀",
                "   ⬝⬝⬝■■■  esc interrupt",
            ]
            .map(String::from),
        );
        let mut out = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            out.extend(format!("\x1b[{};1H\x1b[2K{row}", y + 1).into_bytes());
        }
        out.extend(b"\x1b[38;7H\x1b[?25h");
        out
    }

    /// The last line over the card the frame shows, `None` for no card.
    fn under(pipe: &Pipe) -> Option<String> {
        let frame = pipe.shown()?;
        let band = frame.bands.first()?;
        (0..band.row).rev().find_map(|y| {
            let line: String = frame
                .row(y)
                .iter()
                .map(|c| match c.text.as_str() {
                    "" => " ",
                    t => t,
                })
                .collect();
            let line = line.trim_end();
            (!line.is_empty()).then(|| line.to_owned())
        })
    }

    /// `OpenCode`'s default keys that move its view up and back down
    /// (its keybinds: messages page, half page, line, first and last), in
    /// their plain, kitty-protocol and modifyOtherKeys forms.
    const OPENCODE_SCROLLS: &[(&str, &[u8], &[u8])] = &[
        ("page up / page down", b"\x1b[5~", b"\x1b[6~"),
        ("ctrl+alt+b / ctrl+alt+f", b"\x1b\x02", b"\x1b\x06"),
        ("ctrl+alt+u / ctrl+alt+d", b"\x1b\x15", b"\x1b\x04"),
        ("ctrl+alt+y / ctrl+alt+e", b"\x1b\x19", b"\x1b\x05"),
        ("ctrl+g / ctrl+alt+g", b"\x07", b"\x1b\x07"),
        ("home / end", b"\x1b[H", b"\x1b[F"),
        ("alt+home / end", b"\x1b[1;3H", b"\x1b[4~"),
        ("kitty ctrl+g / ctrl+alt+g", b"\x1b[103;5u", b"\x1b[103;7u"),
        (
            "kitty ctrl+alt+b / ctrl+alt+f",
            b"\x1b[98;7u",
            b"\x1b[102;7u",
        ),
        (
            "kitty ctrl+alt+y / ctrl+alt+e",
            b"\x1b[121;7u",
            b"\x1b[101;7u",
        ),
        (
            "other keys ctrl+alt+b / ctrl+alt+f",
            b"\x1b[27;7;98~",
            b"\x1b[27;7;102~",
        ),
    ];

    /// A card due as the person reads above with any of `OpenCode`'s
    /// scroll keys is off their view with its line, not under an old
    /// message, and stands under its line again once the matching key
    /// brings the view back.
    #[test]
    fn a_card_due_as_opencode_s_page_up_moves_its_view_stands_under_no_old_message() {
        use tiles_term::compose::{facts::Facts, route::Sink, sink};
        const LINE: &str = "     Here it is.";
        let ms = Duration::from_millis;
        for (name, up, down) in OPENCODE_SCROLLS {
            let facts = Facts::default();
            let sink = sink::make(Sink::PlaceholderKitty, 0, &facts);
            let mut pipe = super::Pipe::new((40, 60), facts, sink, None);
            pipe.scene.ahead_cards(true);
            let mut input = Input::twice();
            let mut deck = Due::default();
            pipe.feed(&opencode_at(0), ms(0));
            let _ = pipe.frame(&mut deck, ms(0));
            assert_eq!(under(&pipe), None, "{name}: no card due");
            deck.fresh.push(0x00a1_b2c3);
            let _ = pipe.frame(&mut deck, ms(100));
            assert_eq!(under(&pipe).as_deref(), Some(LINE), "{name}: due");
            assert_eq!(input.take(up, &mut pipe, ms(200)), *up, "{name}: up passes");
            pipe.feed(&opencode_at(15), ms(350));
            for at in [350, 1500, 3000] {
                let _ = pipe.frame(&mut deck, ms(at));
                assert_eq!(under(&pipe), None, "{name}: read above, {at} ms");
            }
            assert_eq!(
                input.take(down, &mut pipe, ms(3100)),
                *down,
                "{name}: down passes"
            );
            pipe.feed(&opencode_at(0), ms(3250));
            let _ = pipe.frame(&mut deck, ms(3250));
            assert_eq!(
                under(&pipe).as_deref(),
                Some(LINE),
                "{name}: back at the end"
            );
        }
    }

    #[test]
    fn every_other_byte_passes_untouched() {
        // A small generator, fixed, so a failure is the same every time.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = b"\x1b\x1b\x1b[[<;;0123456789MmuIO~R\\\x07\x03\xff\xc3\xa9 a";
        for round in 0..4000 {
            let bytes: Vec<u8> = (0..next() % 80)
                .map(|_| alphabet[usize::try_from(next()).unwrap_or(0) % alphabet.len()])
                .collect();
            let cut = usize::try_from(next()).unwrap_or(0) % (bytes.len() + 1);
            // The agent has the mouse and no row is moved: nothing at all
            // changes, wherever the read is cut.
            for mouse in [Mouse::Bytes, Mouse::Utf8, Mouse::Cells, Mouse::Pixels(9)] {
                let v = view(mouse);
                let mut input = Input::default();
                let mut acts = input.feed(&bytes[..cut], next() % 2 == 0, &v);
                acts.extend(input.feed(&bytes[cut..], false, &v));
                acts.extend(input.flush(&v));
                assert_eq!(to_agent(&acts), bytes, "{round} {mouse:?}");
                assert!(input.due().is_none());
            }
            // Rows moved, no row, Tiles' own: no panic.
            for v in [
                held(Mouse::Cells),
                held(Mouse::Utf8),
                held(Mouse::Bytes),
                held(Mouse::Pixels(0)),
                view(Mouse::Own),
            ] {
                let mut input = Input::default();
                input.feed(&bytes[..cut], true, &v);
                input.feed(&bytes[cut..], false, &v);
                input.flush(&v);
            }
        }
    }

    /// What the pointer did in `bytes`, read whole under `view`, and what
    /// reached the agent.
    fn pointed(bytes: &[u8], view: &View) -> (Vec<Pointer>, Vec<u8>) {
        let mut input = Input::default();
        let acts = input.feed(bytes, false, view);
        (std::mem::take(&mut input.pointer), to_agent(&acts))
    }

    #[test]
    fn a_move_with_no_button_is_where_the_pointer_rests_and_the_rest_takes_the_bubble_away() {
        use Pointer::{At, Away};
        let cells = view(Mouse::Cells);
        let own = view(Mouse::Own);
        for v in [&cells, &own] {
            assert_eq!(pointed(b"\x1b[<35;10;5M", v).0, [At(9, 4)]);
            assert_eq!(pointed(b"\x1b[<39;1;1M", v).0, [At(0, 0)], "with Shift");
            // A drag, a release: nothing.
            assert_eq!(pointed(b"\x1b[<32;10;5M\x1b[<0;10;5m", v).0, []);
            // A press, the wheel either way, a key, Esc, a paste, focus.
            for away in [
                &b"\x1b[<0;10;5M"[..],
                b"\x1b[<64;10;5M",
                b"\x1b[<65;10;5M",
                b"a",
                b"\x1b",
                b"\x1b[200~x\x1b[201~",
                b"\x1b[I",
                b"\x1b[O",
            ] {
                let mut bytes = b"\x1b[<35;3;3M".to_vec();
                bytes.extend_from_slice(away);
                assert_eq!(
                    pointed(&bytes, v).0,
                    [At(2, 2), Away],
                    "{}",
                    String::from_utf8_lossy(away)
                );
            }
        }
        // `CSI M` reports: a move, a press, and a release, which names no
        // button and tells nothing.
        assert_eq!(pointed(b"\x1b[MC*%", &view(Mouse::Bytes)).0, [At(9, 4)]);
        assert_eq!(pointed(b"\x1b[M *%", &view(Mouse::Bytes)).0, [Away]);
        assert_eq!(pointed(b"\x1b[M#*%", &view(Mouse::Bytes)).0, []);
        // Pixels: the cell the pixel is in.
        let px = View {
            cell_w: 10,
            ..view(Mouse::Pixels(20))
        };
        assert_eq!(pointed(b"\x1b[<35;95;41M", &px).0, [At(9, 2)]);
        // Nobody asked for the mouse: nothing is read.
        assert_eq!(pointed(b"\x1b[<35;10;5M", &view(Mouse::Off)).0, []);
    }

    #[test]
    fn a_report_of_the_pointer_reaches_whoever_asked_as_before() {
        // The agent's: every byte, the move included.
        let moves = b"\x1b[<35;10;5M\x1b[<35;11;5M\x1b[I\x1b[O";
        for mouse in [Mouse::Bytes, Mouse::Utf8, Mouse::Cells, Mouse::Pixels(9)] {
            assert_eq!(pointed(moves, &view(mouse)).1, moves, "{mouse:?}");
        }
        // Tiles' own: no byte of a move, and focus reports reach the agent
        // only when it asked for them itself.
        let own = view(Mouse::Own);
        assert_eq!(pointed(moves, &own).1, b"\x1b[I\x1b[O");
        let focus = View {
            focus: true,
            ..view(Mouse::Own)
        };
        assert_eq!(pointed(moves, &focus).1, b"");
        assert_eq!(pointed(b"a\x1b[Ib", &focus).1, b"ab");
        assert_eq!(
            pointed(b"a\x1b[Ib", &focus).0,
            [Pointer::Away, Pointer::Away, Pointer::Away]
        );
    }

    #[test]
    fn focus_reports_of_tiles_own_reach_nobody_wherever_the_read_is_cut() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let alphabet = b"\x1b\x1b\x1b[[<;;0123456789MmuIIOO~R\x03 a";
        for round in 0..4000 {
            let bytes: Vec<u8> = (0..next() % 60)
                .map(|_| alphabet[usize::try_from(next()).unwrap_or(0) % alphabet.len()])
                .collect();
            let cut = usize::try_from(next()).unwrap_or(0) % (bytes.len() + 1);
            for v in [
                View {
                    focus: true,
                    ..view(Mouse::Own)
                },
                View {
                    focus: true,
                    ..held(Mouse::Own)
                },
            ] {
                let mut whole = Input::default();
                let mut once = whole.feed(&bytes, false, &v);
                once.extend(whole.flush(&v));
                // Cut where a read filled its buffer, so its end waits for
                // the rest.
                let mut input = Input::default();
                let mut acts = input.feed(&bytes[..cut], true, &v);
                acts.extend(input.feed(&bytes[cut..], false, &v));
                acts.extend(input.flush(&v));
                assert_eq!(to_agent(&acts), to_agent(&once), "{round}");
                // The agent's bytes are those of the stream less every
                // focus report it held and Tiles' own wheel and moves.
                let mut plain = Input::default();
                let unowned = View {
                    focus: false,
                    ..v.clone()
                };
                let mut all = plain.feed(&bytes, false, &unowned);
                all.extend(plain.flush(&unowned));
                let (with, without) = (to_agent(&all), to_agent(&once));
                let removed = with.len() - without.len();
                assert_eq!(removed % 3, 0, "{round}: {with:?} {without:?}");
                assert!(
                    with.windows(3)
                        .filter(|w| *w == b"\x1b[I" || *w == b"\x1b[O")
                        .count()
                        >= removed / 3,
                    "{round}"
                );
            }
        }
    }

    #[test]
    fn a_late_answer_is_tiles_own_and_no_key() {
        let own = view(Mouse::Own);
        for late in [
            "\x1b[?1u",
            "\x1b[?62;4c",
            "\x1b[>1;4000;32c",
            "\x1b[?2026;2$y",
            "\x1b[6;36;18t",
            // The router's where it waits for one; [`Input::take`] gives
            // the agent the rest.
            "\x1b[?997;1n",
            "\x1b[0n",
            "\x1b]11;rgb:0/0/0\x07",
            "\x1bP>|kitty(0.32.2)\x1b\\",
            "\x1b_Gi=31;OK\x1b\\",
        ] {
            let mut input = Input::default();
            input.feed(b"\x1b[<64;1;1M", false, &own);
            assert_eq!(
                input.feed(format!("a{late}").as_bytes(), false, &own)[1..],
                [Act::Agent(b"a".to_vec()), Act::Answer(late.into())],
                "{late:?}"
            );
            assert_eq!(
                input.feed(late.as_bytes(), false, &own),
                [Act::Answer(late.into())],
                "{late:?}"
            );
        }
        // Keys that are nearly one.
        for key in ["\x1b[6~", "\x1b[6;5~", "\x1b]", "\x1b[1;5u"] {
            assert_eq!(
                to_agent(&feed(key.as_bytes(), &own)),
                key.as_bytes(),
                "{key:?}"
            );
        }
        assert_eq!(cell_of(b"\x1b[6;36;18t"), Some((18, 36)));
        for bad in [
            "\x1b[6;0;0t",
            "\x1b[6;9999;9999t",
            "\x1b[6;t",
            "\x1b[?1u",
            "",
        ] {
            assert_eq!(cell_of(bad.as_bytes()), None, "{bad:?}");
        }
    }

    #[test]
    fn iterm2_s_answer_in_points_draws_for_its_window_s_device_pixels() {
        // Asked again once the window's cell changed (another font or
        // monitor), a Retina iTerm2 answers in points: 8 by 16 for a cell of
        // 16 by 32 device px, as at the start 7 by 13 for 14 by 26.
        assert_eq!(cell_of(b"\x1b[6;16;8t"), Some((8, 16)), "its own answer");
        assert_eq!(drawn_cell((8, 16), Some((16, 32))), (16, 32));
        assert_eq!(drawn_cell((7, 13), Some((14, 26))), (14, 26));
        // An answer in device pixels, as kitty's, stands; and with no
        // window the answer is all there is.
        assert_eq!(drawn_cell((9, 18), Some((9, 18))), (9, 18));
        assert_eq!(drawn_cell((7, 13), None), (7, 13));
    }

    #[test]
    fn what_was_typed_is_what_the_terminal_did_not_answer() {
        for (read, keys) in [
            ("\x1b[?0u\x1b[?62;4c", ""),
            ("a\x1b[?0ub\x1b[?62;4c", "ab"),
            (
                "\x1b]11;rgb:1/2/3\x1b\\\x1b[A\x1b]4;3;rgb:1/2/3\x07z\x1b[?2026;2$y",
                "\x1b[Az",
            ),
            ("\x1bP>|kitty(0.32.2)\x1b\\q\x1b[>1;4000;32c", "q"),
            // Esc alone, Alt, a mouse report, focus, a paste.
            ("\x1b\x1b[?0u", "\x1b"),
            ("\x1bx\x1b[?0u", "\x1bx"),
            ("\x1b[<0;1;1M\x1b[I", "\x1b[<0;1;1M\x1b[I"),
            ("\x1b[200~x\x1b[201~\x1b[?62c", "\x1b[200~x\x1b[201~"),
            // The wait ended inside an answer.
            ("a\x1b]11;rgb:12", "a\x1b]11;rgb:12"),
            ("a\x1b[?6", "a\x1b[?6"),
            ("", ""),
        ] {
            assert_eq!(typed(read.as_bytes()), keys.as_bytes(), "{read:?}");
        }
    }

    #[test]
    fn an_answer_cut_by_the_waits_end_stays_with_the_keys() {
        assert_eq!(typed(b"a\x1b]11;rgb:12"), b"a\x1b]11;rgb:12");
        assert_eq!(typed(b"a\x1b[6;36"), b"a\x1b[6;36");
        assert_eq!(typed(b"a\x1b"), b"a\x1b");
        // A complete answer in the same live stream still comes out.
        assert_eq!(typed(b"a\x1b]11;rgb:12\x1b[6;36;18t"), b"a\x1b]11;rgb:12");
    }

    #[test]
    fn a_late_string_runs_to_its_first_bel_or_st() {
        // Alt and `]`, `a` and kitty's answer in one read are one OSC string
        // to the answer's ST, read as before.
        let own = view(Mouse::Own);
        let read = b"\x1b]a\x1b_Gi=31;OK\x1b\\";
        assert_eq!(
            Input::default().feed(read, false, &own),
            [Act::Answer(read.to_vec())]
        );
        assert_eq!(typed(read), b"");
    }

    /// A pipe for [`Input::take`]: 24 rows of 80, kitty's placeholders.
    fn a_pipe() -> Pipe {
        use tiles_term::compose::{facts::Facts, route::Sink, sink};
        let facts = Facts::default();
        let sink = sink::make(Sink::PlaceholderKitty, 0, &facts);
        Pipe::new((24, 80), facts, sink, None)
    }

    /// A late answer the pty hands over in two reads is read as it would
    /// be in one, wherever the reads split it: an OSC, a DCS, an APC or a
    /// PM string, to its BEL or its ST. Split right after its first two
    /// bytes, only a read that filled its buffer holds them.
    #[test]
    fn a_late_string_cut_across_two_reads_is_read_as_one() {
        let own = view(Mouse::Own);
        for whole in [
            &b"\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\"[..],
            b"\x1b]11;rgb:0/0/0\x07",
            b"\x1b]4;15;rgb:ffff/ffff/ffff\x1b\\",
            b"\x1bP>|kitty(0.32.2)\x1b\\",
            b"\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\",
            b"\x1b_Gi=31;OK\x1b\\",
            // Longer than a cut key or report is held.
            b"\x1b_Gi=31;EINVAL:Zero width/height not allowed for an image of direct transmission\x1b\\",
            b"\x1b^note\x1b\\",
        ] {
            let once = Input::default().feed(whole, false, &own);
            for at in 1..whole.len() {
                let mut input = Input::default();
                let mut acts = input.feed(&whole[..at], at < 3, &own);
                acts.extend(input.feed(&whole[at..], false, &own));
                assert_eq!(acts, once, "{whole:?} cut at {at}");
                assert!(input.due().is_none(), "{whole:?} cut at {at}");
            }
        }
    }

    /// The reads of the hostile fuzz's split theme answer, through
    /// [`Input::take`]: the agent is typed nothing of it.
    #[test]
    fn a_theme_answer_cut_across_two_reads_types_nothing() {
        let mut pipe = a_pipe();
        let mut input = Input::default();
        let now = Duration::from_secs(1);
        let first = input.take(b"\x1b]11;rgb:1e1e/1e1e/1e1e", &mut pipe, now);
        assert_eq!(first, b"", "the first read");
        let then = now + Duration::from_millis(2);
        assert_eq!(input.take(b"\x1b\\", &mut pipe, then), b"", "the second");
        assert!(input.due().is_none());
    }

    /// Alt with `]`, `P`, `_` or `^` is a key, and reaches the agent: at
    /// once when typed alone or before another key, or a byte no answer
    /// has; once the wait for the rest of an answer ends when text follows
    /// it in the same read, or a full read ends with it; and at once when
    /// what follows it is longer than any answer waited for.
    #[test]
    fn alt_with_a_strings_letter_still_reaches_the_agent() {
        let none = view(Mouse::Off);
        for letter in *b"]P_^" {
            let alt = [0x1b, letter];
            assert_eq!(feed(&alt, &none), [Act::Agent(alt.to_vec())], "{alt:?}");
            for after in [&b"\x1b[A"[..], b"\x1bx", b"\r", b"\t", b"\x7f"] {
                let read = [&alt[..], after].concat();
                assert_eq!(to_agent(&feed(&read, &none)), read, "{read:?}");
            }
            let read = [&alt[..], b"\x03"].concat();
            assert_eq!(
                feed(&read, &none),
                [Act::Agent(read.clone()), Act::Interrupt(Stop::CtrlC)],
                "{read:?}"
            );
            let long = [&alt[..], &[b'a'; MAX_STRING]].concat();
            assert_eq!(to_agent(&feed(&long, &none)), long, "{letter}");
            for (read, full) in [([&alt[..], b"ab"].concat(), false), (alt.to_vec(), true)] {
                let mut input = Input::default();
                assert_eq!(input.feed(&read, full, &none), [], "{read:?}");
                assert_eq!(to_agent(&input.flush(&none)), read, "{read:?}");
                assert!(input.due().is_none());
            }
        }
        // Through the session's loop: Alt and `]`, then text, come once the
        // wait ends.
        let mut pipe = a_pipe();
        let mut input = Input::default();
        let now = Duration::from_secs(1);
        let wait = Duration::from_millis(50);
        assert_eq!(input.take(b"\x1b]x", &mut pipe, now), b"");
        assert_eq!(input.take(&[], &mut pipe, now + wait), b"\x1b]x");
    }

    /// The rest of a cut sequence is waited for 50 ms from the read that
    /// cut it, through [`Input::take`] with no bytes as the session's loop
    /// calls it, and no longer: what came then goes on to the agent.
    #[test]
    fn a_cut_sequence_is_waited_for_until_its_wait_ends_and_no_longer() {
        let mut pipe = a_pipe();
        let mut input = Input::default();
        let now = Duration::from_secs(1);
        let wait = Duration::from_millis(50);
        assert_eq!(input.take(b"\x1b[1;5", &mut pipe, now), b"");
        assert_eq!(input.due(), Some(now + wait));
        let just_before = now + wait.saturating_sub(Duration::from_millis(1));
        assert_eq!(input.take(&[], &mut pipe, now), b"", "at once");
        assert_eq!(input.take(&[], &mut pipe, just_before), b"", "1 ms before");
        assert_eq!(input.due(), Some(now + wait), "still waited for");
        assert_eq!(input.take(&[], &mut pipe, now + wait), b"\x1b[1;5");
        assert_eq!(input.due(), None);
        assert_eq!(input.take(&[], &mut pipe, now + wait * 2), b"", "once");
        // A read of its rest in time ends the wait, the sequence whole.
        let mut input = Input::default();
        assert_eq!(input.take(b"\x1b[1;5", &mut pipe, now), b"");
        assert_eq!(input.take(b"A", &mut pipe, just_before), b"\x1b[1;5A");
        assert_eq!(input.due(), None);
        // A later read that cuts again waits from that read.
        let mut input = Input::default();
        assert_eq!(input.take(b"\x1b[1", &mut pipe, now), b"");
        assert_eq!(input.take(b";5", &mut pipe, just_before), b"");
        assert_eq!(input.due(), Some(just_before + wait));
        assert_eq!(
            input.take(&[], &mut pipe, now + wait),
            b"",
            "from the later"
        );
        assert_eq!(input.take(&[], &mut pipe, just_before + wait), b"\x1b[1;5");
    }

    #[test]
    fn the_view_follows_the_agents_modes() {
        let of = |own, modes: &[u16], h| View::of(own, |n| modes.contains(&n), h, 50, Some).mouse;
        assert_eq!(of(true, &[], 20), Mouse::Own);
        assert_eq!(of(false, &[], 20), Mouse::Off);
        // The agent asked, on either screen.
        assert_eq!(of(true, &[1000], 20), Mouse::Bytes);
        assert_eq!(of(false, &[1003, 1006], 20), Mouse::Cells);
        assert_eq!(of(false, &[1002, 1005], 20), Mouse::Utf8);
        assert_eq!(of(false, &[1002, 1006, 1016], 20), Mouse::Pixels(20));
        assert_eq!(of(false, &[1002, 1006, 1016], 0), Mouse::Cells);
        // Rows in their own order are no map; a held block's are one, for
        // the agent's reports; Tiles' own need none.
        let rows = |row: fn(u16) -> Option<u16>| View::of(false, |n| n == 1000, 0, 3, row).rows;
        assert_eq!(rows(Some), []);
        assert_eq!(rows(|r| (r != 1).then_some(r)), [Some(0), None, Some(2)]);
        let own = View::of(true, |_| false, 0, 3, |r| (r != 1).then_some(r));
        assert_eq!((own.mouse, own.rows), (Mouse::Own, vec![]));
        // An encoding alone is not asking.
        assert_eq!(of(true, &[1006], 20), Mouse::Own);
    }

    #[test]
    fn a_light_or_dark_switch_has_the_colours_asked_again_before_the_agent_hears_of_it() {
        use tiles_term::compose::{facts::Facts, route::Sink, sink};
        let facts = Facts {
            colours: [Some((221, 221, 221)), Some((30, 30, 30)), None],
            ..Facts::default()
        };
        let sink = sink::make(Sink::PlaceholderKitty, 0, &facts);
        let mut pipe = super::Pipe::new((24, 80), facts, sink, None);
        pipe.feed(b"\x1b[?2031h", std::time::Duration::ZERO);
        let now = std::time::Duration::from_secs(1);
        let to_agent = super::Input::default().take(b"\x1b[?997;2n", &mut pipe, now);
        assert_eq!(to_agent, b"", "held back until the new colours are in");
        assert!(pipe.router.themes(now).0.starts_with(b"\x1b]10;?"), "asked");
        // Today the agent is answered the colours from the session's start.
    }
    /// The Copy and Download buttons of a card at screen rows 10 and 11:
    /// Copy over columns 30-31, Download over 32-33, from 0 (ADR-247).
    const BUTTONS: [Target; 2] = [
        Target {
            button: Button::Copy,
            col: 30,
            row: 10,
            cols: 2,
            rows: 2,
        },
        Target {
            button: Button::Save,
            col: 32,
            row: 10,
            cols: 2,
            rows: 2,
        },
    ];

    /// What the pointer did in `bytes`, read whole under `view` with
    /// `buttons` shown, and what reached the agent.
    fn with_buttons(bytes: &[u8], view: &View, buttons: &[Target]) -> (Vec<Pointer>, Vec<u8>) {
        let mut input = Input::default();
        input.buttons(buttons);
        let mut acts = input.feed(bytes, false, view);
        acts.extend(input.flush(view));
        (std::mem::take(&mut input.pointer), to_agent(&acts))
    }

    #[test]
    fn a_left_press_on_a_button_is_kept_from_the_agent_with_its_drag_and_release() {
        use Pointer::Click;
        let px = View {
            cell_w: 10,
            ..view(Mouse::Pixels(20))
        };
        // Column 31, row 11 from 1 is cell (30, 10): Copy. Its drag onto
        // Download and its release there are kept too.
        let cells = b"\x1b[<0;31;11M\x1b[<32;33;11M\x1b[<0;33;11m";
        for v in [&view(Mouse::Cells), &held(Mouse::Cells), &view(Mouse::Own)] {
            let (pointer, agent) = with_buttons(cells, v, &BUTTONS);
            assert_eq!(pointer, [Click(Button::Copy)], "{v:?}");
            assert_eq!(agent, b"", "{v:?}");
        }
        // Column 34 is Download's second cell.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;34;11M\x1b[<0;34;11m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!((pointer, agent), (vec![Click(Button::Save)], vec![]));
        // Row 12 from 1 is the buttons' second row.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;32;12M\x1b[<0;32;12m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!((pointer, agent), (vec![Click(Button::Copy)], vec![]));
        // In pixels: x 325, y 205 is cell (32, 10).
        let (pointer, agent) = with_buttons(b"\x1b[<0;325;205M\x1b[<0;325;205m", &px, &BUTTONS);
        assert_eq!((pointer, agent), (vec![Click(Button::Save)], vec![]));
        // `CSI M`: a press of the left button at (30, 10), its release a
        // press of no button; both in bytes and in UTF-8.
        for mouse in [Mouse::Bytes, Mouse::Utf8] {
            let (pointer, agent) = with_buttons(b"\x1b[M ?+\x1b[M#?+", &view(mouse), &BUTTONS);
            assert_eq!(
                (pointer, agent),
                (vec![Click(Button::Copy)], vec![]),
                "{mouse:?}"
            );
        }
        // After its release the next press, on no button, reaches the agent.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;31;11M\x1b[<0;31;11m\x1b[<0;5;5M\x1b[<0;5;5m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!(pointer, [Click(Button::Copy), Pointer::Away]);
        assert_eq!(agent, b"\x1b[<0;5;5M\x1b[<0;5;5m");
        // Nobody asked for the mouse: no report is read, no button pressed.
        let (pointer, _) = with_buttons(cells, &view(Mouse::Off), &BUTTONS);
        assert_eq!(pointer, []);
    }

    /// The button presses in what the pointer did.
    fn clicks(pointer: &[Pointer]) -> Vec<Pointer> {
        pointer
            .iter()
            .filter(|p| matches!(p, Pointer::Click(_)))
            .copied()
            .collect()
    }

    #[test]
    fn a_kept_press_ends_on_its_own_release_where_a_release_names_its_button() {
        use Pointer::Click;
        let px = View {
            cell_w: 10,
            ..view(Mouse::Pixels(20))
        };
        // A left press kept on Download, then the right button pressed,
        // dragged and let go elsewhere while the left is still held: the
        // agent reads the right button's press, drag and release whole. The
        // left release ends the kept press, and the next press reaches it.
        let at = |v: &View, col: u32, row: u32| match v.mouse {
            Mouse::Pixels(_) => (col * 10 - 5, row * 20 - 5),
            _ => (col, row),
        };
        for v in [&view(Mouse::Cells), &px] {
            let (sx, sy) = at(v, 34, 11);
            let (ex, ey) = at(v, 5, 5);
            let (dx, dy) = at(v, 6, 5);
            let right = format!("\x1b[<2;{ex};{ey}M\x1b[<34;{dx};{dy}M\x1b[<2;{dx};{dy}m");
            let next = format!("\x1b[<0;{ex};{ey}M\x1b[<0;{ex};{ey}m");
            let bytes = format!("\x1b[<0;{sx};{sy}M{right}\x1b[<0;{sx};{sy}m{next}");
            let (pointer, agent) = with_buttons(bytes.as_bytes(), v, &BUTTONS);
            assert_eq!(clicks(&pointer), [Click(Button::Save)], "{v:?}");
            assert_eq!(
                String::from_utf8_lossy(&agent),
                format!("{right}{next}"),
                "{v:?}"
            );
        }
        // The middle button the same.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;31;11M\x1b[<1;5;5M\x1b[<1;5;5m\x1b[<0;31;11m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!(clicks(&pointer), [Click(Button::Copy)]);
        assert_eq!(agent, b"\x1b[<1;5;5M\x1b[<1;5;5m");
    }

    #[test]
    fn a_new_left_press_while_one_is_kept_reaches_the_agent_whole() {
        use Pointer::Click;
        // A left press kept on Copy whose release never came, then a left
        // press elsewhere: that press, its drag and its release reach the
        // agent, as with no buttons shown.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;31;11M\x1b[<0;5;5M\x1b[<32;6;5M\x1b[<0;6;5m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!(clicks(&pointer), [Click(Button::Copy)]);
        assert_eq!(agent, b"\x1b[<0;5;5M\x1b[<32;6;5M\x1b[<0;6;5m");
        // A second left press on a button presses it again.
        let (pointer, agent) = with_buttons(
            b"\x1b[<0;31;11M\x1b[<0;34;11M\x1b[<0;34;11m",
            &view(Mouse::Cells),
            &BUTTONS,
        );
        assert_eq!(clicks(&pointer), [Click(Button::Copy), Click(Button::Save)]);
        assert_eq!(agent, b"");
        // In `CSI M` the same: a left press at (30, 10) on Copy, then a left
        // press at (4, 4), its drag to (5, 4) and its release.
        for mouse in [Mouse::Bytes, Mouse::Utf8] {
            let (pointer, agent) = with_buttons(
                b"\x1b[M ?+\x1b[M %%\x1b[M@&%\x1b[M#&%",
                &view(mouse),
                &BUTTONS,
            );
            assert_eq!(clicks(&pointer), [Click(Button::Copy)], "{mouse:?}");
            assert_eq!(agent, b"\x1b[M %%\x1b[M@&%\x1b[M#&%", "{mouse:?}");
        }
    }

    #[test]
    fn where_a_release_names_no_button_any_release_ends_a_kept_press() {
        use Pointer::Click;
        // `CSI M` says only that a button was let go: a right press while
        // the left is kept reaches the agent, and the next release ends the
        // kept press, as the left's own would.
        for mouse in [Mouse::Bytes, Mouse::Utf8] {
            let (pointer, agent) = with_buttons(
                b"\x1b[M ?+\x1b[M\"%%\x1b[M#%%\x1b[M %%\x1b[M#%%",
                &view(mouse),
                &BUTTONS,
            );
            assert_eq!(clicks(&pointer), [Click(Button::Copy)], "{mouse:?}");
            assert_eq!(agent, b"\x1b[M\"%%\x1b[M %%\x1b[M#%%", "{mouse:?}");
        }
    }

    #[test]
    fn every_other_report_reaches_the_agent_as_it_would_with_no_buttons() {
        let all = [
            // A right or middle press on a button, and their releases.
            &b"\x1b[<2;31;11M\x1b[<2;31;11m"[..],
            b"\x1b[<1;33;11M\x1b[<1;33;11m",
            // A left press with Shift, Alt or Ctrl on a button.
            b"\x1b[<4;31;11M\x1b[<4;31;11m",
            b"\x1b[<8;31;11M\x1b[<8;31;11m",
            b"\x1b[<16;31;11M\x1b[<16;31;11m",
            // A left press a cell either side of the buttons, and the rows
            // above and below them.
            b"\x1b[<0;30;11M\x1b[<0;30;11m",
            b"\x1b[<0;35;11M\x1b[<0;35;11m",
            b"\x1b[<0;31;13M\x1b[<0;31;13m",
            b"\x1b[<0;31;10M\x1b[<0;31;10m",
            // A drag that starts off the buttons and crosses them.
            b"\x1b[<0;20;11M\x1b[<32;31;11M\x1b[<32;33;11M\x1b[<0;33;11m",
            // Motion and the wheel over them.
            b"\x1b[<35;31;11M\x1b[<35;33;11M\x1b[<64;31;11M\x1b[<65;33;11M",
            // A release alone, with no press kept before it.
            b"\x1b[<0;31;11m",
            // Keys.
            b"abc\x1b[A",
        ];
        for bytes in all {
            for v in [
                view(Mouse::Cells),
                view(Mouse::Pixels(1)),
                view(Mouse::Utf8),
                held(Mouse::Cells),
                view(Mouse::Own),
            ] {
                let (_, shown) = with_buttons(bytes, &v, &BUTTONS);
                let (_, none) = with_buttons(bytes, &v, &[]);
                assert_eq!(shown, none, "{v:?} {}", String::from_utf8_lossy(bytes));
            }
            let (pointer, _) = with_buttons(bytes, &view(Mouse::Cells), &BUTTONS);
            assert!(
                !pointer.iter().any(|p| matches!(p, Pointer::Click(_))),
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
        // No buttons shown: a press there reaches the agent.
        let press = b"\x1b[<0;31;11M\x1b[<0;31;11m";
        assert_eq!(with_buttons(press, &view(Mouse::Cells), &[]).1, press);
        // Buttons taken away keep nothing from then on.
        let mut input = Input::default();
        input.buttons(&BUTTONS);
        input.buttons(&[]);
        let acts = input.feed(press, false, &view(Mouse::Cells));
        assert_eq!(to_agent(&acts), press);
    }

    #[test]
    fn a_press_kept_for_a_button_is_the_same_wherever_the_read_is_cut() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let pieces: [&[u8]; 8] = [
            b"\x1b[<0;31;11M",
            b"\x1b[<32;33;11M",
            b"\x1b[<0;33;11m",
            b"\x1b[<0;5;5M",
            b"\x1b[<0;5;5m",
            b"\x1b[<35;31;11M",
            b"x",
            b"\x1b[<2;31;11M",
        ];
        for round in 0..3000 {
            let bytes: Vec<u8> = (0..next() % 12)
                .flat_map(|_| {
                    pieces[usize::try_from(next()).unwrap_or(0) % pieces.len()]
                        .iter()
                        .copied()
                })
                .collect();
            let cut = usize::try_from(next()).unwrap_or(0) % (bytes.len() + 1);
            let v = view(Mouse::Cells);
            let mut whole = Input::default();
            whole.buttons(&BUTTONS);
            let mut once = whole.feed(&bytes, false, &v);
            once.extend(whole.flush(&v));
            let mut input = Input::default();
            input.buttons(&BUTTONS);
            let mut acts = input.feed(&bytes[..cut], true, &v);
            acts.extend(input.feed(&bytes[cut..], false, &v));
            acts.extend(input.flush(&v));
            assert_eq!(to_agent(&acts), to_agent(&once), "{round}");
            // A key run cut by a read takes the bubble away once per read:
            // the same, since a second Away changes nothing.
            let told = |pointer: &[Pointer]| {
                let mut told = pointer.to_vec();
                told.dedup_by(|a, b| *a == Pointer::Away && *b == Pointer::Away);
                told
            };
            assert_eq!(told(&input.pointer), told(&whole.pointer), "{round}");
            // Only the buttons' presses, drags and releases are kept: every
            // byte the agent reads is one it would read with none shown.
            let mut plain = Input::default();
            let mut all = plain.feed(&bytes, false, &v);
            all.extend(plain.flush(&v));
            let (with, without) = (to_agent(&once), to_agent(&all));
            let clicks = whole
                .pointer
                .iter()
                .filter(|p| matches!(p, Pointer::Click(_)))
                .count();
            assert!(with.len() <= without.len(), "{round}");
            assert_eq!(with.len() == without.len(), clicks == 0, "{round}");
        }
    }
}
