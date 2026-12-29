//! Property tests ADR-009 promises: random text from a hostile character
//! pool through every text path this crate owns. Nothing panics and nothing
//! that can drive a terminal or hide text comes out. A small deterministic
//! generator keeps the crate free of new dependencies and names the seed of
//! any failure.

use tiles_intent::text::is_unsafe_char;
use tiles_term::{block, detect, fallback, sanitize};

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
}

/// Characters chosen to break parsers: controls, escapes, bidi and tag
/// characters, wide and combining characters, and the block's own syntax.
const POOL: &[char] = &[
    'a',
    'Z',
    '0',
    '9',
    ' ',
    '[',
    ']',
    ':',
    '/',
    't',
    'i',
    'l',
    'e',
    'f',
    '\u{1b}',
    '\u{7}',
    '\u{0}',
    '\u{7f}',
    '\u{9b}',
    '\u{9c}',
    '\u{9d}',
    '\u{90}',
    '\n',
    '\r',
    '\t',
    '\u{202e}',
    '\u{2066}',
    '\u{2028}',
    '\u{2029}',
    '\u{200f}',
    '\u{61c}',
    '\u{E0049}',
    '\u{E007F}',
    '\u{feff}',
    '\u{301}',
    '本',
    '✅',
    '\u{10EEEE}',
    '\u{fffd}',
    '…',
];

fn text(rng: &mut XorShift, max: usize) -> String {
    (0..rng.below(max))
        .map(|_| POOL[rng.below(POOL.len())])
        .collect()
}

fn plain(s: &str) -> bool {
    !s.chars().any(is_unsafe_char)
}

#[test]
fn random_text_through_every_path_comes_out_plain() {
    for seed in 1..=3_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let s = text(&mut rng, 120);
        let max = rng.below(200);
        let line = sanitize::line(&s, max);
        assert!(plain(&line), "seed {seed}: line {line:?}");
        assert!(line.chars().count() <= max.max(1), "seed {seed}");
        let lines = sanitize::lines(&s);
        assert!(lines.lines().all(plain), "seed {seed}: lines {lines:?}");
        let values: Vec<fallback::Value> = (0..rng.below(20))
            .map(|n| fallback::Value {
                text: text(&mut rng, 40),
                highlighted: n % 3 == 0,
                series: (n % 2 == 0).then(|| format!("s{}", n % 4)),
            })
            .collect();
        for l in fallback::summary(&s, &values, seed % 2 == 0, &text(&mut rng, 40)) {
            assert!(plain(&l), "seed {seed}: summary {l:?}");
        }
        let rows = u16::try_from(rng.below(120)).unwrap();
        let cols = rng.below(300);
        for l in block::lines("a1b2c3", rows, &s, cols) {
            assert!(plain(&l), "seed {seed}: block {l:?}");
        }
    }
}

#[test]
fn random_screens_never_panic_the_block_parser() {
    for seed in 1..=3_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let mut row: Vec<char> = text(&mut rng, 160).chars().collect();
        if rng.below(2) == 0 {
            let at = rng.below(row.len() + 1);
            let token = format!("[tile:a1b2c3 {:02}/{:02}]", rng.below(120), rng.below(120));
            let cut = rng.below(token.len() + 1);
            row.splice(at..at, token.chars().take(cut));
        }
        for t in block::find(&row) {
            assert!(t.col < row.len(), "seed {seed}");
            assert!(block::is_card_id(&t.id), "seed {seed}");
        }
        if let Some(at) = block::partial(&row) {
            assert!(at < row.len(), "seed {seed}");
        }
    }
}

/// [`block::find`] as it was when it built a string at every column: the
/// tokens as (id, row, rows, column).
fn find_by_strings(cells: &[char]) -> Vec<(String, u16, u16, usize)> {
    const SHAPE: &str = "[tile:hhhhhh dd/dd]";
    let mut out = Vec::new();
    let mut i = 0;
    while i + block::TOKEN_LEN <= cells.len() {
        let text: String = cells[i..i + block::TOKEN_LEN].iter().collect();
        let shaped = text.chars().zip(SHAPE.chars()).all(|(c, s)| match s {
            'h' => c.is_ascii_digit() || ('a'..='f').contains(&c),
            'd' => c.is_ascii_digit(),
            s => c == s,
        });
        let token = shaped
            .then(|| (text[13..15].parse::<u16>(), text[16..18].parse::<u16>()))
            .and_then(|(row, rows)| Some((row.ok()?, rows.ok()?)))
            .filter(|(row, rows)| *row >= 1 && row <= rows);
        if let Some((row, rows)) = token {
            out.push((text[6..12].to_string(), row, rows, i));
            i += block::TOKEN_LEN;
        } else {
            i += 1;
        }
    }
    out
}

