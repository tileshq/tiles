// Tiles for Pi (ADR-004): registers the tiles_chart tool and the /theme
// command, draws each card with pi-tui's Image component (kitty graphics or
// iTerm2 images) from the saved file, and adds the session instruction that
// makes the model choose the tile. Where `tiles run` gives the wrapper the
// drawing (TILES_DRAW=block: Warp, WezTerm, VS Code, Rex, herdr, sixel), the
// result shows nothing: the model copies the block into its reply and the
// card is drawn there, outside Pi's tool-result panel.
//
// Pi 1.0 API, from @earendil-works/pi-coding-agent 1.0.0:
// - docs/extensions.md: a default-exported factory receiving ExtensionAPI.
// - dist/core/extensions/types.d.ts: registerTool(ToolDefinition) with
//   execute(), renderCall() and renderResult(); before_agent_start exposes
//   systemPromptOptions.sections. A tool's renderShell is typed there and
//   is not in 1.0.0's docs/extensions.md; ADR-083 says how it was read.
// - docs/extensions.md: a result's `content` is model-facing and its
//   `details` are for rendering. Image content would be drawn below the row
//   (dist/modes/interactive/components/tool-execution.js) but also sent to the
//   model provider, so the card travels in `details` as its file path and
//   renderResult draws it with pi-tui's Image, which the extension loader
//   aliases for every extension (dist/core/extensions/loader.js).
// - @earendil-works/pi-tui 1.0.0, dist/components/image.js and
//   dist/terminal-image.js: Image keeps its options object by reference and
//   reads maxWidthCells and maxHeightCells on each render it has no lines
//   for; its lines are cached by width alone, until invalidate(), which keeps
//   the image id; with no maxHeightCells it bounds the height by its width;
//   it keeps the picture's shape and returns one line per row (ADR-083). In
//   kitty the first line holds the picture and its size in cells; in iTerm2
//   the last one does, after a cursor-up, and names only its columns.
// - @earendil-works/pi-coding-agent 1.7.0, read for the tool row only: the
//   render context's outputPad is the panel's side padding, which a tool that
//   draws its own row applies itself, and its lastComponent is what the
//   renderer returned last for the row, since every update of the row calls
//   the renderers again (ADR-083).
// - @earendil-works/pi-tui 1.7.0, dist/utils.js and dist/index.js:
//   visibleWidth(text) is the columns pi-tui gives text, per grapheme: none
//   for a mark, two for an emoji or an East Asian wide character, one for
//   any other. Pi 1.0.0's was not read, so a pi-tui without it is met with
//   the older count, which is never narrower than pi-tui's.
//
// - dist/core/extensions/types.d.ts: registerCommand(name, { description,
//   handler(args, ctx) }) adds a `/` command; ctx.ui.notify() shows a
//   message. Pi 1.0 has no `/theme` of its own (dist/core/slash-commands.js),
//   so the extension's `/theme` runs `tiles theme [name]` (ADR-021).
//
// - dist/core/extensions/types.d.ts: execute()'s fifth argument is the
//   extension context, whose ui.select() asks the user and whose hasUI says
//   whether anyone can answer (none in print and JSON modes); session_start
//   fires for a new, resumed or forked session. Pi has no tool
//   approvals of its own, so the extension asks before a call that fetches
//   rows from Omni (ADR-028) or reaches the warehouse (ADR-034), the way
//   the other harnesses' tool approval does.
//
// The chart logic stays in the tiles binary: execute() runs `tiles card -`
// with the intent on stdin. tool.json, written next to this file by
// `tiles install pi` and into the run's add-ons (TILES_ADDONS) by `tiles run
// pi`, holds the schema, description and instruction that binary generates,
// so the three cannot drift apart. While
// the warehouse is configured it also lists the lookup tools, which run
// `tiles warehouse models` and `tiles warehouse columns` with no shell.
//
// A build that has the pane lists its tools there too (ADR-213), with the
// command that answers them. A pane outlives a call, and Pi has no MCP server
// to hold it, so the extension keeps that one command running while Pi runs,
// as other harnesses keep their server, sends it each call on a line and
// reads the answer on one. A new session tells it so, and opens and reads
// only what it opens itself, in the split the pane before it had. This file
// names none of those tools: tool.json does.

import { spawn } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import * as tui from "@earendil-works/pi-tui";
import { Box, Image } from "@earendil-works/pi-tui";

/** The child process `spawn` gives; scripts/check-network-owners.py takes
 * child_process imported by plain names only. */
type ChildProcess = ReturnType<typeof spawn>;

/** What `tiles run` or `tiles install` writes beside this file. */
export interface ToolSpec {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  instructions: string;
  tiles: string;
  env: Record<string, string>;
  /** The configured sources' lookup tools. */
  tools?: LookupSpec[];
  /** The pane's tools, in a build that has the pane (ADR-213). */
  pane?: PaneSpec;
}

/** The pane's tools and the `tiles` arguments that answer them, as `tiles`
 * describes them in tool.json. */
export interface PaneSpec {
  command: string[];
  tools: PaneToolSpec[];
}

/** A tool of the pane: Pi's name for it, the name `tiles` knows it by, and
 * whether it only reads. */
export interface PaneToolSpec {
  name: string;
  tool: string;
  label: string;
  description: string;
  inputSchema: Record<string, unknown>;
  readOnly?: boolean;
}

/** A source's lookup tool, as `tiles` describes it in tool.json. */
export interface LookupSpec {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}

/** The choices before a call that fetches rows from Omni (ADR-028). */
export const OMNI_CHOICES = ["Allow", "Allow for this session", "Decline"];

/** Whether `value` is a JSON object: not null and not a list. */
function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** A call, or one card under `row` or `rows`, as the server reads it:
 * sent as exactly one `intent` key holding an object, it is that object, as
 * tiles_intent::unnest lifts it (ADR-045); anything else is read as sent.
 * `fixtures/intent/unnest.json` holds the two to one list. */
