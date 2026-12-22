//! The pointer reports among the keys `tiles run` passes to a harness that
//! turned the mouse on itself (ADR-173).
//!
//! [`Watch`] reads the person's input as it goes to the harness, finds
//! every SGR mouse report in it (mode 1006, `CSI < b ; x ; y M` or `m`) and
//! says where each one is; it changes nothing. [`pass`] then gives back the
//! bytes for the harness with only the reports the caller takes left out.
//! Everything else, keys, pastes and unknown sequences, passes byte for
//! byte.
//!
//! The watcher is total: it reads any byte sequence, never panics, keeps
//! at most [`MAX_PARAMS`] bytes of one sequence, and finds the same reports
//! however the bytes are split between reads. A report cut by the end of a
//! read has no start in the read it ends in ([`Report::start`]), so it can
//! be watched but never taken: its first bytes have already gone to the
//! harness. Text inside a bracketed paste is never read as a report.
//! `fuzz/fuzz_targets/pointer_watch.rs` holds it to all of that.

/// Most parameter and intermediate bytes one control sequence keeps; a
/// longer one is read to its end as an unknown sequence.
pub const MAX_PARAMS: usize = 32;

/// What a report says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The pointer moved, with button `0` (left), `1` (middle) or `2`
    /// (right) held, or none.
    Move(Option<u8>),
    /// Button `0`, `1` or `2` went down.
    Press(u8),
    /// Button `0`, `1` or `2` came up; `None` where the encoding does not
    /// say which.
    Release(Option<u8>),
    /// The wheel, or a button past the third.
    Other,
}

/// One SGR mouse report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// What happened.
    pub kind: Kind,
    /// The cell's column from 0.
    pub col: u16,
    /// The cell's row from 0.
    pub row: u16,
    /// Shift, Alt or Control was held.
    pub modified: bool,
    /// Where the report starts in the read it ends in; `None` when it
    /// started in an earlier read.
    pub start: Option<usize>,
    /// Where it ends in that read: the index after its last byte.
    pub end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Ground,
    Escape,
    /// Inside `CSI`, its parameter and intermediate bytes in `params`.
    Csi,
    /// A sequence too long to keep, read to its final byte.
    Skip,
}

/// The watcher: its place in the input, carried from one read to the next.
#[derive(Debug, Clone)]
pub struct Watch {
    state: State,
    params: [u8; MAX_PARAMS],
    len: usize,
    /// Where the sequence under way started in this read; `None` when it
    /// started in an earlier one.
    start: Option<usize>,
    /// Inside a bracketed paste (`CSI 200 ~` to `CSI 201 ~`).
    paste: bool,
}

impl Default for Watch {
    fn default() -> Self {
        Self::new()
    }
}

impl Watch {
    /// A watcher at the start of input.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            params: [0; MAX_PARAMS],
            len: 0,
            start: None,
            paste: false,
        }
    }

    /// Reads one read's bytes and gives the reports that end in it, in
    /// order.
    #[must_use]
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Report> {
        let mut out = Vec::new();
        // A sequence under way began in an earlier read.
        self.start = None;
        for (i, &b) in bytes.iter().enumerate() {
            if let Some(report) = self.step(i, b) {
                out.push(report);
            }
        }
        out
    }

    fn step(&mut self, i: usize, b: u8) -> Option<Report> {
        // ESC starts a sequence wherever it comes, as terminals read it; CAN
        // and SUB cancel one.
        if b == 0x1b {
            self.state = State::Escape;
            self.start = Some(i);
            return None;
        }
        if matches!(b, 0x18 | 0x1a) {
            self.state = State::Ground;
            return None;
        }
        match self.state {
            State::Ground => None,
            State::Escape => {
                if b == b'[' {
                    self.state = State::Csi;
                    self.len = 0;
                } else {
                    self.state = State::Ground;
                }
                None
            }
            State::Csi | State::Skip => {
                if (0x20..=0x3f).contains(&b) {
                    if self.state == State::Csi {
                        if self.len == MAX_PARAMS {
                            self.state = State::Skip;
                        } else {
                            self.params[self.len] = b;
                            self.len += 1;
                        }
                    }
                    return None;
                }
                let done = std::mem::replace(&mut self.state, State::Ground);
                if !(0x40..=0x7e).contains(&b) || done == State::Skip {
                    return None;
                }
                self.finish(i, b)
            }
        }
    }

    /// A whole control sequence with final byte `b`, ending at `i`.
    fn finish(&mut self, i: usize, b: u8) -> Option<Report> {
        let params = &self.params[..self.len];
        if b == b'~' {
            match params {
                b"200" => self.paste = true,
                b"201" => self.paste = false,
                _ => {}
            }
            return None;
        }
        if self.paste || !matches!(b, b'M' | b'm') {
            return None;
        }
        let rest = params.strip_prefix(b"<")?;
        let mut numbers = rest.split(|&c| c == b';');
        let mut next = || -> Option<u32> {
            let digits = numbers.next()?;
            if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
                return None;
            }
            Some(digits.iter().fold(0u32, |n, d| {
                n.saturating_mul(10).saturating_add(u32::from(d - b'0'))
            }))
        };
        let (code, x, y) = (next()?, next()?, next()?);
        if numbers.next().is_some() || x == 0 || y == 0 {
            return None;
        }
        let cell = |v: u32| u16::try_from(v - 1).unwrap_or(u16::MAX);
        Some(Report {
            kind: kind(code, b == b'm'),
            col: cell(x),
            row: cell(y),
            modified: code & 0b1_1100 != 0,
            start: self.start,
            end: i + 1,
        })
    }
}

