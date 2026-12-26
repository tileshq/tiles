//! The size the pane's first frame is drawn at (ADR-073). A terminal may start
//! a split at a size of its own and tell the real one later: Rex starts it at
//! 24 rows of 80 columns and tells the size in two steps, 400 and 442 ms after
//! the pane could first draw (read from a recording frame by frame). A frame
//! drawn before that is part of a card in a corner.
//!
//! Nothing waits where the size is told: the size read as the pane starts and
//! the one read once it can draw agree, and it is not a split of
//! [`screen::FIRST_SIZE`]. Pure logic over the clock, no terminal.

use std::time::{Duration, Instant};

use super::screen::{self, Ready};

/// Longest wait for a size from the moment the pane can draw. A terminal that
/// tells none by then is drawn at the size it reports.
pub const WAIT: Duration = Duration::from_millis(600);
/// How long the size must stay once it changed, so a size told in steps is
/// drawn once.
pub const QUIET: Duration = Duration::from_millis(60);

/// [`QUIET`]; in a build with debug assertions, `TILES_TEST_QUIET`
/// milliseconds when set, so a test on a loaded runner can widen it.
fn quiet() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("TILES_TEST_QUIET")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_millis(ms);
    }
    QUIET
}

/// How the wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    /// The rows and columns to draw at; `None` when a signal asked the pane
    /// to end.
    pub size: Option<(u16, u16)>,
    /// How long it took.
    pub waited: Duration,
}

