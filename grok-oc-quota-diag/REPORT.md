# OpenCode free-quota diagnosis on the Grok Mac VM

Wall clock: **2026-12-22 11:56:58 UTC** start → **2026-12-22 12:05:25 UTC** end.

This VM currently hits OpenCode Zen free-tier HTTP 429s on the anonymous free models. A local MacBook with a private residential egress IP does not share that bucket. No account was signed in, no API key was added, and no paid request was made.

## Environment

| Check | Result |
| --- | --- |
| Host | `Grok-Build.local`, macOS 26.6.2 (25G83), arm64 |
| OpenCode | `opencode v2.6.7` at `/Users/lume/.opencode/bin/opencode` (launcher; `--help` lists `--standalone`) |
| Auth | `opencode auth list` → `No authenticated integrations`. `auth.json` absent. sqlite `account`/`credential` counts = 0 |
| Env keys | no `OPENCODE*` / `API_KEY` / Zen keys |
| Default lib model | `opencode/deepseek-v4.1-flash-free` (`origin/scratch/grok-mac-lib` `6f064f30`) |

`opencode models` (all `opencode/*`):

- `opencode/big-pickle` (documented free stealth model)
- `opencode/deepseek-v4.1-flash-free`
- `opencode/flint-v1.1-free`
- `opencode/hy4-flash-free`
- `opencode/iceman-free`
- `opencode/mimo-v2.6-flash-free`
- `opencode/muse-ember-1.1-free`
- `opencode/nemotron-3.5-lightning-free`
- `opencode/nemotron-3.5-super-vl-free`
- `opencode/subq-savant-1.4-free`

OpenCode data dirs at first listing (after `opencode models` started the background service): `~/.config/opencode/service.json` (keys only: `password`), `~/.local/share/opencode/{opencode.db,log/opencode.log}`, `~/.local/state/opencode/service.json` (keys: `id,password,pid,url,version`). No tokens dumped.

## Outbound IP / ASN

Shared AWS NAT, not a unique VM address.

- ipinfo: `3.41.214.101`, hostname `ec2-3-41-214-101.compute-1.amazonaws.com`, Ashburn VA, **AS14618 Amazon.com, Inc.**
- Repeated `ifconfig.me` / `ipinfo.io/ip` samples rotated across **`3.41.214.65`–`3.41.214.101`**
- Consecutive requests often left from different addresses in that pool

A local MacBook typically has one stable residential IP, so its anonymous free bucket is not shared with other cloud tenants.

## Exact limit error

Headless `opencode run` prints:

```
Error: Free usage limit reached. Connect a provider or subscribe to OpenCode Go to keep going, or switch models.
```

Stored session error (sqlite `session_message.data`):

- type: `provider.free-limit`
- **HTTP status: 429**
- body: `{"type":"error","error":{"type":"FreeUsageLimitError","message":"Free usage limit reached. Free models work in OpenCode (https://opencode.ai); subscribe to OpenCode Go to keep going: https://opencode.ai/go?utm_source=gateway&utm_medium=refusal&utm_campaign=free-limit"}}`
- log line: `AI.Error.QuotaExceeded: Free usage limit reached...`

Endpoint family from the 2.6.7 binary: `https://opencode.ai/inference/openai/v1` (DeepSeek/MiMo/etc. free chat models). `--print-logs` did **not** print outbound response headers. The client stored `retryAfterMs` values from **3,679,000 to 4,473,000 ms (61.3–74.6 min)**. Those values change on every 429 and match the known Console jitter of `Retry-After: 3600 + 0–900 s`. They are **not** a reliable reset clock. Docs do not publish a free-tier daily number. Community reports put the anonymous bucket on a UTC day and per network/IP.

First successful DeepSeek pong: 11:59:22 UTC, 2.289 s. First captured 429: 12:01:15 UTC, 0.667 s, lib-style `opencode run "Reply with the word pong only"`.

## Per-model probe (12:02:00–12:02:19 UTC)

Command: `opencode run --print-logs --model <m> "Reply with only: pong"` (30 s alarm). This default path attaches to the **background service**.

| Model | Result | Latency | Notes |
| --- | --- | --- | --- |
| `opencode/big-pickle` | rate-limited | 0.253 s | same 429 message |
| `opencode/deepseek-v4.1-flash-free` | rate-limited | 0.233 s | lib default; had answered pong at 11:59 and 12:01 |
| `opencode/flint-v1.1-free` | answered `pong` | 1.635 s | |
| `opencode/hy4-flash-free` | rate-limited | 0.308 s | same 429 message |
| `opencode/iceman-free` | answered `pong` | 1.983 s | |
| `opencode/mimo-v2.6-flash-free` | answered `pong` | 2.535 s | later 429 on the service path |
| `opencode/muse-ember-1.1-free` | answered `pong` | 3.076 s | |
| `opencode/nemotron-3.5-lightning-free` | answered `pong` | 1.397 s | |
| `opencode/nemotron-3.5-super-vl-free` | answered `pong` | 1.123 s | |
| `opencode/subq-savant-1.4-free` | answered `pong` | 2.156 s | docs: own daily request limit |

