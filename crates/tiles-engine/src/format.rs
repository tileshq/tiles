//! Number formats (playbook T6): thousands separators, a true minus sign,
//! one decimal count per chart, a rate's one decimal on a chart (ADR-257),
//! compact millions and billions (and thousands on a headline, from 10,000 on
//! a big number, ADR-206), and the intent's unit (ADR-012), times and sizes on
//! the step that reads best (ADR-164).

use tiles_intent::Unit;

/// How every number on one chart is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NumberFormat {
    decimals: usize,
    divisor: f64,
    suffix: &'static str,
    unit: Option<Unit>,
    /// Each value to three significant figures with no trailing zeros, in
    /// place of `decimals`: a headline and its change.
    significant: bool,
    /// The significant figures a `significant` format keeps: three, or two
    /// where a series' values have no room for three.
    figures: i32,
    /// The largest magnitude of the values, which picks a time's or a
    /// size's step.
    max: f64,
    /// The fewest decimals (at most two) that keep every value exact on a
    /// step of 1, 1e3, 1e6, 1e9 and 1e12.
    places: [usize; 5],
    /// A time's or a size's name after the number, ` ms` or ` MB`.
    measure: &'static str,
    /// The divisor and suffix the values take with no unit, which a unit
    /// that has no steps of its own keeps.
    count_step: (f64, &'static str),
    /// A big number under [`FULL_BELOW`] and the numbers beside it: each
    /// under it is written in full, and one from it on its own step
    /// (ADR-206).
    full: bool,
    /// An axis's ticks, whose decimals a rate's cap leaves alone (ADR-257).
    ticks: bool,
}

/// From here a big number takes a thousands step; under it the number is
/// written in full, since a count this small is read whole.
const FULL_BELOW: f64 = 10_000.0;

/// The steps a time or a size is written on: a divisor and its name. A
/// size steps by 1,000, so the ticks of a value axis stay round.
fn unit_step(unit: Unit, max: f64) -> Option<(f64, &'static str)> {
    match unit {
        Unit::Ms if max >= 1e3 => Some((1e3, " s")),
        Unit::Ms => Some((1.0, " ms")),
        // Seconds keep the compact millions a count takes.
        Unit::S if max >= 1e6 => None,
        Unit::S => Some((1.0, " s")),
        Unit::Bytes => Some(
            [
                (1e12, " TB"),
                (1e9, " GB"),
                (1e6, " MB"),
                (1e3, " KB"),
                (1.0, " B"),
            ]
            .into_iter()
            .find(|(d, _)| max >= *d)
            .unwrap_or((1.0, " B")),
        ),
        Unit::Percent | Unit::Eur | Unit::Usd | Unit::Gbp => None,
    }
}

/// The most decimals a value is written with; a value that needs more is
/// written in exponent form, `1e-13`, never as zero.
const MOST_DECIMALS: usize = 12;

/// At most this many decimals for a percent on a chart whose largest value is
/// 1% or more (ADR-257).
const RATE_DECIMALS: usize = 1;

/// Which of [`NumberFormat::places`] a divisor's decimals sit in.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A power of ten from 1 to 1e12.
fn step_index(divisor: f64) -> usize {
    ((divisor.log10() / 3.0).round().max(0.0) as usize).min(4)
}

impl NumberFormat {
    /// The format that writes every value in `values` with the fewest
    /// decimals (at most two) that keeps them exact to the shown precision.
    #[must_use]
    pub fn for_values(values: &[f64]) -> Self {
        Self::stepped(values, false)
    }

    /// For a headline and its change: a thousands step as well (262000
    /// reads 262K, as a title writes it), and each value to three
    /// significant figures with no trailing zeros, so 23600 reads 23.6K
    /// and a change of 700 beside it +0.7K. Axes and mark labels keep the
    /// full number. The step is picked after rounding, so 999600 reads 1M.
    #[must_use]
    pub fn for_headline(values: &[f64]) -> Self {
        let rounded: Vec<f64> = values.iter().map(|v| round_significant(*v)).collect();
        Self {
            significant: true,
            ..Self::stepped(&rounded, true)
        }
    }

