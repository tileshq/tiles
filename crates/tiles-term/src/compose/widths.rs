//! How many columns the terminal gives what `vt100` counts differently:
//! U+FFFD and broken bytes, which `vt100` drops, and emoji made of several
//! characters, on which terminals disagree. Each is drawn on the memory
//! terminal as one stand-in character of the right width and read back as
//! itself.
//!
//! The widths were measured by `CSI 6 n` in the terminals named below. One
//! not named is taken as `vt100` counts, as GNOME Terminal and xterm do.

use std::collections::HashMap;

/// Stand-ins two columns wide: a plane no character is assigned in, which
/// `vt100` counts as wide.
const WIDE: u32 = 0x3_A000;
/// Stand-ins one column wide, for private use.
const NARROW: u32 = 0xF_A000;
/// Most clusters of one session; one past it stands as `vt100` counts it.
const MOST: u32 = 4096;
/// U+FFFD's stand-in.
const REPLACEMENT: char = '\u{FAFFD}';
/// Longest text of one cell.
const LONGEST: usize = super::super::types::TEXT_MAX;

/// What a terminal makes of an emoji of several characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Widths {
    /// U+FE0F makes a narrow emoji two columns.
    wide_selector: bool,
    /// U+FE0E makes a wide emoji one.
    narrow_selector: bool,
    tone: Tone,
    /// A joiner makes one emoji of two.
    joins: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tone {
    /// Two columns of its own.
    #[default]
    Apart,
    /// Joined, and two columns with it.
    Wide,
    /// Joined, its emoji as wide as it was.
    Same,
}

impl Widths {
    /// The widths of the terminal that answered XTVERSION with `name`.
    #[must_use]
    pub fn of(name: Option<&str>) -> Self {
        let name = name.unwrap_or_default().to_ascii_lowercase();
        if let Some(version) = name.strip_prefix("kitty(").or(name.strip_prefix("kitty ")) {
            let mut parts = version.split(|c: char| !c.is_ascii_digit());
            let mut part = || parts.next().and_then(|n| n.parse::<u32>().ok());
            let (major, minor) = (part().unwrap_or(0), part().unwrap_or(0));
            let kitty = Self {
                wide_selector: true,
                narrow_selector: true,
                tone: Tone::Same,
                joins: false,
            };
            // 0.32.2 and 0.51.1 were measured; a version between them is
            // taken for the older.
            return if (major, minor) < (0, 51) {
                kitty
            } else {
                Self {
                    tone: Tone::Wide,
                    joins: true,
                    ..kitty
                }
            };
        }
        if name.starts_with("wezterm") {
            return Self {
                tone: Tone::Wide,
                joins: true,
                ..Self::default()
            };
        }
        if name.starts_with("foot") || name.starts_with("konsole") {
            return Self {
                wide_selector: true,
                tone: Tone::Wide,
                joins: true,
                ..Self::default()
            };
        }
        Self::default()
    }
}

/// The characters drawn last, while nothing else was.
#[derive(Debug, Default)]
struct Last {
    text: String,
    width: u8,
    /// How many bytes of `out` drew it; 0 when an earlier piece did.
    bytes: usize,
    /// Columns of an earlier piece's it was drawn over.
    over: u8,
}

/// The stand-ins of a session.
#[derive(Debug, Default)]
pub struct Stand {
    pub widths: Widths,
    last: Option<Last>,
    by_text: HashMap<(String, u8), char>,
    texts: HashMap<char, String>,
}

impl Stand {
    /// Nothing drawn before joins what comes.
    pub fn apart(&mut self) {
        self.last = None;
    }

    /// `text` as `vt100` is to draw it, or `None` as it stands. `room` is
    /// how many columns are left on the cursor's row, 0 when the next
    /// character wraps.
    pub fn text(&mut self, text: &[u8], room: u16) -> Option<Vec<u8>> {
        let plain = match text {
            [.., last] if text.is_ascii() => {
                self.last = (*last > b' ').then(|| Last {
                    text: char::from(*last).to_string(),
                    width: 1,
                    ..Last::default()
                });
                return None;
            }
            [] => return None,
            _ => text,
        };
        let read = String::from_utf8_lossy(plain);
        let mut out = String::with_capacity(plain.len());
        for c in read.chars() {
            self.one(c, &mut out, room);
        }
        if let Some(last) = &mut self.last {
            (last.bytes, last.over) = (0, 0);
        }
        (out.as_bytes() != plain).then(|| out.into_bytes())
    }

