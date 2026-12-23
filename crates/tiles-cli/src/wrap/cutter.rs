//! Pre-cut: the thread that cuts cards' pictures, so the relay never waits
//! for a decode, a cut or an encode.
//!
//! The painter runs on the relay's thread: the harness's output reaches the
//! terminal only once a feed or a tick has returned. Cutting a part of a
//! dashboard out of its picture (decoding it, cutting its rows, encoding them
//! as PNG) takes hundreds of milliseconds, so it is done here: the painter
//! asks with what is cheap to have (which file, which rows), this thread does
//! the rest, and the painter places the rows at the first paint or tick
//! after they are ready.
//!
//! - **Bounded.** At most [`QUEUE`] jobs wait; an ask past it is refused and
//!   the painter asks again at a later paint.
//! - **Owed first.** A job a card on screen waits for goes before any job
//!   cut ahead.
//! - **Newest owed.** A card's new owed job takes the place of its owed jobs
//!   still waiting, and of its jobs ahead still waiting for other rows; a
//!   job ahead it now waits for becomes owed ([`Cutter::supersede`]): a card
//!   moved again before its part is cut needs only the parts for where it
//!   stands now, so it never waits behind cuts of places it has left.
//! - **Forgotten jobs.** A card dropped or drawn again has its waiting jobs
//!   dropped; one already being cut comes back under a ticket the painter no
//!   longer holds, and is never placed.
//! - **Panics.** A job that panics gives nothing, as a picture that cannot be
//!   had; the thread goes on.
//! - **Shutdown.** Dropping the cutter closes the queue and joins the thread,
//!   which ends the job it is on first.
//!
//! The thread starts at the first ask, so a session that never cuts has none.
//!
//! **Replays.** In a test build, `TILES_CUT_INLINE=1` has the painter's
//! cutter ([`Cutter::for_painter`]) cut every job where it is asked, as when
//! no thread can be started, so a recorded session replayed through the
//! painter draws the same frames every time: with the thread, a job may or
//! may not be taken before the painter supersedes it or meets the bound.
//! CI's recorded-sessions job sets it. [`Cutter::new`] never reads it, so the
//! thread's own tests run the thread whatever is set, and other builds never
//! read it.

use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;

use super::paint::{Cut, CutWork};

/// Most jobs waiting at once.
pub(crate) const QUEUE: usize = 16;

/// A finished job: its ticket and its PNGs, `None` when the picture could
/// not be had.
pub(crate) type Done = (u64, Option<Vec<Vec<u8>>>);

/// A job waiting.
struct Job {
    ticket: u64,
    cut: Cut,
    work: CutWork,
}

/// What the painter and the thread share.
#[derive(Default)]
struct Queue {
    /// Jobs a card on screen waits for.
    owed: VecDeque<Job>,
    /// Jobs cut ahead.
    ahead: VecDeque<Job>,
    /// Jobs taken by the thread and not finished yet.
    cutting: usize,
    /// The painter is gone: the thread ends.
    closed: bool,
}

impl Queue {
    fn waiting(&self) -> usize {
        self.owed.len() + self.ahead.len()
    }
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    /// Wakes the thread for a job or the end; wakes a waiter when a job ends.
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        // A job runs outside the lock, so a poisoned lock holds no half-made
        // state.
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The cutting thread, as the painter holds it.
pub(crate) struct Cutter {
    shared: Arc<Shared>,
    done: Option<Receiver<Done>>,
    thread: Option<JoinHandle<()>>,
    next: u64,
    /// Jobs cut where they were asked, not yet taken.
    inline: VecDeque<Done>,
    /// Every job is cut where it is asked: the thread could not be started,
    /// or a test build was asked to (`TILES_CUT_INLINE`).
    failed: bool,
}

impl Cutter {
    /// A cutter with no thread yet. It never reads the environment.
    pub(crate) fn new() -> Self {
        Self {
            shared: Arc::default(),
            done: None,
            thread: None,
            next: 0,
            inline: VecDeque::new(),
            failed: false,
        }
    }

    /// The painter's cutter: [`Cutter::new`], or in a test build asked to
    /// (`TILES_CUT_INLINE=1`) one that cuts every job where it is asked.
    pub(crate) fn for_painter() -> Self {
        let mut cutter = Self::new();
        cutter.failed = cut_inline_asked();
        cutter
    }

    /// A cutter that never starts a thread: every job is cut where it is
    /// asked, as under `TILES_CUT_INLINE=1`.
    #[cfg(test)]
    fn inline() -> Self {
        let mut cutter = Self::new();
        cutter.failed = true;
        cutter
    }