    /// For a big number, `headline`, and the numbers beside it, its rows
    /// `values` among them: the headline format ([`Self::for_headline`]),
    /// but a headline that rounds to under 10,000 is written in full, 1,284
    /// and not 1.28K, since a count this small is read whole (ADR-206).
    /// The numbers beside it follow it: a change of 53 reads +53, and one
    /// that reaches 10,000 takes its own step, so no line grows long. The
    /// headline decides, not the largest row: rows that fell from 12,000 to
    /// 9,800 read 9,800. A time and a size keep their own steps
    /// ([`Self::with_unit`]).
    #[must_use]
    pub fn for_big_number(values: &[f64], headline: f64) -> Self {
        let all = Self::for_headline(values);
        if headline.abs().round() >= FULL_BELOW {
            return all;
        }
        Self {
            divisor: 1.0,
            suffix: "",
            decimals: all.places[0],
            count_step: (1.0, ""),
            full: true,
            ..all
        }
    }

    /// Whether a time's or a size's step writes the values, not a count's.
    fn on_a_unit_step(&self) -> bool {
        self.unit
            .is_some_and(|unit| unit_step(unit, self.max).is_some())
    }

    fn stepped(values: &[f64], thousands: bool) -> Self {
        let max = values.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let (divisor, suffix) = if max >= 1e9 {
            (1e9, "B")
        } else if max >= 1e6 {
            (1e6, "M")
        } else if thousands && max >= 1e3 {
            (1e3, "K")
        } else {
            (1.0, "")
        };
        let limit = 2;
        let exact = |divisor: f64| {
            (0..=limit)
                .find(|&d| {
                    let k = 10_f64.powi(i32::try_from(d).unwrap_or(0));
                    values.iter().all(|v| {
                        let x = v / divisor * k;
                        (x - x.round()).abs() < 1e-6 * k.max(1.0)
                    })
                })
                .unwrap_or(limit)
        };
        let places = [1.0, 1e3, 1e6, 1e9, 1e12].map(exact);
        Self {
            decimals: places[step_index(divisor)],
            divisor,
            suffix,
            unit: None,
            significant: false,
            figures: 3,
            max,
            places,
            measure: "",
            count_step: (divisor, suffix),
            full: false,
            ticks: false,
        }
    }

    /// Whether a rate's cap holds: a percent on a chart whose largest value
    /// is 1% or more, not on its ticks nor in a headline (ADR-257).
    fn rate_cap_holds(&self) -> bool {
        self.unit == Some(Unit::Percent) && !self.ticks && !self.significant && self.max >= 1.0
    }

    /// At most [`RATE_DECIMALS`] for a percent on a chart whose largest value
    /// is 1% or more (playbook T6, ADR-257); ticks and a headline keep theirs.
    fn rate_capped(self) -> Self {
        if self.rate_cap_holds() {
            Self {
                decimals: self.decimals.min(RATE_DECIMALS),
                ..self
            }
        } else {
            self
        }
    }

    /// The same format, writing `unit` with every value: `31%`, `€8.2M`,
    /// and a time or a size on its own step, `1.5 s`, `1.84 MB`.
    #[must_use]
    pub fn with_unit(self, unit: Option<Unit>) -> Self {
        let (divisor, suffix) = self.count_step;
        let mut out = Self {
            unit,
            measure: "",
            divisor,
            suffix,
            decimals: self.places[step_index(divisor)],
            ..self
        };
        let Some(unit) = unit else {
            return out.rate_capped();
        };
        out.measure = match unit {
            Unit::Ms => " ms",
            Unit::S => " s",
            Unit::Bytes => " B",
            Unit::Percent | Unit::Eur | Unit::Usd | Unit::Gbp => "",
        };
        if let Some((divisor, name)) = unit_step(unit, self.max) {
            out.divisor = divisor;
            out.suffix = "";
            out.measure = name;
            out.decimals = self.places[step_index(divisor)];
        }
        out.rate_capped()
    }

    /// The same step and unit, with the fewest decimals (at most two) that
    /// write `v` exact on that step: a value sent on its own, such as a
    /// target, keeps the decimals it was sent with, not the values'.
    #[must_use]
    pub fn exact_for(self, v: f64) -> Self {
        Self {
            decimals: Self::for_values(&[v]).places[step_index(self.divisor)],
            ..self
        }
        .rate_capped()
    }

    /// The headline format in two significant figures, for a series whose
    /// values have no room for three: 5120 reads 5.1K, 98600 99K, while
    /// 104200 keeps 104K, as no figure left of the point is dropped.
    #[must_use]
    pub fn shorter(self) -> Self {
        Self { figures: 2, ..self }
    }

    /// The same format writing each value to three significant figures with
    /// no trailing zeros, as a log scale's values read: 0.0004, 0.0178.
    #[must_use]
    pub fn in_figures(self) -> Self {
        Self {
            significant: true,
            ..self
        }
    }

