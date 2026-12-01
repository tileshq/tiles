//! Plain text rules (ADR-009): the one sanitizer for text Tiles prints, and the
//! check for text Tiles accepts.
//!
//! A label, title or data value can carry escape sequences that write the
//! clipboard (OSC 52), forge hyperlinks (OSC 8), move the cursor or reorder text
//! with bidi overrides. Accepted text must hold none of them; printed text has
//! them removed.

use crate::marks::MARKS;

/// Whether `c` can change what a terminal shows or does, or hide text from
/// the person reading it: C0 and C1 controls, DEL, ESC, the Unicode line and
/// paragraph separators, and every format character ([`is_format_char`]).
/// Input and output share this one list. The one character an intent may
/// hold from it is a zero width joiner between two emoji ([`first_refused`]),
/// which the card draws and printed text drops.
#[must_use]
pub fn is_unsafe_char(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') || is_format_char(c)
}

/// Whether `c` is a format character (Unicode category Cf). Format characters
/// render as nothing or reorder what is around them: the bidi embedding,
/// override, isolate and mark controls, zero-width spaces and joiners, the
/// word joiner and invisible operators, the byte order mark, the soft hyphen,
/// interlinear annotation marks, and the tag characters (U+E0000 to
/// U+E007F), which spell out text a model reads and a person cannot see.
#[must_use]
pub fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061C}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{13430}'..='\u{1343F}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// `text` without its format characters, for text Tiles fetches rather than
/// takes from the model (Omni cells): a zero width non-joiner in a Persian
/// word or a soft hyphen goes, and the chart still draws. A zero width joiner
/// inside an emoji sequence, such as 👩‍💻, stays, so the emoji draws whole.
#[must_use]
pub fn strip_format(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| !is_format_char(c) || (c == '\u{200D}' && joins_emoji(&chars, i)))
        .map(|(_, &c)| c)
        .collect()
}

/// Whether the joiner at `chars[at]` sits between two emoji, the first
/// perhaps followed by the emoji presentation selector.
fn joins_emoji(chars: &[char], at: usize) -> bool {
    let before = chars[..at].iter().rev().find(|&&c| c != '\u{FE0F}');
    before.is_some_and(|&c| pictographic(c)) && chars.get(at + 1).is_some_and(|&c| pictographic(c))
}

/// Whether `c` is in a block of emoji that join into sequences: the
/// pictographs and symbols, dingbats, arrows and the emoji planes.
fn pictographic(c: char) -> bool {
    matches!(
        c,
        '\u{00A9}'
            | '\u{00AE}'
            | '\u{203C}'
            | '\u{2049}'
            | '\u{2122}'
            | '\u{2139}'
            | '\u{2194}'..='\u{21AA}'
            | '\u{231A}'..='\u{23FF}'
            | '\u{24C2}'
            | '\u{25AA}'..='\u{27BF}'
            | '\u{2934}'..='\u{2935}'
            | '\u{2B05}'..='\u{2B55}'
            | '\u{3030}'
            | '\u{303D}'
            | '\u{3297}'
            | '\u{3299}'
            | '\u{1F000}'..='\u{1FAFF}'
    )
}

/// The first character of `text` an intent refuses, if any: an unsafe
/// character ([`is_unsafe_char`]) other than a zero width joiner between
/// two emoji, such as the one in 👩🏽‍💻, which [`strip_format`] keeps in
/// fetched text too. A joiner anywhere else is refused.
#[must_use]
pub fn first_refused(text: &str) -> Option<char> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .find(|&(i, &c)| is_unsafe_char(c) && !(c == '\u{200D}' && joins_emoji(&chars, i)))
        .map(|(_, &c)| c)
}

/// Whether `c` is a filler: a character with no shape of its own that is
/// neither white space nor a format character, and that a font without it
/// draws as an empty box. The Hangul and Khitan fillers, the blank Braille
/// cell, the blank hieroglyphs and the note with no head.
fn is_filler(c: char) -> bool {
    matches!(
        c,
        '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}' | '\u{13441}'
            ..='\u{13442}' | '\u{16FE4}' | '\u{1D159}'
    )
}

