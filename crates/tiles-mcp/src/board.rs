//! Several cards on one picture: a row of cards, or a dashboard of rows.
//! [`plan`] decides which cards share a line and how wide each is; [`place`]
//! puts the drawn cards on the picture, line under line.

use crate::card::{CARD_COLS, Fit, Look, MAX_CARDS};

/// A size or a position in cells: columns, rows.
pub type Cells = (u16, u16);

/// Columns between two cards in a row. Each card already keeps a margin
/// around its box, so one column reads as a gutter.
pub const GAP_COLS: u16 = 1;

/// The cards' lines, top to bottom, each card as its index (counting every
/// asked row's cards in order) and its width in columns, and the asked rows
/// that did not fit on one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The lines, top to bottom.
    pub rows: Vec<Vec<(usize, u16)>>,
    /// Each asked row split over several lines: its index, the columns its
    /// cards need side by side at their narrowest, margin included, and the
    /// lines it took.
    pub split: Vec<Split>,
    /// Whether scorecards were moved out of a row they shared with charts,
    /// or up from a lower row, into the top rows.
    pub moved: bool,
}

/// One card as asked for: its widths, and whether it is a scorecard (one
/// headline number), which a dashboard puts in its top rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    /// Its form's widths for its rows.
    pub fit: Fit,
    /// Whether it is a scorecard.
    pub scorecard: bool,
    /// Whether it is a table, whose columns must fit side by side: the
    /// pane never sets it narrower than its form's own minimum.
    pub table: bool,
    /// Whether it stands in a row of its own: a before or an after that
    /// cannot share its scale with the other.
    #[cfg(feature = "compose")]
    pub alone: bool,
}

/// An asked row the terminal was too narrow for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    /// Which row of the dashboard as arranged ([`plan`]), from 0.
    pub row: usize,
    /// Its cards.
    pub cards: usize,
    /// Terminal columns its cards need side by side.
    pub need: u16,
    /// Lines it took.
    pub lines: usize,
}

/// One card's widths in columns: the narrowest that reads, what its
/// content asks for, the widest it stretches to.
type Widths = (u16, u16, u16);

/// Columns a row of `widths` covers, gaps included.
#[must_use]
pub fn span(widths: &[u16]) -> u16 {
    let gaps = u16::try_from(widths.len().saturating_sub(1)).unwrap_or(u16::MAX);
    widths
        .iter()
        .fold(0u16, |a, w| a.saturating_add(*w))
        .saturating_add(gaps.saturating_mul(GAP_COLS))
}

/// One card's widths in this terminal: the narrowest that still reads, what
/// its content asks for, and the widest it stretches to so a line reaches
/// the dashboard's width. A form whose range tops out under [`CARD_COLS`]
/// (a scorecard, a slope chart) never passes its own maximum; the others,
/// charts that read better wide, stretch as far as the line needs. On a
/// `full` plan every card stretches, scorecards and slope charts too.
fn widths(fit: Fit, look: &Look, full: bool) -> Widths {
    let ideal = look.card_cols(fit);
    let min = fit.min.max(look.min_cols()).min(ideal);
    let cap = if full || fit.max >= CARD_COLS.1 {
        u16::MAX
    } else {
        fit.max.max(ideal)
    };
    (min, ideal, cap)
}

/// The way to split one asked row of cards over lines, in order, that
/// fits the room at the cards' narrowest: the fewest lines, then the lines
/// whose widths (as asked for) differ least, so three scorecards over 80
/// columns take two and one and a line chart beside two scorecards puts
/// the scorecards together; then the fuller lines first.
fn split_row(cards: &[Widths], room: u16) -> Vec<std::ops::Range<usize>> {
    let n = cards.len();
    let cuts = u32::try_from(n.saturating_sub(1)).unwrap_or(0).min(15);
    let lines = |mask: u32| {
        let mut out = Vec::new();
        let mut at = 0;
        for i in 0..n {
            if i + 1 == n || mask & (1 << i) != 0 {
                out.push(at..i + 1);
                at = i + 1;
            }
        }
        out
    };
    let widths = |r: &std::ops::Range<usize>, pick: fn(&Widths) -> u16| {
        span(&cards[r.clone()].iter().map(pick).collect::<Vec<_>>())
    };
    (0..1u32 << cuts)
        .map(lines)
        .filter(|ls| ls.iter().all(|r| widths(r, |c| c.0) <= room))
        .min_by_key(|ls| {
            let spans: Vec<u16> = ls.iter().map(|r| widths(r, |c| c.1)).collect();
            let spread = spans.iter().max().unwrap_or(&0) - spans.iter().min().unwrap_or(&0);
            let lens: Vec<std::cmp::Reverse<usize>> =
                ls.iter().map(|r| std::cmp::Reverse(r.len())).collect();
            (ls.len(), spread, lens)
        })
        .unwrap_or_else(|| (0..n).map(|i| i..i + 1).collect())
}