    /// Starts the thread, once.
    fn start(&mut self) {
        if self.thread.is_some() || self.failed {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&self.shared);
        match std::thread::Builder::new()
            .name("tiles-cutter".into())
            .spawn(move || run(&shared, &tx))
        {
            Ok(thread) => {
                self.thread = Some(thread);
                self.done = Some(rx);
            }
            Err(_) => self.failed = true,
        }
    }

    /// Queues `work`, the work of `part`, before any job ahead when `owed`:
    /// its ticket, or `None` when [`QUEUE`] jobs wait already.
    pub(crate) fn ask(&mut self, part: &Cut, owed: bool, work: CutWork) -> Option<u64> {
        self.start();
        let ticket = self.next;
        if self.failed {
            // No thread could be had: cut here rather than never.
            self.next += 1;
            self.inline.push_back((ticket, cut(work)));
            return Some(ticket);
        }
        let mut queue = self.shared.lock();
        if queue.waiting() >= QUEUE {
            return None;
        }
        self.next += 1;
        let job = Job {
            ticket,
            cut: part.clone(),
            work,
        };
        if owed {
            queue.owed.push_back(job);
        } else {
            queue.ahead.push_back(job);
        }
        drop(queue);
        self.shared.wake.notify_all();
        Some(ticket)
    }

    /// Drops every job waiting for card `card`, or for every card when
    /// `None`: the tickets dropped.
    pub(crate) fn forget(&self, card: Option<&str>) -> Vec<u64> {
        let mut queue = self.shared.lock();
        let mut dropped = Vec::new();
        let Queue { owed, ahead, .. } = &mut *queue;
        for jobs in [owed, ahead] {
            jobs.retain(|j| {
                let keep = card.is_some_and(|c| c != j.cut.id);
                if !keep {
                    dropped.push(j.ticket);
                }
                keep
            });
        }
        dropped
    }

    /// Card `cut.id` now waits for `cut`: drops its owed jobs waiting, and
    /// its jobs ahead waiting for rows other than `cut`'s, and moves job
    /// `ahead`, when given, to the back of the owed. A job `ahead` no longer
    /// waiting ahead, owed already or being cut, changes nothing. The
    /// tickets dropped; the job being cut stays.
    pub(crate) fn supersede(&self, cut: &Cut, ahead: Option<u64>) -> Vec<u64> {
        let mut queue = self.shared.lock();
        let promoted = match ahead {
            Some(ticket) => match queue.ahead.iter().position(|j| j.ticket == ticket) {
                Some(i) => queue.ahead.remove(i),
                None => return Vec::new(),
            },
            None => None,
        };
        let mut dropped = Vec::new();
        let Queue { owed, ahead, .. } = &mut *queue;
        owed.retain(|j| {
            let keep = j.cut.id != cut.id;
            if !keep {
                dropped.push(j.ticket);
            }
            keep
        });
        ahead.retain(|j| {
            let keep = j.cut.id != cut.id || (j.cut.first, j.cut.count) == (cut.first, cut.count);
            if !keep {
                dropped.push(j.ticket);
            }
            keep
        });
        owed.extend(promoted);
        dropped
    }

    /// The jobs finished since the last call, never waiting for one.
    pub(crate) fn take(&mut self) -> Vec<Done> {
        let mut out: Vec<Done> = self.inline.drain(..).collect();
        if let Some(rx) = &self.done {
            out.extend(rx.try_iter());
        }
        out
    }

