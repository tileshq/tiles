//! Every byte the agent's output leads to on the terminal, and what undoes
//! it. Each function writes a fixed form from a parsed number or cleaned
//! text, so nothing the agent wrote is ever copied through; whatever a
//! function sets is in the ledger before its bytes leave, and [`leave`] is
//! made from the ledger alone.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::facts::Facts;
use super::types::CursorShape;
use crate::{b64, sanitize};

/// Longest title or notification passed on, in bytes.
pub const MAX_TITLE: usize = 256;
/// Most clipboard bytes passed on.
pub const MAX_CLIPBOARD: usize = 100_000;
/// Deepest keyboard and title stack mirrored.
pub const MAX_DEPTH: usize = 16;
/// Longest notification id kept.
const MAX_NOTE_ID: usize = 32;

/// Modes that turn mouse reports on; a terminal holds one of them at a time.
const TRACKING: [u16; 4] = [9, 1000, 1002, 1003];
/// Private modes set on the terminal as the agent sets them. 1007, whether
/// the wheel sends arrow keys, is the person's own until an agent sets it.
/// 2031 has the terminal report a light or dark switch, which
/// `table::Router::hear` takes before the agent.
pub const MIRRORED: [u16; 13] = [
    1, 9, 12, 1000, 1002, 1003, 1004, 1005, 1006, 1007, 1016, 2004, 2031,
];

/// Pointer shapes an agent may ask for, by their CSS names.
pub const POINTERS: [&str; 30] = [
    "default",
    "none",
    "context-menu",
    "help",
    "pointer",
    "progress",
    "wait",
    "cell",
    "crosshair",
    "text",
    "vertical-text",
    "alias",
    "copy",
    "move",
    "no-drop",
    "not-allowed",
    "grab",
    "grabbing",
    "all-scroll",
    "col-resize",
    "row-resize",
    "n-resize",
    "e-resize",
    "s-resize",
    "w-resize",
    "ew-resize",
    "ns-resize",
    "nesw-resize",
    "nwse-resize",
    "zoom-in",
];
/// States an agent may report of itself (`OSC 7501`, the Program Status
/// Protocol).
pub const STATES: [&str; 6] = ["idle", "working", "blocked", "done", "error", "clear"];
/// What a blocked agent may wait for.
const KINDS: [&str; 3] = ["permission", "question", "auth"];
/// The one id a notification query is answered for. Any other would have
/// Tiles type text the agent chose back to it.
const NOTE_QUERY: &str = "i=opentui-notifications:p=?";

/// What Tiles set on the terminal for the agent, and how to undo it.
#[allow(clippy::struct_excessive_bools)] // One thing set each.
#[derive(Debug, Default, Clone)]
pub struct Ledger {
    /// What each mode was before the session, where that is not off.
    before: BTreeMap<u16, bool>,
    /// The terminal's own cursor colour, when it said.
    cursor_before: Option<(u8, u8, u8)>,
    /// Modes whose state is not what it was before.
    modes: BTreeMap<u16, bool>,
    flags: Vec<u16>,
    base: u16,
    keypad: bool,
    other_keys: bool,
    shape: u16,
    /// Mode 12 was touched, so the blink goes back with the shape.
    blink: bool,
    colour: Option<(u8, u8, u8)>,
    titles: usize,
    /// The pointer has a shape the agent gave it.
    pointer: bool,
    /// The agent reported a state of its own.
    state: bool,
    own_mouse: bool,
    /// Tiles' own mouse also asks pointer motion and focus reports, for
    /// the hover bubble (ADR-173).
    hover: bool,
    /// Tiles set motion reports (1003) with its own mouse.
    own_motion: bool,
    /// Tiles set focus reports (1004) with its own mouse, the agent having
    /// asked none: they are Tiles' own, and none reaches the agent.
    own_focus: bool,
}

