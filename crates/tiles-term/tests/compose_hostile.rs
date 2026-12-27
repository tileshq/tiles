//! A hostile reader's pass over the composed path: what an agent's bytes, a
//! terminal's answers and card files can make Tiles write, hide, keep or
//! spend. A test that is ignored is a finding that still stands; its message
//! says which. Run them with `--ignored`.
#![cfg(feature = "compose")]

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::{LONGEST, MOST, STALL, STEADY};
use tiles_term::compose::types::{Art, CardId};
use tiles_term::compose::{Cell, Memory as _, sink};
use tiles_term::kitty;

/// Cards by id, 20 columns by `rows`.
#[derive(Default)]
struct Cards {
    known: HashMap<String, u16>,
    asked: u32,
    png: usize,
    fresh: Vec<CardId>,
}

fn image(id: &str) -> CardId {
    tiles_term::compose::card_id(id).unwrap_or(1)
}

impl Art for Cards {
    fn png(&mut self, _: CardId, step: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![step; self.png.max(16)])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        let rows = self.known.iter().find(|(id, _)| image(id) == card)?.1;
        Some((20, *rows))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.asked += 1;
        let rows = *self.known.get(id)?;
        Some(Card {
            id: image(id),
            cols: 20,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// A session with the terminal it writes to.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    seen: vt100::Parser,
    out: Vec<u8>,
    now: Duration,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl Lab {
    fn new(rows: u16, cols: u16) -> Self {
        Self::of_session(rows, cols, 7)
    }
    /// [`Lab::new`] of session `session`, in kitty.
    fn of_session(rows: u16, cols: u16, session: u64) -> Self {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 10, session, &facts);
        let mut pipe = Pipe::new((rows, cols), facts, sink, None);
        pipe.scene.entrance(Some((10, 50)), 8);
        Self {
            pipe,
            cards: Cards::default(),
            seen: vt100::Parser::new(rows, cols, 0),
            out: Vec::new(),
            now: Duration::ZERO,
        }
    }
    fn know(mut self, id: &str, rows: u16) -> Self {
        self.cards.known.insert(id.into(), rows);
        self
    }
    fn feed(&mut self, bytes: impl AsRef<[u8]>) -> &mut Self {
        let e = self.pipe.feed(bytes.as_ref(), self.now);
        self.seen.process(&e.to_terminal);
        self.out.extend(e.to_terminal);
        self
    }
    /// Frames for `by`, every 10 ms.
    fn run(&mut self, by: Duration) -> &mut Self {
        let end = self.now + by;
        while self.now < end {
            self.now += ms(10);
            if self.pipe.due().is_some_and(|d| d <= self.now) {
                let bytes = self.pipe.frame(&mut self.cards, self.now);
                self.seen.process(&bytes);
                self.out.extend(bytes);
            }
        }
        self
    }
}

/// A block in a bare stream is as tall as its view when its rows, as its
/// tokens tell, are as many as the screen's: nothing under it stays, so its
/// view is the whole screen. Such a block is held until its last row however
/// long it is typed (its place would be a blank screen, and as far as it is
/// typed it would come a row at a time), but a row every 6.1 s has stalled:
/// it is held [`STALL`] at most, then never again. A block shorter than its
/// view, 10, 20 or 40 rows in 60 or 10 in 24, is held [`MOST`], or [`STEADY`]
/// after the row that came before it; a row every 0.9 s until [`LONGEST`].
/// Then never again.
#[test]
fn a_block_dripped_row_by_row_holds_the_screen_no_longer_than_its_limit() {
    let cases = [
        (24, 40, 6100, STALL),
        (24, 10, 3900, MOST + STEADY),
        (60, 10, 3900, MOST + STEADY),
        (60, 20, 3900, MOST + STEADY),
        (60, 40, 3900, MOST + STEADY),
        (60, 40, 900, LONGEST),
    ];
    for (rows, card, every, limit) in cases {
        let mut lab = Lab::new(rows, 80).know("a1b2c3", card);
        lab.feed("one\r\ntwo\r\nthree\r\n");
        lab.run(ms(200));
        let mut held = Duration::ZERO;
        for n in 1..card {
            lab.feed(format!("[tile:a1b2c3 {n:02}/{card:02}]\r\n"));
            for _ in 0..every / 100 {
                lab.run(ms(100));
                if lab.pipe.shown().is_some_and(|f| f.held) {
                    held += ms(100);
                }
            }
        }
        let at = format!("{card} rows in {rows}, a row every {every} ms: held for {held:?}");
        assert!(held >= MOST && held <= limit + ms(100), "{at}");
        println!("{at}");
    }
}

/// A block as tall as its view, dripped a row every 5.9 s, just inside its
/// stall: held until its last row, and no longer than its rows' count of
/// stalls, the only bound on such a hold.
#[test]
fn a_tall_block_dripped_just_inside_its_stall_is_held_no_longer_than_its_rows() {
    let (card, every) = (40u16, 5900u64);
    let mut lab = Lab::new(24, 80).know("a1b2c3", card);
    lab.feed("one\r\ntwo\r\nthree\r\n");
    lab.run(ms(200));
    let mut held = Duration::ZERO;
    for n in 1..=card {
        lab.feed(format!("[tile:a1b2c3 {n:02}/{card:02}]\r\n"));
        for _ in 0..every / 100 {
            lab.run(ms(100));
            if lab.pipe.shown().is_some_and(|f| f.held) {
                held += ms(100);
            }
        }
    }
    let rows = Duration::from_millis(every) * u32::from(card - 1);
    assert!(held >= rows && held <= rows + STALL, "held for {held:?}");
}

/// A block as tall as its view whose last row the stream rewrites every 2 s,
/// half a token and back, and never a row further, for a minute: no row
/// grew, so it is held [`STALL`] after its furthest row at most, then never
/// again. A rewritten row is no growth.
#[test]
fn a_tall_block_whose_last_row_is_rewritten_is_held_no_longer_than_its_stall() {
    let mut lab = Lab::new(24, 80).know("a1b2c3", 40);
    lab.feed("one\r\ntwo\r\nthree\r\n");
    lab.run(ms(200));
    for n in 1..=5 {
        lab.feed(format!("[tile:a1b2c3 {n:02}/40]\r\n"));
        lab.run(ms(100));
    }
    let (mut held, mut since) = (Duration::ZERO, false);
    for i in 0..30 {
        if i % 2 == 0 {
            lab.feed("\x1b[1A\r\x1b[2K[tile:a1b2c3 0");
        } else {
            lab.feed("\r\x1b[2K[tile:a1b2c3 05/40]\r\n");
        }
        for _ in 0..20 {
            lab.run(ms(100));
            let now = lab.pipe.shown().is_some_and(|f| f.held);
            assert!(!(since && now), "held again at {:?}", lab.now);
            since |= held > Duration::ZERO && !now;
            if now {
                held += ms(100);
            }
        }
    }
    assert!(held >= MOST && held <= STALL + ms(100), "held for {held:?}");
}

/// A block shorter than its view in a bare stream, a row every 3.9 s: once
/// its hold is over its place shows blank until it is whole, never the card
/// as far as it is typed, a row at a time; with its last row the card comes
/// whole, entering. Its place is not the whole view: nothing under it
/// stands, and the view is the screen.
#[test]
fn a_block_shorter_than_its_view_in_a_bare_stream_shows_its_place_blank_after_its_hold() {
    for (rows, card) in [(60u16, 10u16), (60, 20), (24, 10)] {
        let mut lab = Lab::new(rows, 80).know("a1b2c3", card);
        lab.feed("one\r\ntwo\r\nthree\r\n");
        lab.run(ms(200));
        let (mut held, mut over) = (false, false);
        for n in 1..card {
            lab.feed(format!("[tile:a1b2c3 {n:02}/{card:02}]\r\n"));
            for _ in 0..39 {
                lab.run(ms(100));
                let f = lab.pipe.shown().expect("a frame");
                held |= f.held;
                over |= held && !f.held;
                assert!(
                    !over || f.bands.is_empty(),
                    "{card} rows in {rows}, row {n}: the card as typed"
                );
            }
        }
        assert!(over, "{card} rows in {rows}: held to the end");
        lab.feed(format!("[tile:a1b2c3 {card:02}/{card:02}]\r\n"));
        lab.run(ms(100));
        let f = lab.pipe.shown().expect("a frame");
        assert_eq!(f.bands.len(), 1, "{card} rows in {rows}");
        let b = &f.bands[0];
        assert!(
            b.step < b.steps,
            "{card} rows in {rows}: settled, no entrance"
        );
    }
}

/// A block as tall as its view, held, then the agent's synchronized update
/// left open past the pipe's wait with the block's last rows in it, a frame
/// read then, and the update's end alone in the next read: the next frame
/// shows the agent's whole screen, the card whole, not the held screen read
/// half-drawn until the hold's stall.
#[test]
fn a_tall_block_whose_update_ends_alone_after_a_half_drawn_read_shows_its_card() {
    let card = 40u16;
    let mut lab = Lab::new(24, 80).know("a1b2c3", card);
    lab.feed("one\r\ntwo\r\nthree\r\n");
    lab.run(ms(200));
    for n in 1..30 {
        lab.feed(format!("[tile:a1b2c3 {n:02}/{card:02}]\r\n"));
        lab.run(ms(100));
    }
    assert!(lab.pipe.shown().is_some_and(|f| f.held), "held");
    lab.feed("\x1b[?2026h");
    for n in 30..=card {
        lab.feed(format!("[tile:a1b2c3 {n:02}/{card:02}]\r\n"));
    }
    lab.run(ms(1100));
    let f = lab.pipe.shown().expect("a frame");
    assert!(f.held, "the half-drawn screen read is held");
    lab.feed("\x1b[?2026l");
    lab.run(ms(1000));
    let f = lab.pipe.shown().expect("a frame");
    assert!(!f.held, "held past the update's end");
    assert_eq!(f.bands.len(), 1, "the card whole");
}

// Which card is drawn.

/// A block of card `id`, `rows` rows.
fn block(id: &str, rows: u16) -> String {
    let mut out = String::new();
    for n in 1..=rows {
        let _ = write!(out, "[tile:{id} {n:02}/{rows:02}]\r\n");
    }
    out
}

/// The colours of the placeholder cells on screen: each names a picture.
fn pictures_named(seen: &vt100::Parser) -> BTreeSet<(u8, u8, u8)> {
    let screen = seen.screen();
    let (rows, cols) = screen.size();
    let mut out = BTreeSet::new();
    for (row, col) in (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))) {
        let Some(cell) = screen.cell(row, col) else {
            continue;
        };
        if let (true, vt100::Color::Rgb(r, g, b)) = (
            cell.contents().starts_with(kitty::PLACEHOLDER),
            cell.fgcolor(),
        ) {
            out.insert((r, g, b));
        }
    }
    out
}