export function unnest(value: unknown): unknown {
  if (!isObject(value)) return value;
  const keys = Object.keys(value);
  return keys.length === 1 && keys[0] === "intent" && isObject(value.intent) ? value.intent : value;
}

/** A call's cards in call order, each as the server reads it: the top
 * card, the cards beside it under `row` and those under `rows`. */
function cardsOf(params: unknown): unknown[] {
  const p = (unnest(params) ?? {}) as { row?: unknown; rows?: unknown };
  const cards: unknown[] = [p];
  if (Array.isArray(p.row)) cards.push(...p.row.map(unnest));
  if (Array.isArray(p.rows)) p.rows.forEach((r) => Array.isArray(r) && cards.push(...r.map(unnest)));
  return cards;
}

/** The Omni topics a call's cards fetch rows from, each once, in call order. */
export function omniTopics(params: unknown): string[] {
  const topics: string[] = [];
  for (const card of cardsOf(params)) {
    const omni = (card as { data?: { omni?: unknown } } | null)?.data?.omni;
    if (omni === null || typeof omni !== "object") continue;
    const topic = (omni as { topic?: unknown }).topic;
    const name = typeof topic === "string" ? clean(topic).slice(0, 60) : "Omni";
    if (!topics.includes(name)) topics.push(name);
  }
  return topics;
}

/** The dbt builds a call's warehouse queries read, each once, in call
 * order: the `target` of each card's `data.warehouse`, or "tables named in
 * full" for a query with none. */
export function warehouseTargets(params: unknown): string[] {
  const targets: string[] = [];
  for (const card of cardsOf(params)) {
    const warehouse = (card as { data?: { warehouse?: unknown } } | null)?.data?.warehouse;
    if (warehouse === null || typeof warehouse !== "object") continue;
    const target = (warehouse as { target?: unknown }).target;
    const name = typeof target === "string" ? `${clean(target).slice(0, 40)} build` : "tables named in full";
    if (!targets.includes(name)) targets.push(name);
  }
  return targets;
}

/** What the warehouse question names: what Tiles wants to do, the same
 * as a noun for a refusal, and the refusal when no one can answer. */
interface WarehouseAsk {
  wants: string;
  declined: string;
  unasked: string;
}

/** Asks the user before a call that reaches the warehouse, unless they
 * allowed it for this session or `tiles run --allow-warehouse` did. Returns
 * null when the call may go ahead, or the refusal the model reads. */
async function askWarehouse(
  ask: WarehouseAsk,
  ctx: AskContext | undefined,
  session: { allowed: boolean },
  env: Record<string, string | undefined>,
  signal?: AbortSignal,
): Promise<string | null> {
  if (session.allowed || env.TILES_ALLOW_WAREHOUSE === "1") return null;
  if (!ctx?.hasUI || typeof ctx.ui?.select !== "function") return ask.unasked;
  const pick = await ctx.ui.select(`Tiles wants to ${ask.wants}`, OMNI_CHOICES, { signal });
  if (pick === OMNI_CHOICES[1]) session.allowed = true;
  if (pick === OMNI_CHOICES[0] || pick === OMNI_CHOICES[1]) return null;
  return `The user declined ${ask.declined}. Do not try again; ask them how they want to go on.`;
}

/** Asks the user before a call that runs a warehouse query, as
 * askWarehouse does; a call with no warehouse query asks nothing. */
export async function approveWarehouse(
  params: unknown,
  ctx: AskContext | undefined,
  session: { allowed: boolean },
  env: Record<string, string | undefined>,
  signal?: AbortSignal,
): Promise<string | null> {
  const targets = warehouseTargets(params);
  if (targets.length === 0) return null;
  const ask = {
    wants: `run a warehouse query (${targets.join(", ")}) to draw a chart`,
    declined: `running the warehouse query (${targets.join(", ")})`,
    unasked:
      "Tiles asks before it runs a warehouse query, and this Pi session has no one to ask. Draw the chart from rows you already have, or tell the user to run Pi interactively or start it with tiles run --allow-warehouse pi.",
  };
  return askWarehouse(ask, ctx, session, env, signal);
}

/** The warehouse lookup tools the extension runs. */
export const MODELS_TOOL = "tiles_warehouse_models";
export const COLUMNS_TOOL = "tiles_warehouse_columns";

/** The `tiles` arguments a lookup tool call runs and what it reads, in
 * words for the question; or the refusal, worded as the MCP server words
 * it, for arguments the tool does not take. */
export function warehouseLookup(name: string, params: unknown): { args: string[]; reads: string } | { error: string } {
  const p = (params ?? {}) as Record<string, unknown>;
  for (const key of ["target", "match", "model", "table"]) {
    if (p[key] !== undefined && p[key] !== null && typeof p[key] !== "string") return { error: `${key} must be text` };
  }
  const text = (key: string) => (typeof p[key] === "string" ? (p[key] as string) : undefined);
  const shown = (s: string) => clean(s).slice(0, 60);
  const target = text("target");
  if (name === MODELS_TOOL) {
    if (target === undefined) {
      return { error: "target is missing: name the dbt build, prod, dev or mr:<iid>; if the user has not said which, ask them" };
    }
    const match = text("match");
    return {
      args: ["warehouse", "models", "--target", target, ...(match ? [match] : [])],
      reads: `the dbt models of the ${shown(target)} build`,
    };
  }
  if (name === COLUMNS_TOOL) {
    const model = text("model");
    const table = text("table");
    if (model !== undefined && table === undefined && !model.includes(".")) {
      if (target === undefined) {
        return {
          error: "target is missing: a dbt model is read from one build, prod, dev or mr:<iid>; if the user has not said which, ask them",
        };
      }
      return {
        args: ["warehouse", "columns", model, "--target", target],
        reads: `the columns of ${shown(model)} (${shown(target)} build) from BigQuery`,
      };
    }
    if (model === undefined && table !== undefined) {
      if (target !== undefined) return { error: "target goes with model, not with a table named in full" };
      return { args: ["warehouse", "columns", table], reads: `the columns of ${shown(table)} from BigQuery` };
    }
    return { error: "pass model (a dbt model name) with target, or table (project.dataset.table)" };
  }
  return { error: `Tiles has no tool ${shown(name)}` };
}