impl Ledger {
    /// A ledger for a terminal that answered `facts`.
    #[must_use]
    pub fn new(facts: &Facts) -> Self {
        // Terminals that have 1007 and do not say have it on.
        let mut before = BTreeMap::from([(1007, facts.alternate_scroll.unwrap_or(true))]);
        // So do most that have 2027 at all: what an agent turns on is left
        // on, and what it turns off comes back.
        if facts.graphemes {
            before.insert(2027, true);
        }
        Self {
            before,
            cursor_before: facts.colours[2],
            ..Self::default()
        }
    }

    /// Whether the agent may set mode `n` on the terminal: 2027 only where
    /// the terminal said it has it, so widths agree.
    #[must_use]
    pub fn mirrors(&self, n: u16) -> bool {
        MIRRORED.contains(&n) || (n == 2027 && self.before.contains_key(&2027))
    }

    /// Whether mode `n` is set, as the agent sees it.
    #[must_use]
    pub fn is_set(&self, n: u16) -> bool {
        self.modes.get(&n).copied().unwrap_or(self.was(n))
    }

    /// Whether the agent asked for mouse reports.
    #[must_use]
    pub fn mouse(&self) -> bool {
        TRACKING.iter().any(|n| self.is_set(*n))
    }

    fn was(&self, n: u16) -> bool {
        self.before.get(&n).copied().unwrap_or(false)
    }

    /// Sets or resets a mirrored mode; nothing for any other.
    pub fn mode(&mut self, n: u16, on: bool) -> Vec<u8> {
        if !self.mirrors(n) {
            return Vec::new();
        }
        let mut out = Vec::new();
        // The agent takes the mouse: Tiles' own reports go first, or a
        // terminal that keeps each mode apart would hold both.
        if on && TRACKING.contains(&n) {
            out.extend(self.own_mouse(false));
        }
        if on == self.was(n) {
            self.modes.remove(&n);
        } else {
            self.modes.insert(n, on);
        }
        // A cursor's blink goes back to the person's with its shape.
        self.blink |= n == 12;
        // While Tiles' own mouse asks focus reports the terminal sends them
        // either way: they are the agent's while it asked for them, and
        // Tiles' own, read and dropped, once it resets them.
        if n == 1004 && self.own_mouse && self.hover {
            self.own_focus = !on;
            return out;
        }
        // With Tiles' own reports on the agent has none, so a reset from it
        // has nothing of the agent's to undo.
        if self.own_mouse && !on && (n == 1006 || TRACKING.contains(&n)) {
            return out;
        }
        out.extend(private(n, on));
        out
    }

    /// Takes the mouse for Tiles' wheel scroll, or gives it back; nothing
    /// while the agent has it. The agent is never told.
    pub fn own_mouse(&mut self, want: bool) -> Vec<u8> {
        let want = want && !self.mouse();
        if want == self.own_mouse {
            return Vec::new();
        }
        self.own_mouse = want;
        let mut out = private(1000, want);
        if want && self.hover {
            // Motion only adds reports Tiles reads and drops: the person
            // gave plain drag up with 1000 already (ADR-100, ADR-173).
            out.extend(private(1003, true));
            self.own_motion = true;
            if !self.is_set(1004) {
                out.extend(private(1004, true));
                self.own_focus = true;
            }
        } else if !want {
            if std::mem::take(&mut self.own_motion) {
                out.extend(private(1003, false));
            }
            if std::mem::take(&mut self.own_focus) && !self.is_set(1004) {
                out.extend(private(1004, false));
            }
        }
        if want || !self.is_set(1006) {
            out.extend(private(1006, want));
        }
        out
    }

    /// Whether Tiles' own mouse asks pointer motion and focus reports too,
    /// for the hover bubble (ADR-173). Told before the mouse is first taken.
    pub fn hover(&mut self, on: bool) {
        self.hover = on;
    }

    /// Whether focus reports are Tiles' own: it set them with its mouse and
    /// the agent asked for none.
    #[must_use]
    pub fn owns_focus(&self) -> bool {
        self.own_focus && !self.is_set(1004)
    }

    /// Whether mouse reports are Tiles' own, not the agent's.
    #[must_use]
    pub fn owns_mouse(&self) -> bool {
        self.own_mouse
    }

