//! The interactive pane's grid (ADR-204): how many of a line's tracks each
//! of its cards spans, so cards on different lines share their edges.
//!
//! A line is cut into [`UNITS`] tracks from [`WIDE`] columns up and into half
//! as many below, with one gap between cards. Cards that ask for about the
//! same width share the line evenly; one that asks for far more than the
//! chart beside it takes more tracks. Pure arithmetic, no engine.

use crate::board::GAP_COLS;

/// The tracks of a wide line: halves, thirds and quarters all end on one.
pub const UNITS: u16 = 12;

/// Columns from which a line has all [`UNITS`] tracks: three cards of the
/// narrowest width fit side by side. A narrower line has every second
/// track, six in all.
pub const WIDE: u16 = 108;

/// How far from an even share, in tracks, a card's own share of the line
/// must be before the line gives up equal spans: a little wider reads as a
/// mistake, far wider as a wide card.
const UNEVEN: f32 = 1.5;

/// Where track `j` begins, in columns from the line's left edge: the room
/// and one gap past it shared out evenly, so a span's columns and the gap
/// after it together are its tracks.
fn edge(j: u16, room: u16) -> u16 {
    let whole = u32::from(room) + u32::from(GAP_COLS);
    let at = (u32::from(j) * whole + u32::from(UNITS) / 2) / u32::from(UNITS);
    u16::try_from(at).unwrap_or(u16::MAX)
}

/// The columns of a card that begins on track `from` and spans `span`
/// tracks of a line `room` wide.
#[must_use]
pub fn cols(from: u16, span: u16, room: u16) -> u16 {
    let from = from.min(UNITS);
    span_cols(from, from.saturating_add(span).min(UNITS), room)
}

/// The columns of a card spanning tracks `from..to` of a line `room` wide.
fn span_cols(from: u16, to: u16, room: u16) -> u16 {
    edge(to, room)
        .saturating_sub(edge(from, room))
        .saturating_sub(GAP_COLS)
}

/// Every way to share [`UNITS`] tracks among `n` cards in whole `step`s,
/// each card at least one step.
fn shares(n: usize, step: u16) -> Vec<Vec<u16>> {
    fn go(left: u16, n: usize, step: u16, at: &mut Vec<u16>, out: &mut Vec<Vec<u16>>) {
        if n == 1 {
            at.push(left);
            out.push(at.clone());
            at.pop();
            return;
        }
        let rest = u16::try_from(n - 1)
            .unwrap_or(u16::MAX)
            .saturating_mul(step);
        let mut s = step;
        while s.saturating_add(rest) <= left {
            at.push(s);
            go(left - s, n - 1, step, at, out);
            at.pop();
            s += step;
        }
    }
    let mut out = Vec::new();
    if n >= 1 && u16::try_from(n).is_ok_and(|n| n.saturating_mul(step) <= UNITS) {
        go(UNITS, n, step, &mut Vec::new(), &mut out);
    }
    out
}