    /// The same format for an axis's ticks or a bin's edges, which keep the
    /// decimals their step needs past a rate's cap (ADR-257).
    #[must_use]
    pub fn as_ticks(self) -> Self {
        Self {
            ticks: true,
            ..self
        }
    }

    /// For axis ticks: thousands written `3k` when every tick is a whole
    /// thousand (and no larger compact applies), as the gallery's axes do.
    #[must_use]
    pub fn for_ticks(ticks: &[f64]) -> Self {
        let plain = Self::for_values(ticks).as_ticks();
        let max = ticks.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let thousands = ticks.iter().all(|v| (v / 1000.0).fract() == 0.0);
        if plain.suffix.is_empty() && max >= 1000.0 && thousands {
            Self {
                decimals: 0,
                divisor: 1000.0,
                suffix: "k",
                count_step: (1000.0, "k"),
                ..plain
            }
        } else {
            plain
        }
    }

    /// For one tick of a log scale, a power of ten written on its own:
    /// below 1 with the decimals it needs (0.001), or past
    /// [`MOST_DECIMALS`] in exponent form (1e-13), from 1 as an axis tick
    /// (1, 10, 1k, 1M).
    #[must_use]
    pub fn for_power(v: f64) -> Self {
        let tick = Self::for_ticks(&[v]);
        if v > 0.0 && v < 1.0 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // A tick's power of ten below 1.
            let decimals = (-v.log10()).round().max(0.0) as usize;
            Self {
                decimals,
                places: [decimals; 5],
                ..tick
            }
        } else {
            tick
        }
    }

    /// Writes one value.
    #[must_use]
    pub fn format(&self, v: f64) -> String {
        // Beside a big number in full, a number that reaches 10,000 takes
        // its own step: a target of 12K, a change of −2M.
        if self.full && !self.on_a_unit_step() && v.abs().round() >= FULL_BELOW {
            let own = Self {
                figures: self.figures,
                ..Self::for_headline(&[v])
            };
            return own.with_unit(self.unit).format(v);
        }
        // A value far smaller than the chart's step takes its own, so no
        // number people compare reads as zero: 1,284 beside 1.28M, not
        // 0.00M, and a headline's change +$27K beside $1.03M, not +$0.027M.
        if self.divisor > 1.0 && v != 0.0 && (v / self.divisor).abs() < 0.1 {
            let own = if self.significant {
                Self {
                    figures: self.figures,
                    ..Self::for_headline(&[v])
                }
            } else {
                Self::for_values(&[v])
            };
            return own.with_unit(self.unit).format(v);
        }
        // Zero needs no compact suffix: an axis reads 0, 1k, 2k. A time or
        // a size keeps its name: 0 ms, 200 ms.
        let zero = self.divisor > 1.0 && v == 0.0 && self.measure.is_empty();
        let x = v / self.divisor;
        let decimals = if zero {
            0
        } else if self.significant {
            significant_decimals(x, self.figures)
        } else if self.rate_cap_holds() {
            rate_decimals(x, self.decimals)
        } else {
            self.decimals
        };
        let exponent = decimals > MOST_DECIMALS;
        let mut text = if exponent {
            let figures = if self.significant { self.figures } else { 1 };
            let places = usize::try_from(figures - 1).unwrap_or(0);
            format!("{:.*e}", places, x.abs())
        } else {
            format!("{:.*}", decimals, x.abs())
        };
        if self.significant && text.contains('.') {
            let (mantissa, power) = text.split_once('e').unwrap_or((&text, ""));
            let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
            text = if power.is_empty() {
                mantissa.to_string()
            } else {
                format!("{mantissa}e{power}")
            };
        }
        let (int, frac) = match text.split_once('.') {
            Some((i, f)) => (i.to_string(), Some(f.to_string())),
            None => (text, None),
        };
        let mut grouped = String::new();
        for (i, c) in int.chars().enumerate() {
            if i > 0 && (int.len() - i) % 3 == 0 && !exponent {
                grouped.push(',');
            }
            grouped.push(c);
        }
        let negative = x < 0.0
            && grouped
                .chars()
                .chain(frac.iter().flat_map(|f| f.chars()))
                .any(|c| c != '0' && c != ',');
        let mut out = String::new();
        if negative {
            out.push('\u{2212}');
        }
        out.push_str(match self.unit {
            Some(Unit::Eur) => "€",
            Some(Unit::Usd) => "$",
            Some(Unit::Gbp) => "£",
            Some(Unit::Percent | Unit::Ms | Unit::S | Unit::Bytes) | None => "",
        });
        out.push_str(&grouped);
        if let Some(f) = frac {
            out.push('.');
            out.push_str(&f);
        }
        if !zero {
            out.push_str(self.suffix);
        }
        out.push_str(self.measure);
        if self.unit == Some(Unit::Percent) {
            out.push('%');
        }
        out
    }

    /// Writes a change with its sign: `+12`, `−8`, `0`.
    #[must_use]
    pub fn signed(&self, v: f64) -> String {
        let s = self.format(v);
        if s.starts_with('\u{2212}') || s.chars().filter(char::is_ascii_digit).all(|c| c == '0') {
            s
        } else {
            format!("+{s}")
        }
    }
}

