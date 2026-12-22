//! Whether a byte stream is between escape sequences: the wrapper paints only
//! there, so its own sequences never land inside one of the harness's
//! (ADR-004, the prototype's first paint rule). It also follows the harness's
//! synchronized-output mode (`CSI ? 2026 h` / `l`), whether it has a cursor
//! saved and not restored, when it puts its cursor on a row by number, and
//! whether text was the last thing to move its cursor.
//!
//! The terminal decodes UTF-8, so a byte from 0x80 to 0x9f is part of a
//! character or an invalid byte, never an 8-bit control: a lone one in text
//! is ignored, as the terminal and `vt100` ignore it, and one inside a
//! character in an OSC or DCS string does not end the string.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum State {
    #[default]
    Ground,
    Esc,
    Csi,
    /// OSC, DCS, APC, PM or SOS: a string, to BEL, ST, a CAN, a SUB or an
    /// ESC.
    Str,
    /// An ESC in a string: the start of its ST, or of another sequence.
    StrEsc,
}

/// Tracks the escape state across chunks.
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // Independent facts about the stream, not a state machine.
pub struct Tracker {
    state: State,
    utf8_left: u8,
    csi: Vec<u8>,
    /// The escape open has an intermediate byte, so it is not `ESC 7`,
    /// `ESC 8` or `ESC c` (`ESC # 8` fills the screen).
    intermediate: bool,
    /// A string ended by a CAN, a SUB or an ESC that began no ST.
    cut: bool,
    /// The harness has synchronized output on.
    pub harness_sync: bool,
    /// The harness saved its cursor (`ESC 7`, `CSI s`, `CSI ? 1048 h` or
    /// `CSI ? 1049 h`) and has not restored it since: a save of the
    /// painter's own would overwrite it.
    pub saved: bool,
    /// The harness put its cursor on a row by number since the last
    /// [`Tracker::take_placed`].
    placed: bool,
    /// Text was the last thing written that moves the cursor: since the last
    /// character only SGR, the synchronized-output and cursor-visibility
    /// modes, OSC strings, escapes other than `ESC 6` to `9`, `D`, `E`, `M`
    /// and `c` (a charset choice, say), BEL and NUL followed, none of which
    /// cancels a terminal's pending wrap.
    pub after_text: bool,
}