    /// The keyboard flags in force.
    #[must_use]
    pub fn flags(&self) -> u16 {
        self.flags.last().copied().unwrap_or(self.base)
    }

    /// Pushes keyboard flags; `None` past the depth.
    pub fn push_flags(&mut self, flags: u16) -> Option<Vec<u8>> {
        if self.flags.len() >= MAX_DEPTH {
            return None;
        }
        let flags = flags & 31;
        self.flags.push(flags);
        Some(format!("\x1b[>{flags}u").into_bytes())
    }

    /// Pops `n` keyboard flags, never more than were pushed here, so the
    /// shell's own stay.
    pub fn pop_flags(&mut self, n: u16) -> Vec<u8> {
        let n = usize::from(n.max(1)).min(self.flags.len());
        if n == 0 {
            return Vec::new();
        }
        self.flags.truncate(self.flags.len() - n);
        format!("\x1b[<{n}u").into_bytes()
    }

    /// Sets (1), adds (2) or takes out (3) keyboard flags.
    pub fn set_flags(&mut self, flags: u16, how: u16) -> Vec<u8> {
        let flags = flags & 31;
        let how = how.clamp(1, 3);
        let slot = self.flags.last_mut().unwrap_or(&mut self.base);
        match how {
            2 => *slot |= flags,
            3 => *slot &= !flags,
            _ => *slot = flags,
        }
        format!("\x1b[={flags};{how}u").into_bytes()
    }

    /// Application or numeric keypad.
    pub fn keypad(&mut self, on: bool) -> Vec<u8> {
        self.keypad = on;
        vec![0x1b, if on { b'=' } else { b'>' }]
    }

    /// DECSTR's part of what is mirrored, as xterm has it: normal cursor
    /// keys, the cursor's own blink and shape, a numeric keypad and no
    /// `modifyOtherKeys`. Nothing for what is already so.
    pub fn soft_reset(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for n in [1, 12] {
            if self.is_set(n) {
                out.extend(self.mode(n, false));
            }
        }
        out.extend(self.plain_keys());
        out
    }

    /// The keypad, `modifyOtherKeys` and the cursor's shape and blink back
    /// to the person's.
    fn plain_keys(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.keypad {
            out.extend(self.keypad(false));
        }
        if std::mem::take(&mut self.other_keys) {
            out.extend_from_slice(b"\x1b[>4m");
        }
        let shaped = std::mem::take(&mut self.shape) != 0;
        if std::mem::take(&mut self.blink) || shaped {
            out.extend_from_slice(b"\x1b[0 q");
        }
        out
    }

    /// xterm's `modifyOtherKeys`, 0 to 3.
    pub fn other_keys(&mut self, n: u16) -> Vec<u8> {
        let n = n.min(3);
        self.other_keys = n != 0;
        format!("\x1b[>4;{n}m").into_bytes()
    }

    /// The cursor's shape, 0 to 6; 0 is the person's own.
    pub fn cursor_shape(&mut self, n: u16) -> Vec<u8> {
        let n = n.min(6);
        self.shape = n;
        format!("\x1b[{n} q").into_bytes()
    }

    /// The cursor's shape, blink and colour as the agent set them.
    #[must_use]
    pub fn cursor(&self) -> (CursorShape, bool, Option<(u8, u8, u8)>) {
        let shape = match self.shape {
            1 | 2 => CursorShape::Block,
            3 | 4 => CursorShape::Underline,
            5 | 6 => CursorShape::Bar,
            _ => CursorShape::Default,
        };
        (shape, self.shape % 2 == 1 || self.is_set(12), self.colour)
    }

    /// The cursor's colour.
    pub fn cursor_colour(&mut self, (r, g, b): (u8, u8, u8)) -> Vec<u8> {
        self.colour = Some((r, g, b));
        format!("\x1b]12;#{r:02x}{g:02x}{b:02x}\x1b\\").into_bytes()
    }

    /// The colour the agent gave the cursor, else the terminal's own.
    #[must_use]
    pub fn colour(&self) -> Option<(u8, u8, u8)> {
        self.colour.or(self.cursor_before)
    }

