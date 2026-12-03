# ADR-112: Plain `tiles run` reads the keys through the composed session's reader and gets its cure

- Status: Accepted
- Date: 2026-12-02
- Decision: `tiles run` without the invisible screen reads the person's keys through the same `wrap::read_keys` as a composed session, so it gets the same cure: a read that a stop failed is made again, keys are read only while the terminal is this process group's, and the keys end after five failed reads in a row while it is

## Context

`wrap::read_keys` is the one key reader of the wrapper ([ADR-011](ADR-011-surfaces-v0-1.md)): main's paint path (`wrap::run`) and the composed session ([ADR-100](ADR-100-the-invisible-screen.md)) both start it. Two faults were found in composed sessions:

- On macOS, Ctrl+Z fails the read under way, where Linux restarts it. The reader's thread ended on that error, so after `fg` no key reached the agent.
- A shell whose window closes sends its jobs HUP, continues the stopped ones, takes the terminal back and ends. A read of a terminal that is another group's stops the whole process (`SIGTTIN`), and a stop that completes after the shell has ended is never continued: Tiles and its agent stayed on, stopped.

Both faults are in the reader, not in the invisible screen, so main's path had them too.

## Decision

- **One reader, one cure.** `keys_from` makes a read again at once when it was interrupted, and after a short wait while the terminal is another group's. A read that fails or ends while the terminal is this group's counts, and five in a row end the keys, as a gone terminal does; so does a terminal whose group cannot be told.
- **Keys are waited for, then read in the foreground.** `Keys` polls standard input and reads only while `tcgetpgrp` names this process group, so a wrapper in the background is never stopped by a read.
- **Main's path takes it on purpose.** The feature-off release changes by this code alone; nothing else on main's path changes.

## Consequences

- `keys_from`'s unit tests in `wrap::tests` run without the invisible screen too: a read Ctrl+Z failed, reads failed while the shell had the terminal, an interrupted read, a gone terminal, keys nobody takes.
- The live proofs ran composed sessions. A plain `tiles run` row for Ctrl+Z and `fg` belongs to the Mac pass, which is where the first fault shows.
- The composed session's own ending while the shell holds the terminal (`life::ending`, `Screen::stop`, `RawGuard::disarm`) stays inside the invisible screen and is not part of this record.
