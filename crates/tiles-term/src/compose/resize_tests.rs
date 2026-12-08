//! A resize told while a block is half typed and while it is held: the
//! memory terminal and the scene together, through the whole pipe.

use std::fmt::Write as _;
use std::time::Duration;

use crate::block;
use crate::compose::facts::Facts;
use crate::compose::frame::Card;
use crate::compose::pipe::{Deck, Pipe};
use crate::compose::scene::When;
use crate::compose::sink::precut::Precut;
use crate::compose::types::{Art, CardId, Frame};

const ROWS: u16 = 9;

/// The one card, of this many rows.
struct One(u16);

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1, 2, 3])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((30, self.0))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "5fab86").then_some(Card {
            id: 7,
            cols: 30,
            rows: self.0,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        Vec::new()
    }
}

/// The agent's whole screen at `size` with `typed` characters of the block
/// in: its conversation scrolled to its end, an input box on the last rows.
fn agent(size: (u16, u16), typed: usize) -> Vec<u8> {
    agent_of(size, typed, ROWS)
}

/// The same, of a card of `card` rows.
fn agent_of((rows, cols): (u16, u16), typed: usize, card: u16) -> Vec<u8> {
    let mut talk: Vec<String> = (1..=30).map(|n| format!("talk {n}")).collect();
    talk.extend(["Here it is.".to_string(), "```tiles".to_string()]);
    let whole = block::lines("5fab86", card, "", 30).join("\n") + "\n```\nand the reply goes on.";
    talk.extend(
        whole
            .chars()
            .take(typed)
            .collect::<String>()
            .split('\n')
            .map(str::to_string),
    );
    let room = usize::from(rows.saturating_sub(3)).max(1);
    let skip = talk.len().saturating_sub(room);
    let mut out = "\x1b[?2026h\x1b[?25l".to_string();
    for (y, line) in talk
        .iter()
        .skip(skip)
        .chain(std::iter::repeat_n(&String::new(), room))
        .take(room)
        .enumerate()
    {
        let cut: String = line.chars().take(usize::from(cols) - 1).collect();
        let _ = write!(out, "\x1b[{};1H{cut}\x1b[K", y + 1);
    }
    let _ = write!(
        out,
        "\x1b[{};1H\x1b[K\x1b[{};1H> box\x1b[K\x1b[{};1Hfoot\x1b[K\x1b[{};6H\x1b[?25h\x1b[?2026l",
        room + 1,
        room + 2,
        room + 3,
        room + 2
    );
    out.into_bytes()
}

/// The terminal's screen as text.
fn shown(terminal: &vt100::Parser) -> String {
    let (_, cols) = terminal.screen().size();
    terminal
        .screen()
        .rows(0, cols)
        .collect::<Vec<_>>()
        .join("\n")
}

struct Seen {
    pipe: Pipe,
    /// The card's rows.
    card: u16,
    terminal: vt100::Parser,
    now: u64,
    what: String,
}

impl Seen {
    fn new(size: (u16, u16)) -> Self {
        let mut s = Self {
            pipe: Pipe::new(size, Facts::default(), Box::new(Precut::new(0)), None),
            card: ROWS,
            terminal: vt100::Parser::new(size.0, size.1, 0),
            now: 0,
            what: String::new(),
        };
        s.feed(b"\x1b[?1049h", 0);
        s
    }

    /// Feeds, waits `ms` and draws, with what no frame may show checked.
    fn feed(&mut self, bytes: &[u8], ms: u64) -> String {
        self.pipe.feed(bytes, Duration::from_millis(self.now));
        self.now += ms;
        let out = self
            .pipe
            .frame(&mut One(self.card), Duration::from_millis(self.now));
        self.terminal.process(&out);
        let text = shown(&self.terminal);
        assert!(
            !text.contains("[tile") && !text.contains("[til"),
            "{}\n{text}",
            self.what
        );
        assert_eq!(self.pipe.failures(), 0, "{}", self.what);
        let f = self.pipe.shown().unwrap();
        assert_eq!(
            (f.rows, f.cols),
            self.terminal.screen().size(),
            "{}",
            self.what
        );
        assert_eq!(f.cells.len(), usize::from(f.rows) * usize::from(f.cols));
        for b in &f.bands {
            assert!(
                b.row + b.rows <= f.rows && b.col + b.cols <= f.cols,
                "{} {b:?}",
                self.what
            );
        }
        text
    }

