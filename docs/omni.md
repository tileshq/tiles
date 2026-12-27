# Omni topics

Tiles can chart a governed Omni topic instead of rows the model types. It reads your Omni URL and API key from the environment or the macOS Keychain, calls your Omni instance over HTTPS, and sends the rows straight to the chart engine. Nothing goes anywhere but your Omni instance ([ADR-008](adr/ADR-008-data-sources.md), [ADR-005](adr/ADR-005-privacy-and-secrecy.md), [ADR-013](adr/ADR-013-data-stays-local.md), [ADR-071](adr/ADR-071-omni-cli-environment-login.md)).

## What reaches the model

Your harness (Claude Code, Codex, OpenCode or Pi) sends every tool result to its model provider. For a chart drawn from Omni rows, Tiles' result holds:

- the title the model itself wrote, the form, the card id and its size in cells;
- the path of the saved PNG on this machine, for Claude Code and a client Tiles does not know, and on the plain text route; OpenCode, Codex and Pi get none where the card shows ([ADR-084](adr/ADR-084-a-chart-result-names-its-file-only-to-a-reader-that-needs-it.md));
- a line saying the values stayed on this machine.

It holds no picture of the card and no row, label or number from Omni. The card is drawn from the saved file: under `tiles run` by its composed screen, and outside it by the Claude Code mod or Pi's extension. The model can still see Omni metadata it asks for: topic names and labels from `omni_topics`, and field names and types from `omni_fields`. A refusal names the model's own highlights and column names, so a model can learn whether a value it guessed exists in a topic, one call at a time.

To let the values on an Omni card reach the model too, so it can talk about the numbers, start the harness with `TILES_OMNI_VALUES_TO_MODEL=1` in its environment. Do that only if your company's AI policy allows Omni data in that provider. Charts of rows the model typed itself always list their values.

## Approving Omni calls

With Omni configured, each harness prompts you before every Tiles tool call, whether you start it with `tiles run` or installed Tiles with `tiles install`. That stops a model steered by a README, an issue or a data label from pulling a topic without your say.

- The Tiles MCP server marks `chart`, `omni_topics` and `omni_fields` as neither read-only nor closed-world, so a client that honours those hints asks first.
- Claude Code: `tiles run` pre-approves no Tiles tool, and `tiles install claude` adds none. `tiles run claude` also counts Omni as configured when the `env` block of `~/.claude/settings.json` (or `settings.json` in `CLAUDE_CONFIG_DIR`), `.claude/settings.json` or `.claude/settings.local.json` names `OMNI_BASE_URL` and `OMNI_API_TOKEN`; it reads the names, never the values. It does not look for them in a `--settings` of your own, so a session whose login is only there refuses Omni.
- OpenCode: `tiles run` and `tiles install opencode` both set the three tools to `ask`.
- Codex: `tiles run` sets the server's tools to `prompt`. `tiles install codex` adds `default_tools_approval_mode = "prompt"` under `[mcp_servers.tiles]` in `~/.codex/config.toml` (`$CODEX_HOME/config.toml` if set) and changes nothing else in the file but, in `env_vars`, beside any names of your own, the Omni CLI's two variables and `TILES_OMNI_MODEL_ID` when they are the login; with another login or none it takes the two variables out. If you already set that key to another value, `tiles install codex` stops without touching it, since `codex mcp add` would drop it.
- Pi has no tool approvals of its own, so the Tiles extension asks before a chart that fetches rows from Omni: it names the topics and offers Allow, Allow for this session, or Decline. A Pi session with no one to answer, in print or JSON mode, refuses the call. A new, resumed or forked session asks again.