/// The image ids that `out` sends a picture or a frame of one under.
fn pictures_sent(out: &[u8]) -> BTreeSet<u32> {
    let text = String::from_utf8_lossy(out);
    let mut ids = BTreeSet::new();
    for command in text.split("\x1b_G").skip(1) {
        let keys = command.split([';', '\x1b']).next().unwrap_or_default();
        let key = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
        };
        if matches!(key("a"), Some("T" | "t" | "f"))
            && let Some(id) = key("i").and_then(|i| i.parse().ok())
        {
            ids.insert(id);
        }
    }
    ids
}

/// Two cards whose ids differ only in the low bit of a byte are two
/// pictures, each its own.
#[test]
fn two_cards_never_share_a_picture() {
    let mut lab = Lab::new(24, 80).know("5fab86", 3).know("5fab87", 3);
    lab.feed(format!(
        "{}between\r\n{}after\r\n",
        block("5fab86", 3),
        block("5fab87", 3)
    ));
    lab.run(ms(3000));
    let shown = lab.pipe.shown().unwrap();
    let cards: BTreeSet<CardId> = shown.bands.iter().map(|b| b.card).collect();
    assert_eq!(cards.len(), 2, "{:?}", shown.bands);
    assert_eq!(pictures_named(&lab.seen).len(), 2);
}

