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

Write about the change, not the people or tools behind it. A title, description, commit message or comment names no one who asked for it, wrote it or ran it, and no machine or home folder it ran in: no "the owner" or "the captain", no local path or `~/` folder, and no line that says a model or coding tool made it (no `Co-authored-by:` trailer, no line that opens with "Built with" or "Generated with" and a tool, no model name). The coding tools Tiles works in are named freely when the change is about them, as in "the session file written by Claude Code". A choice is stated as the fact it produced, "Series colours use palette A4; A5 is the fallback", never "I picked A4" or "we decided". No instruction text is pasted in as it was given: no "Intent" or "User intent" heading or label, and no `BEGIN USER INTENT` or `END USER INTENT` marker, the review pipeline's appendix included. The private word list names the helper agents, tasks, machines and folders a change may be prepared with, so the public rule does not. The same check holds each commit message and each maintainer's comment on a pull request to those rules, and to the private word list:

```sh
python3 scripts/check_pr.py --text message.txt
```

The name of each file a pull request adds or renames, and the text of each document it adds (anything under `docs/`, any `.md` file, a README or a CHANGELOG), are held to the leak rules a commit message is held to, and to the private word list, but not to the title and description style rules. A record's file name reaches main as written, so `ADR-163-the-owners-palette.md` fails where `ADR-163-a-blue-to-violet-palette.md` passes. In the name of a file that is not a document, only the words for who asked for or wrote a change count among the words for people: "owner", "captain", a home folder and a model or tool attribution. A worker or a lane in a source file's name is a code sense, so `worker.rs` and `lane_status.rs` pass. A document may name a path, so local paths are not refused there:

```sh
python3 scripts/check_pr.py --name docs/adr/ADR-163-a-blue-to-violet-palette.md
python3 scripts/check_pr.py --doc docs/adr/ADR-163-a-blue-to-violet-palette.md
```

No file the repository tracks names the review pipeline that checks a change before it is pushed, in its path or its text, and its settings live on each machine that runs it, not in the repository. The name is on the private word list alone: the script holds the sha256 of each way it is spelled, hyphenated, with an underscore and run together, and counts a match of a listed word only when its digest is one of those, so other private words are left to the rules above. A line of the list that is the hyphenated name itself also matches the other two spellings, there and in every rule that reads the list. CI reads every tracked file of the merged tree, and fails when no line of the private list, trimmed and lowercased, is the name itself:

```sh
python3 scripts/check_pr.py --tree --deny words.txt
```

The words in backticks or code blocks are left alone, and so are their code senses: a file owner, an owner-only file, GitHub's author association values (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `FIRST_TIME_CONTRIBUTOR`, `NONE`), a file only its owner can read, a network endpoint's documented owner, a worker thread or worker request, a chart's lanes.
