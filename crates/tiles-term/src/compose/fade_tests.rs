use std::time::Duration;

use super::{LASTS, Op, STEPS, TICK, Veil, cover, eased, pixel, plan, step_at};
use crate::compose::types::{Band, Colour};

fn us(n: u64) -> Duration {
    Duration::from_micros(n)
}

fn band(card: u32, row: u16, step: u8) -> Band {
    Band {
        card,
        row,
        col: 4,
        rows: 9,
        cols: 30,
        first: 0,
        card_rows: 9,
        card_cols: 30,
        step,
        steps: STEPS + 1,
        surround: Colour::Default,
    }
}

#[test]
fn the_curve_is_the_css_one() {
    assert!(eased(0.0).abs() < 1e-9 && (eased(1.0) - 1.0).abs() < 1e-9);
    assert!(eased(-1.0).abs() < 1e-9 && (eased(2.0) - 1.0).abs() < 1e-9);
    // Each against the curve itself: x and y of the same parameter.
    for n in 1..1000 {
        let s = f64::from(n) / 1000.0;
        let r = 1.0 - s;
        let x = 3.0 * r * r * s * 0.23 + 3.0 * r * s * s * 0.32 + s * s * s;
        let y = 3.0 * r * r * s + 3.0 * r * s * s + s * s * s;
        assert!((eased(x) - y).abs() < 1e-6, "at {s}");
    }
}

#[test]
fn the_page_thins_at_every_step_and_is_gone_at_the_end() {
    let covers: Vec<u8> = (1..=STEPS).map(cover).collect();
    assert!(covers.windows(2).all(|w| w[0] > w[1]), "{covers:?}");
    assert!(covers[0] < 255, "the reveal's own frame shows the card");
    assert!(covers.iter().all(|a| *a > 0));
    assert_eq!((cover(STEPS + 1), cover(u8::MAX)), (0, 0));
    assert_eq!(cover(0), cover(1));
    // The curve's, but for the last ones, held apart by one alpha each.
    for (step, a) in (1..=STEPS).zip(&covers) {
        let want = 255.0 * (1.0 - eased(f64::from(step) / f64::from(STEPS + 1)));
        let apart = f64::from(*a) - want;
        assert!(
            apart.abs() <= 0.5 || f64::from(*a) <= f64::from(STEPS),
            "{step}: {a} for {want}"
        );
    }
}

#[test]
fn a_step_is_the_clocks_and_never_goes_back() {
    let since = us(1_234_567);
    assert_eq!(step_at(since, since).map(|s| s.0), Some(1));
    let mut last = 0;
    for t in (0..=240_000).step_by(100) {
        match step_at(since + us(t), since) {
            Some((step, next)) => {
                assert!(step >= last && step <= STEPS);
                assert!(next > since + us(t) && next <= since + LASTS);
                last = step;
            }
            None => assert_eq!(t, 240_000),
        }
    }
    assert_eq!(last, STEPS);
    assert_eq!(step_at(since + Duration::from_secs(9), since), None);
    // Before its time the first step stands, as one clock may be behind.
    assert_eq!(
        step_at(since.saturating_sub(us(5)), since).map(|s| s.0),
        Some(1)
    );
}

#[test]
fn woken_when_due_every_step_is_shown_once_a_tick_apart() {
    let since = us(77);
    let (mut now, mut seen) = (since, Vec::new());
    while let Some((step, next)) = step_at(now, since) {
        seen.push((step, now));
        now = next;
    }
    assert_eq!(
        seen.iter().map(|s| s.0).collect::<Vec<_>>(),
        (1..=STEPS).collect::<Vec<_>>()
    );
    assert!(
        seen.windows(2)
            .all(|w| w[1].1.saturating_sub(w[0].1) == TICK)
    );
    assert_eq!(now, since + LASTS);
}

#[test]
fn a_late_frame_skips_ahead_and_the_fade_ends_on_time() {
    let since = us(0);
    for late in [1_000, 9_000, 20_000, 55_000, 130_000, 239_000, 300_000] {
        for every in [1_000, 16_667, 23_000, 50_000] {
            let mut now = since;
            let mut last = 0;
            let mut slow = us(late);
            while let Some((step, next)) = step_at(now, since) {
                // What an undelayed clock shows at this very time.
                let tick = now.as_nanos() / TICK.as_nanos();
                assert_eq!(u128::from(step), (tick + 1).min(u128::from(STEPS)));
                assert!(step > last || last == STEPS || now < next);
                last = step;
                now = next.max(now + us(every)) + std::mem::take(&mut slow);
            }
            assert!(now >= since + LASTS);
            // No step is owed: the one after a stall is not the stalled one's next.
            assert!(now.saturating_sub(since) <= LASTS + us(late + every));
        }
    }
}