/// A row of text, brackets, whole, cut and spoiled tokens, with a wide
/// character's second half and a joined character as the painter gives them
/// to the parser (a space and a NUL).
fn token_row(rng: &mut XorShift) -> Vec<char> {
    let mut row = Vec::new();
    for _ in 0..rng.below(7) {
        match rng.below(6) {
            0 => row.extend(text(rng, 12).chars()),
            1 => row.extend(std::iter::repeat_n('[', rng.below(4))),
            2 => row.extend(['本', ' ', '\0']),
            kind => {
                // A row from 0 to one past the last.
                let rows = 1 + rng.below(40);
                let mut token: Vec<char> =
                    format!("[tile:a1b2c3 {:02}/{rows:02}]", rng.below(rows + 2))
                        .chars()
                        .collect();
                if kind == 3 {
                    token.truncate(rng.below(token.len() + 1));
                }
                if kind == 4 {
                    let at = rng.below(token.len());
                    token[at] = POOL[rng.below(POOL.len())];
                }
                row.extend(token);
            }
        }
    }
    row
}

#[test]
fn the_block_parser_finds_what_it_found_by_building_every_string() {
    let mut found = 0;
    for seed in 1..=100_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9FB2_1C65_1E98_DF25) | 1);
        let row = token_row(&mut rng);
        let now: Vec<_> = block::find(&row)
            .into_iter()
            .map(|t| (t.id, t.row, t.rows, t.col))
            .collect();
        assert_eq!(now, find_by_strings(&row), "seed {seed}: {row:?}");
        found += now.len();
    }
    assert!(found > 40_000, "only {found} tokens in all the rows");
}

#[test]
fn every_whole_token_is_found_once_and_nothing_else_is() {
    for seed in 1..=10_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) | 1);
        let row = token_row(&mut rng);
        let found = block::find(&row);
        // What is found reads as that token, and no two overlap.
        for t in &found {
            let wanted = format!("[tile:{} {:02}/{:02}]", t.id, t.row, t.rows);
            let there: String = row[t.col..t.col + block::TOKEN_LEN].iter().collect();
            assert_eq!(there, wanted, "seed {seed}");
            assert!((1..=t.rows).contains(&t.row), "seed {seed}: {t:?}");
        }
        for w in found.windows(2) {
            assert!(w[0].col + block::TOKEN_LEN <= w[1].col, "seed {seed}");
        }
        // A token holds one `[`, its first, so no two can overlap and every
        // whole one is found.
        let whole = (0..row.len().saturating_sub(block::TOKEN_LEN - 1))
            .filter(|at| {
                let there: String = row[*at..at + block::TOKEN_LEN].iter().collect();
                (1..=block::MAX_ROWS).any(|rows| {
                    there.ends_with(&format!("/{rows:02}]"))
                        && (1..=rows).any(|r| there == format!("[tile:a1b2c3 {r:02}/{rows:02}]"))
                })
            })
            .collect::<Vec<_>>();
        // `token_row` spoils tokens with pool characters, so another id can
        // stand in one.
        let ours: Vec<usize> = found
            .iter()
            .filter(|t| t.id == "a1b2c3")
            .map(|t| t.col)
            .collect();
        assert_eq!(ours, whole, "seed {seed}: {row:?}");
    }
}

#[test]
fn random_replies_never_panic_the_reply_parser() {
    for seed in 1..=3_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1);
        let pieces: [&[u8]; 10] = [
            b"\x1b_Gi=31;OK\x1b\\",
            b"\x1bP>|WarpTerminal\x1b\\",
            b"\x1b[6;32;16t",
            b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\",
            b"\x1b[?62;4c",
            b"\x1b",
            b"\xff\xfe",
            b"\x1bP>|\x1b]52;c;x\x07\x1b\\",
            b"9999999999999999999;",
            b"\x1b[12;40R",
        ];
        let bytes: Vec<u8> = (0..rng.below(12))
            .flat_map(|_| {
                let p = pieces[rng.below(pieces.len())];
                p[..rng.below(p.len() + 1)].to_vec()
            })
            .collect();
        let replies = detect::Replies::parse(&bytes);
        if let Some(name) = &replies.xtversion {
            assert!(plain(name), "seed {seed}: {name:?}");
        }
    }
}

#[test]
fn random_input_never_panics_the_pane_parser_and_reads_the_same_in_any_split() {
    use tiles_term::input::Parser;
    for seed in 1..=3_000u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let pieces: [&[u8]; 17] = [
            b"\x1b[200~",
            b"\x1b[201~",
            b"\x1b[<34;12;7M",
            b"\r\t\x7f\x1b[D\x1bOC",
            b"caf\xc3\xa9 \xe2\x82\xac \xf0\x9f\x98\x80",
            b"\x1b[<35;1200;700M",
            b"\x1b[<0;1;1m",
            b"\x1b[<64;3;3M",
            b"\x1b[?1016;2$y",
            b"\x1b[6;32;16t",
            b"\x1b[?62;22c",
            b"\x1b_Gi=31;OK\x1b\\",
            b"\x1b]11;rgb:0/0/0\x07",
            b"\x1b",
            b"\x03q",
            b"\xff\xfe\x9b",
            b"99999999999999;",
        ];
        let bytes: Vec<u8> = (0..rng.below(16))
            .flat_map(|_| {
                let p = pieces[rng.below(pieces.len())];
                p[..rng.below(p.len() + 1)].to_vec()
            })
            .collect();
        let whole = Parser::new().parse(&bytes);
        let cut = rng.below(bytes.len() + 1);
        let mut split = Parser::new();
        let mut events = split.parse(&bytes[..cut]);
        events.extend(split.parse(&bytes[cut..]));
        assert_eq!(whole, events, "seed {seed}");
    }
}