/// Whether the filler at `chars[at]` stands in a syllable of its script and
/// shapes it: U+115F before a vowel, U+1160 after a consonant, the two before
/// a final consonant (old Hangul), and U+16FE4 after a Khitan character.
fn shapes_a_syllable(chars: &[char], at: usize) -> bool {
    let before = at.checked_sub(1).map(|i| chars[i]);
    let after = |n: usize| chars.get(at + n).copied();
    let is_final =
        |c: Option<char>| matches!(c, Some('\u{11A8}'..='\u{11FF}' | '\u{D7CB}'..='\u{D7FB}'));
    match chars[at] {
        '\u{115F}' => match after(1) {
            Some('\u{1161}'..='\u{11A7}' | '\u{D7B0}'..='\u{D7C6}') => true,
            Some('\u{1160}') => is_final(after(2)),
            _ => false,
        },
        '\u{1160}' => match before {
            Some('\u{1100}'..='\u{115E}' | '\u{A960}'..='\u{A97C}') => true,
            Some('\u{115F}') => is_final(after(1)),
            _ => false,
        },
        '\u{16FE4}' => matches!(before, Some('\u{18B00}'..='\u{18CFF}')),
        _ => false,
    }
}

/// Whether `c` is a code point Unicode sets aside to show nothing and gives
/// no meaning yet: default ignorable, and no format character or mark.
fn is_reserved_blank(c: char) -> bool {
    matches!(
        c,
        '\u{2065}' | '\u{FFF0}'..='\u{FFF8}' | '\u{E0080}'..='\u{E00FF}' | '\u{E01F0}'..='\u{E0FFF}'
    )
}

/// Whether `c` is a combining mark, which shows on the character before it
/// and alone shows nothing or a stray accent: the accents, the variation
/// selectors, the grapheme joiner, the vowel signs.
#[must_use]
pub fn is_mark(c: char) -> bool {
    let c = u32::from(c);
    let at = MARKS.partition_point(|&(_, end)| end < c);
    MARKS.get(at).is_some_and(|&(start, _)| start <= c)
}

/// `text` as a card can draw it: trimmed, without the characters that show
/// nothing where they stand, and empty when nothing in it can be seen. A
/// filler (U+3164 and the like) is a space, or nothing beside another
/// space, unless it shapes a syllable of old Hangul or Khitan; a reserved
/// blank, and a mark with no character to sit on, go.
/// `adapters/claude/hooks/card.ts` drops the same characters before a title,
/// and `fixtures/claude/blank.json` holds both to one list.
#[must_use]
pub fn drawable(text: &str) -> String {
    strip_blanks(text).0
}

/// [`drawable`], adding to `notes` the sentence that says what became of the
/// blank characters in `key`, where any went and some text is left.
pub fn drawable_noted(key: &str, text: &str, notes: &mut Vec<String>) -> String {
    let (out, spaces, left_out) = strip_blanks(text);
    if !out.is_empty() && (spaces || left_out) {
        notes.push(match (spaces, left_out) {
            (true, false) => format!("Tiles drew the blank characters in {key} as spaces."),
            (false, _) => format!("Tiles left the blank characters out of {key}."),
            (true, true) => {
                format!("Tiles drew the blank characters in {key} as spaces, or left them out.")
            }
        });
    }
    out
}

