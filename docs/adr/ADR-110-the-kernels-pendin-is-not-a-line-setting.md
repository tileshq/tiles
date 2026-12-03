# ADR-110: The kernel's PENDIN is not a line setting Tiles gives back

- Status: Accepted
- Date: 2026-12-02
- Decision: Every exit of a composed session, and the guard after `kill -9`, give the terminal back the saved line settings exactly as before; the tests that judge it compare the words they read (the guard's six words; the local, input and output words a session gives back) with only `PENDIN` left out, a status bit macOS's kernel sets on each switch back to canonical input and keeps through `tcsetattr`, which Linux never sets, and no other bit is left out

## Context

The first macOS jobs of CI, on 2 December, failed two tests of the guard ([ADR-100](ADR-100-the-invisible-screen.md)'s way out), `a_pipe_that_closes_unsaid_gives_the_terminal_back` and `alternate_scroll_stays_off_where_it_was`. Of the six words the guard gives back, five were equal; the local flags read 536872395 after and 1483 before. The difference is `0x20000000`, `PENDIN` on macOS (`libc` 0.2.191, `src/unix/bsd/mod.rs`). 1483 is a pseudo-terminal's own `ECHOKE ECHOE ECHO ECHOCTL ISIG ICANON IEXTEN`: the guard handed the kernel 1483 with `tcsetattr`, and the kernel answered 1483 with `PENDIN`. Ubuntu was green, and the Linux machines that run the other suites never saw it.

`PENDIN` is not a setting. Apple's `sys/termios.h` marks it as state ("retype pending input"), as it does `FLUSHO`. In the BSD line discipline Darwin keeps (`bsd/kern/tty.c`, `ttioctl` for `TIOCSETA`), a switch of `ICANON` on sets `PENDIN`, a switch off clears it, and the new local flags are stored as the ones asked for with the kernel's `PENDIN` kept: `tcsetattr` can set it and cannot clear it. The next read of the line or the next key typed clears it, and the characters already typed are run once more through canonical input and echoed, so keys typed while the line was raw reach the shell as a line it can edit. That source is not on the Linux host this was written on; the words are read from the published Darwin sources and header, and the CI runner's answer is what was seen. Linux's `termios(3)` says `PENDIN` and `FLUSHO` are not supported under Linux; its kernel stores the local flags as given.

Three ways were weighed:

- **Give back the word with `PENDIN` cleared.** The kernel keeps it whatever is asked. Clearing it takes a read of the line, which takes the keys a person typed ahead before their shell can.
- **Leave the bit out of the comparison.** Every program that leaves raw input on macOS gets the same word back: the saved settings and `PENDIN`. zsh's and bash's line editors take the line out of canonical input to read a command, which clears it, and put it back before running one, which sets it. A person sees no difference: with nothing typed ahead nothing is printed again, and with keys typed ahead they are echoed once, as after any program.
- **Leave out every state bit.** `FLUSHO` is state too, but `tcsetattr` stores it as asked and the switch back does not set it, so the guard gives it back exactly and the tests can say so. `EXTPROC` is kept by Darwin's kernel through `tcsetattr`, set only from the other end of a pseudo-terminal, which Tiles never asks for, and the switch does not change it. Leaving either out would hide a change the tests can see.

## Decision

- **The product is unchanged.** The session's every exit and the guard write the saved words as they were found; on macOS the kernel adds its `PENDIN`, as it does for every program.
- **The tests count the settings.** `guard.rs`'s tests compare `chosen` words: the six words of `words` with `KERNELS`, `PENDIN` alone, out of the local flags. `compose_life.rs` reads the line given back by `given_back`, with the same bit out. `every_other_flag_still_counts` toggles each other local bit and one flag of each other word, and each still counts.
- **Proved on Linux first.** `a_bit_the_kernel_sets_on_the_switch_back_is_not_a_setting` and `the_kernels_pendin_is_not_a_setting_the_session_left` hand the comparison a pseudo-terminal's own settings with `PENDIN` added, as macOS answers, and failed before the cure.

## Consequences

- The proof on macOS is CI's `test (macOS)` job on a head with this record, and the Mac pass: the guard's tests, `compose_life`, and a look at the word any program leaves.
- A bit another kernel sets on its own takes a new record and its own test, not a wider mask.
