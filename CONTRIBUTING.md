# Contributing to Tiles

Bug reports, chart requests and small fixes are welcome. For a new chart, a new terminal or a change to behaviour, open an issue first and wait for a yes, so nobody builds something we cannot take.

Security problems go to [SECURITY.md](SECURITY.md), never to a public issue.

## What gets merged

- A fix for a bug you can show.
- A chart, terminal or coding tool that an issue marked `accepted` asks for.
- Docs that are wrong or missing.

A pull request that mixes two outcomes, changes unrelated files or has no evidence is sent back. Following every rule does not promise a merge.

## Set up

```sh
git clone https://github.com/tileshq/tiles
cd tiles
cargo build -p tiles-cli
./target/debug/tiles render crates/tiles-engine/tests/intents/column.json -o column.png
```

You need the Rust toolchain in `rust-toolchain.toml`. Linux also needs `libfontconfig1-dev` and `libfreetype-dev`. A build from source draws the plain theme; official releases carry the house theme.

## Check before you push

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check-docs.py
python3 scripts/check_pr.py --title "fix(cli): ..." --body body.md
```

CI runs these and the rest. [docs/development.md](docs/development.md) lists every job and how to run it, and the [definition of done](docs/definition-of-done.md) lists what a pull request meets. A pull request from a fork runs the short checks, and `checks passed` fails, until a maintainer adds `full-ci`. That is expected and needs nothing from you.

## Open a pull request

1. Branch from `main`: `fix/short-words`.
2. Title: [type(scope): what the user sees now](docs/commit-and-title-rules.md), 72 characters or fewer.
3. Fill in every section of the template. A visible change needs before and after pictures. A bug fix names the test that fails without it.
4. Say what you did not check. That is expected, and leaving it out is not.
5. Keep it small. Over 500 changed lines, say why it cannot be split.

Only a maintainer changes the files that coding agents read as instructions, that run as hooks or that control CI: `CLAUDE.md`, `CLAUDE.local.md`, `AGENTS.md`, `AGENTS.override.md` and `GEMINI.md` in any folder, `.mcp.json`, `opencode.json`, `opencode.jsonc`, `.cursorrules`, `.windsurfrules`, `.clinerules`, anything under `.claude/`, `.codex/`, `.cursor/`, `.opencode/`, `.gemini/`, `.agents/`, `.pi/`, `.windsurf/` or `.clinerules/`, Copilot's `.github/copilot-instructions.md`, `.github/instructions/`, `.github/agents/` and `.github/prompts/`, hook settings in `.github/hooks/`, `.husky/`, `.githooks/`, `.vscode/tasks.json`, `.pre-commit-config.yaml` or any lefthook config or script folder (`lefthook.yml`, `.lefthook.toml`, `lefthook-local.json`, `.lefthook/` and the rest), and the workflow and action files under `.github/workflows/` and `.github/actions/`. Agents, hooks and CI working here act on what those files say, so the `steering files` check fails a pull request from anyone else that adds, changes, renames or removes one. Leave them out. If a change to one is wanted, say so in the description and a maintainer will port it.

A change to how a chart looks updates its golden images with `TILES_BLESS=1 cargo test` and shows the before, after and difference pictures.

You accept the [contributor agreement](.github/CLA.md) once, on your first pull request. A bot asks. You keep the copyright in your work and grant a licence with the right to relicense, because your code ships in three places: the public source under FSL, the official binary beside the house design pack, and the paid build.

## Review

A maintainer answers within seven days or says when they will. Every comment is fixed or answered before merge. A pull request that conflicts with `main` for 14 days without activity is closed and can be reopened.
