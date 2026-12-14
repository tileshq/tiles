# ADR-148: What the terminal sent before the questions is read first, its answers dropped and its keys kept

- Status: Accepted; amends [ADR-109](ADR-109-a-slow-terminal-is-waited-for.md), whose wait read the terminal only from the questions on
- Date: 2026-12-14
- Decision: Before `tiles run`, `tiles doctor` and `tiles check` ask the first round of questions, they read what the terminal has already sent, without waiting: answers to Tiles' questions in it are an earlier command's, late, and are dropped, and every other byte is a key typed ahead, kept in order before the keys typed during the wait; the question list and the wait are as before

## Context

ADR-109 reads the first round's answers until the device attributes (DA1) reply, which every terminal answers last. On the Mac pass of 14 December, iTerm2 just launched by the AppleScript call that opened its first window answered DA1 after `tiles doctor` had stopped reading, with every other answer read: that report said `sixel no`. The late reply stayed queued on the terminal. The next `tiles doctor`, run straight after, read it as the first byte of its own answers, took it for its own DA1 and stopped at once: its report said `kitty graphics no, sixel yes`, where iTerm2 does kitty graphics, and its own answers came after it had put the terminal back in its line mode, so the line discipline echoed them on the screen (`^[_Gi=31;OK^[\^[P>|iTerm2 3.7.9^[\...`). Under `tiles run` the same answers reach the harness as keys.

Two cures were weighed:

- **Match the replies.** End the read only at the DA1 reply that answers this round. A DA1 reply carries nothing that says which question it answers, and the questions cannot change: every terminal on the list is asked byte for byte as before. Counting does not help either: how many replies a terminal still owes an earlier command, which may not have been Tiles, cannot be known. A terminal that answers only DA1 gives a stale reply and its own the same bytes.
- **Read first.** What is on the terminal before the questions are sent cannot answer them. Reading it first separates the stale replies from this round's whatever they look like, and asks nothing new of any terminal. It is the one chosen.

What is read first is not only stale answers: keys the person typed before Tiles took the terminal (`tiles doctor⏎ls⏎` typed fast) are in it too, and before this record the wait read them with the answers and kept them. Flushing the input (`tcflush`) would throw them away.

## Decision

- **Read without waiting.** `wrap::typed_ahead` reads what the terminal holds with `VMIN` 0 and `VTIME` 0, a read that returns at once, which works where `poll` does not (macOS's `/dev/tty`, ADR-109), up to 64 KiB (`wrap::AHEAD_MAX`; more is left for the wait, which keeps its keys too). The terminal's line settings are put back after. A terminal not in raw mode is not read.
- **Answers dropped, keys kept.** `detect::typed_ahead` takes every whole answer to Tiles' questions out, as `detect::typed` does in the wait, and keeps every other byte in order. The kept keys go before the keys typed during the wait, so they reach the harness first on every way ADR-109 lists, and `tiles doctor`, `tiles check` and `tiles run --dry-run` say they were not kept, as they say of the wait's.
- **An answer cut by what was read is waited on, briefly.** Where what was read ends partway through an answer, or through what may begin one (a lone `ESC`, `ESC [`), the read waits a tenth of a second (`VTIME` 1) for the rest, so a reply in two writes is dropped whole. What is still cut after that is a key, an Escape pressed alone, and is kept: in the wait a cut answer is dropped (ADR-109), here it is not.
- **Both terminals Tiles asks.** `wrap::Session::query` (standard input) and `wrap::Tty::query` (`/dev/tty`, for a report piped to a file) read first, then write the questions.

## Consequences

- A DA1 reply queued before the questions no longer ends the answers: iTerm2's answers as the Mac pass's window showed them are read whole after it, `kitty graphics yes`, `sixel yes`, and none reaches the screen (`crates/tiles-cli/tests/stale_answers.rs`, which fails on the code before this record).
- A reply that comes after a command's wait has ended, from a terminal Tiles cannot name 3.5 s after it asked, does not end the next command's answers a second later, and none of that command's own answers reaches the screen (`stale_answers.rs`).
- Keys typed ahead around a stale reply reach a wrapped agent in order, and no answer, stale or its own, does (`stale_answers.rs`); an Escape pressed alone ahead is kept (`wrap::tests`).
- A stale reply the terminal sends only after the next command has read what was there, a terminal still answering an earlier command's questions when the next one asks, is not told from that command's own, as before: it comes first, since a terminal answers in order, and a DA1 reply carries nothing to tell the two apart. On the Mac pass the stale reply was never echoed, so it reached the terminal while a Tiles command held it without echo, before the next one asked: the case read first.
- The stale reply itself, arriving between commands while the shell holds the terminal in its line mode, is still echoed there (ADR-109: a terminal slower than its wait has its answers echoed): Tiles is not running to read it.
- A terminal that never sends anything before the questions costs one read that returns at once; one whose input ends in a lone `ESC` costs a tenth of a second more.
- A test that plays the terminal answers once Tiles has asked: the pseudo-terminal tests that wrote both rounds' answers the moment Tiles started, before any question, as no terminal can, were answering as a stale reply does, and had them dropped. They write the same bytes once the first questions are on the screen (`crates/tiles-cli/tests/asked`), and assert what they did.
- **For the Mac pass:** in iTerm2 launched fresh by the AppleScript `tell application "iTerm2"` call, two `tiles doctor` runs back to back in its first window: the second reports `kitty graphics yes` and nothing of the terminal's answers is on the screen after it.