impl Tracker {
    /// Feeds bytes through.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.step(b);
        }
    }

    /// Whether the stream is at ground state: no sequence and no UTF-8
    /// character is half written.
    #[must_use]
    pub fn ground(&self) -> bool {
        self.state == State::Ground && self.utf8_left == 0
    }

    /// Whether the next byte, unless a control, is text: no sequence or
    /// string is open, though a UTF-8 character may be half written.
    #[must_use]
    pub fn in_text(&self) -> bool {
        self.state == State::Ground
    }

    /// Whether an escape sequence has begun with no intermediate byte and is
    /// not a CSI or a string: the next byte may end it as a sequence of its
    /// own, as `ESC D`, `ESC M` or `ESC c`.
    #[must_use]
    pub fn in_escape(&self) -> bool {
        self.state == State::Esc && !self.intermediate
    }

    /// The parameter and intermediate bytes of the CSI sequence open, if
    /// one is (only its first 32).
    #[must_use]
    pub fn csi(&self) -> Option<&[u8]> {
        (self.state == State::Csi).then_some(self.csi.as_slice())
    }

    /// Whether the painter must end a string before it writes: the harness
    /// cut one short, which ends it for the model and for some terminals,
    /// while others read it on to its terminator and swallow the paint. Once
    /// for each write, at ground only; see [`Tracker::still_cut`].
    ///
    /// A later BEL is not taken for that string's end, since it ends an OSC
    /// but not everywhere a DCS; an ST ends any. A terminator too many does
    /// nothing at ground.
    pub fn take_cut(&mut self) -> bool {
        self.ground() && std::mem::take(&mut self.cut)
    }

    /// Whether the harness put its cursor on a row by number (`CUP`, `HVP`,
    /// `VPA`, a scroll region, which homes it, or a reset) since the last
    /// call: a row the screen model and the terminal then agree on whatever
    /// rows the terminal pulled back on a resize.
    pub fn take_placed(&mut self) -> bool {
        std::mem::take(&mut self.placed)
    }

    /// Takes back [`Tracker::take_cut`]: nothing was written after all.
    pub fn still_cut(&mut self, cut: bool) {
        self.cut |= cut;
    }

    /// Follows UTF-8 in text and strings: whether `b` continues a character.
    fn continues_character(&mut self, b: u8) -> bool {
        if self.utf8_left > 0 && (0x80..0xc0).contains(&b) {
            self.utf8_left -= 1;
            return true;
        }
        self.utf8_left = match b {
            0xc0..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            _ => 0,
        };
        false
    }

    fn step(&mut self, b: u8) {
        const CAN: u8 = 0x18;
        const SUB: u8 = 0x1a;
        const ESC: u8 = 0x1b;
        if b < 0x20
            && !matches!(b, 0x00 | 0x07 | CAN | SUB | ESC)
            && !matches!(self.state, State::Str | State::StrEsc)
        {
            self.after_text = false;
        }
        match self.state {
            State::Ground => {
                if self.continues_character(b) {
                    return;
                }
                if b == ESC {
                    self.enter_escape();
                } else if b >= 0x20 && b != 0x7f && !(0x80..0xc0).contains(&b) {
                    self.after_text = true;
                }
            }
            // A cancel ends any sequence, and an escape begins another.
            _ if b == CAN || b == SUB => {
                self.cut |= matches!(self.state, State::Str | State::StrEsc);
                self.state = State::Ground;
                self.utf8_left = 0;
            }
            State::Str if b == ESC => {
                self.enter_escape();
                self.state = State::StrEsc;
            }
            State::StrEsc if b == b'\\' => {
                self.cut = false;
                self.state = State::Ground;
            }
            State::StrEsc => {
                self.cut = true;
                self.state = State::Esc;
                self.step(b);
            }
            _ if b == ESC => self.enter_escape(),
            State::Esc => match b {
                b'[' => self.enter_csi(),
                b']' | b'P' | b'_' | b'^' | b'X' => {
                    self.after_text &= b == b']';
                    self.state = State::Str;
                    self.utf8_left = 0;
                }
                // Intermediates keep the sequence open, and a control is acted
                // on inside it. What is no part of one leaves it open too, so
                // nothing is written where terminals may differ on its end;
                // anything else ends it.
                0x20..=0x2f => self.intermediate = true,
                0x00..=0x1f | 0x7f..=0xff => {}
                _ => {
                    self.after_text &= !b"6789DEMc".contains(&b);
                    if !self.intermediate {
                        match b {
                            b'7' | b'8' => self.saved = b == b'7',
                            b'c' => {
                                self.saved = false;
                                self.placed = true;
                            }
                            _ => {}
                        }
                    }
                    self.state = State::Ground;
                }
            },
            State::Csi => {
                if (0x40..=0x7e).contains(&b) {
                    let mode = b == b'h' || b == b'l';
                    if mode && self.csi == b"?2026" {
                        self.harness_sync = b == b'h';
                    }
                    self.after_text &=
                        b == b'm' || (mode && (self.csi == b"?2026" || self.csi == b"?25"));
                    self.follow_saved(b);
                    self.follow_placed(b);
                    self.state = State::Ground;
                } else if self.csi.len() < 32 {
                    self.csi.push(b);
                }
            }
            State::Str => {
                if self.continues_character(b) {
                    return;
                }
                match b {
                    0x07 | 0x9c => {
                        self.state = State::Ground;
                        self.utf8_left = 0;
                    }
                    _ => {}
                }
            }
        }
    }

    fn enter_escape(&mut self) {
        self.state = State::Esc;
        self.utf8_left = 0;
        self.intermediate = false;
    }

    /// Follows a save or restore of the cursor in the CSI ending in `last`:
    /// `CSI s` and `CSI u` with no parameters, and the private modes 1048
    /// and 1049 set or reset.
    fn follow_saved(&mut self, last: u8) {
        match (last, self.csi.as_slice()) {
            (b's' | b'u', []) => self.saved = last == b's',
            (b'h' | b'l', [b'?', modes @ ..])
                if modes
                    .split(|b| *b == b';')
                    .any(|m| m == b"1048" || m == b"1049") =>
            {
                self.saved = last == b'h';
            }
            _ => {}
        }
    }

    /// Follows a CSI ending in `last` that puts the cursor on a row by
    /// number: `CUP`, `HVP`, `VPA` and `DECSTBM`, with numbers only.
    fn follow_placed(&mut self, last: u8) {
        let numbers = self
            .csi
            .iter()
            .all(|b| b.is_ascii_digit() || *b == b';' || *b == b':');
        if numbers && matches!(last, b'H' | b'f' | b'd' | b'r') {
            self.placed = true;
        }
    }

    fn enter_csi(&mut self) {
        self.state = State::Csi;
        self.csi.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::Tracker;

    fn after(chunks: &[&[u8]]) -> Tracker {
        let mut t = Tracker::default();
        for c in chunks {
            t.feed(c);
        }
        t
    }

    #[test]
    fn complete_sequences_end_at_ground() {
        assert!(after(&[b"hi \x1b[31mred\x1b[0m"]).ground());
        assert!(after(&[b"\x1b]0;title\x07", b"\x1b_Gq=2;AAAA\x1b\\", b"\x1b(B"]).ground());
    }

    #[test]
    fn split_sequences_are_not_ground() {
        assert!(!after(&[b"\x1b"]).ground());
        assert!(!after(&[b"\x1b[3"]).ground());
        assert!(!after(&[b"\x1b]8;;https://x"]).ground());
        assert!(!after(&[b"\x1b]8;;x\x1b"]).ground());
        assert!(after(&[b"\x1b[3", b"1m"]).ground());
    }

    #[test]
    fn a_split_utf8_character_is_not_ground() {
        let e = "é".as_bytes();
        assert!(!after(&[&e[..1]]).ground());
        assert!(after(&[&e[..1], &e[1..]]).ground());
        let wide = "\u{10EEEE}".as_bytes();
        assert!(!after(&[&wide[..3]]).ground());
    }

    // The security review's F10: a lone C1 byte put the tracker in string
    // state until a BEL or ST happened to arrive, and no card was drawn.
    #[test]
    fn a_lone_c1_byte_does_not_stall_the_tracker() {
        for c1 in [0x90u8, 0x98, 0x9b, 0x9d, 0x9e, 0x9f] {
            assert!(after(&[&[b'x', c1, b'y']]).ground(), "{c1:#x}");
        }
    }

    #[test]
    fn a_character_ending_in_0x9c_does_not_end_an_osc_string() {
        // U+1F4DC is F0 9F 93 9C: its last byte is the 8-bit ST.
        let title = "\x1b]0;scroll \u{1F4DC} still the title";
        assert!(!after(&[title.as_bytes()]).ground());
        assert!(after(&[title.as_bytes(), b"\x07"]).ground());
        assert!(
            after(&[b"\x1b]0;t\x9c"]).ground(),
            "a lone ST still ends it"
        );
    }

    #[test]
    fn a_cancel_ends_any_sequence() {
        for string in [
            b"\x1b]0;caf\xc3\xa9".as_slice(),
            b"\x1bP1$q",
            b"\x1b_G",
            b"\x1b^x",
            b"\x1bXx",
            b"\x1b[3",
            b"\x1b(",
            b"\x1b",
            // A character half written, and an escape that began no end.
            b"\x1b]0;caf\xc3",
            b"\x1b]0;t\x1b",
        ] {
            for cancel in [b"\x18", b"\x1a"] {
                assert!(after(&[string, cancel]).ground(), "{string:?} {cancel:?}");
                assert!(!after(&[string, cancel, b"\xc3"]).ground(), "{string:?}");
            }
        }
    }

    #[test]
    fn an_escape_in_a_sequence_begins_another() {
        for bytes in [
            b"\x1b]0;t\x1b".as_slice(),
            b"\x1b]0;t\x1b[3",
            b"\x1b]0;t\x1b]0;u",
            b"\x1bP1$q\x1b_G",
            b"\x1b[3\x1b",
            b"\x1b[3\x1b[",
            b"\x1b\x1b",
            // No byte of a character or a control ends an escape.
            b"\x1b]0;t\x1b\xc3",
            b"\x1b]0;t\x1b\r",
        ] {
            assert!(!after(&[bytes]).ground(), "{bytes:?}");
        }
        for bytes in [
            b"\x1b]0;t\x1b[31m".as_slice(),
            // A string cut inside a character, as a harness cuts a title.
            b"\x1b]0;caf\xc3\x1b\\",
            b"\x1b]0;caf\xc3\x1b[31m",
            b"\x1b]0;t\x1b(B",
            b"\x1b]0;t\x1bM",
            b"\x1b]0;t\x1b]0;u\x07",
            b"\x1b[3\x1b[31m",
            b"\x1b\x1b[31m",
        ] {
            assert!(after(&[bytes]).ground(), "{bytes:?}");
        }
        // The harness's mode is followed after one, and in the second of two.
        assert!(after(&[b"\x1b]0;t\x1b[?2026h"]).harness_sync);
        assert!(!after(&[b"\x1b[?2026h\x1b[3\x1b[?2026l"]).harness_sync);
    }

    #[test]
    fn only_the_bytes_of_an_escape_leave_it_open() {
        // The escape alone, and the one that ends a string.
        for opened in [b"\x1b".as_slice(), b"\x1b]0;t\x1b"] {
            for b in 0..=0xffu8 {
                let open = match b {
                    0x18 | 0x1a => false,
                    0x30..=0x7e => b"[]P_^X".contains(&b),
                    _ => true,
                };
                assert_eq!(!after(&[opened, &[b]]).ground(), open, "{opened:?} {b:#x}");
            }
        }
    }

    #[test]
    fn only_a_string_cut_short_is_cut() {
        let cut = |bytes: &[u8]| after(&[bytes]).take_cut();
        for string in ["\x1b]0;t", "\x1bP1$q", "\x1b_z", "\x1b^x", "\x1bXx"] {
            for end in [
                "\x18",
                "\x1a",
                "\x1b[m",
                "\x1b(B",
                "\x1bM",
                "\x1b\x18",
                "\x1b\x1b[m",
            ] {
                assert!(cut([string, end].concat().as_bytes()), "{string:?} {end:?}");
            }
            for end in ["\x07", "\x1b\\"] {
                let ended = [string, end].concat();
                assert!(!cut(ended.as_bytes()), "{ended:?}");
                // A BEL is no end of what was cut before it, an ST is.
                let later = ["\x1bP1$q\x18", &ended].concat();
                assert_eq!(cut(later.as_bytes()), end == "\x07", "{later:?}");
            }
            // A charset's final byte is no ST's.
            assert!(cut([string, "\x1b(\\"].concat().as_bytes()), "{string:?}");
        }
        // A sequence cancelled later ends no string, and settles none.
        for bytes in ["\x1b]0;t\x18\x1b[3\x18", "\x1b]0;t\x1b[3\x1a"] {
            assert!(cut(bytes.as_bytes()), "{bytes:?}");
        }
        for bytes in [
            "\x18",
            "\x1b[3\x18",
            "\x1b\x1a",
            "\x1b(\x18",
            "\x1b[3\x1b[m",
            "\x1b\\",
        ] {
            assert!(!cut(bytes.as_bytes()), "no string in {bytes:?}");
        }
        // At ground only, once, and again when it was not written.
        let mut t = after(&[b"\x1b]0;t\x18", b"\x1b[3"]);
        assert!(!t.take_cut());
        t.feed(b"m");
        assert!(t.take_cut() && !t.take_cut());
        t.still_cut(true);
        t.still_cut(false);
        assert!(t.take_cut());
    }

    #[test]
    fn the_harness_sync_mode_is_followed() {
        assert!(after(&[b"\x1b[?2026h"]).harness_sync);
        assert!(!after(&[b"\x1b[?2026h", b"x\x1b[?2026l"]).harness_sync);
        assert!(!after(&[b"\x1b[?2025h"]).harness_sync);
    }

    #[test]
    fn a_cursor_saved_and_not_restored_is_followed() {
        for (save, restore) in [
            (b"\x1b7".as_slice(), b"\x1b8".as_slice()),
            (b"\x1b[s", b"\x1b[u"),
            (b"\x1b[?1048h", b"\x1b[?1048l"),
            (b"\x1b[?1049h", b"\x1b[?1049l"),
            (b"\x1b[?25;1049h", b"\x1b[?1049;25l"),
        ] {
            assert!(after(&[save]).saved, "{save:?}");
            assert!(!after(&[save, b"x", restore]).saved, "{restore:?}");
            let (a, b) = save.split_at(2);
            assert!(after(&[a, b]).saved, "{save:?} split");
        }
        // Not saves: a screen fill, a character set, a key-protocol query, a
        // scroll, other modes, a save cut by a cancel.
        for not in [
            b"\x1b#8".as_slice(),
            b"\x1b(7",
            b"\x1b[?u",
            b"\x1b[1s",
            b"\x1b[?10489h",
            b"\x1b[?2026h",
            b"\x1b\x187",
        ] {
            assert!(!after(&[not]).saved, "{not:?}");
        }
        // A save still counts while a control interrupts it, and a reset
        // forgets it.
        assert!(after(&[b"\x1b\n7"]).saved);
        assert!(after(&[b"\x1b]0;t\x1b7"]).saved, "after a string cut short");
        assert!(!after(&[b"\x1b7\x1bc"]).saved, "reset");
    }

    #[test]
    fn a_cursor_put_on_a_row_by_number_is_noted_once() {
        for placed in [
            b"\x1b[H".as_slice(),
            b"\x1b[12;3H",
            b"\x1b[5f",
            b"\x1b[7d",
            b"\x1b[2;20r",
            b"\x1b[r",
            b"\x1bc",
        ] {
            let mut t = after(&[placed]);
            assert!(t.take_placed(), "{placed:?}");
            assert!(!t.take_placed(), "{placed:?} once");
            let (a, b) = placed.split_at(2);
            assert!(after(&[a, b]).take_placed(), "{placed:?} split");
        }
        // Moves by a count, a column, a private sequence, a fill, an
        // intermediate, a restore of the cursor.
        for not in [
            b"\x1b[3A".as_slice(),
            b"\x1b[2B",
            b"\x1b[5G",
            b"\x1b[?1;2r",
            b"\x1b[>4;2m",
            b"\x1b#8",
            b"\x1b(c",
            b"\x1b8",
            b"\x1b[1 q",
            b"[H",
        ] {
            assert!(!after(&[not]).take_placed(), "{not:?}");
        }
    }

    // xterm and kitty cancel a pending wrap on any cursor move or erase,
    // and keep it across attribute, mode and title changes.
    #[test]
    fn text_stays_the_last_cursor_move_only_across_sequences_that_keep_a_pending_wrap() {
        assert!(!Tracker::default().after_text);
        for kept in [
            b"a".as_slice(),
            "\u{4e2d}".as_bytes(),
            b"a\x1b[0;1;31m",
            b"a\x1b[?2026h\x1b[?2026l",
            b"a\x1b[?25h",
            b"a\x1b]8;;https://x\x1b\\",
            b"a\x1b]0;t\x07",
            b"a\x07\x00",
            b"a\x1b(B",
            b"\n\x1b[Ha",
        ] {
            assert!(after(&[kept]).after_text, "{kept:?}");
        }
        for cancelled in [
            b"a\n".as_slice(),
            b"a\r",
            b"a\x08",
            b"a\t",
            b"a\x1b[B",
            b"a\x1b[A",
            b"a\x1b[2d",
            b"a\x1b[1;1H",
            b"a\x1b[K",
            b"a\x1b[2K",
            b"a\x1b[2J",
            b"a\x1b[X",
            b"a\x1b[P",
            b"a\x1b[L",
            b"a\x1b[?1049h",
            b"a\x1b7",
            b"a\x1b8",
            b"a\x1bD",
            b"a\x1bM",
            b"a\x1b_Ga=T,f=100;AAAA\x1b\\",
            b"a\x1bPq#0\x1b\\",
            b"a\x1b[3\rm",
            b"a\x1b#8",
        ] {
            assert!(!after(&[cancelled]).after_text, "{cancelled:?}");
        }
    }
}
