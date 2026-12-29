# ADR-109: A slow terminal is waited for, and no key typed meanwhile is lost

- Status: Accepted; amends [ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md)'s 600 ms for the first answers; amended by [ADR-149](ADR-149-an-earlier-commands-late-reply-never-ends-the-next-ones-answers.md), which keeps an earlier command's late reply from ending the answers
- Date: 2026-12-02
- Decision: `tiles run`, `tiles doctor` and `tiles check` read the terminal's answers to the first round of questions until its device attributes reply, for up to 10 s from a terminal Tiles names and 3 s from one it cannot, so a slow terminal's answers are read and used and none is echoed on the screen or typed into the harness; the keys the person types meanwhile are kept and reach the agent first, in order, on every way a harness starts; `tiles doctor` and `tiles check`, which cannot hand keys back to the shell, say so

## Context

Every session first asks the terminal a round of questions (`detect::QUERIES`), device attributes last: every terminal answers DA1, and answers in order, so its reply ends the answers. Tiles read them for 600 ms (`QUERY_WAIT`) and went on with what had come.

kitty in a weston output at `--scale=2` on a host under load missed that wait in one of three `tiles doctor` runs on 2 December. Its answers came after Tiles had put the terminal back in its own mode, and the terminal's line discipline echoed them: the screen showed `^[_Gi=31;OK^[\^[P>|kitty(0.32.2)^[\^[[6;36;18t...` after `tiles doctor` ended, and the report said `kitty graphics no` and `scale: 2 ..., as the terminal proves none`. Under `tiles run` the same answers reach the harness as keys: under heavy load kitty's late reply was typed into Pi's editor. On a 1x display the card would also have been drawn at 2, since the answers that prove the scale ([ADR-108](ADR-108-the-scale-is-what-the-terminal-proves.md)) never arrived.

Measured the same day, kitty 0.32.2 and 0.51.1 started fresh in weston at `--scale=2`, Tiles' questions as their first command:

- at a load of 7 to 10, 4 of 22 answered after 600 ms (613, 692, 695 and 1172 ms);
- with the load held under 12 before each start, 2 of 44 answered after 3 s: 3687 ms, and a `tiles doctor` that waited 3050 ms and then had kitty's answers echoed after it.

