//! The recorded sessions the benches replay, from `fixtures/compose/`: one
//! of each harness, the busiest of them and one scrolled by the wheel.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::log;
use tiles_term::compose::types::Rec;

/// Each session's bench name and its file under `fixtures/compose/`.
pub const SESSIONS: [(&str, &str); 5] = [
    // Codex, one card.
    ("codex", "codex.txt"),
    // Claude Code inline, one card, three resizes.
    ("claude", "first-row/claude-inline.txt"),
    // OpenCode in Konsole, one card, eight resizes.
    ("opencode", "konsole/opencode.txt"),
    // OpenCode in kitty, two cards, scrolled by the wheel.
    ("opencode-wheel", "kitty/opencode-wheel.txt"),
    // Pi in WezTerm, four cards moved about: the largest recording.
    ("pi-moved", "wezterm/pi-moved.txt"),
];

/// One recorded session, read once before any bench times it.
pub struct Session {
    /// Its bench name.
    pub name: &'static str,
    /// Its records with their times, in order.
    pub records: Vec<(Duration, Rec<'static>)>,
    /// What the terminal answered at its start.
    pub facts: Facts,
    /// The terminal's first size: rows, columns.
    pub size: (u16, u16),
    /// The bytes the harness wrote, every read joined.
    pub out: Vec<u8>,
    /// Each card a token on screen names, with the rows its token gives.
    pub cards: BTreeMap<String, u16>,
}

impl Session {
    /// The session of `file` under `fixtures/compose/`, named `name`.
    ///
    /// # Panics
    ///
    /// When the file cannot be read, is not a text log, or has no facts or
    /// size: the benches' own fixtures always have both.
    #[must_use]
    pub fn load(name: &'static str, file: &str) -> Self {
        let path = format!(
            "{}/../../fixtures/compose/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let bytes = log::from_text(&text).unwrap_or_else(|| panic!("{path}: not a text log"));
        // The records borrow the log for as long as the bench runs.
        let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        let records: Vec<(Duration, Rec<'static>)> = log::read(bytes)
            .map(|(us, rec)| (Duration::from_micros(us), rec))
            .collect();
        let facts = records
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Facts(json) => Facts::from_json(json),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{path}: no facts"));
        let size = records
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Resize { rows, cols } => Some((*rows, *cols)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{path}: no size"));
        let out: Vec<u8> = records
            .iter()
            .filter_map(|(_, r)| match r {
                Rec::Out(b) => Some(*b),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let cards = tokens(&out);
        Self {
            name,
            records,
            facts,
            size,
            out,
            cards,
        }
    }

    /// Every session in [`SESSIONS`].
    #[must_use]
    pub fn all() -> Vec<Self> {
        SESSIONS
            .iter()
            .map(|(name, file)| Self::load(name, file))
            .collect()
    }
}

/// Each card id a `[tile:xxxxxx NN/MM]` token in `out` names, with its `MM`.
fn tokens(out: &[u8]) -> BTreeMap<String, u16> {
    let text = String::from_utf8_lossy(out);
    let mut cards = BTreeMap::new();
    for (at, _) in text.match_indices("[tile:") {
        let Some(token) = text.get(at + 6..at + 18) else {
            continue;
        };
        let (id, rest) = token.split_at(6);
        let rows = rest
            .strip_prefix(' ')
            .and_then(|r| r.get(3..5))
            .and_then(|r| r.parse::<u16>().ok());
        if let (true, Some(rows)) = (id.bytes().all(|b| b.is_ascii_hexdigit()), rows) {
            cards.entry(id.to_string()).or_insert(rows);
        }
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::{SESSIONS, Session, tokens};

    #[test]
    fn a_token_gives_its_card_and_rows() {
        let got = tokens(b"x[tile:a1b2c3 01/07] T\r\n[tile:a1b2c3 02/07]\r\n[tile:b0b0 1/2]");
        assert_eq!(got.into_iter().collect::<Vec<_>>(), [("a1b2c3".into(), 7)]);
    }

    #[test]
    fn every_session_has_a_size_and_a_card_to_paint() {
        for (name, file) in SESSIONS {
            let s = Session::load(name, file);
            assert!(s.size.0 > 0 && s.size.1 > 0, "{name}");
            assert!(!s.cards.is_empty(), "{name}: no card token");
            assert!(s.facts.cell_px.is_some(), "{name}: no cell size");
        }
    }
}
