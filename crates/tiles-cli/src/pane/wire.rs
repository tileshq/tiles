//! What the MCP server and the pane say to each other over [`super::link`],
//! and the reader of those bytes (ADR-073). Both ends take lines from
//! another process, so this file reaches only `serde` and `std`: the
//! `pane_line` fuzz target compiles it as it stands.

use serde::{Deserialize, Serialize};

/// Longest line either end takes.
pub const MAX_LINE: usize = 32 * 1024;
/// What the user picked on one pane.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// The dashboard's title, or its only card's.
    pub title: String,
    /// How many cards the pane shows.
    pub cards: usize,
    /// The picks: the focus, then hidden series, sorts and drills by card.
    pub picks: Vec<Pick>,
    /// How many picks were left out so that it fits on a line.
    #[serde(default)]
    pub left_out: usize,
}

/// One pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    /// What the user did.
    pub what: What,
    /// The card, counted from 1 in the order the call lists its cards.
    pub card: usize,
    /// The card's title, as the model wrote it.
    pub title: String,
    /// The positions, from 1, of the rows it is about in the card's
    /// `data.rows`; empty for a card whose rows were fetched.
    pub rows: Vec<usize>,
    /// The labels it is about: empty unless the user opted in.
    pub labels: Vec<String>,
    /// The labels the user shared were left out so that it fits on a line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub labels_cut: bool,
}

/// The kind of a [`Pick`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum What {
    /// A clicked mark's value, focused on every card that holds it.
    Focus {
        /// The column it was picked by.
        column: String,
    },
    /// Series hidden through the card's legend.
    Hidden {
        /// The column that holds the series.
        column: String,
        /// How many.
        series: usize,
    },
    /// The card sorted.
    Sort {
        /// Largest first, or smallest.
        largest_first: bool,
    },
    /// The card drilled into a period.
    Drill {
        /// How many levels down.
        levels: usize,
        /// The date field and timeframe it now draws by.
        by: String,
    },
}

/// The Omni a session uses, as far as its pane must match it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Omni {
    /// Its URL.
    pub url: String,
    /// The one model the user limits it to, if any.
    pub model: Option<String>,
}

/// What the server asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "lowercase", deny_unknown_fields)]
pub enum Ask {
    /// The Omni the session uses, for a card whose rows come from Omni. It
    /// is on the line before the pane's command exists (ADR-073).
    Omni(Omni),
    /// What the user picked; a label only from the origins in `shared`.
    State {
        /// The question's number.
        n: u64,
        /// The origins the user opted in to ([`tiles_mcp::server::Server`]).
        shared: Vec<String>,
    },
    /// Show this card in place of the one the pane shows. Only the id
    /// crosses: the pane reads the card from the cache as it did its first.
    Show {
        /// The question's number, above every one before it ([`Order`]).
        n: u64,
        /// The card's id.
        card: String,
    },
    /// Close the pane, since another takes its place.
    Close,
    /// The pane is in a split that stays open after it, which it closes
    /// itself as it ends: a Ghostty split that was given the pane's command
    /// (ADR-224).
    Split {
        /// Ghostty's process id.
        ghostty: u32,
        /// Ghostty's id of the split's terminal.
        terminal: String,
    },
}

/// Which [`Ask::Show`] a pane takes: none that is a replay or comes after a
/// later question.
#[derive(Debug, Default)]
pub struct Order {
    last: u64,
}

impl Order {
    /// Reads what the server asked, in order, and keeps the last card to
    /// show that is asked for in its turn and that `is_card` takes for a
    /// card's id; none where the pane is to close.
    pub fn show<'a>(
        &mut self,
        asks: &'a [Ask],
        is_card: impl Fn(&str) -> bool,
    ) -> Option<(u64, &'a str)> {
        let mut show = None;
        for ask in asks {
            match ask {
                Ask::Show { n, card } if *n > self.last => {
                    self.last = *n;
                    if is_card(card) {
                        show = Some((*n, card.as_str()));
                    }
                }
                Ask::State { n, .. } => self.last = self.last.max(*n),
                Ask::Show { .. } | Ask::Omni(_) | Ask::Close | Ask::Split { .. } => {}
            }
        }
        show.filter(|_| !asks.contains(&Ask::Close))
    }
}

