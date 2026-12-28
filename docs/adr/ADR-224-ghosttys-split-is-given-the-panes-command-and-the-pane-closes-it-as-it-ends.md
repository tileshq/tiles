# ADR-224: Ghostty's split is given the pane's command, nothing is typed into a shell, and the pane closes its split as it ends

- Status: Accepted; amends [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)'s section "What Ghostty's split runs" and the Ghostty row of its table of openers
- Date: 2026-12-28
- Decision: `pane_open` gives a Ghostty split the pane's command as the split's own command, so no shell starts there and no line is typed; Ghostty keeps such a split open after its command ends, so the server tells the pane which split it is in and the pane asks Ghostty to close that split as it ends, before it gives the screen back

## Context

[ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md) gave a Ghostty split no command. Ghostty 1.4.0 keeps a split that was given one open after it ends, whatever `wait-after-command` says, with `Process exited. Press any key to close the terminal.` in it. So the split started the user's shell and Ghostty typed ` exec <tiles> pane <id> --linked` into it, then Return.

The pane review of 25 December 2026 found what that costs at every open: the split shows the shell's prompt and the typed line before the page colour. The same route had three more costs, each recorded in ADR-073: a shell's history keeps the line; a line over 1000 bytes is not typed, since a shell that is still starting leaves it to the tty; and a path of `tiles` outside ASCII is typed only by Ghostty 1.4.0 or newer. The shell's start-up files also ran with the line's token in their environment before the pane took the line.

What Ghostty's scripting offers was read on 28 December 2026 in its source at the tags `v1.3.0`, `v1.3.1` and `v1.4.0`, the newest release, and in its documentation page "AppleScript". It was not tried live.

- A surface configuration has a `command` (`GScC` in `Ghostty.sdef`) at all three tags, beside the `initial input` ADR-073 used.
- `split` answers with the terminal it made (`ScriptTerminal.swift`), which has an `id`. A `tty` property exists only at `v1.4.0`.
- `close` on a terminal closes it with no confirmation (`closeSurface(..., withConfirmation: false)` in `ScriptTerminal.swift`), whether or not a program still runs in it.
- A given command is run on macOS as `login -flp <user> /bin/bash --noprofile --norc -c "exec -l <command>"` (`src/termio/Exec.zig`). No shell of the user's starts and no start-up file is read. The command is handed over as UTF-8 text with no escape read (`SurfaceView.swift`, `src/apprt/embedded.zig`).
- `src/apprt/embedded.zig` turns `wait-after-command` on for every given command, at all three tags. No key of the surface configuration turns it off.

## Decision

- **The split is given the command.** The surface configuration holds `command`, the words `<tiles> pane <id> --linked` spelled by `tiles_term::shell::line` as before, and no `initial input`. The line's address (`TILES_PANE_LINE`) and the variables of `pane_open`'s command stay in the configuration's `environment variables`, and `--linked` keeps its meaning: a pane with no line of its own ends and says `this pane's line to the agent is gone`. The command still names no token and none of the user's directories, since `ps` shows it while the pane runs.
- **Nothing is typed.** No leading space, no `exec` and no Return are sent. The two limits of a typed line go with them: a command of any length is given, and a path of `tiles` outside ASCII is given to every Ghostty that can be split, whatever version it reports. A word that holds a control character, a bidi or invisible character, or a backslash is still refused, and the user gets the command.
- **The script reports the split's id.** After the split and the focus step of ADR-073, the script asks Ghostty for the `id` of the terminal the `split` answered with, waiting up to 2 s, and says `ok`, a tab and that id. A Ghostty that names no terminal, refuses, or does not answer leaves the script saying `ok` alone: the split is open either way.
- **The server tells the pane which split it is in.** Ghostty names the terminal only once the split exists, when the pane may already run, so the id cannot be on the pane's command line. The server sends it over the pane's private line as `{"ask":"split","ghostty":<Ghostty's process id>,"terminal":"<id>"}`. The process id is the Ghostty that is the session's ancestor, the one the script was sent to. An id is taken only if it is 1 to 64 ASCII letters, digits and hyphens with a process id that is not 0. The pane keeps the first split it is told of; a later line names no other.
- **The pane closes its split as it ends.** A pane that ends well does three things in this order. It tells the server it has closed, so the server never waits on a terminal. It reads its line once more, in case the split was named since its last read, and asks Ghostty to close that terminal, through the same script (`close <id>`, the `close` event with a 2 s wait, the command itself within the 8 s every opener's command has). Then it gives the screen back. The page stays up while Ghostty is asked, so a split that closes shows no shell text and no notice in between.
- **A pane that failed keeps its split.** A pane that ends with an error has given the screen back and written why. Its split stays, with Ghostty's notice under the reason, until a key is pressed. That is the one place the reason can be read where the pane was.
- **A split that does not close is left to Ghostty.** A pane told of no split asks nothing of any terminal, and one whose close is refused or unanswered ends all the same. Ghostty's notice then stands in the split until a key is pressed.

## Alternatives

- **Keep typing the line and hide it.** Clearing the screen after the line is typed still shows the prompt and the line for a frame or more, and leaves the history, the length limit and the ASCII limit as they are.
- **Give the command and leave the split to Ghostty.** Every pane a user closes with `q` would leave a split saying `Process exited` until a key is pressed.
- **The server closes the split.** The server hears that the pane closed only after the pane gave the screen back, so the notice would show first; and a pane outlives a server that has gone, which could then close nothing.
- **Find the split by its tty as the pane ends.** Ghostty reports a terminal's tty only at `v1.4.0`, and the split's id is known at the open in every version.

## Consequences

- At an open in Ghostty the split shows no prompt and no typed line, and no history gains a line. The user's shell start-up files no longer run in the split, so they neither see the line's token nor override `TILES_CACHE_DIR`, `TILES_CONFIG_DIR`, `TILES_THEME`, `TILES_SCALE` or `TILES_RUN_OMNI`, and a start-up file that reads the keyboard or a line editor that changes what is typed no longer stops the pane from starting.
- What this leaves. `login` prints its `Last login` line in the split before the pane takes the screen, unless `~/.hushlogin` exists; Tiles writes no such file. A pane that is killed, or that ends before the server named its split, cannot close it, and the split says `Process exited` until a key is pressed; so does the split of a pane whose command could not start, where Ghostty shows its own notice of a command that ended at once. While Ghostty is asked to close the split, for up to about 2 s where it does not answer, the pane's last frame stays up and takes no input.
- The pane now runs one program as it ends, `/usr/bin/osascript` with the script Tiles carries, and only where the server named a split. Whoever can write to the pane's line could name another terminal of that Ghostty to close; the line is owner-only and takes a token ([ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)), and already closes the pane.
- `ghostty.spec.ts` covers the events the script sends: the split holds the command and no `initial input`, the id is asked of the terminal the split answered with, and `close` names that terminal alone. The Rust tests cover what the opener gives and takes from the script, the message on the line, and the order of a pane's end. `fuzz/corpus/pane_line/split-to-close` seeds the line's reader with the new message.
- Not yet seen live: that the id read from the split is the one `close` takes, that the close shows no frame of shell text, and how the `Last login` line looks. `verify/cli/features/pane.md` says what to watch at a live open in Ghostty, frame by frame.
