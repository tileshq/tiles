# ADR-202: The harness's job leader starts while the terminal is asked

- Status: Proposed; amends [ADR-118](ADR-118-the-agent-starts-only-once-its-group-has-the-terminal.md): the leader and `__agent` start before Tiles knows what the agent is to run, and `__agent` is sent its program on a pipe, not in its arguments
- Date: 2026-12-25
- Decision: `tiles run` opens the harness's pseudo-terminal before it starts any other program, starts the harness's job leader and the agent on its way on a thread of their own as soon as it has the terminal, sends the agent its program, arguments and environment as one line on a pipe once they are known, starts the guard after that, and lists the chart forms without making an engine

## Context

Every session in a terminal is composed ([ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)), so what a composed start costs is what every start costs. On an M3 MacBook the composed screen showed a harness's first word later than the older path did: a median of 222.5 ms against 198.2 ms in Warp and 217.2 ms against 194.8 ms in another terminal, 20 sessions each.

Timestamps inside `tiles run`, on an 8-core Linux host under load, 40 starts with a stand-in harness that prints one word, say where it went. Tiles had everything the harness needs 17.4 ms after its own start (median). The harness's program started 19.2 ms after that:

| Step, one after the other | Median |
| --- | --- |
| Start the guard ([ADR-100](ADR-100-the-invisible-screen.md)) | 4.0 ms |
| Start the job leader, `tiles run __job` | 2.4 ms |
| The leader's own start, to its first line | 3.5 ms |
| The leader starts `tiles run __agent` ([ADR-118](ADR-118-the-agent-starts-only-once-its-group-has-the-terminal.md)) | 6.2 ms |
| `__agent`'s own start, to the harness's `exec` | 3.1 ms |

The leader and `__agent` are two starts of Tiles' own binary, one after the other, and the older path had neither: it started the harness itself. Neither needs anything Tiles learns from the terminal. They need a pseudo-terminal, and `__agent` needs the harness's program, arguments and environment only at the moment it becomes the harness.

`tiles run` also made a whole engine, with the system's font manager, only to list the chart forms in the add-ons it writes.

## Decision

- **The leader and the agent on its way start while the terminal is asked.** As soon as `tiles run` has the terminal, and before its first question, a thread starts the job leader on the harness's pseudo-terminal; the leader starts `__agent` in its own process group and gives that group the terminal, as before. Both are up by the time the terminal has answered and the add-ons are written.
- **The pseudo-terminal and the pipe are opened first.** `tiles run` opens both on its main thread once its arguments are read, before the threads that ask for the displays, the harness's version and the motion setting start their programs. Some systems open a pseudo-terminal or a pipe without the mark that keeps it out of a program started at that moment; such a program would hold the terminal's other end, and a leader let go would miss its hangup for as long as that program ran. Nothing else is running a program when they are opened.
- **The agent is sent what to run.** The leader's input is a pipe, which `__agent` inherits. Once the launch is known, Tiles sets the pseudo-terminal's size, sets its input for kept keys ([ADR-109](ADR-109-a-slow-terminal-is-waited-for.md)) through a handle it has kept and closes then, and writes one line of JSON on the pipe: the program, its arguments, and the variables added to its environment. `__agent` reads that line whole, or nothing: a line that is cut, is not the orders, or is past 16 MiB starts no harness, and Tiles sends none that long: it says the arguments and environment are too long. It then makes its terminal its input again, a copy of its output, so the harness inherits no pipe, waits for the terminal as ADR-118 says, and becomes the harness.
- **A run that stops before the harness starts leaves no process.** A leader that is let go was sent nothing: its pipe closes, so `__agent` reads the end and leaves, and its pseudo-terminal closes, so the leader is hung up. Tiles waits for the leader, 500 ms at most, then kills it and waits. This happens before `tiles run` goes on to start the harness without Tiles, so the harness has no child it did not start. That holds for a panic too: under the shell wiring ([ADR-069](ADR-069-shell-starts-a-typed-harness-through-tiles-run.md)) a panic's hook puts the harness in Tiles' place and unwinds nothing, so the leader that stands by is kept where the hook reaches it, and the hook lets it go first.
- **The harness first, then the guard.** The guard is started once the agent has its orders. Nothing is set on the terminal before the guard stands, as before.
- **The forms are listed without an engine.** `tiles run`, and the setup commands that list them, read the forms alone: no token and no font is loaded, and the list is the engine's, in its order.

ADR-118's rules stand: the agent's image runs only with the terminal, and no agent outlives its leader. One more follows from the pipe: no agent runs that was sent no orders.

## Consequences

- A start waits for neither of Tiles' own two starts. On the same host, release builds, 60 cold starts each, taken in turn, with a scripted terminal that answers as kitty does and a stand-in harness that prints one word, from the command to that word on the screen:

  | Build | Least | Lower quartile | Median |
  | --- | --- | --- | --- |
  | The stand-in harness alone | 2.2 ms | 4.6 ms | 6.2 ms |
  | Before ADR-201, the older path | 17.8 ms | 36.2 ms | 42.4 ms |
  | Before ADR-201, the composed screen | 33.4 ms | 49.0 ms | 53.3 ms |
  | ADR-201, before this record | 30.9 ms | 47.8 ms | 54.5 ms |
  | This record | 17.9 ms | 29.1 ms | 33.2 ms |

  With a terminal that answers as Warp does, which takes cut pictures, the medians were 7.0, 57.2, 100.8, 70.2 and 54.8 ms, and the lower quartiles 4.9, 40.0, 62.9, 54.2 and 37.3 ms. The host's load was 16 to 19 on 8 cores throughout, so the medians are high and wide. The order of the medians and of the lower quartiles held in each of five runs: a start is now level with the older path's or ahead of it, where the composed screen's median was 11 ms or more behind it.
- The two changes apart, in another run the same way, of an earlier build of this record (least, lower quartile, median): before this record 26.7, 31.9 and 40.0 ms; the forms listed without an engine 20.1, 24.7 and 35.4 ms; the leader standing by as well 15.5, 23.4 and 32.3 ms. macOS, where a font manager wakes CoreFoundation, is measured on a laptop, not here.
- What a start still waits for: Tiles' own start (about 3 ms over the stand-in's), two rounds of questions, each one round trip to the terminal, the add-on files (about 2 ms), and the harness.
- The leader and `__agent` exist for a run that then stops, such as one whose add-ons cannot be written; they are let go as above.
- A resize before the launch is the launch's size; one after it reaches the agent's start as ADR-118 says. A key is written to the harness's terminal only after its input is set and the orders are sent, as before.
- The leader names no program, so where it cannot start `__agent` it says `tiles: cannot start the harness` and why. Tiles, which then cannot send the orders, reads that line from the pseudo-terminal and gives it as the reason the harness did not start. `tiles run __job` and `tiles run __agent` take no arguments.
- `compose_life.rs` holds the first round unanswered and finds `__agent` there, with nothing more written to the terminal and no harness started, and the harness once the terminal has answered. `wrap::job`'s tests cover the line (whole, cut, not orders, too long to send or to read), a launch through a stand-in leader, a leader that left first and what it said, a leader let go (one that leaves is waited for, one that does not is killed), and the standby let go with nothing dropped, as the panic's hook does.