`tiles run --allow-omni <harness>` pre-approves the three tools for that session, and in Pi skips the question. Without Omni, `chart` stays read-only and runs without a prompt, since it can only draw rows the model typed. A session `tiles run` started without Omni refuses Omni until you start another one, even if its server finds a login ([ADR-071](adr/ADR-071-omni-cli-environment-login.md)). A login that is there but cannot be read counts as Omni ([ADR-074](adr/ADR-074-an-omni-login-that-cannot-be-read-counts-as-omni.md)): Tiles' tools ask and an Omni call says why it is refused. In Claude Code, Codex and OpenCode the refusal stands for the session: fix the login, such as by unlocking the Keychain, and start the session again. In Pi each chart reads the login afresh. Codex does not pass its server half a pair of variables, unless `env_vars` of your own name `TILES_OMNI_*`: it still asks, and with no login in the Keychain its server offers no Omni tools and says no login reached it. An installed Codex that forwards the Omni CLI's names, started without `tiles run`, does pass the one that is set, and its server refuses it. `tiles run` says on stderr that the login cannot be used and why.

`tiles install` and `tiles setup` write these settings when Omni is already configured, so configure Omni first. A login that is there but cannot be read counts as configured ([ADR-074](adr/ADR-074-an-omni-login-that-cannot-be-read-counts-as-omni.md)): a Keychain that is locked or refuses the read, an item that is not text, a URL with no key, a key with no URL, a URL that is not an Omni URL, or only one of `TILES_OMNI_URL` and `TILES_OMNI_API_KEY` set. Meanwhile the model is not told to use Omni, since the installed server offers none. `tiles install` says why on stderr once it is done, and to run it again once `tiles doctor` shows the login you want, or none. An install does not read the key, so a key that is there and refused, or is not text, counts as a login that reads; `tiles doctor` reads it and says so. A login stored while `tiles install` or `tiles setup` runs, even at setup's question or where a step then fails, leaves what they set up asking, or they fail and say so. One stopped while `codex mcp add` runs, such as with Ctrl+C, may leave Codex running Tiles' tools unasked: run `tiles install codex` again; `tiles doctor` says so where the login is in the Keychain or `TILES_OMNI_*`. `tiles setup` names what finishes the login, such as the `tiles omni set-key` command for an Omni URL with no key. With only one of `OMNI_BASE_URL` and `OMNI_API_TOKEN` set, only Codex's install counts it: it asks, and gets neither name. If you installed Tiles before, `tiles omni set-key` updates what Tiles installed: it sets the three tools to `ask` in the OpenCode `config.json` Tiles wrote, adds `default_tools_approval_mode = "prompt"` to Codex's tiles server, and prints one line per file it changed. Where a file Tiles could not set, because it cannot be read, parsed or written, may still run a Tiles tool unasked, it names the file, stores nothing and fails: set those tools to ask, then run it again. The same holds for an OpenCode file holding settings of yours that Tiles leaves alone while a Tiles tool in it is unlisted, or `tiles_chart` or `tiles_theme` is at `allow`: set the Tiles tools to ask in it by hand. Where all that is left is a setting of your own, such as a data tool you set to `allow`, it names the file and stores the login, as it does beside an approval mode you set in Codex. On a Mac it sets the files before it stores the login and again after, even where storing then fails, so that with a login stored in part Tiles' tools ask; elsewhere there is nowhere to store one, and it changes nothing. A session already open keeps the settings it started with, and a server it starts again may find the new login, so set-key says to start such a session again. It leaves alone an OpenCode file holding anything beyond Tiles' server, `/theme` command, tools and instruction file, and any approval value you set yourself. With `TILES_OMNI_*` there is no set-key step: run `tiles install <harness>` again with the variables set. The Omni CLI's variables change only Codex's install ([Set the key](#set-the-key)), since the other installed servers ignore them. `tiles doctor` warns, also while the login cannot be read (but not for only one of the Omni CLI's two variables, which no installed server uses), about an install that still runs a Tiles tool without asking and names the command that fixes it, or the edit to make by hand in an OpenCode `config.json` that `tiles install` refuses (reading it as JSONC, and warning with the file and error if its text names the `"tiles"` server but cannot be parsed).

## What a model with a shell can read

The harness's tool approval is the control. Tiles keeps Omni values out of the tool result and keeps the fetched rows off the disk ([ADR-027](adr/ADR-027-omni-rows-stay-in-memory.md)), but each card's picture shows the values and is saved in your cache directory. A model with an unrestricted shell or file reader can read any file your user can, the card pictures included, and Claude Code's Read tool shows a PNG to the model as an image. `tiles run` keeps two harnesses' file and shell tools out of the cache ([ADR-028](adr/ADR-028-keep-the-model-out-of-the-cache.md)):

- Claude Code: `tiles run claude` passes a settings file that denies the model Read and Bash access to the cache directory. Claude Code applies Read rules to Grep, Glob and the shell commands it knows read files, such as `cat`, and applies deny rules in every permission mode, bypass included. A shell command that spells the path some other way gets past the Bash rule. If you run Claude Code's sandbox, you can add the cache to its `denyRead` yourself, at the cost of `tiles open`, `tiles copy`, `tiles save` and `tiles cache clear` inside the session. Claude Code takes one `--settings`, so a `--settings <file-or-json>` of your own is merged in: Tiles' deny rules are added to its `permissions.deny`, the launch names only the merged file, and a value that cannot be read or parsed stops the launch with one line naming it. The merged file and `--dry-run` hold whatever your `--settings` holds, so keep a token out of it.
- OpenCode: `tiles run opencode` denies the cache through OpenCode's `external_directory` permission, which its read, grep, glob and shell tools ask before touching a path outside the project. OpenCode skips that check for paths inside the directory it started in, so start it in a project, not your home directory. A one-word `external_directory` setting of your own is replaced by Tiles' rule for that session.
- Codex and Pi: `tiles run` passes them no rule for the cache, and Pi has no tool approvals, so a Pi model's shell reads it unasked.

Sessions started without `tiles run` get none of these rules. The cache keeps the newest 300 cards; `tiles cache clear` removes every card with its call and entrance frames, and prints how many cards went. Rows a running session fetched were never on disk and leave with that session. Call files written by a Tiles release before [ADR-027](adr/ADR-027-omni-rows-stay-in-memory.md) keep their rows until their card is pruned, so run `tiles cache clear` once after upgrading.

## Set the key

Use a personal access token: it sees only what your Omni user can see. An organization API key works too ([Omni's authentication docs](https://docs.omni.co/api/authentication.md)).

Tiles checks three login sources in order, taking both the URL and key from the first source that is configured and never mixing across sources ([ADR-013](adr/ADR-013-data-stays-local.md), [ADR-071](adr/ADR-071-omni-cli-environment-login.md)):

1. **Tiles environment variables:** `TILES_OMNI_URL` and `TILES_OMNI_API_KEY`, as a pair.
2. **macOS Keychain (`tiles omni set-key`):** `tiles.omni/url` and `tiles.omni/api-key@<host>`.
3. **Omni CLI environment variables:** `OMNI_BASE_URL` and `OMNI_API_TOKEN`, as a pair, in sessions Tiles starts, in Codex installed with them set, and for the `tiles omni`, `tiles render` and `tiles pane` commands you type.

If your session already has `OMNI_BASE_URL` and `OMNI_API_TOKEN` set for the Omni CLI (for example in your shell or in `~/.claude/settings.json`'s `env`), Tiles connects to Omni with no extra setup in the sessions Tiles starts: `tiles run`, or the harness's name typed in a shell `tiles setup` wired. A harness started any other way, such as by an editor or with `claude -p`, ignores these two variables, except Codex: run `tiles install codex` with both set and it adds their names and `TILES_OMNI_MODEL_ID`, never a value, to `env_vars` under `[mcp_servers.tiles]` ([ADR-072](adr/ADR-072-omni-cli-login-under-codex.md)), so a plain `codex` session passes them to Tiles and asks before each Tiles tool call. The two login names travel together, and `tiles run codex`, or `tiles install codex` run again, takes them out when it counts another login or none; `tiles setup` leaves an install that is up to date as it is. `TILES_OMNI_MODEL_ID` goes in with them, since without it Tiles under Codex would read every shared model; Tiles never takes it out, and adds it with no other login. `codex mcp add` cannot name a variable without writing its value, so do not add either login variable with `--env`. Codex does not pass `TILES_OMNI_URL` and `TILES_OMNI_API_KEY` to the MCP servers it starts. For other harnesses started by an editor, run `tiles omni set-key`.

`tiles run claude` looks for only those two names in Claude Code's settings. `TILES_OMNI_*` set only in a settings file is refused in a `tiles run claude` session: set it in the shell that starts Claude Code, use the Omni CLI's names, or use the Keychain. Run `tiles doctor` to confirm which source Tiles picked; it never prints the token. Variables set only in a Claude Code settings file exist only inside Claude Code, so type `!tiles doctor` in the session; in a terminal it reports no login for them. Tiles does not read the Omni CLI's saved-profile file (`~/.config/omni-cli/config.json`).

Otherwise, on a Mac, store the URL and key in the login Keychain with Tiles itself:

```sh
tiles omni set-key https://yourcompany.omniapp.co
```

It reads the key with echo off, so it stays out of your shell history; Ctrl+C at the question cancels and stores nothing. It stores the key as `tiles.omni/api-key@yourcompany.omniapp.co`, then the URL as `tiles.omni/url`, so a key write the Keychain refuses for a new host leaves the login you had whole. The key of a host you move away from stays in the Keychain, unused: set-key names it with the `security delete-generic-password` command that removes it. Because `tiles` creates both items, only this `tiles` binary reads them without asking. Any other program, including `/usr/bin/security` run by a model's shell command, gets a macOS prompt first. Check it once:

```sh
security find-generic-password -s tiles.omni -a api-key@yourcompany.omniapp.co -w
```

macOS should ask before showing anything; choose **Deny**. If it prints the key, an older item made with `security add-generic-password` is still there: run `tiles omni set-key` again, which replaces both items. After you update `tiles`, macOS asks once whether the new binary may read the key; choose **Always Allow**.

The key is bound to its host: Tiles sends it only to the host stored with it, so a `url` item rewritten to another host finds no key.

Each environment pair (`TILES_OMNI_URL` + `TILES_OMNI_API_KEY`, or `OMNI_BASE_URL` + `OMNI_API_TOKEN`) is used only when both variables are set; Tiles refuses to start Omni when only one variable of an active pair is set, rather than mix a URL from one source with a key from another. Prefer the Keychain (`tiles omni set-key`) when you do not already expose an Omni token in your environment: every program the harness starts, including each shell command a model runs, inherits environment variables and can print them with `env`. Tiles never reads the key from a file, a command-line argument or the chart intent.

## Check it works

```sh
tiles omni topics
```

That lists every visible topic in your shared models. If the login is only in a Claude Code settings file, type `!tiles omni topics` in a Claude Code session instead. If it fails, the error names the Omni endpoint and the problem, such as `GET /v1/models answered 401; Omni refused the API key`. The error never holds your key or any row, so you can paste it into a bug report as is.

## Fetch rows for a chart

List a topic's fields, then write an intent whose `data` names the topic, the fields, the sort and the limit:

```sh
tiles omni fields orders
```

```json
{
  "data": {
    "omni": {
      "topic": "orders",
      "fields": ["orders.created_at[week]", "orders.count"],
      "sorts": [{ "field": "orders.created_at[week]", "desc": false }],
      "limit": 12
    }
  }
}
```

```sh
tiles omni rows intent.json
```

`rows` runs the query and prints only its shape: the row count and each column's type. A date dimension takes a timeframe in brackets, from the list `fields` prints next to it.

## What Tiles does and refuses

| Area | What Tiles does |
|---|---|
| Models | Every shared model, or only the one in `TILES_OMNI_MODEL_ID` (or Keychain account `model-id`). Set it when a topic name exists in two models |
| Filters | The topic's own default filters, no others (filters arrive in a later stage) |
| Rows | 5,000 by default, at most 10,000; text cells up to 1,000 characters |
| Time | 10 s to connect, 60 s for the whole call including retries and waiting on a slow query |
| Retries | Up to three attempts on a rate limit (Omni allows 60 requests a minute) or a gateway error |
| Network | HTTPS only, certificates checked against the macOS trust store, `HTTPS_PROXY` honoured, redirects never followed |
| Hostile text | A row value with a terminal escape or control character refuses the query; tabs and line breaks become spaces, and zero-width and other invisible format characters are dropped, except a joiner inside an emoji. Topics and fields whose names hold anything but plain identifier characters are left out of the listings |
