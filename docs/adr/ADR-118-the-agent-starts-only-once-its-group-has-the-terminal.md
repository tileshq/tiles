# ADR-118: The agent starts only once its process group has the terminal

- Status: Accepted; its "`tiles run __agent <program> <args>`" and its "one more `exec` of Tiles' own binary per session" before the agent's are amended by [ADR-202](ADR-202-the-job-leader-starts-while-the-terminal-is-asked.md), which starts the leader and `__agent` while the terminal is asked and sends `__agent` its program on a pipe
- Date: 2026-12-03
- Decision: The job leader of a composed session starts the agent as `tiles run __agent`, Tiles itself in the agent's own process group, which becomes the agent's program by `exec` only once that group is the terminal's foreground group; the leader gives it the terminal with no SIGCONT after, and passes on a Ctrl-Z typed while its own group still has the terminal

## Context

A composed session runs the agent under a job leader (`life::job`), which leads the pseudo-terminal's session as a shell leads a window's ([ADR-100](ADR-100-the-invisible-screen.md)). The leader started the agent in a process group of its own and only after that gave the group the terminal (`tcsetpgrp`) and sent it SIGCONT. In between, the agent ran while the terminal's foreground group was the leader's own: a SIGWINCH from a resize, and the SIGTSTP of a typed Ctrl-Z, went to the leader's group, not to the agent's. The leader's group has no parent in its session, so the kernel drops a terminal's stop for it. Under load that moment is long enough for the agent to draw and for a key or a resize to come: a window resized as an agent starts left it at the old size until the next resize; a Ctrl-Z typed then was lost; and the SIGCONT after `tcsetpgrp` undid a stop that did reach the agent.

A shell closes the moment by having the child take the terminal itself between `fork` and `exec` (`setpgid` and `tcsetpgrp`, with SIGTTOU ignored). In Rust that is `CommandExt::pre_exec`, which is `unsafe`, and the workspace forbids unsafe code.

## Decision

- **The agent's image runs only with the terminal.** The leader starts `tiles run __agent <program> <args>` in a new process group, gives that group the terminal, and `__agent` waits (looking every 2 ms) until the terminal's foreground group is its own, or there is no terminal to wait for, and then replaces itself with the agent's program (`CommandExt::exec`, as `tiles run`'s plain path does). It is the same process and group, so a resize, a Ctrl-Z or a Ctrl-C from the agent's first instruction on is the agent's group's.
- **No SIGCONT after the hand-over.** A stop that comes after it is the person's. A stop the terminal's own rules made (SIGTTIN, SIGTTOU) is continued by `follow`, as before.
- **A Ctrl-Z typed before the hand-over is passed on.** The leader catches SIGTSTP from before it starts the agent, with the session's ends, and sends it on to the agent's group alone, with no SIGCONT: the agent's start stops, the session stops as on any Ctrl-Z, and `fg` goes on with it. The ends are passed on as before, each with a SIGCONT.
- **No agent outlives its leader.** `__agent` ends, without starting the agent, if its parent is no longer the job leader that started it.

## Consequences

- One more `exec` of Tiles' own binary per session, already in memory from the leader's start, before the agent's.
- A Ctrl-C typed before the hand-over ends the start as it would have ended an agent that had just started; a resize before it is read by the agent at its start.
- When keys typed while the terminal was asked were kept ([ADR-109](ADR-109-a-slow-terminal-is-waited-for.md)), the agent's terminal takes every key as typed from before the hand-over until the agent sets its own modes: a Ctrl-Z or a Ctrl-C typed then is a byte the agent reads after the kept keys, not a stop or an interrupt passed on. The relay of ADR-109 starts its harness under the same job leader.
- `compose_life.rs` proves it with the debug-only `TILES_JOB_SLOW`, which holds the leader before the hand-over, 400 ms or the milliseconds it is given: a resize, a Ctrl-Z and a Ctrl-C typed as the agent starts reach it, the Ctrl-Z under dash and bash with job control; a resize and a Ctrl-Z typed while `__agent` waits reach the agent's start, the hand-over held 2 s. Where `/proc` cannot list a process's children, that last test does not run.
