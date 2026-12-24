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
    };

    /// Settles a terminal that tells `told` as each of the waits ends, each
    /// after its time; returns what came of it and how often it waited.
    fn settles(split: bool, first: (u16, u16), told: &[(u64, (u16, u16))]) -> (Settled, usize) {
        settles_late(split, first, told, Duration::ZERO)
    }

    /// [`settles`], with `waiting` taking `late` before the first wait, as a
    /// busy runner may. A size whose time has passed is told at once.
    fn settles_late(
        split: bool,
        first: (u16, u16),
        told: &[(u64, (u16, u16))],
        late: Duration,
    ) -> (Settled, usize) {
        let size = Cell::new(first);
        let left = RefCell::new(told.to_vec());
        let began = Instant::now();
        let waits = Cell::new(0);
        let blanked = Cell::new(0);
        let wait = |within: Duration| {
            waits.set(waits.get() + 1);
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
        let blank = || {
            blanked.set(blanked.get() + 1);
            std::thread::sleep(late);
            Ok(())
        };
        let settled = settle(split, first, || size.get(), wait, blank).unwrap();
        assert_eq!(
            blanked.get(),
            usize::from(waits.get() > 0),
            "one blank page"
        );
        (settled, waits.get())
    }

    #[test]
    fn a_size_that_is_told_waits_for_nothing() {
        for (split, first) in [(true, REAL), (false, REAL), (false, FIRST_SIZE)] {
            let (settled, waits) = settles(split, first, &[]);
            assert_eq!((settled.size, waits), (Some(first), 0), "{split} {first:?}");
            assert!(settled.waited < Duration::from_millis(5));
        }
    }

    #[test]
    fn a_split_of_the_first_size_waits_for_the_last_of_the_sizes_it_is_told() {
        let (settled, _) = settles(true, FIRST_SIZE, &[(200, (40, 90)), (242, REAL)]);
        assert_eq!(settled.size, Some(REAL));
        let least = Duration::from_millis(242) + QUIET;
        assert!(
            settled.waited >= least && settled.waited < WAIT,
            "{settled:?}"
        );
    }

    #[test]
    fn sizes_told_while_the_pane_was_late_are_all_taken_in_order() {
        let late = Duration::from_millis(300);
        let (settled, _) = settles_late(true, FIRST_SIZE, &[(200, (40, 90)), (242, REAL)], late);
        assert_eq!(settled.size, Some(REAL));
        assert!(
            settled.waited >= late + QUIET && settled.waited < WAIT,
            "{settled:?}"
        );
    }

    #[test]
    fn a_split_never_told_a_size_is_drawn_at_the_bound() {
        let (settled, _) = settles(true, FIRST_SIZE, &[]);
        assert_eq!(settled.size, Some(FIRST_SIZE));
        assert!(settled.waited >= WAIT && settled.waited < WAIT + Duration::from_millis(200));
        // One that never stops changing, too.
        let many: Vec<_> = (0..100)
            .map(|i| (20 * i, (40, 90 + (i % 2) as u16)))
            .collect();
        let (settled, _) = settles(true, FIRST_SIZE, &many);
        assert!(
            settled.waited < WAIT + Duration::from_millis(200),
            "{settled:?}"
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