/// Widths for one line of cards, `(min, ideal, cap)` each, as close to
/// `target` columns as their ranges allow: what each asks for, narrowed
/// alike when the line is too wide, widened alike when it is short. Columns
/// left over by the even step go one each to the first cards that can take
/// them.
fn fill(cards: &[Widths], target: u16) -> Vec<u16> {
    let gaps = span(&vec![0; cards.len()]);
    let avail = u32::from(target.saturating_sub(gaps));
    let sum = |w: &[u16]| w.iter().map(|w| u32::from(*w)).sum::<u32>();
    let ideal: Vec<u16> = cards.iter().map(|c| c.1).collect();
    let mut out = if sum(&ideal) > avail {
        // The widest cap whose line still fits, never under a card's min.
        let at = |cap: u16| -> Vec<u16> { cards.iter().map(|c| c.1.min(cap.max(c.0))).collect() };
        let top = ideal.iter().copied().max().unwrap_or(0);
        (0..=top)
            .rev()
            .map(at)
            .find(|w| sum(w) <= avail)
            .unwrap_or_else(|| cards.iter().map(|c| c.0).collect())
    } else {
        // The highest floor the line has room for, never over a card's cap.
        let at =
            |floor: u16| -> Vec<u16> { cards.iter().map(|c| c.1.max(floor.min(c.2))).collect() };
        let mut lo = 0u16;
        let mut hi = target;
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if sum(&at(mid)) <= avail {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        at(lo)
    };
    let shrunk = sum(&out) < sum(&ideal);
    let mut left = avail.saturating_sub(sum(&out));
    for (w, c) in out.iter_mut().zip(cards) {
        let room = if shrunk { c.1 } else { c.2 };
        if left > 0 && *w < room {
            *w += 1;
            left -= 1;
        }
    }
    out
}

/// The rows a dashboard is drawn in, each card as its index in the order
/// asked: every scorecard first, in order, sharing the top rows (as even as
/// can be, at most [`MAX_CARDS`] to a row: five take three and two), then
/// each asked row's other cards in a row of their own. A scorecard beside
/// a chart would be stretched to the chart's height, a tall card with one
/// number in it.
fn arrange(rows: &[Vec<Ask>]) -> Vec<Vec<usize>> {
    let mut at = 0;
    let mut cards = Vec::new();
    let mut charts = Vec::new();
    for row in rows {
        let mut others = Vec::new();
        for ask in row {
            if ask.scorecard {
                cards.push(at);
            } else {
                others.push(at);
            }
            at += 1;
        }
        if !others.is_empty() {
            charts.push(others);
        }
    }
    let mut out = Vec::new();
    if !cards.is_empty() {
        let k = cards.len().div_ceil(MAX_CARDS);
        let (each, extra) = (cards.len() / k, cards.len() % k);
        let mut from = 0;
        for i in 0..k {
            let len = each + usize::from(i < extra);
            out.push(cards[from..from + len].to_vec());
            from += len;
        }
    }
    out.extend(charts);
    out
}

/// Most charts side by side in the invisible screen.
#[cfg(feature = "compose")]
const ABREAST: usize = 3;

/// Narrowest chart among others, in the invisible screen and on the
/// interactive pane: a scorecard's width, so two stand side by side in 80
/// columns and three in 120.
const CLOSE: u16 = 35;

/// `rows` with each card that stands alone in a row of its own.
#[cfg(feature = "compose")]
fn alone(rows: Vec<Vec<usize>>, asks: &[Ask]) -> Vec<Vec<usize>> {
    rows.into_iter()
        .flat_map(|row| {
            row.chunk_by(|a, b| !asks[*a].alone && !asks[*b].alone)
                .map(<[usize]>::to_vec)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// [`widths`] of card `i`, a chart among others as narrow as [`CLOSE`]; on
/// a `full` plan with no widest width, and a table there as narrow as its
/// form allows and no narrower, since a table short of room for its columns
/// is refused where a chart drops labels.
fn close(asks: &[Ask], i: usize, look: &Look, full: bool) -> Widths {
    let (min, ideal, cap) = widths(asks[i].fit, look, full);
    let kept = full && asks[i].table;
    let min = if asks.len() > 1 && !asks[i].scorecard && !kept {
        min.min(CLOSE.max(look.min_cols()))
    } else {
        min
    };
    (min, ideal, cap)
}

/// Whether a row is one chart that asks for the whole width, such as a line
/// over months, under charts that do not: it keeps its row.
#[cfg(feature = "compose")]
fn apart(row: &[usize], over: Option<&[usize]>, asks: &[Ask]) -> bool {
    let wide = |i: &usize| asks[*i].fit.ideal >= CARD_COLS.1;
    matches!(row, [i] if wide(i)) && !over.is_some_and(|o| o.len() > 1 && o.iter().all(wide))
}

/// `rows` with their charts three in a row and the rest beneath, fewer in a
/// row where three do not fit. Rows that fit as they were asked for stay as
/// they are; where one does not, its neighbours are packed with it, so two
/// rows of three become three of two and not four of two and one.
#[cfg(feature = "compose")]
fn repack(
    rows: &[Vec<usize>],
    asks: &[Ask],
    min: &dyn Fn(usize) -> u16,
    room: u16,
) -> Vec<Vec<usize>> {
    let fits = |line: &[usize]| span(&line.iter().map(|i| min(*i)).collect::<Vec<_>>()) <= room;
    let keeps = |r: usize| {
        let over = r.checked_sub(1).map(|o| &rows[o][..]);
        apart(&rows[r], over, asks) || rows[r].iter().all(|i| asks[*i].scorecard || asks[*i].alone)
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let end = (at..rows.len()).find(|r| keeps(*r)).unwrap_or(rows.len());
        if end == at {
            out.push(rows[at].clone());
            at += 1;
            continue;
        }
        let group = &rows[at..end];
        at = end;
        if group.iter().all(|r| r.len() <= ABREAST && fits(r)) {
            out.extend_from_slice(group);
            continue;
        }
        let cards: Vec<usize> = group.concat();
        let most = (1..=ABREAST)
            .rev()
            .find(|n| cards.chunks(*n).all(&fits))
            .unwrap_or(1);
        out.extend(cards.chunks(most).map(<[usize]>::to_vec));
    }
    out
}

/// The lines for `rows` of cards in this terminal, as [`arrange`] orders
/// them. Each row stays one line when its cards fit side by side at their
/// narrowest; otherwise it splits over the fewest lines that fit, in
/// order. The dashboard is as wide as its widest line asks for, within the
/// room, and every line is fitted to that width ([`fill`]), so its edges
/// line up where the forms allow.
#[must_use]
pub fn plan(rows: &[Vec<Ask>], look: &Look) -> Plan {
    plan_in(rows, look, look.room(), false)
}

/// The lines for `rows` of cards on the interactive pane (ADR-070,
/// ADR-204): as [`plan`] arranges and splits them, but over `room` columns,
/// a chart among others as narrow as [`CLOSE`] so a row of two stays a row
/// in half a window, and every line, a scorecard line too, fitted to the
/// whole `room` on the grid's tracks ([`crate::grid`]), so every line shares
/// the same outer edges and cards on different lines share theirs.
#[must_use]
pub fn plan_full(rows: &[Vec<Ask>], look: &Look, room: u16) -> Plan {
    plan_in(rows, look, room, true)
}

fn plan_in(rows: &[Vec<Ask>], look: &Look, room: u16, full: bool) -> Plan {
    let asks: Vec<Ask> = rows.iter().flatten().copied().collect();
    let arranged = arrange(rows);
    let mut asked = Vec::new();
    let mut at = 0;
    for row in rows {
        asked.push((at..at + row.len()).collect::<Vec<_>>());
        at += row.len();
    }
    let moved = arranged != asked;
    // The invisible screen's way; the pane fits every line to its width.
    #[cfg(feature = "compose")]
    let grid = look.beside && !full;
    #[cfg(feature = "compose")]
    let arranged = alone(arranged, &asks);
    #[cfg(feature = "compose")]
    let arranged = if grid {
        let min = |i: usize| close(&asks, i, look, false).0;
        repack(&arranged, &asks, &min, room)
    } else {
        arranged
    };
    let mut lines: Vec<Vec<(usize, Widths)>> = Vec::new();
    let mut split = Vec::new();
    for (r, row) in arranged.iter().enumerate() {
        let cards: Vec<(usize, Widths)> = row
            .iter()
            .map(|i| {
                let own = if full {
                    close(&asks, *i, look, true)
                } else {
                    widths(asks[*i].fit, look, false)
                };
                (*i, own)
            })
            .collect();
        #[cfg(feature = "compose")]
        let cards = if grid {
            row.iter()
                .map(|i| (*i, close(&asks, *i, look, false)))
                .collect()
        } else {
            cards
        };
        let parts = split_row(&cards.iter().map(|(_, w)| *w).collect::<Vec<_>>(), room);
        if parts.len() > 1 {
            let mins: Vec<u16> = cards.iter().map(|(_, w)| w.0).collect();
            split.push(Split {
                row: r,
                cards: cards.len(),
                need: span(&mins).saturating_add(look.term_cols.saturating_sub(room)),
                lines: parts.len(),
            });
        }
        for part in parts {
            lines.push(cards[part].to_vec());
        }
    }
    let ideal = |line: &[(usize, Widths)]| span(&line.iter().map(|(_, w)| w.1).collect::<Vec<_>>());
    let width = if full {
        room
    } else {
        lines.iter().map(|l| ideal(l)).max().unwrap_or(0).min(room)
    };
    #[cfg(feature = "compose")]
    let width = if grid {
        even(&lines, &asks, width)
    } else {
        width
    };
    // No line asks for more than that.
    #[cfg(feature = "compose")]
    let ideal = |line: &[(usize, Widths)]| {
        let ideal = ideal(line);
        if grid { ideal.min(width) } else { ideal }
    };
    let rows: Vec<Vec<(usize, u16)>> = lines
        .iter()
        .map(|line| {
            let cards: Vec<Widths> = line.iter().map(|(_, w)| *w).collect();
            let target = width.max(ideal(line).min(room));
            // On the pane a line's cards span whole tracks where they fit.
            let tracks = if full {
                let asked: Vec<(u16, u16)> = cards.iter().map(|c| (c.0, c.1)).collect();
                crate::grid::spans(&asked, target)
            } else {
                None
            };
            let fitted = match tracks {
                Some(tracks) => crate::grid::widths(&tracks, target),
                None => fill(&cards, target),
            };
            line.iter().map(|(i, _)| *i).zip(fitted).collect()
        })
        .collect();
    #[cfg(feature = "compose")]
    let rows = if grid { in_column(rows, &asks) } else { rows };
    Plan { rows, split, moved }
}

/// `width`, or a few columns less, so that the cards of each line of charts
/// are equally wide and the lines' edges meet: a chart a column narrower
/// than its neighbours names other labels on its axis.
#[cfg(feature = "compose")]
fn even(lines: &[Vec<(usize, Widths)>], asks: &[Ask], width: u16) -> u16 {
    let alike = |line: &&Vec<(usize, Widths)>| {
        line.len() > 1
            && line
                .iter()
                .all(|(i, w)| !asks[*i].scorecard && *w == line[0].1)
    };
    let counts: Vec<u16> = lines
        .iter()
        .filter(alike)
        .filter_map(|l| u16::try_from(l.len()).ok())
        .collect();
    let fits = |w: &u16| {
        let each = |n: &u16| {
            w.checked_sub((n - 1) * GAP_COLS)
                .is_some_and(|w| w % n == 0)
        };
        counts.iter().all(each)
    };
    let narrowest = lines
        .iter()
        .map(|l| span(&l.iter().map(|(_, w)| w.0).collect::<Vec<_>>()))
        .max();
    (width.saturating_sub(6).max(narrowest.unwrap_or(0))..=width)
        .rev()
        .find(fits)
        .unwrap_or(width)
}

/// `rows` with a chart left alone in the last line as wide as the chart
/// over it: stretched under three it reads as a chart of another kind.
#[cfg(feature = "compose")]
fn in_column(mut rows: Vec<Vec<(usize, u16)>>, asks: &[Ask]) -> Vec<Vec<(usize, u16)>> {
    if let [.., over, last] = &mut rows[..]
        && let ([(first, width), _, ..], [(i, own)]) = (&over[..], &mut last[..])
        && !asks[*first].scorecard
        && !asks[*i].scorecard
        && !asks[*i].alone
        && !apart(
            &[*i],
            Some(&over.iter().map(|(i, _)| *i).collect::<Vec<_>>()),
            asks,
        )
    {
        *own = (*own).min(*width);
    }
    rows
}

/// Where each drawn card lands, in cells from the picture's top left, for
/// rows of card sizes in cells; and the picture's size in cells. Rows sit
/// directly under one another: each card's own margin keeps them apart.
#[must_use]
pub fn place(sizes: &[Vec<Cells>]) -> (Vec<Vec<Cells>>, Cells) {
    let mut at = Vec::with_capacity(sizes.len());
    let (mut width, mut top) = (0u16, 0u16);
    for row in sizes {
        let mut left = 0u16;
        let mut line = Vec::with_capacity(row.len());
        for (cols, _) in row {
            line.push((left, top));
            left = left.saturating_add(*cols).saturating_add(GAP_COLS);
        }
        let widths: Vec<u16> = row.iter().map(|(c, _)| *c).collect();
        width = width.max(span(&widths));
        top = top.saturating_add(row.iter().map(|(_, r)| *r).max().unwrap_or(0));
        at.push(line);
    }
    (at, (width, top))
}

#[cfg(test)]
mod tests {
    use super::{Ask, GAP_COLS, Plan, Split, place};
    use crate::card::{Fit, Look};

    fn look(cols: u16) -> Look {
        Look {
            term_cols: cols,
            ..Look::default()
        }
    }

    /// A composed session's look.
    #[cfg(feature = "compose")]
    fn beside(cols: u16) -> Look {
        Look {
            beside: true,
            ..look(cols)
        }
    }

    /// A scorecard among others: compact, its form's narrowest width.
    const KPI: Fit = Fit {
        min: 35,
        ideal: 35,
        max: 35,
        wide: false,
    };
    /// A line chart over 12 months.
    const LINE: Fit = Fit {
        min: 48,
        ideal: 72,
        max: 72,
        wide: false,
    };
    /// A bar chart with short labels.
    const BAR: Fit = Fit {
        min: 44,
        ideal: 52,
        max: 72,
        wide: false,
    };
    /// A slope chart, whose range stops short of the widest card.
    const SLOPE: Fit = Fit {
        min: 44,
        ideal: 50,
        max: 56,
        wide: false,
    };
    /// A 12-month paired bar-line chart, opting into wider single cards.
    const COMBO: Fit = Fit {
        min: 52,
        ideal: 120,
        max: 120,
        wide: true,
    };

    /// Plans rows of fits, each a scorecard when it is [`KPI`].
    fn plan(rows: &[Vec<Fit>], look: &Look) -> Plan {
        let asks: Vec<Vec<Ask>> = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|f| Ask {
                        fit: *f,
                        scorecard: *f == KPI,
                        table: *f == TABLE,
                        #[cfg(feature = "compose")]
                        alone: false,
                    })
                    .collect()
            })
            .collect();
        super::plan(&asks, look)
    }

    /// Plans rows of fits for the pane, over `room` columns.
    fn plan_full(rows: &[Vec<Fit>], look: &Look, room: u16) -> Plan {
        let asks: Vec<Vec<Ask>> = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|f| Ask {
                        fit: *f,
                        scorecard: *f == KPI,
                        table: *f == TABLE,
                        #[cfg(feature = "compose")]
                        alone: false,
                    })
                    .collect()
            })
            .collect();
        super::plan_full(&asks, look, room)
    }

    /// A column chart of five bars.
    #[cfg(feature = "compose")]
    const COLUMN: Fit = Fit {
        min: 40,
        ideal: 58,
        max: 72,
        wide: false,
    };

    #[cfg(feature = "compose")]
    #[test]
    fn charts_stand_three_in_a_row_and_the_rest_beneath() {
        // (asked rows, columns of the terminal, cards a line)
        for (asked, cols, lines) in [
            (&[1][..], 200, &[1][..]),
            (&[2], 200, &[2]),
            (&[2], 120, &[2]),
            (&[2], 80, &[2]),
            (&[3], 160, &[3]),
            (&[3], 120, &[3]),
            (&[3], 80, &[2, 1]),
            (&[4], 200, &[3, 1]),
            (&[4], 160, &[3, 1]),
            (&[4], 120, &[3, 1]),
            (&[4], 80, &[2, 2]),
            (&[3, 1], 160, &[3, 1]),
            (&[3, 1], 80, &[2, 2]),
            (&[4, 1], 200, &[3, 2]),
            (&[3, 2], 160, &[3, 2]),
            (&[3, 2], 80, &[2, 2, 1]),
            (&[4, 2], 200, &[3, 3]),
            (&[3, 3], 120, &[3, 3]),
            (&[3, 3], 80, &[2, 2, 2]),
            (&[2], 60, &[1, 1]),
            (&[4], 60, &[1, 1, 1, 1]),
            // As asked, when it fits.
            (&[2, 2], 160, &[2, 2]),
            (&[1, 2], 160, &[1, 2]),
        ] {
            let rows: Vec<Vec<Fit>> = asked.iter().map(|n| vec![COLUMN; *n]).collect();
            let p = plan(&rows, &beside(cols));
            let got: Vec<usize> = p.rows.iter().map(Vec::len).collect();
            assert_eq!(got, lines, "{asked:?} at {cols}");
            assert_eq!(order(&p), (0..asked.iter().sum()).collect::<Vec<_>>());
            for line in widths(&p) {
                assert!(
                    super::span(&line) <= look(cols).room(),
                    "{line:?} at {cols}"
                );
            }
        }
    }

    #[cfg(feature = "compose")]
    #[test]
    fn a_chart_alone_in_the_last_row_is_as_wide_as_the_one_over_it() {
        for cols in [120, 160, 200] {
            let p = widths(&plan(&[vec![COLUMN; 4]], &beside(cols)));
            assert_eq!(p[1], [p[0][0]], "{cols}");
            let p = widths(&plan(&[vec![COLUMN; 3], vec![COLUMN]], &beside(cols)));
            assert_eq!(p[1], [p[0][0]], "{cols}: asked so");
            // Two share the whole width.
            let p = widths(&plan(&[vec![COLUMN; 5 - 1], vec![COLUMN]], &beside(cols)));
            assert_eq!(super::span(&p[1]), super::span(&p[0]), "{cols}");
        }
        // Cards of one kind are equally wide, and the lines' edges meet.
        for asked in [&[3][..], &[4], &[3, 2], &[3, 3], &[2]] {
            for cols in [80, 100, 112, 119, 120, 121, 122, 123, 160, 200] {
                let rows: Vec<Vec<Fit>> = asked.iter().map(|n| vec![COLUMN; *n]).collect();
                let p = widths(&plan(&rows, &beside(cols)));
                for line in &p {
                    assert!(
                        line.iter().all(|w| w == &line[0]),
                        "{asked:?} at {cols}: {p:?}"
                    );
                }
                let spans: Vec<u16> = p
                    .iter()
                    .filter(|l| l.len() > 1)
                    .map(|l| super::span(l))
                    .collect();
                assert!(
                    spans.windows(2).all(|w| w[0] == w[1]),
                    "{asked:?} at {cols}: {p:?}"
                );
            }
        }
        // Lines over months are wide, and several of them a row all the same.
        for (asked, lines) in [
            (&[4, 1][..], &[3, 2][..]),
            (&[3, 1], &[3, 1]),
            (&[4], &[3, 1]),
        ] {
            let rows: Vec<Vec<Fit>> = asked.iter().map(|n| vec![LINE; *n]).collect();
            let p = plan(&rows, &beside(160));
            assert_eq!(p.rows.iter().map(Vec::len).collect::<Vec<_>>(), lines);
        }
        // A wide chart asked for in a row of its own stays wide.
        let p = widths(&plan(&[vec![COLUMN; 3], vec![LINE]], &beside(160)));
        assert_eq!(super::span(&p[1]), super::span(&p[0]));
    }

    fn widths(p: &Plan) -> Vec<Vec<u16>> {
        p.rows
            .iter()
            .map(|l| l.iter().map(|(_, w)| *w).collect())
            .collect()
    }

    fn order(p: &Plan) -> Vec<usize> {
        p.rows.iter().flatten().map(|(i, _)| *i).collect()
    }

    /// Three scorecards over a line chart, the dashboard a model sends for
    /// "revenue, active users and churn, and revenue by month".
    fn kpis_over_a_line() -> Vec<Vec<Fit>> {
        vec![vec![KPI, KPI, KPI], vec![LINE]]
    }

    #[test]
    fn at_200_columns_the_line_chart_stretches_under_the_three_scorecards() {
        let p = plan(&kpis_over_a_line(), &look(200));
        assert_eq!(widths(&p), [vec![35, 35, 35], vec![107]]);
        assert_eq!(order(&p), [0, 1, 2, 3]);
        assert_eq!(p.split, []);
    }

    #[test]
    fn at_120_columns_the_dashboard_keeps_its_rows() {
        let p = plan(&kpis_over_a_line(), &look(120));
        assert_eq!(widths(&p), [vec![35, 35, 35], vec![107]]);
        assert_eq!(p.split, []);
    }

    #[test]
    fn at_80_columns_three_scorecards_split_two_and_one() {
        let p = plan(&kpis_over_a_line(), &look(80));
        assert_eq!(widths(&p), [vec![35, 35], vec![35], vec![72]]);
        assert_eq!(order(&p), [0, 1, 2, 3]);
        assert_eq!(
            p.split,
            [Split {
                row: 0,
                cards: 3,
                need: 115,
                lines: 2
            }]
        );
        for line in widths(&p) {
            assert!(super::span(&line) <= look(80).room());
        }
    }

    #[test]
    fn scorecards_leave_a_row_they_share_with_a_chart_for_the_top_row() {
        // The live ask as the model sent it: all four in one row.
        let row = vec![vec![KPI, KPI, KPI, LINE]];
        for cols in [200, 120] {
            let p = plan(&row, &look(cols));
            assert_eq!(widths(&p), [vec![35, 35, 35], vec![107]], "{cols}");
            assert_eq!(order(&p), [0, 1, 2, 3]);
            assert!(p.moved);
        }
        // A chart first, scorecards after, and scorecards in a lower row
        // all move up.
        let p = plan(&[vec![LINE, KPI], vec![BAR], vec![KPI]], &look(200));
        assert_eq!(order(&p), [1, 3, 0, 2]);
        assert_eq!(widths(&p), [vec![35, 35], vec![72], vec![72]]);
        // Five scorecards take three and two.
        let p = plan(&[vec![KPI; 4], vec![KPI]], &look(200));
        assert_eq!(widths(&p), [vec![35, 35, 35], vec![35, 35]]);
        // Rows already laid out this way do not move.
        assert!(!plan(&kpis_over_a_line(), &look(200)).moved);
        assert!(!plan(&[vec![BAR, LINE]], &look(200)).moved);
    }

    #[test]
    fn mixed_rows_line_up_on_the_widest_line() {
        // A bar chart and a line chart over two bars: the lines fill to the
        // widest line's 125 columns at 200.
        let rows = vec![vec![BAR, LINE], vec![BAR, BAR]];
        let p = plan(&rows, &look(200));
        assert_eq!(widths(&p), [vec![52, 72], vec![62, 62]]);
        // A slope chart stops at its own maximum.
        let p = plan(&[vec![LINE, LINE], vec![SLOPE]], &look(200));
        assert_eq!(widths(&p), [vec![72, 72], vec![56]]);
    }

    #[test]
    fn a_tight_row_narrows_its_widest_cards_first() {
        // 106 columns less the margin leave 98: both narrow to 48, the line
        // chart's narrowest, and the bar chart takes the column left over.
        let p = plan(&[vec![BAR, LINE]], &look(106));
        assert_eq!(widths(&p), [vec![49, 48]]);
        // Two scorecards in 80 columns fit; at 78 they split.
        assert_eq!(widths(&plan(&[vec![KPI, KPI]], &look(80))), [vec![35, 35]]);
        let p = plan(&[vec![KPI, KPI]], &look(78));
        assert_eq!(widths(&p), [vec![35], vec![35]]);
        assert_eq!(p.split[0].need, 79);
    }

    #[test]
    fn on_the_pane_every_line_spans_the_room() {
        // 200 columns less the pane's margin: the scorecards stretch to the
        // charts' edges instead of stopping at their own widest.
        let p = plan_full(&kpis_over_a_line(), &look(200), 196);
        assert_eq!(widths(&p), [vec![65, 64, 65], vec![196]]);
        for line in widths(&p) {
            assert_eq!(super::span(&line), 196);
        }
        // Half a screen: two and one, each line still the whole room.
        let p = plan_full(&kpis_over_a_line(), &look(94), 90);
        assert_eq!(p.rows.len(), 3);
        for line in widths(&p) {
            assert_eq!(super::span(&line), 90);
        }
        // A slope chart stretches too.
        assert_eq!(
            widths(&plan_full(&[vec![SLOPE]], &look(200), 196)),
            [vec![196]]
        );
        // The inline plan is unchanged: scorecards keep their own widest.
        assert_eq!(
            widths(&plan(&kpis_over_a_line(), &look(200)))[0],
            [35, 35, 35]
        );
    }

    /// A table of five rows in two columns.
    const TABLE: Fit = Fit {
        min: 56,
        ideal: 72,
        max: 72,
        wide: false,
    };

    /// The cards of a dashboard asked for in half a window: three
    /// scorecards, a line over twelve weeks, a bar chart beside a line over
    /// six months, and a table.
    fn seven_cards() -> Vec<Vec<Fit>> {
        vec![
            vec![KPI, KPI, KPI],
            vec![LINE],
            vec![BAR, LINE],
            vec![TABLE],
        ]
    }

    fn cards(p: &Plan) -> Vec<Vec<usize>> {
        p.rows
            .iter()
            .map(|r| r.iter().map(|(i, _)| *i).collect())
            .collect()
    }

    #[test]
    fn on_the_pane_two_charts_stay_side_by_side_in_half_a_window() {
        // An 83-column split less the pane's margin. At their forms' own
        // narrowest the bar chart and the line need 44 + 48 + 1 columns, so
        // each stood on a line of its own.
        let p = plan_full(&seven_cards(), &look(83), 79);
        assert_eq!(
            cards(&p),
            [vec![0, 1], vec![2], vec![3], vec![4, 5], vec![6]]
        );
        assert_eq!(widths(&p)[3], [39, 39]);
        for line in widths(&p) {
            assert_eq!(super::span(&line), 79);
        }
        // Only the scorecards' row is named as split: three need 107.
        assert_eq!(
            p.split,
            [Split {
                row: 0,
                cards: 3,
                need: 111,
                lines: 2
            }]
        );
        // Two charts take 71 columns at the least; one column fewer and
        // they stack, as two scorecards do.
        assert_eq!(cards(&plan_full(&seven_cards(), &look(75), 71))[3], [4, 5]);
        let p = plan_full(&seven_cards(), &look(74), 70);
        assert_eq!(
            cards(&p),
            [
                vec![0],
                vec![1],
                vec![2],
                vec![3],
                vec![4],
                vec![5],
                vec![6]
            ]
        );
        // The inline plan keeps each form's own narrowest.
        assert_eq!(cards(&plan(&seven_cards(), &look(83)))[3..5], [[4], [5]]);
    }

    #[test]
    fn on_the_pane_cards_on_different_lines_share_their_edges() {
        // Three scorecards over two charts over three: thirds, halves,
        // thirds, and the thirds begin on the same columns.
        let rows = vec![vec![KPI, KPI, KPI], vec![BAR, LINE], vec![LINE, BAR, BAR]];
        let p = plan_full(&rows, &look(164), 160);
        assert_eq!(
            widths(&p),
            [vec![53, 52, 53], vec![80, 79], vec![53, 52, 53]]
        );
        // A bar-line that asks for far more than the chart beside it takes
        // two thirds of the line.
        let p = plan_full(&[vec![COMBO, BAR]], &look(200), 196);
        assert_eq!(widths(&p), [vec![130, 65]]);
        // A lone card takes the whole line, as before.
        assert_eq!(
            widths(&plan_full(&[vec![BAR]], &look(120), 116)),
            [vec![116]]
        );
    }

    #[test]
    fn on_the_pane_a_table_keeps_its_forms_narrowest_beside_a_chart() {
        // A chart reads at 35 columns; a table short of room for its
        // columns is refused. In half a window the two take a line each.
        let rows = vec![vec![BAR, TABLE]];
        let p = plan_full(&rows, &look(83), 79);
        assert_eq!(cards(&p), [vec![0], vec![1]]);
        assert_eq!(widths(&p), [vec![79], vec![79]]);
        // One column short of 35 + 1 + 56, and at it.
        assert_eq!(cards(&plan_full(&rows, &look(95), 91)).len(), 2);
        let p = plan_full(&rows, &look(96), 92);
        assert_eq!(cards(&p), [vec![0, 1]]);
        assert_eq!(super::span(&widths(&p)[0]), 92);
        assert!(widths(&p)[0][1] >= 56, "{:?}", widths(&p));
        assert!(widths(&p)[0][0] >= 35, "{:?}", widths(&p));
    }

    #[test]
    fn one_card_never_splits() {
        let p = plan(&[vec![LINE]], &look(60));
        assert_eq!(p.split, []);
        assert_eq!(widths(&p), [vec![52]]);
    }

    #[test]
    fn a_wide_combo_card_uses_the_room_alone_and_splits_a_tight_row_as_before() {
        // Alone: bounded by terminal room up to 120 columns.
        assert_eq!(widths(&plan(&[vec![COMBO]], &look(80))), [vec![72]]);
        assert_eq!(widths(&plan(&[vec![COMBO]], &look(120))), [vec![112]]);
        assert_eq!(widths(&plan(&[vec![COMBO]], &look(160))), [vec![120]]);
        // Beside a bar chart: fits at 160 columns (bar keeps 52, combo takes
        // the rest of the room), splits at 100 columns (52 + 1 + 44 > 92).
        let p = plan(&[vec![COMBO, BAR]], &look(160));
        assert_eq!(p.split, []);
        assert_eq!(widths(&p), [vec![99, 52]]);
        let p = plan(&[vec![COMBO, BAR]], &look(100));
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.split.len(), 1);
    }

    #[test]
    fn cards_land_left_to_right_then_row_under_row() {
        let (at, size) = place(&[vec![(42, 15), (40, 17)], vec![(72, 20)]]);
        assert_eq!(at, [vec![(0, 0), (42 + GAP_COLS, 0)], vec![(0, 17)]]);
        assert_eq!(size, (82 + GAP_COLS, 37));
    }
}
