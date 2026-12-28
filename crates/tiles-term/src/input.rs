//! What the terminal sends `tiles pane` while the pane owns the screen
//! (ADR-063): SGR mouse reports (modes 1003 and 1006, in pixels under mode
//! 1016), focus reports (mode 1004), keys, typed text as UTF-8, text pasted
//! between the bracketed paste markers (mode 2004), and the replies to the
//! pane's start-up probe.
//!
//! The parser is total: it reads any byte sequence one byte at a time,
//! returns an [`Event`] for what it recognises and drops the rest, keeps at
//! most [`MAX_PARAMS`] bytes of one sequence and [`MAX_PASTE`] of one paste,
//! and never panics. Feeding the same bytes in any split gives the same
//! events. `fuzz/fuzz_targets/pane_input.rs` holds it to that.
//!
//! Typed text is read whole: every character outside ASCII comes as the
//! [`Key::Char`] its UTF-8 bytes spell, and bytes that spell none come as
//! U+FFFD, one for each run a decoder would replace, never as nothing.
//!
//! A paste is one [`Event::Paste`] and never a key: from its start marker
//! to its end marker every byte is the paste's, Control-C and escape
//! sequences included, so pasted text cannot close the pane or act on it.
//!
//! A lone ESC is the Escape key only once nothing follows it, which bytes
//! alone cannot say: the reader calls [`Parser::quiet`] when the terminal
//! has sent nothing more for a moment. An ESC followed by a report the
//! terminal sends (a mouse or focus report, a reply), which never carries
//! Alt as an ESC before it, is the Escape key too, read before the report.
//! A `[` that comes after that silence still begins a sequence: a slow
//! link can hold the rest of an arrow, a report or a paste's start marker
//! back for longer than the reader waits, and read as typed text it would
//! act as keys.
//!
//! An ESC and `]`, `P` or `_` begin a string (OSC, DCS, APC) only when the
//! byte after them is how a string the terminal sends goes on
//! ([`Parser::waits`]). Before any other byte, and when the terminal sends
//! nothing after them for a moment, they are that character typed with Alt
//! held, dropped as any such character is, and what follows is read. An
//! ESC and `^` or `X` are always that: no terminal sends a PM or an SOS
//! string.

/// Most parameter and intermediate bytes one control sequence keeps; a
/// longer one is read to its end and dropped.
pub const MAX_PARAMS: usize = 32;

/// Most bytes of a string sequence (OSC, DCS, APC) before the parser stops
/// waiting for its end and reads keys again.
pub const MAX_STRING: usize = 1 << 16;

/// Most bytes of one paste the parser keeps. A longer paste is read to its
/// end marker all the same, and what is past this is dropped.
pub const MAX_PASTE: usize = 1 << 16;

/// What begins a paste under mode 2004.
const PASTE_START: &[u8] = b"200";

/// What ends a paste under mode 2004.
const PASTE_END: &[u8] = b"\x1b[201~";

/// One thing the terminal said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A mouse report.
    Mouse(Mouse),
    /// A key.
    Key(Key),
    /// Text pasted into the pane, whole (mode 2004).
    Paste(Paste),
    /// The reply to the pixel mouse query (`CSI ? 1016 $ p`): whether the
    /// terminal knows mode 1016.
    PixelMouse(bool),
    /// One cell's size in pixels, from `CSI 16 t`.
    CellSize {
        /// Width.
        width: u16,
        /// Height.
        height: u16,
    },
    /// The pane got the keyboard, or lost it (mode 1004).
    Focus(bool),
    /// The device attributes reply, which ends the start-up probe.
    DeviceAttributes,
}

/// A mouse report, at a 0-based position: pixels when mode 1016 is on,
/// cells otherwise. The parser cannot tell which; the pane knows what it
/// turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    /// What happened.
    pub kind: MouseKind,
    /// Column or pixel from the left.
    pub x: u32,
    /// Row or pixel from the top.
    pub y: u32,
}

/// Text the terminal pasted between the bracketed paste markers (mode
/// 2004). None of it is a key, whatever bytes it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paste {
    /// The pasted bytes as the terminal sent them, [`MAX_PASTE`] at most.
    pub bytes: Vec<u8>,
    /// The paste was longer, and what was past [`MAX_PASTE`] is dropped.
    pub cut: bool,
}

/// What a mouse report says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseKind {
    /// The pointer moved. `held` is the button held as it did (0 left, 1
    /// middle, 2 right), which makes it a drag; `None` is a hover.
    Move {
        /// The button held down, if one is.
        held: Option<u8>,
    },
    /// A button went down: 0 left, 1 middle, 2 right.
    Press(u8),
    /// A button came up.
    Release(u8),
    /// The wheel turned up.
    ScrollUp,
    /// The wheel turned down.
    ScrollDown,
}

/// A key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A typed character: printable ASCII, or any character outside ASCII
    /// that is no control, read from its UTF-8 bytes. U+FFFD stands for
    /// bytes that spell no character.
    Char(char),
    /// Control-C, which raw mode delivers as a byte instead of a signal.
    Interrupt,
    /// Control-D.
    EndOfInput,
    /// Enter, as a carriage return or a line feed.
    Enter,
    /// Tab.
    Tab,
    /// Backspace, as DEL or as Control-H.
    Backspace,
    /// Escape: a lone ESC with nothing after it ([`Parser::quiet`]), or
    /// with a report the terminal sends after it.
    Escape,
    /// The up arrow.
    Up,
    /// The down arrow.
    Down,
    /// The left arrow.
    Left,
    /// The right arrow.
    Right,
    /// Page up.
    PageUp,
    /// Page down.
    PageDown,
    /// Home.
    Home,
    /// End.
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    /// After an ESC that [`Parser::quiet`] read as the Escape key: a `[`
    /// is still the rest of a sequence whose ESC came long before it, and
    /// any other byte is read as it is from [`State::Ground`].
    Late,
    /// After an ESC that began nothing yet; `owed` when an ESC came before
    /// it, which is the Escape key if a report follows.
    Escape {
        owed: bool,
    },
    /// Inside a control sequence; `owed` as for [`State::Escape`].
    Csi {
        owed: bool,
    },
    Ss3,
    /// After an ESC and `kind`, one of `]`, `P` and `_`: the start of a
    /// string if a string's first byte follows ([`opens`]), and that
    /// character typed with Alt held if anything else does, or nothing.
    Opening {
        kind: u8,
    },
    /// Inside an OSC, DCS or APC string; `escape` when the last byte was
    /// ESC, which a `\` makes the string's end.
    Text {
        escape: bool,
        seen: usize,
    },
    /// Inside a character of more than one byte: `left` bytes of it still
    /// to come, the next one from `low` to `high`, and `code` what the
    /// bytes so far spell. `alt` when an ESC came before it, which makes
    /// it a character typed with Alt held: read to its end and dropped.
    Utf8 {
        left: u8,
        low: u8,
        high: u8,
        code: u32,
        alt: bool,
    },
    /// Inside a paste, with the first `end` bytes of [`PASTE_END`] read.
    Paste {
        end: usize,
    },
}