/// The tracks each card of one line spans, for cards given as their least
/// and wanted widths in columns: equal where every card's own share of the
/// line is within [`UNEVEN`] tracks of an even one, else the whole spans
/// nearest the cards' shares; always spans that leave no card under its
/// least width. `None` where no whole spans fit them all.
#[must_use]
pub fn spans(cards: &[(u16, u16)], room: u16) -> Option<Vec<u16>> {
    let n = cards.len();
    let total: f32 = cards.iter().map(|c| f32::from(c.1)).sum();
    if n == 0 || total <= 0.0 {
        return None;
    }
    let share: Vec<f32> = cards
        .iter()
        .map(|c| f32::from(UNITS) * f32::from(c.1) / total)
        .collect();
    let fits = |s: &Vec<u16>| {
        let mut from = 0;
        cards.iter().zip(s).all(|(c, tracks)| {
            let wide = span_cols(from, from + tracks, room);
            from += tracks;
            wide >= c.0
        })
    };
    #[allow(clippy::cast_precision_loss)] // At most twelve cards.
    let even = f32::from(UNITS) / n as f32;
    let alike = share.iter().all(|s| (s - even).abs() < UNEVEN);
    let off = |s: &Vec<u16>| -> (u32, u16) {
        let miss: f32 = s
            .iter()
            .zip(&share)
            .map(|(u, own)| (f32::from(*u) - if alike { even } else { *own }).abs())
            .sum();
        let spread = s.iter().max().unwrap_or(&0) - s.iter().min().unwrap_or(&0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A few tracks.
        let miss = (miss * 1000.0).round().max(0.0) as u32;
        (miss, spread)
    };
    let step = if room >= WIDE { 1 } else { 2 };
    shares(n, step).into_iter().filter(fits).min_by_key(off)
}

/// The widths in columns of cards spanning `spans` tracks of a line `room`
/// wide, which together with their gaps cover the room exactly.
#[must_use]
pub fn widths(spans: &[u16], room: u16) -> Vec<u16> {
    let mut from = 0;
    spans
        .iter()
        .map(|tracks| {
            let wide = span_cols(from, from + tracks, room);
            from += tracks;
            wide
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{UNITS, WIDE, spans, widths};
    use crate::board::{GAP_COLS, span};

    /// A scorecard among others: `(least, wanted)` columns.
    const KPI: (u16, u16) = (35, 35);
    /// A chart among others, such as a bar chart of five short labels.
    const CHART: (u16, u16) = (35, 55);
    /// A line over thirty points.
    const LINES: (u16, u16) = (35, 72);
    /// A twelve-month bar-line, which asks for far more than a chart.
    const COMBO: (u16, u16) = (35, 120);

    #[test]
    fn cards_that_ask_alike_share_a_line_evenly() {
        assert_eq!(spans(&[KPI, KPI, KPI], 196), Some(vec![4, 4, 4]));
        assert_eq!(spans(&[CHART, CHART], 196), Some(vec![6, 6]));
        assert_eq!(spans(&[CHART; 4], 196), Some(vec![3, 3, 3, 3]));
        assert_eq!(spans(&[CHART], 196), Some(vec![12]));
        // A little more asked for is no reason for uneven cards.
        assert_eq!(spans(&[LINES, CHART], 196), Some(vec![6, 6]));
        assert_eq!(spans(&[LINES, CHART, CHART], 196), Some(vec![4, 4, 4]));
    }

    #[test]
    fn a_card_that_asks_for_far_more_takes_more_tracks() {
        assert_eq!(spans(&[COMBO, CHART], 196), Some(vec![8, 4]));
        assert_eq!(spans(&[CHART, COMBO], 196), Some(vec![4, 8]));
        // Never so many that the chart beside it goes under its least width.
        let s = spans(&[COMBO, CHART], 79).unwrap();
        assert_eq!(s, [6, 6], "35 of 79 columns is more than a third");
        assert!(widths(&s, 79).iter().all(|w| *w >= 35));
    }

    #[test]
    fn a_line_under_the_wide_width_has_six_tracks() {
        for room in 71..WIDE {
            for cards in [vec![CHART, CHART], vec![COMBO, CHART], vec![CHART]] {
                if let Some(s) = spans(&cards, room) {
                    assert!(s.iter().all(|t| t % 2 == 0), "{room}: {s:?}");
                }
            }
        }
        // From the wide width a card may take an odd number of them.
        assert_eq!(spans(&[(35, 100), CHART, CHART], 196), Some(vec![6, 3, 3]));
    }

    #[test]
    fn spans_cover_the_room_exactly_and_never_go_under_a_least_width() {
        for room in 35..=240 {
            for cards in [
                vec![KPI, KPI],
                vec![KPI, KPI, KPI],
                vec![KPI; 4],
                vec![CHART, LINES],
                vec![COMBO, CHART, CHART],
                vec![CHART],
            ] {
                let least = span(&cards.iter().map(|c| c.0).collect::<Vec<_>>());
                let Some(s) = spans(&cards, room) else {
                    // Whole spans can miss a line its cards fit only just.
                    assert!(room < least + 12, "{room}: no spans for {cards:?}");
                    continue;
                };
                assert_eq!(s.iter().sum::<u16>(), UNITS);
                let w = widths(&s, room);
                assert_eq!(span(&w), room, "{cards:?} {s:?}");
                for (wide, card) in w.iter().zip(&cards) {
                    assert!(wide >= &card.0, "{room}: {w:?} for {cards:?}");
                }
            }
        }
    }

    #[test]
    fn spans_share_their_edges_across_lines() {
        // Quarters under halves: every second quarter ends where a half
        // does. Thirds under sixths the same.
        for room in [143, 160, 196, 239] {
            let halves = widths(&[6, 6], room);
            let quarters = widths(&[3, 3, 3, 3], room);
            assert_eq!(halves[0], quarters[0] + GAP_COLS + quarters[1], "{room}");
            let thirds = widths(&[4, 4, 4], room);
            let sixths = widths(&[2; 6], room);
            assert_eq!(thirds[0], sixths[0] + GAP_COLS + sixths[1], "{room}");
            assert_eq!(
                thirds[0] + GAP_COLS + thirds[1],
                span(&sixths[..4]),
                "{room}"
            );
        }
    }

    #[test]
    fn no_spans_for_no_cards_or_cards_that_want_nothing() {
        assert_eq!(spans(&[], 100), None);
        assert_eq!(spans(&[(0, 0)], 100), None);
        // More cards than a narrow line has tracks.
        assert_eq!(spans(&[(1, 1); 7], 100), None);
    }
}
