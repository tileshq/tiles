# ADR-226: herdr is split only at the pane this session is in

- Status: Accepted; amends [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)'s openers, which split herdr at the pane `HERDR_PANE_ID` names with no check that the session is in it
- Date: 2026-12-28
- Decision: `pane_open` splits herdr only where a herdr process stands above the session with no tty between the two but the session's own; anywhere else nothing is run and the result is the reason and the command

## Context

herdr names a session's pane in `HERDR_PANE_ID`, and its opener ran `herdr pane split --pane <id>` on that id alone ([ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)). A terminal started from the shell of a herdr pane keeps that shell's variables, `TERM_PROGRAM=herdr` and `HERDR_PANE_ID` among them. `Place::of` tells such a terminal from herdr where it sets a `TERM` or `TERM_PROGRAM` of its own, or one of `TERMINAL_EMULATOR`, `INSIDE_EMACS` and `XTERM_VERSION`. Konsole, urxvt and st set none of these: their `TERM` is `xterm-256color`, `rxvt-unicode-256color` and `st-256color`.

So an agent in a window of one of them was taken to be in the herdr pane. `pane_open` split the pane the terminal had been started from, which is in another window, and its result said the pane was open beside the agent. ADR-073 recorded this as what its rule left.

WezTerm, iTerm2 and Ghostty are already split only at a pane on the session's own tty, read from `ps`. Tiles reads no tty of a herdr pane, but the processes above a session tell the two cases apart: in herdr 0.9.5 on Linux a pane's shell is a child of `herdr server`, which has no tty, so every tty between a session in the pane and that process is the pane's own. A terminal started from the pane's shell keeps the shell's tty and gives its windows others.

## Decision

- **The rule.** herdr is split only where one of the processes above the session is `herdr`, by the last part of its program's path, and every process between that one and the session that has a tty is on one of the session's own: the harness's, or the one outside `tiles run`'s wrapper (`Above::ttys`). A session with no tty is in no pane. It is the rule Ghostty already has for a pane it names no tty of.
- **Anywhere else, the command.** Where another tty stands between the two, the result says `the herdr pane in HERDR_PANE_ID is not the one this session is in`; where no herdr process is above the session, `this session runs under no herdr process`; where `ps` fails before one is found, that failure is the reason, as for WezTerm, iTerm2 and Ghostty. In each case no herdr command is run, and the result holds the command for the user to run in a split.
- **Unchanged.** What `Place::of` names; the two herdr commands and what happens when either fails; Rex, whose opener still reads only `REX_BLOCK`.

## Consequences

- A session reaches its pane only through the processes `ps` lists above it. One started in the pane through `script` or another pty wrapper than `tiles run` gets the command, as in WezTerm; so does a harness that starts its MCP server from a process outside the pane.
- Opening a pane in herdr costs one `ps` call for each process above the session, up to process 1 and 32 at most, before the split is asked for.
- A terminal started inside Rex that sets none of the variables `Place::of` reads still splits the Rex block it was started from.
- Not proved live. The rule rests on the processes read above one session in herdr 0.9.5 on Linux; herdr on macOS was not read. Owed: in a herdr pane, the split still opens for Claude Code and Codex, with and without `tiles run`; and in a terminal with `TERM=xterm-256color` started from a herdr pane's shell, nothing is split and the result is the command.
- Tests: `herdr_is_split_only_from_the_pane_this_session_is_in` in `crates/tiles-cli/src/pane/open/tests.rs`, for the pane itself, `tiles run`'s wrapper in it, a window of Konsole, urxvt or st started from it with and without the wrapper, a terminal that left the shell's tty, a session on no tty and one under no herdr process; herdr in `where_ps_cannot_run_the_reason_is_ps_and_not_another_pane` and `a_step_that_did_not_answer_around_the_split_opened_none` beside it; `in_a_terminal_started_from_a_herdr_pane_the_result_is_the_command` in `crates/tiles-cli/src/pane/agent/tests.rs` for the result's words.