/// The pane's input parser.
#[derive(Debug, Clone)]
pub struct Parser {
    state: State,
    params: [u8; MAX_PARAMS],
    len: usize,
    overflow: bool,
    /// The paste being read, and whether it lost bytes past [`MAX_PASTE`].
    paste: Vec<u8>,
    cut: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    /// A parser at the start of input.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            params: [0; MAX_PARAMS],
            len: 0,
            overflow: false,
            paste: Vec::new(),
            cut: false,
        }
    }

    /// Reads `bytes` and appends the events they complete to `out`. A
    /// sequence, a character or a paste cut between two calls finishes in
    /// the second.
    pub fn feed(&mut self, bytes: &[u8], out: &mut Vec<Event>) {
        for &b in bytes {
            self.step(b, out);
        }
    }

    /// Whether the last byte read was an ESC that began nothing yet: the
    /// Escape key if the terminal sends nothing after it, the start of a
    /// sequence or a character typed with Alt held if it does.
    #[must_use]
    pub fn escape_waits(&self) -> bool {
        matches!(self.state, State::Escape { .. })
    }

    /// Whether what was read last is told from something else only by
    /// the terminal sending nothing after it: an ESC that
    /// [`Parser::escape_waits`], or an ESC and `]`, `P` or `_` that began
    /// no string yet. The reader calls [`Parser::quiet`] once nothing has
    /// come for a moment.
    #[must_use]
    pub fn waits(&self) -> bool {
        matches!(self.state, State::Escape { .. } | State::Opening { .. })
    }

    /// The terminal sent nothing more for a moment. An ESC that
    /// [`Parser::escape_waits`] is the Escape key, and a `[` after it still
    /// begins a sequence. An ESC and `]`, `P` or `_` with nothing after
    /// them were that character typed with Alt held, and say nothing: a
    /// string the terminal sends comes with its body. Anything else cut
    /// short goes on waiting for its end.
    pub fn quiet(&mut self, out: &mut Vec<Event>) {
        match self.state {
            State::Escape { .. } => {
                self.state = State::Late;
                out.push(Event::Key(Key::Escape));
            }
            State::Opening { .. } => self.state = State::Ground,
            _ => {}
        }
    }

    /// [`Parser::feed`] into a new list.
    #[must_use]
    pub fn parse(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut out = Vec::new();
        self.feed(bytes, &mut out);
        out
    }

    fn start_sequence(&mut self, state: State) {
        self.state = state;
        self.len = 0;
        self.overflow = false;
    }

    fn step(&mut self, b: u8, out: &mut Vec<Event>) {
        // Every byte of a paste is the paste's: no key, Control-C included.
        if let State::Paste { end } = self.state {
            self.pasted(b, end, out);
            return;
        }
        if let State::Utf8 {
            left,
            low,
            high,
            code,
            alt,
        } = self.state
        {
            if (low..=high).contains(&b) {
                let code = (code << 6) | u32::from(b & 0x3f);
                if left > 1 {
                    self.state = State::Utf8 {
                        left: left - 1,
                        low: 0x80,
                        high: 0xbf,
                        code,
                        alt,
                    };
                } else {
                    self.state = State::Ground;
                    let c = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
                    if !alt {
                        text(c, out);
                    }
                }
                return;
            }
            // The character was cut short: U+FFFD stands for what came of
            // it, and this byte is read as any other.
            self.state = State::Ground;
            if !alt {
                text(char::REPLACEMENT_CHARACTER, out);
            }
        }
        // Control-C always reaches the pane outside a paste, whatever the
        // parser was reading, so a stream that never ends a sequence cannot
        // keep the user from leaving.
        if b == 0x03 {
            self.state = State::Ground;
            out.push(Event::Key(Key::Interrupt));
            return;
        }
        match self.state {
            // The rest of a sequence whose ESC came a silence before it.
            State::Late if b == b'[' => self.start_sequence(State::Csi { owed: false }),
            State::Escape { owed } => self.escaped(b, owed, out),
            State::Csi { owed } => self.csi(b, owed, out),
            State::Ss3 => self.ss3(b, out),
            State::Opening { kind } if opens(kind, b) => {
                self.state = State::Text {
                    escape: false,
                    seen: 1,
                };
            }
            // With no sequence open the byte is read as it is. So it is
            // after an ESC long past, and after an ESC and a `]`, `P` or
            // `_` that no string followed: that was a character typed with
            // Alt held, and is dropped.
            State::Ground | State::Late | State::Opening { .. } => self.ground(b, out),
            State::Text { escape, seen } => {
                self.state = match b {
                    b'\\' if escape => State::Ground,
                    0x07 | 0x18 | 0x1a => State::Ground,
                    _ if seen >= MAX_STRING => State::Ground,
                    _ => State::Text {
                        escape: b == 0x1b,
                        seen: seen + 1,
                    },
                };
            }
            // Both were read above.
            State::Utf8 { .. } | State::Paste { .. } => {}
        }
    }

    /// The byte after an ESC that began nothing yet.
    fn escaped(&mut self, b: u8, owed: bool, out: &mut Vec<Event>) {
        match b {
            b'[' => self.start_sequence(State::Csi { owed }),
            b'O' => self.start_sequence(State::Ss3),
            b']' | b'P' | b'_' => self.state = State::Opening { kind: b },
            0x1b => self.state = State::Escape { owed: true },
            // A character typed with Alt held, which the pane has no use
            // for: dropped whole, as an ASCII one is. `^` and `X` are
            // among them, since no terminal sends a PM or an SOS string.
            0x80..=0xff => self.lead(b, true, out),
            _ => self.state = State::Ground,
        }
    }

    /// The byte after `ESC O`, which names a key in application mode.
    fn ss3(&mut self, b: u8, out: &mut Vec<Event>) {
        self.state = State::Ground;
        let key = match b {
            b'A' => Key::Up,
            b'B' => Key::Down,
            b'C' => Key::Right,
            b'D' => Key::Left,
            b'H' => Key::Home,
            b'F' => Key::End,
            0x1b => {
                self.state = State::Escape { owed: false };
                return;
            }
            // No key ends in a byte outside ASCII: it is text.
            0x80..=0xff => return self.lead(b, false, out),
            _ => return,
        };
        out.push(Event::Key(key));
    }

    /// A byte read with no sequence open.
    fn ground(&mut self, b: u8, out: &mut Vec<Event>) {
        self.state = State::Ground;
        let key = match b {
            0x1b => {
                self.state = State::Escape { owed: false };
                return;
            }
            0x04 => Key::EndOfInput,
            0x09 => Key::Tab,
            0x0a | 0x0d => Key::Enter,
            0x08 | 0x7f => Key::Backspace,
            0x20..=0x7e => Key::Char(char::from(b)),
            0x80..=0xff => return self.lead(b, false, out),
            _ => return,
        };
        out.push(Event::Key(key));
    }

    /// Reads `b`, a byte outside ASCII, as the first of a character: how
    /// many bytes follow it and what the next may be, as UTF-8 has it
    /// (no overlong form, no surrogate, nothing past U+10FFFF). A byte no
    /// character begins with is U+FFFD by itself. With `alt` the character
    /// is read and dropped.
    fn lead(&mut self, b: u8, alt: bool, out: &mut Vec<Event>) {
        let (left, low, high) = match b {
            0xc2..=0xdf => (1, 0x80, 0xbf),
            0xe0 => (2, 0xa0, 0xbf),
            0xe1..=0xec | 0xee | 0xef => (2, 0x80, 0xbf),
            0xed => (2, 0x80, 0x9f),
            0xf0 => (3, 0x90, 0xbf),
            0xf1..=0xf3 => (3, 0x80, 0xbf),
            0xf4 => (3, 0x80, 0x8f),
            _ => {
                self.state = State::Ground;
                if !alt {
                    text(char::REPLACEMENT_CHARACTER, out);
                }
                return;
            }
        };
        self.state = State::Utf8 {
            left,
            low,
            high,
            code: u32::from(b & (0xff >> (left + 2))),
            alt,
        };
    }

    /// One byte of a paste: the paste ends at [`PASTE_END`], and every
    /// other byte is kept while there is room.
    fn pasted(&mut self, b: u8, end: usize, out: &mut Vec<Event>) {
        if PASTE_END.get(end) == Some(&b) {
            if end + 1 < PASTE_END.len() {
                self.state = State::Paste { end: end + 1 };
                return;
            }
            self.state = State::Ground;
            out.push(Event::Paste(Paste {
                bytes: std::mem::take(&mut self.paste),
                cut: self.cut,
            }));
            return;
        }
        // Not the end marker after all: what matched it is pasted text.
        // Only its first byte is an ESC, so only an ESC can begin it anew.
        self.keep(&PASTE_END[..end.min(PASTE_END.len())]);
        if b == 0x1b {
            self.state = State::Paste { end: 1 };
        } else {
            self.keep(&[b]);
            self.state = State::Paste { end: 0 };
        }
    }

    fn keep(&mut self, bytes: &[u8]) {
        let room = MAX_PASTE.saturating_sub(self.paste.len());
        let kept = bytes.len().min(room);
        self.paste.extend_from_slice(&bytes[..kept]);
        self.cut |= kept < bytes.len();
    }

    fn csi(&mut self, b: u8, owed: bool, out: &mut Vec<Event>) {
        match b {
            0x20..=0x3f => {
                if self.len < MAX_PARAMS {
                    self.params[self.len] = b;
                    self.len += 1;
                } else {
                    self.overflow = true;
                }
            }
            0x40..=0x7e => {
                self.state = State::Ground;
                if self.overflow {
                    return;
                }
                let params = &self.params[..self.len.min(MAX_PARAMS)];
                if b == b'~' && params == PASTE_START {
                    self.cut = false;
                    self.state = State::Paste { end: 0 };
                } else {
                    let event = interpret(params, b);
                    let report = sgr_report(params, b)
                        || event.as_ref().is_some_and(|e| !matches!(e, Event::Key(_)));
                    if owed && report {
                        out.push(Event::Key(Key::Escape));
                    }
                    out.extend(event);
                }
            }
            0x1b => self.state = State::Escape { owed: false },
            0x18 | 0x1a => self.state = State::Ground,
            // A byte outside ASCII ends the sequence, which is dropped,
            // and is itself text.
            0x80..=0xff => self.lead(b, false, out),
            // Other C0 controls inside a sequence are executed by a
            // terminal and leave the sequence going; the pane drops them.
            _ => {}
        }
    }
}