    /// The cursor's own colour, after the terminal's theme changed.
    pub fn cursor_was(&mut self, colour: Option<(u8, u8, u8)>) {
        self.cursor_before = colour;
    }

    /// Whether the agent gave the cursor a colour.
    #[must_use]
    pub fn coloured(&self) -> bool {
        self.colour.is_some()
    }

    /// Gives the cursor its own colour back.
    pub fn reset_cursor_colour(&mut self) -> Vec<u8> {
        self.colour = None;
        let mut out = Vec::new();
        // A terminal without `OSC 112` still ends on the colour it had.
        if let Some((r, g, b)) = self.cursor_before {
            out.extend(format!("\x1b]12;#{r:02x}{g:02x}{b:02x}\x1b\\").into_bytes());
        }
        out.extend_from_slice(b"\x1b]112\x1b\\");
        out
    }

    /// The pointer's shape, or its own for `""`; `None` for a name that is
    /// no shape.
    pub fn pointer(&mut self, shape: &str) -> Option<Vec<u8>> {
        let known = POINTERS.iter().find(|p| **p == shape);
        if known.is_none() && !shape.is_empty() {
            return None;
        }
        self.pointer = known.is_some();
        Some(format!("\x1b]22;{}\x1b\\", known.unwrap_or(&"")).into_bytes())
    }

    /// The agent's report of its own state (`OSC 7501`), written again from
    /// the parts that are known; `None` for anything else.
    pub fn state(&mut self, report: &str) -> Option<Vec<u8>> {
        let (mut state, mut app, mut kind, mut msg) = (None, None, None, None);
        for pair in report.split(':') {
            let (key, value) = pair.split_once('=')?;
            let slot = match key {
                "state" => &mut state,
                "app" => &mut app,
                "kind" => &mut kind,
                "msg" => &mut msg,
                // The protocol may grow; what it grows is left out.
                _ => continue,
            };
            if slot.replace(value).is_some() {
                return None;
            }
        }
        let state = STATES.iter().find(|s| Some(**s) == state)?;
        let mut out = format!("\x1b]7501;state={state}");
        if let Some(app) = app {
            let named = |b: u8| b.is_ascii_alphanumeric() || b"-_.+".contains(&b);
            if app.is_empty() || app.len() > 32 || !app.bytes().all(named) {
                return None;
            }
            let _ = write!(out, ":app={app}");
        }
        if let Some(kind) = kind {
            let kind = KINDS.iter().find(|k| **k == kind)?;
            let _ = write!(out, ":kind={kind}");
        }
        if let Some(msg) = msg {
            let text = String::from_utf8_lossy(&decode(msg.as_bytes())?).into_owned();
            let _ = write!(out, ":msg={}", b64::encode(clean(&text).as_bytes()));
        }
        out.push_str("\x1b\\");
        self.state = *state != "clear";
        Some(out.into_bytes())
    }

    /// Keeps the title on the terminal's stack; `None` past the depth.
    pub fn push_title(&mut self) -> Option<Vec<u8>> {
        if self.titles >= MAX_DEPTH {
            return None;
        }
        self.titles += 1;
        Some(b"\x1b[22;0t".to_vec())
    }

    /// Takes a title back; `None` when the agent kept none.
    pub fn pop_title(&mut self) -> Option<Vec<u8>> {
        self.titles = self.titles.checked_sub(1)?;
        Some(b"\x1b[23;0t".to_vec())
    }

    /// Undoes everything the agent set. Tiles' own screen and mouse stay.
    pub fn undo(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (n, _) in std::mem::take(&mut self.modes) {
            let was = self.was(n);
            out.extend(self.mode(n, was));
        }
        if !self.flags.is_empty() {
            out.extend(self.pop_flags(u16::MAX));
        }
        if self.base != 0 {
            out.extend(self.set_flags(0, 1));
        }
        out.extend(self.plain_keys());
        if self.colour.is_some() {
            out.extend(self.reset_cursor_colour());
        }
        if self.pointer {
            out.extend(self.pointer("").unwrap_or_default());
        }
        if self.state {
            out.extend(self.state("state=clear").unwrap_or_default());
        }
        while let Some(pop) = self.pop_title() {
            out.extend(pop);
        }
        out
    }