/// A later session in the same window draws the same card under pictures
/// of its own: none it sends repaints an earlier session's, which the
/// window keeps after a `kill -9` (SECURITY.md: a card from one session
/// shown in another).
#[test]
fn a_later_session_sends_no_picture_under_an_earlier_ones_id() {
    let run = |session| {
        let mut lab = Lab::of_session(24, 80, session).know("a1b2c3", 3);
        // New: its entrance goes too, as pictures of their own.
        lab.cards.fresh.push(image("a1b2c3"));
        lab.feed(format!("{}after\r\n", block("a1b2c3", 3)));
        lab.run(ms(3000));
        assert_eq!(pictures_named(&lab.seen).len(), 1, "session {session}");
        pictures_sent(&lab.out)
    };
    let (first, second) = (run(7), run(8));
    assert!(!first.is_empty() && !second.is_empty());
    assert!(
        first.is_disjoint(&second),
        "both send {:?}",
        first.intersection(&second).collect::<Vec<_>>()
    );
}

#[test]
fn a_card_no_session_made_is_never_drawn() {
    let mut lab = Lab::new(10, 60);
    lab.feed("[tile:abcdef 01/02] t\r\n[tile:abcdef 02/02]\r\n")
        .run(ms(200));
    assert!(!String::from_utf8_lossy(&lab.out).contains("\x1b_G"));
    assert_eq!(lab.pipe.shown().unwrap().bands.len(), 0);
}

