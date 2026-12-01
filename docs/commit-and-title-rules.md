# Commit and title rules

A pull request title becomes the commit on `main`, with `(#N)` added by GitHub.

    type(scope): what the user sees now

- Type: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `revert`.
- Scope, always: `engine`, `intent`, `term`, `cli`, `mcp`, `net`, `omni`, `claude`, `codex`, `opencode`, `pi`, `install`, `release`, `docs`, `deps`, `adr`, `ci`. Two areas: `fix(cli,mcp):`.
- 72 characters or fewer, type and scope included.
- Say the outcome in the user's words: "keep charts on screen after a resize". No internal names, record numbers, class names or speed adjectives. Put a number in when there is one.
- A `fix` names the behaviour that is right now or the fault that is gone. A `perf` is a `perf`, never a `fix`.
- One outcome. Two outcomes are two pull requests.
- Lower case after the colon, no full stop, no emoji.
- A breaking change takes `!` and says what breaks in Change.

Commit body on `main`: two to six lines that say why, plain sentences, then `Fixes #N` when there is an issue. No checklist, no log, no test counts.

Branches: `type/short-words`, such as `fix/resize-keeps-chart`. GitHub deletes the branch on merge.

CI checks the title and the description with `scripts/check_pr.py`. Run it before you open a pull request:

```sh
python3 scripts/check_pr.py --title "fix(cli): keep charts on screen after a resize" --body body.md
```

Add `--visual` when the change can be seen in a terminal, so the check asks for pictures.
