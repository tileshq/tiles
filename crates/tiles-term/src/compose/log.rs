//! Reads and writes the replay log ([`Rec`]).

use super::types::{LOG_HEAD, Rec};

/// Bytes before a record's own: its kind, its time and its length.
const HEAD: usize = 1 + 8 + 4;

/// Writes a log.
#[derive(Debug)]
pub struct Writer<W: std::io::Write> {
    to: W,
    /// The last record's time.
    last: u64,
}

impl<W: std::io::Write> Writer<W> {
    /// Starts a log in `to` with [`LOG_HEAD`].
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn new(mut to: W) -> std::io::Result<Self> {
        to.write_all(LOG_HEAD)?;
        Ok(Self { to, last: 0 })
    }

    /// Adds `rec` at `micros` since the start; a time before the last
    /// record's is written as that one. Each record is one write, so a log
    /// cut by a kill ends in at most one part of a record.
    ///
    /// # Errors
    ///
    /// When it cannot be written, or is longer than the format can say.
    pub fn write(&mut self, micros: u64, rec: &Rec<'_>) -> std::io::Result<()> {
        let mut small = [0u8; 8];
        let (kind, body): (u8, &[u8]) = match *rec {
            Rec::Facts(b) => (b'f', b),
            Rec::Out(b) => (b'o', b),
            Rec::In(b) => (b'i', b),
            Rec::Resize { rows, cols } => {
                small[..2].copy_from_slice(&rows.to_le_bytes());
                small[2..4].copy_from_slice(&cols.to_le_bytes());
                (b'r', &small[..4])
            }
            Rec::Card { id, cols, rows } => {
                small[..4].copy_from_slice(&id.to_le_bytes());
                small[4..6].copy_from_slice(&cols.to_le_bytes());
                small[6..].copy_from_slice(&rows.to_le_bytes());
                (b'c', &small[..])
            }
            Rec::Exit(code) => {
                small[..4].copy_from_slice(&code.to_le_bytes());
                (b'x', &small[..4])
            }
        };
        let len = u32::try_from(body.len()).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "a record is too long")
        })?;
        self.last = self.last.max(micros);
        let mut out = Vec::with_capacity(HEAD + body.len());
        out.push(kind);
        out.extend_from_slice(&self.last.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(body);
        self.to.write_all(&out)
    }
}

/// The records of `log` with their times, in order; stops at the first that
/// is not whole. A time that goes back is read as the one before it.
pub fn read(log: &[u8]) -> impl Iterator<Item = (u64, Rec<'_>)> {
    let mut rest = log.strip_prefix(LOG_HEAD).unwrap_or_default();
    let mut last = 0;
    std::iter::from_fn(move || {
        let (rec, micros, after) = record(rest)?;
        rest = after;
        last = last.max(micros);
        Some((last, rec))
    })
}

/// The record `log` starts with, its time and what follows it.
fn record(log: &[u8]) -> Option<(Rec<'_>, u64, &[u8])> {
    let (head, rest) = log.split_at_checked(HEAD)?;
    let micros = u64::from_le_bytes(head[1..9].try_into().ok()?);
    let len = u32::from_le_bytes(head[9..].try_into().ok()?);
    let (body, after) = rest.split_at_checked(usize::try_from(len).ok()?)?;
    let pair = |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?));
    let rec = match (head[0], body.len()) {
        (b'f', _) => Rec::Facts(body),
        (b'o', _) => Rec::Out(body),
        (b'i', _) => Rec::In(body),
        (b'r', 4) => Rec::Resize {
            rows: pair(0)?,
            cols: pair(2)?,
        },
        (b'c', 8) => Rec::Card {
            id: u32::from_le_bytes(body[..4].try_into().ok()?),
            cols: pair(4)?,
            rows: pair(6)?,
        },
        (b'x', 4) => Rec::Exit(i32::from_le_bytes(body.try_into().ok()?)),
        _ => return None,
    };
    Some((rec, micros, after))
}

/// The first line of a log as text.
const TEXT_HEAD: &str = "TILESLOG 1 text\n";

