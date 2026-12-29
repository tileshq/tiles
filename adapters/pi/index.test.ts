// Contract tests for the Pi extension against a fake Pi API and a fake tiles
// binary: node --test adapters/pi/index.test.ts
import assert from "node:assert/strict";
import fs, { chmodSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { register, syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawn } from "node:child_process";
import { after, test } from "node:test";

import type { PaneSpec, ToolSpec } from "./index.ts";

// Pi's loader aliases @earendil-works/pi-tui for every extension; here a stub
// stands in for it, with the Image of pi-tui 1.0.0 (dist/components/image.js
// and dist/terminal-image.js, ADR-083): options kept by reference, lines
// cached by width alone until invalidate(), a height bounded by the width when
// no maxHeightCells is given, and one line per row: in kitty the picture on the
// first, its cells in the controls; in iTerm2 on the last, after a cursor-up,
// its columns alone in the parameters. A file that is not a PNG, or any file
// with `images` null, is one line naming what it was given. `param` bends the column count sent.
// getCapabilities() answers with `images`, as terminal-image.js's does; a
// test takes the export away, as a pi-tui without it would leave it undefined.
const stubTui = `export const pi = { images: "kitty", cell: [9, 18], ignoresCap: false, param: (key, cols) => [key + cols], made: 0 };
function capabilities() {
  return { images: pi.images, trueColor: true, hyperlinks: false };
}
export let getCapabilities = capabilities;
export function exportCapabilities(on) {
  getCapabilities = on ? capabilities : undefined;
}
const off = (cells, exact) => Math.max(cells / exact, exact / cells);
function cells(size, maxWidth, maxHeight) {
  const [cw, ch] = pi.cell;
  const [byWidth, byHeight] = [(maxWidth * cw) / size[0], (maxHeight * ch) / size[1]];
  const scale = Math.min(byWidth, byHeight);
  const round = (exact, free, most) => {
    const up = Math.ceil(exact);
    const loses = pi.images === "kitty" && free && up > 1 && off(up - 1, exact) < off(up, exact);
    return Math.max(1, Math.min(most, loses ? up - 1 : up));
  };
  return [round((size[0] * scale) / cw, byHeight < byWidth, maxWidth), round((size[1] * scale) / ch, byWidth < byHeight, maxHeight)];
}
function sizeOf(file) {
  if (file.length < 8 || file.readUInt32BE(0) !== 0x89504e47) return null;
  if (file.length < 24) return [800, 600];
  return [Math.max(1, file.readUInt32BE(16)), Math.max(1, file.readUInt32BE(20))];
}
export class Image {
  constructor(data, mime, theme, options) {
    pi.made += 1;
    Object.assign(this, { data, mime, options, imageId: pi.made, renders: 0 });
  }
  render(width) {
    if (this.lines && this.linesWidth === width) return this.lines;
    this.renders += 1;
    const size = sizeOf(Buffer.from(this.data, "base64"));
    this.linesWidth = width;
    if (size === null || pi.images === null) return (this.lines = [\`IMAGE \${this.mime} \${this.data} \${this.options.maxWidthCells} \${width}\`]);
    const maxWidth = Math.max(1, Math.min(width - 2, this.options.maxWidthCells ?? 60));
    const own = Math.max(1, Math.ceil((maxWidth * pi.cell[0]) / pi.cell[1]));
    const [columns, rows] = cells(size, maxWidth, (pi.ignoresCap ? undefined : this.options.maxHeightCells) ?? own);
    const rest = Array(rows - 1).fill("");
    if (pi.images === "kitty") {
      const controls = ["a=T", "f=100", "q=2", "C=1", ...pi.param("c=", columns), "r=" + rows];
      return (this.lines = ["\\u001b_G" + controls.join(",") + ";" + this.data + "\\u001b\\\\", ...rest]);
    }
    const up = rows > 1 ? "\\u001b[" + (rows - 1) + "A" : "";
    const params = ["inline=1", ...pi.param("width=", columns), "height=auto"];
    return (this.lines = [...rest, up + "\\u001b]1337;File=" + params.join(";") + ":" + this.data + "\\u0007"]);
  }
  invalidate() {
    this.lines = undefined;
  }
}
// pi-tui's visibleWidth (1.7.0, dist/utils.js), as far as these tests reach:
// per grapheme, a mark, format or control character takes no column, an emoji,
// a regional indicator or an East Asian wide character two, any other one, é,
// the em dash, the middle dot and the ellipsis among them. widthIn(false)
// stands for a pi-tui that exports no visibleWidth.
const wide = /^(?:\\p{RGI_Emoji}|[\\p{Script=Han}\\p{Script=Hiragana}\\p{Script=Katakana}\\p{Script=Hangul}\\u3000-\\u303f\\uff01-\\uff60\\u{1F1E6}-\\u{1F1FF}])/v;
function measure(text) {
  let n = 0;
  for (const { segment } of new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(text)) {
    n += /^[\\p{Mark}\\p{Cf}\\p{Cc}]+$/u.test(segment) ? 0 : wide.test(segment) ? 2 : 1;
  }
  return n;
}
export let visibleWidth = measure;
export function widthIn(on) {
  visibleWidth = typeof on === "function" ? on : on ? measure : undefined;
}
// The calls of pi-tui's Box Pi's tool-execution.js makes; its rows are padded
// to the width and styled, which is what its name says and what stands in for
// the panel seen on screen: the file itself was not read.
export class Box {
  constructor(paddingX, paddingY, bgFn) {
    Object.assign(this, { paddingX, paddingY, bgFn, children: [] });
  }
  addChild(child) {
    this.children.push(child);
  }
  invalidate() {
    this.children.forEach((c) => c.invalidate());
  }
  render(width) {
    const inner = Math.max(1, width - 2 * this.paddingX);
    const rows = this.children.flatMap((c) => c.render(inner));
    if (rows.length === 0) return [];
    const pad = (row) => this.bgFn(" ".repeat(this.paddingX) + row + " ".repeat(Math.max(0, inner - row.length) + this.paddingX));
    const blank = Array(this.paddingY).fill("");
    return [...blank, ...rows, ...blank].map(pad);
  }
}`;
register(
  `data:text/javascript,${encodeURIComponent(`export async function resolve(specifier, context, next) {
    if (specifier === "@earendil-works/pi-tui") {
      return { url: "data:text/javascript," + encodeURIComponent(${JSON.stringify(stubTui)}), shortCircuit: true };
    }
    return next(specifier, context);
  }`)}`,
);
const { default: tiles, MAX_DREW, OMNI_CHOICES, approveLookup, approveOmni, approveWarehouse, clean, fit, isCardPath, isImageRow, line, loadSpec, noteDrawn, omniTopics, paneSession, readCard, runTiles, specFile, stack, standsDown, tooShort, toolResult, unnest, warehouseLookup, warehouseTargets, why } =
  await import("./index.ts");
const { Image, Box, pi, exportCapabilities, visibleWidth, widthIn } = (await import("@earendil-works/pi-tui" as string)) as {
  Image: any;
  Box: any;
  pi: any;
  exportCapabilities: (on: boolean) => void;
  visibleWidth: (text: string) => number;
  widthIn: (on: boolean | ((text: string) => number)) => void;
};

/** Where the fake binaries and saved cards go, removed after the last test. */
const scratch = mkdtempSync(join(tmpdir(), "tiles-pi-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function fakeTiles(script: string): ToolSpec {
  const dir = mkdtempSync(join(scratch, "bin-"));
  const bin = join(dir, "tiles");
  writeFileSync(bin, `#!/bin/sh\n${script}\n`);
  chmodSync(bin, 0o755);
  return { name: "tiles_chart", description: "d", inputSchema: { type: "object" }, instructions: "use tiles", tiles: bin, env: { TILES_DRAW: "image" } };
}

test("runTiles passes the intent on stdin and the draw mode in the environment", async () => {
  const spec = fakeTiles(`read -r intent; printf '{"ok":true,"card":"a1b2c3","png":"/x.png","title":"%s","form":"bar","cols":4,"rows":2,"text":"t"}' "$TILES_DRAW"`);
  const out = await runTiles(spec, { v: 1 });
  assert.equal(out.ok, true);
  assert.equal(out.ok && out.title, "image");
});

test("a failing or silent binary is an error result, never a throw", async () => {
  assert.deepEqual(await runTiles(fakeTiles("exit 1"), {}), { ok: false, error: "tiles gave no answer" });
  const missing = { ...fakeTiles(""), tiles: "/nonexistent/tiles" };
  const out = await runTiles(missing, {});
  assert.equal(out.ok, false);
});

test("toolResult gives the model text only and keeps the card for the renderer", () => {
  const r = toolResult({ ok: true, card: "a1b2c3", png: "/x.png", title: "T", form: "bar", cols: 4, rows: 2, text: "Tiles drew" });
  assert.deepEqual(r.content, [{ type: "text", text: "Tiles drew" }], "no image reaches the model provider");
  assert.deepEqual(r.details, { card: "a1b2c3", png: "/x.png", title: "T", cols: 4 });
  assert.equal(r.isError, false);
  const e = toolResult({ ok: false, error: "highlight[0]: \u001b]52;c;x\u0007 bad" });
  assert.equal(e.isError, true);
  assert.ok(!e.content[0].type.includes("\u001b") && !JSON.stringify(e.content).includes("\\u001b"));
});

test("clean removes escapes and bidi controls, keeps text", () => {
  assert.equal(clean("a\u001b[2Jb\u202ec\u0007 €"), "a[2Jbc €");
  assert.equal(clean("a\u200bb\u00adc\ufeffd\u2060e\u{E0049}f 👍"), "abcdef 👍", "every format character goes");
  assert.deepEqual(line("x\u001b]8;;y").render(6), ["x]8;;y"]);
  assert.deepEqual(line("x\u001b]8;;y").render(3), ["x]\u2026"]);
});

test("the factory registers the tool, its renderers and the instruction", async () => {
  const spec = fakeTiles(`printf '{"ok":false,"error":"form: nope"}'`);
  const registered: any[] = [];
  const handlers: Record<string, Function> = {};
  const pi = {
    registerTool: (t: any) => registered.push(t),
    registerCommand: () => {},
    on: (n: string, h: Function) => (handlers[n] = h),
  };
  tiles(pi, spec);
  assert.equal(registered.length, 1);
  const tool = registered[0];
  assert.equal(tool.name, "tiles_chart");
  assert.deepEqual(tool.parameters, { type: "object" });
  const theme = { fg: (_r: string, t: string) => t, bold: (t: string) => t };
  assert.deepEqual(tool.renderCall({ title: "Signups\u001b[2J", form: "bar" }, theme).render(80), ["tiles Signups[2J \u00b7 bar"]);
  const result = await tool.execute("id", { v: 1 }, undefined);
  assert.equal(result.isError, true);
  assert.deepEqual(tool.renderResult(result, {}, theme).render(80), ["form: nope"]);
  const ok = { content: [{ type: "text", text: "Drew card a1b2c3.\nmore" }], details: { png: "/c/a1b2c3.png" } };
  assert.deepEqual(tool.renderResult(ok, {}, theme).render(80), ["Drew card a1b2c3."], "a missing card file shows the result's first line");
  const event = { systemPromptOptions: { sections: {} as Record<string, string> } };
  handlers.before_agent_start(event);
  assert.equal(event.systemPromptOptions.sections.tiles, "use tiles");
});

test("/theme runs tiles theme and shows the user what it printed", async () => {
  const spec = fakeTiles(`if [ "$#" -eq 1 ]; then printf '* obsidian  graphite\\n  light\\033[2J  white\\n'; \
elif [ "$2" = neon ]; then echo 'tiles: "neon" is not a theme; use obsidian, light, dark' >&2; exit 1; \
else printf 'Theme set to %s by %s.\\n' "$2" "$TILES_DRAW"; fi`);
  const commands: Record<string, any> = {};
  tiles({ registerTool: () => {}, registerCommand: (n: string, c: any) => (commands[n] = c), on: () => {} }, spec);
  const shown: Array<[string, string | undefined]> = [];
  const ctx = { ui: { notify: (m: string, t?: string) => shown.push([m, t]) } };
  await commands.theme.handler("", ctx);
  await commands.theme.handler(" light ", ctx);
  await commands.theme.handler("neon", ctx);
  assert.deepEqual(shown, [
    ["* obsidian  graphite\n  light[2J  white", "info"],
    ["Theme set to light by image.", "info"],
    ['tiles: "neon" is not a theme; use obsidian, light, dark', "error"],
  ]);
  const missing = { ...fakeTiles(""), tiles: "/nonexistent/tiles" };
  const tilesGone: Record<string, any> = {};
  tiles({ registerTool: () => {}, registerCommand: (n: string, c: any) => (tilesGone[n] = c), on: () => {} }, missing);
  shown.length = 0;
  await tilesGone.theme.handler("dark", ctx);
  assert.equal(shown[0][1], "error");
  assert.match(shown[0][0], /^cannot run tiles/);
});

/** A theme that styles the way Pi 1.0's does: SGR codes around the text. */
const ansiTheme = {
  fg: (_r: string, t: string) => `\u001b[38;2;1;2;3m${t}\u001b[39m`,
  bold: (t: string) => `\u001b[1m${t}\u001b[22m`,
};

const visible = (s: string) => s.replace(/\u001b\[[0-9;:]*m/g, "");

test("the rows keep the theme's styles and clean only the user's text", async () => {
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(`printf '{"ok":false,"error":"form: nope"}'`));
  const tool = registered[0];
  const [call] = tool.renderCall({ title: "Signups\u001b[2J", form: "bar" }, ansiTheme).render(80);
  assert.equal(call, "\u001b[38;2;1;2;3m\u001b[1mtiles \u001b[22m\u001b[39mSignups[2J\u001b[38;2;1;2;3m \u00b7 bar\u001b[39m");
  const result = await tool.execute("id", {}, undefined);
  assert.equal(tool.renderResult(result, {}, ansiTheme).render(80)[0], "\u001b[38;2;1;2;3mform: nope\u001b[39m");
  const ok = { content: [{ type: "text", text: "t" }], details: { png: "/c/a1b2c3.png" } };
  assert.equal(tool.renderResult(ok, {}, ansiTheme).render(80)[0], "\u001b[38;2;1;2;3mt\u001b[39m");
});

test("the call line reads title first, the form after it (ADR-116)", () => {
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(""));
  const plain = { fg: (_r: string, t: string) => t, bold: (t: string) => t };
  const call = (args: unknown) => registered[0].renderCall(args, plain).render(80);
  assert.deepEqual(call({ v: 1, form: "column", title: "Signups rose to 310 in W5" }), ["tiles Signups rose to 310 in W5 \u00b7 column"]);
  assert.deepEqual(call({ title: "Signups rose to 310 in W5" }), ["tiles Signups rose to 310 in W5"]);
  assert.deepEqual(call({ form: "column" }), ["tiles column"]);
  assert.deepEqual(call({}), ["tiles chart"]);
});

test("rows are cut by visible width and keep closing their styles", () => {
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(""));
  const [cut] = registered[0].renderCall({ title: "Signups", form: "bar" }, ansiTheme).render(18);
  // The middle dot is one column to pi-tui and to the terminal, so the cut
  // keeps the form's first letter (ADR-116).
  assert.equal(visible(cut), "tiles Signups \u00b7 b\u2026");
  assert.ok(cut.endsWith("\u001b[39m"));
  assert.equal(visible(fit("a\u00b7b", 3)), "a\u00b7b");
  assert.equal(visible(fit("週報 sales", 5)), "週報 ");
  assert.equal(visible(fit("ab週", 3)), "ab");
  assert.equal(fit("\u001b[1mx\u001b[22m", 0), "\u001b[1m\u001b[22m");
});

