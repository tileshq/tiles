use super::{Facts, MAX_TYPED, QUERIES};
use crate::detect::Replies;

/// Reads `bytes`, and returns the facts, what was typed, and how many bytes
/// were read before the end was seen.
fn read(first: &[u8], second: &[u8]) -> (Facts, Vec<u8>, usize) {
    let mut facts = Facts::from_replies(&Replies::parse(first));
    for n in 0..second.len() {
        if facts.read(&second[..=n]) {
            return (facts, Facts::typed(&second[..=n]), n + 1);
        }
    }
    (facts, Facts::typed(second), second.len())
}

/// The first round's answers of Ghostty 1.4.0, as it wrote them on 1 December
/// 2026. The second is its answers to the same questions from `OpenCode` and
/// Claude Code that day, in the order asked here.
const GHOSTTY: (&[u8], &[u8]) = (
    b"\x1b_Gi=31;OK\x1b\\\x1bP>|ghostty 1.4.0\x1b\\\x1b[6;34;16t\x1b]11;rgb:2828/2c2c/3434\x1b\\\x1b[?62;22;52c",
    b"\x1b[?2026;2$y\x1b[?2027;1$y\x1b[?0u\x1b]10;rgb:ffff/ffff/ffff\x1b\\\x1b]11;rgb:2828/2c2c/3434\x1b\\\x1b]12;rgb:ffff/ffff/ffff\x1b\\\x1b]4;0;rgb:1d1d/1f1f/2121\x1b\\\x1b]4;1;rgb:cccc/6666/6666\x1b\\\x1b]4;15;rgb:eaea/eaea/eaea\x1b\\\x1b[>1;10;0c\x1b[?62;22;52c",
);
/// Terminal.app 2.13 as it wrote them on 1 December 2026; it is never asked
/// the second round.
const TERMINAL_APP: &[u8] = b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07\x1b[?1;2c";
// The rest are in each terminal's documented form, not captured.
const KITTY: (&[u8], &[u8]) = (
    b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.39.1)\x1b\\\x1b[6;36;18t\x1b]11;rgb:0000/0000/0000\x1b\\\x1b[?62;52;c",
    b"\x1b[?2026;2$y\x1b[?2027;0$y\x1b[?0u\x1b]10;rgb:dddd/dddd/dddd\x1b\\\x1b]11;rgb:0000/0000/0000\x1b\\\x1b]12;rgb:cccc/cccc/cccc\x1b\\\x1b]4;0;rgb:0000/0000/0000\x1b\\\x1b[>1;4000;39c\x1b[?62;52;c",
);
const ITERM2: (&[u8], &[u8]) = (
    b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[6;34;16t\x1b]11;rgb:0000/0000/0000\x07\x1b[?64;1;2;4;6;17;18;21;22;52c",
    b"\x1b[?2026;2$y\x1b[?2027;2$y\x1b[?0u\x1b]10;rgb:c7c7/c7c7/c7c7\x07\x1b]11;rgb:0000/0000/0000\x07\x1b]12;rgb:c7c7/c7c7/c7c7\x07\x1b[>64;2500;0c\x1b[?64;1;2;4;6;17;18;21;22;52c",
);
const WARP: (&[u8], &[u8]) = (
    b"\x1b_Gi=31;OK\x1b\\\x1bP>|Warp(v0.2026.11.18)\x1b\\\x1b]11;rgb:0000/0000/0000\x1b\\\x1b[?62c",
    b"\x1b[?2026;2$y\x1b[?2027;0$y\x1b]10;rgb:ffff/ffff/ffff\x1b\\\x1b]11;rgb:0000/0000/0000\x1b\\\x1b[?62c",
);
const FOOT: (&[u8], &[u8]) = (
    b"\x1bP>|foot(1.20.2)\x1b\\\x1b[6;20;10t\x1b]11;rgb:2424/2424/2424\x1b\\\x1b[?62;4;22;28c",
    b"\x1b[?2026;2$y\x1b[?2027;1$y\x1b[?0u\x1b]10;rgb:ffff/ffff/ffff\x1b\\\x1b]11;rgb:2424/2424/2424\x1b\\\x1b]12;rgb:ffff/ffff/ffff\x1b\\\x1b[>1;12002;0c\x1b[?62;4;22;28c",
);

#[test]
fn ghostty_s_own_replies_parse() {
    let (f, typed, _) = read(GHOSTTY.0, GHOSTTY.1);
    assert_eq!(f.version.as_deref(), Some("ghostty 1.4.0"));
    assert_eq!(f.da1.as_deref(), Some("62;22;52"));
    assert_eq!(f.da2.as_deref(), Some("1;10;0"));
    assert_eq!(f.cell_px, Some((16, 34)));
    assert_eq!(
        f.colours,
        [
            Some((255, 255, 255)),
            Some((0x28, 0x2c, 0x34)),
            Some((255, 255, 255))
        ]
    );
    let numbers: Vec<u8> = f.palette.iter().map(|(n, _)| *n).collect();
    assert_eq!(numbers, [0, 1, 15]);
    assert_eq!(f.palette[1].1, (0xcc, 0x66, 0x66));
    assert!(f.keyboard && f.sync && f.graphemes && !f.sixel);
    assert_eq!(typed, b"");
}

#[test]
fn every_terminal_s_replies_parse() {
    let (f, ..) = read(KITTY.0, KITTY.1);
    // kitty ends its parameters with a `;` of its own.
    assert_eq!(f.da1.as_deref(), Some("62;52"));
    assert!(f.sync && !f.graphemes, "2027 answered 0");
    let (f, ..) = read(ITERM2.0, ITERM2.1);
    assert!(f.sixel);
    assert_eq!(
        f.da1.as_deref(),
        Some("64;1;2;6;17;18;21;22;52"),
        "sixel removed"
    );
    let (f, ..) = read(WARP.0, WARP.1);
    assert!(!f.keyboard && f.da2.is_none() && f.cell_px.is_none());
    assert_eq!(f.da1.as_deref(), Some("62"));
    assert_eq!(f.colours[0], Some((255, 255, 255)));
    let (f, ..) = read(FOOT.0, FOOT.1);
    assert!(f.sixel && f.graphemes);
    assert_eq!(f.da1.as_deref(), Some("62;22;28"));
    let f = Facts::from_replies(&Replies::parse(TERMINAL_APP));
    assert_eq!(f.colours[1], Some((0x1e, 0x1e, 0x1e)));
    assert!(f.da1.is_none() && f.version.is_none());
}

#[test]
fn a_key_after_the_last_answer_stays_unread() {
    let mut bytes = WARP.1.to_vec();
    let end = bytes.len();
    bytes.extend_from_slice(b"hello");
    let (f, typed, n) = read(WARP.0, &bytes);
    assert_eq!(n, end);
    assert!(f.da1.is_some() && typed.is_empty());
}

#[test]
fn keys_typed_between_the_answers_are_kept_in_order() {
    let (f, typed, _) = read(
        b"",
        b"h\xc3\xa9\x1b[?2026;2$yl\x1b[A\x1b]10;rgb:ff/ff/ff\x07\x1bOP\r\x1b[?62c",
    );
    assert_eq!(typed, b"h\xc3\xa9l\x1b[A\x1bOP\r");
    assert_eq!(f.colours[0], Some((255, 255, 255)));
    // Alt and a letter, and Escape alone before an answer.
    let (_, typed, _) = read(b"", b"\x1bf\x1b\x1b[?62c");
    assert_eq!(typed, b"\x1bf\x1b");
}

#[test]
fn an_unfinished_key_is_kept_when_the_terminal_stops_answering() {
    let (f, typed, _) = read(b"", b"ab\x1b[1;5");
    assert!(f.da1.is_none());
    assert_eq!(typed, b"ab\x1b[1;5");
    let (_, typed, _) = read(b"", b"\x1b");
    assert_eq!(typed, b"\x1b");
}

#[test]
fn a_cut_answer_is_never_typed_at_the_harness() {
    for cut in [
        &b"\x1b]10;rgb:ff/f"[..],
        b"\x1b]10;rgb:ff/ff/ff\x1b",
        b"\x1b[?2026;2$",
        b"\x1b[?62",
        b"\x1bP>|gho",
        b"\x1b[>1;10",
    ] {
        assert!(read(b"", cut).1.is_empty(), "{cut:?}");
    }
}

#[test]
fn focus_and_late_replies_of_the_first_round_are_not_typed() {
    let (f, typed, _) = read(
        b"",
        b"\x1b[I\x1b[O\x1b[6;34;16t\x1b[4;10;10t\x1b[3;1R\x1b_Gi=31;OK\x1b\\\x1bP>|x 1\x1b\\\x1b[?62c",
    );
    assert!(typed.is_empty(), "{typed:?}");
    assert!(f.da1.is_some());
}

#[test]
fn a_paste_during_the_questions_arrives_whole() {
    let paste = b"\x1b[200~two\nlines\x1b[201~";
    let mut bytes = paste.to_vec();
    bytes.extend_from_slice(b"\x1b[?62c");
    assert_eq!(read(b"", &bytes).1, paste);
}

#[test]
fn bad_answers_give_no_fact() {
    for bad in [
        &b"\x1b]10;rgb:ff/ff/f\x07"[..],
        b"\x1b]10;#ffffff\x07",
        b"\x1b]10;rgb:\xe2\x80/ff/ff\x07",
        b"\x1b]4;256;rgb:ff/ff/ff\x07",
        b"\x1b]4;x;rgb:ff/ff/ff\x07",
        b"\x1b]4;\x07",
        b"\x1b[?2026;9$y",
        b"\x1b[?2026$y",
        b"\x1b[?9999;1$y",
        b"\x1b[?99999999999u",
        b"\x1b[>1;a c",
    ] {
        let (f, ..) = read(b"", bad);
        assert_eq!(f, Facts::default(), "{bad:?}");
    }
}

#[test]
fn a_long_answer_is_skipped_whole_and_the_next_is_read() {
    let mut bytes = b"\x1b]10;rgb:ff/ff/ff".to_vec();
    bytes.extend(std::iter::repeat_n(b'x', 100_000));
    bytes.extend_from_slice(b"\x07\x1b]11;rgb:01/02/03\x07\x1b[?62c");
    let mut f = Facts::default();
    assert!(f.read(&bytes));
    assert_eq!(f.colours, [None, Some((1, 2, 3)), None]);
    assert_eq!(Facts::typed(&bytes), b"");
    let mut bytes = vec![b'a'; 100_000];
    bytes.extend_from_slice(b"\x1b[?62c");
    assert_eq!(Facts::typed(&bytes).len(), MAX_TYPED);
    // Neither a long answer nor a long key ends the reading by its end alone.
    let mut bytes = b"\x1b[?".to_vec();
    bytes.extend(std::iter::repeat_n(b'6', 100_000));
    bytes.push(b'c');
    assert!(!Facts::default().read(&bytes));
    assert_eq!(Facts::typed(&bytes), b"");
}

#[test]
fn reading_the_same_answers_again_changes_nothing() {
    let (first, ..) = read(GHOSTTY.0, GHOSTTY.1);
    let mut again = first.clone();
    assert!(again.read(GHOSTTY.1));
    assert_eq!(again, first);
}

#[test]
fn facts_hold_no_escape_whatever_is_answered() {
    let (f, ..) = read(
        b"\x1bP>|evil\x1b]52;c;x\x07\x1b\\\x1b[?1;2c",
        b"\x1b[>1;\x07;2c\x1b[?1;2c",
    );
    let json = f.to_json();
    assert!(json.iter().all(|b| *b >= 0x20 && *b != 0x7f));
    assert_eq!(f.da2, None);
    assert!(f.version.is_none_or(|v| !v.contains('\x1b')));
}

#[test]
fn the_questions_end_with_device_attributes_and_hold_each_once() {
    assert!(QUERIES.ends_with("\x1b[c"));
    for one in [
        "\x1b[?2026$p",
        "\x1b[?2027$p",
        "\x1b[?1007$p",
        "\x1b[?u",
        "\x1b]10;?",
        "\x1b]11;?",
        "\x1b]12;?",
        "\x1b[>c",
        "\x1b[c",
    ] {
        assert_eq!(QUERIES.matches(one).count(), 1, "{one:?}");
    }
    for n in 0..16 {
        let one = format!("\x1b]4;{n};?\x1b\\");
        assert_eq!(QUERIES.matches(&one).count(), 1, "{one:?}");
    }
    assert!(!QUERIES.contains("\x1b]4;16;"));
}

#[test]
fn facts_written_to_a_log_read_back_equal() {
    for (first, second) in [GHOSTTY, KITTY, ITERM2, WARP, FOOT] {
        let (f, ..) = read(first, second);
        assert_eq!(Facts::from_json(&f.to_json()), Some(f));
    }
    let odd = Facts {
        version: Some("a \"b\" \\ \u{e9}".to_string()),
        keyboard: true,
        ..Facts::default()
    };
    assert_eq!(Facts::from_json(&odd.to_json()), Some(odd));
}

#[test]
fn a_log_s_facts_are_cut_short_or_cleaned() {
    let json = read(GHOSTTY.0, GHOSTTY.1).0.to_json();
    for end in 0..json.len() {
        assert_eq!(Facts::from_json(&json[..end]), None, "{end}");
    }
    let bad = br#"{"version":"\u001b]52;c;x\u0007","da1":"1\u001b[c","da2":"0;1"}"#;
    let f = Facts::from_json(bad).unwrap();
    assert!(f.version.is_some_and(|v| !v.contains(['\x1b', '\x07'])));
    assert_eq!((f.da1, f.da2.as_deref()), (None, Some("0;1")));
}

#[test]
fn alternate_scroll_is_as_the_terminal_says() {
    for (answer, is) in [
        ("1", Some(true)),
        ("2", Some(false)),
        ("3", Some(true)),
        ("4", Some(false)),
        ("0", None),
        ("9", None),
        ("", None),
    ] {
        let mut f = Facts::default();
        f.read(format!("\x1b[?1007;{answer}$y\x1b[?62c").as_bytes());
        assert_eq!(f.alternate_scroll, is, "{answer:?}");
    }
}
