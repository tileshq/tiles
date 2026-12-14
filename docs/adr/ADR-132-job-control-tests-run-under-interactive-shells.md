# ADR-132: The job-control tests run under interactive shells, zsh among them

- Status: Accepted; amends [ADR-125](ADR-125-a-session-leaders-end-takes-the-terminal-on-macos.md)
- Date: 2026-12-07
- Decision: `compose_life`'s job-control tests run `tiles run` as a job of each shell a person has, interactive and with no startup file (`sh -i`, `bash --norc --noprofile -i`, `zsh -f -i`, where each is), and run on macOS again

## Context

[ADR-125](ADR-125-a-session-leaders-end-takes-the-terminal-on-macos.md) ignored five `compose_life` tests on macOS: the four Ctrl-Z tests and the HUP and CONT test. On GitHub's macOS runners they waited for the shell's `stopped 146` and it never came; on a Mac (macOS 13.7.8, Intel) each passed. ADR-125 read the output as stopping in Tiles' questions to the terminal. It does not: each session's output goes past the questions, draws the agent, takes the Ctrl-Z and ends with every byte Tiles writes to give the terminal back. A wait that runs out now lists the session's processes; on the runner (macOS 15.8, `xnu-11417`, arm64) Tiles, its job leader and the agent were stopped, in the terminal's group, the test still reading, and the shell asleep.

Two probes on the runner, with no Tiles in them, found the cause in the tests' shells. A Python program that stops itself with SIGTSTP as a job of `sh -c 'set -m ...'` or `bash -c 'set -m ...'` (bash 3.2 on macOS) is stopped, and the shell never sees it; `zsh -c` and `ksh -c` with `set -m` do not run it as a job of its own at all. A Python parent waiting with `WUNTRACED`, dash, and interactive bash and zsh each see the stop and print `stopped 146`. A shell a person types `tiles run` into is interactive.

## Decision

- The job-control tests run under each of `/bin/sh -i`, `/bin/bash --norc --noprofile -i` and `/bin/zsh -f -i` that exists: dash as `/bin/sh` on Debian and Ubuntu, bash, and zsh, macOS's own shell. `set -m` is still written, and changes nothing in an interactive shell.
- The two tests that ran under the test's own `/bin/sh -c "set -m ..."` run under each of these shells too.
- zsh's `jobs` says `exit 129` for a job that ended 129, beside dash's `Done(129)` and bash's `Exit 129`.
- The five tests are no longer ignored on macOS.

## Consequences

- Tiles is unchanged. What the runner showed is that Tiles, its job leader and the agent were stopped in the terminal's group with every byte Tiles writes to give the terminal back written, the test still reading, and the shell asleep: the stall was the non-interactive shells never seeing the stop.
- An interactive bash or zsh puts back its own saved line settings when a job stops, so under them the tests cannot see raw mode left on at the stop: neither the stop test's `icanon` check nor the `read -r x` after a stop can fail on it. Only the dash run, `/bin/sh` on Debian and Ubuntu, checks the stop's line settings; no macOS run does, as macOS's `/bin/sh` is bash.
- The tests take longer: the three that already ran under each shell run once more where zsh is, and the two that ran once under the test's own `/bin/sh` now run once per shell present.
- Every fake agent a Ctrl-C ends waits in one `sleep 30`, which the SIGINT always finds running, so the agent ends killed by it. Bash, macOS's `/bin/sh`, lets a loop of short sleeps live on when the SIGINT comes as a sleep ends by itself, with an INT trap or without: a shell that is not interactive, waiting for a child, runs its INT trap only when the child died of the SIGINT. On a runner two such tests waited for an end that never came, though the Ctrl-C had reached the agent.
- `relay.rs`'s stop test, a harness that stops itself on Ctrl-Z with and without a key kept ([ADR-109](ADR-109-a-slow-terminal-is-waited-for.md)), runs under the same interactive shells, and waits for 128 and the number of SIGTSTP, 146 on macOS, 148 on Linux.
- A non-interactive job-control shell is no longer tested. On GitHub's macOS runners it does not see any job stop, so a test there would judge the shell, not Tiles.