    fn one(&mut self, c: char, out: &mut String, room: u16) {
        if let Some((text, width)) = self.joined(c)
            && let Some(Last {
                width: was,
                bytes,
                over,
                ..
            }) = self.last
        {
            let earlier = bytes == 0;
            // At the row's end there is no column to grow into.
            let fits = !earlier || width <= was || room > 0;
            if fits && let Some(stand) = self.stand(&text, width) {
                out.truncate(out.len() - bytes);
                let over = if earlier { was } else { over };
                let from = out.len();
                out.extend(std::iter::repeat_n('\x08', usize::from(over)));
                if width < over {
                    out.push_str("  \x08\x08");
                }
                out.push(stand);
                self.last = Some(Last {
                    text,
                    width,
                    bytes: out.len() - from,
                    over,
                });
                return;
            }
        }
        let from = out.len();
        out.push(if c == char::REPLACEMENT_CHARACTER {
            REPLACEMENT
        } else {
            c
        });
        let bytes = out.len() - from;
        match (&mut self.last, c) {
            (_, '\0'..=' ' | '\u{7f}'..='\u{9f}') => self.last = None,
            (Some(last), _) if mark(c) && last.text.len() < LONGEST => {
                last.text.push(c);
                if last.bytes > 0 {
                    last.bytes += bytes;
                }
            }
            (_, c) if mark(c) => self.last = None,
            (_, c) => {
                self.last = Some(Last {
                    text: c.to_string(),
                    width: 1 + u8::from(wide(c)),
                    bytes,
                    over: 0,
                });
            }
        }
    }

    /// What `c` makes of the characters before it, and its columns.
    fn joined(&self, c: char) -> Option<(String, u8)> {
        let last = self.last.as_ref()?;
        let w = self.widths;
        let mut chars = last.text.chars();
        let base = chars.next()?;
        let alone = chars.next().is_none();
        let width = match c {
            '\u{fe0f}' if w.wide_selector && last.width == 1 && alone && selects(base) => 2,
            '\u{fe0e}' if w.narrow_selector && last.width == 2 && alone => 1,
            '\u{20e3}' if last.width == 2 && base.is_ascii() => 2,
            '\u{1f3fb}'..='\u{1f3ff}' if tones(base) && !last.text.ends_with('\u{200d}') => {
                match w.tone {
                    Tone::Apart => return None,
                    Tone::Wide => 2,
                    Tone::Same => last.width,
                }
            }
            c if w.joins && last.text.ends_with('\u{200d}') && emoji(c) && emoji(base) => 2,
            _ => return None,
        };
        let mut text = last.text.clone();
        text.push(c);
        Some((text, width))
    }

    /// The character that stands for `text`.
    fn stand(&mut self, text: &str, width: u8) -> Option<char> {
        let key = (text.to_string(), width);
        if let Some(c) = self.by_text.get(&key) {
            return Some(*c);
        }
        let n = u32::try_from(self.by_text.len())
            .ok()
            .filter(|n| *n < MOST)?;
        let c = char::from_u32(n + if width == 2 { WIDE } else { NARROW })?;
        self.texts.insert(c, cut(text).to_string());
        self.by_text.insert(key, c);
        Some(c)
    }

    /// What the cell that holds `c` shows.
    pub fn shows(&self, c: char) -> Option<&str> {
        if c == REPLACEMENT {
            return Some("\u{fffd}");
        }
        (u32::from(c) >= WIDE)
            .then(|| self.texts.get(&c))?
            .map(String::as_str)
    }
}

/// `text` as far as a cell holds it, never ending in a joiner.
fn cut(text: &str) -> &str {
    let end = text
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .take_while(|end| *end <= LONGEST)
        .last()
        .unwrap_or(0);
    text[..end].trim_end_matches('\u{200d}')
}

/// Whether `c` takes no column of its own and stays with what is before it.
fn mark(c: char) -> bool {
    matches!(c, '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{300}'..='\u{36f}' | '\u{20d0}'..='\u{20ff}')
}

/// Whether `c` is drawn two columns wide by itself.
fn wide(c: char) -> bool {
    matches!(c,
        '\u{231a}'..='\u{231b}' | '\u{23e9}'..='\u{23ec}' | '\u{23f0}' | '\u{23f3}'
        | '\u{25fd}'..='\u{25fe}' | '\u{2614}'..='\u{2615}' | '\u{2648}'..='\u{2653}'
        | '\u{267f}' | '\u{2693}' | '\u{26a1}' | '\u{26aa}'..='\u{26ab}'
        | '\u{26bd}'..='\u{26be}' | '\u{26c4}'..='\u{26c5}' | '\u{26ce}' | '\u{26d4}'
        | '\u{26ea}' | '\u{26f2}'..='\u{26f3}' | '\u{26f5}' | '\u{26fa}' | '\u{26fd}'
        | '\u{2705}' | '\u{270a}'..='\u{270b}' | '\u{2728}' | '\u{274c}' | '\u{274e}'
        | '\u{2753}'..='\u{2755}' | '\u{2757}' | '\u{2795}'..='\u{2797}' | '\u{27b0}'
        | '\u{27bf}' | '\u{2b1b}'..='\u{2b1c}' | '\u{2b50}' | '\u{2b55}')
        || matches!(c, '\u{1f300}'..='\u{1faff}' | '\u{1f004}' | '\u{1f0cf}' | '\u{1f18e}' | '\u{1f191}'..='\u{1f19a}' | '\u{1f200}'..='\u{1f202}' | '\u{1f210}'..='\u{1f23b}' | '\u{1f240}'..='\u{1f248}' | '\u{1f250}'..='\u{1f251}' | '\u{1f260}'..='\u{1f265}')
            && !text_default(c)
            && !no_emoji(c)
}