// pi-tui counts é, ï and the em dash as one column, as the terminal does, and
// a Hangul syllable as two, whether written whole or as its letters (NFD, as
// macOS keeps file names), so a title is cut where pi-tui would cut it, not up
// to three columns early. Each width below is the title's pi-tui width less one.
test("an accented or Hangul title is cut where pi-tui's own count cuts it", () => {
  const report = "\ub9e4\ucd9c \ubcf4\uace0\uc11c".normalize("NFD");
  assert.equal(fit("naïve résumé · area", 18), "naïve résumé · are");
  assert.equal(fit("Café sales · bar", 15), "Café sales · ba");
  assert.equal(fit("Q3 \u2014 revenue · line", 18), "Q3 \u2014 revenue · lin");
  assert.equal(fit("cafe\u0301 bar", 5), "cafe\u0301 ", "a letter and its accent are one column");
  assert.equal(fit("ok \u{1F4C8} up", 5), "ok \u{1F4C8}");
  assert.equal(fit("\ub9e4\ucd9c \u2014 \uc11c\uc6b8 \uc9c0\uc810 · bar", 21), "\ub9e4\ucd9c \u2014 \uc11c\uc6b8 \uc9c0\uc810 · ba");
  assert.equal(fit(`${report} · bar`, 16), `${report} · ba`, "a syllable and its letters are two columns");
  const flag = "\u{1F1EF}\u{1F1F5}";
  assert.equal(fit(`${flag} sales`, 4), `${flag} s`, "a flag is one grapheme of two columns");
  assert.equal(fit(`${flag} sales`, 1), "", "never half a flag");
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(""));
  const [cut] = registered[0].renderCall({ title: "naïve résumé", form: "area" }, ansiTheme).render(24);
  assert.equal(visible(cut), "tiles naïve résumé · ar\u2026");
  for (const title of ["naïve résumé · area", "Q3 \u2014 revenue", "週報 sales", report, "cafe\u0301\u{1F4C8}"]) {
    for (let width = 0; width <= 24; width += 1) {
      const shown = fit(title, width);
      assert.ok(visibleWidth(shown) <= width, `${title} at ${width}`);
      const [next] = new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(title.slice(shown.length));
      assert.ok(shown === title || visibleWidth(shown + next.segment) > width, `${title} at ${width}: ${shown}`);
    }
  }
});

// fit measures with whatever visibleWidth pi-tui exports, not a table of its
// own: pi-tui stops Pi when a row is wider than its own count allows.
test("a row is measured by pi-tui's own visibleWidth, whatever it counts", () => {
  widthIn((text: string) => 2 * Array.from(text).length);
  try {
    assert.equal(fit("Caf\u00e9 bar", 4), "Ca");
    assert.equal(fit("\ub9e4\ucd9c ok", 4), "\ub9e4\ucd9c");
  } finally {
    widthIn(true);
  }
  // No count of fit's own gives a character three columns, so with a pi-tui
  // that does, eight columns hold two characters of any script, not three.
  widthIn((text: string) => 3 * Array.from(text).length);
  try {
    for (const title of ["Caf", "\u00e9\u00e8\u00ea", "\u03b1\u03b2\u03b3", "\u0935\u0915\u0930", "\ub9e4\ucd9c\ubcf4", "\uff21\uff42\uff43", "\u{1F4C8}\u{1F4C9}\u{1F4CA}"]) {
      assert.equal(fit(`${title} x`, 8), Array.from(title).slice(0, 2).join(""), title);
    }
  } finally {
    widthIn(true);
  }
  assert.equal(fit("\ub9e4\ucd9c \ubcf4\uace0\uc11c", 6), "\ub9e4\ucd9c ", "Hangul is two columns, as pi-tui counts it");
  assert.equal(fit("\uff21\uff42\uff43 full", 5), "\uff21\uff42", "a fullwidth letter is two columns");
});

test("with a pi-tui that has no visibleWidth, a row still never runs wider than the pane", () => {
  widthIn(false);
  try {
    assert.equal(fit("Café · bar", 10), "Café · ba");
    assert.equal(fit("週報", 3), "週");
    assert.equal(visible(tooShort("Café sales", ansiTheme, 9)[0]), "Café s\u2026");
  } finally {
    widthIn(true);
  }
});

test("renderResult draws the saved card alone, with no header line", async () => {
  const dir = mkdtempSync(join(tmpdir(), "tiles-pi-card-"));
  mkdirSync(join(dir, "cards"));
  const card = join(dir, "cards", "a1b2c3.png");
  writeFileSync(card, "png");
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(""));
  const theme = { fg: (_r: string, t: string) => t, bold: (t: string) => t };
  const ok = { content: [{ type: "text", text: "t" }], details: { png: card, cols: 52 } };
  assert.deepEqual(registered[0].renderResult(ok, {}, theme).render(300), [
    `IMAGE image/png ${Buffer.from("png").toString("base64")} 52 300`,
  ]);
  const elsewhere = join(dir, "a1b2c3.png");
  writeFileSync(elsewhere, "png");
  const other = { content: [{ type: "text", text: "t" }], details: { png: elsewhere, cols: 52 } };
  assert.deepEqual(registered[0].renderResult(other, {}, theme).render(300), ["t"], "only a card file is read");
});

/** Runs `body` with a property of `target` set to `value`, then puts it back. */
function having(target: object, key: string, value: unknown, body: (set: (value: unknown) => void) => void) {
  const saved = Object.getOwnPropertyDescriptor(target, key);
  const set = (v: unknown) => Object.defineProperty(target, key, { value: v, configurable: true, writable: true, enumerable: true });
  try {
    set(value);
    body(set);
  } finally {
    if (saved) Object.defineProperty(target, key, saved);
    else delete (target as Record<string, unknown>)[key];
  }
}

/** Runs `body` with the window's height set to `rows`, as Node reports it. */
const inWindow = (rows: unknown, body: (resize: (rows: unknown) => void) => void) => having(process.stdout, "rows", rows, body);

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

/** The first 24 bytes of a PNG of this size. */
function png(width: number, height: number): Buffer {
  const head = Buffer.alloc(24);
  SIGNATURE.copy(head);
  head.writeUInt32BE(13, 8);
  head.write("IHDR", 12, "latin1");
  head.writeUInt32BE(width, 16);
  head.writeUInt32BE(height, 20);
  return head;
}

/** The reported dashboard: 120 by 49 cells of 16 by 32 pixels. */
const DASHBOARD = png(1920, 1568);

/** Four stacked rows of cards in an 80-column terminal: 72 by 99 cells. */
const STACKED = png(1152, 3168);

/** What the text in place of a card says under its title. */
const SHORT = "Window too short for this card.";

const plainTheme = { fg: (_r: string, t: string) => t, bold: (t: string) => t };

/** A cache holding `file` as card a1b2c3. */
function cacheWith(file: Buffer) {
  const cache = mkdtempSync(join(scratch, "cache-"));
  mkdirSync(join(cache, "cards"));
  const path = join(cache, "cards", "a1b2c3.png");
  writeFileSync(path, file);
  return { cache, path };
}

/** The result component of `file` saved as a card, with these `details`. */
function drawn(file: Buffer, details: Record<string, unknown>, { path } = cacheWith(file), text = "t") {
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, fakeTiles(""));
  return registered[0].renderResult({ content: [{ type: "text", text }], details: { png: path, ...details } }, {}, plainTheme);
}

/** What main draws: Pi's own Image at the card's width, with no cap. */
const onMain = (file: Buffer, cols: number, width = 200): string[] =>
  new Image(file.toString("base64"), "image/png", {}, { maxWidthCells: cols }).render(width);

/** A picture's columns, as its terminal reads them, and the lines it takes;
 * text has no columns. */
function shape(lines: string[]) {
  const kitty = lines[0].match(/^\u001b_G[^;]*,c=(\d+),/);
  const iterm = lines.at(-1)!.match(/^(?:\u001b\[(\d+)A)?\u001b\]1337;File=inline=1;width=(\d+);height=auto:/);
  if (iterm) assert.equal(Number(iterm[1] ?? 0), lines.length - 1, "the picture starts on the first row");
  return [Number(kitty?.[1] ?? iterm?.[2]) || "text", lines.length];
}

/** Runs `body` with pi-tui's stub changed, then puts it back. */
function withPi(change: Record<string, unknown>, body: () => void) {
  const saved = { ...pi };
  try {
    Object.assign(pi, change);
    body();
  } finally {
    Object.assign(pi, { ...saved, made: pi.made });
  }
}

// A dashboard of 49 rows in a 37-row window never had its first row on
// screen, so Pi showed an empty block. The columns are worked by hand: the
// share times the picture's width over its height, in cells twice as tall as
// wide (66.1 in 27 rows), rounded by kitty and cut to whole columns in iTerm2,
// which draws a column more taller than the rows Pi reserved.
test("a card taller than the window's share is drawn no taller than it, in its own shape", () => {
  assert.deepEqual(shape(onMain(DASHBOARD, 120)), [120, 49], "on main it is taller than a 37-row window");
  for (const [window, rows, kitty, iterm] of [
    [24, 14, 34, 34],
    [30, 20, 49, 48],
    [37, 27, 66, 66],
    [50, 40, 98, 97],
    [60, 49, 120, 120],
  ]) {
    inWindow(window, () => {
      assert.deepEqual(shape(drawn(DASHBOARD, { cols: 120 }).render(200)), [kitty, rows], `kitty, ${window} rows`);
      withPi({ images: "iterm2" }, () => {
        assert.deepEqual(shape(drawn(DASHBOARD, { cols: 120 }).render(200)), [iterm, rows], `iTerm2, ${window} rows`);
      });
    });
  }
});

test("a card that fits is Pi's own to the byte, with no cap set", () => {
  for (const [file, cols, window] of [[DASHBOARD, 120, 59], [png(832, 640), 52, 37], [png(976, 704), 61, 1000], [png(1920, 64), 120, 4]] as const) {
    inWindow(window, () => {
      const component = drawn(file, { cols });
      assert.deepEqual(component.render(200), onMain(file, cols));
      assert.deepEqual(component.options, { maxWidthCells: cols });
      assert.equal(component.renders, 1);
    });
  }
});

test("a share over Pi's own bound draws the card no larger than on main", () => {
  inWindow(60, () => {
    const lines = drawn(STACKED, { cols: 72 }).render(200);
    assert.equal(lines.length, 36);
    assert.deepEqual(lines, onMain(STACKED, 72));
  });
});

// The line count Tiles names for a card this wide is past the 255 columns
// the Image is asked for, so a share worked from it would narrow a card that
// fits.
test("a picture wider than 255 columns that fits keeps main's 255", () => {
  const wide = png(4656, 320);
  inWindow(37, () => {
    const component = drawn(wide, { cols: 291 });
    assert.deepEqual(shape(component.render(300)), [255, 9]);
    assert.deepEqual(component.render(300), onMain(wide, 255, 300));
    assert.deepEqual(component.options, { maxWidthCells: 255 });
  });
});

test("a session saved before the cap, with only the file and its columns, is capped too", () => {
  inWindow(37, () => assert.deepEqual(shape(drawn(DASHBOARD, { cols: 120 }).render(200)), [66, 27]));
});

test("odd columns are clamped as before", () => {
  inWindow(37, () => {
    for (const [cols, most] of [[1e9, 255], [-5, 1], ["wide", 60], [undefined, 60]]) {
      const component = drawn(DASHBOARD, { cols });
      component.render(200);
      assert.equal(component.options.maxWidthCells, most, String(cols));
    }
  });
});

for (const window of [undefined, null, 0, -37, 37.5, NaN, Infinity, "37", {}]) {
  test(`a window whose height is ${JSON.stringify(window) ?? "missing"} (${String(window)}) gives no cap`, () => {
    inWindow(window, () => {
      const component = drawn(DASHBOARD, { cols: 120 });
      assert.deepEqual(component.render(200), onMain(DASHBOARD, 120));
      assert.deepEqual(component.options, { maxWidthCells: 120 });
    });
  });
}

test("a window of one row draws a wide card on it and the title of any other", () => {
  inWindow(1, () => {
    assert.deepEqual(shape(drawn(png(1920, 128), { cols: 120 }).render(200)), [30, 1]);
    assert.deepEqual(drawn(DASHBOARD, { cols: 120, title: "Our year" }).render(200), ["Our year", SHORT]);
  });
});

test("a resize is followed by the one Image, drawn again once per change", () => {
  inWindow(60, (resize) => {
    const made = pi.made;
    const component = drawn(DASHBOARD, { cols: 120 });
    assert.ok(component instanceof Image, "the component is Pi's own Image");
    const id = component.imageId;
    const at = (window: unknown, want: number[], renders: number) => {
      resize(window);
      for (const again of [false, true]) {
        assert.deepEqual(shape(component.render(200)), want, `${String(window)} rows, again ${again}`);
        assert.equal(component.renders, renders, `${String(window)} rows, again ${again}`);
      }
    };
    at(60, [120, 49], 1);
    at(37, [66, 27], 2);
    at(24, [34, 14], 3);
    at(50, [98, 40], 4);
    at(undefined, [120, 49], 5);
    at(60, [120, 49], 5);
    at(37, [66, 27], 6);
    assert.equal(component.imageId, id);
    assert.equal(pi.made, made + 1, "one Image throughout");
  });
});

test("a pane drawn at two widths is measured at each once", () => {
  inWindow(37, () => {
    const component = drawn(DASHBOARD, { cols: 120 });
    assert.deepEqual(shape(component.render(200)), [66, 27]);
    assert.deepEqual(shape(component.render(50)), [48, 20], "Pi's own height at 50 columns fits");
    assert.deepEqual(shape(component.render(200)), [66, 27]);
    assert.equal(component.renders, 4, "two to measure and cap, one that fits, one capped again");
  });
});

test("a call to invalidate() by Pi forgets the height it measured", () => {
  inWindow(60, () => {
    withPi({}, () => {
      const component = drawn(DASHBOARD, { cols: 120 });
      assert.deepEqual(shape(component.render(200)), [120, 49]);
      pi.cell = [9, 9];
      component.invalidate();
      assert.equal(component.render(200).length, 50, "98 rows in square cells, capped");
      pi.cell = [9, 18];
      component.invalidate();
      assert.deepEqual(component.render(200), onMain(DASHBOARD, 120));
    });
  });
});

for (const images of ["kitty", "iterm2"]) {
  test(`an Image that knows no maxHeightCells draws main's lines in ${images}`, () => {
    withPi({ ignoresCap: true, images }, () => {
      inWindow(37, () => {
        const component = drawn(DASHBOARD, { cols: 120 });
        for (let i = 0; i < 3; i += 1) assert.deepEqual(shape(component.render(200)), [120, 49]);
        assert.equal(component.renders, 2);
      });
      inWindow(12, () => {
        assert.deepEqual(shape(drawn(png(320, 1920), { cols: 20 }).render(200)), shape(onMain(png(320, 1920), 20)), "nor is it the text");
      });
    });
  });
}

test("a card the cap draws under 30 columns is its title instead, and at 30 the picture", () => {
  const at30 = png(1920, 3456); // 30 columns exactly in 27 rows
  const under = png(1920, 3457); // a hair under, which Pi rounds up to 30
  const at29 = png(1920, 3527); // 29.4 columns
  inWindow(37, () => {
    const lines = (file: Buffer) => drawn(file, { cols: 120, title: "T" }).render(200);
    assert.deepEqual(shape(lines(at30)), [30, 27]);
    assert.deepEqual(shape(lines(under)), [30, 27]);
    assert.deepEqual(lines(at29), ["T", SHORT]);
    withPi({ images: "iterm2" }, () => {
      assert.deepEqual(shape(lines(at30)), [30, 27], "an exact fit is not lowered");
      assert.deepEqual(lines(under), ["T", SHORT], "30 columns would stand taller than 27 rows");
      assert.deepEqual(lines(at29), ["T", SHORT]);
    });
  });
  inWindow(60, () => {
    assert.deepEqual(shape(drawn(png(320, 1920), { cols: 20, title: "T" }).render(200)), [3, 10], "a narrow card that fits stays the picture");
  });
});

