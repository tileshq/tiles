//! Properties of what the terminal sends `tiles pane` (ADR-063), checked on
//! generated input with shrinking, beside the `pane_input` fuzz target. A
//! failure prints the smallest input proptest found and its seed; put that
//! input in `pane_input_properties.proptest-regressions` beside this file so
//! every run tries it first.
//!
//! `PROPTEST_CASES` sets how many inputs each property tries: CI fixes it on
//! pull requests and raises it in the nightly run.

use proptest::prelude::*;
use tiles_term::input::{Event, Key, Mouse, MouseKind, Parser};

/// One thing a person or the terminal does, as the pane should read it.
fn event() -> impl Strategy<Value = Event> {
    let kind = prop_oneof![
        Just(MouseKind::Move),
        (0u8..3).prop_map(MouseKind::Press),
        (0u8..3).prop_map(MouseKind::Release),
        Just(MouseKind::ScrollUp),
        Just(MouseKind::ScrollDown),
    ];
    // Positions near zero, where an off-by-one shows, and anywhere up to
    // the largest a report can carry.
    let at = prop_oneof![0u32..4, 0u32..5000, Just(u32::MAX - 1)];
    let key = prop_oneof![
        (0x20u8..=0x7e).prop_map(|b| Key::Char(char::from(b))),
        Just(Key::Interrupt),
        Just(Key::EndOfInput),
        Just(Key::Up),
        Just(Key::Down),
        Just(Key::PageUp),
        Just(Key::PageDown),
        Just(Key::Home),
        Just(Key::End),
    ];
    prop_oneof![
        (kind, at.clone(), at).prop_map(|(kind, x, y)| Event::Mouse(Mouse { kind, x, y })),
        key.prop_map(Event::Key),
        any::<bool>().prop_map(Event::PixelMouse),
        (1u16.., 1u16..).prop_map(|(width, height)| Event::CellSize { width, height }),
        any::<bool>().prop_map(Event::Focus),
        Just(Event::DeviceAttributes),
    ]
}

/// The bytes a terminal sends for `event`; `alt` picks between two ways
/// where there are two.
fn sent(event: Event, alt: bool) -> Vec<u8> {
    match event {
        Event::Mouse(Mouse { kind, x, y }) => {
            let (code, end) = match kind {
                // Motion with no button held: the X10 "no button" code,
                // or the same with the motion bit set.
                MouseKind::Move => (if alt { 35 } else { 3 }, 'M'),
                MouseKind::Press(b) => (u32::from(b), 'M'),
                MouseKind::Release(b) => (u32::from(b), 'm'),
                MouseKind::ScrollUp => (64, 'M'),
                MouseKind::ScrollDown => (65, 'M'),
            };
            format!("\x1b[<{code};{};{}{end}", x + 1, y + 1).into_bytes()
        }
        Event::Key(Key::Char(c)) => vec![u8::try_from(c).unwrap()],
        Event::Key(Key::Interrupt) => vec![0x03],
        Event::Key(Key::EndOfInput) => vec![0x04],
        Event::Key(Key::Up) => if alt { b"\x1bOA" } else { b"\x1b[A" }.to_vec(),
        Event::Key(Key::Down) => if alt { b"\x1bOB" } else { b"\x1b[B" }.to_vec(),
        Event::Key(Key::PageUp) => b"\x1b[5~".to_vec(),
        Event::Key(Key::PageDown) => b"\x1b[6~".to_vec(),
        Event::Key(Key::Home) => if alt { b"\x1bOH" } else { b"\x1b[H" }.to_vec(),
        Event::Key(Key::End) => if alt { &b"\x1b[4~"[..] } else { b"\x1b[F" }.to_vec(),
        Event::PixelMouse(known) => {
            format!("\x1b[?1016;{}$y", if known { 2 } else { 0 }).into_bytes()
        }
        Event::CellSize { width, height } => format!("\x1b[6;{height};{width}t").into_bytes(),
        Event::Focus(on) => if on { b"\x1b[I" } else { b"\x1b[O" }.to_vec(),
        Event::DeviceAttributes => b"\x1b[?62;4;22c".to_vec(),
    }
}

/// Pieces of a stream from a terminal: whole reports and replies, the
/// bytes that begin, cut or end a sequence, and any byte at all.
fn piece() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        (event(), any::<bool>()).prop_map(|(e, alt)| sent(e, alt)),
        any::<u8>().prop_map(|b| vec![b]),
        prop::sample::select(vec![
            &b"\x1b"[..],
            b"\x1b[",
            b"\x1b[<",
            b"\x1b[?",
            b"\x1bO",
            b"\x1b]0;title",
            b"\x1bP",
            b"\x1b\\",
            b"\x07",
            b";",
            b"0",
            b"$",
            b"\x18",
        ])
        .prop_map(<[u8]>::to_vec),
    ]
}

proptest! {
    /// The pane reads the same events from a stream whether it arrives in
    /// one read, in reads cut anywhere, or a byte at a time.
    #[test]
    fn the_pane_reads_the_same_events_however_the_bytes_are_split(
        pieces in prop::collection::vec(piece(), 0..24),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let bytes = pieces.concat();
        let whole = Parser::new().parse(&bytes);
        let mut at: Vec<usize> = cuts.iter().map(|c| c.index(bytes.len() + 1)).collect();
        at.push(0);
        at.push(bytes.len());
        at.sort_unstable();
        let mut parser = Parser::new();
        let mut split = Vec::new();
        for w in at.windows(2) {
            parser.feed(&bytes[w[0]..w[1]], &mut split);
        }
        prop_assert_eq!(&split, &whole, "cut at {:?}", at);
        let mut parser = Parser::new();
        let mut one_by_one = Vec::new();
        for b in &bytes {
            parser.feed(std::slice::from_ref(b), &mut one_by_one);
        }
        prop_assert_eq!(&one_by_one, &whole);
    }

    /// Every report, key and reply the pane knows is read back as the one
    /// the terminal sent, in order, wherever the reads are cut.
    #[test]
    fn the_pane_reads_back_every_report_and_key_it_was_sent(
        sent_events in prop::collection::vec((event(), any::<bool>()), 0..16),
        cut in any::<prop::sample::Index>(),
    ) {
        let bytes: Vec<u8> = sent_events.iter().flat_map(|(e, alt)| sent(*e, *alt)).collect();
        let want: Vec<Event> = sent_events.iter().map(|(e, _)| *e).collect();
        prop_assert_eq!(&Parser::new().parse(&bytes), &want);
        let cut = cut.index(bytes.len() + 1);
        let mut parser = Parser::new();
        let mut read = parser.parse(&bytes[..cut]);
        read.extend(parser.parse(&bytes[cut..]));
        prop_assert_eq!(&read, &want, "cut at {}", cut);
    }
}
