//! What the person's terminal sends the wrapper, keys and the terminal's own
//! answers mixed: `typed` (`tiles_term::detect::typed` as the second round
//! reads), which takes the answers out of what was
//! read while Tiles waited for them, and `Input::take`, which carries every
//! later read to the agent on the invisible screen. The input is compiled
//! from `crates/tiles-cli/src/wrap/compose/input.rs` itself, so this fuzzes
//! the shipped code.
//!
//! Input: one byte picks the modes the agent set (which mouse reports it
//! asked for, its own screen, bracketed paste) and whether the terminal told
//! its cell's size; one byte picks where the rest is cut in two, and with
//! its high bit, hover on with Tiles' own mouse taken as a session takes it
//! (motion and focus reports of Tiles' own, ADR-173) and a card's Copy and
//! Download buttons shown at rows 4 and 5, columns 10 to 13, from 0, a whole left
//! press there kept from the agent with its drag and release (ADR-247). No
//! panic;
//! `typed` only ever drops whole sequences, keeps text with no escape as it
//! is, and gives back exactly the keys typed between whole answers; and the
//! agent gets the same bytes from one read as from the same bytes in two,
//! a string answer cut between them included, when the first read leaves
//! no lone Esc, `Esc [` or Alt with a string's letter, each the key itself
//! at a read's end.
#![no_main]

use std::time::Duration;

use libfuzzer_sys::fuzz_target;
use tiles_term::compose::buttons::{Button, Target};
use tiles_term::compose::facts::Facts;
use tiles_term::compose::pipe::Pipe;
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::detect::string_len;

/// The wrapper's own input, read from the binary crate's source.
#[allow(dead_code, unused_imports)]
#[path = "../../crates/tiles-cli/src/wrap"]
mod wrap {
    /// The window's cell in pixels, which a fuzz run has no window to tell.
    pub fn winsize_cell_px() -> Option<(u16, u16)> {
        None
    }

    pub mod compose {
        pub mod input;
    }
}

use wrap::compose::input::Input;

/// What a read of the live stream keeps as keys: the second round's
/// read of the terminal's answers ([`tiles_term::detect::typed`]).
fn typed(read: &[u8]) -> Vec<u8> {
    tiles_term::detect::typed(read, tiles_term::detect::Wait::Live)
}

/// Whole answers to what Tiles asks, each one that `typed` takes out.
const ANSWERS: [&[u8]; 9] = [
    b"\x1b[?62;22;52c",
    b"\x1b[>1;4000;0c",
    b"\x1b[?2026;2$y",
    b"\x1b[?0u",
    b"\x1b[6;18;9t",
    b"\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\",
    b"\x1b]10;rgb:ffff/ffff/ffff\x07",
    b"\x1bP>|kitty(0.35.2)\x1b\\",
    b"\x1b_Gi=31;OK\x1b\\",
];

/// The modes an agent sets, one a bit.
const MODES: [&[u8]; 7] = [
    b"\x1b[?1000h",
    b"\x1b[?1002h",
    b"\x1b[?1006h",
    b"\x1b[?1005h",
    b"\x1b[?1016h",
    b"\x1b[?1049h",
    b"\x1b[?2004h",
];

fn subsequence(short: &[u8], long: &[u8]) -> bool {
    let mut it = long.iter();
    short.iter().all(|b| it.any(|c| c == b))
}

fn check_typed(bytes: &[u8]) {
    let out = typed(bytes);
    assert!(subsequence(&out, bytes), "{bytes:?} -> {out:?}");
    if !bytes.contains(&0x1b) {
        assert_eq!(out, bytes);
    }
    // Printable keys between whole answers: the keys come back, and only
    // they, in their order.
    let mut read = Vec::new();
    let mut keys = Vec::new();
    for &b in bytes {
        if b >= 0x80 {
            read.extend_from_slice(ANSWERS[usize::from(b) % ANSWERS.len()]);
        } else if (0x20..0x7f).contains(&b) {
            read.push(b);
            keys.push(b);
        }
    }
    assert_eq!(typed(&read), keys, "{read:?}");
}

