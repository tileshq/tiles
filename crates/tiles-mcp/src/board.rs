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
#[allow(clippy::struct_excessive_bools)] // Independent facts of a card's form.
pub struct Ask {
    /// Its form's widths for its rows.
    pub fit: Fit,
    /// Whether it is a scorecard.
    pub scorecard: bool,
    /// Whether it is a table, whose columns must fit side by side: the
    /// pane never sets it narrower than its form's own minimum.
    pub table: bool,
    /// Whether it draws a measure along its periods as a line: the pane
    /// puts the widest such chart under its scorecards.
    pub trend: bool,
    /// The narrowest tile it can be as a scorecard among others, in CSS
    /// pixels, measured for the pane only; 0 where the painter did not
    /// measure one.
    pub tile: u16,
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
/// charts that read better wide, stretch as far as the line needs.
fn widths(fit: Fit, look: &Look) -> Widths {
    let ideal = look.card_cols(fit);
    let min = fit.min.max(look.min_cols()).min(ideal);
    let cap = if fit.max >= CARD_COLS.1 {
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
/// the pane (`kept`) a table stays as narrow as its form allows and no
/// narrower, since a table short of room for its columns is refused where a
/// chart drops labels.
fn close(asks: &[Ask], i: usize, look: &Look, kept: bool) -> Widths {
    let (min, ideal, cap) = widths(asks[i].fit, look);
    let kept = kept && asks[i].table;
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
    let room = look.room();
    let asks: Vec<Ask> = rows.iter().flatten().copied().collect();
    let arranged = arrange(rows);
    let mut asked = Vec::new();
    let mut at = 0;
    for row in rows {
        asked.push((at..at + row.len()).collect::<Vec<_>>());
        at += row.len();
    }
    let moved = arranged != asked;
    #[cfg(feature = "compose")]
    let grid = look.beside;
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
            .map(|i| (*i, widths(asks[*i].fit, look)))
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
    let width = lines.iter().map(|l| ideal(l)).max().unwrap_or(0).min(room);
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
            line.iter()
                .map(|(i, _)| *i)
                .zip(fill(&cards, width.max(ideal(line).min(room))))
                .collect()
        })
        .collect();
    #[cfg(feature = "compose")]
    let rows = if grid { in_column(rows, &asks) } else { rows };
    Plan { rows, split, moved }
}

/// Where one card stands on the pane's grid (ADR-204): its line, the track
/// it begins on and the tracks it spans, of [`crate::grid::UNITS`] to a
/// line. The layout reads these whoever set them: the pane's own
/// arrangement today ([`arrange_pane`]), a user who moves or resizes a tile
/// later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// The card, as its index counting every asked row's cards in order.
    pub card: usize,
    /// Its line, from 0 at the top.
    pub line: usize,
    /// The track it begins on, from 0 at the left.
    pub from: u16,
    /// The tracks it spans.
    pub span: u16,
}

/// The tracks of the pane's widest trend and of the chart beside it, from
/// [`crate::grid::WIDE`] columns: two thirds and a third.
const LEAD: [u16; 2] = [8, 4];

/// Usable columns from which the pane sets more than two scorecards, or
/// more than one chart or table, on a line (ADR-204): a pane of 76
/// columns. A narrower pane puts its scorecards two to a line and every
/// chart and table on a line of its own.
const NARROW: u16 = 72;