/// What the pane says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "lowercase", deny_unknown_fields)]
pub enum Say {
    /// The pane started.
    Hello {
        /// Its process id, so a pane that was killed is not taken for a
        /// busy one.
        pid: u32,
        /// The line's token, from the pane's command.
        token: u64,
        /// The card it shows, from the pane's command.
        card: String,
    },
    /// The first frame is on the screen.
    Ready,
    /// The answer to [`Ask::State`] `n`.
    State {
        /// The question's number.
        n: u64,
        /// The card it is about.
        card: String,
        /// What the user picked on it.
        report: Report,
    },
    /// What the user had picked on the card before the one shown now, if
    /// anything; said just before [`Say::State`] with the same number.
    Before {
        /// The question's number.
        n: u64,
        /// That card.
        card: String,
        /// What was picked on it as it went.
        report: Report,
    },
    /// [`Ask::Show`] `n` was read and its card is being drawn.
    Taken {
        /// The question's number.
        n: u64,
    },
    /// The card of [`Ask::Show`] `n` is on the screen.
    Shown {
        /// The question's number.
        n: u64,
    },
    /// The card of [`Ask::Show`] `n` could not be shown, and the one before
    /// it stays: one line.
    Kept {
        /// The question's number.
        n: u64,
        /// Why.
        why: String,
        /// The reason is this pane's own, such as a login it does not have,
        /// so another pane may show the card.
        elsewhere: bool,
    },
    /// The pane could not start, or ended on an error: one line.
    Failed {
        /// Why.
        why: String,
    },
    /// The pane ended.
    Closed,
}

impl Say {
    /// The same, its report's labels and then its last picks left out until
    /// it fits on one line of at most [`MAX_LINE`] bytes, so a long one still
    /// arrives.
    #[must_use]
    pub fn fitted(mut self) -> Self {
        let fits = |say: &Self| serde_json::to_vec(say).is_ok_and(|v| v.len() <= MAX_LINE);
        let mut labels = true;
        while !fits(&self) {
            let (Self::State { report, .. } | Self::Before { report, .. }) = &mut self else {
                break;
            };
            if std::mem::take(&mut labels) {
                for pick in &mut report.picks {
                    pick.labels_cut |= !pick.labels.is_empty();
                    pick.labels.clear();
                }
            } else if report.picks.pop().is_some() {
                report.left_out += 1;
            } else {
                break;
            }
        }
        self
    }
}

/// Lines out of the bytes as they arrive: at most [`MAX_LINE`] bytes are
/// held, and a longer line is dropped whole.
#[derive(Debug, Default)]
pub struct Lines {
    held: Vec<u8>,
    skipping: bool,
}