// What ends the promise that no agent byte reaches the terminal.

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n.max(1) as u64).unwrap()
    }
}

const PIECES: &[&str] = &[
    "text ",
    "界",
    "e\u{301}",
    "\u{1f469}\u{200d}\u{1f4bb}",
    "\r",
    "\n",
    "\x08",
    "\t",
    "\x1b[H",
    "\x1b[2J",
    "\x1b[3J",
    "\x1b[K",
    "\x1b[1K",
    "\x1b[J",
    "\x1b[99;99H",
    "\x1b[65535;65535H",
    "\x1b[0;0H",
    "\x1b[65535A",
    "\x1b[65535B",
    "\x1b[65535C",
    "\x1b[65535D",
    "\x1b[65535P",
    "\x1b[65535L",
    "\x1b[65535M",
    "\x1b[65535X",
    "\x1b[65535S",
    "\x1b[65535T",
    "\x1b[2;5r",
    "\x1b[5;2r",
    "\x1b[65535;65535r",
    "\x1b[r",
    "\x1b[?6h",
    "\x1b[?6l",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b[?47h",
    "\x1b[?47l",
    "\x1b7",
    "\x1b8",
    "\x1bM",
    "\x1bD",
    "\x1bE",
    "\x1bc",
    "\x1b[?7l",
    "\x1b[?7h",
    "\x1b[9b",
    "\x1b(0",
    "\x1b(B",
    "\x0e",
    "\x0f",
    "\x1b[38;5;9m",
    "\x1b[7m",
    "\x1b[m",
    "\x1b[?2026h",
    "\x1b[?2026l",
    "\x1b[?25l",
    "[tile:a1b2c3 01/03] t\r\n",
    "[tile:a1b2c3 02/03]\r\n",
    "[tile:a1b2c3 03/03]\r\n",
    "[tile:",
    "[tile:ffffff 99/99]",
    "```tiles\r\n",
    "```\r\n",
    "tiles",
    "[",
    "…",
    "\x1b[6n",
];

/// Random sessions at `sizes`, with resizes; how often a panic was caught.
fn failures(sessions: u64, resize: bool) -> (u32, Option<u64>) {
    let (mut total, mut first) = (0, None);
    for seed in 1..=sessions {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let size = [(24, 80), (42, 120), (10, 20), (3, 10)][dice.roll(4)];
        let mut lab = Lab::new(size.0, size.1).know("a1b2c3", 3);
        for _ in 0..dice.roll(40) {
            if resize && dice.roll(12) == 0 {
                let rows = 1 + u16::try_from(dice.roll(50)).unwrap();
                let cols = 1 + u16::try_from(dice.roll(130)).unwrap();
                lab.pipe.resize(rows, cols, lab.now);
            }
            let mut bytes = Vec::new();
            for _ in 0..dice.roll(12) {
                bytes.extend_from_slice(PIECES[dice.roll(PIECES.len())].as_bytes());
            }
            let e = lab.pipe.feed(&bytes, lab.now);
            drop(e);
            lab.now += ms(50);
            let _ = lab.pipe.frame(&mut lab.cards, lab.now);
        }
        if lab.pipe.failures() > 0 {
            total += lab.pipe.failures();
            first.get_or_insert(seed);
        }
    }
    (total, first)
}

#[test]
fn an_agents_bytes_alone_never_fail_the_model() {
    let sessions = std::env::var("TILES_HOSTILE_SESSIONS").ok();
    let sessions = sessions.and_then(|n| n.parse().ok()).unwrap_or(20);
    let (bytes, seed) = failures(sessions, false);
    assert_eq!(bytes, 0, "seed {seed:?}");
    // With the person's own resizes; three of these and the agent's bytes
    // go to the terminal as they are (the hand-over).
    let (with, seed) = failures(sessions, true);
    println!("{sessions} sessions: {bytes} failures; with resizes {with}, first seed {seed:?}");
}

// Floods.

#[test]
#[ignore = "measures"]
fn costs() {
    // One line feed an update, every cell of its own colour.
    let (rows, cols) = (60u16, 200u16);
    let mut lab = Lab::new(rows, cols);
    let mut line = String::new();
    for n in 0..u32::from(cols) {
        let _ = write!(
            line,
            "\x1b[38;2;{};{};{}mx",
            n % 256,
            n * 7 % 256,
            n * 13 % 256
        );
    }
    for n in 0..rows {
        lab.feed(format!("\x1b[4{}m{line}\r\n", n % 8));
    }
    lab.run(ms(30));
    lab.out.clear();
    let at = Instant::now();
    for _ in 0..100 {
        lab.feed("\x1b[1;1H\x1bM");
        lab.run(ms(10));
    }
    println!(
        "scroll by one, 6+2 bytes in: {} bytes out, {:?} a frame",
        lab.out.len() / 100,
        at.elapsed() / 100
    );
    // 1 MB on one line; 1 MB of marker text.
    for (what, bytes) in [
        ("1 MB one line", "x".repeat(1 << 20)),
        ("1 MB of tokens", "[tile:a1b2c3 01/03]".repeat(1 << 20 >> 4)),
        ("1 MB of brackets", "[".repeat(1 << 20)),
        ("1 MB of wide", "界".repeat(350_000)),
        (
            "1 MB unfinished title",
            format!("\x1b]0;{}", "t".repeat(1 << 20)),
        ),
        (
            "1 MB line drawing",
            format!("\x1b(0{}", "q".repeat(1 << 20)),
        ),
        ("1 MB wrap off", format!("\x1b[?7l{}", "界".repeat(350_000))),
    ] {
        let mut lab = Lab::new(60, 200).know("a1b2c3", 3);
        let at = Instant::now();
        for chunk in bytes.as_bytes().chunks(65536) {
            lab.feed(chunk);
        }
        let fed = at.elapsed();
        let at = Instant::now();
        lab.run(ms(20));
        println!("{what}: feed {fed:?}, frame {:?}", at.elapsed());
    }
    // A screen of tokens of unknown cards.
    let mut lab = Lab::new(500, 1000);
    for y in 0..500 {
        let mut row = String::new();
        for x in 0..50 {
            let _ = write!(row, "[tile:{:06x} 01/09]", y * 50 + x);
        }
        lab.feed(format!("{row}\r\n"));
    }
    let at = Instant::now();
    lab.run(ms(10));
    println!(
        "25,000 tokens: {:?} a frame, {} cards looked for",
        at.elapsed(),
        lab.cards.asked
    );
}

fn rss() -> usize {
    let text = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    text.split_whitespace()
        .nth(1)
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0)
        * 4096
}