/// A log as lines a patch can carry and a person can read: a record a line,
/// its kind, its time and its bytes, the printable ones as they are.
#[must_use]
pub fn to_text(log: &[u8]) -> String {
    let mut out = TEXT_HEAD.to_string();
    let mut rest = log.strip_prefix(LOG_HEAD).unwrap_or_default();
    while let Some((_, micros, after)) = record(rest) {
        let body = &rest[HEAD..rest.len() - after.len()];
        out.push(char::from(rest[0]));
        out.push(' ');
        out.push_str(&micros.to_string());
        out.push(' ');
        for b in body {
            match b {
                b'\\' => out.push_str("\\\\"),
                b' '..=b'~' => out.push(char::from(*b)),
                b => {
                    out.push('\\');
                    out.push(char::from(HEX[usize::from(b >> 4)]));
                    out.push(char::from(HEX[usize::from(b & 15)]));
                }
            }
        }
        out.push('\n');
        rest = after;
    }
    out
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// The log [`to_text`] wrote; `None` for anything else.
#[must_use]
pub fn from_text(text: &[u8]) -> Option<Vec<u8>> {
    let lines = text.strip_prefix(TEXT_HEAD.as_bytes())?;
    let mut out = LOG_HEAD.to_vec();
    for line in lines.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let mut parts = line.splitn(3, |b| *b == b' ');
        let [kind] = *parts.next()? else {
            return None;
        };
        let micros: u64 = std::str::from_utf8(parts.next()?).ok()?.parse().ok()?;
        let mut body = Vec::new();
        let mut bytes = parts.next()?.iter().copied();
        while let Some(b) = bytes.next() {
            if b != b'\\' {
                body.push(b);
                continue;
            }
            let first = bytes.next()?;
            if first == b'\\' {
                body.push(first);
                continue;
            }
            let digit = |b: u8| char::from(b).to_digit(16);
            let byte = digit(first)? * 16 + digit(bytes.next()?)?;
            body.push(u8::try_from(byte).ok()?);
        }
        out.push(kind);
        out.extend_from_slice(&micros.to_le_bytes());
        out.extend_from_slice(&u32::try_from(body.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&body);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(u64, Rec<'_>); 8] = [
        (0, Rec::Facts(b"{\"keyboard\":true}")),
        (
            5,
            Rec::Resize {
                rows: 42,
                cols: 300,
            },
        ),
        (5, Rec::Out(b"\x1b[?1049h\x00\xff\n")),
        (9, Rec::In(b"a")),
        (12, Rec::Out(b"")),
        (
            1 << 40,
            Rec::Card {
                id: 0xdead_beef,
                cols: 60,
                rows: 22,
            },
        ),
        (1 << 41, Rec::Exit(-9)),
        (1 << 41, Rec::Exit(143)),
    ];

    fn write(recs: &[(u64, Rec<'_>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut log = Writer::new(&mut out).expect("a log");
        for (at, rec) in recs {
            log.write(*at, rec).expect("a record");
        }
        out
    }

    #[test]
    fn a_log_written_and_read_back_is_equal() {
        assert_eq!(read(&write(&ALL)).collect::<Vec<_>>(), ALL);
    }

    #[test]
    fn a_log_as_text_is_lines_of_ascii_and_the_same_log() {
        let log = write(&ALL);
        let text = to_text(&log);
        assert!(text.is_ascii() && text.lines().count() == ALL.len() + 1);
        assert!(text.contains("\no 5 \\1b[?1049h\\00\\ff\\0a\n"), "{text}");
        assert_eq!(from_text(text.as_bytes()), Some(log));
        let back = write(&[(1, Rec::Out(b"a\\b \\5c"))]);
        assert_eq!(from_text(to_text(&back).as_bytes()), Some(back));
        for bad in [
            "",
            "TILESLOG 1\n",
            "TILESLOG 1 text\no x a\n",
            "TILESLOG 1 text\no 1 \\g0\n",
            "TILESLOG 1 text\no 1 \\5\n",
            "TILESLOG 1 text\nout 1 a\n",
        ] {
            assert_eq!(from_text(bad.as_bytes()), None, "{bad:?}");
        }
    }

    #[test]
    fn the_bytes_are_the_format_s() {
        let log = write(&[(258, Rec::Resize { rows: 24, cols: 80 })]);
        let want = b"TILESLOG 1\nr\x02\x01\0\0\0\0\0\0\x04\0\0\0\x18\0\x50\0";
        assert_eq!(log, want);
    }

    #[test]
    fn times_never_go_back() {
        let recs = [
            (7, Rec::Out(b"a")),
            (3, Rec::Out(b"b")),
            (8, Rec::Out(b"c")),
        ];
        let log = write(&recs);
        let times: Vec<u64> = read(&log).map(|(t, _)| t).collect();
        assert_eq!(times, [7, 7, 8]);
        // A log another hand wrote.
        let mut log = write(&recs[..1]);
        let at = log.len();
        log.extend_from_slice(&write(&[(3, Rec::Out(b"b"))])[LOG_HEAD.len()..]);
        assert_eq!(log[at], b'o');
        assert_eq!(read(&log).map(|(t, _)| t).collect::<Vec<_>>(), [7, 7]);
    }

    #[test]
    fn a_log_cut_anywhere_gives_its_whole_records_and_no_more() {
        let log = write(&ALL);
        let mut counts = Vec::new();
        for cut in 0..=log.len() {
            let got: Vec<_> = read(&log[..cut]).collect();
            assert_eq!(got, ALL[..got.len()]);
            counts.push(got.len());
        }
        assert!(counts.is_sorted());
        assert_eq!(counts.last(), Some(&ALL.len()));
    }

    #[test]
    fn what_is_not_a_log_or_a_record_ends_it() {
        assert_eq!(read(b"").count(), 0);
        assert_eq!(read(b"TILESLOG 2\no").count(), 0);
        let mut log = write(&ALL[..2]);
        for bad in [
            // An unknown kind, a size of three bytes, a length past the end.
            &b"?\0\0\0\0\0\0\0\0\0\0\0\0"[..],
            b"r\0\0\0\0\0\0\0\0\x03\0\0\0abc",
            b"o\0\0\0\0\0\0\0\0\xff\xff\xff\xffabc",
        ] {
            let at = log.len();
            log.extend_from_slice(bad);
            assert_eq!(read(&log).count(), 2, "{bad:?}");
            log.truncate(at);
        }
    }
}
