//! Properties of what the terminal sends `tiles pane` (ADR-063), checked on
//! generated input with shrinking, beside the `pane_input` fuzz target. A
//! failure prints the smallest input proptest found and its seed; put that
//! input in `pane_input_properties.proptest-regressions` beside this file so
//! every run tries it first.
//!
//! `PROPTEST_CASES` sets how many inputs each property tries: CI fixes it on
//! pull requests and raises it in the nightly run.

use proptest::prelude::*;
use tiles_term::input::{Event, Key, MAX_PARAMS, MAX_PASTE, Mouse, MouseKind, Parser, Paste};

/// What begins and ends a paste (mode 2004).
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

/// A character a person can type: any that is no control.
fn typed_char() -> impl Strategy<Value = char> {
    prop_oneof![
        (0x20u8..=0x7e).prop_map(char::from),
        // The first and last characters of each UTF-8 length, and the
        // ones beside the surrogates.
        prop::sample::select(vec![
            '\u{a0}',
            '\u{7ff}',
            '\u{800}',
            '\u{d7ff}',
            '\u{e000}',
            '\u{fffd}',
            '\u{ffff}',
            '\u{10000}',
            '\u{10ffff}',
        ]),
        any::<char>().prop_filter("a control is no text", |c| !c.is_control()),
    ]
}

/// Bytes a paste may hold: anything, with what begins, cuts or ends a
/// sequence and the paste markers' own beginnings more often than chance.
fn pasted() -> impl Strategy<Value = Vec<u8>> {
    let part = prop_oneof![
        any::<u8>().prop_map(|b| vec![b]),
        prop::sample::select(vec![
            &b"q"[..],
            b"r",
            b"\x03",
            b"\x04",
            b"\r\n",
            b"\x1b",
            b"\x1b[",
            b"\x1b[2",
            b"\x1b[20",
            b"\x1b[201",
            b"\x1b[200~",
            b"\x1b[<0;5;5M",
            b"\x1b[A",
            b"\x1b]0;",
            b"\xc3\xa9",
            b"\xf0\x9f",
        ])
        .prop_map(<[u8]>::to_vec),
    ];
    prop::collection::vec(part, 0..12).prop_map(|parts| {
        let mut bytes = parts.concat();
        // The first end marker ends a paste: what a terminal pastes holds
        // none, so what is generated here is cut before one.
        if let Some(at) = bytes.windows(PASTE_END.len()).position(|w| w == PASTE_END) {
            bytes.truncate(at);
        }
        bytes
    })
}

/// One thing a person or the terminal does, as the pane should read it.
/// The Escape key is not among them: it is read from a silence or from the
/// report after it, not from its own bytes
/// ([`a_lone_esc_is_escape_only_after_a_silence`]).
fn event() -> impl Strategy<Value = Event> {
    let kind = prop_oneof![
        Just(MouseKind::Move { held: None }),
        (0u8..3).prop_map(|b| MouseKind::Move { held: Some(b) }),
        (0u8..3).prop_map(MouseKind::Press),
        (0u8..3).prop_map(MouseKind::Release),
        Just(MouseKind::ScrollUp),
        Just(MouseKind::ScrollDown),
    ];
    // Positions near zero, where an off-by-one shows, and anywhere up to
    // the largest a report can carry.
    let at = prop_oneof![0u32..4, 0u32..5000, Just(u32::MAX - 1)];
    let key = prop_oneof![
        typed_char().prop_map(Key::Char),
        Just(Key::Interrupt),
        Just(Key::EndOfInput),
        Just(Key::Enter),
        Just(Key::Tab),
        Just(Key::Backspace),
        Just(Key::Up),
        Just(Key::Down),
        Just(Key::Left),
        Just(Key::Right),
        Just(Key::PageUp),
        Just(Key::PageDown),
        Just(Key::Home),
        Just(Key::End),
    ];
    // A pointer that left the window is read at no place.
    let left = Mouse {
        kind: MouseKind::Leave,
        x: 0,
        y: 0,
    };
    prop_oneof![
        (kind, at.clone(), at).prop_map(|(kind, x, y)| Event::Mouse(Mouse { kind, x, y })),
        Just(Event::Mouse(left)),
        key.prop_map(Event::Key),
        pasted().prop_map(|bytes| Event::Paste(Paste { bytes, cut: false })),
        any::<bool>().prop_map(Event::PixelMouse),
        (1u16.., 1u16..).prop_map(|(width, height)| Event::CellSize { width, height }),
        any::<bool>().prop_map(Event::Focus),
        Just(Event::DeviceAttributes),
    ]
}