    /// Whether nothing is left to undo.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.modes.is_empty()
            && self.flags.is_empty()
            && self.base == 0
            && !(self.keypad || self.other_keys || self.blink)
            && !(self.pointer || self.state)
            && self.shape == 0
            && self.colour.is_none()
            && self.titles == 0
            && !self.own_mouse
    }
}

/// Takes the terminal's screen: title kept, the alternate screen, autowrap
/// off so a frame drawn for a size just left never scrolls it, cursor hidden.
#[must_use]
pub fn enter(facts: &Facts) -> Vec<u8> {
    let _ = facts;
    b"\x1b[22;0t\x1b[?1049h\x1b[?7l\x1b[?25l".to_vec()
}

/// Undoes the ledger. The caller writes the sink's `leave` after it, then
/// [`give_back`]: keyboard flags are kept per screen, so they are popped
/// before the screen is left. No update is ended: a frame is written whole,
/// and kitty logs an end with none open.
pub fn leave(ledger: &mut Ledger) -> Vec<u8> {
    let mut out = ledger.own_mouse(false);
    out.extend(ledger.undo());
    out.extend_from_slice(b"\x1b[m");
    out
}

/// Gives the terminal's own screen back; the last bytes but the tail's and,
/// from `Pipe::leave`, the end of its update.
#[must_use]
pub fn give_back() -> &'static [u8] {
    b"\x1b[?25h\x1b[?7h\x1b[23;0t\x1b[?1049l"
}

/// Takes the mouse's clicks and wheel for Tiles' own scroll, or lets go.
/// [`Ledger::own_mouse`] does it with the agent's own modes in view.
#[must_use]
pub fn own_mouse(on: bool) -> &'static [u8] {
    if on {
        b"\x1b[?1000h\x1b[?1006h"
    } else {
        b"\x1b[?1000l\x1b[?1006l"
    }
}

/// What the guard writes when Tiles was killed with no chance to
/// [`leave`]: every mode off, flags popped, the cursor and its own shape and
/// colour back, the screen given back.
pub const RESTORE: &[u8] = b"\x1b[?2026l\x1b[?9l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1004l\x1b[?1005l\x1b[?1006l\x1b[?1016l\x1b[?1007h\x1b[?2004l\x1b[?2031l\x1b[?1l\x1b[?12l\x1b>\x1b[<16u\x1b[=0;1u\x1b[>4m\x1b[0 q\x1b]112\x1b\\\x1b]22;\x1b\\\x1b]7501;state=clear\x1b\\\x1b[m\x1b[?25h\x1b[?7h\x1b[23;0t\x1b[?1049l";

/// After [`RESTORE`], on a terminal that had alternate scroll off.
pub const SCROLL_OFF: &[u8] = b"\x1b[?1007l";

/// A private mode's set or reset.
fn private(n: u16, on: bool) -> Vec<u8> {
    format!("\x1b[?{n}{}", if on { 'h' } else { 'l' }).into_bytes()
}

/// A title, `which` being `OSC` 0, 1 or 2.
#[must_use]
pub fn title(which: u8, text: &str) -> Vec<u8> {
    format!("\x1b]{};{}\x1b\\", which.min(2), clean(text)).into_bytes()
}

/// An `OSC 9` notification; `None` for a numbered form, which is `ConEmu`'s
/// progress and not a notification. Read after cleaning, so a stripped
/// character cannot hide the number.
#[must_use]
pub fn note(text: &str) -> Option<Vec<u8>> {
    let text = clean(text);
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = digits > 0 && text.as_bytes().get(digits).is_none_or(|b| *b == b';');
    if numbered || text.is_empty() {
        return None;
    }
    Some(format!("\x1b]9;{text}\x1b\\").into_bytes())
}

/// An `OSC 777;notify` notification.
#[must_use]
pub fn note_titled(title: &str, body: &str) -> Vec<u8> {
    // The title ends at the first `;`, so one that came from cleaning
    // cannot start a third part.
    let title = clean(title).replace(';', ",");
    let room = MAX_TITLE.saturating_sub(title.len());
    let body = cut(clean(body), room);
    format!("\x1b]777;notify;{title};{body}\x1b\\").into_bytes()
}

