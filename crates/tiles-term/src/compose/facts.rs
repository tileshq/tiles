//! What the terminal answered before the agent started: what the router
//! answers the agent from, and what [`super::route::route`] reads.
//!
//! The first round of questions is [`crate::detect::QUERIES`], as on main.
//! [`QUERIES`] is one more, asked only where [`super::route::ask`] says so: a
//! terminal that does not know a question can print it, as Terminal.app does.

use serde::{Deserialize, Serialize};

use crate::detect::Replies;
use crate::sanitize;

/// Longest reply kept; a longer one is skipped whole.
const MAX_REPLY: usize = 512;
/// Most bytes typed meanwhile that are kept for the agent.
const MAX_TYPED: usize = 4096;
/// Longest parameter list kept.
const MAX_PARAMS: usize = 64;

/// The terminal's answers.
#[allow(clippy::struct_excessive_bools)] // One answer each.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// `CSI c`'s parameters, without sixel (4), so no agent draws its own.
    pub da1: Option<String>,
    /// `CSI > c`'s parameters.
    pub da2: Option<String>,
    /// XTVERSION's name, cleaned.
    pub version: Option<String>,
    /// The terminal answers `CSI ? u`.
    pub keyboard: bool,
    /// Foreground, background and cursor, as `OSC 10` to `12` answer them.
    pub colours: [Option<(u8, u8, u8)>; 3],
    /// Palette colours, as `OSC 4` answers them, by number.
    pub palette: Vec<(u8, (u8, u8, u8))>,
    /// One cell in pixels, width and height.
    pub cell_px: Option<(u16, u16)>,
    /// The terminal has synchronized updates (2026).
    pub sync: bool,
    /// The terminal has grapheme clusters (2027).
    pub graphemes: bool,
    /// Device attributes listed sixel.
    pub sixel: bool,
    /// Alternate scroll (1007) as it was; `None` when not told.
    pub alternate_scroll: Option<bool>,
    /// The first round was answered to its end, device attributes last,
    /// before the time-out.
    pub answered: bool,
    /// The terminal cuts a placed picture to its source rectangle (Rex,
    /// `WezTerm`, VS Code; Warp does not).
    pub source_rect: bool,
    /// The terminal moves a placement placed again under the same ids: Rex
    /// (ADR-248).
    pub places_again: bool,
    /// The multiplexer between takes a placement away with `d=i` and keeps its picture, and keeps every
    /// picture at the screen's clear: herdr (ADR-249).
    pub unplaces: bool,
}

/// The second round of questions, device attributes last. The palette is its
/// 16 named colours; the rest is the same cube and grey ramp everywhere.
pub const QUERIES: &str = concat!(
    "\x1b[?u\x1b]10;?\x1b\\\x1b]11;?\x1b\\\x1b]12;?\x1b\\",
    "\x1b[?2026$p\x1b[?2027$p\x1b[?1007$p",
    "\x1b]4;0;?\x1b\\\x1b]4;1;?\x1b\\\x1b]4;2;?\x1b\\\x1b]4;3;?\x1b\\",
    "\x1b]4;4;?\x1b\\\x1b]4;5;?\x1b\\\x1b]4;6;?\x1b\\\x1b]4;7;?\x1b\\",
    "\x1b]4;8;?\x1b\\\x1b]4;9;?\x1b\\\x1b]4;10;?\x1b\\\x1b]4;11;?\x1b\\",
    "\x1b]4;12;?\x1b\\\x1b]4;13;?\x1b\\\x1b]4;14;?\x1b\\\x1b]4;15;?\x1b\\",
    "\x1b[>c\x1b[c"
);

impl Facts {
    /// The facts the first round gave.
    #[must_use]
    pub fn from_replies(replies: &Replies) -> Self {
        Self {
            version: replies.xtversion.clone(),
            cell_px: replies.cell_px,
            colours: [None, replies.background, None],
            sixel: replies.sixel,
            answered: replies.complete,
            ..Self::default()
        }
    }