fn pipe(modes: u8, hover: bool) -> Pipe {
    let mut facts = Facts::default();
    if modes & 0x80 != 0 {
        facts.cell_px = Some((9, 18));
    }
    let mut p = Pipe::new(
        (24, 80),
        facts.clone(),
        sink::make(Sink::Text, 4, &facts),
        None,
    );
    let set: Vec<u8> = MODES
        .iter()
        .enumerate()
        .filter(|(i, _)| modes & (1 << i) != 0)
        .flat_map(|(_, m)| m.iter().copied())
        .collect();
    let _ = p.feed(&set, Duration::ZERO);
    if hover {
        p.router.ledger.hover(true);
        let _ = p.mouse();
    }
    p
}

/// What the input reads of the screen: who hears the mouse, the cell's
/// height and the agent's row under each row on screen.
type View = (bool, bool, Vec<bool>, Option<(u16, u16)>, Vec<Option<u16>>);

fn view(p: &Pipe) -> View {
    let rows = p.size().0;
    (
        p.owns_mouse(),
        p.router.ledger.owns_focus(),
        [9, 1000, 1002, 1003, 1004, 1005, 1006, 1016]
            .iter()
            .map(|n| p.router.ledger.is_set(*n))
            .collect(),
        p.router.facts.cell_px,
        (0..rows).map(|r| p.scene.mouse_row(r)).collect(),
    )
}

/// Whether the first read leaves its last sequence to a rule of its own:
/// Esc or `Esc [` that ends a read is the key, and so is Alt with `]`, `P`,
/// `_` or `^` that ends it, or that a byte no answer has follows with no
/// BEL or ST in the read, where one read may run on to a later BEL or ST.
/// A string answer the read cuts in its text is held, as a cut CSI is.
fn own_rule(first: &[u8]) -> bool {
    let text = |b: &u8| matches!(b, 0x20..=0x7e | 0x80..=0xff);
    let alt = |at: &[u8]| match at {
        [0x1b, b']' | b'P' | b'_' | b'^', body @ ..] if string_len(at).is_none() => {
            match body.split_last() {
                None => true,
                Some((last, before)) => !(before.iter().all(text) && (text(last) || *last == 0x1b)),
            }
        }
        _ => false,
    };
    (0..first.len()).any(|i| alt(&first[i..]))
        || first.ends_with(b"\x1b")
        || first.ends_with(b"\x1b[")
}

/// The buttons shown when hover is on.
const BUTTONS: [Target; 2] = [
    Target {
        button: Button::Copy,
        col: 10,
        row: 4,
        cols: 2,
        rows: 2,
    },
    Target {
        button: Button::Save,
        col: 12,
        row: 4,
        cols: 2,
        rows: 2,
    },
];

/// The input, with the buttons shown where hover is on.
fn fresh(hover: bool) -> Input {
    let mut input = Input::default();
    if hover {
        input.buttons(&BUTTONS);
    }
    input
}

fuzz_target!(|data: &[u8]| {
    let [modes, cut, bytes @ ..] = data else {
        return;
    };
    check_typed(bytes);
    // A read that fills the 4096-byte buffer waits for its last sequence's
    // rest by design.
    if bytes.len() >= 4096 {
        return;
    }

    let later = Duration::from_secs(1);
    let hover = cut & 0x80 != 0;
    let mut one = pipe(*modes, hover);
    let mut input = fresh(hover);
    let mut whole = input.take(bytes, &mut one, Duration::ZERO);
    whole.extend(input.take(&[], &mut one, later));
    let clicked = input.clicked();

    // A first read of at most 64 bytes, the most a cut key or report is held.
    let cut = usize::from((cut & 0x7f) % 65).min(bytes.len());
    let (first, second) = bytes.split_at(cut);
    let mut two = pipe(*modes, hover);
    let mut input = fresh(hover);
    let before = view(&two);
    let mut split = input.take(first, &mut two, Duration::ZERO);
    let same_view = view(&two) == before;
    split.extend(input.take(second, &mut two, Duration::ZERO));
    split.extend(input.take(&[], &mut two, later));
    if same_view && !own_rule(first) {
        assert_eq!(whole, split, "cut at {cut}");
        assert_eq!(clicked, input.clicked(), "cut at {cut}");
    }
});