/// What button code `code` says, released when `up`.
fn kind(code: u32, up: bool) -> Kind {
    // The low two bits: buttons 0 to 2, or 3 for none; 32 adds motion, 64
    // the wheel, 128 the buttons past the third.
    let button = u8::try_from(code & 3).unwrap_or(3);
    let held = (button < 3).then_some(button);
    if code & (64 | 128) != 0 {
        Kind::Other
    } else if code & 32 != 0 {
        Kind::Move(held)
    } else if up {
        Kind::Release(held)
    } else {
        held.map_or(Kind::Other, Kind::Press)
    }
}

/// `bytes`, one read, without the reports `take` keeps back: those of
/// `reports` (from [`Watch::feed`] of the same read) that started in it and
/// that `take` says yes to. Reports that started in an earlier read are not
/// offered.
#[must_use]
pub fn pass(bytes: &[u8], reports: &[Report], mut take: impl FnMut(&Report) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for r in reports {
        let Some(start) = r.start else {
            continue;
        };
        if start < from || r.end > bytes.len() || start > r.end || !take(r) {
            continue;
        }
        out.extend_from_slice(&bytes[from..start]);
        from = r.end;
    }
    out.extend_from_slice(&bytes[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{Kind, Report, Watch, pass};

    fn report(kind: Kind, col: u16, row: u16, start: Option<usize>, end: usize) -> Report {
        Report {
            kind,
            col,
            row,
            modified: false,
            start,
            end,
        }
    }

    #[test]
    fn motion_presses_and_releases_are_found_where_they_are() {
        let bytes = b"a\x1b[<35;10;4M\x1b[<0;3;2Mb\x1b[<0;3;2m\x1b[<32;4;2M";
        let found = Watch::new().feed(bytes);
        assert_eq!(
            found,
            vec![
                report(Kind::Move(None), 9, 3, Some(1), 12),
                report(Kind::Press(0), 2, 1, Some(12), 21),
                report(Kind::Release(Some(0)), 2, 1, Some(22), 31),
                report(Kind::Move(Some(0)), 3, 1, Some(31), 41),
            ]
        );
        // Nothing is taken: every byte passes.
        assert_eq!(pass(bytes, &found, |_| false), bytes.to_vec());
        // The press and its release taken: the rest passes in order.
        let left = pass(bytes, &found, |r| {
            matches!(r.kind, Kind::Press(_) | Kind::Release(_))
        });
        assert_eq!(left, b"a\x1b[<35;10;4Mb\x1b[<32;4;2M".to_vec());
    }

    #[test]
    fn the_wheel_and_modifiers_are_told_apart() {
        let found = Watch::new().feed(b"\x1b[<64;1;1M\x1b[<65;1;1M\x1b[<4;2;2M\x1b[<128;1;1M");
        let kinds: Vec<(Kind, bool)> = found.iter().map(|r| (r.kind, r.modified)).collect();
        assert_eq!(
            kinds,
            vec![
                (Kind::Other, false),
                (Kind::Other, false),
                (Kind::Press(0), true),
                (Kind::Other, false),
            ]
        );
    }

    #[test]
    fn a_report_cut_by_a_read_is_watched_but_has_no_start() {
        let mut w = Watch::new();
        assert_eq!(w.feed(b"x\x1b[<35;1"), Vec::new());
        assert_eq!(
            w.feed(b"0;4Mz"),
            vec![report(Kind::Move(None), 9, 3, None, 4)]
        );
        // So it is never left out.
        let bytes = b"0;4Mz";
        let cut = report(Kind::Move(None), 9, 3, None, 4);
        assert_eq!(pass(bytes, &[cut], |_| true), bytes.to_vec());
    }

    #[test]
    fn keys_pastes_and_other_sequences_are_not_reports() {
        let bytes = b"\x1b[A\x1b[1;5C\x1bOP\x1b[<1;2;3x\x1b[<;2;3M\x1b[<1;0;3M\x1b[<1;2;3;4M\
                      \x1b[200~\x1b[<0;1;1M\x1b[201~\x1b[<0;5;6M\x1b[<0;1\x1b[<0;7;8M\x1bx";
        let found = Watch::new().feed(bytes);
        let cells: Vec<(u16, u16)> = found.iter().map(|r| (r.col, r.row)).collect();
        assert_eq!(cells, vec![(4, 5), (6, 7)]);
        // A sequence with too many parameters is read to its end and
        // dropped.
        let long = [
            b"\x1b[<".to_vec(),
            vec![b'1'; 40],
            b";1;1M\x1b[<0;2;2M".to_vec(),
        ]
        .concat();
        let found = Watch::new().feed(&long);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].col, found[0].row), (1, 1));
    }

    #[test]
    fn huge_numbers_saturate() {
        let found = Watch::new().feed(b"\x1b[<0;99999999999;70000M");
        assert_eq!((found[0].col, found[0].row), (u16::MAX, u16::MAX));
    }
}