/// Whether `b` is how a string the terminal sends goes on after ESC and
/// `kind`. An OSC is numbered, so a digit follows `]`. A DCS reply (a
/// setting's, a capability's, the terminal's version) has a parameter or
/// an intermediate byte before its final one, so one of those follows
/// `P`. The one APC a terminal sends is the kitty graphics reply, so `G`
/// follows `_`.
fn opens(kind: u8, b: u8) -> bool {
    match kind {
        b']' => b.is_ascii_digit(),
        b'P' => matches!(b, 0x20..=0x3f),
        _ => b == b'G',
    }
}

/// `c` as typed text, unless it is a control (the C1 controls, which
/// UTF-8 spells in two bytes).
fn text(c: char, out: &mut Vec<Event>) {
    if !c.is_control() {
        out.push(Event::Key(Key::Char(c)));
    }
}

/// Up to `N` numbers separated by `;`, each at most `u32::MAX`; `None`
/// for any other byte, an empty or overlong number, or more than `N`.
fn numbers<const N: usize>(bytes: &[u8]) -> Option<([u32; N], usize)> {
    let mut out = [0u32; N];
    let mut count = 0;
    for part in bytes.split(|&b| b == b';') {
        if count == N || part.is_empty() {
            return None;
        }
        let mut n: u32 = 0;
        for &d in part {
            if !d.is_ascii_digit() {
                return None;
            }
            n = n.checked_mul(10)?.checked_add(u32::from(d - b'0'))?;
        }
        out[count] = n;
        count += 1;
    }
    Some((out, count))
}