    fn resize(&mut self, size: (u16, u16)) -> String {
        self.terminal.screen_mut().set_size(size.0, size.1);
        self.pipe
            .resize(size.0, size.1, Duration::from_millis(self.now));
        self.feed(b"", 9)
    }
}

#[test]
fn a_resize_in_a_half_typed_block_shows_no_marker_and_ends_with_the_card_whole() {
    let whole = block::lines("5fab86", ROWS, "", 30).join("\n").len();
    for sizes in [
        vec![(20, 60)],
        vec![(40, 100)],
        vec![(24, 44), (24, 80)],
        vec![(16, 80), (30, 50), (24, 80)],
        vec![(1, 1), (24, 80)],
        vec![(24, 25)],
    ] {
        // Through a row, at its end, and after the fence.
        for at in [1, 5, 30, 31, 45, 110, whole - 1, whole + 2] {
            // Told before the agent draws again, after it, and by an agent
            // that takes a while to.
            for late in [0, 30] {
                let mut s = Seen::new((24, 80));
                s.what = format!("{sizes:?} at {at} late {late}");
                s.feed(&agent((24, 80), 0), 50);
                let mut size = (24, 80);
                for typed in (0..at).step_by(7).chain([at]) {
                    s.feed(&agent(size, typed), 30);
                }
                for next in &sizes {
                    s.resize(*next);
                    size = *next;
                    for _ in 0..late.min(3) {
                        s.feed(b"", 10 + late);
                    }
                    let text = s.feed(&agent(size, at), 20);
                    if size.0 > 8 && size.1 > 20 {
                        assert!(
                            text.contains("> box") && text.contains("foot"),
                            "{}\n{text}",
                            s.what
                        );
                    }
                }
                for typed in (at..whole + 30).step_by(7) {
                    s.feed(&agent(size, typed), 30);
                }
                s.feed(&agent(size, whole + 30), 30);
                for _ in 0..12 {
                    s.feed(b"", 100);
                }
                let f = s.pipe.shown().unwrap();
                assert!(!f.held, "{}", s.what);
                if size.1 >= 30 && size.0 >= 20 {
                    let b: Vec<_> = f
                        .bands
                        .iter()
                        .map(|b| (b.first, b.rows, b.step == b.steps))
                        .collect();
                    assert_eq!(b, [(0, ROWS, true)], "{}", s.what);
                    let text = shown(&s.terminal);
                    assert!(
                        text.contains("and the reply goes on.") && text.contains("Here it is."),
                        "{}\n{text}",
                        s.what
                    );
                }
            }
        }
    }
}

/// A resize to the size the window has already, as a signal that repeats
/// it or a drag that ends where it began, changes nothing: every frame is
/// the one the same session shows without it, the block held or its card
/// shown early, and the card comes when it would have.
#[test]
fn a_resize_to_the_same_size_changes_no_frame() {
    let whole = block::lines("5fab86", ROWS, "", 30).join("\n").len();
    let (mut moved, mut told) = (Vec::new(), Vec::new());
    for when in [When::Never, When::ByDefault, When::Always] {
        // Before the block, through its rows, at its end and after it.
        for at in [0, 7, 35, 70, 112, whole - 3, whole + 4] {
            let run = |same: bool| {
                let mut s = Seen::new((24, 80));
                s.pipe.scene.early(when);
                s.what = format!("{when:?} at {at}");
                s.feed(&agent((24, 80), 0), 50);
                let (mut frames, mut notes) = (Vec::new(), Vec::new());
                for typed in (0..whole + 30).step_by(7) {
                    if typed == at && same {
                        s.resize((24, 80));
                    } else if typed == at {
                        s.feed(b"", 9);
                    }
                    let text = s.feed(&agent((24, 80), typed), 30);
                    frames.push((typed, text, s.pipe.shown().unwrap().clone()));
                    notes.extend(s.pipe.scene.notes());
                }
                for _ in 0..12 {
                    let text = s.feed(b"", 100);
                    frames.push((whole + 30, text, s.pipe.shown().unwrap().clone()));
                }
                (frames, notes)
            };
            let (without, _) = run(false);
            let (with, notes) = run(true);
            if let Some((a, b)) = without.iter().zip(&with).find(|(a, b)| a != b) {
                moved.push(format!(
                    "{when:?} at {at}, {} typed:\n{}\n-- with the resize --\n{}",
                    a.0, a.1, b.1
                ));
            }
            if notes.iter().any(|n| n.contains("resized")) {
                told.push(format!("{when:?} at {at}: {notes:?}"));
            }
        }
    }
    assert!(moved.is_empty(), "{}", moved.join("\n\n"));
    assert!(told.is_empty(), "{told:?}");
}