test("a resize that makes room draws the card, the same Image, and one that takes it away shows the text", () => {
  inWindow(24, (resize) => {
    const component = drawn(STACKED, { cols: 72, title: "Our year" });
    const id = component.imageId;
    const at = (window: unknown, picture: boolean, renders: number) => {
      resize(window);
      for (const again of [false, true]) {
        const lines = component.render(200);
        if (picture) assert.deepEqual(shape(lines), shape(onMain(STACKED, 72)));
        else assert.deepEqual(lines, ["Our year", SHORT]);
        assert.equal(component.renders, renders, `${String(window)} rows, again ${again}`);
      }
    };
    at(24, false, 2);
    at(60, true, 3);
    at(30, false, 4);
    at(undefined, true, 5);
    assert.equal(component.imageId, id);
  });
});

// iTerm2 is sent the columns alone and takes the height from the picture's
// shape, so a column too many draws below the rows Pi reserved.
test("in iTerm2 a capped picture stands within the rows reserved, at the most whole columns that do", () => {
  withPi({ images: "iterm2" }, () => {
    for (const [w, h, cols] of [
      [1920, 1568, 120], [1920, 1584, 120], [1920, 3168, 120], [1920, 960, 120], [1920, 1000, 120], [1152, 1111, 72],
      [1152, 960, 72], [976, 704, 61], [832, 833, 52], [4656, 3200, 255], [5090, 4000, 255], [1601, 1009, 100], [480, 480, 30],
    ]) {
      const file = png(w, h);
      const own = onMain(file, cols, 300);
      const component = drawn(file, { cols, title: "T" });
      for (let window = 2; window <= 200; window += 1) {
        inWindow(window, () => {
          const lines = component.render(300);
          const where = `${w}x${h} in ${window} rows: ${shape(lines)}`;
          const most = Math.max(window - 10, Math.floor(window / 2));
          if (own.length <= most) return assert.deepEqual(lines, own, where);
          const whole = Math.min(cols, Math.floor((most * 2 * w) / h));
          if (whole < 30) return assert.deepEqual(lines, ["T", SHORT], where);
          assert.equal(shape(lines)[0], whole, where);
          assert.ok(Math.ceil((whole * h) / w / 2) <= lines.length && lines.length <= most, where);
        });
      }
    }
  });
});

test("in iTerm2 a resize is followed, a frame with no change renders nothing, and the card's own width comes back", () => {
  withPi({ images: "iterm2" }, () => {
    inWindow(60, (resize) => {
      const component = drawn(DASHBOARD, { cols: 120 });
      const at = (window: unknown, want: number[], options: object, renders: number) => {
        resize(window);
        for (let i = 0; i < 2; i += 1) {
          assert.deepEqual(shape(component.render(200)), want, `${String(window)} rows`);
          assert.deepEqual(component.options, options, `${String(window)} rows`);
          assert.equal(component.renders, renders, `${String(window)} rows`);
        }
      };
      at(60, [120, 49], { maxWidthCells: 120 }, 1);
      at(37, [66, 27], { maxWidthCells: 66, maxHeightCells: 27 }, 4);
      at(24, [34, 14], { maxWidthCells: 34, maxHeightCells: 14 }, 7);
      at(undefined, [120, 49], { maxWidthCells: 120 }, 8);
      at(37, [66, 27], { maxWidthCells: 66, maxHeightCells: 27 }, 11);
    });
  });
});

test("in kitty a capped card keeps the width it asks for", () => {
  inWindow(37, () => {
    const component = drawn(DASHBOARD, { cols: 120 });
    component.render(200);
    assert.deepEqual(component.options, { maxWidthCells: 120, maxHeightCells: 27 });
  });
});

const BENT: Array<[string, (key: string, cols: number) => string[]]> = [
  ["missing", () => []],
  ["empty", (key) => [key]],
  ...["0", "00", "012", "256", "1000", "9".repeat(40), "-12", "+12", "12.5", "1e1", "0x1c", " 12", "12 ", "12px", "50%", "auto", "NaN", "١٢"].map(
    (value): [string, (key: string) => string[]] => [value, (key) => [key + value]],
  ),
  ["another key ending the same", (key, cols) => [`x${key}${cols}`]],
  ["the key in capitals", (key, cols) => [`${key.toUpperCase()}${cols}`]],
  ["a bad count before a good one", (key, cols) => [`${key}0`, `${key}${cols}`]],
];

for (const images of ["kitty", "iterm2"]) {
  for (const [name, param] of BENT) {
    test(`a column count Tiles cannot read (${name.slice(0, 30)}) draws the picture in ${images}, never the text`, () => {
      withPi({ images, param }, () => {
        inWindow(37, () => {
          const component = drawn(STACKED, { cols: 72, title: "T" });
          assert.equal(component.render(200).length, 27, "capped, though it is under 30 columns");
          assert.deepEqual(component.options, { maxWidthCells: 72, maxHeightCells: 27 });
          assert.equal(component.renders, 2);
        });
        inWindow(60, () => {
          const component = drawn(STACKED, { cols: 72, title: "T" });
          assert.deepEqual(component.render(200), onMain(STACKED, 72), "a card that fits");
          assert.deepEqual(component.options, { maxWidthCells: 72 });
        });
      });
    });
  }
}