#[test]
#[ignore = "measures"]
fn memory() {
    let before = rss();
    let mut lab = Lab::new(50, 120);
    for n in 0..10_000u32 {
        let id = format!("{n:06x}");
        lab.cards.known.insert(id.clone(), 22);
        lab.cards.fresh.push(image(&id));
    }
    lab.cards.known = lab.cards.known.into_iter().collect();
    lab.cards.png = 16;
    let at = Instant::now();
    let bytes = lab.pipe.frame(&mut lab.cards, ms(10));
    println!(
        "10,000 cards at once: {:?}, one frame's bytes {} MB, RSS +{} MB",
        at.elapsed(),
        bytes.len() >> 20,
        rss().saturating_sub(before) >> 20
    );
    drop(bytes);
    let before = rss();
    let mut m = tiles_term::compose::memory::Vt100Memory::new(500, 1000);
    let line = "\u{1f469}\u{200d}\u{1f4bb}".repeat(500);
    for _ in 0..12_000 {
        m.feed(line.as_bytes());
        m.feed(b"\r\n");
    }
    println!(
        "12,000 kept lines of 1,000 columns of joined emoji: RSS +{} MB",
        rss().saturating_sub(before) >> 20
    );
    println!("a cell is {} bytes", std::mem::size_of::<Cell>());
}