    /// Reads the answers seen so far, from the first byte; `true` once the
    /// device attributes reply is in, so nothing more is read. Reading the
    /// same answers again changes nothing.
    pub fn read(&mut self, answers: &[u8]) -> bool {
        Reader::run(self, answers).1
    }

    /// What the person typed among the same `answers`, in order, for the
    /// agent. A cut answer is never in it; a cut key is.
    #[must_use]
    pub fn typed(answers: &[u8]) -> Vec<u8> {
        Reader::run(&mut Self::default(), answers).0
    }

    /// As the log keeps it.
    #[must_use]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// From a log; `None` for anything else. The text in it is cleaned again:
    /// it is answered to the agent.
    #[must_use]
    pub fn from_json(json: &[u8]) -> Option<Self> {
        let mut facts: Self = serde_json::from_slice(json).ok()?;
        facts.version = facts.version.map(|v| sanitize::line(&v, 60));
        facts.da1 = facts.da1.filter(|p| params(p.as_bytes()).is_some());
        facts.da2 = facts.da2.filter(|p| params(p.as_bytes()).is_some());
        Some(facts)
    }

    fn csi(&mut self, body: &[u8], end: u8) -> Said {
        match (body, end) {
            ([b'?', p @ ..], b'c') => {
                let Some(p) = params(p) else {
                    return Said::Nothing;
                };
                let parts = || p.split(';').filter(|n| !n.is_empty());
                self.sixel |= parts().any(|n| n == "4");
                self.da1 = Some(parts().filter(|n| *n != "4").collect::<Vec<_>>().join(";"));
                Said::Last
            }
            ([b'>', p @ ..], b'c') => {
                self.da2 = params(p).or(self.da2.take());
                Said::Nothing
            }
            ([b'?', p @ ..], b'u') => {
                self.keyboard |= number(p).is_some();
                Said::Nothing
            }
            ([b'?', p @ .., b'$'], b'y') => {
                // 1 to 3: set, reset or always set. 0 and 4 never set it.
                match p {
                    [b'2', b'0', b'2', b'6', b';', s @ b'0'..=b'4'] => {
                        self.sync = (b'1'..=b'3').contains(s);
                    }
                    [b'2', b'0', b'2', b'7', b';', s @ b'0'..=b'4'] => {
                        self.graphemes = (b'1'..=b'3').contains(s);
                    }
                    [b'1', b'0', b'0', b'7', b';', s @ b'1'..=b'4'] => {
                        self.alternate_scroll = Some(matches!(s, b'1' | b'3'));
                    }
                    _ => {}
                }
                Said::Nothing
            }
            // Focus, and late answers of the first round.
            ([], b'I' | b'O') | (_, b't') | ([b'?' | b'>' | b'<' | b'=', ..], _) => Said::Nothing,
            (p, b'R') if !f3(p) => Said::Nothing,
            _ => Said::Key,
        }
    }

    fn osc(&mut self, body: &[u8]) {
        let Ok(text) = std::str::from_utf8(body) else {
            return;
        };
        for (at, name) in ["10;", "11;", "12;"].into_iter().enumerate() {
            if let Some(colour) = text.strip_prefix(name).and_then(rgb) {
                self.colours[at] = Some(colour);
            }
        }
        if let Some((n, colour)) = text.strip_prefix("4;").and_then(|t| t.split_once(';'))
            && let (Some(n), Some(colour)) = (number(n.as_bytes()), rgb(colour))
            && let Ok(n) = u8::try_from(n)
        {
            match self.palette.binary_search_by_key(&n, |(at, _)| *at) {
                Ok(at) => self.palette[at].1 = colour,
                Err(at) => self.palette.insert(at, (n, colour)),
            }
        }
    }
}

/// `CSI 1 ; m R` is F3 with a modifier; any other is a place report.
fn f3(p: &[u8]) -> bool {
    matches!(p, [b'1', b';', b'2'..=b'8'])
}

fn params(p: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(p).ok()?;
    let plain = text.bytes().all(|b| b.is_ascii_digit() || b == b';');
    (plain && text.len() <= MAX_PARAMS).then(|| text.to_string())
}