/** Asks the user before a lookup tool call, as askWarehouse does. */
export function approveLookup(
  reads: string,
  ctx: AskContext | undefined,
  session: { allowed: boolean },
  env: Record<string, string | undefined>,
  signal?: AbortSignal,
): Promise<string | null> {
  const ask = {
    wants: `read ${reads}`,
    declined: `reading ${reads}`,
    unasked:
      "Tiles asks before it reads the warehouse, and this Pi session has no one to ask. Tell the user to run Pi interactively or start it with tiles run --allow-warehouse pi.",
  };
  return askWarehouse(ask, ctx, session, env, signal);
}

/** The part of Pi's extension context the Omni question needs. */
export interface AskContext {
  hasUI?: boolean;
  ui?: { select?: (title: string, options: string[], opts?: { signal?: AbortSignal }) => Promise<string | undefined> };
}

/** Asks the user before a call that fetches rows from Omni, unless they
 * allowed it for this session or `tiles run --allow-omni` did. Returns null
 * when the call may go ahead, or the refusal the model reads. */
export async function approveOmni(
  params: unknown,
  ctx: AskContext | undefined,
  session: { allowed: boolean },
  env: Record<string, string | undefined>,
  signal?: AbortSignal,
): Promise<string | null> {
  const topics = omniTopics(params);
  if (topics.length === 0 || session.allowed || env.TILES_ALLOW_OMNI === "1") return null;
  if (!ctx?.hasUI || typeof ctx.ui?.select !== "function") {
    return "Tiles asks before it fetches rows from Omni, and this Pi session has no one to ask. Draw the chart from rows you already have, or tell the user to run Pi interactively or start it with tiles run --allow-omni pi.";
  }
  const pick = await ctx.ui.select(`Tiles wants to fetch rows from Omni (${topics.join(", ")}) to draw a chart`, OMNI_CHOICES, { signal });
  if (pick === OMNI_CHOICES[1]) session.allowed = true;
  if (pick === OMNI_CHOICES[0] || pick === OMNI_CHOICES[1]) return null;
  return `The user declined fetching rows from Omni (${topics.join(", ")}). Do not try again; ask them how they want to go on.`;
}

/** What `tiles card -` prints on success. */
export interface Card {
  ok: true;
  card: string;
  png: string;
  title: string;
  form: string;
  cols: number;
  rows: number;
  text: string;
}

export type CardOutcome = Card | { ok: false; error: string };

/** Most bytes read from `tiles card`. */
export const MAX_OUTPUT = 4 * 1024 * 1024;

/** Largest card file drawn; a real card is a small fraction of this. */
export const MAX_PNG = 16 * 1024 * 1024;

/** Whether `path` names a card Tiles saved: an absolute `.../cards/<id>.png`. */
export function isCardPath(path: string): boolean {
  return /^\/.*\/cards\/[0-9a-f]{6}\.png$/.test(path) && !path.includes("\u0000");
}

/** The card file as base64, or null when it is not a card path, gone or too big. */
export function readCard(path: string): string | null {
  if (!isCardPath(path)) return null;
  try {
    if (statSync(path).size > MAX_PNG) return null;
    return readFileSync(path).toString("base64");
  } catch {
    return null;
  }
}

/** What tells one version of a card file from another without reading it:
 * its file, size and times; null where readCard would give null. */
function stamp(path: string): string | null {
  if (!isCardPath(path)) return null;
  try {
    const s = statSync(path);
    return s.size > MAX_PNG ? null : [s.dev, s.ino, s.size, s.mtimeMs, s.ctimeMs].join(":");
  } catch {
    return null;
  }
}

/** Whether a code point can change what a terminal shows or does, or hide
 * text from the reader: C0 and C1 controls, DEL, the line and paragraph
 * separators, and every format character (Unicode category Cf: bidi
 * controls, zero-width characters, the byte order mark, the soft hyphen and
 * the invisible tag characters), the list tiles_intent::text shares. */
export function unsafe(c: number): boolean {
  return (
    c < 0x20 ||
    (c >= 0x7f && c <= 0x9f) ||
    c === 0x2028 ||
    c === 0x2029 ||
    (c >= 0xe0000 && c <= 0xe007f) ||
    /\p{Cf}/u.test(String.fromCodePoint(c))
  );
}

/** Text safe to show: every unsafe character removed. */
export function clean(text: string): string {
  return Array.from(text)
    .filter((ch) => !unsafe(ch.codePointAt(0) ?? 0))
    .join("");
}

export function loadSpec(url: URL): ToolSpec {
  return JSON.parse(readFileSync(url, "utf8")) as ToolSpec;
}

/** Why `tiles` did not start, in words, without the path Node's own message
 * names: the model is sent this, and the path holds the account's name. */
export function why(e: Error): string {
  const code = (e as NodeJS.ErrnoException).code ?? e.name;
  if (code === "ABORT_ERR") return "The operation was aborted";
  const words = code === "ENOENT" ? "not found" : code === "EACCES" ? "no permission to run it" : "";
  return clean(words ? `${words} (${code})` : code);
}

/** Runs `tiles card -` with the intent on stdin. */
export function runTiles(spec: ToolSpec, intent: unknown, signal?: AbortSignal): Promise<CardOutcome> {
  return new Promise((resolve) => {
    const child = spawn(spec.tiles, ["card", "-"], {
      env: { ...process.env, ...spec.env },
      stdio: ["pipe", "pipe", "pipe"],
      signal,
    });
    const chunks: Buffer[] = [];
    let size = 0;
    child.stdout.on("data", (chunk: Buffer) => {
      size += chunk.length;
      if (size <= MAX_OUTPUT) chunks.push(chunk);
    });
    child.stderr.resume();
    child.on("error", (e) => resolve({ ok: false, error: `cannot run tiles: ${why(e)}` }));
    child.on("close", () => {
      try {
        const parsed = JSON.parse(Buffer.concat(chunks).toString("utf8")) as CardOutcome;
        resolve(parsed.ok === true || parsed.ok === false ? parsed : { ok: false, error: "tiles gave no answer" });
      } catch {
        resolve({ ok: false, error: "tiles gave no answer" });
      }
    });
    child.stdin.on("error", () => {});
    child.stdin.end(JSON.stringify(intent));
  });
}