/// The pane's own arrangement of a dashboard's cards over `room` columns
/// (ADR-204), whatever rows were asked for. By kind: the scorecards first,
/// each a tile of its own, as many to a line as write their numbers in
/// full, at most [`MAX_CARDS`], or two under [`NARROW`] columns; then the main trend, the trend that asks
/// for the most width, the whole line to itself, or from
/// [`crate::grid::WIDE`] columns beside the next chart; then the other
/// charts and then the tables, in the order asked within each kind: three
/// to a line where a third of the line keeps each at its form's own least
/// width, else two wherever two fit on whole tracks at their narrowest, a
/// chart among others as narrow as [`CLOSE`] and a table never under its
/// form's own least; one to a line under [`NARROW`] columns.
#[must_use]
pub fn arrange_pane(rows: &[Vec<Ask>], look: &Look, room: u16) -> Vec<Spot> {
    let asks: Vec<Ask> = rows.iter().flatten().copied().collect();
    let of = |pick: fn(&Ask) -> bool| -> Vec<usize> {
        (0..asks.len()).filter(|i| pick(&asks[*i])).collect()
    };
    let numbers = of(|a| a.scorecard);
    let narrow = room < NARROW;
    let mut charts = of(|a| !a.scorecard && !a.table);
    let tables = of(|a| a.table && !a.scorecard);
    // The trend that asks for the most width leads, the first of equals.
    let lead = charts
        .iter()
        .copied()
        .filter(|i| asks[*i].trend)
        .max_by_key(|i| (asks[*i].fit.ideal, std::cmp::Reverse(*i)));
    charts.retain(|i| Some(*i) != lead);
    // A card's least and wanted widths in columns.
    let asked = |i: usize| -> (u16, u16) {
        let ask = &asks[i];
        if ask.scorecard && ask.tile > 0 && asks.len() > 1 {
            let cols = (f32::from(ask.tile) / look.width_css(1).max(0.01) - 0.01).ceil();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A few columns.
            let cols = cols.clamp(1.0, f32::from(u16::MAX)) as u16;
            (cols, cols)
        } else {
            let (min, ideal, _) = close(&asks, i, look, true);
            (min, ideal)
        }
    };
    #[cfg(feature = "compose")]
    let single = |i: usize| asks[i].alone;
    #[cfg(not(feature = "compose"))]
    let single = |_: usize| false;
    let fits = |line: &[usize], tracks: &[u16]| {
        let widths = crate::grid::widths(tracks, room);
        line.iter().zip(widths).all(|(i, w)| w >= asked(*i).0)
    };
    let mut spots: Vec<Spot> = Vec::new();
    let mut line = 0;
    let mut put = |cards: &[usize], tracks: &[u16]| {
        let mut from = 0;
        for (card, span) in cards.iter().zip(tracks) {
            spots.push(Spot {
                card: *card,
                line,
                from,
                span: *span,
            });
            from += span;
        }
        line += 1;
    };
    let whole = [crate::grid::UNITS];
    let most = if narrow { 2 } else { MAX_CARDS };
    for l in tile_lines(&numbers, most, &fits) {
        put(l, &equal(l.len()));
    }
    let mut rest: std::collections::VecDeque<usize> = charts.into_iter().chain(tables).collect();
    if let Some(lead) = lead {
        let beside = rest.front().copied().filter(|next| {
            room >= crate::grid::WIDE
                && !asks[*next].table
                && !single(lead)
                && !single(*next)
                && fits(&[lead, *next], &LEAD)
        });
        if let Some(next) = beside {
            rest.pop_front();
            put(&[lead, next], &LEAD);
        } else {
            put(&[lead], &whole);
        }
    }
    // A third of the line each, for three that keep their forms' own least
    // widths there. Four left go two and two, not three and one.
    let thirds = [crate::grid::UNITS / 3; 3];
    let third = |line: &[usize; 3]| {
        let cols = crate::grid::widths(&thirds, room);
        line.iter()
            .zip(cols)
            .all(|(i, w)| !single(*i) && w >= widths(asks[*i].fit, look).0)
    };
    while let Some(card) = rest.pop_front() {
        if !narrow && rest.len() >= 2 && rest.len() != 3 && third(&[card, rest[0], rest[1]]) {
            let line = [card, rest[0], rest[1]];
            rest.drain(..2);
            put(&line, &thirds);
            continue;
        }
        let pair = rest
            .front()
            .copied()
            .filter(|next| !narrow && !single(card) && !single(*next))
            .and_then(|next| {
                crate::grid::spans(&[asked(card), asked(next)], room).map(|t| (next, t))
            });
        if let Some((next, tracks)) = pair {
            rest.pop_front();
            put(&[card, next], &tracks);
        } else {
            put(&[card], &whole);
        }
    }
    spots
}

/// Equal spans for `len` cards that share one line.
fn equal(len: usize) -> Vec<u16> {
    vec![crate::grid::UNITS / u16::try_from(len).unwrap_or(1).max(1); len]
}

/// The scorecards `numbers` over the fewest lines that hold them as equal
/// tiles (`fits`), as even as can be, at most `most` to a line; a
/// scorecard alone on its line always holds.
fn tile_lines<'a>(
    numbers: &'a [usize],
    most: usize,
    fits: &dyn Fn(&[usize], &[u16]) -> bool,
) -> Vec<&'a [usize]> {
    let n = numbers.len();
    let split = |k: usize| -> Vec<&'a [usize]> {
        let (each, extra) = (n / k, n % k);
        let mut from = 0;
        (0..k)
            .map(|i| {
                let len = each + usize::from(i < extra);
                from += len;
                &numbers[from - len..from]
            })
            .collect()
    };
    (n.div_ceil(most).max(1)..=n)
        .map(split)
        .find(|ls| ls.iter().all(|l| l.len() == 1 || fits(l, &equal(l.len()))))
        .unwrap_or_default()
}