fn number(p: &[u8]) -> Option<u16> {
    let plain = !p.is_empty() && p.iter().all(u8::is_ascii_digit);
    plain.then(|| std::str::from_utf8(p).ok()?.parse().ok())?
}

/// `rgb:RRRR/GGGG/BBBB` by each channel's first two digits.
fn rgb(text: &str) -> Option<(u8, u8, u8)> {
    let mut parts = text.strip_prefix("rgb:")?.split('/');
    let mut channel = || {
        let hex = parts.next()?;
        let whole = (2..=4).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit());
        whole.then(|| u8::from_str_radix(hex.get(..2)?, 16).ok())?
    };
    let colour = (channel()?, channel()?, channel()?);
    parts.next().is_none().then_some(colour)
}

/// What one whole CSI was.
enum Said {
    /// The last answer.
    Last,
    /// An answer, or nothing the agent should get.
    Nothing,
    /// A key.
    Key,
}

/// Splits the answers from the keys typed among them.
#[derive(Default)]
struct Reader {
    /// The sequence not yet whole, its escape first.
    held: Vec<u8>,
    typed: Vec<u8>,
}

impl Reader {
    /// What was typed, and whether the last answer is in.
    fn run(facts: &mut Facts, answers: &[u8]) -> (Vec<u8>, bool) {
        let mut reader = Self::default();
        for b in answers {
            if reader.step(facts, *b) {
                return (reader.typed, true);
            }
        }
        let cut_answer = match &reader.held[..] {
            [0x1b, b']' | b'P' | b'_', ..] => true,
            [0x1b, b'[', first, ..] => (b'<'..=b'?').contains(first),
            _ => false,
        };
        if !cut_answer {
            reader.key(&[]);
        }
        (reader.typed, false)
    }

    /// What is held, and `more`, was typed.
    fn key(&mut self, more: &[u8]) {
        let held = std::mem::take(&mut self.held);
        for b in held.iter().chain(more) {
            if self.typed.len() < MAX_TYPED {
                self.typed.push(*b);
            }
        }
    }

    fn step(&mut self, facts: &mut Facts, b: u8) -> bool {
        match &self.held[..] {
            [] if b == 0x1b => self.held.push(b),
            [0x1b] => match b {
                b'[' | b']' | b'P' | b'_' | b'O' => self.held.push(b),
                0x1b => {
                    self.key(&[]);
                    self.held.push(b);
                }
                _ => self.key(&[b]),
            },
            [_, b'[', ..] => match b {
                0x20..=0x3f => self.hold(b),
                0x40..=0x7e => {
                    let whole = self.held.len() < MAX_REPLY;
                    match facts.csi(&self.held[2..], b) {
                        Said::Last if whole => return true,
                        Said::Key if whole => self.key(&[b]),
                        _ => self.held.clear(),
                    }
                }
                0x1b => {
                    self.key(&[]);
                    self.held.push(b);
                }
                _ => self.key(&[b]),
            },
            [] | [_, b'O', ..] => self.key(&[b]),
            // A string: to BEL, or to `ESC \`. Any other escape cuts it.
            [.., 0x1b] if b == b'\\' => {
                self.held.pop();
                self.string(facts);
            }
            [.., 0x1b] => {
                self.held.clear();
                self.held.push(0x1b);
                return self.step(facts, b);
            }
            _ if b == 0x07 => self.string(facts),
            _ if b == 0x1b => self.held.push(b),
            _ => self.hold(b),
        }
        false
    }

    fn hold(&mut self, b: u8) {
        if self.held.len() < MAX_REPLY {
            self.held.push(b);
        }
    }

    fn string(&mut self, facts: &mut Facts) {
        let held = std::mem::take(&mut self.held);
        if let [_, b']', body @ ..] = &held[..]
            && held.len() < MAX_REPLY
        {
            facts.osc(body);
        }
    }
}

#[cfg(test)]
#[path = "facts_tests.rs"]
mod tests;