fn interpret(params: &[u8], last: u8) -> Option<Event> {
    match (params.first(), last) {
        (Some(b'<'), b'M' | b'm') => mouse(&params[1..], last == b'm'),
        (Some(b'?'), b'y') => {
            let body = params[1..].strip_suffix(b"$")?;
            let (n, 2) = numbers::<2>(body)? else {
                return None;
            };
            (n[0] == 1016).then_some(Event::PixelMouse(matches!(n[1], 1..=3)))
        }
        (Some(b'?'), b'c') => Some(Event::DeviceAttributes),
        (_, b't') => {
            let (n, 3) = numbers::<3>(params)? else {
                return None;
            };
            let (height, width) = (u16::try_from(n[1]).ok()?, u16::try_from(n[2]).ok()?);
            (n[0] == 6 && height > 0 && width > 0).then_some(Event::CellSize { width, height })
        }
        (None, b'I') => Some(Event::Focus(true)),
        (None, b'O') => Some(Event::Focus(false)),
        (None, b'A') => Some(Event::Key(Key::Up)),
        (None, b'B') => Some(Event::Key(Key::Down)),
        (None, b'C') => Some(Event::Key(Key::Right)),
        (None, b'D') => Some(Event::Key(Key::Left)),
        (None, b'H') => Some(Event::Key(Key::Home)),
        (None, b'F') => Some(Event::Key(Key::End)),
        (Some(_), b'~') => match numbers::<1>(params)? {
            ([1 | 7], 1) => Some(Event::Key(Key::Home)),
            ([4 | 8], 1) => Some(Event::Key(Key::End)),
            ([5], 1) => Some(Event::Key(Key::PageUp)),
            ([6], 1) => Some(Event::Key(Key::PageDown)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `params` and `last` are a well-formed SGR mouse report, kept by
/// the pane or not.
fn sgr_report(params: &[u8], last: u8) -> bool {
    matches!(last, b'M' | b'm')
        && params.split_first().is_some_and(|(&first, rest)| {
            first == b'<' && matches!(numbers::<3>(rest), Some((_, 3)))
        })
}

/// An SGR mouse report's `Cb ; Cx ; Cy`, ended by `M` or (`release`) `m`.
fn mouse(params: &[u8], release: bool) -> Option<Event> {
    let (n, 3) = numbers::<3>(params)? else {
        return None;
    };
    let (code, x, y) = (n[0], n[1].saturating_sub(1), n[2].saturating_sub(1));
    // Buttons 8 to 11 (code 128 and over) are extra buttons the pane does
    // not use.
    if code >= 128 {
        return None;
    }
    let button = u8::try_from(code & 3).ok()?;
    let kind = if code & 64 != 0 {
        match button {
            0 => MouseKind::ScrollUp,
            1 => MouseKind::ScrollDown,
            _ => return None,
        }
    } else if code & 32 != 0 {
        // Motion: button 3 is no button, a hover.
        MouseKind::Move {
            held: (button < 3).then_some(button),
        }
    } else if button == 3 {
        // No button: a plain motion report under the X10 encoding.
        MouseKind::Move { held: None }
    } else if release {
        MouseKind::Release(button)
    } else {
        MouseKind::Press(button)
    };
    Some(Event::Mouse(Mouse { kind, x, y }))
}

#[cfg(test)]
mod tests {
    use super::{Event, Key, MAX_PARAMS, MAX_PASTE, MAX_STRING, Mouse, MouseKind, Parser, Paste};

    fn parse(bytes: &[u8]) -> Vec<Event> {
        Parser::new().parse(bytes)
    }

    fn mouse(kind: MouseKind, x: u32, y: u32) -> Event {
        Event::Mouse(Mouse { kind, x, y })
    }

    const HOVER: MouseKind = MouseKind::Move { held: None };

    fn keys(keys: &[Key]) -> Vec<Event> {
        keys.iter().copied().map(Event::Key).collect()
    }

    fn typed(text: &str) -> Vec<Event> {
        text.chars().map(|c| Event::Key(Key::Char(c))).collect()
    }

    fn paste(bytes: &[u8]) -> Event {
        Event::Paste(Paste {
            bytes: bytes.to_vec(),
            cut: false,
        })
    }

    /// `bytes` read whole, cut in two at every place, and a byte at a time
    /// must all give `want`.
    fn reads(bytes: &[u8], want: &[Event]) {
        assert_eq!(parse(bytes), want, "{bytes:?}");
        for cut in 0..=bytes.len() {
            let mut p = Parser::new();
            let mut got = p.parse(&bytes[..cut]);
            got.extend(p.parse(&bytes[cut..]));
            assert_eq!(got, want, "{bytes:?} cut at {cut}");
        }
        let mut p = Parser::new();
        let mut got = Vec::new();
        for b in bytes {
            p.feed(std::slice::from_ref(b), &mut got);
        }
        assert_eq!(got, want, "{bytes:?} a byte at a time");
    }

    #[test]
    fn sgr_reports_name_the_button_and_a_zero_based_place() {
        assert_eq!(
            parse(b"\x1b[<35;10;4M\x1b[<0;1;1M\x1b[<0;1;1m\x1b[<2;5;6M"),
            [
                mouse(HOVER, 9, 3),
                mouse(MouseKind::Press(0), 0, 0),
                mouse(MouseKind::Release(0), 0, 0),
                mouse(MouseKind::Press(2), 4, 5),
            ]
        );
        assert_eq!(
            parse(b"\x1b[<64;3;3M\x1b[<65;3;3M\x1b[<66;3;3M\x1b[<32;800;600M"),
            [
                mouse(MouseKind::ScrollUp, 2, 2),
                mouse(MouseKind::ScrollDown, 2, 2),
                mouse(MouseKind::Move { held: Some(0) }, 799, 599),
            ]
        );
    }

    #[test]
    fn motion_names_the_button_held_and_a_hover_names_none() {
        let drag = |b| MouseKind::Move { held: Some(b) };
        assert_eq!(
            parse(b"\x1b[<32;5;6M\x1b[<33;5;6M\x1b[<34;5;6M\x1b[<35;5;6M\x1b[<3;5;6M"),
            [
                mouse(drag(0), 4, 5),
                mouse(drag(1), 4, 5),
                mouse(drag(2), 4, 5),
                mouse(HOVER, 4, 5),
                mouse(HOVER, 4, 5),
            ]
        );
        // Shift (4), Alt (8) and Control (16) held change neither.
        assert_eq!(
            parse(b"\x1b[<36;1;1M\x1b[<41;1;1M\x1b[<50;1;1M\x1b[<63;1;1M"),
            [
                mouse(drag(0), 0, 0),
                mouse(drag(1), 0, 0),
                mouse(drag(2), 0, 0),
                mouse(HOVER, 0, 0),
            ]
        );
        // A drag from a press to its release, each button's own.
        assert_eq!(
            parse(b"\x1b[<2;1;1M\x1b[<34;2;1M\x1b[<2;2;1m\x1b[<1;2;1M\x1b[<1;2;1m"),
            [
                mouse(MouseKind::Press(2), 0, 0),
                mouse(drag(2), 1, 0),
                mouse(MouseKind::Release(2), 1, 0),
                mouse(MouseKind::Press(1), 1, 0),
                mouse(MouseKind::Release(1), 1, 0),
            ]
        );
    }

    #[test]
    fn a_report_cut_anywhere_reads_the_same() {
        let whole = b"x\x1b[<35;1200;700M\x1b[?1016;1$y\x1b]11;rgb:0/0/0\x1b\\q";
        let expected = parse(whole);
        assert_eq!(expected.len(), 4);
        reads(whole, &expected);
        let whole =
            "\x1b[<34;7;8M\r\t\x7f\x1b[D\x1bOCn\u{e9}\u{20ac}\u{1f600}\x1b[200~q\u{e9}\x1b[201~q";
        let expected = parse(whole.as_bytes());
        assert_eq!(expected.len(), 12, "{expected:?}");
        reads(whole.as_bytes(), &expected);
    }

    #[test]
    fn probe_replies_are_read() {
        assert_eq!(
            parse(b"\x1b[?1016;2$y\x1b[?1016;0$y\x1b[6;32;16t\x1b[?62;22c"),
            [
                Event::PixelMouse(true),
                Event::PixelMouse(false),
                Event::CellSize {
                    width: 16,
                    height: 32
                },
                Event::DeviceAttributes,
            ]
        );
        // Another mode's reply, a zero cell and a window size say nothing.
        assert_eq!(parse(b"\x1b[?2026;2$y\x1b[6;0;16t\x1b[4;900;1600t"), []);
    }

    #[test]
    fn focus_reports_are_read_and_nothing_like_them() {
        assert_eq!(
            parse(b"\x1b[I\x1b[O"),
            [Event::Focus(true), Event::Focus(false)]
        );
        // Tabs forward by a count, a function key and text are none.
        assert_eq!(parse(b"\x1b[1I\x1b[?1004;1O\x1bOI"), []);
    }

    #[test]
    fn keys_are_read_and_other_bytes_dropped() {
        assert_eq!(
            parse(b"q\x03\x04\x1b[A\x1bOB\x1b[5~\x1b[6~\x00\x01\x1f"),
            keys(&[
                Key::Char('q'),
                Key::Interrupt,
                Key::EndOfInput,
                Key::Up,
                Key::Down,
                Key::PageUp,
                Key::PageDown,
            ])
        );
        // Home and End as xterm sends them, in cursor and application
        // mode, and as the VT220 and rxvt codes.
        assert_eq!(
            parse(b"\x1b[H\x1bOH\x1b[1~\x1b[7~\x1b[F\x1bOF\x1b[4~\x1b[8~\x1b[2~"),
            [
                Event::Key(Key::Home),
                Event::Key(Key::Home),
                Event::Key(Key::Home),
                Event::Key(Key::Home),
                Event::Key(Key::End),
                Event::Key(Key::End),
                Event::Key(Key::End),
                Event::Key(Key::End),
            ]
        );
    }

    #[test]
    fn the_keys_that_edit_a_line_are_read() {
        // Enter as a carriage return and as a line feed, Tab, Backspace as
        // DEL and as Control-H, and the arrows in cursor and application
        // mode.
        reads(
            b"\r\n\t\x7f\x08\x1b[D\x1b[C\x1bOD\x1bOC",
            &keys(&[
                Key::Enter,
                Key::Enter,
                Key::Tab,
                Key::Backspace,
                Key::Backspace,
                Key::Left,
                Key::Right,
                Key::Left,
                Key::Right,
            ]),
        );
        // An arrow with a modifier is not the arrow, as for Up and Down.
        assert_eq!(parse(b"\x1b[1;5D\x1b[1;2C\x1b[1;5A"), []);
    }

    #[test]
    fn a_lone_esc_is_escape_once_the_terminal_is_quiet() {
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b");
        assert_eq!(out, []);
        assert!(p.escape_waits() && p.waits());
        p.quiet(&mut out);
        assert_eq!(out, keys(&[Key::Escape]));
        assert!(!p.escape_waits() && !p.waits());
        // A second silence says nothing more.
        p.quiet(&mut out);
        assert_eq!(out, keys(&[Key::Escape]));
        // The key after it is itself again.
        assert_eq!(p.parse(b"q"), keys(&[Key::Char('q')]));
        // Quiet with no ESC waiting says nothing, and ends nothing cut
        // short: a report, a string, a character and a paste go on.
        for (cut, rest, want) in [
            (
                &b"\x1b[<0;1"[..],
                &b";1M"[..],
                mouse(MouseKind::Press(0), 0, 0),
            ),
            (b"\x1bO", b"A", Event::Key(Key::Up)),
            (b"\x1b]11;rgb", b"\x07q", Event::Key(Key::Char('q'))),
            (b"\xe2\x82", b"\xac", Event::Key(Key::Char('\u{20ac}'))),
            (b"\x1b[200~q", b"\x1b[201~", paste(b"q")),
        ] {
            let mut p = Parser::new();
            let mut out = p.parse(cut);
            assert!(!p.waits(), "{cut:?}");
            p.quiet(&mut out);
            p.feed(rest, &mut out);
            assert_eq!(out, [want], "{cut:?}");
        }
    }

    #[test]
    fn an_esc_before_a_key_sequence_or_a_character_is_not_escape() {
        // An arrow, an ESC that cut a report short, two ESCs before an
        // arrow, an application mode arrow and a page key (Alt held, as
        // some terminals send it).
        for (bytes, want) in [
            (&b"\x1b[A"[..], Key::Up),
            (b"\x1b[<0;1\x1b[B", Key::Down),
            (b"\x1b\x1b[A", Key::Up),
            (b"\x1b\x1bOC", Key::Right),
            (b"\x1b\x1b[5~", Key::PageUp),
            (b"\x1bO\x1b[D", Key::Left),
        ] {
            reads(bytes, &keys(&[want]));
            let mut p = Parser::new();
            let mut out = p.parse(bytes);
            assert!(!p.escape_waits(), "{bytes:?}");
            p.quiet(&mut out);
            assert_eq!(out, keys(&[want]), "{bytes:?}");
        }
        // A character typed with Alt held comes as ESC and the character:
        // both are dropped, in ASCII and outside it, so Alt-q is no `q`.
        reads(
            b"\x1bq\x1b\r\x1b\x7f\x1b\xc3\xa9\x1b\xf0\x9f\x98\x80z",
            &typed("z"),
        );
        // One cut short is dropped too, and the byte that cut it is read.
        reads(b"\x1b\xe2\x82q\x1b\xffq", &typed("qq"));
        // Two ESCs and then quiet are one Escape.
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b\x1b");
        p.quiet(&mut out);
        assert_eq!(out, keys(&[Key::Escape]));
        // Two ESCs before a string or a paste are no Escape.
        reads(b"\x1b\x1b]0;t\x07q", &typed("q"));
        reads(b"\x1b\x1b\x1b[200~q\x1b[201~", &[paste(b"q")]);
    }

    #[test]
    fn an_esc_before_a_report_the_terminal_sends_is_escape() {
        // A report never carries Alt as an ESC before it: Escape pressed as
        // the terminal sends one is Escape, then the report, with no quiet.
        let escape = Event::Key(Key::Escape);
        for (report, event) in [
            (&b"\x1b[<35;400;300M"[..], mouse(HOVER, 399, 299)),
            (
                b"\x1b[<32;5;6M",
                mouse(MouseKind::Move { held: Some(0) }, 4, 5),
            ),
            (b"\x1b[<0;1;1M", mouse(MouseKind::Press(0), 0, 0)),
            (b"\x1b[<0;1;1m", mouse(MouseKind::Release(0), 0, 0)),
            (b"\x1b[<65;3;3M", mouse(MouseKind::ScrollDown, 2, 2)),
            (b"\x1b[I", Event::Focus(true)),
            (b"\x1b[O", Event::Focus(false)),
            (b"\x1b[?62;22c", Event::DeviceAttributes),
            (
                b"\x1b[6;32;16t",
                Event::CellSize {
                    width: 16,
                    height: 32,
                },
            ),
            (b"\x1b[?1016;2$y", Event::PixelMouse(true)),
        ] {
            // One ESC before it is just the report.
            reads(report, std::slice::from_ref(&event));
            let bytes = [b"\x1b", report, b"q"].concat();
            reads(
                &bytes,
                &[escape.clone(), event.clone(), Event::Key(Key::Char('q'))],
            );
            // However many ESCs came first, one Escape.
            reads(&[b"\x1b\x1b", report].concat(), &[escape.clone(), event]);
        }
        // Escape while the pointer moves: the ESC waits, and a report comes
        // before the terminal is quiet.
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b");
        assert!(p.escape_waits());
        p.feed(b"\x1b[<35;400;300M", &mut out);
        assert!(!p.escape_waits());
        p.quiet(&mut out);
        assert_eq!(out, [escape.clone(), mouse(HOVER, 399, 299)]);
        // A well-formed mouse report the pane does not keep (a sideways
        // wheel step, an extra button) is still the terminal's: Escape alone.
        for report in [
            &b"\x1b[<66;400;300M"[..],
            b"\x1b[<67;400;300M",
            b"\x1b[<128;1;1M",
            b"\x1b[<129;1;1m",
        ] {
            reads(report, &[]);
            reads(&[b"\x1b", report].concat(), std::slice::from_ref(&escape));
        }
        // A malformed mouse report, a reply the pane has no use for and one
        // cut short by another sequence give no Escape.
        for bytes in [
            &b"\x1b\x1b[<35;10M"[..],
            b"\x1b\x1b[<35;10;4;1M",
            b"\x1b\x1b[<35;;4M",
            b"\x1b\x1b[<3:1;1;1M",
            b"\x1b\x1b[<35;99999999999;4M",
            b"\x1b\x1b[?2026;2$y",
            b"\x1b\x1b[4;900;1600t",
        ] {
            reads(bytes, &[]);
        }
        reads(
            b"\x1b\x1b[<0;1\x1b[<0;1;1M",
            &[mouse(MouseKind::Press(0), 0, 0)],
        );
        // Control-C ends the report, and the Escape owed with it.
        reads(
            b"\x1b\x1b[<0;1\x03;1M",
            &[
                Event::Key(Key::Interrupt),
                Event::Key(Key::Char(';')),
                Event::Key(Key::Char('1')),
                Event::Key(Key::Char('M')),
            ],
        );
        reads(
            b"\x1b\x1b\x03\x1b[I",
            &[Event::Key(Key::Interrupt), Event::Focus(true)],
        );
    }

    // The finding's test: `ESC P` is Alt-P, and the key after it is read.
    #[test]
    fn a_key_after_alt_p_is_read() {
        assert_eq!(parse(b"\x1bPq"), [Event::Key(Key::Char('q'))]);
    }

    #[test]
    fn alt_and_a_byte_that_could_begin_a_string_is_dropped_and_what_follows_is_read() {
        let press = mouse(MouseKind::Press(0), 0, 0);
        for alt in *b"]P_^X" {
            // A key, an arrow, a click and a paste after it are read.
            let bytes = [&[0x1b, alt][..], b"q\x1b[B\x1b[<0;1;1M\x1b[200~r\x1b[201~"].concat();
            let want = [
                Event::Key(Key::Char('q')),
                Event::Key(Key::Down),
                press.clone(),
                paste(b"r"),
            ];
            reads(&bytes, &want);
            // Typed again and again it is dropped each time.
            let bytes = [0x1b, alt, 0x1b, alt, 0x1b, alt, b'q'];
            reads(&bytes, &typed("q"));
            // With nothing after it until the terminal is quiet, what a
            // string would begin with is typed text too.
            let mut p = Parser::new();
            let mut out = p.parse(&[0x1b, alt]);
            // Only `]`, `P` and `_` wait for that silence: a string the
            // terminal sends begins with one of them.
            assert_eq!(p.waits(), b"]P_".contains(&alt), "{:?}", char::from(alt));
            assert!(!p.escape_waits());
            p.quiet(&mut out);
            assert!(!p.waits());
            p.feed(b"1;G $q", &mut out);
            assert_eq!(out, typed("1;G $q"), "{:?}", char::from(alt));
        }
        // After an Escape owed to a report, and after Control-C, the same.
        reads(
            b"\x1b\x1b]q\x1b\x1bPq\x1b]\x03\x1b_q",
            &[
                Event::Key(Key::Char('q')),
                Event::Key(Key::Char('q')),
                Event::Key(Key::Interrupt),
                Event::Key(Key::Char('q')),
            ],
        );
    }

    #[test]
    fn a_string_the_terminal_sends_is_told_by_its_first_byte() {
        // A colour, the clipboard, a setting, a capability, the terminal's
        // version and its unit id, and the kitty graphics reply: each is
        // skipped whole, ended by BEL or by ST, and the key after it read.
        for string in [
            &b"\x1b]11;rgb:0000/0000/0000\x07"[..],
            b"\x1b]52;c;cXVpdA==\x1b\\",
            b"\x1b]4;1;rgb:ff/00/00\x1b\\",
            b"\x1bP1$r0m\x1b\\",
            b"\x1bP1+r5443=787465726d\x1b\\",
            b"\x1bP>|a terminal 1.0 q\x1b\\",
            b"\x1bP!|00000000\x1b\\",
            b"\x1b_Gi=31;OK\x1b\\",
            b"\x1b_Gi=1;ENOENT:q\x1b\\",
        ] {
            reads(&[string, b"q"].concat(), &typed("q"));
            // Once its first byte is read it waits for no silence, and one
            // does not end it.
            let mut p = Parser::new();
            let mut out = p.parse(&string[..3]);
            assert!(!p.waits(), "{string:?}");
            p.quiet(&mut out);
            p.feed(&string[3..], &mut out);
            p.feed(b"q", &mut out);
            assert_eq!(out, typed("q"), "{string:?}");
        }
        // Any other byte after `]`, `P` or `_` is read as itself: a letter,
        // a control, the ESC of the next sequence.
        reads(
            b"\x1b]L\x1bPp\x1b_g\x1b]\r\x1bP\x1b[A\x1b_\x1b\\",
            &[
                Event::Key(Key::Char('L')),
                Event::Key(Key::Char('p')),
                Event::Key(Key::Char('g')),
                Event::Key(Key::Enter),
                Event::Key(Key::Up),
            ],
        );
    }

    #[test]
    fn a_sequence_whose_esc_came_a_silence_before_the_rest_is_read_whole() {
        // A slow link can hold the rest back for longer than the reader
        // waits: the ESC is the Escape key by then, and the rest is still
        // the arrow, the report or the paste it was sent as, not typed text.
        for (rest, want) in [
            (&b"[B"[..], Event::Key(Key::Down)),
            (b"[5~", Event::Key(Key::PageUp)),
            (b"[<0;1;1M", mouse(MouseKind::Press(0), 0, 0)),
            (b"[I", Event::Focus(true)),
            (
                b"[200~r resets, q quits\x1b[201~",
                paste(b"r resets, q quits"),
            ),
        ] {
            let mut p = Parser::new();
            let mut out = p.parse(b"\x1b");
            p.quiet(&mut out);
            p.feed(rest, &mut out);
            assert_eq!(out, [Event::Key(Key::Escape), want], "{rest:?}");
            // And the key after it is itself.
            assert_eq!(p.parse(b"q"), typed("q"), "{rest:?}");
        }
        // Only a `[` goes on from that ESC. Any other byte is read as it
        // is, the `O` of an application mode arrow and what begins a
        // string among them, and a `[` after one is text again.
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b");
        p.quiet(&mut out);
        p.feed(b"OA]0;[B", &mut out);
        assert_eq!(out, [&keys(&[Key::Escape])[..], &typed("OA]0;[B")].concat());
        // The price: a `[` typed right after Escape begins a sequence too,
        // and is dropped with what ends it. The next ESC ends it at once.
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b");
        p.quiet(&mut out);
        p.feed(b"[xq", &mut out);
        assert_eq!(out, keys(&[Key::Escape, Key::Char('q')]));
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b");
        p.quiet(&mut out);
        p.feed(b"[\x1b[<35;1;1Mq", &mut out);
        assert_eq!(
            out,
            [
                Event::Key(Key::Escape),
                mouse(HOVER, 0, 0),
                Event::Key(Key::Char('q')),
            ]
        );
    }

    // What bytes alone cannot tell, and so reads as it did (ADR-210).
    #[test]
    fn what_bytes_alone_cannot_tell_reads_as_before() {
        // Text pasted with no markers around it, by a terminal without
        // bracketed paste, is the same bytes as that text typed.
        assert_eq!(
            parse(b"q quits\r"),
            [&typed("q quits")[..], &keys(&[Key::Enter])].concat()
        );
        // Two ESCs and then a silence are Escape pressed twice, or once
        // with Alt held: one Escape.
        let mut p = Parser::new();
        let mut out = p.parse(b"\x1b\x1b");
        p.quiet(&mut out);
        assert_eq!(out, keys(&[Key::Escape]));
        // Two ESCs and an arrow are Escape and then the arrow, or the
        // arrow with Alt held as some terminals send it: the arrow alone.
        reads(b"\x1b\x1b[A", &keys(&[Key::Up]));
    }

    #[test]
    fn typed_text_outside_ascii_is_read_whole() {
        // Two, three and four bytes a character, and the first and last
        // each length spells.
        let text = "\u{e9}\u{20ac}\u{1f600}\u{a0}\u{7ff}\u{800}\u{ffff}\u{10000}\u{10ffff}\u{d7ff}\u{e000}";
        reads(text.as_bytes(), &typed(text));
        reads(
            "na\u{ef}ve caf\u{e9}".as_bytes(),
            &typed("na\u{ef}ve caf\u{e9}"),
        );
        // The C1 controls, which UTF-8 spells in two bytes, are no text.
        reads("a\u{80}\u{9b}\u{9f}b".as_bytes(), &typed("ab"));
    }

    #[test]
    fn bytes_that_spell_no_character_are_read_as_u_fffd() {
        for bytes in [
            // A byte that continues nothing, and ones nothing begins with.
            &b"a\x80b\xbfc\xc0d\xc1e\xf5f\xffg"[..],
            // Characters cut short by a key, by text and by another's start.
            b"\xc3q\xe2\x82q\xf0\x9f\x98q\xe2\xc3\xa9",
            // An overlong form, a surrogate and one past U+10FFFF.
            b"\xe0\x80\x80\xed\xa0\x80\xf4\x90\x80\x80\xf0\x80\x80\x80",
            // Cut short by a sequence, a control and an Enter.
            b"\xe2\x82\x1b[A\xc3\x04\xf0\x9f\r",
        ] {
            let lossy = String::from_utf8_lossy(bytes);
            let want: Vec<Event> = parse(lossy.as_bytes());
            assert!(lossy.contains('\u{fffd}'), "{bytes:?}");
            reads(bytes, &want);
        }
        assert_eq!(parse(b"\xc3q"), typed("\u{fffd}q"));
        assert_eq!(
            parse(b"\xe2\x82\x03"),
            [
                Event::Key(Key::Char('\u{fffd}')),
                Event::Key(Key::Interrupt)
            ]
        );
        // One still to end says nothing yet.
        assert_eq!(parse(b"\xf0\x9f\x98"), []);
        // A byte outside ASCII ends a sequence, which is dropped, and is
        // text itself.
        reads(
            b"\x1b[<35;1\xc3\xa9\x1bO\xc3\xa9\x1b[\xff",
            &typed("\u{e9}\u{e9}\u{fffd}"),
        );
    }

    #[test]
    fn a_paste_is_one_event_and_none_of_it_is_a_key() {
        // Every key the pane acts on, Control-C and Control-D, an arrow, a
        // click, a string and text outside ASCII: all pasted, none read.
        let text =
            "q r s d u\r\n\t\x7f\x03\x04\x1b[A\x1b[<0;5;5M\x1b[<0;5;5m\x1b]0;t\x07\x1bq caf\u{e9}";
        let bytes = [b"\x1b[200~", text.as_bytes(), b"\x1b[201~"].concat();
        reads(&bytes, &[paste(text.as_bytes())]);
        // Keys before and after it are keys, and an empty paste is one.
        reads(
            b"a\x1b[200~b\x1b[201~c\x1b[200~\x1b[201~d",
            &[
                Event::Key(Key::Char('a')),
                paste(b"b"),
                Event::Key(Key::Char('c')),
                paste(b""),
                Event::Key(Key::Char('d')),
            ],
        );
        // Until its end marker comes a paste says nothing, Control-C
        // included.
        let mut p = Parser::new();
        assert_eq!(p.parse(b"\x1b[200~q\x03q\x1b[201"), []);
        assert_eq!(
            p.parse(b"~q"),
            [paste(b"q\x03q"), Event::Key(Key::Char('q'))]
        );
    }

    #[test]
    fn a_paste_ends_only_at_its_whole_end_marker() {
        for (pasted, what) in [
            (&b"\x1b"[..], "a lone ESC"),
            (b"\x1b[", "the marker's start"),
            (b"\x1b[201", "the marker less its last byte"),
            (b"\x1b[20\x1b[2\x1b\x1b", "the marker begun again and again"),
            (b"\x1b[200~", "a start marker"),
            (b"\x1b[202~\x1b[201;~\x1b[201 ~", "markers that are not it"),
            (b"~102[\x1b", "the marker backwards"),
        ] {
            let bytes = [b"\x1b[200~", pasted, b"\x1b[201~q"].concat();
            reads(&bytes, &[paste(pasted), Event::Key(Key::Char('q'))]);
            let _ = what;
        }
        // Outside a paste an end marker is dropped, and so is a start
        // marker that is not exactly it.
        assert_eq!(parse(b"\x1b[201~q"), keys(&[Key::Char('q')]));
        assert_eq!(parse(b"\x1b[200;1~q\x1b[0200~q\x1b[?200~q"), typed("qqq"));
    }

    #[test]
    fn a_long_paste_is_cut_and_still_read_to_its_end() {
        let mut bytes = b"\x1b[200~".to_vec();
        bytes.extend(std::iter::repeat_n(b'q', MAX_PASTE - 1));
        bytes.extend(b"\x1b[201~");
        let got = parse(&bytes);
        assert_eq!(got, [paste(&vec![b'q'; MAX_PASTE - 1])]);
        // One byte more fills it, and the next is dropped, as is what
        // matched the end marker's start: none is a key.
        let mut bytes = b"\x1b[200~".to_vec();
        bytes.extend(std::iter::repeat_n(b'q', MAX_PASTE));
        bytes.extend(b"\x03\x1b[20q");
        bytes.extend(std::iter::repeat_n(b'q', MAX_PASTE * 3));
        bytes.extend(b"\x1b[201~z");
        assert_eq!(
            parse(&bytes),
            [
                Event::Paste(Paste {
                    bytes: vec![b'q'; MAX_PASTE],
                    cut: true
                }),
                Event::Key(Key::Char('z'))
            ]
        );
        // The paste after a cut one starts whole.
        assert_eq!(
            Parser::new().parse(&[&bytes[..], b"\x1b[200~ok\x1b[201~"].concat())[2],
            paste(b"ok")
        );
    }

    #[test]
    fn malformed_reports_are_dropped() {
        for bad in [
            &b"\x1b[<35;10M"[..],
            b"\x1b[<35;10;4;1M",
            b"\x1b[<35;;4M",
            b"\x1b[<35;99999999999;4M",
            b"\x1b[<3:1;1;1M",
            b"\x1b[<128;1;1M",
            b"\x1b[<67;1;1M",
            b"\x1b[?1016$y",
        ] {
            assert_eq!(parse(bad), [], "{bad:?}");
        }
    }

    #[test]
    fn an_overlong_sequence_is_read_to_its_end_and_dropped() {
        let mut long = b"\x1b[<".to_vec();
        long.extend(std::iter::repeat_n(b'1', MAX_PARAMS * 4));
        long.extend(b";1;1Mq");
        assert_eq!(parse(&long), [Event::Key(Key::Char('q'))]);
    }

    #[test]
    fn strings_are_skipped_and_an_endless_one_gives_up() {
        assert_eq!(
            parse(b"\x1b_Gi=1;OK\x1b\\\x1bP1$r0m\x1b\\\x1b]52;c;cQ==\x07q"),
            [Event::Key(Key::Char('q'))]
        );
        for start in [&b"\x1b]0"[..], b"\x1bP1", b"\x1b_G"] {
            let mut endless = start.to_vec();
            endless.extend(std::iter::repeat_n(b'q', MAX_STRING));
            endless.push(b'z');
            assert_eq!(parse(&endless), [Event::Key(Key::Char('z'))]);
            // One byte fewer and the `z` is still the string's.
            endless.remove(start.len());
            assert_eq!(parse(&endless), []);
        }
    }

    #[test]
    fn control_c_ends_any_sequence() {
        assert_eq!(
            parse(b"\x1b]0;never ends\x03q"),
            [Event::Key(Key::Interrupt), Event::Key(Key::Char('q'))]
        );
        assert_eq!(parse(b"\x1b[<35;1\x03"), [Event::Key(Key::Interrupt)]);
        assert_eq!(parse(b"\x1b\x03\x1bO\x03"), keys(&[Key::Interrupt; 2]));
    }
}