/// The lines `spots` make over `room` columns: each line's cards from the
/// left in the order of their tracks, each as wide as the tracks it spans
/// ([`crate::grid`]), so cards on different lines share their edges. A
/// line's spots cover its tracks with none left empty.
#[must_use]
pub fn lines_of(spots: &[Spot], room: u16) -> Plan {
    let mut spots = spots.to_vec();
    spots.sort_by_key(|s| (s.line, s.from));
    let rows = spots
        .chunk_by(|a, b| a.line == b.line)
        .map(|line| {
            line.iter()
                .map(|s| (s.card, crate::grid::cols(s.from, s.span, room)))
                .collect()
        })
        .collect();
    Plan {
        rows,
        split: Vec::new(),
        moved: false,
    }
}

/// The lines for a dashboard's cards on the interactive pane, over `room`
/// columns: the pane's own arrangement ([`arrange_pane`]) set on the grid
/// ([`lines_of`]). Every line spans the whole `room`.
#[must_use]
pub fn plan_pane(rows: &[Vec<Ask>], look: &Look, room: u16) -> Plan {
    lines_of(&arrange_pane(rows, look, room), room)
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

    /// A fit as a card asked for: a scorecard when it is [`KPI`], its tile
    /// 168 px at the least (21 columns of 8), a table when it is [`TABLE`],
    /// a trend when it is a line or a bar-line.
    fn ask(f: Fit) -> Ask {
        Ask {
            fit: f,
            scorecard: f == KPI,
            table: f == TABLE,
            trend: [LINE, SHORT_LINE, COMBO].contains(&f),
            tile: if f == KPI { 168 } else { 0 },
            #[cfg(feature = "compose")]
            alone: false,
        }
    }

    /// Plans rows of fits, each a scorecard when it is [`KPI`].
    fn plan(rows: &[Vec<Fit>], look: &Look) -> Plan {
        let asks: Vec<Vec<Ask>> = rows
            .iter()
            .map(|r| r.iter().map(|f| ask(*f)).collect())
            .collect();
        super::plan(&asks, look)
    }

    /// Plans rows of fits for the pane, over `room` columns.
    fn plan_pane(rows: &[Vec<Fit>], look: &Look, room: u16) -> Plan {
        let asks: Vec<Vec<Ask>> = rows
            .iter()
            .map(|r| r.iter().map(|f| ask(*f)).collect())
            .collect();
        super::plan_pane(&asks, look, room)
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

    /// A table of five rows in two columns.
    const TABLE: Fit = Fit {
        min: 56,
        ideal: 72,
        max: 72,
        wide: false,
    };
    /// A line chart over six months.
    const SHORT_LINE: Fit = Fit {
        min: 48,
        ideal: 60,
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
            vec![BAR, SHORT_LINE],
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
    fn on_the_pane_three_scorecards_share_a_line_in_half_a_window() {
        // An 83-column split less the pane's margin. As cards 35 columns
        // wide at the least the three needed 107, so they stood two and one.
        let p = plan_pane(&seven_cards(), &look(83), 79);
        assert_eq!(cards(&p), [vec![0, 1, 2], vec![3], vec![4, 5], vec![6]]);
        assert_eq!(
            widths(&p),
            [vec![26, 25, 26], vec![79], vec![39, 39], vec![79]]
        );
        // Four tiles of 21 columns and their gaps take 87.
        let four = vec![vec![KPI; 4], vec![LINE]];
        assert_eq!(
            widths(&plan_pane(&four, &look(92), 88))[0],
            [21, 22, 21, 21]
        );
        assert_eq!(widths(&plan_pane(&four, &look(91), 87))[0], [21; 4]);
        // One column fewer: two and two, never three and one.
        assert_eq!(
            cards(&plan_pane(&four, &look(90), 86))[..2],
            [vec![0, 1], vec![2, 3]]
        );
        // Five take three and two; a narrow pane sets two to a line.
        let five = vec![vec![KPI; 5]];
        assert_eq!(
            cards(&plan_pane(&five, &look(124), 120)),
            [vec![0, 1, 2], vec![3, 4]]
        );
        assert_eq!(
            cards(&plan_pane(&seven_cards(), &look(60), 56))[..2],
            [vec![0, 1], vec![2]]
        );
        // Three share a line from 72 usable columns, and under that the
        // pane is narrow, though three tiles of 21 columns would fit.
        assert_eq!(
            cards(&plan_pane(&seven_cards(), &look(76), 72))[0],
            [0, 1, 2]
        );
        assert_eq!(
            cards(&plan_pane(&seven_cards(), &look(75), 71))[..2],
            [vec![0, 1], vec![2]]
        );
        // The inline plan is unchanged: cards of 35 columns, two and one.
        let inline = plan(&seven_cards(), &look(83));
        assert_eq!(cards(&inline)[..2], [vec![0, 1], vec![2]]);
        assert_eq!(widths(&inline)[0], [35, 35]);
    }

    #[test]
    fn on_the_pane_cards_are_ordered_by_kind() {
        // Asked for in another order: a bar chart beside a scorecard, a
        // table, a long line beside a scorecard, a short line.
        let rows = vec![
            vec![BAR, KPI],
            vec![TABLE],
            vec![LINE, KPI],
            vec![SHORT_LINE],
        ];
        let p = plan_pane(&rows, &look(83), 79);
        // The scorecards, the trend that asks for the most width on a line
        // of its own, the other charts as asked, the table.
        assert_eq!(cards(&p), [vec![1, 4], vec![3], vec![0, 5], vec![2]]);
        // Of two trends as wide, the first leads.
        let rows = vec![vec![BAR], vec![LINE, LINE]];
        assert_eq!(
            cards(&plan_pane(&rows, &look(83), 79)),
            [vec![1], vec![0, 2]]
        );
        // With no trend the charts stand two to a line as asked.
        let rows = vec![vec![BAR], vec![SLOPE], vec![BAR]];
        assert_eq!(
            cards(&plan_pane(&rows, &look(83), 79)),
            [vec![0, 1], vec![2]]
        );
    }

    #[test]
    fn on_a_wide_pane_the_trend_stands_beside_a_chart() {
        // 124 columns: the trend on two thirds of the line beside the bar
        // chart, then the short line beside the table, halves.
        let p = plan_pane(&seven_cards(), &look(124), 120);
        assert_eq!(cards(&p), [vec![0, 1, 2], vec![3, 4], vec![5, 6]]);
        assert_eq!(widths(&p), [vec![39, 40, 39], vec![80, 39], vec![60, 59]]);
        // The first third and the last begin and end on the same columns
        // in the scorecards' line and the trend's.
        // From 108 usable columns: the chart beside the trend is 35 wide,
        // and the table takes the tracks its 56 columns need.
        let p = plan_pane(&seven_cards(), &look(112), 108);
        assert_eq!(widths(&p)[1..], [vec![72, 35], vec![44, 63]]);
        // One column fewer is a medium pane: the trend keeps its line.
        let p = plan_pane(&seven_cards(), &look(111), 107);
        assert_eq!(cards(&p), [vec![0, 1, 2], vec![3], vec![4, 5], vec![6]]);
        // A table never stands in the third beside the trend.
        let rows = vec![vec![LINE], vec![TABLE]];
        assert_eq!(
            cards(&plan_pane(&rows, &look(124), 120)),
            [vec![0], vec![1]]
        );
    }

    #[test]
    fn on_a_very_wide_pane_three_charts_share_a_line() {
        // 200 columns: under the trend and the chart beside it, the other
        // three charts take a third of the line each.
        let rows = vec![vec![LINE], vec![BAR], vec![BAR, BAR, BAR]];
        let p = plan_pane(&rows, &look(200), 196);
        assert_eq!(cards(&p), [vec![0, 1], vec![2, 3, 4]]);
        assert_eq!(widths(&p), [vec![130, 65], vec![65, 64, 65]]);
        // Three keep their forms' own narrowest there, 44 columns for a
        // bar chart, from 134 usable columns; one column fewer and they
        // stand two and one.
        let bars = vec![vec![BAR, BAR, BAR]];
        assert_eq!(
            widths(&plan_pane(&bars, &look(138), 134)),
            [vec![44, 44, 44]]
        );
        assert_eq!(
            cards(&plan_pane(&bars, &look(137), 133)),
            [vec![0, 1], vec![2]]
        );
        // Four go two and two, not three and one; five go three and two.
        assert_eq!(
            cards(&plan_pane(&[vec![BAR; 4]], &look(200), 196)),
            [vec![0, 1], vec![2, 3]]
        );
        assert_eq!(
            cards(&plan_pane(&[vec![BAR; 5]], &look(200), 196)),
            [vec![0, 1, 2], vec![3, 4]]
        );
        // A table keeps its 56 columns in its third.
        let rows = vec![vec![BAR, BAR, TABLE]];
        assert_eq!(
            widths(&plan_pane(&rows, &look(174), 170)),
            [vec![56, 56, 56]]
        );
        assert_eq!(
            cards(&plan_pane(&rows, &look(164), 160)),
            [vec![0, 1], vec![2]]
        );
    }

    #[test]
    fn on_the_pane_every_line_spans_the_room() {
        for room in 39..=240u16 {
            let p = plan_pane(&seven_cards(), &look(room + 4), room);
            assert_eq!(order(&p), [0, 1, 2, 3, 4, 5, 6], "at {room}");
            for line in widths(&p) {
                assert_eq!(super::span(&line), room, "{line:?} at {room}");
            }
            // A narrow pane, under 72 usable columns, gives every chart
            // its line, though two charts fit side by side in 71.
            let charts: Vec<usize> = cards(&p)
                .iter()
                .filter(|l| l[0] > 2)
                .map(Vec::len)
                .collect();
            if room < 72 {
                assert_eq!(charts, [1, 1, 1, 1], "at {room}");
            } else if room < 108 {
                assert_eq!(charts, [1, 2, 1], "at {room}");
            } else {
                assert_eq!(charts, [2, 2], "at {room}");
            }
        }
        // A lone card takes the whole room, a slope chart too.
        assert_eq!(
            widths(&plan_pane(&[vec![SLOPE]], &look(200), 196)),
            [vec![196]]
        );
        assert_eq!(
            widths(&plan_pane(&[vec![KPI]], &look(200), 196)),
            [vec![196]]
        );
    }

    #[test]
    fn on_the_pane_a_table_keeps_its_forms_narrowest_beside_a_chart() {
        // A chart may be 35 columns wide beside another, a table never
        // under its form's 56.
        let rows = vec![vec![BAR, TABLE]];
        let p = plan_pane(&rows, &look(83), 79);
        assert_eq!(cards(&p), [vec![0], vec![1]]);
        assert_eq!(widths(&p), [vec![79], vec![79]]);
        // On a medium pane's six tracks a half is under 56 columns, and a
        // third is under 35 until the pane has 106: the two keep a line
        // each up to there, then the table takes two thirds.
        assert_eq!(cards(&plan_pane(&rows, &look(109), 105)).len(), 2);
        let p = plan_pane(&rows, &look(110), 106);
        assert_eq!(cards(&p), [vec![0, 1]]);
        assert_eq!(widths(&p), [vec![35, 70]]);
        // From 108 the table takes seven tracks of twelve.
        let p = plan_pane(&rows, &look(112), 108);
        assert_eq!(cards(&p), [vec![0, 1]]);
        assert_eq!(widths(&p), [vec![44, 63]]);
    }

    #[test]
    fn the_pane_reads_each_tiles_place_and_span() {
        use super::{Spot, arrange_pane, lines_of};
        let asks: Vec<Vec<Ask>> = seven_cards()
            .iter()
            .map(|r| r.iter().map(|f| ask(*f)).collect())
            .collect();
        // The pane's own arrangement in half a window, as data.
        let spots = arrange_pane(&asks, &look(83), 79);
        let at = |card, line, from, span| Spot {
            card,
            line,
            from,
            span,
        };
        assert_eq!(
            spots,
            [
                at(0, 0, 0, 4),
                at(1, 0, 4, 4),
                at(2, 0, 8, 4),
                at(3, 1, 0, 12),
                at(4, 2, 0, 6),
                at(5, 2, 6, 6),
                at(6, 3, 0, 12),
            ]
        );
        // Another arrangement of the same cards is laid out the same way:
        // the table moved up beside the first scorecard, the trend last.
        let moved = [
            at(0, 0, 0, 3),
            at(6, 0, 3, 9),
            at(1, 1, 0, 6),
            at(2, 1, 6, 6),
            at(4, 2, 0, 5),
            at(5, 2, 5, 7),
            at(3, 3, 0, 12),
        ];
        let p = lines_of(&moved, 120);
        assert_eq!(cards(&p), [vec![0, 6], vec![1, 2], vec![4, 5], vec![3]]);
        assert_eq!(
            widths(&p),
            [vec![29, 90], vec![60, 59], vec![49, 70], vec![120]]
        );
        // Given in any order.
        let mut shuffled = moved;
        shuffled.reverse();
        assert_eq!(lines_of(&shuffled, 120), p);
    }

    // The pane's arrangement by its own rules (ADR-204), for every
    // dashboard of up to five cards of six kinds at every pane width. The
    // tiles themselves are read: a span that passed the last track would
    // not show on the drawn page, where the grid cuts it off there.
    #[test]
    fn on_the_pane_every_small_dashboard_keeps_the_arrangements_rules_at_every_width() {
        use super::{Spot, arrange_pane};
        const KINDS: [Fit; 6] = [KPI, LINE, SHORT_LINE, BAR, SLOPE, TABLE];
        for n in 1..=5u32 {
            for code in 0..6usize.pow(n) {
                let fits: Vec<Fit> = (0..n).map(|k| KINDS[code / 6usize.pow(k) % 6]).collect();
                let asks = [fits.iter().map(|f| ask(*f)).collect::<Vec<Ask>>()];
                let of = |pick: &dyn Fn(Fit) -> bool| -> Vec<usize> {
                    (0..fits.len()).filter(|i| pick(fits[*i])).collect()
                };
                // By kind: the scorecards, the trend that asks for the most
                // width (the first of equals), the other charts, the
                // tables, each kind in the order asked.
                let lead = of(&|f| f == LINE || f == SHORT_LINE)
                    .into_iter()
                    .reduce(|best, i| {
                        if fits[i].ideal > fits[best].ideal {
                            i
                        } else {
                            best
                        }
                    });
                let mut order = of(&|f| f == KPI);
                order.extend(lead);
                order.extend(
                    of(&|f| f != KPI && f != TABLE)
                        .into_iter()
                        .filter(|i| Some(*i) != lead),
                );
                order.extend(of(&|f| f == TABLE));
                for room in 39..=240u16 {
                    let mut spots = arrange_pane(&asks, &look(room + 4), room);
                    spots.sort_by_key(|s| (s.line, s.from));
                    let at = || format!("{fits:?} at {room}: {spots:?}");
                    let read: Vec<usize> = spots.iter().map(|s| s.card).collect();
                    assert!(read == order, "each card once, by kind: {}", at());
                    let lines: Vec<&[Spot]> = spots.chunk_by(|a, b| a.line == b.line).collect();
                    for (k, line) in lines.iter().enumerate() {
                        // Lines count from 0 with none left out, and a
                        // line's tiles take its twelve tracks one after
                        // another, the last ending on the twelfth.
                        assert!(line[0].line == k, "line {k}: {}", at());
                        let mut from = 0;
                        for s in *line {
                            assert!(s.from == from && s.span >= 1, "line {k}: {}", at());
                            from += s.span;
                        }
                        assert!(from == 12, "line {k} ends on track {from}: {}", at());
                        // Scorecards share lines with scorecards only: two
                        // to a line on a narrow pane, under 72 columns, and
                        // four at the most; a narrow pane gives every chart
                        // and table its line, a wider one sets three at the
                        // most side by side.
                        let numbers = line.iter().filter(|s| fits[s.card] == KPI).count();
                        assert!(numbers == 0 || numbers == line.len(), "{}", at());
                        let most = match (numbers > 0, room < 72) {
                            (true, true) => 2,
                            (true, false) => 4,
                            (false, true) => 1,
                            (false, false) => 3,
                        };
                        assert!(line.len() <= most, "line {k}: {}", at());
                        // No tile that shares its line is under its least
                        // width: a scorecard's 21 columns, a table's form's
                        // own, a chart's 35 beside one other and its form's
                        // own among three.
                        for s in line.iter().filter(|_| line.len() > 1) {
                            let fit = fits[s.card];
                            let least = if fit == KPI {
                                21
                            } else if fit == TABLE || line.len() == 3 {
                                fit.min
                            } else {
                                35
                            };
                            let wide = crate::grid::cols(s.from, s.span, room);
                            assert!(wide >= least, "card {} is {wide}: {}", s.card, at());
                        }
                        // The main trend has its line to itself, or from
                        // 108 columns two thirds of it beside a chart,
                        // never a table.
                        if Some(line[0].card) == lead && line.len() > 1 {
                            let spans: Vec<u16> = line.iter().map(|s| s.span).collect();
                            assert!(
                                room >= 108 && spans == [8, 4] && fits[line[1].card] != TABLE,
                                "line {k}: {}",
                                at()
                            );
                        }
                    }
                }
            }
        }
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