test("the text says why under the title and names no command, on every platform", () => {
  const saved = cacheWith(STACKED);
  const bin = fakeTiles("").tiles;
  for (const platform of ["darwin", "linux", "win32"]) {
    having(process, "platform", platform, () =>
      having(process.env, "PATH", join(bin, ".."), () =>
        having(process.env, "TILES_CACHE_DIR", saved.cache, () =>
          inWindow(24, () => {
            const rows = drawn(STACKED, { cols: 72, card: "a1b2c3", title: "Our year" }, saved).render(200);
            assert.deepEqual(rows, ["Our year", SHORT], platform);
            for (const row of rows) assert.doesNotMatch(row, /tiles|a1b2c3|`|\$|!/, platform);
          }),
        ),
      ),
    );
  }
});

test("the text's title is the card's, cleaned, else the result's first line", () => {
  const said = (title: unknown) => {
    let lines: string[] = [];
    inWindow(24, () => (lines = drawn(STACKED, { cols: 72, title }, undefined, "Drew card a1b2c3.\nmore").render(80)));
    return lines;
  };
  assert.deepEqual(said("Our\u001b]52;c;x\u0007 ‮year\r\n\u0000​"), ["Our]52;c;x year", SHORT]);
  for (const none of ["", "  ", "\u001b‮\u0007", undefined, null, 7, {}]) assert.deepEqual(said(none), ["Drew card a1b2c3.", SHORT], String(none));
});

test("every row of the text stays within the pane, whole clause or none", () => {
  const columns = (row: string) => visibleWidth(visible(row));
  for (const title of ["T", "Revenue by month ".repeat(20), "週報の売上".repeat(20), "Café sales ".repeat(20), ""]) {
    for (let width = -1; width <= 100; width += 1) {
      const rows = tooShort(title, ansiTheme, width);
      assert.equal(rows.length, width >= 31 ? 2 : 1, `${width} columns`);
      for (const row of rows) assert.ok(columns(row) <= Math.max(0, width), `${width} columns: ${visible(row)}`);
    }
  }
  assert.equal(visible(tooShort("週報の売上", ansiTheme, 5)[0]), "週報…");
  assert.equal(visible(tooShort("T", ansiTheme, 31)[1]), SHORT);
});

/** Pi's theme, with the panel's background as a mark around each row. */
const panelTheme = { ...plainTheme, bg: (role: string, t: string) => `<${role}>${t}</${role}>` };

/** The rows of a tool's call and result, as Pi 1.0.0's tool-execution.js
 * composes them: in one Box, or with renderShell "self", which it reads just
 * before it calls the renderers, in a plain container under one empty row. A
 * Pi that does not know renderShell (`knows` false) never reads it. */
function shell(tool: any, args: unknown, result?: any, width = 80, knows = true, outputPad?: unknown): string[] {
  const context = { state: {}, isPartial: result === undefined, isError: result?.isError ?? false, ...(outputPad === undefined ? {} : { outputPad }) };
  const role = context.isPartial ? "toolPendingBg" : context.isError ? "toolErrorBg" : "toolSuccessBg";
  const self = knows && tool.renderShell === "self";
  const parts = [tool.renderCall(args, panelTheme, context)];
  if (result !== undefined) parts.push(tool.renderResult(result, { isPartial: false }, panelTheme, context));
  if (self) return ["", ...parts.flatMap((p) => p.render(width))];
  const box = new Box(typeof outputPad === "number" ? outputPad : 1, 1, (t: string) => panelTheme.bg(role, t));
  parts.forEach((p) => box.addChild(p));
  return ["", ...box.render(width)];
}

/** What Pi 1.0.0 paints of a picture whose first row is above the view, by
 * the walk at the end of paintBox in pi-tui's layout.js: the rows hidden and
 * shown, or null for a blank. */
function cropped(lines: string[], scrollTop: number, height: number) {
  for (let row = scrollTop - 1; row >= 0; row -= 1) {
    const rows = /\u001b_G[^;]*\br=(\d+)/.exec(lines[row] ?? "")?.[1];
    if (rows !== undefined) {
      const hidden = scrollTop - row;
      return hidden < Number(rows) ? { hidden, shown: Math.min(height, Number(rows) - hidden) } : null;
    }
    if (lines[row] !== "") return null;
  }
  return null;
}

/** A tool registered with `env`, and a result with a saved card. */
function carded(env: Record<string, string> = { TILES_DRAW: "image" }) {
  const registered: any[] = [];
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, { ...fakeTiles(""), env, tools: lookups });
  const { path } = cacheWith(png(976, 704));
  return { tools: registered, tool: registered[0], card: { content: [{ type: "text", text: "Tiles drew it." }], details: { png: path, cols: 61, title: "T" } } };
}

const signups = { title: "Signups", form: "bar" };

// Pi 1.0.0's walk back to a picture stops at the first row that is not empty, and a
// panel's rows are padded, so in the panel the card went blank from its second
// hidden row on.
test("a card whose first rows are above the view is cropped by Pi 1.0.0, at every row of it", () => {
  const { tool, card } = carded();
  const inside = shell(tool, signups, card, 80, false);
  const top = inside.findIndex((l) => l.includes("\u001b_G"));
  assert.deepEqual(cropped(inside, top + 1, 10), { hidden: 1, shown: 10 }, "in the panel one row hidden is cropped");
  assert.equal(cropped(inside, top + 2, 10), null, "and two are blank");
  const lines = shell(tool, signups, card);
  const first = lines.findIndex((l) => l.includes("\u001b_G"));
  const rows = 22;
  for (let hidden = 1; hidden < rows; hidden += 1) {
    assert.deepEqual(cropped(lines, first + hidden, 10), { hidden, shown: Math.min(10, rows - hidden) }, `${hidden} rows hidden`);
  }
  assert.equal(cropped(lines, first + rows, 10), null, "gone once it is wholly above");
  assert.ok(lines[first].startsWith("\u001b_G"), "no background before the picture");
  assert.deepEqual(lines.slice(first + 1), Array(rows - 1).fill(""), "nor on any row under it");
});

test("the call's row keeps its panel, and a refusal, a missing card and a pending call are drawn to the byte as Pi's panel draws them", () => {
  const { tool, card } = carded();
  const own = { renderCall: (a: unknown, th: unknown) => tool.renderCall(a, th), renderResult: (r: unknown, o: unknown, th: unknown) => tool.renderResult(r, o, th) };
  const refusal = { content: [{ type: "text", text: "form: nope\u001b[2J" }], isError: true };
  const gone = { content: [{ type: "text", text: "Drew it." }], details: { png: "/c/cards/a1b2c3.png" } };
  for (const result of [undefined, refusal, gone]) {
    assert.deepEqual(shell(tool, signups, result), shell(own, signups, result));
  }
  assert.ok(shell(tool, signups, refusal).join().includes("form: nope[2J"), "the refusal is there, cleaned");
  const lines = shell(tool, signups, card);
  const panel = lines.slice(1, 4);
  assert.ok(panel.every((l) => l.startsWith("<toolSuccessBg>") && l.endsWith("</toolSuccessBg>")));
  assert.ok(panel[1].includes("tiles Signups \u00b7 bar"));
  assert.ok(lines[4].startsWith("\u001b_G"));
});

test("a redraw after a pending call, and after a second result, holds each row once", () => {
  const { tool, card } = carded();
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  const context: any = { state: {}, isPartial: true, isError: false };
  assert.equal(tool.renderShell, "self");
  tool.renderCall(signups, panelTheme, context);
  context.isPartial = false;
  context.isError = true;
  for (let i = 0; i < 3; i += 1) {
    assert.equal(tool.renderShell, "self");
    const call = tool.renderCall(signups, panelTheme, context);
    const said = tool.renderResult(refusal, {}, panelTheme, context);
    const rows = [...call.render(80), ...said.render(80)];
    assert.equal(rows.filter((l: string) => l.includes("form: nope")).length, 1);
    assert.equal(rows.length, 4);
  }
  context.isError = false;
  assert.equal(tool.renderShell, "self");
  const call = tool.renderCall(signups, panelTheme, context);
  assert.equal([...call.render(80), ...tool.renderResult(card, {}, panelTheme, context).render(80)].length, 3 + 22);
});

/** Runs `body` and gives how many times it read a file with readFileSync. */
function readsIn(body: () => void): number {
  const real = fs.readFileSync;
  let reads = 0;
  fs.readFileSync = ((...args: Parameters<typeof real>) => {
    reads += 1;
    return real(...args);
  }) as typeof real;
  syncBuiltinESMExports();
  try {
    body();
  } finally {
    fs.readFileSync = real;
    syncBuiltinESMExports();
  }
  return reads;
}

/** A tool's row as Pi 1.7.0's tool-execution.js keeps it: each update reads
 * renderShell, then calls the renderers again, each with the component it
 * returned last as `lastComponent`; a Pi invalidate() (a resize, new cell
 * sizes) first invalidates the components on screen. Gives the rows drawn. */
function piRow(tool: any, args: unknown, result: any) {
  const state = {};
  let call: any;
  let said: any;
  return (width: number, invalidate = false) => {
    if (invalidate) [call, said].forEach((c) => c?.invalidate());
    void tool.renderShell;
    const context = (lastComponent: unknown) => ({ state, isPartial: false, isError: false, lastComponent });
    call = tool.renderCall(args, panelTheme, context(call));
    said = tool.renderResult(result, { expanded: false, isPartial: false }, panelTheme, context(said));
    return ["", ...call.render(width), ...said.render(width)];
  };
}

test("redraws of an unchanged card build one picture and read its file once", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    const made = pi.made;
    const want = shell(tool, signups, card);
    const row = piRow(tool, signups, card);
    const reads = readsIn(() => {
      for (let i = 0; i < 10; i += 1) assert.deepEqual(row(80, i % 2 === 1), want, `redraw ${i}`);
    });
    assert.deepEqual({ built: pi.made - made - 1, reads }, { built: 1, reads: 1 }, "the row's one picture, past the one it is checked against");
  });
});

test("a resize draws the row's one picture again, and a changed file, card or width builds a new one", () => {
  const { tool, card } = carded();
  const { path } = cacheWith(png(976, 704));
  inWindow(60, (resize) => {
    const row = piRow(tool, signups, card);
    const counted = (body: () => void) => {
      const made = pi.made;
      const reads = readsIn(body);
      return { built: pi.made - made, reads };
    };
    const fresh = (result: any, width = 80) => shell(tool, signups, result, width);
    let rows: string[] = [];
    assert.deepEqual(counted(() => (rows = row(80))), { built: 1, reads: 1 });
    assert.deepEqual(rows, fresh(card));
    for (const [window, pane] of [[37, 80], [24, 80], [24, 120], [60, 120], [undefined, 64]] as const) {
      resize(window);
      assert.deepEqual(counted(() => (rows = row(pane, true))), { built: 0, reads: 0 }, `${String(window)} rows, pane ${pane}`);
      assert.deepEqual(rows, fresh(card, pane), `${String(window)} rows, pane ${pane}`);
    }
    resize(37);
    // Tiles saves a card as a new file renamed into place (tiles-mcp's
    // Cache::place), so a card written again is a new file.
    const replace = (file: Buffer) => {
      writeFileSync(`${card.details.png}.tmp`, file);
      renameSync(`${card.details.png}.tmp`, card.details.png);
    };
    replace(DASHBOARD);
    const changed = piRow(tool, signups, card);
    changed(80);
    assert.deepEqual(counted(() => (rows = changed(80))), { built: 0, reads: 0 });
    replace(STACKED);
    assert.deepEqual(counted(() => (rows = changed(80))), { built: 1, reads: 1 }, "a changed file");
    assert.deepEqual(rows, fresh(card));
    const other = { ...card, details: { ...card.details, png: path } };
    const again = (result: any) => {
      const state = {};
      const last = tool.renderResult(card, {}, panelTheme, { state, isPartial: false, isError: false });
      return counted(() => (rows = tool.renderResult(result, {}, panelTheme, { state, isPartial: false, isError: false, lastComponent: last }).render(80)));
    };
    assert.deepEqual(again(other), { built: 1, reads: 1 }, "a new card");
    assert.deepEqual(again({ ...card, details: { ...card.details, cols: 40 } }), { built: 1, reads: 1 }, "new columns");
    assert.deepEqual(again({ ...card, details: { ...card.details, title: "U" } }), { built: 1, reads: 1 }, "a new title");
    assert.deepEqual(again(card), { built: 0, reads: 0 }, "the same card");
  });
});

test("a component Pi hands back that is not the card's own is never reused", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    const context = (lastComponent: unknown) => ({ state: {}, isPartial: false, isError: false, lastComponent });
    for (const last of [line("t"), stack([]), new Image(readFileSync(card.details.png).toString("base64"), "image/png", {}, { maxWidthCells: 61 }), { render: () => ["x"], invalidate() {} }]) {
      const made = pi.made;
      const component = tool.renderResult(card, {}, panelTheme, context(last));
      assert.notEqual(component, last);
      assert.equal(pi.made - made, 1);
    }
    const ours = tool.renderResult(card, {}, plainTheme, context(undefined));
    assert.notEqual(tool.renderResult(card, {}, panelTheme, context(ours)), ours, "drawn in another theme");
    const inPanel = tool.renderResult(card, {}, panelTheme, { ...context(undefined), state: { tilesPanel: new Box(1, 1, (t: string) => t) } });
    assert.notEqual(tool.renderResult(card, {}, panelTheme, context(inPanel)), inPanel, "drawn inside the panel, now outside it");
  });
});

test("a card file gone since the last draw is the result's line, not the old picture", () => {
  const { tool, card } = carded();
  const context = (lastComponent: unknown) => ({ state: {}, isPartial: false, isError: false, lastComponent });
  const last = tool.renderResult(card, {}, panelTheme, context(undefined));
  rmSync(card.details.png);
  assert.deepEqual(tool.renderResult(card, {}, panelTheme, context(last)).render(80), ["Tiles drew it."]);
});

// Tiles itself renames a new file into place, but anything else may write the
// card's own path again. The rewrite has another size, so its status differs
// even within one tick of the file's clock.
test("a card file rewritten in place builds a new picture on the next redraw", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    const row = piRow(tool, signups, card);
    row(80);
    const counted = (body: () => void) => {
      const made = pi.made;
      const reads = readsIn(body);
      return { built: pi.made - made, reads };
    };
    let rows: string[] = [];
    assert.deepEqual(counted(() => row(80)), { built: 0, reads: 0 }, "unchanged, it is reused");
    writeFileSync(card.details.png, Buffer.concat([png(1152, 3168), Buffer.alloc(8)]));
    assert.deepEqual(counted(() => (rows = row(80))), { built: 1, reads: 1 }, "rewritten in place");
    assert.deepEqual(rows, shell(tool, signups, card), "drawn from the new file");
    assert.deepEqual(counted(() => row(80)), { built: 0, reads: 0 }, "and that picture is reused after");
  });
});

/** Runs `body` with statSync giving `path`'s status with `change` added to
 * its fields, as another version of the file would have it. */
function statusIn(path: string, change: Partial<Record<"dev" | "ino" | "size" | "mtimeMs" | "ctimeMs", number>>, body: () => void) {
  const real = fs.statSync;
  fs.statSync = ((...args: Parameters<typeof real>) => {
    const status = real(...args) as fs.Stats;
    if (args[0] !== path) return status;
    const moved = Object.assign(Object.create(Object.getPrototypeOf(status)), status);
    for (const [field, by] of Object.entries(change)) moved[field] += by;
    return moved;
  }) as typeof real;
  syncBuiltinESMExports();
  try {
    body();
  } finally {
    fs.statSync = real;
    syncBuiltinESMExports();
  }
}

// Each field of the file's status tells versions apart where the others may
// not: a rewrite within one tick of the file's clock leaves the times, one of
// the same size the size, and a new file renamed into place may reuse a freed
// inode, or sit on another device behind the same path.
test("a card file whose status differs in any one field builds a new picture", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    const counted = (body: () => void) => {
      const made = pi.made;
      const reads = readsIn(body);
      return { built: pi.made - made, reads };
    };
    for (const field of ["dev", "ino", "size", "mtimeMs", "ctimeMs"] as const) {
      const row = piRow(tool, signups, card);
      row(80);
      let seen = {};
      statusIn(card.details.png, {}, () => (seen = counted(() => row(80))));
      assert.deepEqual(seen, { built: 0, reads: 0 }, `${field}: the same status keeps the picture`);
      let rows: string[] = [];
      statusIn(card.details.png, { [field]: 1 }, () => (seen = counted(() => (rows = row(80)))));
      assert.deepEqual(seen, { built: 1, reads: 1 }, `${field} alone changed`);
      assert.deepEqual(rows, shell(tool, signups, card), `${field}: drawn from the file`);
    }
  });
});

// A Pi before 1.7.0 passes no lastComponent, so each render is the first.
test("a Pi that passes no lastComponent gets a new picture and a file read on every render", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    const made = pi.made;
    const reads = readsIn(() => {
      for (let i = 0; i < 5; i += 1) {
        tool.renderCall(signups, panelTheme, { state: {}, isPartial: false, isError: false });
        tool.renderResult(card, { expanded: false, isPartial: false }, panelTheme, { state: {}, isPartial: false, isError: false }).render(80);
      }
    });
    assert.deepEqual({ built: pi.made - made, reads }, { built: 5, reads: 5 });
  });
});

test("a call row that cannot be drawn leaves no panel for a refusal to vanish in", () => {
  const { tool } = carded();
  const context: any = { state: {}, isPartial: false, isError: true };
  assert.equal(tool.renderShell, "self");
  tool.renderCall(signups, panelTheme, context);
  assert.equal(tool.renderShell, "self");
  assert.throws(() => tool.renderCall(signups, { ...panelTheme, bold: () => { throw new Error("theme"); } }, context));
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  assert.deepEqual(tool.renderResult(refusal, {}, panelTheme, context).render(80), ["form: nope"]);
});

test("where Pi gives no context or background, the rows are plain and none is lost", () => {
  const { tool } = carded();
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  for (const [theme, context] of [[panelTheme, undefined], [panelTheme, {}], [plainTheme, { state: {}, isError: true }]] as const) {
    assert.equal(tool.renderShell, "self");
    assert.deepEqual(tool.renderCall(signups, theme, context).render(80), ["tiles Signups \u00b7 bar"]);
    assert.deepEqual(tool.renderResult(refusal, {}, theme, context).render(80), ["form: nope"]);
  }
});

// types.d.ts types renderShell and extensions.md does not name it, so a Pi may
// ignore it: then Pi's own panel is the only one.
test("a Pi that ignores renderShell draws one panel, its own, and every row as before the change", () => {
  const { tool, card } = carded();
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  for (const result of [undefined, refusal, card]) {
    const lines = shell(tool, signups, result, 80, false);
    const role = result === undefined ? "toolPendingBg" : result === refusal ? "toolErrorBg" : "toolSuccessBg";
    assert.ok(lines.slice(1).every((l) => l.startsWith(`<${role}>`) && l.split(`<${role}>`).length === 2), "one background to a row");
    assert.equal(lines.filter((l) => l.includes("tiles Signups \u00b7 bar")).length, 1);
    assert.equal(lines.length, 1 + 2 + 1 + (result === undefined ? 0 : result === refusal ? 1 : 22));
  }
});

test("a read of renderShell that no call follows at once does not count as Pi honouring it", async () => {
  const { tool } = carded();
  const context = { state: {}, isPartial: false, isError: false };
  assert.equal({ ...tool }.renderShell, "self");
  await Promise.resolve();
  assert.deepEqual(tool.renderCall(signups, panelTheme, context).render(80), ["tiles Signups \u00b7 bar"]);
  assert.equal(tool.renderShell, "self");
  assert.equal(tool.renderCall(signups, panelTheme, context).render(80).length, 3);
  assert.deepEqual(tool.renderCall(signups, panelTheme, context).render(80), ["tiles Signups \u00b7 bar"], "one read, one call");
});

test("a Pi that keeps a copy of the tool shows every row, plain", () => {
  const { tool, card } = carded();
  const copy = { ...tool };
  tool.renderCall(signups, panelTheme, {});
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  assert.deepEqual(shell(copy, signups, refusal), ["", "tiles Signups \u00b7 bar", "form: nope"]);
  const lines = shell(copy, signups, card);
  assert.equal(lines[1], "tiles Signups \u00b7 bar");
  assert.ok(lines[2].startsWith("\u001b_G"));
});

/** The kitty controls of the picture in these rows: its columns and rows. */
const drawnAt = (lines: string[]) => /c=(\d+),r=(\d+)/.exec(lines.find((l) => l.includes("\u001b_G")) ?? "")?.slice(1, 3).join("x");

// Pi's panel gives the picture the pane less two columns; the own row is drawn
// at the whole pane, so the picture takes the two off itself. Each picture is
// asked for at 61 columns, and Pi leaves two more of its width. `text` names
// the windows that leave it under 30 columns, and the first pane where it is
// taller than their share (7, 14 and 27 rows): the one of 61 by 22 cells is 7
// rows at 20 columns and 8 at 21, so from pane 25 in 14 rows it is the text.
test("the picture is as wide and as tall as in Pi's panel, in every pane and window", () => {
  for (const [name, file, text] of [
    ["61x22", png(976, 704), { 14: 25 }],
    ["120x49", DASHBOARD, { 14: 23 }],
    ["72x99", STACKED, { 14: 19, 24: 33, 37: 59 }],
  ] as Array<[string, Buffer, Record<number, number>]>) {
    const { tool, card } = carded();
    const { path } = cacheWith(file);
    const result = { ...card, details: { ...card.details, png: path } };
    for (const window of [undefined, 14, 24, 37, 60]) {
      inWindow(window, () => {
        for (let pane = 1; pane <= 140; pane += 1) {
          const at = `${name}, pane ${pane}, window ${window}`;
          const inside = shell(tool, signups, result, pane, false);
          const own = shell(tool, signups, result, pane);
          if (window !== undefined && pane >= text[window]) {
            const said = pane - 2 < SHORT.length ? ["T"] : ["T", SHORT];
            assert.deepEqual(own.slice(4), said.map((row) => ` ${row}`), at);
            assert.deepEqual(inside.slice(3, -1), said.map((row) => `<toolSuccessBg> ${row.padEnd(pane - 2)} </toolSuccessBg>`), at);
            continue;
          }
          assert.ok(drawnAt(inside), at);
          assert.equal(drawnAt(own), drawnAt(inside), at);
        }
      });
    }
  }
});

// Worked by hand from a 9x18 cell: 976x704 is 60 columns by 21.6 rows in a
// pane of 64, and 56 by 20.2 in one of 60.
test("the own row draws the picture four columns inside the pane, in its own shape", () => {
  const { tool, card } = carded();
  inWindow(60, () => {
    assert.equal(drawnAt(shell(tool, signups, card, 64)), "60x22");
    assert.equal(drawnAt(shell(tool, signups, card, 60)), "56x20");
  });
});

test("a Pi that ignores renderShell gives the picture its own panel's width, with no more taken off", () => {
  const { tool, card } = carded();
  const inside = shell(tool, signups, card, 64, false);
  assert.equal(drawnAt(inside), "60x22");
});

test("a theme whose background throws gives the plain row and the refusal", () => {
  const { tool } = carded();
  const theme = { ...plainTheme, bg: (role: string) => { throw new Error(role); } };
  const context: any = { state: {}, isPartial: false, isError: true };
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  assert.equal(tool.renderShell, "self");
  assert.deepEqual(tool.renderCall(signups, theme, context).render(80), ["tiles Signups \u00b7 bar"]);
  assert.deepEqual(tool.renderResult(refusal, {}, theme, context).render(80), ["form: nope"]);
});

test("the panel's background is called on its theme", () => {
  const { tool } = carded();
  class Themed {
    mark = "#";
    fg = (_r: string, t: string) => t;
    bold = (t: string) => t;
    bg(role: string, t: string) {
      return `${this.mark}${role}${t}`;
    }
  }
  assert.equal(tool.renderShell, "self");
  const rows = tool.renderCall(signups, new Themed(), { state: {}, isPartial: false, isError: false }).render(80);
  assert.ok(rows.length === 3 && rows.every((r: string) => r.startsWith("#toolSuccessBg")));
});

test("a partial result that is an error is still pending, as in Pi's panel", () => {
  const { tool } = carded();
  assert.equal(tool.renderShell, "self");
  const rows = tool.renderCall(signups, panelTheme, { state: {}, isPartial: true, isError: true }).render(80);
  assert.ok(rows.every((r: string) => r.startsWith("<toolPendingBg>")));
});

// Pi 1.7.0 gives its panel the columns the user's outputPad setting names, and
// renderers that draw their own shell apply it themselves.
test("the panel and the picture take the padding the user set, as Pi's own panel does", () => {
  const { tool, card } = carded();
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  const plain = { renderCall: (a: unknown, th: unknown) => tool.renderCall(a, th), renderResult: (r: unknown, o: unknown, th: unknown) => tool.renderResult(r, o, th) };
  for (const pad of [0, 1, 2, 5, 40]) {
    for (const result of [undefined, refusal]) {
      assert.deepEqual(shell(tool, signups, result, 80, true, pad), shell(plain, signups, result, 80, false, pad), `padding ${pad}`);
    }
    for (let pane = 20; pane <= 80; pane += 1) {
      assert.equal(drawnAt(shell(tool, signups, card, pane, true, pad)), drawnAt(shell(tool, signups, card, pane, false, pad)), `padding ${pad}, pane ${pane}`);
    }
  }
});

test("an odd or missing padding is one column, as in Pi 1.0.0", () => {
  const { tool, card } = carded();
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  const usual = [shell(tool, signups, refusal), shell(tool, signups, card)];
  for (const pad of [null, -1, 1.5, NaN, Infinity, 1e9, 41, 81, "2", [2], {}]) {
    assert.deepEqual([shell(tool, signups, refusal, 80, true, pad), shell(tool, signups, card, 80, true, pad)], usual, String(pad));
  }
});

/** Draws the rows under the call's panel of one card too tall for the window. */
function stackedCard() {
  const { tool, card } = carded();
  const { path } = cacheWith(STACKED);
  return (pad?: unknown, pane = 80, title: unknown = "Our year") => {
    const result = { ...card, details: { ...card.details, png: path, cols: 72, title } };
    return shell(tool, signups, result, pane, true, pad).slice(4);
  };
}

test("every row outside the panel starts at the padding the panel has, within the pane", () => {
  const stacked = stackedCard();
  for (const pad of [0, 1, 2, 5]) {
    const lead = " ".repeat(pad);
    inWindow(37, () => assert.deepEqual(stacked(pad), [`${lead}Our year`, `${lead}Window too short for this card.`], `padding ${pad}`));
    pi.images = null;
    try {
      inWindow(37, () => {
        const rows = stacked(pad);
        assert.equal(rows.length, 1);
        assert.ok(rows[0].startsWith(`${lead}IMAGE image/png`), `no pictures, padding ${pad}: ${rows[0]}`);
        assert.ok(stacked(pad, 1)[0].startsWith("IMAGE image/png"), "a pane with no room for the padding has none");
      });
    } finally {
      pi.images = "kitty";
    }
  }
  inWindow(4, () => {
    for (let pane = 1; pane <= 140; pane += 1) {
      for (const pad of [0, 1, 2, 5]) {
        for (const row of stacked(pad, pane).filter((r) => !r.includes("\u001b_G"))) assert.ok(row.length <= pane, `pane ${pane}, padding ${pad}`);
      }
    }
  });
});

test("the picture is not moved by the padding", () => {
  const { tool, card } = carded();
  for (const pad of [0, 1, 2, 5]) {
    const lines = shell(tool, signups, card, 80, true, pad);
    const top = lines.findIndex((l) => l.includes("\u001b_G"));
    assert.ok(lines[top].startsWith("\u001b_G"));
    assert.ok(lines.slice(top + 1).every((l) => l === ""));
    pi.images = "iterm2";
    try {
      const rows = shell(tool, signups, card, 80, true, pad).slice(4);
      assert.ok(rows.slice(0, -1).every((l) => l === ""), "iTerm2's picture stands on the last row");
      assert.ok(rows.at(-1)!.includes("\u001b]1337;File=") && !rows.at(-1)!.startsWith(" "));
    } finally {
      pi.images = "kitty";
    }
  }
});

test("a title cut at the pane's edge ends in an ellipsis, one that fits does not", () => {
  const at = (title: string, width: number) => tooShort(title, plainTheme, width)[0];
  assert.equal(at("Our year", 8), "Our year");
  assert.equal(at("Our year", 7), "Our ye…", "the ellipsis takes one column, as pi-tui counts it");
  assert.equal(at("Our year", 5), "Our…", "no space before it");
  assert.equal(at("x".repeat(300), 40), `${"x".repeat(39)}…`);
  assert.equal(at("Café sales", 9), "Café sal…");
  assert.equal(at("週報週報", 6), "週報…");
  assert.equal(at("Our year", 2), "Ou", "no room for it");
  assert.equal(at("Our year", 0), "");
  assert.equal(at("Our‮ year", 8), "Our year", "the bidi control is no reason to cut");
  for (let width = 0; width <= 60; width += 1) assert.ok(at("Our year in charts", width).length <= width);
});

test("a call row cut at the pane's edge ends in an ellipsis, one that fits does not", () => {
  const { tool } = carded();
  const call = (args: unknown, width: number, theme: unknown = plainTheme) => tool.renderCall(args, theme).render(width)[0];
  const long = { title: "Revenue by region and product line", form: "column" };
  assert.equal(call(long, 49), "tiles Revenue by region and product line \u00b7 column");
  assert.equal(call(long, 48), "tiles Revenue by region and product line \u00b7 colu\u2026");
  assert.equal(call(long, 40), "tiles Revenue by region and product lin\u2026");
  assert.equal(visible(call(long, 42, ansiTheme)), "tiles Revenue by region and product line\u2026", "no space before it, though a style starts between");
  assert.ok(call(long, 48, ansiTheme).endsWith("colu\u2026\u001b[39m"), "the ellipsis takes the cut text's style, which still closes");
  assert.equal(call({ title: "\u9031\u5831\u9031\u5831" }, 12), "tiles \u9031\u5831\u2026");
  assert.equal(call(long, 2), "ti", "no room for it");
  assert.equal(call(long, 0), "");
  for (let width = 0; width <= 60; width += 1) assert.ok(visibleWidth(visible(call(long, width, ansiTheme))) <= width, `width ${width}`);
  assert.deepEqual(line("form: nope, too many series").render(10), ["form: nop\u2026"], "a result's row is cut the same way");
});

// Pi's iTerm2 row holds the picture's whole base64 after its parameters, and
// the check runs on every frame, so a row is a picture's by how it starts:
// searching the whole row read the whole picture each frame.
test("a row is a picture's only when it starts with one, so a frame never searches the picture's data", () => {
  const data = "A".repeat(4096);
  assert.ok(isImageRow(`\u001b_Ga=T,f=100,q=2,C=1,c=61,r=12;${data}\u001b\\`), "kitty");
  assert.ok(isImageRow(`\u001b]1337;File=inline=1;width=61;height=auto:${data}\u0007`), "iTerm2, one row");
  assert.ok(isImageRow(`\u001b[11A\u001b]1337;File=inline=1;width=61;height=auto:${data}\u0007`), "iTerm2, after its cursor-up");
  for (const row of ["", "Our year", `Our year \u001b]1337;File=inline=1:${data}\u0007`, `Our year \u001b_Ga=T;${data}`, "\u001b[2J\u001b_Ga=T;x"]) {
    assert.ok(!isImageRow(row), JSON.stringify(row.slice(0, 24)));
  }
});

// Every place a card's text reaches the terminal feeds on the hostile corpus.
test("the hostile corpus as a title leaves no character that can drive the terminal", () => {
  const corpus = JSON.parse(readFileSync(new URL("../../fixtures/hostile/text.json", import.meta.url), "utf8")).entries as string[];
  assert.ok(corpus.length > 5);
  const stacked = stackedCard();
  inWindow(4, () => {
    for (const title of corpus) {
      for (const pane of [30, 50, 80]) {
        for (const row of stacked(1, pane, title)) {
          assert.ok(!row.includes("\u001b_G"), "the text, not the picture");
          assert.doesNotMatch(row, /[\p{Cc}\p{Cf}\u2028\u2029]/u, JSON.stringify([title, row]));
        }
      }
    }
  });
});

test("a hundred reads of renderShell queue one task, and a call in between still counts", async () => {
  const { tool } = carded();
  const real = globalThis.queueMicrotask;
  let queued = 0;
  globalThis.queueMicrotask = (task) => {
    queued += 1;
    real(task);
  };
  try {
    const context = { state: {}, isPartial: false, isError: false };
    for (let i = 0; i < 100; i += 1) assert.equal(tool.renderShell, "self");
    assert.equal(tool.renderCall(signups, panelTheme, context).render(80).length, 3);
    assert.equal(tool.renderShell, "self");
    assert.equal(queued, 1);
    await Promise.resolve();
    assert.deepEqual(tool.renderCall(signups, panelTheme, context).render(80), ["tiles Signups \u00b7 bar"], "the turn is over");
    assert.equal(tool.renderShell, "self");
    assert.equal(queued, 2);
  } finally {
    globalThis.queueMicrotask = real;
  }
});

test("the block route and the lookup tools keep Pi's own panel", () => {
  const { tools, tool, card } = carded({ TILES_DRAW: "block" });
  assert.equal("renderShell" in tool, false);
  const context = { state: {}, isPartial: false, isError: false };
  assert.deepEqual(tool.renderCall(signups, panelTheme, context).render(80), ["tiles Signups \u00b7 bar"]);
  assert.deepEqual(tool.renderResult(card, {}, panelTheme, context).render(80), []);
  for (const other of [...tools.slice(1), ...carded().tools.slice(1)]) assert.equal("renderShell" in other, false, other.name);
});

test("the text route keeps Pi's own panel, with the call, the card's one line and a refusal inside it", () => {
  const { tools, tool, card } = carded({ TILES_DRAW: "text" });
  const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
  const panelled = (role: string, rows: string[]) => ["", ...["", ...rows, ""].map((row) => `<${role}> ${row.padEnd(78)} </${role}>`)];
  for (const other of tools) assert.equal("renderShell" in other, false, other.name);
  having(pi, "images", null, () => {
    assert.deepEqual(shell(tool, signups), panelled("toolPendingBg", ["tiles Signups \u00b7 bar"]));
    assert.deepEqual(shell(tool, signups, card), panelled("toolSuccessBg", ["tiles Signups \u00b7 bar", "Tiles drew it."]));
    assert.deepEqual(shell(tool, signups, refusal), panelled("toolErrorBg", ["tiles Signups \u00b7 bar", "form: nope"]));
  });
});

// Terminal.app: `tiles run` gives Pi the text route and pi-tui knows no
// picture there, so its Image would print its fallback, "[Image: ...]", under
// the call. The result's first line stands in its place, dim, as for a card
// that cannot be read; the card itself is in the companion window.
test("on the text route where Pi shows no pictures, the result is its first line and no picture is made", () => {
  const { tool, card } = carded({ TILES_DRAW: "text" });
  const said = { ...card, content: [{ type: "text", text: 'Tiles drew "Signups" as a bar card (id a1b2c3, 34x14 cells).\nIt is in the Tiles window beside this terminal.' }] };
  const roles = { fg: (role: string, t: string) => `{${role}}${t}`, bold: (t: string) => t };
  having(pi, "images", null, () => {
    const made = pi.made;
    const rows = tool.renderResult(said, {}, roles, { state: {}, isPartial: false, isError: false }).render(80);
    assert.deepEqual(rows, ['{dim}Tiles drew "Signups" as a bar card (id a1b2c3, 34x14 cells).']);
    assert.equal(pi.made, made, "no Image was made");
    const refusal = { content: [{ type: "text", text: "form: nope" }], isError: true };
    const refused = tool.renderResult(refusal, {}, roles, { state: {}, isPartial: false, isError: true }).render(80);
    assert.deepEqual(refused, ["{warning}form: nope"], "a refusal keeps its warning");
    for (const width of [10, 40, 200]) {
      for (const row of shell(tool, signups, said, width)) assert.doesNotMatch(row, /IMAGE|\u001b_G|\u001b\]1337/, `width ${width}`);
    }
  });
});

// Rex answers no kitty query on the text route, yet pi-tui draws kitty
// graphics there (TERM_PROGRAM=rex), so Pi's own picture stays; so does
// iTerm2's, wherever pi-tui reports it.
for (const images of ["kitty", "iterm2"]) {
  test(`on the text route where Pi draws ${images} pictures, the card is still Pi's picture`, () => {
    const { tool, card } = carded({ TILES_DRAW: "text" });
    having(pi, "images", images, () => {
      const rows = shell(tool, signups, card);
      const mark = images === "kitty" ? "\u001b_G" : "\u001b]1337;File=";
      assert.equal(rows.filter((row) => row.includes(mark)).length, 1, rows.join("\n"));
      assert.ok(!rows.some((row) => row.includes("Tiles drew it.")), "no line in its place");
    });
  });
}

// A pi-tui that does not export getCapabilities cannot say whether it draws
// pictures (Pi's loader then hands the extension undefined for it), so the
// card stays Pi's Image, as before the text route asked: no throw, and Rex
// keeps its picture.
test("on the text route, a pi-tui without getCapabilities keeps Pi's picture", () => {
  const { tool, card } = carded({ TILES_DRAW: "text" });
  exportCapabilities(false);
  try {
    for (const images of ["kitty", null]) {
      having(pi, "images", images, () => {
        const rows = shell(tool, signups, card);
        const mark = images === "kitty" ? "\u001b_G" : "IMAGE image/png ";
        assert.equal(rows.filter((row) => row.includes(mark)).length, 1, rows.join("\n"));
      });
    }
  } finally {
    exportCapabilities(true);
  }
});

test("on the image route, a Pi that shows no pictures still gets the Image, as before", () => {
  const { tool, card } = carded({ TILES_DRAW: "image" });
  having(pi, "images", null, () => {
    const rows = shell(tool, signups, card);
    assert.equal(rows.filter((row) => row.trimStart().startsWith("IMAGE image/png ")).length, 1, rows.join("\n"));
  });
});

test("where the wrapper draws, the result shows nothing and the card goes in the reply", async () => {
  const dir = mkdtempSync(join(tmpdir(), "tiles-pi-block-"));
  mkdirSync(join(dir, "cards"));
  const card = join(dir, "cards", "a1b2c3.png");
  writeFileSync(card, "png");
  const registered: any[] = [];
  const spec = { ...fakeTiles(""), env: { TILES_DRAW: "block" } };
  tiles({ registerTool: (t: any) => registered.push(t), on: () => {}, registerCommand: () => {} }, spec);
  const theme = { fg: (_r: string, t: string) => t, bold: (t: string) => t };
  const ok = { content: [{ type: "text", text: "Drew it.\n```tiles\n[tile:a1b2c3:1/2]\n```" }], details: { png: card, cols: 52 } };
  assert.deepEqual(registered[0].renderResult(ok, {}, theme).render(300), []);
  const failed = { content: [{ type: "text", text: "form: nope" }], isError: true };
  assert.deepEqual(registered[0].renderResult(failed, {}, theme).render(300), ["form: nope"], "a refusal still shows");
});

test("only a saved card's path is read", () => {
  assert.equal(isCardPath("/c/cards/a1b2c3.png"), true);
  assert.equal(isCardPath("cards/a1b2c3.png"), false);
  assert.equal(isCardPath("/c/cards/../../etc/a1b2c3.png.txt"), false);
  assert.equal(isCardPath("/home/u/.ssh/id_ed25519"), false);
  assert.equal(readCard("/nonexistent/cards/a1b2c3.png"), null);
});

test("no text Pi shows a person or sends a model names a file under a home folder", async () => {
  // What the extension says itself: tiles' own texts are the fake's here.
  const home = join(mkdtempSync(join(scratch, "home-")), "home", "mira-quill");
  mkdirSync(home, { recursive: true });
  const bin = join(home, "tiles");
  const spec = (script?: string): ToolSpec => {
    if (script !== undefined) {
      writeFileSync(bin, `#!/bin/sh\n${script}\n`);
      chmodSync(bin, 0o755);
    }
    return { name: "tiles_chart", description: "d", inputSchema: { type: "object" }, instructions: "use tiles", tiles: bin, env: { TILES_DRAW: "image" } };
  };
  const card = join(home, "cards", "a1b2c3.png");
  const drawn = JSON.stringify({ ok: true, card: "a1b2c3", png: card, title: "T", form: "bar", cols: 40, rows: 12, text: "Tiles drew" });
  const theme = { fg: (_r: string, t: string) => t, bold: (t: string) => t };
  const said: string[] = [];
  const drive = async (s: ToolSpec) => {
    const registered: any[] = [];
    const handlers: Record<string, Function> = {};
    const commands: Record<string, any> = {};
    tiles({ registerTool: (t: any) => registered.push(t), registerCommand: (n: string, c: any) => (commands[n] = c), on: (n: string, h: Function) => (handlers[n] = h) }, s);
    const tool = registered[0];
    const result = await tool.execute("id", { v: 1 }, undefined);
    said.push(tool.description, ...result.content.map((c: any) => c.text));
    said.push(...tool.renderCall({ title: "T", form: "bar" }, theme).render(80), ...tool.renderResult(result, {}, theme).render(80));
    await commands.theme.handler("", { ui: { notify: (m: string) => said.push(m) } });
    const event = { systemPromptOptions: { sections: {} as Record<string, string> } };
    handlers.before_agent_start(event);
    said.push(...Object.values(event.systemPromptOptions.sections));
  };
  await drive(spec());
  await drive(spec(`[ "$1" = card ] || { echo '* obsidian'; exit 0; }\nprintf '%s' '${drawn}'`));
  await drive(spec("exit 1"));
  chmodSync(bin, 0o644);
  await drive(spec());
  const gone = new AbortController();
  gone.abort();
  writeFileSync(bin, "#!/bin/sh\nsleep 5\n");
  chmodSync(bin, 0o755);
  const stopped = await runTiles(spec(), { v: 1 }, gone.signal);
  said.push(stopped.ok ? "ran" : stopped.error);
  for (const why of ["not found (ENOENT)", "no permission to run it (EACCES)"]) {
    assert.equal(said.filter((t) => t === `cannot run tiles: ${why}`).length, 3, `${why}: the model, the row and /theme`);
  }
  assert.ok(said.includes("cannot run tiles: The operation was aborted"));
  assert.ok(said.some((t) => t.includes("Tiles drew")));
  for (const text of said) {
    assert.ok(!/mira-quill|\/home\/|\/Users\/|~\/|\$HOME|%USERPROFILE%/.test(text), text);
  }
});

test("why tiles did not start is told in words or by its code, never by Node's message", () => {
  const failed = (code?: string) => Object.assign(new Error(`spawn /home/mira-quill/tiles ${code}`), code === undefined ? {} : { code });
  assert.equal(why(failed("ENOENT")), "not found (ENOENT)");
  assert.equal(why(failed("EACCES")), "no permission to run it (EACCES)");
  assert.equal(why(failed("ABORT_ERR")), "The operation was aborted");
  for (const code of ["EMFILE", "ENFILE", "EAGAIN"]) assert.equal(why(failed(code)), code);
  assert.equal(why(failed()), "Error");
});

test("loadSpec reads tool.json", () => {
  const dir = mkdtempSync(join(tmpdir(), "tiles-pi-spec-"));
  writeFileSync(join(dir, "tool.json"), JSON.stringify(fakeTiles("")));
  assert.equal(loadSpec(new URL(`file://${join(dir, "tool.json")}`)).name, "tiles_chart");
});

test("an installed copy stands down under tiles run", () => {
  const env = { TILES_RUN: "1", TILES_ADDONS: "/c/run/42/" };
  assert.equal(standsDown(env, "/home/u/.pi/agent/extensions/tiles/"), true);
  assert.equal(standsDown(env, "/c/run/42/pi/"), false);
  assert.equal(standsDown({}, "/home/u/.pi/agent/extensions/tiles/"), false);
});

// Pi 1.5.1 and later import an extension from its real path, so with the
// cache reached through a link, as under /tmp on macOS, the launch's copy at
// <cache>/pi/ sees the real folder while TILES_ADDONS names the link.
test("under tiles run an installed copy stands down and the launch's copy loads, through a linked cache too", () => {
  const root = mkdtempSync(join(tmpdir(), "tiles-pi-link-"));
  const spec = JSON.stringify(fakeTiles(""));
  mkdirSync(join(root, "real", "run", "42", "pi"), { recursive: true });
  mkdirSync(join(root, "real", "pi"));
  writeFileSync(join(root, "real", "run", "42", "pi", "tool.json"), spec);
  mkdirSync(join(root, "installed"));
  writeFileSync(join(root, "installed", "tool.json"), JSON.stringify(fakeTiles("")));
  symlinkSync(join(root, "real"), join(root, "link"));
  const real = realpathSync(join(root, "real"));
  for (const cache of [join(root, "link"), real]) {
    const env = { TILES_RUN: "1", TILES_ADDONS: join(cache, "run", "42") + "/" };
    assert.equal(specFile(env, realpathSync(join(root, "installed")) + "/"), null);
    assert.equal(readFileSync(specFile(env, join(real, "pi") + "/")!, "utf8"), spec);
  }
});

// Pi 1.7.0 hands a terminal restoring a session the `-e` it started with, so
// `tiles run pi` keeps the launch's copy, with no tool.json beside it, at one
// path that outlives the run. Outside a run it must register nothing: an
// installed copy registering tiles_chart too stops Pi.
test("the launch's copy reads the run's tool.json and does nothing outside a run", () => {
  const root = mkdtempSync(join(tmpdir(), "tiles-pi-kept-"));
  mkdirSync(join(root, "run", "42", "pi"), { recursive: true });
  writeFileSync(join(root, "run", "42", "pi", "tool.json"), JSON.stringify(fakeTiles("")));
  mkdirSync(join(root, "installed"));
  writeFileSync(join(root, "installed", "tool.json"), JSON.stringify(fakeTiles("")));
  const run = { TILES_RUN: "1", TILES_ADDONS: join(root, "run", "42") + "/" };
  assert.equal(specFile(run, join(root, "pi") + "/"), join(root, "run", "42", "pi", "tool.json"));
  assert.equal(specFile({}, join(root, "pi") + "/"), null);
  assert.equal(specFile({ TILES_RUN: "1" }, join(root, "pi") + "/"), null);
  assert.equal(specFile(run, join(root, "installed") + "/"), null);
  assert.equal(specFile({}, join(root, "installed") + "/"), join(root, "installed", "tool.json"));
});

test("the extension registers from the run's tool.json in a run and nothing outside one", () => {
  const root = mkdtempSync(join(tmpdir(), "tiles-pi-entry-"));
  mkdirSync(join(root, "pi"));
  writeFileSync(join(root, "pi", "tool.json"), JSON.stringify(fakeTiles("")));
  const saved = { run: process.env.TILES_RUN, addons: process.env.TILES_ADDONS };
  const names = () => {
    const registered: string[] = [];
    tiles({ registerTool: (t: any) => registered.push(t.name), registerCommand: (n: string) => registered.push(`/${n}`), on: () => {} });
    return registered;
  };
  try {
    delete process.env.TILES_RUN;
    delete process.env.TILES_ADDONS;
    assert.deepEqual(names(), []);
    process.env.TILES_RUN = "1";
    process.env.TILES_ADDONS = root + "/";
    assert.deepEqual(names(), ["tiles_chart", "/theme"]);
  } finally {
    for (const [k, v] of [["TILES_RUN", saved.run], ["TILES_ADDONS", saved.addons]] as const) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
  }
});

const omniCard = (topic: unknown) => ({ title: "Revenue", form: "bar", data: { omni: { topic, fields: ["orders.revenue"] } } });

test("omniTopics finds every card that fetches from Omni, once each and cleaned", () => {
  assert.deepEqual(omniTopics({ title: "T", data: { rows: [{ a: 1 }] } }), [], "inline rows ask nothing");
  assert.deepEqual(omniTopics(null), []);
  assert.deepEqual(
    omniTopics({ ...omniCard("orders"), row: [omniCard("orders"), omniCard(7)], rows: [[omniCard("returns\u001b]0;x\u0007")], "junk"] }),
    ["orders", "Omni", "returns]0;x"],
  );
});

// The security review's S1: Pi has no tool approvals, so a Pi session with
// Omni configured fetched company rows without asking anyone.
test("an Omni-backed call asks the user first, and a refusal never runs tiles", async () => {
  const ran: string[] = [];
  const spec = fakeTiles(`echo ran >> "$TILES_LOG"; printf '{"ok":false,"error":"drawn"}'`);
  const log = join(mkdtempSync(join(tmpdir(), "tiles-pi-omni-")), "log");
  spec.env.TILES_LOG = log;
  const registered: any[] = [];
  const handlers: Record<string, Function> = {};
  tiles({ registerTool: (t: any) => registered.push(t), registerCommand: () => {}, on: (n: string, h: Function) => (handlers[n] = h) }, spec);
  const tool = registered[0];
  const answers: Array<string | undefined> = ["Decline", undefined, "Allow", "Allow for this session"];
  const ctx = {
    hasUI: true,
    ui: {
      select: async (title: string, options: string[]) => {
        ran.push(title);
        assert.deepEqual(options, OMNI_CHOICES);
        return answers.shift();
      },
    },
  };
  const ranTiles = () => {
    try {
      return readFileSync(log, "utf8").split("\n").filter(Boolean).length;
    } catch {
      return 0;
    }
  };
  const declined = await tool.execute("1", omniCard("orders"), undefined, undefined, ctx);
  assert.equal(declined.isError, true);
  assert.match(declined.content[0].text, /^The user declined fetching rows from Omni \(orders\)/);
  assert.equal(ranTiles(), 0, "tiles never ran");
  const dismissed = await tool.execute("2", omniCard("orders"), undefined, undefined, ctx);
  assert.equal(dismissed.isError, true, "a dismissed question is a no");
  await tool.execute("3", omniCard("orders"), undefined, undefined, ctx);
  assert.equal(ranTiles(), 1, "Allow runs this call");
  await tool.execute("4", omniCard("orders"), undefined, undefined, ctx);
  await tool.execute("5", omniCard("orders"), undefined, undefined, ctx);
  assert.equal(ranTiles(), 3, "Allow for this session stops asking");
  assert.equal(ran.length, 4);
  assert.equal(ran[0], "Tiles wants to fetch rows from Omni (orders) to draw a chart");
  handlers.session_start({ type: "session_start", reason: "new" });
  answers.push("Decline");
  await tool.execute("6", omniCard("orders"), undefined, undefined, ctx);
  assert.equal(ran.length, 5, "a new session asks again");
  await tool.execute("7", { title: "T", data: { rows: [{ a: 1 }] } }, undefined, undefined, ctx);
  assert.equal(ran.length, 5, "inline rows never ask");
});

test("with no one to ask, an Omni-backed call is refused unless tiles run allowed it", async () => {
  const session = { allowed: false };
  for (const ctx of [undefined, { hasUI: false, ui: { select: async () => "Allow" } }, { hasUI: true }]) {
    const refused = await approveOmni(omniCard("orders"), ctx, session, {});
    assert.match(refused ?? "", /no one to ask/, JSON.stringify(ctx));
  }
  assert.equal(await approveOmni(omniCard("orders"), undefined, session, { TILES_ALLOW_OMNI: "1" }), null);
  assert.equal(await approveOmni({ title: "T", data: { rows: [] } }, undefined, session, {}), null);
});

const warehouseCard = (target?: unknown) => ({
  title: "Revenue",
  form: "bar",
  data: { warehouse: { sql: "SELECT region, revenue FROM {{ ref('fct_revenue') }}", ...(target === undefined ? {} : { target }) } },
});

test("warehouseTargets finds every card that runs a warehouse query, once each and cleaned", () => {
  assert.deepEqual(warehouseTargets({ title: "T", data: { rows: [{ a: 1 }] } }), [], "inline rows ask nothing");
  assert.deepEqual(warehouseTargets(omniCard("orders")), [], "Omni asks its own question");
  assert.deepEqual(
    warehouseTargets({ ...warehouseCard("dev"), row: [warehouseCard("dev"), warehouseCard()], rows: [[warehouseCard("mr:12\u001b]0;x\u0007")]] }),
    ["dev build", "tables named in full", "mr:12]0;x build"],
  );
});

// ADR-034: a Pi session with a warehouse configured asks before every
// warehouse-backed chart, as it does for Omni.
test("a warehouse-backed call asks the user first, and a refusal never runs tiles", async () => {
  const spec = fakeTiles(`echo ran >> "$TILES_LOG"; printf '{"ok":false,"error":"drawn"}'`);
  const log = join(mkdtempSync(join(tmpdir(), "tiles-pi-warehouse-")), "log");
  spec.env.TILES_LOG = log;
  const registered: any[] = [];
  const handlers: Record<string, Function> = {};
  tiles({ registerTool: (t: any) => registered.push(t), registerCommand: () => {}, on: (n: string, h: Function) => (handlers[n] = h) }, spec);
  const tool = registered[0];
  const asked: string[] = [];
  const answers: Array<string | undefined> = ["Decline", "Allow for this session"];
  const ctx = {
    hasUI: true,
    ui: {
      select: async (title: string) => {
        asked.push(title);
        return answers.shift();
      },
    },
  };
  const ranTiles = () => {
    try {
      return readFileSync(log, "utf8").split("\n").filter(Boolean).length;
    } catch {
      return 0;
    }
  };
  const declined = await tool.execute("1", warehouseCard("dev"), undefined, undefined, ctx);
  assert.equal(declined.isError, true);
  assert.match(declined.content[0].text, /^The user declined running the warehouse query \(dev build\)/);
  assert.equal(ranTiles(), 0, "tiles never ran");
  await tool.execute("2", warehouseCard("dev"), undefined, undefined, ctx);
  await tool.execute("3", warehouseCard("prod"), undefined, undefined, ctx);
  assert.equal(ranTiles(), 2, "Allow for this session stops asking");
  assert.equal(asked[0], "Tiles wants to run a warehouse query (dev build) to draw a chart");
  assert.equal(asked.length, 2);
  handlers.session_start({ type: "session_start", reason: "new" });
  answers.push("Decline");
  await tool.execute("4", warehouseCard("dev"), undefined, undefined, ctx);
  assert.equal(asked.length, 3, "a new session asks again");
});

test("with no one to ask, a warehouse-backed call is refused unless tiles run allowed it", async () => {
  const session = { allowed: false };
  for (const ctx of [undefined, { hasUI: false, ui: { select: async () => "Allow" } }, { hasUI: true }]) {
    const refused = await approveWarehouse(warehouseCard("dev"), ctx, session, {});
    assert.match(refused ?? "", /tiles run --allow-warehouse pi/, JSON.stringify(ctx));
  }
  assert.equal(await approveWarehouse(warehouseCard("dev"), undefined, session, { TILES_ALLOW_WAREHOUSE: "1" }), null);
  assert.equal(await approveWarehouse(warehouseCard("dev"), undefined, session, { TILES_ALLOW_OMNI: "1" }), "Tiles asks before it runs a warehouse query, and this Pi session has no one to ask. Draw the chart from rows you already have, or tell the user to run Pi interactively or start it with tiles run --allow-warehouse pi.");
});

test("unnest lifts a call as the server's tiles_intent::unnest does", () => {
  const list = JSON.parse(readFileSync(new URL("../../fixtures/intent/unnest.json", import.meta.url), "utf8")).cases as Array<{ sent: unknown; lifted: unknown }>;
  assert.ok(list.length >= 10);
  for (const { sent, lifted } of list) assert.deepEqual(unnest(sent), lifted ?? sent, JSON.stringify(sent));
});

// The security audit's lead 1: the server lifts a call, or a card under row
// or rows, sent as one `intent` key (ADR-045), and Pi's checked schema takes
// that shape (ADR-102), so the question read only the unwrapped shape and a
// nested Omni or warehouse card was fetched without asking.
test("a call or a card nested under intent asks before it fetches, as one sent unwrapped does", async () => {
  const inline = { title: "T", form: "bar", data: { rows: [{ a: 1 }] } };
  const shapes = (card: object) => [
    card,
    { intent: card },
    { ...inline, row: [{ intent: card }] },
    { ...inline, rows: [[inline, { intent: card }]] },
    { intent: { ...inline, row: [card] } },
    { intent: { ...inline, rows: [[{ intent: card }]] } },
  ];
  const asks = [
    { approve: approveOmni, card: omniCard("orders"), title: "Tiles wants to fetch rows from Omni (orders) to draw a chart" },
    { approve: approveWarehouse, card: warehouseCard("dev"), title: "Tiles wants to run a warehouse query (dev build) to draw a chart" },
  ];
  for (const { approve, card, title } of asks) {
    for (const params of shapes(card)) {
      const asked: string[] = [];
      const ctx = { hasUI: true, ui: { select: async (t: string) => (asked.push(t), "Decline") } };
      const refused = await approve(params, ctx, { allowed: false }, {});
      assert.deepEqual(asked, [title], JSON.stringify(params));
      assert.match(refused ?? "", /^The user declined/, JSON.stringify(params));
      assert.match((await approve(params, undefined, { allowed: false }, {})) ?? "", /no one to ask/, JSON.stringify(params));
    }
  }
  // What the server reads as sent asks as sent: intent beside another key is
  // not lifted, so it fetches nothing.
  assert.deepEqual(omniTopics({ intent: omniCard("orders"), v: 1 }), []);
  assert.deepEqual(warehouseTargets({ intent: warehouseCard("dev"), v: 1 }), []);
});

const lookups = [
  { name: "tiles_warehouse_models", description: "Lists dbt models", inputSchema: { type: "object", required: ["target"] } },
  { name: "tiles_warehouse_columns", description: "Lists columns", inputSchema: { type: "object" } },
];

test("warehouseLookup runs tiles warehouse with the arguments as argv, and refuses what the tool does not take", () => {
  assert.deepEqual(warehouseLookup("tiles_warehouse_models", { target: "dev", match: "fct_" }), {
    args: ["warehouse", "models", "--target", "dev", "fct_"],
    reads: "the dbt models of the dev build",
  });
  assert.deepEqual(warehouseLookup("tiles_warehouse_models", { target: "prod", match: "" }).args, ["warehouse", "models", "--target", "prod"]);
  assert.deepEqual(warehouseLookup("tiles_warehouse_columns", { model: "fct_payments; rm -rf ~", target: "dev" }).args, [
    "warehouse",
    "columns",
    "fct_payments; rm -rf ~",
    "--target",
    "dev",
  ]);
  assert.deepEqual(warehouseLookup("tiles_warehouse_columns", { table: "acme-prod.marts.fct_payments" }), {
    args: ["warehouse", "columns", "acme-prod.marts.fct_payments"],
    reads: "the columns of acme-prod.marts.fct_payments from BigQuery",
  });
  for (const [name, params, says] of [
    ["tiles_warehouse_models", {}, /^target is missing/],
    ["tiles_warehouse_columns", { model: "fct_payments" }, /^target is missing/],
    ["tiles_warehouse_columns", { table: "a.b.c", target: "dev" }, /^target goes with model/],
    ["tiles_warehouse_columns", {}, /^pass model/],
    ["tiles_warehouse_columns", { model: 7, target: "dev" }, /^model must be text/],
    ["tiles_warehouse_rows", { target: "dev" }, /^Tiles has no tool/],
  ] as const) {
    const found = warehouseLookup(name, params);
    assert.ok("error" in found && says.test(found.error), `${name} ${JSON.stringify(params)}: ${JSON.stringify(found)}`);
  }
});

test("the lookup tools exist only when tool.json lists them", () => {
  const names = (spec: ToolSpec) => {
    const registered: any[] = [];
    tiles({ registerTool: (t: any) => registered.push(t), registerCommand: () => {}, on: () => {} }, spec);
    return registered.map((t) => t.name);
  };
  assert.deepEqual(names(fakeTiles("")), ["tiles_chart"]);
  assert.deepEqual(names({ ...fakeTiles(""), tools: [] }), ["tiles_chart"]);
  assert.deepEqual(names({ ...fakeTiles(""), tools: lookups }), ["tiles_chart", "tiles_warehouse_models", "tiles_warehouse_columns"]);
});

// ADR-034, call 5: Pi reaches the warehouse only behind the extension's
// question, for the lookups as for a chart.
test("each lookup tool asks first, a refusal runs no tiles command, and Allow for this session covers charts too", async () => {
  const spec = {
    ...fakeTiles(`printf '%s|' "$@" >> "$TILES_LOG"; echo >> "$TILES_LOG"; if [ "$1" = card ]; then printf '{"ok":false,"error":"drawn"}'; else echo "listed $2"; fi`),
    tools: lookups,
  };
  const log = join(mkdtempSync(join(tmpdir(), "tiles-pi-lookup-")), "log");
  spec.env.TILES_LOG = log;
  const registered: Record<string, any> = {};
  const handlers: Record<string, Function> = {};
  tiles({ registerTool: (t: any) => (registered[t.name] = t), registerCommand: () => {}, on: (n: string, h: Function) => (handlers[n] = h) }, spec);
  const models = registered.tiles_warehouse_models;
  const columns = registered.tiles_warehouse_columns;
  assert.equal(models.description, "Lists dbt models");
  assert.deepEqual(models.parameters, { type: "object", required: ["target"] });
  const asked: string[] = [];
  const answers: Array<string | undefined> = ["Decline", undefined, "Allow", "Allow for this session"];
  const ctx = {
    hasUI: true,
    ui: {
      select: async (title: string, options: string[]) => {
        asked.push(title);
        assert.deepEqual(options, OMNI_CHOICES);
        return answers.shift();
      },
    },
  };
  const ran = () => {
    try {
      return readFileSync(log, "utf8").split("\n").filter(Boolean);
    } catch {
      return [];
    }
  };
  const declined = await models.execute("1", { target: "dev" }, undefined, undefined, ctx);
  assert.equal(declined.isError, true);
  assert.match(declined.content[0].text, /^The user declined reading the dbt models of the dev build\./);
  const dismissed = await columns.execute("2", { model: "fct_payments", target: "dev" }, undefined, undefined, ctx);
  assert.equal(dismissed.isError, true, "a dismissed question is a no");
  assert.deepEqual(ran(), [], "tiles never ran");
  const allowed = await columns.execute("3", { table: "acme-prod.marts.fct_payments" }, undefined, undefined, ctx);
  assert.deepEqual(allowed, { content: [{ type: "text", text: "listed columns" }], details: undefined, isError: false });
  const listed = await models.execute("4", { target: "dev", match: "fct_" }, undefined, undefined, ctx);
  assert.equal(listed.content[0].text, "listed models");
  await models.execute("5", { target: "prod" }, undefined, undefined, ctx);
  await registered.tiles_chart.execute("6", warehouseCard("dev"), undefined, undefined, ctx);
  assert.deepEqual(asked, [
    "Tiles wants to read the dbt models of the dev build",
    "Tiles wants to read the columns of fct_payments (dev build) from BigQuery",
    "Tiles wants to read the columns of acme-prod.marts.fct_payments from BigQuery",
    "Tiles wants to read the dbt models of the dev build",
  ]);
  assert.deepEqual(ran(), [
    "warehouse|columns|acme-prod.marts.fct_payments|",
    "warehouse|models|--target|dev|fct_|",
    "warehouse|models|--target|prod|",
    "card|-|",
  ], "Allow for this session stops asking for the lookups and the chart");
  const bad = await columns.execute("7", { model: "fct_payments" }, undefined, undefined, ctx);
  assert.match(bad.content[0].text, /^target is missing/);
  handlers.session_start({ type: "session_start", reason: "new" });
  answers.push("Decline");
  await models.execute("8", { target: "dev" }, undefined, undefined, ctx);
  assert.equal(asked.length, 5, "a new session asks again");
  assert.equal(ran().length, 4);
});

test("a lookup's refusal from tiles is a tool error, and with no one to ask a lookup is refused unless tiles run allowed it", async () => {
  const spec = { ...fakeTiles(`echo 'tiles: the dev manifest is not there yet' >&2; exit 1`), tools: lookups };
  const registered: Record<string, any> = {};
  tiles({ registerTool: (t: any) => (registered[t.name] = t), registerCommand: () => {}, on: () => {} }, spec);
  const ctx = { hasUI: true, ui: { select: async () => "Allow" } };
  const failed = await registered.tiles_warehouse_models.execute("1", { target: "dev" }, undefined, undefined, ctx);
  assert.deepEqual(failed.content, [{ type: "text", text: "tiles: the dev manifest is not there yet" }]);
  assert.equal(failed.isError, true);
  const session = { allowed: false };
  for (const ask of [undefined, { hasUI: false, ui: { select: async () => "Allow" } }, { hasUI: true }]) {
    const refused = await approveLookup("the dbt models of the dev build", ask, session, {});
    assert.match(refused ?? "", /no one to ask.*tiles run --allow-warehouse pi/, JSON.stringify(ask));
  }
  assert.equal(await approveLookup("the dbt models of the dev build", undefined, session, { TILES_ALLOW_WAREHOUSE: "1" }), null);
  assert.equal(await approveLookup("the dbt models of the dev build", undefined, session, { TILES_ALLOW_OMNI: "1" }) !== null, true);
});

// ADR-213: the pane's two tools, in a build of tiles that has the pane.
// fixtures/pi/pane.json holds what such a build writes under tool.json's
// `pane` key (crates/tiles-cli/src/addons.rs holds the binary to it), a call
// as the extension sends it and an answer as `tiles pane --session` writes
// it (crates/tiles-cli/src/pane/session.rs answers that call).
const paneFixture = JSON.parse(readFileSync(new URL("../../fixtures/pi/pane.json", import.meta.url), "utf8")) as {
  pane: PaneSpec;
  call: { n: number; tool: string; arguments: { card: string }; drew: string[] };
  answer: { n: number; text: string; isError: boolean };
  newSession: Record<string, unknown>;
};

/** A tiles for a session with the pane. Its `card -` draws a card whose id
 * is its call's title. Any other command is the pane's: it notes in the log
 * that it started, with what arguments, then each line it reads, and
 * answers each call with the fixture's answer under the line's own number,
 * after lines that are no answer to it; the line of a new session it does
 * not answer. A call on card eeeeee is refused, one on cccccc is answered
 * with text a terminal must not get, one on ffffff is never answered, one on
 * dddddd ends the command, and an open that names no card drawn is refused.
 * It notes when it ends. */
function paneTiles() {
  const spec: ToolSpec = {
    ...fakeTiles(`if [ "$1" = card ]; then
  id=$(sed 's/.*"title":"\\([0-9a-f]*\\)".*/\\1/')
  printf '{"ok":true,"card":"%s","png":"/x.png","title":"T","form":"bar","cols":4,"rows":2,"text":"t"}' "$id"
  exit 0
fi
echo "start $$ $*" >> "$TILES_LOG"
trap 'echo "end $$" >> "$TILES_LOG"' EXIT
while IFS= read -r call; do
  printf '%s\\n' "$call" >> "$TILES_LOG"
  case "$call" in '{"session":"new"}') continue ;; esac
  n=\${call#'{"n":'}
  n=\${n%%,*}
  printf 'no answer\\n{"n":0,"text":"an answer to no call"}\\n{"n":%s}\\n' "$n"
  case "$call" in
    *'"card":"dddddd"'*) exit 3 ;;
    *'"card":"ffffff"'*) ;;
    *'"card":"eeeeee"'*) printf '{"n":%s,"text":"no card eeeeee drawn in this session","isError":true}\\n' "$n" ;;
    *'"card":"cccccc"'*) printf '{"n":%s,"text":"a\\\\u001b[2Jb\\\\nc\\\\u202e","isError":false}\\n' "$n" ;;
    *'"tool":"pane_open"'*'"drew":[]'*) printf '{"n":%s,"text":"no card drawn in this session","isError":true}\\n' "$n" ;;
    *) printf '{"n":%s,"text":"%s","isError":false}\\n' "$n" "$TILES_TEXT" ;;
  esac
done`),
    pane: paneFixture.pane,
  };
  const log = join(mkdtempSync(join(scratch, "pane-")), "log");
  spec.env.TILES_LOG = log;
  spec.env.TILES_TEXT = paneFixture.answer.text;
  const lines = () => {
    try {
      return readFileSync(log, "utf8").split("\n").filter(Boolean);
    } catch {
      return [];
    }
  };
  const starts = () => lines().filter((l) => l.startsWith("start "));
  kept.push(() => {
    const ended = new Set(lines().filter((l) => l.startsWith("end ")).map((l) => l.split(" ")[1]));
    for (const pid of starts().map((l) => l.split(" ")[1])) {
      if (ended.has(pid)) continue;
      try {
        process.kill(Number(pid));
      } catch {
        // It ended as the tests did.
      }
    }
  });
  return { spec, lines, starts };
}

/** Ends, by its pid, each command a test below started that has not ended,
 * once the tests are over, as Pi's own end would: one that a failed test
 * left with a call waiting would hold the run open. */
const kept: Array<() => void> = [];
after(() => kept.forEach((end) => end()));

/** The extension over `spec`, as `run` of its file makes it: its tools by
 * what they do, and its handlers. */
function paneExtension(spec: ToolSpec, run: typeof tiles = tiles) {
  const registered: Record<string, any> = {};
  const handlers: Record<string, Function> = {};
  run({ registerTool: (t: any) => (registered[t.name] = t), registerCommand: () => {}, on: (n: string, h: Function) => (handlers[n] = h) }, spec);
  const [open, state] = paneFixture.pane.tools.map((t) => registered[t.name]);
  return { names: Object.keys(registered), chart: registered.tiles_chart, open, state, handlers };
}

/** Waits until `done` holds, and fails when it never does. */
async function until(done: () => boolean, what: string) {
  for (let i = 0; i < 500 && !done(); i += 1) await new Promise((r) => setTimeout(r, 20));
  assert.ok(done(), what);
}

/** What `call` comes to, or a failure when it is still pending after ten
 * seconds: a call left waiting fails its test and holds up no other. */
function soon<T>(call: Promise<T>): Promise<T> {
  let late: NodeJS.Timeout;
  const never = new Promise<never>((_, reject) => (late = setTimeout(() => reject(new Error("the call was left waiting")), 10000)));
  return Promise.race([call, never]).finally(() => clearTimeout(late));
}

/** A test of calls to a command gives up after a minute: a call that is
 * never answered fails it, where it would hold every test after it. */
const WAITS = { timeout: 60000 };

const paneText = (text: string, isError = false) => ({ content: [{ type: "text", text }], details: undefined, isError });

test("the pane's tools exist only when tool.json lists them, each as it is listed", () => {
  assert.deepEqual(
    paneFixture.pane.tools.map((t) => [t.name, t.tool, t.readOnly]),
    [
      ["tiles_pane_open", "pane_open", false],
      ["tiles_pane_state", "pane_state", true],
    ],
  );
  const names = (spec: ToolSpec) => paneExtension(spec).names;
  assert.deepEqual(names(fakeTiles("")), ["tiles_chart"]);
  assert.deepEqual(names({ ...fakeTiles(""), pane: paneFixture.pane }), ["tiles_chart", "tiles_pane_open", "tiles_pane_state"]);
  assert.deepEqual(names({ ...fakeTiles(""), tools: lookups, pane: paneFixture.pane }), [
    "tiles_chart",
    "tiles_warehouse_models",
    "tiles_warehouse_columns",
    "tiles_pane_open",
    "tiles_pane_state",
  ]);
  const { command, tools } = paneFixture.pane;
  for (const pane of [{ command, tools: [] }, { tools }, { command: "pane", tools }, { command }, null, "pane"]) {
    assert.deepEqual(names({ ...fakeTiles(""), pane: pane as unknown as PaneSpec }), ["tiles_chart"], JSON.stringify(pane));
  }
  const { open, state } = paneExtension({ ...fakeTiles(""), pane: paneFixture.pane });
  for (const [tool, listed] of [[open, tools[0]], [state, tools[1]]] as const) {
    assert.equal(tool.label, listed.label);
    assert.equal(tool.promptSnippet, `${listed.name}: ${listed.label}`);
    assert.equal(tool.description, listed.description);
    assert.deepEqual(tool.parameters, listed.inputSchema);
  }
  assert.deepEqual(open.renderCall({ card: "a1b2c3\u001b[2J" }, plainTheme).render(80), ["tiles Open a card in the pane \u00b7 a1b2c3[2J"]);
  assert.deepEqual(state.renderCall({}, plainTheme).render(80), ["tiles Read the pane"]);
  assert.deepEqual(state.renderCall(null, plainTheme).render(80), ["tiles Read the pane"]);
});

test("a pane call goes to one kept command as one line, and its answer is the tool's result", WAITS, async () => {
  const { spec, lines, starts } = paneTiles();
  const { chart, open, state } = paneExtension(spec);
  await chart.execute("1", { title: paneFixture.call.arguments.card, form: "bar" }, undefined);
  assert.deepEqual(lines(), [], "drawing a card starts no command");
  assert.deepEqual(await open.execute("2", paneFixture.call.arguments, undefined), paneText(paneFixture.answer.text));
  assert.match(lines()[0], /^start \d+ pane --session$/);
  assert.deepEqual(JSON.parse(lines()[1]), paneFixture.call);
  assert.deepEqual(Object.keys(JSON.parse(lines()[1])), Object.keys(paneFixture.call));
  assert.deepEqual(Object.keys(paneFixture.answer), ["n", "text", "isError"]);
  // The next calls go to the same command, numbered on, with every card
  // drawn so far, newest last.
  await chart.execute("3", { title: "b1b2c3", form: "bar" }, undefined);
  assert.deepEqual(await state.execute("5", {}, undefined), paneText(paneFixture.answer.text));
  assert.deepEqual(await state.execute("6", null, undefined), paneText(paneFixture.answer.text));
  assert.deepEqual(await open.execute("7", { card: "eeeeee" }, undefined), paneText("no card eeeeee drawn in this session", true));
  assert.deepEqual(await open.execute("8", { card: "cccccc" }, undefined), paneText("a[2Jb\nc"), "the answer is cleaned line by line");
  await chart.execute("9", { title: paneFixture.call.arguments.card, form: "bar" }, undefined);
  await state.execute("10", { card: "b1b2c3" }, undefined);
  const calls = lines()
    .slice(2)
    .map((l) => JSON.parse(l));
  assert.deepEqual(calls, [
    { n: 2, tool: "pane_state", arguments: {}, drew: ["a1b2c3", "b1b2c3"] },
    { n: 3, tool: "pane_state", arguments: {}, drew: ["a1b2c3", "b1b2c3"] },
    { n: 4, tool: "pane_open", arguments: { card: "eeeeee" }, drew: ["a1b2c3", "b1b2c3"] },
    { n: 5, tool: "pane_open", arguments: { card: "cccccc" }, drew: ["a1b2c3", "b1b2c3"] },
    { n: 6, tool: "pane_state", arguments: { card: "b1b2c3" }, drew: ["b1b2c3", "a1b2c3"] },
  ]);
  assert.equal(starts().length, 1, "one command answered them all");
});

test("a session keeps the last cards it drew, each once, newest last", () => {
  const drew = new Map<string, unknown>();
  for (let i = 0; i < MAX_DREW; i += 1) noteDrawn(drew, `card${i}`, i);
  assert.equal(drew.size, MAX_DREW);
  noteDrawn(drew, "card0", "again");
  assert.equal(drew.size, MAX_DREW);
  assert.deepEqual([[...drew.keys()][0], [...drew.entries()].at(-1)], ["card1", ["card0", "again"]]);
  noteDrawn(drew, "one more", null);
  assert.equal(drew.size, MAX_DREW);
  assert.ok(!drew.has("card1") && drew.has("card2") && drew.has("card0") && drew.has("one more"));
});

// One command for Pi's whole run, as other harnesses keep one server: a new
// session tells it so, and opens none of the cards drawn before it.
test("a new session keeps the command, tells it a session began, and opens none of the cards drawn before it", WAITS, async () => {
  const { spec, lines, starts } = paneTiles();
  const { chart, open, handlers } = paneExtension(spec);
  handlers.session_start({ type: "session_start", reason: "startup" });
  assert.deepEqual(lines(), [], "a session that never called the pane started no command, and told none");
  await chart.execute("1", { title: "a1b2c3", form: "bar" }, undefined);
  assert.deepEqual(await open.execute("2", { card: "a1b2c3" }, undefined), paneText(paneFixture.answer.text));
  handlers.session_start({ type: "session_start", reason: "new" });
  assert.deepEqual(await open.execute("3", { card: "a1b2c3" }, undefined), paneText("no card drawn in this session", true));
  await chart.execute("4", { title: "b1b2c3", form: "bar" }, undefined);
  assert.deepEqual(await open.execute("5", { card: "b1b2c3" }, undefined), paneText(paneFixture.answer.text));
  assert.equal(starts().length, 1, "one command for both sessions");
  assert.deepEqual(
    lines()
      .slice(1)
      .map((l) => JSON.parse(l)),
    [
      { n: 1, tool: "pane_open", arguments: { card: "a1b2c3" }, drew: ["a1b2c3"] },
      paneFixture.newSession,
      { n: 2, tool: "pane_open", arguments: { card: "a1b2c3" }, drew: [] },
      { n: 3, tool: "pane_open", arguments: { card: "b1b2c3" }, drew: ["b1b2c3"] },
    ],
  );
});

// Pi 1.11.0 makes a new runtime for each new, resumed or forked session
// (dist/core/agent-session-runtime.js), which runs every extension's file
// again, and its loader keeps no module cache (dist/core/extensions/loader.js):
// the run after is a module of its own, and session_start follows it. On
// 27 December the command each run kept for itself opened a second split.
test("Pi running the extension again for a new session keeps the one command, tells it once, and opens none of the cards drawn before", WAITS, async () => {
  const { spec, lines, starts } = paneTiles();
  const first = paneExtension(spec);
  first.handlers.session_start({ type: "session_start", reason: "startup" });
  await first.chart.execute("1", { title: "a1b2c3", form: "bar" }, undefined);
  assert.deepEqual(await first.open.execute("2", { card: "a1b2c3" }, undefined), paneText(paneFixture.answer.text));
  const again = (await import(new URL("./index.ts?again", import.meta.url).href)) as { default: typeof tiles };
  assert.notEqual(again.default, tiles, "a module of its own, as Pi loads it");
  const second = paneExtension(spec, again.default);
  second.handlers.session_start({ type: "session_start", reason: "new" });
  assert.deepEqual(await second.state.execute("3", {}, undefined), paneText(paneFixture.answer.text));
  assert.deepEqual(await second.open.execute("4", { card: "a1b2c3" }, undefined), paneText("no card drawn in this session", true));
  await second.chart.execute("5", { title: "b1b2c3", form: "bar" }, undefined);
  assert.deepEqual(await second.open.execute("6", { card: "b1b2c3" }, undefined), paneText(paneFixture.answer.text));
  // A run that no session_start follows has told the command all the same.
  const third = paneExtension(spec, again.default);
  assert.deepEqual(await third.state.execute("7", {}, undefined), paneText(paneFixture.answer.text));
  assert.equal(starts().length, 1, "one command for every run of the extension");
  assert.deepEqual(
    lines()
      .slice(1)
      .map((l) => JSON.parse(l)),
    [
      { n: 1, tool: "pane_open", arguments: { card: "a1b2c3" }, drew: ["a1b2c3"] },
      paneFixture.newSession,
      { n: 2, tool: "pane_state", arguments: {}, drew: [] },
      { n: 3, tool: "pane_open", arguments: { card: "a1b2c3" }, drew: [] },
      { n: 4, tool: "pane_open", arguments: { card: "b1b2c3" }, drew: ["b1b2c3"] },
      paneFixture.newSession,
      { n: 5, tool: "pane_state", arguments: {}, drew: [] },
    ],
  );
});

test("a run of the extension whose pane command is listed otherwise ends the one before and starts its own", WAITS, async () => {
  const before = paneTiles();
  const now = paneTiles();
  const first = paneExtension(before.spec);
  assert.deepEqual(await first.state.execute("1", {}, undefined), paneText(paneFixture.answer.text));
  const second = paneExtension(now.spec);
  await until(() => before.lines().some((l) => l.startsWith("end ")), "the command before ended");
  assert.deepEqual(now.lines(), [], "its own is not started before its first call");
  assert.deepEqual(await second.state.execute("2", {}, undefined), paneText(paneFixture.answer.text));
  assert.equal(before.starts().length, 1);
  assert.equal(now.starts().length, 1);
  assert.deepEqual(JSON.parse(now.lines().at(-1)!), { n: 1, tool: "pane_state", arguments: {}, drew: [] });
});

test("a command that ends, or that cannot run, is a tool error, and the next call starts it again", WAITS, async () => {
  const { spec, lines, starts } = paneTiles();
  const { open, state } = paneExtension(spec);
  // One call waits for an answer that never comes when another ends the
  // command: neither is left waiting.
  const both = await soon(Promise.all([open.execute("1", { card: "ffffff" }, undefined), open.execute("2", { card: "dddddd" }, undefined)]));
  assert.deepEqual(both, [paneText("tiles gave no answer", true), paneText("tiles gave no answer", true)]);
  assert.deepEqual(await state.execute("3", {}, undefined), paneText(paneFixture.answer.text));
  assert.equal(starts().length, 2);
  assert.equal(JSON.parse(lines().at(-1)!).n, 3);
  const missing = paneExtension({ ...spec, tiles: "/nonexistent/tiles" });
  assert.deepEqual(await missing.open.execute("1", { card: "a1b2c3" }, undefined), paneText("cannot run tiles: not found (ENOENT)", true));
  assert.deepEqual(await missing.state.execute("2", {}, undefined), paneText("cannot run tiles: not found (ENOENT)", true));
});

test("a stopped pane call is an error at once, sends nothing when stopped before it began, and the next is answered", WAITS, async () => {
  const { spec, lines, starts } = paneTiles();
  const { open, state } = paneExtension(spec);
  assert.deepEqual(await open.execute("1", { card: "a1b2c3" }, AbortSignal.abort()), paneText("The operation was aborted", true));
  assert.deepEqual(lines(), [], "no command started for it");
  const stop = new AbortController();
  const waiting = open.execute("2", { card: "ffffff" }, stop.signal);
  await until(() => lines().some((l) => l.includes('"ffffff"')), "the call was sent");
  stop.abort();
  assert.deepEqual(await soon(waiting), paneText("The operation was aborted", true));
  assert.deepEqual(await state.execute("3", {}, undefined), paneText(paneFixture.answer.text));
  assert.equal(JSON.parse(lines().at(-1)!).n, 2);
  assert.equal(starts().length, 1, "the command outlives a stopped call");
});

// A pane fetches its card's rows again, so opening one asks as the card's
// chart call asked; reading the pane fetches nothing.
test("opening a card that fetches asks as its chart call did, a refusal sends nothing, and reading never asks", WAITS, async () => {
  const { spec, lines } = paneTiles();
  const { chart, open, state, handlers } = paneExtension(spec);
  const asked: string[] = [];
  const answers: Array<string | undefined> = ["Allow", "Decline", undefined, "Allow", "Allow", "Allow for this session"];
  const ctx = {
    hasUI: true,
    ui: {
      select: async (title: string, options: string[]) => {
        asked.push(title);
        assert.deepEqual(options, OMNI_CHOICES);
        return answers.shift();
      },
    },
  };
  await chart.execute("1", { ...omniCard("orders"), title: "a1b2c3" }, undefined, undefined, ctx);
  const declined = await open.execute("2", { card: "a1b2c3" }, undefined, undefined, ctx);
  assert.equal(declined.isError, true);
  assert.match(declined.content[0].text, /^The user declined fetching rows from Omni \(orders\)/);
  const dismissed = await open.execute("3", { card: "a1b2c3" }, undefined, undefined, ctx);
  assert.equal(dismissed.isError, true, "a dismissed question is a no");
  const unasked = await open.execute("4", { card: "a1b2c3" }, undefined);
  assert.match(unasked.content[0].text, /no one to ask.*tiles run --allow-omni pi/);
  assert.deepEqual(lines(), [], "no call was sent, and no command started");
  assert.equal(asked.length, 3);
  assert.deepEqual(await state.execute("5", { card: "a1b2c3" }, undefined, undefined, ctx), paneText(paneFixture.answer.text));
  assert.deepEqual(await state.execute("6", { card: "a1b2c3" }, undefined), paneText(paneFixture.answer.text));
  assert.equal(asked.length, 3, "reading the pane asks nothing");
  assert.deepEqual(await open.execute("7", { card: "a1b2c3" }, undefined, undefined, ctx), paneText(paneFixture.answer.text));
  assert.equal(asked.length, 4, "Allow opens this once");
  // A card of rows the model sent, and a card this session did not draw,
  // which the command refuses itself, ask nothing.
  await chart.execute("8", { title: "b1b2c3", form: "bar", data: { rows: [{ a: 1 }] } }, undefined, undefined, ctx);
  await open.execute("9", { card: "b1b2c3" }, undefined, undefined, ctx);
  await open.execute("10", { card: "eeeeee" }, undefined, undefined, ctx);
  await open.execute("11", { id: "a1b2c3" }, undefined, undefined, ctx);
  assert.equal(asked.length, 4);
  // A warehouse card asks for the warehouse.
  await chart.execute("12", { ...warehouseCard("dev"), title: "c1b2c3" }, undefined, undefined, ctx);
  await open.execute("13", { card: "c1b2c3" }, undefined, undefined, ctx);
  assert.equal(asked.length, 6);
  await open.execute("14", { card: "c1b2c3" }, undefined, undefined, ctx);
  // Allowing the warehouse for the session allowed Omni for nothing.
  assert.equal((await open.execute("15", { card: "a1b2c3" }, undefined, undefined, ctx)).isError, true);
  assert.deepEqual(asked, [
    "Tiles wants to fetch rows from Omni (orders) to draw a chart",
    "Tiles wants to fetch rows from Omni (orders) to draw a chart",
    "Tiles wants to fetch rows from Omni (orders) to draw a chart",
    "Tiles wants to fetch rows from Omni (orders) to draw a chart",
    "Tiles wants to run a warehouse query (dev build) to draw a chart",
    "Tiles wants to run a warehouse query (dev build) to draw a chart",
    "Tiles wants to fetch rows from Omni (orders) to draw a chart",
  ]);
  assert.deepEqual(
    lines()
      .slice(1)
      .map((l) => JSON.parse(l))
      .map((c) => [c.tool, c.arguments]),
    [
      ["pane_state", { card: "a1b2c3" }],
      ["pane_state", { card: "a1b2c3" }],
      ["pane_open", { card: "a1b2c3" }],
      ["pane_open", { card: "b1b2c3" }],
      ["pane_open", { card: "eeeeee" }],
      ["pane_open", { id: "a1b2c3" }],
      ["pane_open", { card: "c1b2c3" }],
      ["pane_open", { card: "c1b2c3" }],
    ],
  );
  handlers.session_start({ type: "session_start", reason: "new" });
  answers.push("Decline");
  await chart.execute("16", { ...omniCard("orders"), title: "a1b2c3" }, undefined, undefined, ctx);
  assert.equal(asked.length, 8, "a new session asks again");
});

// Pi ends when its work is done, not when it is told to: a command the
// extension kept for the pane must not hold it open, and ends with it.
test("the kept command holds Pi open only while a call waits, and ends when Pi does", WAITS, async () => {
  const { spec, lines } = paneTiles();
  const stub = `data:text/javascript,${encodeURIComponent("export class Image {}\nexport class Box {}\n")}`;
  const hook = `data:text/javascript,${encodeURIComponent(
    `export async function resolve(specifier, context, next) {
      if (specifier === "@earendil-works/pi-tui") return { url: ${JSON.stringify(stub)}, shortCircuit: true };
      return next(specifier, context);
    }`,
  )}`;
  const script = join(mkdtempSync(join(scratch, "pi-")), "pi.mjs");
  writeFileSync(
    script,
    `import { register } from "node:module";
register(${JSON.stringify(hook)});
const { paneSession } = await import(${JSON.stringify(new URL("./index.ts", import.meta.url).href)});
const pane = paneSession(${JSON.stringify(spec)}, ${JSON.stringify(paneFixture.pane.command)});
const answer = await pane.call("pane_state", {}, []);
console.log(JSON.stringify(answer));
`,
  );
  const child = spawn(process.execPath, [script], { stdio: ["ignore", "pipe", "inherit"] });
  let said = "";
  child.stdout.on("data", (chunk: Buffer) => (said += chunk.toString("utf8")));
  const code = await new Promise((resolve) => {
    const late = setTimeout(() => {
      child.kill();
      resolve("still running after 20 s");
    }, 20000);
    child.on("close", (c) => {
      clearTimeout(late);
      resolve(c);
    });
  });
  assert.equal(code, 0);
  assert.deepEqual(JSON.parse(said), { ok: true, text: paneFixture.answer.text });
  await until(() => lines().some((l) => l.startsWith("end ")), "the command ended with the process that kept it");
});