#[test]
fn the_agents_bytes_change_no_step() {
    // Frames the agent asks for at any time show the step of that time, and
    // the next due does not move.
    let since = us(500);
    for t in (0..239_000).step_by(777) {
        let now = since + us(t);
        let (step, due) = step_at(now, since).unwrap();
        for more in [1, 300, 2_000] {
            if now + us(more) < due {
                assert_eq!(step_at(now + us(more), since), Some((step, due)));
            }
        }
    }
}

/// Plays `ops` on what the terminal holds, checking that a card that fades
/// is never bare between two of them.
fn play(held: &mut Vec<Veil>, ops: &[Op]) {
    for op in ops {
        match *op {
            Op::Place(v) => {
                held.retain(|h| (h.card, h.step) != (v.card, v.step));
                held.push(v);
            }
            Op::Take(v) => {
                assert!(held.contains(&v), "{v:?} is not there");
                held.retain(|h| *h != v);
                if ops
                    .iter()
                    .any(|o| matches!(o, Op::Place(p) if p.card == v.card))
                {
                    assert!(held.iter().any(|h| h.card == v.card), "bare");
                }
            }
        }
    }
}

#[test]
fn after_every_frame_the_terminal_holds_what_the_bands_want_and_no_more() {
    // Two cards that enter at different times, scrolled, clipped, resized
    // and taken off the screen, in frames that come at any pace.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for _ in 0..300 {
        let (mut shown, mut held) = (Vec::new(), Vec::new());
        let start = [us(below(50_000)), us(60_000 + below(90_000))];
        let mut now = us(0);
        while now < us(500_000) {
            let mut bands = Vec::new();
            for (card, since) in (1..).zip(start) {
                if now < since || below(12) == 0 {
                    continue;
                }
                let mut b = band(card, u16::try_from(below(20)).unwrap(), STEPS + 1);
                b.step = step_at(now, since).map_or(STEPS + 1, |s| s.0);
                if below(5) == 0 {
                    (b.first, b.rows) = (3, 6);
                }
                if below(5) == 0 {
                    b.cols = 12;
                }
                bands.push(b);
                // A second copy of the same card stands settled or steps
                // with it, and has no overlay of its own.
                if below(6) == 0 {
                    bands.push(Band { row: 40, ..b });
                }
            }
            if below(15) == 0 {
                // The screen was cleared and every placement with it.
                (shown, held) = (Vec::new(), Vec::new());
            }
            let (ops, next) = plan(&shown, &bands);
            play(&mut held, &ops);
            let mut sorted = held.clone();
            sorted.sort_by_key(|v| v.card);
            let mut want = next.clone();
            want.sort_by_key(|v| v.card);
            assert_eq!(sorted, want);
            shown = next;
            now += us(below(30_000));
        }
        let settled: Vec<Band> = [1, 2].map(|c| band(c, 3, STEPS + 1)).into();
        let (ops, next) = plan(&shown, &settled);
        play(&mut held, &ops);
        assert_eq!((held.len(), next.len()), (0, 0));
    }
}

#[test]
fn a_step_is_one_place_and_one_take_a_move_one_place_and_stillness_nothing() {
    let (first, shown) = plan(&[], &[band(1, 5, 1)]);
    assert_eq!(first, [Op::Place(Veil::of(&band(1, 5, 1)).unwrap())]);
    assert_eq!(plan(&shown, &[band(1, 5, 1)]).0, []);
    let v = |row, step| Veil::of(&band(1, row, step)).unwrap();
    assert_eq!(
        plan(&shown, &[band(1, 5, 4)]).0,
        [Op::Place(v(5, 4)), Op::Take(v(5, 1))]
    );
    // A scroll in the same frame as a step: the new one where the card is.
    assert_eq!(
        plan(&shown, &[band(1, 3, 4)]).0,
        [Op::Place(v(3, 4)), Op::Take(v(5, 1))]
    );
    assert_eq!(plan(&shown, &[band(1, 3, 1)]).0, [Op::Place(v(3, 1))]);
    assert_eq!(
        plan(&shown, &[band(1, 5, STEPS + 1)]).0,
        [Op::Take(v(5, 1))]
    );
    assert_eq!(plan(&shown, &[]).0, [Op::Take(v(5, 1))]);
    // After a reset nothing is there to take.
    assert_eq!(plan(&[], &[band(1, 5, 4)]).0, [Op::Place(v(5, 4))]);
    // A band with no cells wants none.
    assert_eq!(
        plan(
            &[],
            &[Band {
                rows: 0,
                ..band(1, 5, 4)
            }]
        )
        .0,
        []
    );
}

#[test]
fn the_pixel_is_the_pages_colour_at_its_alpha() {
    assert_eq!(pixel((1, 2, 3), cover(1)), [1, 2, 3, cover(1)]);
    assert_eq!(pixel((1, 2, 3), cover(STEPS + 1))[3], 0);
}