    /// Waits until no job waits or is being cut.
    #[cfg(test)]
    pub(crate) fn settle(&self) {
        let mut queue = self.shared.lock();
        while self.thread.is_some() && (queue.waiting() > 0 || queue.cutting > 0) {
            queue = self
                .shared
                .wake
                .wait(queue)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

impl Drop for Cutter {
    fn drop(&mut self) {
        {
            let mut queue = self.shared.lock();
            queue.closed = true;
            queue.owed.clear();
            queue.ahead.clear();
        }
        self.shared.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The variable that asks a test build's painter to cut every job where it
/// is asked.
#[cfg(test)]
const CUT_INLINE: &str = "TILES_CUT_INLINE";

/// A test build asked to cut every job where it is asked: [`CUT_INLINE`] is
/// `1`.
#[cfg(test)]
fn cut_inline_asked() -> bool {
    cut_inline_from(std::env::var_os(CUT_INLINE).as_deref())
}

/// Whether [`CUT_INLINE`] set to `value` asks to cut inline: only `1` does.
#[cfg(test)]
fn cut_inline_from(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| v == "1")
}

/// Never outside a test build.
#[cfg(not(test))]
fn cut_inline_asked() -> bool {
    false
}

/// Does `work`; a panic gives nothing.
fn cut(work: CutWork) -> Option<Vec<Vec<u8>>> {
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or(None)
}

/// The thread: takes owed jobs before jobs ahead, one at a time, until the
/// cutter is dropped.
fn run(shared: &Shared, done: &Sender<Done>) {
    loop {
        let job = {
            let mut queue = shared.lock();
            loop {
                if queue.closed {
                    return;
                }
                if let Some(job) = queue.owed.pop_front().or_else(|| queue.ahead.pop_front()) {
                    queue.cutting += 1;
                    break job;
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };
        let pngs = cut(job.work);
        let sent = done.send((job.ticket, pngs));
        shared.lock().cutting -= 1;
        shared.wake.notify_all();
        if sent.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Barrier, mpsc};
    use std::time::{Duration, Instant};

    use super::{Cutter, QUEUE, cut_inline_from};
    use crate::wrap::paint::{Cut, CutWork};

    /// Rows `first` to `first + count` of card `card`'s entrance frame
    /// `frame`, or of its crisp picture when `None`.
    fn rows(card: &str, frame: Option<u16>, first: u16, count: u16) -> Cut {
        Cut {
            id: card.to_string(),
            frame,
            first,
            count,
        }
    }

    /// Card `card`'s first three rows.
    fn part(card: &str) -> Cut {
        rows(card, None, 0, 3)
    }

    /// Work that notes in `cut` that it ran, and gives nothing.
    fn noted(cut: &Arc<AtomicBool>) -> CutWork {
        let flag = Arc::clone(cut);
        Box::new(move || {
            flag.store(true, Ordering::SeqCst);
            None
        })
    }

    /// Work that gives `bytes` as one PNG.
    fn gives(bytes: &'static [u8]) -> CutWork {
        Box::new(move || Some(vec![bytes.to_vec()]))
    }

    /// The longest a held job and its test wait for each other.
    const HELD: Duration = Duration::from_secs(10);

    /// A held job's gate ([`held`]): the test waits until the job began,
    /// then lets it go on. Dropped, as when an assert fails while the job
    /// waits, it lets the job go on too, so dropping the cutter, which joins
    /// its thread, never waits for ever: the test fails instead of hanging.
    struct Gate {
        began: mpsc::Receiver<()>,
        go: mpsc::Sender<()>,
    }

    impl Gate {
        /// Waits until the job began, up to [`HELD`].
        fn began(&self) {
            self.began.recv_timeout(HELD).expect("the held job began");
        }

        /// Lets the job go on.
        fn go(self) {
            drop(self.go);
        }
    }

    /// Work that says it began, waits at its gate until let go (or for
    /// [`HELD`] at most), and gives `bytes`.
    fn held(bytes: &'static [u8]) -> (Gate, CutWork) {
        let (began, began_rx) = mpsc::channel();
        let (go, go_rx) = mpsc::channel::<()>();
        let work: CutWork = Box::new(move || {
            let _ = began.send(());
            let _ = go_rx.recv_timeout(HELD);
            Some(vec![bytes.to_vec()])
        });
        (
            Gate {
                began: began_rx,
                go,
            },
            work,
        )
    }

    /// Every job finished, by ticket, waiting up to a second.
    fn finished(cutter: &mut Cutter, n: usize) -> Vec<(u64, Option<Vec<Vec<u8>>>)> {
        let start = Instant::now();
        let mut out = Vec::new();
        while out.len() < n && start.elapsed() < Duration::from_secs(1) {
            out.extend(cutter.take());
            std::thread::sleep(Duration::from_millis(1));
        }
        out
    }

    #[test]
    fn a_job_is_cut_on_a_thread_of_its_own_and_handed_back() {
        let mut cutter = Cutter::new();
        let relay = std::thread::current().id();
        let on = Arc::new(std::sync::Mutex::new(None));
        let seen = Arc::clone(&on);
        let ticket = cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(move || {
                    *seen.lock().unwrap() = Some(std::thread::current().id());
                    Some(vec![b"row".to_vec()])
                }),
            )
            .unwrap();
        assert_eq!(
            finished(&mut cutter, 1),
            [(ticket, Some(vec![b"row".to_vec()]))]
        );
        let on = on.lock().unwrap().unwrap();
        assert_ne!(on, relay, "not on the asking thread");
    }

    /// What a replay asks for: no thread, every job cut on the asking
    /// thread before `ask` returns and handed back at the next take, none
    /// refused past the bound, and a supersede drops nothing.
    #[test]
    fn an_inline_cutter_cuts_each_job_where_it_is_asked() {
        let mut cutter = Cutter::inline();
        let relay = std::thread::current().id();
        let on = Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut tickets = Vec::new();
        for i in 0..=QUEUE {
            let seen = Arc::clone(&on);
            let ticket = cutter.ask(
                &part("a1b2c3"),
                i % 2 == 0,
                Box::new(move || {
                    seen.lock().unwrap().push(std::thread::current().id());
                    Some(vec![b"row".to_vec()])
                }),
            );
            tickets.push(ticket.expect("never refused"));
            assert_eq!(on.lock().unwrap().len(), i + 1, "cut before ask returns");
        }
        assert!(cutter.thread.is_none());
        assert!(on.lock().unwrap().iter().all(|t| *t == relay));
        assert_eq!(cutter.supersede(&part("a1b2c3"), None), Vec::<u64>::new());
        assert_eq!(cutter.forget(None), Vec::<u64>::new());
        let done: Vec<u64> = cutter.take().into_iter().map(|d| d.0).collect();
        assert_eq!(done, tickets);
        assert_eq!(cutter.take().len(), 0);
    }

    /// Only `1` asks to cut inline; unset, `0` or any other value keeps the
    /// thread.
    #[test]
    fn only_a_one_asks_to_cut_inline() {
        assert!(cut_inline_from(Some(OsStr::new("1"))));
        assert!(!cut_inline_from(None));
        for value in ["0", "", "true", "yes", " 1", "1 "] {
            assert!(!cut_inline_from(Some(OsStr::new(value))), "{value:?}");
        }
    }

    #[test]
    fn take_never_waits_for_a_job_being_cut() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"slow");
        cutter.ask(&part("a1b2c3"), true, work).unwrap();
        gate.began();
        let start = Instant::now();
        assert_eq!(cutter.take().len(), 0);
        assert!(start.elapsed() < Duration::from_millis(100));
        gate.go();
        assert_eq!(finished(&mut cutter, 1).len(), 1);
    }

    #[test]
    fn an_owed_job_goes_before_every_job_ahead() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"busy");
        let first = cutter.ask(&part("a1b2c3"), false, work).unwrap();
        gate.began();
        let ahead = cutter.ask(&part("a1b2c3"), false, gives(b"ahead")).unwrap();
        let owed = cutter.ask(&part("b0b0b0"), true, gives(b"owed")).unwrap();
        gate.go();
        let order: Vec<u64> = finished(&mut cutter, 3).into_iter().map(|d| d.0).collect();
        assert_eq!(order, [first, owed, ahead]);
    }

    #[test]
    fn past_the_bound_an_ask_is_refused_and_taken_once_there_is_room() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"busy");
        cutter.ask(&part("a1b2c3"), true, work).unwrap();
        gate.began();
        for _ in 0..QUEUE {
            assert!(cutter.ask(&part("a1b2c3"), false, gives(b"x")).is_some());
        }
        assert!(
            cutter.ask(&part("a1b2c3"), true, gives(b"x")).is_none(),
            "full"
        );
        gate.go();
        assert_eq!(finished(&mut cutter, QUEUE + 1).len(), QUEUE + 1);
        assert!(cutter.ask(&part("a1b2c3"), true, gives(b"x")).is_some());
    }

