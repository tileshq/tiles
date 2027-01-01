# ADR-182: macOS's Reduce Motion is read on a thread of its own as `tiles run` starts, and waited for at most one second

- Status: Accepted; amends [ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md); amended by [ADR-252](ADR-252-on-linux-reduced-motion-is-read-from-the-desktop-portal-then-gnome.md): on Linux the desktop's setting is read the same way
- Date: 2026-12-23
- Decision: `tiles run` starts `defaults read com.apple.universalaccess reduceMotion` on a thread of its own as it starts, unless `TILES_MOTION` already chooses the setting, and waits for its answer only where the setting is first needed, at most one second from the read's start; past that the setting is on and `defaults` is killed by its own process id; `tiles doctor` and `tiles check` read it the same way

## Context

[ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md) has `tiles run` read Reduce Motion with `defaults read com.apple.universalaccess reduceMotion` and wait for it, with no limit. On macOS a launch sometimes stalled 5 to 10 s before the card showed. On a MacBook, 7 of 125 launches stalled (5.5 to 10.7 s) with `TILES_MOTION` unset, and 0 of 125 with `TILES_MOTION=on`, which reads nothing (p about 0.007). A stalled launch was caught with `defaults` still running at 3 s and at 5 s, and the launch waiting on it. `defaults` itself takes about 5.5 s in 1 to 3 percent of runs, because it lists every preference domain before it reads the key. Otherwise it answers in 0.2 to 0.45 s, and waiting for it added about 0.3 s to every launch (median 0.51 s against 0.20 s).

Reading the key with `CFPreferencesCopyAppValue` took at most 0.01 s in 150 calls on the same Mac. That needs a call this workspace forbids (`unsafe_code = "forbid"`, [ADR-002](ADR-002-native-engine.md)), so the direct read waits on a decision on allowing unsafe code. Until then this record bounds the wait, and a read that passes its one-second deadline falls back to today's default for that launch: the setting is on, so that launch plays the full 450 ms entrance.

## Decision

- **On a thread, from the start.** `motion::Read` starts `/usr/bin/defaults` on a thread of its own right after `tiles run` reads its arguments, so the read runs while the terminal is asked and the engine loads. The launch waits for it only where the setting is first needed, and then only for what is left of the deadline. Off macOS nothing is started, and neither is anything when `TILES_MOTION` is `on`, `reduce` or `off`.
- **One second.** The deadline is one second from the read's start, more than twice the 0.45 s the slowest ordinary read took. A slow read takes 5.5 s or more, so any deadline long enough for it to answer would keep the stall.
- **Past the deadline.** The answer counts as unreadable, so the setting is on, as it already is for a Mac that never set the key. The thread kills `defaults` by its own process id and alone waits for it to end, so a `defaults` that is slow to die never holds the launch. `defaults` writes its answer to an unlinked file rather than a pipe, and only its standard output is read, as before. `1` means reduce, and anything else, a failure included, means on.
- **`tiles doctor` and `tiles check`** read it through the same `motion::Read`, with the same deadline. `tiles doctor`'s source still reads `macOS Reduce Motion`.

## Consequences

- No launch waits more than one second on the Reduce Motion read, and an ordinary launch reads it while it asks the terminal rather than after (`motion::tests::a_slow_read_is_waited_for_no_longer_than_its_deadline_and_killed`, with a stand-in `defaults` that sleeps 6 s; with no deadline it waited all 6 s).
- On a Mac with Reduce Motion on, a launch whose `defaults` read is slow (1 to 3 percent of them) plays the full 450 ms entrance rather than the 150 ms fade. `TILES_MOTION=reduce` makes that certain.
- Not yet measured on a Mac: the launch times with this change.
