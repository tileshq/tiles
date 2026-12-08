# ADR-134: A forced end turns the terminal's output off, and the guard is told "clean" only once the terminal took the bytes

- Status: Accepted; amends [ADR-125](ADR-125-a-session-leaders-end-takes-the-terminal-on-macos.md)
- Date: 2026-12-08
- Decision: At a forced end, a Tiles that leads its session sets `FLUSHO` on its terminal and throws the output queue away once, and holds the line settings until it is gone; a session tells the guard the terminal is as it was only once the terminal has taken the bytes that give it back and the end was not forced; the guard turns output on again before it writes; `a_terminal_that_takes_no_bytes_does_not_keep_a_killed_session` runs on macOS again

## Context

[ADR-125](ADR-125-a-session-leaders-end-takes-the-terminal-on-macos.md) left `a_terminal_that_takes_no_bytes_does_not_keep_a_killed_session` ignored on macOS, reading that Tiles was reaped in time and that the guard's restore was thrown away before the test read it. Run again on GitHub's macOS runners (macOS 15, arm64), the test fails because Tiles is not reaped: 20 s after the SIGTERM, Tiles is still exiting (`E`), the agent is a zombie under it, and the guard has already ended. Reading the terminal at that point gave 76 bytes, and Tiles was reaped 8 ms later. Those bytes were Tiles' own sequence that gives the terminal back, without the guard's leading `CAN ESC \`.

In Darwin's `proc_exit`, the end of a process that leads its session closes its descriptors, then signals the group in front, waits for the terminal's output queue to drain (`ttywait`, with no limit unless root set one) and revokes the terminal. The wait returns at once on an empty queue. The forced end of ADR-125 threw the queue away every millisecond for 50 ms, but each throw-away wakes a write under way, which fills the queue again. Bytes written after the last throw-away hold the end for good. Those can be the rest of a frame, or the bytes that give the terminal back, written by an orderly end that came in time.

The same run shows a second fault. A session told the guard "clean" as soon as the bytes that give the terminal back were written, which on a terminal means queued, not taken. A forced end then throws them away, the guard is no longer there, and the terminal stays as Tiles set it. The held end had hidden this.

Darwin's `ttwrite` returns at once, queueing nothing, while `FLUSHO` is set in the terminal's local modes; it looks at the flag before each slice and after each wait for room. `tcsetattr` sets it like any other local mode. No close or revoke clears it.

## Decision

- **A forced end turns output off before it throws the queue away.** At the end forced 2 s after a signal, Tiles marks the end forced, and where it leads its session, sets `FLUSHO` and throws the output queue away once. A write under way then returns and no later write queues anything, so the kernel's wait finds the queue empty. From the mark to the process's end the forced end holds the lock under which the saved line settings are put back, so the main thread cannot set the old local modes, which turns output on again. A Tiles that does not lead its session only marks the end forced.
- **"Clean" means taken.** A session that gives the terminal back writes the bytes, puts the line settings back, then waits until the terminal has taken the bytes (`tcdrain`) and tells the guard only if they all went out and the end was not forced. A forced end ends that wait by emptying the queue, so the session does not tell the guard, and the guard gives the terminal back.
- **The guard turns output on first.** Before it writes, the guard clears `FLUSHO` on the terminal it writes to, so its bytes are not dropped, then puts the line settings back as before.
- `a_terminal_that_takes_no_bytes_does_not_keep_a_killed_session` runs on macOS again.

## Consequences

- Proved red first on macOS: the test un-ignored failed on every run before the change. Linux unit tests check that the guard's bytes go out with output on, that "clean" comes only after "taken", and that a forced end is never taken. Each test fails when its part of the change is undone.
- An orderly end waits until the terminal has taken the bytes that give it back. A terminal that takes them at once costs nothing. One that takes none is waited for until the forced end, 2 s after the signal, and the guard then gives the terminal back. Where the shell leads the session, the guard's bytes then come after Tiles' own, which say the same.
- After a forced end, the terminal drops all output until the guard clears `FLUSHO`. If the guard is gone too, the terminal stays silent until a program turns `FLUSHO` off again. That happens only where Tiles leads its session, which is where a terminal runs `tiles run` as its command, and there the window ends with Tiles.
- On Linux the kernel does not wait for a leader's terminal to drain, so the change matters on macOS. The flag is set and cleared the same way on Linux.
