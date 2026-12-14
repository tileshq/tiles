# ADR-149: An earlier command's late device attributes reply never ends the next one's answers

- Status: Accepted; amends [ADR-109](ADR-109-a-slow-terminal-is-waited-for.md), whose read ended at the first device attributes reply it met
- Date: 2026-12-14
- Decision: The first round's read passes over a device attributes reply that comes before any other answer when an answer to this round follows it within 200 ms, as an earlier command's late reply, and reads on to this round's; before asking, it reads what the terminal already holds, drops the answers in it and keeps the keys; the question list is as before

## Context

ADR-109 reads the first round's answers until the device attributes (DA1) reply, which every terminal answers last. On the Mac pass of 14 December, iTerm2 just launched by the AppleScript call that opened its first window answered DA1 after `tiles doctor` had stopped reading, with every other answer read: that report said `sixel no`. The next `tiles doctor`, run straight after, took that late reply for its own DA1 and stopped at once. Its report said `kitty graphics no, sixel yes`, where iTerm2 does kitty graphics. Its own answers came after it had put the terminal back in its line mode, so the line discipline echoed them on the screen (`^[_Gi=31;OK^[\^[P>|iTerm2 3.7.9^[\...`). Under `tiles run` the same answers reach the harness as keys.

The late reply can reach the next command two ways:

- **Between the commands**, while the shell holds the terminal: it waits on the terminal, and the next command finds it there before it asks.
- **After the next command has asked.** A terminal answers in order, so a terminal still owing the first command its DA1 sends that reply first and this round's answers after it. A Tiles command holds the terminal without echo only from its start until its read ends. The Mac window showed no echo of the late reply itself, so it most likely came here, inside the second command's read. A pty that plays this order reproduces the Mac window byte for byte.

Three cures were weighed:

- **Read first** what the terminal holds before asking. That cures only the first way.
- **A leading question.** Ask device status (`CSI 5 n`) first and count DA1 only after its answer. Every terminal answers it, but it changes the question list, which every terminal on the list is asked byte for byte.
- **Position.** A DA1 reply carries nothing that says which question it answers, but where it comes does. A terminal answers DA1 last, after every other question it answers. A DA1 reply that comes before any other answer is either the whole of a terminal's answers (one that answers DA1 alone) or an earlier command's, late. Which of the two shows within moments: a terminal answers in order, so its own answers follow a late reply as soon as it reads the questions. This one is chosen, with the read first kept for what position cannot see: a whole late round waiting on the terminal, DA1 last, which starts with another answer.

Skipping such a reply outright, for terminals Tiles names, would rest on every named terminal answering something before DA1, which no record shows for Terminal.app, Windows Terminal or VS Code. One that answers DA1 alone would then wait out the 10 s at every start.

## Decision

- **A DA1 reply that leads is held.** `wrap::collect_replies` reads one byte at a time, as before. When the first whole answer to Tiles' questions it has read is a DA1 reply (`detect::leading_device_attributes`; keys typed before it do not count), it holds it for `wrap::LEADING_GRACE`, 200 ms, instead of ending.
  - When a whole answer of this round comes in that time (`detect::answered_from`), the held reply was an earlier command's. It is dropped and the read goes on, to this round's own DA1 reply, which ends it as before. That reply leads again where the terminal answers DA1 alone, and is held again.
  - When none comes, the held reply ends the answers: a terminal that answers DA1 alone, GNU screen's own among them.
  - A DA1 reply after any other answer ends the read at once, as before. Keys typed while a reply is held are read and kept, as the wait's are.
- **What the terminal holds is read first.** Before the questions, `wrap::typed_ahead` reads what is already there, with `VMIN` 0 and `VTIME` 0. That read returns at once and works where `poll` does not (macOS's `/dev/tty`, ADR-109). It reads up to 64 KiB (`wrap::AHEAD_MAX`) and puts the terminal's line settings back after. `detect::typed_ahead` drops the whole answers in it and keeps every other byte, in order, before the keys typed during the wait. Keys the person typed before Tiles took the terminal (`tiles doctor⏎ls⏎` typed fast) are among them, and flushing the input (`tcflush`) would throw them away. An answer cut by the end of what is there is no key yet: the read of this round's answers starts with it, so its rest completes it there, and a late DA1 made whole is held as above. What stays cut, an Escape pressed alone, is a key when an answer follows it.
- **Both terminals Tiles asks.** `wrap::Session::query` (standard input) and `wrap::Tty::query` (`/dev/tty`, for a report piped to a file) do both.

## Consequences

- A late DA1 reply sent after the next command has asked, ahead of that command's own answers, no longer ends them. iTerm2's answers in that order are read whole, `kitty graphics yes`, `sixel yes`, and none reaches the screen. The same holds for two commands back to back in a terminal Tiles cannot name, its late reply saying sixel where its own does not. Keys typed before, between and after the late reply reach a wrapped agent in order, and no answer does (`crates/tiles-cli/tests/stale_answers.rs`; all three tests fail with the read first alone).
- A late reply that lands between the commands, alone or as a whole late round, does not end the next command's answers either (`stale_answers.rs`).
- A terminal that answers DA1 alone ends its answers 200 ms later than before, at every start, and reads its own reply where a late one came first (`wrap::tests`). A terminal that answers anything before DA1 pays nothing, except after a late reply. One that never answers is waited for as before, 10 s where Tiles names it and 3 s where it cannot (`late_answers.rs`).
- The 200 ms is counted from the late reply, not from the questions. A late reply that lands just after the questions are sent, on a link that takes more than 200 ms to bring this round's answers back (a remote shell far away), still ends the read. Only a leading device status question (`CSI 5 n`) would cover that, at the cost of changing the question list. For that terminal, the earlier command had already waited 3 s or 10 s.
- A terminal still answering a whole earlier round when the next command asks, its late answers ahead of this round's, is not told apart: its late round does not start with DA1. Its answers are the same terminal's, so the capabilities read are right, but this round's own answers come after the read ends and are echoed. The first command waited 10 s for that round, and in the Mac case the late reply was DA1 alone.
- The late reply itself, landing between commands while the shell holds the terminal in its line mode, is still echoed there (ADR-109: a terminal slower than its wait has its answers echoed). Tiles is not running to read it.
- An answer cut by the end of what the terminal held is no longer handed to the agent as keys. On `tiles doctor` and `tiles check`, a key typed before Tiles took the terminal is now one of the keys the report says were not kept. On main it was read in the wait and said so too, except an Escape pressed alone last, which was dropped.
- Pty tests that play the terminal write their answers once the questions are on the screen (`crates/tiles-cli/tests/asked`). Several wrote both rounds' answers the moment Tiles started, which no terminal can do; to the read first, they looked like late answers.
- **For the Mac pass:** in iTerm2 launched fresh by the AppleScript `tell application "iTerm2"` call, two `tiles doctor` runs back to back in its first window: the second reports `kitty graphics yes`, and none of the terminal's answers is on the screen after it.
