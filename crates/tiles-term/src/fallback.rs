//! What a terminal without inline images shows for a card: the title, the
//! values on the card, and where the PNG was saved (ADR-004). Every line goes
//! through the one sanitizer.

/// Most value lines shown before the rest are counted.
pub const MAX_VALUE_LINES: usize = 12;

/// One value on a card: its tooltip's text, whether the intent's highlight
/// names its mark, and the series it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    /// The tooltip's text, on one line.
    pub text: String,
    /// Whether the intent's highlight names its mark.
    pub highlighted: bool,
    /// The series its mark is drawn in, where the card names its series;
    /// every value of a card that names none is in one series.
    pub series: Option<String>,
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self {
            text,
            highlighted: false,
            series: None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

/// The text summary of a card, line by line: its title, its values, and
/// where its PNG was saved. Of more than [`MAX_VALUE_LINES`] values it keeps
/// that many: the highlighted ones first, then the others, and within each
/// group each series' latest, the last of that series in the card's order,
/// before the newest of the rest. It lists the kept highlighted ones, a count of those left out,
/// and the other kept ones, each group in the card's order; where every kept
/// value is highlighted, the count comes before them.
#[must_use]
pub fn summary(title: &str, values: &[Value], png: &str) -> Vec<String> {
    let mut out = vec![format!("▍ {}", crate::sanitize::line(title, 90))];
    let line = |v: &Value| format!("  {}", crate::sanitize::line(&v.text, 100));
    if values.len() <= MAX_VALUE_LINES {
        out.extend(values.iter().map(line));
    } else {
        let mut seen = std::collections::HashSet::new();
        let mut rank: Vec<(bool, bool, usize)> = (0..values.len())
            .rev()
            .map(|i| (values[i].highlighted, seen.insert(&values[i].series), i))
            .collect();
        rank.sort_unstable_by(|a, b| b.cmp(a));
        let mut kept: Vec<usize> = rank[..MAX_VALUE_LINES].iter().map(|r| r.2).collect();
        kept.sort_unstable();
        let (lead, rest): (Vec<usize>, Vec<usize>) =
            kept.into_iter().partition(|&i| values[i].highlighted);
        let (before, after) = if rest.is_empty() {
            (rest, lead)
        } else {
            (lead, rest)
        };
        out.extend(before.iter().map(|&i| line(&values[i])));
        out.push(format!("  … {} more", values.len() - MAX_VALUE_LINES));
        out.extend(after.iter().map(|&i| line(&values[i])));
    }
    out.push(format!("  PNG: {}", crate::sanitize::line(png, 300)));
    out
}

/// Most lines of a card drawn as text in a terminal that shows no picture.
pub const MAX_TEXT_LINES: usize = 64;

/// `line` on rows of `cols` columns, a character a column: one that fits is
/// itself; a longer one goes on on the next rows, after four spaces where
/// the rows are 16 columns or more. It breaks at a space in a row's second
/// half, which is dropped, else at the row's end, as a path does.
#[must_use]
pub fn wrapped(line: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(1);
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= cols {
        return vec![line.to_string()];
    }
    let indent = if cols >= 16 { "    " } else { "" };
    let mut out: Vec<String> = Vec::new();
    let mut rest = &chars[..];
    let mut room = cols;
    while rest.len() > room {
        let space = (room / 2..=room).rev().find(|i| rest[*i] == ' ');
        let (piece, next) = match space {
            Some(at) => (&rest[..at], &rest[at + 1..]),
            None => rest.split_at(room),
        };
        let lead = if out.is_empty() { "" } else { indent };
        out.push(lead.chars().chain(piece.iter().copied()).collect());
        rest = next;
        room = cols - indent.len();
    }
    if !rest.is_empty() {
        out.push(indent.chars().chain(rest.iter().copied()).collect());
    }
    out
}

/// A card's `text`, its last line where its picture was saved, as the rows
/// of a block `cols` columns wide: each line [`wrapped`], and of more than
/// [`MAX_TEXT_LINES`] rows the first, a count of those left out, and the
/// picture's.
#[must_use]
pub fn block(text: &[String], cols: usize) -> Vec<String> {
    let Some((png, body)) = text.split_last() else {
        return Vec::new();
    };
    let mut png = wrapped(png, cols);
    png.truncate(MAX_TEXT_LINES / 2);
    let mut out: Vec<String> = body.iter().flat_map(|l| wrapped(l, cols)).collect();
    let room = MAX_TEXT_LINES - png.len();
    if out.len() > room {
        let more = out.len() - (room - 1);
        out.truncate(room - 1);
        // As wide as a row at most, as every other row is.
        let left_out = format!("  … {more} more lines");
        out.push(left_out.chars().take(cols.max(1)).collect());
    }
    out.extend(png);
    out
}

#[cfg(test)]
mod tests {
    use super::{MAX_TEXT_LINES, MAX_VALUE_LINES, Value, block, summary, wrapped};

    #[test]
    fn a_line_that_fits_is_itself_and_a_longer_one_goes_on_whole() {
        assert_eq!(
            wrapped("  week: W1 · signups: 412", 30),
            ["  week: W1 · signups: 412"]
        );
        // A path has no space: it breaks at the row's end, and reads whole
        // when its rows are joined without the four spaces.
        let path = "  PNG: /home/someone/.cache/tiles/cards/a1b2c3.png";
        let rows = wrapped(path, 20);
        assert!(rows.iter().all(|r| r.chars().count() <= 20), "{rows:?}");
        let joined: String = rows
            .iter()
            .enumerate()
            .map(|(n, r)| if n == 0 { r.as_str() } else { &r[4..] })
            .collect();
        assert_eq!(joined, path);
        assert!(rows[1..].iter().all(|r| r.starts_with("    ")));
        // A title breaks between its words.
        assert_eq!(
            wrapped("▍ Signups dipped in the third week", 24),
            ["▍ Signups dipped in the", "    third week"]
        );
        // A narrow block's rows go on with no spaces before them.
        assert_eq!(wrapped("abcdefghijkl", 5), ["abcde", "fghij", "kl"]);
        assert_eq!(wrapped("", 5), [""]);
        assert_eq!(wrapped("abc", 0), ["a", "b", "c"]);
    }

    #[test]
    fn a_block_is_every_line_wrapped_and_never_loses_the_pictures_path() {
        let text: Vec<String> = ["▍ Signups", "  W1: 120", "  PNG: /c/cards/a1b2c3.png"]
            .map(String::from)
            .to_vec();
        assert_eq!(block(&text, 40), text);
        assert_eq!(
            block(&text, 16),
            [
                "▍ Signups",
                "  W1: 120",
                "  PNG: /c/cards/",
                "    a1b2c3.png"
            ]
        );
        assert_eq!(block(&[], 40), Vec::<String>::new());
        let mut long: Vec<String> = (0..200).map(|n| format!("  W{n}: {n}")).collect();
        long.push("  PNG: /c/cards/a1b2c3.png".into());
        let rows = block(&long, 40);
        assert_eq!(rows.len(), MAX_TEXT_LINES);
        assert_eq!(rows[MAX_TEXT_LINES - 2], "  … 138 more lines");
        assert_eq!(rows[MAX_TEXT_LINES - 1], "  PNG: /c/cards/a1b2c3.png");
        assert_eq!(rows[MAX_TEXT_LINES - 3], "  W61: 61");
        // No row is wider than the block, the count of those left out
        // included.
        let narrow = block(&long, 10);
        assert!(narrow.iter().all(|r| r.chars().count() <= 10), "{narrow:?}");
    }

    #[test]
    fn summary_caps_values_and_names_the_png() {
        let values: Vec<Value> = (0..20).map(|i| format!("W{i}: {i}").into()).collect();
        let s = summary("Signups dipped", &values, "/tmp/c.png");
        assert_eq!(s[0], "▍ Signups dipped");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        // The newest are kept, the earlier counted before them.
        assert_eq!(s[1], "  … 8 more");
        assert_eq!(s[2], "  W8: 8");
        assert_eq!(s[s.len() - 2], "  W19: 19");
        assert_eq!(s.last().unwrap(), "  PNG: /tmp/c.png");
        // As many as fit are listed in order, with no count.
        let s = summary("Signups dipped", &values[..MAX_VALUE_LINES], "/tmp/c.png");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 1);
        assert_eq!(s[1], "  W0: 0");
    }

    /// The highlighted values go first, then the newest of the rest, each
    /// in the card's order; highlighted ones past the cap are counted too,
    /// the newest of them kept.
    #[test]
    fn summary_lists_highlighted_values_before_the_newest() {
        let values: Vec<Value> = (0..20)
            .map(|i| Value {
                text: format!("W{i}: {i}"),
                highlighted: i == 2 || i == 15,
                series: None,
            })
            .collect();
        let s = summary("Signups dipped in W2", &values, "/tmp/c.png");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        assert_eq!(s[1..4], ["  W2: 2", "  W15: 15", "  … 8 more"]);
        assert_eq!(s[4], "  W9: 9");
        assert_eq!(s.iter().filter(|l| *l == "  W15: 15").count(), 1, "{s:?}");
        assert_eq!(s[s.len() - 2], "  W19: 19");
        let all: Vec<Value> = values
            .iter()
            .map(|v| Value {
                highlighted: true,
                ..v.clone()
            })
            .collect();
        let s = summary("Every week", &all, "/tmp/c.png");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        assert_eq!(s[1], "  … 8 more");
        assert_eq!(s[2], "  W8: 8");
        assert_eq!(s[MAX_VALUE_LINES + 1], "  W19: 19");
    }

    /// Each series' last value in the card's order is kept, however its
    /// series is drawn among the others; the rest are the newest.
    #[test]
    fn summary_keeps_each_series_latest_value() {
        let regions = ["A", "B", "C", "D", "E"];
        let values: Vec<Value> = regions
            .iter()
            .flat_map(|r| {
                (1..=12).map(move |m| Value {
                    text: format!("{r} M{m}"),
                    highlighted: false,
                    series: Some((*r).to_string()),
                })
            })
            .collect();
        let s = summary("Five regions", &values, "/tmp/c.png");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        assert_eq!(s[1], "  … 48 more");
        assert_eq!(s[2..6], ["  A M12", "  B M12", "  C M12", "  D M12"]);
        assert_eq!(s[6], "  E M5");
        assert_eq!(s[13], "  E M12");
        // A highlighted series shorter than the cap goes first, whole, and
        // every other series' latest stays among the rest.
        let short: Vec<Value> = values
            .iter()
            .take(4 * 12 + 6)
            .map(|v| Value {
                highlighted: v.series.as_deref() == Some("E"),
                ..v.clone()
            })
            .collect();
        let s = summary("E climbs fastest", &short, "/tmp/c.png");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        assert_eq!(s[1], "  E M1");
        assert_eq!(s[6], "  E M6");
        assert_eq!(s[7], "  … 42 more");
        assert_eq!(s[8..11], ["  A M12", "  B M12", "  C M12"]);
        assert_eq!(s[11..14], ["  D M10", "  D M11", "  D M12"]);
        // Of more highlighted values than fit, each highlighted series'
        // latest is kept, then the newest of them, after the count.
        let two: Vec<Value> = ["X", "Y"]
            .iter()
            .flat_map(|r| {
                (1..=10).map(move |m| Value {
                    text: format!("{r} M{m}"),
                    highlighted: true,
                    series: Some((*r).to_string()),
                })
            })
            .collect();
        let s = summary("X and Y", &two, "/tmp/c.png");
        assert_eq!(s[1], "  … 8 more");
        assert_eq!(s[2..4], ["  X M9", "  X M10"]);
        assert_eq!(s[4], "  Y M1");
        assert_eq!(s[13], "  Y M10");
    }

    #[test]
    fn summary_is_plain_text() {
        let s = summary("\x1b[2Jt", &["v\x1b]52;c;x\x07".into()], "/p\u{2066}");
        assert!(
            s.iter()
                .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char))
        );
    }
}
