//! What a terminal without inline images shows for a card: on the text route
//! one line, its title and where it is (ADR-244). `summary` is the card's
//! title, values and PNG line as the chart result lists them for the model.
//! Every line goes through the one sanitizer.

/// Most value lines shown before the rest are counted.
pub const MAX_VALUE_LINES: usize = 12;

/// A card on the text route, one line: its title and where the card is,
/// with no value and no file path (ADR-244).
#[must_use]
pub fn line(title: &str, place: &str) -> String {
    format!(
        "▍ {} · {}",
        crate::sanitize::line(title, 90),
        crate::sanitize::line(place, 90)
    )
}

/// The card's title, values and PNG line as the chart result lists them for
/// the model; the text drawn on the text route is [`line`]'s.
#[must_use]
pub fn summary(title: &str, values: &[String], png: &str) -> Vec<String> {
    let mut out = vec![format!("▍ {}", crate::sanitize::line(title, 90))];
    for v in values.iter().take(MAX_VALUE_LINES) {
        out.push(format!("  {}", crate::sanitize::line(v, 100)));
    }
    if values.len() > MAX_VALUE_LINES {
        out.push(format!("  … {} more", values.len() - MAX_VALUE_LINES));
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

/// A card's `text` as the rows of a block `cols` columns wide: every line
/// [`wrapped`], and of more than [`MAX_TEXT_LINES`] rows the first
/// [`MAX_TEXT_LINES`] less one, then a count of those left out.
#[must_use]
pub fn block(text: &[String], cols: usize) -> Vec<String> {
    let mut out: Vec<String> = text.iter().flat_map(|l| wrapped(l, cols)).collect();
    if out.len() > MAX_TEXT_LINES {
        let left_out = out.len() - (MAX_TEXT_LINES - 1);
        out.truncate(MAX_TEXT_LINES - 1);
        // As wide as a row at most, as every other row is.
        let more = format!("  … {left_out} more lines");
        out.push(more.chars().take(cols.max(1)).collect());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{MAX_TEXT_LINES, MAX_VALUE_LINES, block, line, summary, wrapped};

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
    fn a_block_is_every_line_wrapped_and_at_most_its_most_rows() {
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
        let long: Vec<String> = (0..200).map(|n| format!("  W{n}: {n}")).collect();
        let rows = block(&long, 40);
        assert_eq!(rows.len(), MAX_TEXT_LINES);
        assert_eq!(rows[MAX_TEXT_LINES - 1], "  … 137 more lines");
        assert_eq!(rows[MAX_TEXT_LINES - 2], "  W62: 62");
        assert_eq!(rows[MAX_TEXT_LINES - 3], "  W61: 61");
        // No row is wider than the block, the count of those left out
        // included.
        let narrow = block(&long, 10);
        assert!(narrow.iter().all(|r| r.chars().count() <= 10), "{narrow:?}");
    }

    /// SAI-517, seen in `OpenCode` in herdr in Rex: a chart drawn as text in
    /// its block's place printed its title, 12 value rows, `… 6 more` and
    /// its picture's path in the cache, and the reply then gave the numbers
    /// again. On the text route a chart is one short plain line: its title
    /// and where the card is, with no value and no file path.
    #[test]
    fn a_chart_on_the_text_route_is_one_line_with_no_values_and_no_path() {
        let rows = block(
            &[line(
                "Signups dipped in W3",
                "in the Tiles window beside this terminal",
            )],
            100,
        );
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].starts_with("▍ Signups dipped in W3"), "{rows:?}");
        for row in &rows {
            for drawn in ["signups: ", "more", "PNG", "/", ".png"] {
                assert!(!row.contains(drawn), "{drawn:?} in {rows:?}");
            }
        }
        let narrow = block(
            &[line(
                "Signups dipped in W3",
                "in the Tiles window beside this terminal",
            )],
            20,
        );
        assert!(narrow.iter().all(|r| r.chars().count() <= 20), "{narrow:?}");
        for row in &narrow {
            for drawn in ["/", "PNG"] {
                assert!(!row.contains(drawn), "{drawn:?} in {narrow:?}");
            }
        }
    }

    #[test]
    fn summary_caps_values_and_names_the_png() {
        let values: Vec<String> = (0..20).map(|i| format!("W{i}: {i}")).collect();
        let s = summary("Signups dipped", &values, "/tmp/c.png");
        assert_eq!(s[0], "▍ Signups dipped");
        assert_eq!(s.len(), 1 + MAX_VALUE_LINES + 2);
        assert_eq!(s[s.len() - 2], "  … 8 more");
        assert_eq!(s.last().unwrap(), "  PNG: /tmp/c.png");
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