/// The size to draw the first frame at, `first` being the one read as the
/// pane started and `now` reading it again. `split` says the pane is in a
/// split an agent opened. `wait` waits for a signal, and `waiting` is called
/// once before the first wait.
///
/// # Errors
///
/// What `waiting` returns.
pub fn settle(
    split: bool,
    first: (u16, u16),
    now: impl Fn() -> (u16, u16),
    wait: impl Fn(Duration) -> Ready,
    waiting: impl FnOnce() -> Result<(), String>,
) -> Result<Settled, String> {
    let start = Instant::now();
    let mut size = now();
    let mut moved = size != first;
    let told = !split || size != screen::FIRST_SIZE;
    if !moved && told {
        return Ok(Settled {
            size: Some(size),
            waited: start.elapsed(),
        });
    }
    waiting()?;
    let quiet = quiet();
    while let Some(left) = WAIT.checked_sub(start.elapsed()) {
        let ready = wait(if moved { left.min(quiet) } else { left });
        if ready.quit {
            return Ok(Settled {
                size: None,
                waited: start.elapsed(),
            });
        }
        let read = now();
        if ready.resize {
            moved = true;
        } else if moved && read == size {
            break;
        }
        size = read;
    }
    Ok(Settled {
        size: Some(size),
        waited: start.elapsed(),
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::{Duration, Instant};

    use super::super::screen::{FIRST_SIZE, Ready};
    use super::{QUIET, Settled, WAIT, settle};

    const REAL: (u16, u16) = (50, 100);
    const RESIZE: Ready = Ready {
        quit: false,
        resize: true,
        input: false,
        agent: false,
        loaded: false,
        stop: false,
        cont: false,
        quiet: false,
    };

    /// What came of a settle: how it ended, how many blank pages it wrote,
    /// the longest each of its waits could take, every size it read, in
    /// order, and how many sizes were still to be told when it ended.
    struct Run {
        settled: Settled,
        blanked: usize,
        asks: Vec<Duration>,
        reads: Vec<(u16, u16)>,
        untold: usize,
    }

    impl Run {
        /// It ended on a quiet wait after `told` sizes: one wait for each of
        /// them and one more, and every wait once the size moved could take
        /// [`QUIET`]. Read from what the settle asked, not the clock, so a
        /// slow runner cannot make it false.
        fn ended_quiet_after(&self, told: usize) -> bool {
            self.asks.len() == told + 1 && self.asks[1..].iter().all(|&ask| ask == QUIET)
        }
    }

    /// Settles a terminal that tells `told` as each of the waits ends, each
    /// after its time.
    fn settles(split: bool, first: (u16, u16), told: &[(u64, (u16, u16))]) -> Run {
        settles_late(split, first, told, Duration::ZERO)
    }

    /// [`settles`], with `waiting` taking `late` before the first wait, as a
    /// busy runner may. A size whose time has passed is told at once.
    fn settles_late(
        split: bool,
        first: (u16, u16),
        told: &[(u64, (u16, u16))],
        late: Duration,
    ) -> Run {
        let size = Cell::new(first);
        let left = RefCell::new(told.to_vec());
        let began = Instant::now();
        let asks = RefCell::new(Vec::new());
        let reads = RefCell::new(Vec::new());
        let blanked = Cell::new(0);
        let wait = |within: Duration| {
            asks.borrow_mut().push(within);
            let next = left.borrow().first().copied();
            let due = next.map(|(ms, _)| Duration::from_millis(ms).saturating_sub(began.elapsed()));
            match (next, due) {
                (Some((_, told)), Some(due)) if due <= within => {
                    std::thread::sleep(due);
                    size.set(told);
                    left.borrow_mut().remove(0);
                    RESIZE
                }
                _ => {
                    std::thread::sleep(within);
                    Ready::default()
                }
            }
        };
        let now = || {
            reads.borrow_mut().push(size.get());
            size.get()
        };
        let blank = || {
            blanked.set(blanked.get() + 1);
            std::thread::sleep(late);
            Ok(())
        };
        let settled = settle(split, first, now, wait, blank).unwrap();
        let asks = asks.into_inner();
        // A settle that waits blanks the page once first. One whose blank
        // a slow runner held past the cap blanks and then waits for nothing.
        let blanked = blanked.get();
        assert!(
            blanked <= 1 && (asks.is_empty() || blanked == 1),
            "{blanked} blank pages for {} waits",
            asks.len()
        );
        Run {
            settled,
            blanked,
            asks,
            reads: reads.into_inner(),
            untold: left.into_inner().len(),
        }
    }

    /// Tries `settle_once` until a try is not held up to [`WAIT`] by the
    /// runner. A try that ran into the cap without ending on a quiet wait
    /// is void: on a slow enough runner the cap comes first however the
    /// settle is written, so the try shows nothing. One that ended on a
    /// quiet wait is judged even when the runner held it past the cap.
    fn unhurried(told: usize, mut settle_once: impl FnMut() -> Run) -> Run {
        const TRIES: usize = 5;
        let mut void = Vec::new();
        for _ in 0..TRIES {
            let run = settle_once();
            if run.ended_quiet_after(told) || run.settled.waited < WAIT {
                return run;
            }
            void.push(run.settled.waited);
        }
        panic!(
            "every try ran into the {WAIT:?} cap without a quiet wait after the \
             last size (a settle that waits for the cap, or a runner too slow \
             {TRIES} times running); waited: {void:?}"
        );
    }

    #[test]
    fn a_size_that_is_told_waits_for_nothing() {
        for (split, first) in [(true, REAL), (false, REAL), (false, FIRST_SIZE)] {
            let run = settles(split, first, &[]);
            assert_eq!(
                (run.settled.size, run.asks.len(), run.blanked),
                (Some(first), 0, 0),
                "{split} {first:?}"
            );
            assert!(run.settled.waited < Duration::from_millis(5));
        }
    }

    // Each size told in turn is read, and the first frame waits a quiet
    // window after the last; the waits asked, not the clock, say so (a slow
    // runner overran WAIT on macOS CI).
    #[test]
    fn a_split_of_the_first_size_waits_for_the_last_of_the_sizes_it_is_told() {
        let told = [(200, (40, 90)), (242, REAL)];
        let run = unhurried(told.len(), || settles(true, FIRST_SIZE, &told));
        assert_eq!(run.settled.size, Some(REAL));
        assert_eq!(
            run.reads,
            [FIRST_SIZE, (40, 90), REAL, REAL],
            "{:?}",
            run.asks
        );
        assert!(run.ended_quiet_after(told.len()), "{:?}", run.asks);
        let least = Duration::from_millis(242) + QUIET;
        assert!(run.settled.waited >= least, "{:?}", run.settled);
    }

    // Sizes told during a late blank are all read, in order, and the first
    // frame still waits a quiet window after the last; the blank's time
    // counts in the wait. Judged by the waits asked: a 300 ms blank plus
    // QUIET left a slow macOS runner too little room under WAIT.
    #[test]
    fn sizes_told_while_the_pane_was_late_are_all_taken_in_order() {
        let late = Duration::from_millis(300);
        let told = [(200, (40, 90)), (242, REAL)];
        let run = unhurried(told.len(), || settles_late(true, FIRST_SIZE, &told, late));
        assert_eq!(run.settled.size, Some(REAL));
        assert_eq!(
            run.reads,
            [FIRST_SIZE, (40, 90), REAL, REAL],
            "{:?}",
            run.asks
        );
        assert!(run.ended_quiet_after(told.len()), "{:?}", run.asks);
        assert!(run.settled.waited >= late + QUIET, "{:?}", run.settled);
    }

    // Judged by the waits asked, not the clock: a slow runner can hold a
    // wait well past WAIT, but the settle asks for no more than WAIT.
    #[test]
    fn a_split_never_told_a_size_is_drawn_at_the_bound() {
        let run = settles(true, FIRST_SIZE, &[]);
        assert_eq!(run.settled.size, Some(FIRST_SIZE));
        assert!(run.settled.waited >= WAIT, "{:?}", run.settled);
        assert!(
            run.asks.iter().sum::<Duration>() <= WAIT,
            "asked for more than {WAIT:?} in all: {:?}",
            run.asks
        );
        // One that never stops changing, too: it is drawn at the cap while
        // sizes are still being told, the last of them 10 s on.
        let many: Vec<_> = (0..500)
            .map(|i| (20 * i, (40, 90 + (i % 2) as u16)))
            .collect();
        let run = settles(true, FIRST_SIZE, &many);
        assert!(run.settled.waited >= WAIT, "{:?}", run.settled);
        assert!(
            run.asks.first().is_none_or(|&ask| ask <= WAIT)
                && run.asks.iter().skip(1).all(|&ask| ask <= QUIET),
            "{:?}",
            run.asks
        );
        assert!(
            run.untold > 0,
            "waited for the sizes to stop: {:?}",
            run.settled
        );
    }

    #[test]
    fn a_size_that_changed_as_the_pane_started_waits_until_it_stays() {
        let reads = Cell::new(0);
        let now = || {
            reads.set(reads.get() + 1);
            REAL
        };
        let waited = RefCell::new(Vec::new());
        let wait = |within: Duration| {
            waited.borrow_mut().push(within);
            Ready::default()
        };
        let settled = settle(false, (40, 90), now, wait, || Ok(())).unwrap();
        assert_eq!(settled.size, Some(REAL));
        assert_eq!(*waited.borrow(), [QUIET]);
    }

    // ADR-073: the size must stay 60 ms once it changed.
    #[test]
    fn a_changed_size_is_waited_on_for_60_ms() {
        let waited = RefCell::new(Vec::new());
        let wait = |within: Duration| {
            waited.borrow_mut().push(within);
            Ready::default()
        };
        settle(false, (40, 90), || REAL, wait, || Ok(())).unwrap();
        assert_eq!(*waited.borrow(), [Duration::from_millis(60)]);
    }

    #[test]
    fn a_signal_ends_the_wait_and_a_terminal_that_went_is_an_error() {
        let quit = |_: Duration| Ready {
            quit: true,
            ..Ready::default()
        };
        let settled = settle(true, FIRST_SIZE, || FIRST_SIZE, quit, || Ok(())).unwrap();
        assert_eq!(settled.size, None);
        let gone = settle(true, FIRST_SIZE, || FIRST_SIZE, quit, || Err("gone".into()));
        assert_eq!(gone, Err("gone".into()));
    }
}