/** Runs `tiles <args>`, with no shell, and gives what it printed, or its
 * refusal. */
export function runCommand(spec: ToolSpec, args: string[], signal?: AbortSignal): Promise<{ ok: boolean; text: string }> {
  return new Promise((resolve) => {
    const child = spawn(spec.tiles, args, {
      env: { ...process.env, ...spec.env },
      stdio: ["ignore", "pipe", "pipe"],
      signal,
    });
    const read = (stream: NodeJS.ReadableStream) => {
      const chunks: Buffer[] = [];
      let size = 0;
      stream.on("data", (chunk: Buffer) => {
        size += chunk.length;
        if (size <= MAX_OUTPUT) chunks.push(chunk);
      });
      return () => Buffer.concat(chunks).toString("utf8");
    };
    const out = read(child.stdout);
    const err = read(child.stderr);
    const lines = (text: string) => text.trim().split("\n").map(clean).join("\n");
    child.on("error", (e) => resolve({ ok: false, text: `cannot run tiles: ${why(e)}` }));
    child.on("close", (code) =>
      resolve(code === 0 ? { ok: true, text: lines(out()) } : { ok: false, text: lines(err()) || "tiles gave no answer" }),
    );
  });
}

/** Most cards a session's pane may be opened on: the last it drew. */
export const MAX_DREW = 1000;

/** Notes in `drew` that the session's chart tool drew `card` by `call`,
 * newest last, and keeps the last MAX_DREW. */
export function noteDrawn(drew: Map<string, unknown>, card: string, call: unknown) {
  drew.delete(card);
  drew.set(card, call);
  if (drew.size > MAX_DREW) drew.delete(drew.keys().next().value as string);
}

/** What the session's pane command answers a call with, or why it did not. */
export type PaneAnswer = { ok: boolean; text: string };

/** The line that tells the command Pi began another session. */
export const NEW_SESSION = { session: "new" };

/** Pi's side of the pane (ADR-213): `tiles <command>`, started at the first
 * call and kept running, since the pane it opens is read by the calls after,
 * and its split is the one the next session's first card takes. Each call
 * goes to it as one line, `{n, tool, arguments, drew}`, where `drew` names
 * the cards this session's chart tool drew, the only ones a pane opens; its
 * answer is the line `{n, text, isError}` with the same `n`. A command that
 * ends is started again by the next call. It holds Pi open only while a call
 * waits for its answer, and ends when Pi does; the pane, which is the
 * user's, stays. */
export function paneSession(spec: ToolSpec, command: string[]) {
  let line: { child: ChildProcess; waiting: Map<number, (answer: PaneAnswer) => void> } | null = null;
  let n = 0;
  // Whether the command has had a call since it was last told of a session.
  let called = false;
  /** Holds Pi's event loop while an answer is awaited, and lets it go after. */
  const hold = (child: ChildProcess, on: boolean) => {
    for (const handle of [child, child.stdin, child.stdout] as Array<{ ref?: () => void; unref?: () => void } | null>) {
      if (on) handle?.ref?.();
      else handle?.unref?.();
    }
  };
  const start = () => {
    const child = spawn(spec.tiles, command, { env: { ...process.env, ...spec.env }, stdio: ["pipe", "pipe", "ignore"] });
    const waiting = new Map<number, (answer: PaneAnswer) => void>();
    const mine = { child, waiting };
    const over = (text: string) => {
      if (line === mine) line = null;
      for (const done of waiting.values()) done({ ok: false, text });
      waiting.clear();
    };
    let heard = "";
    child.stdout!.setEncoding("utf8");
    child.stdout!.on("data", (chunk: string) => {
      heard += chunk;
      for (let end = heard.indexOf("\n"); end >= 0; end = heard.indexOf("\n")) {
        const said = heard.slice(0, end);
        heard = heard.slice(end + 1);
        try {
          const answer = JSON.parse(said) as { n?: unknown; text?: unknown; isError?: unknown };
          const done = typeof answer.n === "number" ? waiting.get(answer.n) : undefined;
          if (done === undefined || typeof answer.text !== "string") continue;
          waiting.delete(answer.n as number);
          done({ ok: answer.isError !== true, text: answer.text });
        } catch {
          // A line that is no answer is no one's.
        }
      }
      if (heard.length > MAX_OUTPUT) heard = "";
    });
    child.on("error", (e) => over(`cannot run tiles: ${why(e)}`));
    child.on("close", () => over("tiles gave no answer"));
    child.stdin!.on("error", () => {});
    line = mine;
    return mine;
  };
  return {
    /** Calls `tool` with `args`; never throws. */
    call(tool: string, args: unknown, drew: string[], signal?: AbortSignal): Promise<PaneAnswer> {
      return new Promise((resolve) => {
        if (signal?.aborted) return resolve({ ok: false, text: "The operation was aborted" });
        const { child, waiting } = line ?? start();
        n += 1;
        const mine = n;
        const done = (answer: PaneAnswer) => {
          signal?.removeEventListener("abort", aborted);
          if (waiting.size === 0) hold(child, false);
          resolve({ ok: answer.ok, text: answer.text.split("\n").map(clean).join("\n") });
        };
        // The pane a stopped call was opening may still open; the next call
        // reads it.
        const aborted = () => {
          waiting.delete(mine);
          done({ ok: false, text: "The operation was aborted" });
        };
        signal?.addEventListener("abort", aborted, { once: true });
        waiting.set(mine, done);
        hold(child, true);
        called = true;
        child.stdin!.write(`${JSON.stringify({ n: mine, tool, arguments: args ?? {}, drew })}\n`);
      });
    },
    /** Tells a running command that another session began: from then on it
     * reads no pane and tells nothing picked before, until this session
     * opens one. A command not running is not started for it, and one told
     * already, with no call since, is not told again. */
    newSession() {
      if (!called) return;
      called = false;
      line?.child.stdin!.write(`${JSON.stringify(NEW_SESSION)}\n`);
    },
    /** Ends a running command, which ends when its input does. */
    end() {
      line?.child.stdin!.end();
    },
  };
}