#[test]
#[ignore = "measures"]
fn each_piece_alone() {
    for size in [(42u16, 120u16), (200, 400)] {
        let mut times: Vec<(Duration, &str)> = Vec::new();
        for piece in PIECES {
            let mut lab = Lab::new(size.0, size.1);
            lab.feed("x\r\n".repeat(usize::from(size.0)));
            let at = Instant::now();
            for _ in 0..3 {
                lab.feed(piece);
            }
            times.push((at.elapsed() / 3, piece));
        }
        times.sort();
        for (t, piece) in times.iter().rev().take(5) {
            println!("{size:?} {piece:?}: {t:?} each ({} bytes)", piece.len());
        }
    }
}

#[test]
fn no_short_sequence_holds_tiles() {
    for end in [
        '@', 'P', 'X', 'L', 'M', 'S', 'T', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'd', 'b', 'r',
    ] {
        let mut lab = Lab::new(42, 120);
        lab.feed("x\r\n".repeat(42));
        let at = Instant::now();
        lab.feed(format!("\x1b[65535{end}"));
        let took = at.elapsed();
        assert!(took < ms(100), "CSI 65535 {end}: {took:?}");
    }
}

#[test]
fn what_is_printed_at_the_end_is_text_alone() {
    let mut lab = Lab::new(10, 60);
    for piece in PIECES
        .iter()
        .filter(|p| !p.contains("1049h") && !p.contains("47h"))
    {
        lab.feed(piece);
    }
    lab.feed("\x1b[H\x1b[2J\u{202e}abc\u{9b}2J\x1b]0;t\x07\x1b]52;c;aGk=\x07\x1b_Ga=d\x1b\\end\r\n[tile:a1b2c3 01/03] t\r\n");
    lab.run(ms(50));
    let left = lab.pipe.leave();
    let at = left.windows(8).rposition(|w| w == b"\x1b[?1049l").unwrap();
    let tail = String::from_utf8(left[at + 8..].to_vec()).unwrap();
    let mut rest = tail.as_str();
    while let Some(n) = rest.find('\x1b') {
        let after = &rest[n + 1..];
        let end = after.find(|c: char| c.is_ascii_alphabetic()).unwrap();
        let own = ["[?7l", "[?7h", "[?2026l"].contains(&&after[..=end]);
        let sgr = after.starts_with('[') && after[..=end].ends_with('m');
        assert!(own || sgr, "{tail:?}");
        rest = &after[end + 1..];
    }
    assert!(
        !tail.contains(['\u{202e}', '\u{9b}']) && !tail.contains("[tile:"),
        "{tail:?}"
    );
    assert!(tail.contains("end"), "{tail:?}");
}