/// `text` as a card can draw it, whether a filler in it became a space, and
/// whether another blank in it went. A run of fillers is one space.
fn strip_blanks(text: &str) -> (String, bool, bool) {
    let mut out = String::with_capacity(text.len());
    let (mut spaces, mut left_out) = (false, false);
    // Whether a blank went since the last character seen, so white space
    // after it does not stand beside white space before it.
    let mut blank = false;
    // Whether `out` ends in a space a filler left, which counts as one when
    // more text follows it.
    let mut filled = false;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let after_space = out.is_empty() || out.ends_with(char::is_whitespace);
        if is_filler(c) && !shapes_a_syllable(&chars, i) {
            blank = true;
            if !after_space {
                out.push(' ');
                filled = true;
            } else if !filled {
                left_out = true;
            }
        } else if is_reserved_blank(c) || (after_space && is_mark(c)) {
            blank = true;
            left_out = true;
        } else if c.is_whitespace() && blank && after_space {
            // The filler went beside white space, which stands for it.
            left_out |= filled;
            filled = false;
        } else {
            spaces |= filled;
            filled = false;
            blank = blank && c.is_whitespace();
            out.push(c);
        }
    }
    (out.trim().to_string(), spaces, left_out || filled)
}

/// The character index of the first unsafe character in `text`, if any.
#[must_use]
pub fn first_unsafe(text: &str) -> Option<usize> {
    text.chars().position(is_unsafe_char)
}

/// `text` made safe to print: tabs and line breaks become one space, every
/// other unsafe character is removed.
#[must_use]
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\t' | '\n' | '\r' | '\u{2028}' | '\u{2029}' => Some(' '),
            c if is_unsafe_char(c) => None,
            c => Some(c),
        })
        .collect()
}