/** Where this Pi process keeps its one pane command. */
const KEPT = Symbol.for("tiles.pi.paneSession");

/** The pane command of this Pi process (ADR-213). Pi runs this file again,
 * as a module it has not loaded, for each new, resumed or forked session,
 * so a command kept by one run of it would be lost to the next, whose first
 * card would open a second split. It is kept on the process instead, under
 * the `tiles`, the arguments and the variables that start it: the run after
 * takes the one running, told that a session began, and one listed
 * otherwise ends the one before it. */
export function keptPaneSession(spec: ToolSpec, command: string[]): ReturnType<typeof paneSession> {
  const key = JSON.stringify([spec.tiles, command, spec.env]);
  const holder = globalThis as { [KEPT]?: { key: string; pane: ReturnType<typeof paneSession> } };
  const kept = holder[KEPT];
  if (kept?.key === key) {
    kept.pane.newSession();
    return kept.pane;
  }
  kept?.pane.end();
  const pane = paneSession(spec, command);
  holder[KEPT] = { key, pane };
  return pane;
}

/** Runs `tiles theme`, or `tiles theme <name>` when `name` is not blank,
 * and gives what it printed: the list or the confirmation, or its refusal. */
export function runTheme(spec: ToolSpec, name: string): Promise<{ ok: boolean; text: string }> {
  const theme = name.trim();
  return runCommand(spec, theme ? ["theme", theme] : ["theme"]);
}

/** The Pi tool result of a lookup: what `tiles` printed, or its refusal. */
export function lookupResult(outcome: { ok: boolean; text: string }) {
  return { content: [{ type: "text" as const, text: outcome.text }], details: undefined, isError: !outcome.ok };
}

/** The Pi tool result for an outcome: the text the model reads, and the
 * card's file in `details` for renderResult. No image goes in `content`. */
export function toolResult(outcome: CardOutcome) {
  if (!outcome.ok) {
    return { content: [{ type: "text" as const, text: clean(outcome.error) }], details: undefined, isError: true };
  }
  return {
    content: [{ type: "text" as const, text: outcome.text }],
    details: { card: outcome.card, png: outcome.png, title: outcome.title, cols: outcome.cols },
    isError: false,
  };
}

/** Rows a card leaves in the window for Pi's editor and footer, the call's
 * panel and the reply's first lines, as tiles-mcp's card::REPLY_ROWS. */
const REPLY_ROWS = 10;

/** The narrowest card Tiles lays out, in columns: the floor of tiles-mcp's
 * CARD_COLS. */
const MIN_COLS = 30;

/** The most rows a card takes in a window of `window` rows (ADR-083): the
 * window less REPLY_ROWS, or half of a short one, as tiles-mcp's
 * Look::card_rows; null when the height is not a whole number of 1 or more. */
function share(window: unknown): number | null {
  if (!Number.isInteger(window) || (window as number) < 1) return null;
  return Math.max((window as number) - REPLY_ROWS, Math.floor((window as number) / 2), 1);
}

/** The columns Pi sent a picture at, read from its drawn lines: `c=` in
 * kitty's controls on the first, or `width=` in iTerm2's parameters on the
 * last, past its cursor-up. Null for anything but a whole number from 1 to
 * 255. */
function sent(lines: string[]): { cols: number; iterm: boolean } | null {
  const kitty = /^\u001b_G([^;]*);/.exec(lines[0] ?? "");
  const iterm = /^(?:\u001b\[\d+A)?\u001b\]1337;File=([^:]*):/.exec(lines.at(-1) ?? "");
  const [key, fields] = kitty ? ["c=", kitty[1].split(",")] : ["width=", iterm ? iterm[1].split(";") : []];
  const value = fields.find((f) => f.startsWith(key))?.slice(key.length) ?? "";
  const cols = /^[1-9]\d{0,2}$/.test(value) ? Number(value) : 0;
  return cols >= 1 && cols <= 255 ? { cols, iterm: kitty === null } : null;
}

/** Whether Pi drew this row with a picture, kitty's or iTerm2's, by how the
 * row starts, as `sent` reads it: iTerm2's row holds the picture's whole
 * base64, which a search of the row would read on every frame. */
export function isImageRow(row: string): boolean {
  return /^(?:\u001b\[\d+A)?\u001b(?:_G|\]1337;File=)/.test(row);
}

/** A saved card as pi-tui's Image, no taller than the window's share, read on
 * each render (ADR-083). Pi answers first with no cap: a card that fits is
 * Pi's own, and the cap never raises Pi's bound. A card the cap draws under
 * MIN_COLS wide is `short`'s text instead. A resize changes the options of
 * the one Image, so Pi keeps its one picture. `inset` columns of the pane are
 * left, as Pi's panel leaves where this stands outside it. `drew` names what
 * it was made from, so a redraw of the same card can keep it. */
class CardImage extends Image {
  readonly drew: { key: string; theme: Theme };
  #options: { maxWidthCells: number; maxHeightCells?: number };
  #cols: number;
  #short: (width: number) => string[];
  #inset: number;
  /** At each width, Pi's own height, and the columns for the last cap it
   * took, until Pi's next invalidate(). */
  #fits = new Map<number, { rows: number; cap?: number; cols: number }>();