In every start kitty read the questions within 3 ms (the terminal's unread count, `TIOCOUTQ`, was 0 at once) and answered when its main loop ran: nothing Tiles can read tells a slow terminal from one that will never answer. Every terminal ever recorded for Tiles answers DA1; none that never does is known.

Waiting is reading: the keys the person types while Tiles waits come on the same stream as the answers, and Tiles reads them with the answers. Before this record they were dropped.

## Decision

- **How long.** The first round reads until the device attributes reply. A terminal its environment names (`detect::names`: kitty, Ghostty, iTerm2, Warp, WezTerm, VS Code, Rex, Apple Terminal, Windows Terminal, Alacritty, foot, VTE, or `TILES_TERMINAL`), or whose XTVERSION reply names it while Tiles reads, is waited for up to `wrap::NAMED_WAIT`, 10 s; any other terminal up to `wrap::ANSWER_WAIT`, 3 s. A terminal that answers goes on the moment its DA1 reply is read: the wait costs nothing there. A terminal that never answers shows nothing on the screen while it is waited for but Tiles' own questions, which the terminal does not print.
- **One wait for every way on.** The answers are read in `wrap::collect_replies` before `tiles doctor`, `tiles check`, `tiles run --dry-run`, the wrapper, the invisible screen or a harness started directly takes the terminal.
- **The wait ends by its time where `poll` cannot watch the terminal.** macOS's `poll` refuses devices and reports `/dev/tty`, which `tiles check` and `tiles doctor` ask when their output goes to a file, invalid at once (`POLLNVAL`). There the terminal is read with a timeout instead: its line settings return each read after a tenth of a second with nothing (`VMIN` 0, `VTIME` 1), and the settings it had are put back when the wait ends (`wrap::TimedReads`). Before this, the read after that poll waited for ever on a terminal that sends nothing.
- **The keys typed meanwhile are kept** (`detect::typed` takes the answers to Tiles' own questions out of what was read, and leaves every other byte, in order), and the harness's terminal takes them as typed: when keys were kept, its input has, before the harness starts, no echo, no signal keys, no line editing and no Enter turned into a newline (`wrap::keys_input`; every harness takes its terminal raw itself, and the output modes stay). A key the person's terminal echoed before Tiles took it is not shown a second time, and Enter, Ctrl-C, Ctrl-U or Backspace reach the harness as the bytes they are, not as a line ended, a signal or an edit:
  - the wrapper writes them to the harness's pseudo-terminal before any key typed later;
  - the invisible screen gives them to the agent before the second round's;
  - a harness Tiles starts directly (Claude Code in kitty and Ghostty, Pi on the placeholder route, any harness on the text route) runs, **only when keys were kept**, behind `wrap::relay`: one pseudo-terminal away, the kept keys written first, then every byte passing both ways unchanged and the window's size, rows, columns and pixels, following the person's terminal. It runs there under its job leader (`wrap::job`, the invisible screen's, [ADR-118](ADR-118-the-agent-starts-only-once-its-group-has-the-terminal.md)), so its process group has a parent in its session: a harness that stops itself on Ctrl-Z, as Claude Code and Pi do (`process.kill(0, "SIGTSTP")`), stops `tiles run` as the shell's job, with the person's terminal given back as Tiles found it, and `fg` brings both back. With no key kept it has the terminal itself, as before. (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): `wrap::relay` and the uncomposed path were removed with the older path in pull request 271, every session in a terminal being composed.)
- **Once a key is kept, every key is typed until the harness sets its own modes.** A Ctrl-C or Ctrl-Z typed after the kept keys, before the harness takes its terminal raw, reaches it as the byte it is, after the kept keys, on all three ways: as a signal it would overtake them, and end or stop the harness before it had read the keys typed before it. A harness that stops itself on Ctrl-Z stops once it reads it. With no key kept a Ctrl-C or Ctrl-Z typed as the harness starts is its signal, as before (ADR-118).
- **`tiles doctor` and `tiles check`** cannot give keys back to the shell: that takes `TIOCSTI`, which Linux refuses by default since 6.2 and which is an unsafe call this workspace forbids (`unsafe_code = "forbid"`). Their report ends `tiles: the keys typed while Tiles asked the terminal were not kept; type them again` when keys were read. So does `tiles run` when it starts no harness to give them to: `--dry-run` says it after the plan, and any stop before a harness starts says it as the terminal is let go, a harness that is not on the path among them, which is now told before the invisible screen asks its second round and before the wrapper, the relay or the invisible screen opens for it.
- **The second round** of the invisible screen keeps `QUERY_WAIT`'s 600 ms: it is asked only of a terminal that answered the first round, and its late answers are read and dropped as not keys. Keys typed while it is answered join the first round's kept keys whichever way the run goes on: a terminal the invisible screen refuses after it hands them to the wrapper or the relay, and a stop before a harness starts says they were not kept (`compose_life.rs`).

## Consequences

- kitty answering 3.7 s late is read whole on every way out: the screen shows nothing of its answers, and a harness, wrapped or started directly, reads none of them (`crates/tiles-cli/tests/late_answers.rs`; `wrap::tests`).
- Keys typed 0.1, 1 and 5 s into a wait reach a wrapped agent in order (`late_answers.rs`), keys typed among the first round's answers reach an agent on the invisible screen before the second round's (`compose_life.rs`), and a harness started directly reads the kept keys, Enter, Ctrl-C, Ctrl-U and Backspace among them, then a mouse click, a bracketed paste, Ctrl-C, Ctrl-Z and every byte value, unchanged, takes a new window size with its pixels, and its exit code is `tiles run`'s (`crates/tiles-cli/tests/relay.rs`). On none of the three ways is a kept key echoed (`relay.rs`, `late_answers.rs`, `compose_life.rs`): before `wrap::keys_input`, kitty and foot showed the early keys twice under Claude Code and Pi (`zq ezq early keys`), once from the terminal and once from the harness's own terminal before it went raw.
- A named terminal that never answers holds every start for 10 s, an unnamed one for 3 s (`late_answers.rs` times both), on Linux and on macOS; a terminal `poll` cannot watch is waited for no longer (`wrap::tests`). An unknown terminal on the invisible screen is refused after 3 s instead of 600 ms.
- A harness that takes its terminal raw with a flush (`TCSAFLUSH`) throws the kept keys away, as it throws away keys typed ahead of it without Tiles; Node's own terminal (Claude Code, Pi) does not flush.
- Behind the relay the harness's terminal is a pseudo-terminal of Tiles', not the person's: its name differs. A harness that stops itself on Ctrl-Z stops the job under each interactive shell of ADR-132 (dash, bash and zsh, where each is), with or without a key kept, and `fg` brings it back (`relay.rs`); behind the relay that costs one more start of Tiles' own binary, the job leader's, and its `exec` of the harness (ADR-118).
- `tiles run --dry-run`, and a `tiles run` whose harness is not on the path, say the keys typed during the wait were not kept (`late_answers.rs`).
- With a key kept, a Ctrl-C and a Ctrl-Z typed before the harness takes its terminal reach it after the kept keys, as keys, behind the relay and on the invisible screen (`relay.rs`, `compose_life.rs`).
- A terminal slower than its wait still has its answers echoed; under the run rule's load none was slower than 3.7 s.

## For the Mac pass

On the development Mac, each at the default font, keys typed from the moment `tiles run` (or `tiles doctor`) is entered until the agent shows its input:

| Terminal | Harness | Way | What must hold |
|---|---|---|---|
| kitty | Claude Code (main screen) | direct, relay | every key in the agent's input, in order; the card the same size as with no key typed; `/exit` leaves a clean prompt |
| Ghostty | Claude Code (main screen) | direct, relay | as kitty |
| iTerm2 | Pi | direct, relay | as kitty; Pi's own image placed as with no key typed |
| Ghostty | Codex | wrapper | every key in the agent's input, in order |
| Terminal.app | any | direct (text) | every key in the agent's input, in order |
| each of these | `tiles doctor` | | the last line says the keys were not kept; nothing of the terminal's answers on the screen |