/// A capped rate's decimals for `x`, or, where they would write a rate that
/// is not zero as 0.0% or one under 100% as 100.0%, the fewest past them that
/// do not: 99.95 reads 99.95%, not 100.0% (ADR-257).
fn rate_decimals(x: f64, capped: usize) -> usize {
    let misread = |d: usize| {
        let shown: f64 = format!("{:.*}", d, x.abs()).parse().unwrap_or(0.0);
        (x != 0.0 && shown == 0.0) || (x.abs() < 100.0 && shown >= 100.0)
    };
    if misread(capped) {
        (capped + 1..=MOST_DECIMALS)
            .find(|&d| !misread(d))
            .unwrap_or(capped)
    } else {
        capped
    }
}

/// `x` rounded to three significant figures: 999600 is 1000000.
fn round_significant(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    #[allow(clippy::cast_possible_truncation)] // A power of ten.
    let k = 10_f64.powi(2 - x.abs().log10().floor() as i32);
    (x * k).round() / k
}

/// Decimals that show `x` to `figures` significant figures: to three, 23.6
/// takes one, 0.7 two (then trimmed), 262 none.
fn significant_decimals(x: f64, figures: i32) -> usize {
    if x == 0.0 || !x.is_finite() {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation)] // A power of ten.
    let magnitude = x.abs().log10().floor() as i32;
    usize::try_from(figures - 1 - magnitude).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::NumberFormat;

    fn f(values: &[f64], v: f64) -> String {
        NumberFormat::for_values(values).format(v)
    }

    /// A rate on a chart takes one decimal at most once the chart reaches
    /// 1%; rates all under it keep the decimals that tell them apart, and
    /// ticks and a headline keep theirs (T6, ADR-257).
    #[test]
    fn a_rate_takes_one_decimal_from_one_percent() {
        use tiles_intent::Unit;
        let rate = |values: &[f64], v: f64| {
            NumberFormat::for_values(values)
                .with_unit(Some(Unit::Percent))
                .format(v)
        };
        assert_eq!(rate(&[11.83, 12.41], 11.83), "11.8%");
        assert_eq!(rate(&[4.91, 0.26], 0.26), "0.3%");
        assert_eq!(rate(&[0.42, 0.37], 0.37), "0.37%");
        assert_eq!(rate(&[31.0, 45.0], 45.0), "45%");
        let exact = NumberFormat::for_values(&[11.83, 12.41])
            .with_unit(Some(Unit::Percent))
            .exact_for(12.26);
        assert_eq!(exact.format(12.26), "12.3%", "a target on the chart too");
        let ticks = NumberFormat::for_ticks(&[12.25, 12.5, 12.75]).with_unit(Some(Unit::Percent));
        assert_eq!(ticks.format(12.25), "12.25%", "ticks keep their decimals");
        let headline = NumberFormat::for_headline(&[12.41]).with_unit(Some(Unit::Percent));
        assert_eq!(headline.format(12.41), "12.4%");
    }

    /// One decimal may merge two rates, 12.31% and 12.34% both reading
    /// 12.3%, but never writes a rate under 100% as 100.0% nor one above
    /// zero as 0.0%: those take the decimals they need (ADR-257).
    #[test]
    fn a_capped_rate_never_reads_a_whole_or_no_share_it_is_not() {
        use tiles_intent::Unit;
        let rate = |values: &[f64], v: f64| {
            NumberFormat::for_values(values)
                .with_unit(Some(Unit::Percent))
                .format(v)
        };
        let uptime = [99.91, 99.95, 99.99];
        assert_eq!(rate(&uptime, 99.91), "99.9%");
        assert_eq!(rate(&uptime, 99.95), "99.95%");
        assert_eq!(rate(&uptime, 99.99), "99.99%");
        assert_eq!(rate(&[99.95, 100.0], 100.0), "100.0%");
        assert_eq!(rate(&[12.31, 12.34], 12.31), "12.3%");
        assert_eq!(rate(&[12.31, 12.34], 12.34), "12.3%");
        assert_eq!(rate(&[12.4, 0.03], 0.03), "0.03%");
        assert_eq!(rate(&[12.4, 0.0], 0.0), "0.0%");
        let target = NumberFormat::for_values(&[12.4])
            .with_unit(Some(Unit::Percent))
            .exact_for(99.96);
        assert_eq!(target.format(99.96), "99.96%", "a target on the chart too");
        let edges = NumberFormat::for_values(&[99.8, 99.85, 99.9])
            .as_ticks()
            .with_unit(Some(Unit::Percent));
        assert_eq!(edges.format(99.85), "99.85%", "a bin's edges keep theirs");
    }

    #[test]
    fn whole_numbers_get_separators_and_no_decimals() {
        assert_eq!(f(&[412.0, 431.0, 298.0], 431.0), "431");
        assert_eq!(f(&[1234.0, 98_765.0], 98_765.0), "98,765");
        assert_eq!(f(&[999_999.0], 999_999.0), "999,999");
    }

    #[test]
    fn decimals_are_shared_across_the_chart() {
        assert_eq!(f(&[1.5, 2.0], 2.0), "2.0");
        assert_eq!(f(&[0.125, 0.5], 0.5), "0.50");
    }

    #[test]
    fn millions_and_billions_are_compact() {
        assert_eq!(f(&[1_200_000.0, 3_000_000.0], 1_200_000.0), "1.2M");
        assert_eq!(f(&[4_820_000.0], 4_820_000.0), "4.82M");
        assert_eq!(f(&[2e9, 4e9], 4e9), "4B");
    }

    #[test]
    fn a_value_far_below_the_step_takes_its_own() {
        let values = [1_284_000.5, 1_000_000.0, 1284.0, 1.0, -42.5, 0.0];
        assert_eq!(f(&values, 1_284_000.5), "1.28M");
        assert_eq!(f(&values, 1284.0), "1,284");
        assert_eq!(f(&values, 1.0), "1");
        assert_eq!(f(&values, -42.5), "\u{2212}42.5");
        assert_eq!(f(&values, 0.0), "0");
        assert_eq!(f(&[3e9, 5e7], 5e7), "50M");
    }

    #[test]
    fn a_headline_steps_thousands_but_axes_do_not() {
        use tiles_intent::Unit;
        let usd = NumberFormat::for_headline(&[249_000.0, 262_000.0]).with_unit(Some(Unit::Usd));
        assert_eq!(usd.format(262_000.0), "$262K");
        assert_eq!(usd.signed(13_000.0), "+$13K");
        let users = NumberFormat::for_headline(&[79_400.0, 84_200.0]);
        assert_eq!(users.format(84_200.0), "84.2K");
        assert_eq!(
            NumberFormat::for_headline(&[412.0, 431.0]).format(431.0),
            "431"
        );
        assert_eq!(
            NumberFormat::for_headline(&[4_820_000.0]).format(4_820_000.0),
            "4.82M"
        );
        assert_eq!(f(&[262_000.0], 262_000.0), "262,000");
    }

    // A count under 10,000 is read whole, so the big number writes it in
    // full; the review of a live dashboard found 1.28K for 1,284 customers.
    #[test]
    fn a_big_number_under_ten_thousand_is_written_in_full() {
        use tiles_intent::Unit;
        let big = |v: f64| NumberFormat::for_big_number(&[v], v).format(v);
        assert_eq!(big(999.0), "999");
        assert_eq!(big(1_284.0), "1,284");
        assert_eq!(big(9_999.0), "9,999");
        assert_eq!(big(10_000.0), "10K");
        assert_eq!(big(-1_284.0), "\u{2212}1,284");
        assert_eq!(big(-9_999.0), "\u{2212}9,999");
        assert_eq!(big(-10_000.0), "\u{2212}10K");
        // One that rounds to 10,000 takes the step, and never reads 10,000.
        assert_eq!(big(9_999.4), "9,999");
        assert_eq!(big(9_999.6), "10K");
        // Both places round: a target of 9,999.6 beside a headline in full,
        // and the change beside a headline of 9,999.6, which is on the step.
        assert_eq!(
            NumberFormat::for_big_number(&[1_284.0], 1_284.0).format(9_999.6),
            "10K"
        );
        let near = NumberFormat::for_big_number(&[9_000.0, 9_999.6], 9_999.6);
        assert_eq!(near.signed(999.6), "+1K");
        // A half: in full it rounds to even, and the cut-off away from zero.
        assert_eq!(big(1_284.5), "1,284");
        assert_eq!(big(9_999.5), "10K");
        // In full is every whole digit: from 1,000 no decimals are written,
        // and under 1,000 the three figures a headline has always had.
        assert_eq!(big(1_284.56), "1,285");
        assert_eq!(big(12.345), "12.3");
        assert_eq!(big(0.042), "0.042");
        assert_eq!(big(0.0), "0");
        // From 10,000 it is the headline format, change and all.
        let users = NumberFormat::for_big_number(&[22_900.0, 23_600.0], 23_600.0);
        assert_eq!(users.format(23_600.0), "23.6K");
        assert_eq!(users.signed(700.0), "+0.7K");
        // The headline decides, not a larger row before it: the numbers
        // beside it are in full under 10,000 and on their own step from it.
        let fell = NumberFormat::for_big_number(&[12_000.0, 9_800.0], 9_800.0);
        assert_eq!(fell.format(9_800.0), "9,800");
        assert_eq!(fell.signed(-2_200.0), "\u{2212}2,200");
        assert_eq!(fell.format(12_000.0), "12K");
        let far = NumberFormat::for_big_number(&[2_000_000.0, 1_500.0], 1_500.0);
        assert_eq!(far.format(1_500.0), "1,500");
        assert_eq!(far.signed(-1_998_500.0), "\u{2212}2M");
        let grew = NumberFormat::for_big_number(&[9_800.0, 12_000.0], 12_000.0);
        assert_eq!(grew.format(12_000.0), "12K");
        assert_eq!(grew.signed(2_200.0), "+2.2K");
        // Money and a share follow; a time and a size keep their own steps.
        let usd =
            NumberFormat::for_big_number(&[8_410.0, 9_240.0], 9_240.0).with_unit(Some(Unit::Usd));
        assert_eq!(usd.format(9_240.0), "$9,240");
        assert_eq!(usd.signed(830.0), "+$830");
        assert_eq!(usd.format(10_000.0), "$10K");
        assert_eq!(usd.format(-1_284.0), "\u{2212}$1,284");
        let eur = NumberFormat::for_big_number(&[1_284.25], 1_284.25).with_unit(Some(Unit::Eur));
        assert_eq!(eur.format(1_284.25), "\u{20ac}1,284");
        let pct = NumberFormat::for_big_number(&[1_284.0], 1_284.0).with_unit(Some(Unit::Percent));
        assert_eq!(pct.format(1_284.0), "1,284%");
        let ms = NumberFormat::for_big_number(&[1_284.0], 1_284.0).with_unit(Some(Unit::Ms));
        assert_eq!(ms.format(1_284.0), "1.28 s");
        assert_eq!(ms.format(12_000.0), "12 s");
        let bytes = NumberFormat::for_big_number(&[1_840.0], 1_840.0).with_unit(Some(Unit::Bytes));
        assert_eq!(bytes.format(1_840.0), "1.84 KB");
        // The other headlines keep their step: a value over a column.
        assert_eq!(
            NumberFormat::for_headline(&[1_284.0]).format(1_284.0),
            "1.28K"
        );
    }

    #[test]
    fn a_headline_has_three_significant_figures_and_no_trailing_zeros() {
        let users = NumberFormat::for_headline(&[22_900.0, 23_600.0]);
        assert_eq!(users.format(23_600.0), "23.6K");
        assert_eq!(users.signed(700.0), "+0.7K");
        let arr = NumberFormat::for_headline(&[4_460_000.0, 4_820_000.0, 5_000_000.0]);
        assert_eq!(arr.format(5_000_000.0), "5M");
        assert_eq!(arr.signed(360_000.0), "+0.36M");
        assert_eq!(arr.format(4_823_456.0), "4.82M");
        let usd = NumberFormat::for_headline(&[1_005_000.0, 1_032_000.0])
            .with_unit(Some(tiles_intent::Unit::Usd));
        assert_eq!(usd.format(1_032_000.0), "$1.03M");
        assert_eq!(usd.signed(27_000.0), "+$27K");
        assert_eq!(usd.signed(-27_000.0), "\u{2212}$27K");
        let edge = NumberFormat::for_headline(&[950_000.0, 999_600.0]);
        assert_eq!(edge.format(999_600.0), "1M");
        let usd = NumberFormat::for_headline(&[999_600.0]).with_unit(Some(tiles_intent::Unit::Usd));
        assert_eq!(usd.format(999_600.0), "$1M");
        assert_eq!(
            NumberFormat::for_headline(&[999_960_000.0]).format(999_960_000.0),
            "1B"
        );
        assert_eq!(
            NumberFormat::for_headline(&[998_000.0]).format(998_000.0),
            "998K"
        );
        let small = NumberFormat::for_headline(&[12.345, 3.0]);
        assert_eq!(small.format(12.345), "12.3");
        assert_eq!(small.signed(-0.5), "\u{2212}0.5");
    }

    #[test]
    fn a_shorter_headline_drops_a_decimal_but_no_whole_figure() {
        // ADR-159: a series with no room for three figures takes two,
        // as a decimal fewer; a value of three whole figures keeps them.
        let short = NumberFormat::for_headline(&[5_120.0, 104_200.0]).shorter();
        assert_eq!(short.format(5_120.0), "5.1K");
        assert_eq!(short.format(4_870.0), "4.9K");
        assert_eq!(short.format(98_600.0), "99K");
        assert_eq!(short.format(104_200.0), "104K");
        assert_eq!(short.format(5_000.0), "5K");
        assert_eq!(short.shorter(), short);
        let usd = NumberFormat::for_headline(&[1_032_000.0])
            .shorter()
            .with_unit(Some(tiles_intent::Unit::Usd));
        assert_eq!(usd.format(1_032_000.0), "$1M");
        assert_eq!(usd.format(27_400.0), "$27K");
        assert_eq!(usd.format(4_870.0), "$4.9K");
    }

    #[test]
    fn units_wrap_the_number_and_its_sign() {
        use tiles_intent::Unit;
        let pct = NumberFormat::for_values(&[31.0, 45.0]).with_unit(Some(Unit::Percent));
        assert_eq!(pct.format(31.0), "31%");
        let eur = NumberFormat::for_values(&[8_200_000.0, -200_000.0]).with_unit(Some(Unit::Eur));
        assert_eq!(eur.format(8_200_000.0), "€8.2M");
        assert_eq!(eur.signed(-200_000.0), "\u{2212}€0.2M");
        assert_eq!(eur.signed(1_100_000.0), "+€1.1M");
        assert_eq!(eur.signed(0.0), "€0");
    }

    #[test]
    fn times_take_the_step_that_reads_best() {
        use tiles_intent::Unit;
        let ms = |values: &[f64]| NumberFormat::for_values(values).with_unit(Some(Unit::Ms));
        assert_eq!(ms(&[120.0, 250.0]).format(250.0), "250 ms");
        assert_eq!(ms(&[12.5, 3.0]).format(3.0), "3.0 ms");
        let long = ms(&[800.0, 1500.0, 2250.0]);
        assert_eq!(long.format(1500.0), "1.50 s");
        assert_eq!(long.format(2250.0), "2.25 s");
        // A value far under the step keeps its own: 40 ms, not 0.04 s.
        assert_eq!(long.format(40.0), "40 ms");
        assert_eq!(long.signed(-500.0), "\u{2212}0.50 s");
        let s = NumberFormat::for_values(&[42.0, 3600.0]).with_unit(Some(Unit::S));
        assert_eq!(s.format(42.0), "42 s");
        assert_eq!(s.format(3600.0), "3,600 s");
        let ticks = NumberFormat::for_ticks(&[0.0, 1000.0, 2000.0]).with_unit(Some(Unit::Ms));
        // Zero is written on the axis's step, as its other ticks are.
        assert_eq!(ticks.format(0.0), "0 s");
        assert_eq!(ticks.format(2000.0), "2 s");
        let ticks = NumberFormat::for_ticks(&[0.0, 1000.0, 2000.0]).with_unit(Some(Unit::S));
        assert_eq!(ticks.format(2000.0), "2,000 s");
        assert_eq!(ticks.format(0.0), "0 s");
        let head = NumberFormat::for_headline(&[312.0, 287.0]).with_unit(Some(Unit::Ms));
        assert_eq!(head.format(287.0), "287 ms");
        assert_eq!(head.signed(-25.0), "\u{2212}25 ms");
    }

    #[test]
    fn sizes_step_by_a_thousand() {
        use tiles_intent::Unit;
        let b = |values: &[f64]| NumberFormat::for_values(values).with_unit(Some(Unit::Bytes));
        assert_eq!(b(&[840.0]).format(840.0), "840 B");
        assert_eq!(b(&[1840.0, 2300.0]).format(1840.0), "1.84 KB");
        assert_eq!(b(&[1840.0, 2300.0]).format(2300.0), "2.30 KB");
        assert_eq!(b(&[1_000_000.0, 3_000_000.0]).format(3_000_000.0), "3 MB");
        assert_eq!(b(&[2.5e9]).format(2.5e9), "2.5 GB");
        assert_eq!(b(&[4e12]).format(4e12), "4 TB");
        let bundle = b(&[1_840_000.0, 12_000.0, -3_500.0]);
        assert_eq!(bundle.format(1_840_000.0), "1.84 MB");
        assert_eq!(bundle.signed(12_000.0), "+12 KB");
        assert_eq!(bundle.signed(-3_500.0), "\u{2212}3.5 KB");
        let ticks =
            NumberFormat::for_ticks(&[0.0, 200_000.0, 400_000.0]).with_unit(Some(Unit::Bytes));
        assert_eq!(ticks.format(0.0), "0 KB");
        assert_eq!(ticks.format(400_000.0), "400 KB");
        let head = NumberFormat::for_headline(&[1_843_000.0]).with_unit(Some(Unit::Bytes));
        assert_eq!(head.format(1_843_000.0), "1.84 MB");
    }

    #[test]
    fn a_currency_after_a_size_writes_no_size() {
        use tiles_intent::Unit;
        let b = NumberFormat::for_values(&[1840.0]).with_unit(Some(Unit::Bytes));
        assert_eq!(b.with_unit(Some(Unit::Usd)).format(1840.0), "$1,840");
        assert_eq!(b.with_unit(None).format(1840.0), "1,840");
    }

    #[test]
    fn a_log_ticks_power_of_ten_is_written_as_it_is() {
        use tiles_intent::Unit;
        let w = |v: f64| NumberFormat::for_power(v).format(v);
        assert_eq!(w(0.001), "0.001");
        assert_eq!(w(0.1), "0.1");
        assert_eq!(w(1.0), "1");
        assert_eq!(w(10.0), "10");
        assert_eq!(w(1000.0), "1k");
        assert_eq!(w(1e6), "1M");
        let ms = |v: f64| {
            NumberFormat::for_power(v)
                .with_unit(Some(Unit::Ms))
                .format(v)
        };
        assert_eq!(ms(0.1), "0.1 ms");
        assert_eq!(ms(100.0), "100 ms");
        assert_eq!(ms(10_000.0), "10 s");
        let pct = |v: f64| {
            NumberFormat::for_power(v)
                .with_unit(Some(Unit::Percent))
                .format(v)
        };
        assert_eq!(pct(0.01), "0.01%");
        assert_eq!(w(1e-12), "0.000000000001");
        assert_eq!(w(1e-13), "1e-13");
        assert_eq!(w(10_f64.powf(-20.0)), "1e-20");
        assert_eq!(ms(10_f64.powf(-15.0)), "1e-15 ms");
    }

    #[test]
    fn values_in_figures_never_read_as_zero() {
        use tiles_intent::Unit;
        let values = [0.0004, 0.01778, 2.3];
        let nf = NumberFormat::for_values(&values).in_figures();
        assert_eq!(nf.format(0.0004), "0.0004");
        assert_eq!(nf.format(0.01778), "0.0178");
        assert_eq!(nf.format(2.3), "2.3");
        assert_eq!(nf.format(1.234e-15), "1.23e-15");
        assert_eq!(nf.format(1e-15), "1e-15");
        let ms = NumberFormat::for_values(&[14.5, 2480.0])
            .with_unit(Some(Unit::Ms))
            .in_figures();
        assert_eq!(ms.format(2480.0), "2.48 s");
        assert_eq!(ms.format(14.5), "14.5 ms");
    }

    #[test]
    fn whole_thousand_ticks_are_compact() {
        let t = NumberFormat::for_ticks(&[0.0, 1000.0, 2000.0, 3000.0]);
        assert_eq!(t.format(3000.0), "3k");
        assert_eq!(t.format(0.0), "0");
        let t = NumberFormat::for_ticks(&[1200.0, 1300.0]);
        assert_eq!(t.format(1200.0), "1,200");
    }

    #[test]
    fn negatives_use_a_true_minus_and_signed_adds_plus() {
        let nf = NumberFormat::for_values(&[-1200.0, 300.0]);
        assert_eq!(nf.format(-1200.0), "\u{2212}1,200");
        assert_eq!(nf.signed(300.0), "+300");
        assert_eq!(nf.signed(-1200.0), "\u{2212}1,200");
        assert_eq!(nf.signed(0.0), "0");
        assert_eq!(nf.format(-0.0001), "0");
    }
}