/// A kitty `OSC 99` notification, from its parts. Only the keys that show
/// text are kept: a report, a close event or a query would have the terminal
/// type the agent's own id back as input.
#[must_use]
pub fn note_kitty(meta: &str, payload: &str) -> Option<Vec<u8>> {
    let mut out = String::new();
    let mut base64 = false;
    for pair in meta.split(':').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=')?;
        match (key, value) {
            ("i", id) => {
                let ok = |b: u8| b.is_ascii_alphanumeric() || b"-_+.".contains(&b);
                if id.is_empty() || id.len() > MAX_NOTE_ID || !id.bytes().all(ok) {
                    return None;
                }
                let _ = write!(out, "i={id}:");
            }
            ("e", "0" | "1") => base64 = value == "1",
            ("d", "0" | "1")
            | ("u", "0" | "1" | "2")
            | ("p", "title" | "body")
            | ("o", "always" | "unfocused" | "invisible") => {
                let _ = write!(out, "{key}={value}:");
            }
            ("p", _) => return None,
            _ => {}
        }
    }
    let text = if base64 {
        String::from_utf8_lossy(&decode(payload.as_bytes())?).into_owned()
    } else {
        payload.to_string()
    };
    let meta = out.trim_end_matches(':');
    Some(format!("\x1b]99;{meta};{}\x1b\\", clean(&text)).into_bytes())
}

/// The answer to a notification query: what [`note_kitty`] passes on.
/// `version` is the terminal's own name; only kitty and foot show `OSC 99`.
#[must_use]
pub fn note_answer(meta: &str, version: &str) -> Option<Vec<u8>> {
    let version = version.to_ascii_lowercase();
    let shows = version.starts_with("kitty") || version.starts_with("foot");
    (shows && meta == NOTE_QUERY).then(|| {
        format!("\x1b]99;{NOTE_QUERY};p=title,body:u=0,1,2:o=always,unfocused,invisible\x1b\\")
            .into_bytes()
    })
}

/// The answer to a program status query, for a terminal known to read the
/// reports; `version` is its own name.
#[must_use]
pub fn state_answer(query: &str, version: &str) -> Option<Vec<u8>> {
    let version = version.to_ascii_lowercase();
    let reads = version.starts_with("rex ") || version.starts_with("rex(");
    (reads && query == "?").then(|| b"\x1b]7501;?\x1b\\".to_vec())
}

/// What asks the terminal for its colours again: the three it draws with
/// (`cursor` left out while the agent's own is on it) and `palette`'s. The
/// status query is last: every terminal answers it, and answers in order.
#[must_use]
pub fn ask_colours(cursor: bool, palette: impl Iterator<Item = u8>) -> Vec<u8> {
    let mut out = String::from("\x1b]10;?\x1b\\\x1b]11;?\x1b\\");
    if cursor {
        out.push_str("\x1b]12;?\x1b\\");
    }
    for n in palette {
        let _ = write!(out, "\x1b]4;{n};?\x1b\\");
    }
    out.push_str("\x1b[5n");
    out.into_bytes()
}

/// A clipboard write, selector `c`, encoded again from `text`.
#[must_use]
pub fn clipboard(text: &[u8]) -> Option<Vec<u8>> {
    if text.is_empty() || text.len() > MAX_CLIPBOARD {
        return None;
    }
    Some(format!("\x1b]52;c;{}\x1b\\", b64::encode(text)).into_bytes())
}

/// Text as one printable run of at most [`MAX_TITLE`] bytes.
fn clean(text: &str) -> String {
    cut(sanitize::run(text, MAX_TITLE), MAX_TITLE)
}

fn cut(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

/// Base64, padding optional; `None` for any other byte.
#[must_use]
pub fn decode(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in data.iter().take_while(|b| **b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = ((acc << 6) | u32::from(v)) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or(0));
        }
    }
    Some(out)
}