/// Between the resize and the last row the conversation stays on screen and
/// only ever gives rows up to the block, one way.
#[test]
fn after_a_resize_in_a_hold_the_conversation_never_comes_and_goes() {
    for size in [(20, 60), (40, 100), (24, 60), (30, 80), (18, 80)] {
        for at in [30, 70, 110] {
            let mut s = Seen::new((24, 80));
            s.what = format!("{size:?} at {at}");
            for typed in (0..at).step_by(7) {
                s.feed(&agent((24, 80), typed), 30);
            }
            assert!(s.pipe.shown().unwrap().held, "{}", s.what);
            s.resize(size);
            let talk = |t: &str| t.lines().filter(|l| l.starts_with("talk ")).count();
            let mut last = talk(&s.feed(&agent(size, at), 20));
            for typed in (at + 7..at + 70).step_by(7) {
                let now = talk(&s.feed(&agent(size, typed), 30));
                assert!(
                    now > 0 && now <= last && last - now <= 1,
                    "{}: {last} to {now}",
                    s.what
                );
                last = now;
            }
        }
    }
}

/// The rows over the input box that show nothing: no text and no card.
fn blank_rows(f: &Frame) -> usize {
    let room = f.rows.saturating_sub(3);
    (0..room)
        .filter(|y| {
            let card = f.bands.iter().any(|b| (b.row..b.row + b.rows).contains(y));
            !card && f.row(*y).iter().all(|c| c.text.is_blank())
        })
        .count()
}

/// A block taller than the window, which changes size while it is typed:
/// the agent shows fewer of its rows, and its conversation leaves the agent's
/// screen. No frame is a blank screen before its card's.
#[test]
fn a_window_resized_while_a_block_taller_than_it_is_typed_never_blanks_the_screen() {
    const TALL: u16 = 30;
    let whole = block::lines("5fab86", TALL, "", 30).join("\n").len();
    let row = whole / usize::from(TALL);
    let mut wrong = Vec::new();
    for sizes in [
        vec![(16, 80)],
        vec![(16, 80), (24, 80)],
        vec![(12, 60), (20, 100)],
        vec![(30, 80), (14, 80)],
    ] {
        // Before the block fills the view, and after.
        for at in [3, 10, 20, 24] {
            let mut s = Seen::new((24, 80));
            s.card = TALL;
            s.what = format!("{sizes:?} at row {at}");
            s.feed(&agent_of((24, 80), 0, TALL), 50);
            let mut size = (24, 80);
            let mut next = sizes.iter();
            let mut worst = (0, 0, String::new());
            // A resize at row `at`, the next four rows on.
            let mut due = at * row;
            for typed in (0..whole).step_by(row / 2) {
                if typed >= due
                    && let Some(n) = next.next()
                {
                    s.resize(*n);
                    size = *n;
                    due += 4 * row;
                }
                let text = s.feed(&agent_of(size, typed, TALL), 30);
                let f = s.pipe.shown().unwrap();
                let blank = (blank_rows(f), usize::from(f.rows.saturating_sub(3)));
                if blank.0 * 2 >= blank.1 && worst.0 == 0 {
                    worst = (blank.0, blank.1, format!("row {}\n{text}", typed / row));
                }
            }
            if worst.0 > 0 {
                wrong.push(format!(
                    "{}: {} of {} rows blank at {}",
                    s.what, worst.0, worst.1, worst.2
                ));
            }
            s.feed(&agent_of(size, whole + 30, TALL), 30);
            for _ in 0..12 {
                s.feed(b"", 100);
            }
            let f = s.pipe.shown().unwrap();
            assert!(!f.held && !f.bands.is_empty(), "{}", s.what);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