  constructor(
    drew: { key: string; theme: Theme },
    data: string,
    fallbackColor: (s: string) => string,
    cols: number,
    short: (width: number) => string[],
    inset: number,
  ) {
    const options = { maxWidthCells: cols };
    super(data, "image/png", { fallbackColor }, options);
    this.drew = drew;
    this.#options = options;
    this.#cols = cols;
    this.#short = short;
    this.#inset = inset;
  }

  invalidate(): void {
    this.#fits.clear();
    super.invalidate();
  }

  render(pane: number): string[] {
    const width = Math.max(1, pane - this.#inset);
    const rows = this.#rows(width);
    if (this.#inset === 0 || rows.length === 0 || isImageRow(rows[0]) || isImageRow(rows.at(-1)!)) return rows;
    // Text outside the panel starts at the padding Pi's panel has; the
    // picture cannot move, since the crop in Pi 1.0.0's fullscreen walk needs
    // its other rows empty (ADR-083, and there for 1.7.0).
    const lead = " ".repeat(Math.min(this.#inset / 2, Math.max(0, pane - width)));
    return rows.map((row) => lead + row);
  }

  /** The rows at `width` columns: the picture's, or the text's. */
  #rows(width: number): string[] {
    const most = share(process.stdout.rows);
    if (most === null) return this.#draw(width, this.#cols);
    let fit = this.#fits.get(width);
    if (fit === undefined) {
      fit = { rows: this.#draw(width, this.#cols).length, cols: this.#cols };
      this.#fits.set(width, fit);
    }
    if (fit.rows <= most) return this.#draw(width, this.#cols);
    if (fit.cap !== most) {
      fit.cols = this.#capped(width, most);
      fit.cap = most;
    }
    return fit.cols === 0 ? this.#short(width) : this.#draw(width, fit.cols, most);
  }

  /** The width to ask for under the cap `most`: the card's own, or in iTerm2,
   * which takes the height from the columns, the whole columns that fit the
   * cap; 0 when the picture is under MIN_COLS. */
  #capped(width: number, most: number): number {
    const lines = this.#draw(width, this.#cols, most);
    const pi = lines.length > most ? null : sent(lines);
    if (pi === null) return this.#cols;
    const over = pi.iterm && this.#draw(width, pi.cols, most + 1).length > most;
    const cols = over ? pi.cols - 1 : pi.cols;
    if (cols < MIN_COLS) return 0;
    return pi.iterm ? cols : this.#cols;
  }

  /** Pi's lines at this width, with this cap on the height. */
  #draw(width: number, cols: number, cap?: number): string[] {
    if (this.#options.maxWidthCells !== cols || this.#options.maxHeightCells !== cap) {
      this.#options.maxWidthCells = cols;
      if (cap === undefined) delete this.#options.maxHeightCells;
      else this.#options.maxHeightCells = cap;
      super.invalidate();
    }
    return super.render(width);
  }
}

/** What the text in place of a card says under its title. */
const TOO_SHORT = "Window too short for this card.";

/** `text` cleaned and cut to `width` columns as `fit` cuts it, ending in an
 * ellipsis where it is cut and the width is at least three columns. The
 * ellipsis follows the last character shown, past any space before it, and
 * comes before the theme's codes that close the cut text's style. */
function elided(text: string, width: number): string {
  const cut = fit(text, width);
  if (width < 3 || cut === fit(text, Infinity)) return cut;
  const shown = fit(text, width - columns("\u2026"));
  const tail = /(?:\s|\u001b\[[0-9;:]*m)*$/.exec(shown)?.[0] ?? "";
  return `${shown.slice(0, shown.length - tail.length)}\u2026${tail.replace(/\s/g, "")}`;
}

/** The text in place of a card the window is too short for, within `width`
 * columns: its title, and under it why, left out when it does not fit whole. */
export function tooShort(title: string, theme: Theme, width: number): string[] {
  const rows = [theme.fg("toolOutput", elided(title, Math.max(0, width)))];
  if (TOO_SHORT.length <= width) rows.push(theme.fg("dim", TOO_SHORT));
  return rows;
}

/** The SGR codes a Pi theme wraps text in. */
const SGR = /(\u001b\[[0-9;:]*m)/;

const graphemes = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/** The columns pi-tui gives `text`, by its own visibleWidth. A pi-tui without
 * it gets the older count: one column for ASCII and the middle dot Tiles puts
 * between a call's title and its form, two for any other character, never
 * fewer than pi-tui gives. */
function columns(text: string): number {
  const visibleWidth = (tui as { visibleWidth?: unknown }).visibleWidth;
  if (typeof visibleWidth === "function") return visibleWidth(text);
  let n = 0;
  for (const ch of text) {
    const code = ch.codePointAt(0) ?? 0;
    n += code < 0x7f || code === 0xb7 ? 1 : 2;
  }
  return n;
}

/** `text` cut to `width` columns, a whole grapheme at a time and where pi-tui
 * would cut it, so an accented title loses no column. The theme's SGR codes
 * are kept, even past the cut, so every style still closes; any other unsafe
 * character is dropped. */
export function fit(text: string, width: number): string {
  let out = "";
  let used = 0;
  text.split(SGR).forEach((part, i) => {
    if (i % 2 === 1) {
      out += part;
      return;
    }
    for (const { segment } of graphemes.segment(clean(part))) {
      const w = columns(segment);
      if (used + w > width) {
        used = width;
        break;
      }
      out += segment;
      used += w;
    }
  });
  return out;
}

/** Whether pi-tui draws pictures in this terminal. A pi-tui that does not
 * export getCapabilities cannot say, so the card stays Pi's Image there. */
function piDrawsPictures(): boolean {
  const capabilities = (tui as { getCapabilities?: () => { images?: unknown } }).getCapabilities;
  return typeof capabilities !== "function" || Boolean(capabilities().images);
}

/** A one-line pi-tui component: render(width) returns the lines, cut with
 * an ellipsis as the text in place of a card is. The caller cleans the
 * untrusted parts before the theme styles them. */
export function line(text: string) {
  return {
    render: (width: number) => [elided(text, Math.max(0, width))],
    invalidate: () => {},
  };
}

type Component = { render: (width: number) => string[]; invalidate: () => void };

/** Components one under another. */
export function stack(parts: Component[]): Component {
  return {
    render: (width: number) => parts.flatMap((p) => p.render(width)),
    invalidate: () => parts.forEach((p) => p.invalidate()),
  };
}

type Theme = { fg: (role: string, text: string) => string; bold: (text: string) => string; bg?: (role: string, text: string) => string };

/** The part of Pi's render context the panel needs: what the call and the
 * result renderer of one row share, and how the call stands. */
interface RenderContext {
  state?: { tilesPanel?: Box };
  isPartial?: boolean;
  isError?: boolean;
  outputPad?: unknown;
  /** What this renderer returned last for the row, from Pi 1.7.0 on. */
  lastComponent?: unknown;
}

/** The columns Pi's panel takes on each side: the user's `outputPad` where
 * Pi gives it (1.7.0), else one, as in 1.0.0. */
function padOf(context: RenderContext | undefined): number {
  const pad = context?.outputPad;
  return Number.isInteger(pad) && (pad as number) >= 0 && (pad as number) <= 40 ? (pad as number) : 1;
}

/** The panel Pi's default shell draws a tool's row in, for a tool that draws
 * its own, or null where Pi gives no background or shared state, or its theme
 * has no such background: the panel draws later, past Pi's own fallback. */
function panel(theme: Theme, context: RenderContext | undefined): Box | null {
  const bg = theme.bg?.bind(theme);
  if (bg === undefined || !context?.state) return null;
  const role = context.isPartial ? "toolPendingBg" : context.isError ? "toolErrorBg" : "toolSuccessBg";
  try {
    bg(role, "");
  } catch {
    return null;
  }
  return new Box(padOf(context), 1, (text: string) => bg(role, text));
}

/** Whether this copy should stand down: under `tiles run pi` the launch loads
 * its own copy from TILES_ADDONS, so an installed one does nothing. */
export function standsDown(env: Record<string, string | undefined>, here: string): boolean {
  return env.TILES_RUN === "1" && typeof env.TILES_ADDONS === "string" && !here.startsWith(env.TILES_ADDONS);
}

/** The tool.json this copy reads, or null when it registers nothing. An
 * installed copy reads the one beside it and stands down under `tiles run
 * pi`. The launch's copy has none beside it: `tiles run pi` keeps it at one
 * path that outlives the run, since Pi 1.7.0 hands a terminal restoring the
 * session the `-e` it started with and stops on a missing one. It reads the
 * run's tool.json from TILES_ADDONS, and outside a run does nothing, since an
 * installed copy registering the same tool would stop Pi too. */
export function specFile(env: Record<string, string | undefined>, here: string): string | null {
  const beside = join(here, "tool.json");
  if (existsSync(beside)) return standsDown(env, here) ? null : beside;
  if (env.TILES_RUN !== "1" || typeof env.TILES_ADDONS !== "string") return null;
  return join(env.TILES_ADDONS, "pi", "tool.json");
}

export default function tiles(pi: any, spec?: ToolSpec) {
  if (spec === undefined) {
    const file = specFile(process.env, fileURLToPath(new URL(".", import.meta.url)));
    if (file === null) return;
    spec = loadSpec(pathToFileURL(file));
  }
  const omni = { allowed: false };
  const warehouse = { allowed: false };
  // The cards this session's chart tool drew, each with its call: the ones a
  // pane may open, and what such a pane would fetch again (ADR-213).
  const drew = new Map<string, unknown>();
  // Pi 1.0.0's fullscreen walk crops a picture whose first rows have scrolled
  // off only where the rows under it are empty, and its tool panel pads each
  // row. 1.7.0's skips padded rows, and its regular mode crops nothing
  // (ADR-083). So where Pi draws the card the tool draws its own row: the
  // panel around the call and a refusal, and the picture under it with none.
  const ownShell = spec.env.TILES_DRAW === "image";
  // A Pi that ignored renderShell would draw its panel round ours. The render
  // context is the same in both shells, but Pi 1.0.0 reads the property just
  // before it calls the renderers, so a call counts as a self shell only when
  // a read came before it in the same turn of the event loop.
  let asked = false;
  let queued = false;
  const tool = {
    name: spec.name,
    label: "Tiles chart",
    description: spec.description,
    promptSnippet: `${spec.name}: draw a chart card inline in the terminal`,
    parameters: spec.inputSchema,
    async execute(_id: string, params: unknown, signal: AbortSignal | undefined, _update?: unknown, ctx?: AskContext) {
      const refused =
        (await approveOmni(params, ctx, omni, process.env, signal)) ??
        (await approveWarehouse(params, ctx, warehouse, process.env, signal));
      if (refused !== null) return toolResult({ ok: false, error: refused });
      const outcome = await runTiles(spec, params, signal);
      if (outcome.ok && typeof outcome.card === "string") noteDrawn(drew, outcome.card, params);
      return toolResult(outcome);
    },
    renderCall(args: { title?: unknown; form?: unknown }, theme: Theme, context?: RenderContext) {
      if (context?.state) delete context.state.tilesPanel;
      // Title first, the form after it, as a person would say it (ADR-116):
      // "tiles Signups dipped in W3 · column".
      const title = typeof args?.title === "string" ? clean(args.title) : "";
      const form = typeof args?.form === "string" ? clean(args.form) : "";
      const said = title && form ? `${title}${theme.fg("muted", ` \u00b7 ${form}`)}` : title || theme.fg("muted", form || "chart");
      const call = line(`${theme.fg("toolTitle", theme.bold("tiles "))}${said}`);
      const box = asked ? panel(theme, context) : null;
      asked = false;
      if (box === null) return call;
      box.addChild(call);
      context!.state!.tilesPanel = box;
      return box;
    },
    renderResult(
      result: { content?: Array<{ type: string; text?: string }>; details?: { png?: unknown; title?: unknown; cols?: unknown } },
      _o: unknown,
      theme: Theme,
      context?: RenderContext,
    ) {
      const said = (text: Component) => {
        const box = context?.state?.tilesPanel;
        if (box === undefined) return text;
        box.addChild(text);
        return stack([]);
      };
      const png = result?.details?.png;
      const first = clean((result?.content?.find((c) => c.type === "text")?.text ?? "").split("\n")[0] ?? "");
      if (typeof png !== "string" || !png) return said(line(theme.fg("warning", first)));
      if (spec.env.TILES_DRAW === "block") return stack([]);
      // On the text route where pi-tui draws no picture (Terminal.app), its
      // Image would print "[Image: ...]" under the call; the card is in the
      // companion window, so the result's line stands there instead. Rex
      // gets the text route too, and pi-tui draws kitty pictures there.
      if (spec.env.TILES_DRAW === "text" && !piDrawsPictures()) return said(line(theme.fg("dim", first)));
      const file = stamp(png);
      if (file === null) return said(line(theme.fg("dim", first)));
      const cols = Math.min(255, Math.max(1, Math.round(Number(result.details?.cols) || 60)));
      const title = result.details?.title;
      const name = (typeof title === "string" && clean(title).trim()) || first;
      // Pi's panel takes its padding from each side of what it holds.
      const inset = context?.state?.tilesPanel === undefined ? 0 : 2 * padOf(context);
      // Pi redraws a row by calling this again with what it returned last; the
      // same card, file and place keep that one picture, which follows the
      // window's share itself, so the file is not read again nor a new
      // picture sent.
      const drew = { key: JSON.stringify([png, file, cols, name, inset]), theme };
      const last = context?.lastComponent;
      if (last instanceof CardImage && last.drew.key === drew.key && last.drew.theme === theme) return last;
      const data = readCard(png);
      if (data === null) return said(line(theme.fg("dim", first)));
      const short = (width: number) => tooShort(name, theme, width);
      return new CardImage(drew, data, (s: string) => theme.fg("toolOutput", s), cols, short, inset);
    },
  };
  if (ownShell) {
    Object.defineProperty(tool, "renderShell", {
      enumerable: true,
      get() {
        asked = true;
        if (!queued) {
          queued = true;
          queueMicrotask(() => {
            asked = false;
            queued = false;
          });
        }
        return "self";
      },
    });
  }
  pi.registerTool(tool);
  for (const lookup of spec.tools ?? []) {
    if (lookup.name !== MODELS_TOOL && lookup.name !== COLUMNS_TOOL) continue;
    pi.registerTool({
      name: lookup.name,
      label: lookup.name === MODELS_TOOL ? "Tiles dbt models" : "Tiles columns",
      description: lookup.description,
      parameters: lookup.inputSchema,
      async execute(_id: string, params: unknown, signal: AbortSignal | undefined, _update?: unknown, ctx?: AskContext) {
        const found = warehouseLookup(lookup.name, params);
        if ("error" in found) return lookupResult({ ok: false, text: found.error });
        const refused = await approveLookup(found.reads, ctx, warehouse, process.env, signal);
        if (refused !== null) return lookupResult({ ok: false, text: refused });
        return lookupResult(await runCommand(spec, found.args, signal));
      },
      renderCall(args: unknown, theme: Theme) {
        const found = warehouseLookup(lookup.name, args);
        return line(`${theme.fg("toolTitle", theme.bold("tiles "))}${theme.fg("muted", "error" in found ? lookup.name : found.reads)}`);
      },
    });
  }
  // The pane's tools, where this build of tiles has the pane (ADR-213).
  const listed = spec.pane;
  const paneTools = listed && Array.isArray(listed.tools) && Array.isArray(listed.command) ? listed.tools : [];
  const pane = paneTools.length > 0 ? keptPaneSession(spec, listed!.command) : null;
  for (const tool of paneTools) {
    pi.registerTool({
      name: tool.name,
      label: tool.label,
      description: tool.description,
      // Pi lists a tool for its model up front only by this line.
      promptSnippet: `${tool.name}: ${tool.label}`,
      parameters: tool.inputSchema,
      async execute(_id: string, params: unknown, signal: AbortSignal | undefined, _update?: unknown, ctx?: AskContext) {
        // A pane asks its card's source for the rows again, so a tool that
        // does more than read asks as that card's chart call did, unless
        // the user allowed it for the session.
        const card = (params as { card?: unknown } | null)?.card;
        const call = typeof card === "string" ? drew.get(card) : undefined;
        if (tool.readOnly !== true && call !== undefined) {
          const refused =
            (await approveOmni(call, ctx, omni, process.env, signal)) ??
            (await approveWarehouse(call, ctx, warehouse, process.env, signal));
          if (refused !== null) return lookupResult({ ok: false, text: refused });
        }
        return lookupResult(await pane!.call(tool.tool, params, [...drew.keys()], signal));
      },
      renderCall(args: { card?: unknown } | null, theme: Theme) {
        const card = typeof args?.card === "string" ? ` \u00b7 ${clean(args.card).slice(0, 40)}` : "";
        return line(`${theme.fg("toolTitle", theme.bold("tiles "))}${theme.fg("muted", `${clean(tool.label)}${card}`)}`);
      },
    });
  }
  pi.registerCommand("theme", {
    description: "List Tiles' card themes, or switch to one",
    async handler(args: string, ctx: { ui: { notify: (message: string, type?: "info" | "error") => void } }) {
      const result = await runTheme(spec, args ?? "");
      ctx.ui.notify(result.text, result.ok ? "info" : "error");
    },
  });
  // A new, resumed or forked session asks again, and opens and reads only
  // the cards it draws itself; its first takes the split of the pane the
  // session before it opened.
  pi.on("session_start", () => {
    omni.allowed = false;
    warehouse.allowed = false;
    drew.clear();
    pane?.newSession();
  });
  pi.on("before_agent_start", (event: { systemPromptOptions: { sections: Record<string, string> } }) => {
    event.systemPromptOptions.sections.tiles = spec.instructions;
  });
}