/// Emoji above U+1F000 that are one column wide without U+FE0F.
fn text_default(c: char) -> bool {
    matches!(c,
        '\u{1f321}'..='\u{1f32c}' | '\u{1f336}' | '\u{1f37d}' | '\u{1f394}'..='\u{1f39f}'
        | '\u{1f3cb}'..='\u{1f3ce}' | '\u{1f3d4}'..='\u{1f3df}' | '\u{1f3f1}'..='\u{1f3f3}'
        | '\u{1f3f5}'..='\u{1f3f7}' | '\u{1f43f}' | '\u{1f441}' | '\u{1f4fd}'..='\u{1f4fe}'
        | '\u{1f53e}'..='\u{1f54a}' | '\u{1f54f}' | '\u{1f568}'..='\u{1f579}'
        | '\u{1f57b}'..='\u{1f594}' | '\u{1f597}'..='\u{1f5a3}' | '\u{1f5a5}'..='\u{1f5fa}'
        | '\u{1f650}'..='\u{1f67f}' | '\u{1f6c6}'..='\u{1f6cb}' | '\u{1f6cd}'..='\u{1f6cf}'
        | '\u{1f6d3}'..='\u{1f6d4}' | '\u{1f6e0}'..='\u{1f6ea}' | '\u{1f6f0}'..='\u{1f6f3}'
        | '\u{1f700}'..='\u{1f7df}' | '\u{1f800}'..='\u{1f90b}')
}

/// Characters between the emoji above U+1F600 that are none.
fn no_emoji(c: char) -> bool {
    matches!(c,
        '\u{1f6d9}'..='\u{1f6db}' | '\u{1f6ed}'..='\u{1f6ef}' | '\u{1f6fd}'..='\u{1f6ff}'
        | '\u{1f7ec}'..='\u{1f7ef}' | '\u{1f7f1}'..='\u{1f7ff}' | '\u{1f93b}' | '\u{1f946}'
        | '\u{1fa00}'..='\u{1fa6f}' | '\u{1fa7d}'..='\u{1fa7f}' | '\u{1fa8b}'..='\u{1fa8d}'
        | '\u{1fac7}' | '\u{1fac9}'..='\u{1facc}' | '\u{1fadd}'..='\u{1fade}'
        | '\u{1faeb}'..='\u{1faee}' | '\u{1faf9}'..='\u{1faff}')
}

/// Whether U+FE0F makes an emoji of `c`: the one-column characters of
/// Unicode's list, letters and the rest left out.
fn selects(c: char) -> bool {
    matches!(c,
        '#' | '*' | '0'..='9' | '©' | '®' | '‼' | '⁉' | '™' | 'ℹ' | '↔'..='↙' | '↩' | '↪'
        | '⌨' | '⏏' | '⏭'..='⏯' | '⏱' | '⏲' | '⏸'..='⏺' | 'Ⓜ' | '▪' | '▫' | '▶' | '◀'
        | '◻' | '◼' | '☀'..='☄' | '☎' | '☑' | '☘' | '☝' | '☠' | '☢' | '☣' | '☦' | '☪'
        | '☮' | '☯' | '☸'..='☺' | '♀' | '♂' | '♟' | '♠' | '♣' | '♥' | '♦' | '♨' | '♻'
        | '♾' | '⚒' | '⚔'..='⚗' | '⚙' | '⚛' | '⚜' | '⚠' | '⚧' | '⚰' | '⚱' | '⛈' | '⛏'
        | '⛑' | '⛓' | '⛩' | '⛰' | '⛱' | '⛴' | '⛷'..='⛹' | '✂' | '✈' | '✉' | '✌' | '✍'
        | '✏' | '✒' | '✔' | '✖' | '✝' | '✡' | '✳' | '✴' | '❄' | '❇' | '❣' | '❤' | '➡'
        | '⤴' | '⤵' | '⬅'..='⬇')
        || c >= '\u{1f000}' && text_default(c)
        || matches!(c, '\u{1f170}' | '\u{1f171}' | '\u{1f17e}' | '\u{1f17f}')
}

fn emoji(c: char) -> bool {
    wide(c) || selects(c) && !c.is_ascii()
}

/// Whether a skin tone joins `c`.
fn tones(c: char) -> bool {
    matches!(c, '☝' | '⛹' | '✊'..='✍') || matches!(c, '\u{1f385}'..='\u{1faff}')
}

#[cfg(test)]
#[path = "widths_tests.rs"]
mod tests;
