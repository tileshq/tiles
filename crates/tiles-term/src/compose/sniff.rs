//! Splits the agent's output into text and whole control sequences before
//! anything else reads it. Every sequence is bounded here: `vte`'s OSC
//! buffer has no limit and `vt100` never reports DCS or APC, so neither is
//! given a string at all.

/// Longest CSI body kept; a longer one is dropped whole.
pub const MAX_CSI: usize = 128;
/// Longest OSC kept: 100 KB of clipboard text as base64, with room.
pub const MAX_OSC: usize = 140_000;
/// Longest DCS kept.
pub const MAX_DCS: usize = 4096;

/// A string sequence's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Str {
    /// Operating system command.
    Osc,
    /// Device control string.
    Dcs,
    /// Application program command: kitty graphics.
    Apc,
    /// Privacy message.
    Pm,
    /// Start of string.
    Sos,
}

/// One piece of the agent's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item<'a> {
    /// Text and C0 controls, possibly ending inside a UTF-8 character.
    Text(&'a [u8]),
    /// An ESC that may cut a character short: the character is over there,
    /// as the terminal's decoder ends it, whether or not the sequence ever
    /// ends.
    Escape,
    /// A CSI sequence: its parameter and intermediate bytes, and its final.
    Csi(&'a [u8], u8),
    /// An escape sequence: its intermediate, if any, and its final byte.
    Esc(Option<u8>, u8),
    /// A string sequence's body, and whether BEL ended it.
    String(Str, &'a [u8], bool),
    /// A sequence longer than its limit, dropped.
    Cut(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Esc,
    Csi,
    Str(Kind),
    StrEsc(Kind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Kind(Str);

/// The splitter's state across chunks.
#[derive(Debug, Default)]
pub struct Splitter {
    state: State,
    buf: Vec<u8>,
    inter: Option<u8>,
    over: bool,
    /// Bytes the text passed on lacks of its last character.
    left: u8,
}

impl Splitter {
    /// Passes each piece of `bytes` to `sink`, in order.
    pub fn feed(&mut self, bytes: &[u8], sink: &mut dyn FnMut(Item<'_>)) {
        let mut i = 0;
        while i < bytes.len() {
            if self.state == State::Ground {
                let end = bytes[i..]
                    .iter()
                    .position(|b| *b == 0x1b)
                    .map_or(bytes.len(), |n| i + n);
                if end > i {
                    self.follow(&bytes[i..end]);
                    sink(Item::Text(&bytes[i..end]));
                }
                if end < bytes.len() {
                    if std::mem::take(&mut self.left) > 0 {
                        sink(Item::Escape);
                    }
                    self.start_esc();
                }
                i = end + 1;
                continue;
            }
            self.step(bytes[i], sink);
            i += 1;
        }
    }

    /// Bytes held for a sequence not yet whole, never above [`MAX_OSC`].
    #[cfg(test)]
    #[must_use]
    pub fn held(&self) -> usize {
        self.buf.len()
    }

    /// Follows the end of `text`: a character not yet whole starts in its
    /// last three bytes, or before them only if they are all of `text`.
    fn follow(&mut self, text: &[u8]) {
        if text.len() > 3 {
            self.left = 0;
        }
        for b in &text[text.len().saturating_sub(3)..] {
            self.left = match b {
                0x80..=0xbf if self.left > 0 => self.left - 1,
                0xc2..=0xdf => 1,
                0xe0..=0xef => 2,
                0xf0..=0xf4 => 3,
                _ => 0,
            };
        }
    }

    fn start_esc(&mut self) {
        self.state = State::Esc;
        self.inter = None;
        self.over = false;
        self.buf.clear();
    }

    fn step(&mut self, b: u8, sink: &mut dyn FnMut(Item<'_>)) {
        match self.state {
            State::Ground => {}
            State::Esc => match b {
                0x1b => self.start_esc(),
                0x18 | 0x1a => self.state = State::Ground,
                0x00..=0x1f => sink(Item::Text(&[b])),
                0x20..=0x2f => {
                    // A second intermediate is no sequence this table reads:
                    // keeping only the last would turn `ESC # ( 0` into the
                    // choice of line drawing.
                    self.over |= self.inter.is_some();
                    self.inter = Some(b);
                }
                b'[' if self.inter.is_none() => self.state = State::Csi,
                b']' if self.inter.is_none() => self.state = State::Str(Kind(Str::Osc)),
                b'P' if self.inter.is_none() => self.state = State::Str(Kind(Str::Dcs)),
                b'_' if self.inter.is_none() => self.state = State::Str(Kind(Str::Apc)),
                b'^' if self.inter.is_none() => self.state = State::Str(Kind(Str::Pm)),
                b'X' if self.inter.is_none() => self.state = State::Str(Kind(Str::Sos)),
                0x30..=0x7e => {
                    self.state = State::Ground;
                    if self.over {
                        sink(Item::Cut("ESC with two intermediates"));
                    } else {
                        sink(Item::Esc(self.inter, b));
                    }
                }
                // A character is no part of an escape, and the terminal
                // reads past it: the escape stays open, as in xterm and
                // `vte`.
                0x7f.. => {}
            },
            State::Csi => match b {
                0x1b => self.start_esc(),
                0x18 | 0x1a => self.state = State::Ground,
                0x00..=0x1f => sink(Item::Text(&[b])),
                0x20..=0x3f => self.keep(b, MAX_CSI),
                0x40..=0x7e => {
                    self.state = State::Ground;
                    if self.over {
                        sink(Item::Cut("CSI over its limit"));
                    } else {
                        sink(Item::Csi(&self.buf, b));
                    }
                }
                0x7f.. => {}
            },
            State::Str(kind) => match b {
                0x1b => self.state = State::StrEsc(kind),
                0x18 | 0x1a => self.state = State::Ground,
                0x07 if kind.0 == Str::Osc => self.end(kind, true, sink),
                _ => {
                    let max = match kind.0 {
                        Str::Osc => MAX_OSC,
                        Str::Dcs => MAX_DCS,
                        // Dropped whole, so only their first byte is kept.
                        Str::Apc | Str::Pm | Str::Sos => {
                            if !self.buf.is_empty() {
                                return;
                            }
                            1
                        }
                    };
                    self.keep(b, max);
                }
            },
            State::StrEsc(kind) => {
                if b == b'\\' {
                    self.end(kind, false, sink);
                } else {
                    // Any other escape ends the string unread.
                    self.start_esc();
                    self.step(b, sink);
                }
            }
        }
    }

    fn keep(&mut self, b: u8, max: usize) {
        if self.buf.len() < max {
            self.buf.push(b);
        } else {
            self.over = true;
        }
    }

    fn end(&mut self, kind: Kind, bel: bool, sink: &mut dyn FnMut(Item<'_>)) {
        self.state = State::Ground;
        if self.over {
            sink(Item::Cut("a string over its limit"));
        } else {
            sink(Item::String(kind.0, &self.buf, bel));
        }
        self.buf = Vec::new();
    }
}