/// [`sanitize`], then cut to at most `max_chars` characters, ending in `…`
/// when cut.
#[must_use]
pub fn sanitize_truncated(text: &str, max_chars: usize) -> String {
    let clean = sanitize(text);
    if clean.chars().count() <= max_chars {
        return clean;
    }
    let mut cut: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::{
        drawable, drawable_noted, first_refused, first_unsafe, is_format_char, is_unsafe_char,
        sanitize, sanitize_truncated, strip_format,
    };

    #[test]
    fn terminal_escapes_are_unsafe() {
        for c in ['\u{1b}', '\u{7}', '\u{7f}', '\u{9b}', '\u{9d}', '\u{0}'] {
            assert!(is_unsafe_char(c), "{:?}", c as u32);
        }
    }

    #[test]
    fn bidi_controls_are_unsafe() {
        for c in ['\u{202E}', '\u{2066}', '\u{2069}', '\u{200F}', '\u{061C}'] {
            assert!(is_unsafe_char(c), "{:?}", c as u32);
        }
    }

    // The security review's F6: an invisible "IGNORE" in tag characters
    // passed every check and reached the model.
    #[test]
    fn tag_characters_are_unsafe_and_stripped() {
        let hidden = "Acme\u{E0049}\u{E0047}\u{E004E}\u{E004F}\u{E0052}\u{E0045}";
        assert_eq!(first_unsafe(hidden), Some(4));
        assert_eq!(sanitize(hidden), "Acme");
        assert!(is_unsafe_char('\u{E0001}') && is_unsafe_char('\u{E007F}'));
        assert!(!is_unsafe_char('\u{E0100}'), "variation selectors stay");
    }

    // The security review's F6: inline input refused zero-width characters
    // that Omni cells and printed text kept. Every format character is now
    // unsafe on both sides.
    #[test]
    fn every_format_character_is_unsafe() {
        for c in [
            '\u{00AD}',
            '\u{200B}',
            '\u{200C}',
            '\u{200D}',
            '\u{2060}',
            '\u{2064}',
            '\u{206F}',
            '\u{FEFF}',
            '\u{FFF9}',
            '\u{1D173}',
            '\u{13430}',
            '\u{1343F}',
            '\u{E0001}',
        ] {
            assert!(is_unsafe_char(c), "{:?}", c as u32);
        }
        assert_eq!(sanitize("a\u{200B}b\u{FEFF}c\u{00AD}d"), "abcd");
    }

    #[test]
    fn line_separators_are_unsafe_but_not_format_characters() {
        for c in ['\u{2028}', '\u{2029}'] {
            assert!(is_unsafe_char(c) && !is_format_char(c), "{:?}", c as u32);
        }
        assert!(!is_format_char('\u{1b}'));
    }

    #[test]
    fn stripping_drops_format_characters_but_joins_emoji() {
        assert_eq!(strip_format("نمی\u{200C}خواهم"), "نمیخواهم");
        assert_eq!(strip_format("Acme\u{E0049}\u{E0047}\u{00AD}"), "Acme");
        assert_eq!(strip_format("👩\u{200D}💻"), "👩\u{200D}💻");
        assert_eq!(strip_format("❤\u{FE0F}\u{200D}🔥"), "❤\u{FE0F}\u{200D}🔥");
        assert_eq!(strip_format("a\u{200D}b"), "ab");
        assert_eq!(strip_format("👩\u{200D}"), "👩");
        assert_eq!(strip_format("\u{200D}💻"), "💻");
        assert_eq!(strip_format("👩\u{200B}\u{200D}💻"), "👩💻");
        assert_eq!(strip_format("tab\tline\u{1b}"), "tab\tline\u{1b}");
    }

    #[test]
    fn an_intent_takes_a_joiner_only_between_two_emoji() {
        assert_eq!(first_refused("👩🏽\u{200D}💻 Priya"), None);
        assert_eq!(first_refused("❤\u{FE0F}\u{200D}🔥"), None);
        assert_eq!(first_refused("a\u{200D}b"), Some('\u{200D}'));
        assert_eq!(first_refused("👩\u{200D}"), Some('\u{200D}'));
        assert_eq!(first_refused("\u{200D}💻"), Some('\u{200D}'));
        assert_eq!(first_refused("👩\u{200D}\u{200D}💻"), Some('\u{200D}'));
        assert_eq!(first_refused("👩\u{200B}💻"), Some('\u{200B}'));
        // Printed text keeps none of them.
        assert_eq!(sanitize("👩🏽\u{200D}💻"), "👩🏽💻");
    }

    #[test]
    fn fillers_draw_as_spaces_and_text_with_nothing_to_see_as_none() {
        for c in ['\u{3164}', '\u{115F}', '\u{1160}', '\u{FFA0}', '\u{2800}'] {
            assert_eq!(drawable(&c.to_string()), "", "U+{:04X}", c as u32);
            assert_eq!(
                drawable(&format!("{c}Sign{c}{c}ups {c}rose{c}")),
                "Sign ups rose"
            );
        }
        for seen in [
            "❤\u{FE0F}",
            "e\u{0301}",
            "\u{2801}",
            "가",
            "👩🏽\u{200D}💻 Priya",
            "a  b",
        ] {
            assert_eq!(drawable(seen), seen);
        }
    }

    /// What the result says of the blanks in a title is what was done.
    #[test]
    fn the_sentence_says_what_became_of_the_blanks() {
        let say = |text: &str| {
            let mut notes = Vec::new();
            let out = drawable_noted("title", text, &mut notes);
            (out, notes.pop())
        };
        let spaces = Some("Tiles drew the blank characters in title as spaces.".to_string());
        let out = Some("Tiles left the blank characters out of title.".to_string());
        let both = "Tiles drew the blank characters in title as spaces, or left them out.";
        for (text, drawn, said) in [
            ("Sign\u{3164}ups", "Sign ups", &spaces),
            ("Sign\u{3164}\u{2800}ups", "Sign ups", &spaces),
            ("\u{3164}Churn", "Churn", &out),
            ("Sales \u{3164}", "Sales", &out),
            ("Sales\u{3164}", "Sales", &out),
            ("Sales\u{3164} rose", "Sales rose", &out),
            ("Sales \u{3164}rose", "Sales rose", &out),
            ("\u{0301}Churn", "Churn", &out),
            ("Sales\u{2065}", "Sales", &out),
            (
                "\u{3164}Sign\u{3164}ups",
                "Sign ups",
                &Some(both.to_string()),
            ),
            ("  Churn ", "Churn", &None),
            ("\u{3164}", "", &None),
        ] {
            assert_eq!(
                say(text),
                (drawn.to_string(), said.clone()),
                "{}",
                text.escape_unicode()
            );
        }
    }

    /// The list the Claude Code add-on's tests walk too: a blank character
    /// is no text, and none stands before one.
    #[test]
    fn the_add_ons_blank_characters_are_blank_here() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/claude/blank.json"
        );
        let list: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let texts = |key: &str| -> Vec<String> {
            let all = list[key].as_array().unwrap();
            all.iter().map(|v| v.as_str().unwrap().into()).collect()
        };
        for blank in texts("blank") {
            let name = blank.escape_unicode();
            assert_eq!(first_refused(&blank), None, "{name}");
            assert_eq!(drawable(&blank), "", "{name}");
            assert_eq!(drawable(&format!("{blank}Churn")), "Churn", "{name}");
            let among = drawable(&format!("Churn {blank}rose"));
            let words: Vec<&str> = among.split_whitespace().collect();
            assert_eq!(words, ["Churn", "rose"], "{name}");
        }
        for refused in texts("refused") {
            assert!(first_refused(&refused).is_some(), "{refused:?}");
        }
        for seen in texts("seen") {
            assert_eq!(drawable(&seen), seen);
        }
    }

    /// The two fillers of conjoining Hangul are part of a syllable with no
    /// lead or no vowel, and blank anywhere else.
    #[test]
    fn old_hangul_keeps_the_fillers_that_shape_a_syllable() {
        for kept in [
            "\u{1100}\u{1160}",
            "\u{1100}\u{1160}\u{11A8}",
            "\u{115F}\u{1161}",
            "\u{115F}\u{1160}\u{11A8}",
            "\u{A960}\u{1160}\u{D7CB}",
            "\u{18B00}\u{16FE4}\u{18B01}",
            "\u{1100}\u{1161}\u{11A8}",
        ] {
            assert_eq!(drawable(kept), kept, "{}", kept.escape_unicode());
            assert_eq!(drawable(&format!("{kept}\u{3164}")), kept);
        }
        for blank in [
            "\u{115F}\u{1160}",
            "\u{1160}\u{115F}",
            "\u{115F}",
            "\u{1160}",
        ] {
            assert_eq!(drawable(blank), "", "{}", blank.escape_unicode());
        }
        assert_eq!(drawable("\u{AC00}\u{1160}\u{AC00}"), "\u{AC00} \u{AC00}");
    }

    #[test]
    fn marks_stay_on_a_letter_and_go_without_one() {
        assert_eq!(drawable("\u{3164}\u{0301}"), "");
        assert_eq!(
            drawable("Cafe\u{0301} \u{0301}\u{3164}\u{0301} bar"),
            "Cafe\u{0301} bar"
        );
        assert_eq!(drawable("Sales\u{E0080}\u{2065} rose"), "Sales rose");
    }

    #[test]
    fn ordinary_text_is_safe() {
        assert_eq!(first_unsafe("Signups dipped in W3 · €1.2k — 日本"), None);
    }

    #[test]
    fn sanitize_removes_osc_52_and_osc_8() {
        let hostile = "a\u{1b}]52;c;ZXZpbA==\u{7}b\u{1b}]8;;https://x.test\u{1b}\\c";
        let clean = sanitize(hostile);
        assert!(clean.chars().all(|c| !is_unsafe_char(c)));
        assert!(!clean.contains('\u{1b}'));
        assert!(clean.starts_with('a'));
    }

    #[test]
    fn sanitize_turns_line_breaks_into_spaces() {
        assert_eq!(sanitize("one\ntwo\r\tthree"), "one two  three");
    }

    #[test]
    fn first_unsafe_counts_characters_not_bytes() {
        assert_eq!(first_unsafe("€€\u{1b}"), Some(2));
    }

    #[test]
    fn truncation_counts_characters_and_marks_the_cut() {
        assert_eq!(sanitize_truncated("abcdef", 4), "abc…");
        assert_eq!(sanitize_truncated("abcd", 4), "abcd");
        assert_eq!(sanitize_truncated("ééééé", 3), "éé…");
    }
}