    #[test]
    fn a_forgotten_cards_waiting_jobs_are_never_cut() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"busy");
        let busy = cutter.ask(&part("b0b0b0"), true, work).unwrap();
        gate.began();
        let cut = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cut);
        let gone = cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(move || {
                    flag.store(true, Ordering::SeqCst);
                    None
                }),
            )
            .unwrap();
        let other = cutter.ask(&part("b0b0b0"), false, gives(b"kept")).unwrap();
        assert_eq!(cutter.forget(Some("a1b2c3")), [gone]);
        gate.go();
        let done: Vec<u64> = finished(&mut cutter, 2).into_iter().map(|d| d.0).collect();
        assert_eq!(done, [busy, other]);
        assert!(!cut.load(Ordering::SeqCst));
        assert_eq!(cutter.take().len(), 0);
    }

    #[test]
    fn a_cards_owed_jobs_waiting_are_dropped_and_its_others_kept() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"busy");
        let busy = cutter.ask(&part("a1b2c3"), true, work).unwrap();
        gate.began();
        let cut = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cut);
        let old = cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(move || {
                    flag.store(true, Ordering::SeqCst);
                    None
                }),
            )
            .unwrap();
        let ahead = cutter.ask(&part("a1b2c3"), false, gives(b"ahead")).unwrap();
        let other = cutter.ask(&part("b0b0b0"), true, gives(b"other")).unwrap();
        assert_eq!(cutter.supersede(&part("a1b2c3"), None), [old]);
        let new = cutter.ask(&part("a1b2c3"), true, gives(b"new")).unwrap();
        gate.go();
        let done: Vec<u64> = finished(&mut cutter, 4).into_iter().map(|d| d.0).collect();
        assert_eq!(done, [busy, other, new, ahead]);
        assert!(!cut.load(Ordering::SeqCst), "the old owed job is never cut");
    }

    /// A card moved during its entrance waits for its frame's part where it
    /// stands, asked ahead at that place a paint before: it becomes owed,
    /// and the card's parts still waiting for the place it left, owed or
    /// ahead, are never cut.
    #[test]
    fn a_job_ahead_a_card_now_waits_for_is_owed_and_its_other_rows_dropped() {
        let mut cutter = Cutter::new();
        let (gate, work) = held(b"busy");
        let busy = cutter.ask(&part("b0b0b0"), true, work).unwrap();
        gate.began();
        let cut = Arc::new(AtomicBool::new(false));
        let left = rows("a1b2c3", Some(2), 5, 3);
        let old = cutter.ask(&left, true, noted(&cut)).unwrap();
        let stale = cutter
            .ask(&rows("a1b2c3", Some(3), 5, 3), false, noted(&cut))
            .unwrap();
        let other = cutter.ask(&part("b0b0b0"), false, gives(b"other")).unwrap();
        let here = rows("a1b2c3", Some(2), 6, 2);
        let after = cutter
            .ask(&rows("a1b2c3", Some(3), 6, 2), false, gives(b"after"))
            .unwrap();
        let now = cutter.ask(&here, false, gives(b"now")).unwrap();
        let owed = cutter.ask(&part("5fab86"), true, gives(b"owed")).unwrap();
        assert_eq!(cutter.supersede(&here, Some(now)), [old, stale]);
        // Owed already, it stays where it is, and so does all else.
        let again = cutter.ask(&left, false, gives(b"again")).unwrap();
        assert_eq!(cutter.supersede(&here, Some(now)), Vec::<u64>::new());
        gate.go();
        let done: Vec<u64> = finished(&mut cutter, 6).into_iter().map(|d| d.0).collect();
        assert_eq!(done, [busy, owed, now, other, after, again]);
        assert!(!cut.load(Ordering::SeqCst), "the parts of the place left");
    }

    #[test]
    fn a_job_that_panics_gives_nothing_and_the_thread_goes_on() {
        let mut cutter = Cutter::new();
        let bad = cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(|| panic!("a broken picture")),
            )
            .unwrap();
        let good = cutter.ask(&part("a1b2c3"), true, gives(b"row")).unwrap();
        assert_eq!(
            finished(&mut cutter, 2),
            [(bad, None), (good, Some(vec![b"row".to_vec()]))]
        );
    }

    #[test]
    fn dropping_the_cutter_ends_the_job_it_is_on_and_joins_the_thread() {
        let mut cutter = Cutter::new();
        let gate = Arc::new(Barrier::new(2));
        let ended = Arc::new(AtomicBool::new(false));
        let (g, e) = (Arc::clone(&gate), Arc::clone(&ended));
        let shared = Arc::clone(&cutter.shared);
        cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(move || {
                    g.wait();
                    // Goes on only once the drop has closed the queue, so the
                    // job waiting is dropped however late the test runs.
                    let start = Instant::now();
                    while !shared.lock().closed && start.elapsed() < HELD {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    e.store(true, Ordering::SeqCst);
                    None
                }),
            )
            .unwrap();
        let never = Arc::new(AtomicBool::new(false));
        let n = Arc::clone(&never);
        cutter
            .ask(
                &part("a1b2c3"),
                true,
                Box::new(move || {
                    n.store(true, Ordering::SeqCst);
                    None
                }),
            )
            .unwrap();
        gate.wait();
        drop(cutter);
        assert!(ended.load(Ordering::SeqCst), "joined after its job");
        assert!(
            !never.load(Ordering::SeqCst),
            "the jobs waiting are dropped"
        );
    }

    #[test]
    fn a_cutter_never_asked_starts_no_thread() {
        let cutter = Cutter::new();
        assert!(cutter.thread.is_none());
    }
}