Switching models **did** help on this sweep: 7 answered, 3 returned 429. The limit is therefore not a single global “all free models blocked” lock at that moment. Later, MiMo also 429’d on the background-service path while Flint kept answering.

## Isolation tests

### Fresh data dir / HOME

A first fresh `HOME` + empty `XDG_*` retry of DeepSeek **answered `pong` in 2.57 s** at 12:02:45 UTC, while the original HOME service path was 429ing. A later fresh HOME DeepSeek run **429’d**. Fresh HOME is not a reliable bypass.

### Background service vs `--standalone` (decisive)

`grok/lib.sh` `prep_oc` probes with bare `opencode run` (background service). Live Tiles OpenCode on this launcher uses `tiles run opencode`, which adds `--standalone`.

Interleaved repeats, 12:04:31–12:05:05 UTC, three rounds:

| Path | DeepSeek | MiMo | Flint |
| --- | --- | --- | --- |
| background service (`opencode run`) | 429 / 429 / 429 | 429 / 429 / 429 | pong / pong / pong |
| `--standalone` private server | pong / pong / pong | pong / pong / pong | pong / pong / pong |

Final check 12:05:23 UTC: service DeepSeek 429; standalone DeepSeek `pong`.

Restarting `opencode service` did **not** clear the service-path 429s. Service 429s are real gateway refusals (`Failed to drain Session` / `AI.Error.QuotaExceeded`), not a CLI parse error.

**Conclusion:** the quota is enforced by OpenCode’s hosted free gateway (HTTP 429 `FreeUsageLimitError`), keyed off anonymous network/client identity rather than a signed-in account. Local sqlite has no account. A fresh data dir sometimes helps and sometimes does not. The background service identity currently exhausts DeepSeek/MiMo while a new `--standalone` server on the same VM still gets answers. Shared AWS NAT makes the anonymous bucket much smaller and noisier than a MacBook’s private IP. Per-model rotation still finds some free models (Flint in the repeats).

## `lib.sh` / lib9 rotation (`6f064f30`)

There is no file named `lib9`. Current `grok/lib.sh` on `origin/scratch/grok-mac-lib` (`6f064f304dba0d7ff258ba7510534ca08c6b9c40`, sha256 `284916b754c34089d0d1400948c77bcd3f50d6d73cb4f9f108057e6fb11585f0`):

1. Defaults `M=opencode/deepseek-v4.1-flash-free`
2. `prep_oc` prefers a `deepseek`+`free` id from `opencode models`, else any `free` id
3. Writes `~/.config/opencode/opencode.json` with that model
4. Rotates: try `$M`, then every other `*free*` id
5. Probe: `perl alarm 90` + `opencode run "Reply with the word pong only"` (**no `--model`, no `--standalone`**)
6. Success = last 3 lines match `pong`
7. If none answer: `HARNESS FAIL no free OpenCode model answers (quota); VOID, not a card failure`
8. `win()` **strips `--model` and `--auto`** from OpenCode commands

Because the pong probe uses the background service, `prep_oc` can VOID a job while a `--standalone` live TUI on the same VM would still get `pong` from DeepSeek. Rotation still helps when some `*free*` models remain open on the service path (Flint in this run). Earlier today, `scratch/grok-mac-g127rerun` saw DeepSeek fail and rotated to MiMo; `scratch/grok-mac-ocprobe2` at 09:36 UTC still got DeepSeek `pong`.

## Daily live-row capacity

OpenCode publishes no free-tier number. Observed here: anonymous 429s after a handful of short pongs on the default models, with other free models still answering.

A live Tiles row is a chart prompt plus tool calls, typically several model turns, not one `pong`. At 1–2 short messages per row, this VM can still complete **some** live rows while rotation finds an open free model, but capacity is **unstable**: shared AWS NAT, per-model 429s, and the background-service probe can drop the default DeepSeek path after a few requests. A realistic planning range on this egress is **low tens of short live rows per UTC day**, and **near zero** when the shared pool is already spent. A MacBook with a private IP keeps a separate anonymous bucket, which is why the same free models run there.

**A signed-in OpenCode/Zen account, OpenCode Go, or a provider API key is the only reliable fix.** Anonymous free models are quota’d by the hosted gateway; this VM cannot mint a private egress IP, and a fresh data dir does not consistently bypass the 429. This investigation did not sign in or add a key.

## Log index

Raw outputs live next to this report under `grok-oc-quota-diag/`.