impl Lines {
    /// Adds to `out` each message `bytes` end, dropping a line that is none.
    pub fn feed<T: for<'de> Deserialize<'de>>(&mut self, bytes: &[u8], out: &mut Vec<T>) {
        for &b in bytes {
            if b == b'\n' {
                if !self.skipping
                    && let Ok(v) = serde_json::from_slice(&self.held)
                {
                    out.push(v);
                }
                self.held.clear();
                self.skipping = false;
            } else if self.held.len() == MAX_LINE {
                self.skipping = true;
                self.held.clear();
            } else if !self.skipping {
                self.held.push(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ask, Lines, MAX_LINE, Order, Say};

    #[test]
    fn only_a_card_asked_for_in_its_turn_is_shown() {
        let show = |n, card: &str| Ask::Show {
            n,
            card: card.into(),
        };
        let state = |n| Ask::State {
            n,
            shared: Vec::new(),
        };
        let is_card = |id: &str| id.len() == 6;
        let mut order = Order::default();
        let mut ask = |asks: &[Ask]| {
            order
                .show(asks, is_card)
                .map(|(n, card)| (n, card.to_string()))
        };
        assert_eq!(ask(&[state(1)]), None);
        assert_eq!(ask(&[show(2, "a1b2c3")]), Some((2, "a1b2c3".into())));
        assert_eq!(ask(&[show(2, "a1b2c3")]), None, "a replay");
        assert_eq!(ask(&[state(5), show(4, "a1b2c3")]), None, "too late");
        assert_eq!(ask(&[show(6, "../../x")]), None, "no card's id");
        assert_eq!(ask(&[show(6, "d4e5f6")]), None, "its number is spent");
        assert_eq!(
            ask(&[show(7, "a1b2c3"), show(8, "d4e5f6")]),
            Some((8, "d4e5f6".into())),
            "the last one"
        );
        assert_eq!(ask(&[show(9, "a1b2c3"), Ask::Close]), None);
        assert_eq!(ask(&[Ask::Close, show(10, "a1b2c3")]), None);
        assert_eq!(ask(&[show(u64::MAX, "a1b2c3")]).unwrap().0, u64::MAX);
        assert_eq!(ask(&[show(0, "a1b2c3"), show(u64::MAX, "d4e5f6")]), None);
    }

    // ADR-224: the split a pane closes as it ends crosses as two plain
    // fields, and is no card to show.
    #[test]
    fn the_split_a_pane_is_in_crosses_the_line_and_shows_no_card() {
        const SPLIT: &str = "5F1C0E0A-7B1D-4E55-9C3A-0D2B6A1F9E77";
        let split = Ask::Split {
            ghostty: 9,
            terminal: SPLIT.into(),
        };
        let line = serde_json::to_string(&split).unwrap();
        assert_eq!(
            line,
            format!(r#"{{"ask":"split","ghostty":9,"terminal":"{SPLIT}"}}"#)
        );
        assert_eq!(serde_json::from_str::<Ask>(&line).unwrap(), split);
        let no_process = r#"{"ask":"split","ghostty":-1,"terminal":"a"}"#;
        assert!(serde_json::from_str::<Ask>(no_process).is_err());
        let mut order = Order::default();
        assert_eq!(order.show(&[split], |_| true), None);
    }

    #[test]
    fn broken_hostile_and_oversized_lines_are_dropped_and_the_next_one_read() {
        let mut lines = Lines::default();
        let mut out: Vec<Say> = Vec::new();
        let mut bytes =
            b"garbage\n{\"say\":\"nothing\"}\n\xff\xfe\n{\"say\":\"hello\",\"pid\":-1}\n".to_vec();
        bytes.extend(std::iter::repeat_n(b'{', MAX_LINE + 10));
        bytes.push(b'\n');
        bytes.extend(b"[".repeat(5000));
        bytes.push(b'\n');
        bytes.extend(b"{\"say\":\"ready\"}\n");
        lines.feed(&bytes, &mut out);
        assert_eq!(out, [Say::Ready]);
        assert_eq!(lines.held, b"");
        // Every split of the bytes reads the same.
        for at in [0, 3, 9, bytes.len() - 4] {
            let mut lines = Lines::default();
            let mut again: Vec<Say> = Vec::new();
            lines.feed(&bytes[..at], &mut again);
            lines.feed(&bytes[at..], &mut again);
            assert_eq!(again, out, "{at}");
        }
    }

    #[test]
    fn a_message_is_read_up_to_the_longest_line_and_never_past_it() {
        for (len, read) in [(MAX_LINE, true), (MAX_LINE + 1, false)] {
            let frame = br#"{"say":"failed","why":""}"#.len();
            let why = "x".repeat(len - frame);
            let line = format!("{{\"say\":\"failed\",\"why\":\"{why}\"}}\n");
            assert_eq!(line.len(), len + 1);
            let mut out: Vec<Say> = Vec::new();
            Lines::default().feed(line.as_bytes(), &mut out);
            assert_eq!(out == [Say::Failed { why }], read, "{len}");
            assert_eq!(out.is_empty(), !read, "{len}");
        }
    }

    #[test]
    fn random_bytes_never_panic_either_parser() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut lines = Lines::default();
        let mut says: Vec<Say> = Vec::new();
        let mut asks: Vec<Ask> = Vec::new();
        for _ in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let bytes = seed.to_le_bytes();
            lines.feed(&bytes, &mut says);
            lines.feed(&bytes, &mut asks);
            assert!(lines.held.len() <= MAX_LINE);
        }
        assert_eq!((says.len(), asks.len()), (0, 0));
    }
}