/// The bytes a terminal sends for `event`; `alt` picks between two ways
/// where there are two.
fn sent(event: &Event, alt: bool) -> Vec<u8> {
    match *event {
        Event::Mouse(Mouse { kind, x, y }) => {
            let (code, end) = match kind {
                // Motion with no button held: the X10 "no button" code,
                // or the same with the motion bit set.
                MouseKind::Move { held: None } => (if alt { 35 } else { 3 }, 'M'),
                // With one held: its number and the motion bit, and Shift
                // held too where there are two ways.
                MouseKind::Move { held: Some(b) } => {
                    (u32::from(b) + if alt { 36 } else { 32 }, 'M')
                }
                MouseKind::Press(b) => (u32::from(b), 'M'),
                MouseKind::Release(b) => (u32::from(b), 'm'),
                MouseKind::ScrollUp => (64, 'M'),
                MouseKind::ScrollDown => (65, 'M'),
                // Bit 8, with the motion bit as kitty sends it or alone.
                MouseKind::Leave => (if alt { 288 } else { 256 }, 'M'),
            };
            format!("\x1b[<{code};{};{}{end}", x + 1, y + 1).into_bytes()
        }
        Event::Key(Key::Char(c)) => c.to_string().into_bytes(),
        Event::Key(Key::Interrupt) => vec![0x03],
        Event::Key(Key::EndOfInput) => vec![0x04],
        Event::Key(Key::Enter) => vec![if alt { b'\n' } else { b'\r' }],
        Event::Key(Key::Tab) => vec![b'\t'],
        Event::Key(Key::Backspace) => vec![if alt { 0x08 } else { 0x7f }],
        Event::Key(Key::Escape) => vec![0x1b],
        Event::Key(Key::Left) => if alt { b"\x1bOD" } else { b"\x1b[D" }.to_vec(),
        Event::Key(Key::Right) => if alt { b"\x1bOC" } else { b"\x1b[C" }.to_vec(),
        Event::Paste(ref paste) => [PASTE_START, &paste.bytes, PASTE_END].concat(),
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

/// `report`, a control sequence, with zeros put before its last
/// number (or after its `ESC [` when it has none) until it holds
/// `len` parameter and intermediate bytes.
fn padded(report: &[u8], len: usize) -> Vec<u8> {
    assert!(len >= report.len() - 3);
    let pad = len - (report.len() - 3);
    let body = &report[2..report.len() - 1];
    let at = body.iter().rposition(u8::is_ascii_digit).map_or(2, |last| {
        let mut start = last;
        while start > 0 && body[start - 1].is_ascii_digit() {
            start -= 1;
        }
        2 + start
    });
    let mut out = Vec::with_capacity(report.len() + pad);
    out.extend_from_slice(&report[..at]);
    out.extend(std::iter::repeat_n(b'0', pad));
    out.extend_from_slice(&report[at..]);
    out
}

/// A control sequence longer than the parser keeps: more than
/// [`MAX_PARAMS`] parameter and intermediate bytes before its final
/// byte. Half are a report or key the pane knows, padded with zeros,
/// so only their length keeps them from being read; the rest are
/// many parameters or one long one, ended by any final byte.
fn overlong() -> impl Strategy<Value = Vec<u8>> {
    let known = (event(), any::<bool>(), 1..=3 * MAX_PARAMS)
        .prop_filter(
            "a padded sequence is a control sequence",
            |(event, alt, _)| {
                !matches!(event, Event::Paste(_)) && sent(event, *alt).starts_with(b"\x1b[")
            },
        )
        .prop_map(|(event, alt, over)| padded(&sent(&event, alt), MAX_PARAMS + over));
    let raw = (
        prop::sample::select(vec![
            &b""[..],
            b"<",
            b"<0;5;",
            b"?",
            b"?1016;",
            b"6;24;",
            b"200",
            b"5",
        ]),
        prop::sample::select(vec![
            &b"0"[..],
            b"1",
            b"9",
            b";",
            b"1;",
            b"0;",
            b"?",
            b" ",
            b"$",
        ]),
        prop_oneof![prop::sample::select(b"MmA~ytcIO".to_vec()), 0x40u8..=0x7e,],
        1..=3 * MAX_PARAMS,
    )
        .prop_map(|(lead, fill, last, over)| {
            let want = MAX_PARAMS + over;
            let mut params = lead.to_vec();
            while params.len() < want {
                let take = (want - params.len()).min(fill.len());
                params.extend_from_slice(&fill[..take]);
            }
            let mut bytes = b"\x1b[".to_vec();
            bytes.extend_from_slice(&params);
            bytes.push(last);
            bytes
        });
    prop_oneof![known, raw]
}

/// Pieces of a stream from a terminal: whole reports and replies, the
/// bytes that begin, cut or end a sequence, any byte at all, and some
/// control sequences longer than the parser keeps.
fn piece() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        (event(), any::<bool>()).prop_map(|(e, alt)| sent(&e, alt)),
        any::<u8>().prop_map(|b| vec![b]),
        prop::sample::select(vec![
            &b"\x1b"[..],
            PASTE_START,
            PASTE_END,
            b"\x1b[20",
            b"\xc3",
            b"\xe2\x82",
            b"\xf0\x9f\x98",
            b"\xa9",
            b"\x1b[",
            b"\x1b[<",
            b"\x1b[?",
            b"\x1bO",
            b"\x1b]0;title",
            b"\x1b]",
            b"\x1bP",
            b"\x1bP1$r",
            b"\x1b_",
            b"\x1b_G",
            b"\x1b^",
            b"\x1bX",
            b"\x1b\\",
            b"\x07",
            b";",
            b"0",
            b"$",
            b"\x18",
        ])
        .prop_map(<[u8]>::to_vec),
        overlong(),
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

    /// A control sequence longer than the parser keeps is read to its end
    /// and dropped, however its bytes are cut between reads, and every
    /// key, report and paste before and after it is read as it was sent.
    #[test]
    fn an_overlong_sequence_is_dropped_whole_however_it_is_cut(
        before in prop::collection::vec((event(), any::<bool>()), 0..4),
        long in overlong(),
        after in prop::collection::vec((event(), any::<bool>()), 0..4),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let all = |events: &[(Event, bool)]| -> Vec<u8> {
            events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect()
        };
        let bytes = [&all(&before)[..], &long, &all(&after)].concat();
        let mut want: Vec<Event> = before.iter().map(|(e, _)| e.clone()).collect();
        want.extend(after.iter().map(|(e, _)| e.clone()));
        prop_assert_eq!(&Parser::new().parse(&bytes), &want);
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want);
        let mut parser = Parser::new();
        let mut one_by_one = Vec::new();
        for b in &bytes {
            parser.feed(std::slice::from_ref(b), &mut one_by_one);
        }
        prop_assert_eq!(&one_by_one, &want);
        for at in 0..=bytes.len() {
            let mut parser = Parser::new();
            let mut read = parser.parse(&bytes[..at]);
            parser.feed(&bytes[at..], &mut read);
            prop_assert_eq!(&read, &want, "cut at {}", at);
        }
    }

    /// Every report, key and reply the pane knows is read back as the one
    /// the terminal sent, in order, wherever the reads are cut.
    #[test]
    fn the_pane_reads_back_every_report_and_key_it_was_sent(
        sent_events in prop::collection::vec((event(), any::<bool>()), 0..16),
        cut in any::<prop::sample::Index>(),
    ) {
        let bytes: Vec<u8> = sent_events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect();
        let want: Vec<Event> = sent_events.iter().map(|(e, _)| e.clone()).collect();
        prop_assert_eq!(&Parser::new().parse(&bytes), &want);
        let cut = cut.index(bytes.len() + 1);
        let mut parser = Parser::new();
        let mut read = parser.parse(&bytes[..cut]);
        read.extend(parser.parse(&bytes[cut..]));
        prop_assert_eq!(&read, &want, "cut at {}", cut);
    }

    /// Typed text is read whole: every character comes back, in order,
    /// however its bytes are cut between reads.
    #[test]
    fn typed_text_comes_back_character_for_character(
        text in prop::collection::vec(typed_char(), 0..24),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let bytes: Vec<u8> = text.iter().collect::<String>().into_bytes();
        let want: Vec<Event> = text.iter().map(|c| Event::Key(Key::Char(*c))).collect();
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want);
    }

    /// No byte outside ASCII is lost: bytes with no control among them
    /// read as the characters a lossy UTF-8 decoder gives, U+FFFD where
    /// they spell none, less the C1 controls.
    #[test]
    fn bytes_outside_ascii_are_read_as_a_lossy_decoder_reads_them(
        parts in prop::collection::vec(
            prop_oneof![
                (0x20u8..=0xff).prop_filter("DEL is a key", |b| *b != 0x7f).prop_map(|b| vec![b]),
                typed_char().prop_map(|c| c.to_string().into_bytes()),
            ],
            0..24,
        ),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        // An Enter ends a character the bytes left cut short.
        let mut bytes = parts.concat();
        let lossy = String::from_utf8_lossy(&bytes).into_owned();
        bytes.push(b'\r');
        let mut want: Vec<Event> = lossy
            .chars()
            .filter(|c| !c.is_control())
            .map(|c| Event::Key(Key::Char(c)))
            .collect();
        want.push(Event::Key(Key::Enter));
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want, "{:?}", lossy);
    }

    /// A paste is one event holding every byte the terminal pasted, and no
    /// key, report or reply comes of it, whatever it holds and however it
    /// is cut; what was typed before and after it is read as it was.
    #[test]
    fn a_paste_is_one_event_with_every_byte_and_never_a_key(
        before in prop::collection::vec((event(), any::<bool>()), 0..4),
        pasted in pasted(),
        after in prop::collection::vec((event(), any::<bool>()), 0..4),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let all = |events: &[(Event, bool)]| -> Vec<u8> {
            events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect()
        };
        let bytes = [&all(&before)[..], PASTE_START, &pasted, PASTE_END, &all(&after)].concat();
        let mut want: Vec<Event> = before.iter().map(|(e, _)| e.clone()).collect();
        want.push(Event::Paste(Paste { bytes: pasted.clone(), cut: false }));
        want.extend(after.iter().map(|(e, _)| e.clone()));
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want);
        // Until its end marker comes, nothing at all is read from it.
        let open = [PASTE_START, &pasted[..]].concat();
        prop_assert_eq!(&read_cut(&open, &cuts), &Vec::new());
    }

    /// A paste longer than the parser keeps is still one event and no key:
    /// its first bytes are kept, the rest dropped, and it says so.
    #[test]
    fn a_paste_past_the_limit_is_cut_and_still_no_key(
        fill in prop::sample::select(vec![b'q', b'r', 0x03, 0x1b, b'~', 0xc3]),
        over in 1usize..40,
        tail in pasted(),
    ) {
        // No ESC ends the fill: one before the tail could spell a marker.
        let pasted: Vec<u8> = std::iter::repeat_n(fill, MAX_PASTE + over)
            .chain(*b".")
            .chain(tail.iter().copied())
            .collect();
        let bytes = [PASTE_START, &pasted[..], PASTE_END, b"z"].concat();
        let want = vec![
            Event::Paste(Paste { bytes: pasted[..MAX_PASTE].to_vec(), cut: true }),
            Event::Key(Key::Char('z')),
        ];
        prop_assert_eq!(&Parser::new().parse(&bytes), &want);
    }

    /// A lone ESC is the Escape key once the terminal is quiet, and only
    /// then of what follows it with no silence: with a key sequence, a
    /// character or a paste after it, it is no key, and a silence anywhere
    /// else in the stream says nothing.
    #[test]
    fn a_lone_esc_is_escape_only_after_a_silence(
        before in prop::collection::vec((event(), any::<bool>()), 0..4),
        after in prop::collection::vec((event(), any::<bool>()), 0..4),
        quiet_at in any::<prop::sample::Index>(),
    ) {
        let all = |events: &[(Event, bool)]| -> Vec<u8> {
            events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect()
        };
        let events = |events: &[(Event, bool)]| -> Vec<Event> {
            events.iter().map(|(e, _)| e.clone()).collect()
        };
        // ESC, a silence, and what follows: Escape between the two.
        let mut parser = Parser::new();
        let mut read = parser.parse(&[&all(&before)[..], b"\x1b"].concat());
        prop_assert!(parser.escape_waits() && parser.waits());
        parser.quiet(&mut read);
        prop_assert!(!parser.escape_waits() && !parser.waits());
        parser.feed(&all(&after), &mut read);
        let mut want = events(&before);
        want.push(Event::Key(Key::Escape));
        want.extend(events(&after));
        prop_assert_eq!(&read, &want);
        // A silence at any other place in a stream with no lone ESC waiting
        // changes nothing.
        let bytes = [all(&before), all(&after)].concat();
        let at = quiet_at.index(bytes.len() + 1);
        let mut parser = Parser::new();
        let mut read = parser.parse(&bytes[..at]);
        if !parser.waits() {
            parser.quiet(&mut read);
            parser.feed(&bytes[at..], &mut read);
            let mut want = events(&before);
            want.extend(events(&after));
            prop_assert_eq!(&read, &want, "quiet at {}", at);
        }
    }

    /// Escape pressed just before the terminal sends an ESC-led sequence,
    /// with no silence between them (a mouse report within 5 ms of it): a
    /// report the terminal sends never carries Alt as an ESC before it, so
    /// the ESC is Escape and then the report. Before a key sequence or a
    /// paste the ESC is Alt held, and no key.
    #[test]
    fn an_esc_before_a_report_is_escape_and_before_a_key_is_none(
        before in prop::collection::vec((event(), any::<bool>()), 0..4),
        next in (event(), any::<bool>()),
        after in prop::collection::vec((event(), any::<bool>()), 0..4),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let all = |events: &[(Event, bool)]| -> Vec<u8> {
            events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect()
        };
        let led = sent(&next.0, next.1);
        prop_assume!(led.first() == Some(&0x1b));
        let bytes = [&all(&before)[..], b"\x1b", &led, &all(&after)].concat();
        let mut want: Vec<Event> = before.iter().map(|(e, _)| e.clone()).collect();
        if !matches!(next.0, Event::Key(_) | Event::Paste(_)) {
            want.push(Event::Key(Key::Escape));
        }
        want.push(next.0);
        want.extend(after.iter().map(|(e, _)| e.clone()));
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want);
        // The same with the ESC still waiting when the next read comes.
        let mut parser = Parser::new();
        let mut read = parser.parse(&[&all(&before)[..], b"\x1b"].concat());
        prop_assert!(parser.escape_waits());
        parser.feed(&[&led[..], &all(&after)].concat(), &mut read);
        prop_assert_eq!(&read, &want);
    }

    /// ESC and `]`, `P`, `_`, `^` or `X` is that character typed with Alt
    /// held, and no string that swallows what follows: every key, report
    /// and paste after it is read, unless the very next byte is how a
    /// string the terminal sends goes on, and after a silence even then.
    #[test]
    fn alt_and_a_byte_that_could_begin_a_string_loses_nothing_after_it(
        before in prop::collection::vec((event(), any::<bool>()), 0..4),
        alt in prop::sample::select(b"]P_^X".to_vec()),
        after in prop::collection::vec((event(), any::<bool>()), 0..6),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let all = |events: &[(Event, bool)]| -> Vec<u8> {
            events.iter().flat_map(|(e, alt)| sent(e, *alt)).collect()
        };
        let mut want: Vec<Event> = before.iter().map(|(e, _)| e.clone()).collect();
        want.extend(after.iter().map(|(e, _)| e.clone()));
        // With a silence after it, whatever follows is read.
        let mut parser = Parser::new();
        let mut read = parser.parse(&[&all(&before)[..], &[0x1b, alt]].concat());
        prop_assert_eq!(parser.waits(), b"]P_".contains(&alt));
        parser.quiet(&mut read);
        prop_assert!(!parser.waits());
        parser.feed(&all(&after), &mut read);
        prop_assert_eq!(&read, &want);
        // With none, the same, unless a string's first byte follows.
        let string = match (alt, all(&after).first()) {
            (b']', Some(b)) => b.is_ascii_digit(),
            (b'P', Some(b)) => (0x20..=0x3f).contains(b),
            (b'_', Some(b)) => *b == b'G',
            _ => false,
        };
        prop_assume!(!string);
        let bytes = [&all(&before)[..], &[0x1b, alt], &all(&after)].concat();
        prop_assert_eq!(&read_cut(&bytes, &cuts), &want);
    }

    /// Escape and then a mouse report with no silence between them read as
    /// Escape and then the report, wherever the reads are cut.
    #[test]
    fn escape_then_a_mouse_report_with_no_silence_is_escape_then_the_report(
        kind in prop_oneof![
            Just(MouseKind::Move { held: None }),
            (0u8..3).prop_map(|b| MouseKind::Move { held: Some(b) }),
            (0u8..3).prop_map(MouseKind::Press),
            (0u8..3).prop_map(MouseKind::Release),
            Just(MouseKind::ScrollUp),
            Just(MouseKind::ScrollDown),
        ],
        x in 0u32..5000,
        y in 0u32..5000,
        alt in any::<bool>(),
        cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
    ) {
        let report = Event::Mouse(Mouse { kind, x, y });
        let bytes = [&b"\x1b"[..], &sent(&report, alt)].concat();
        prop_assert_eq!(&read_cut(&bytes, &cuts), &vec![Event::Key(Key::Escape), report]);
    }
}

/// `bytes` read in the pieces `cuts` cut them into.
fn read_cut(bytes: &[u8], cuts: &[prop::sample::Index]) -> Vec<Event> {
    let mut at: Vec<usize> = cuts.iter().map(|c| c.index(bytes.len() + 1)).collect();
    at.push(0);
    at.push(bytes.len());
    at.sort_unstable();
    let mut parser = Parser::new();
    let mut read = Vec::new();
    for w in at.windows(2) {
        parser.feed(&bytes[w[0]..w[1]], &mut read);
    }
    read
}
