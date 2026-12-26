//! What the frame-bound models share (`screen-frames` here, `pane-frames` in
//! tiles-cli's host): an app that stays on one thread, and the memory the
//! process holds.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use tear_host::Failure;

/// A trial's app on a thread of its own. tear's host hands the app from one
/// thread to another, so it must be `Send`; a pipe's sink is not, nor is the
/// pane's painter. The app is made and stepped on its thread, and this
/// handle, which is `Send`, carries each action to it and what it showed
/// back.
pub struct OnThread<A, V> {
    to: Option<Sender<A>>,
    from: Receiver<Result<V, Failure>>,
    thread: Option<JoinHandle<()>>,
    /// What the app showed after its last step.
    pub view: V,
}

/// The stack of an app's thread: the main thread's, which the engine's
/// layouts are tested on.
const STACK: usize = 8 << 20;

impl<A: Send + 'static, V: Send + 'static> OnThread<A, V> {
    /// Starts `run` on a thread of its own: it takes each action from the
    /// receiver, answers on the sender with what the app shows or the fact
    /// that failed, and ends when the receiver does. `view` is what the app
    /// shows before its first step.
    ///
    /// # Errors
    ///
    /// When no thread can be started.
    pub fn start(
        view: V,
        run: impl FnOnce(Receiver<A>, Sender<Result<V, Failure>>) + Send + 'static,
    ) -> Result<Self, Failure> {
        let (to, actions) = channel();
        let (replies, from) = channel();
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || run(actions, replies))
            .map_err(|e| Failure::assert("app-thread", format!("no thread: {e}")))?;
        Ok(Self {
            to: Some(to),
            from,
            thread: Some(thread),
            view,
        })
    }

    /// One step: `action` to the app, and what it shows after it.
    ///
    /// # Errors
    ///
    /// The fact the step broke, or that the app's thread is gone, which a
    /// panic in the code under test ends.
    pub fn step(&mut self, action: A) -> Result<(), Failure> {
        let gone = || Failure::assert("app-thread", "the app's thread ended: the app panicked");
        let to = self.to.as_ref().ok_or_else(gone)?;
        to.send(action).map_err(|_| gone())?;
        self.view = self.from.recv().map_err(|_| gone())??;
        Ok(())
    }
}

impl<A, V> Drop for OnThread<A, V> {
    fn drop(&mut self) {
        // The app's thread ends when its receiver does.
        drop(self.to.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The memory this process holds, in KiB: its resident pages and those
/// swapped out, as Linux counts them (`VmRSS` and `VmSwap` in
/// `/proc/self/status`). `None` where the kernel has no such file, as on
/// macOS: a model's memory bound is not held there.
#[must_use]
pub fn held_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let field = |name: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(name))?;
        line.trim()
            .trim_end_matches("kB")
            .trim()
            .parse::<u64>()
            .ok()
    };
    Some(field("VmRSS:")? + field("VmSwap:").unwrap_or(0))
}
