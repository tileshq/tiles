// node --test adapters/claude/card.spec.ts
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { BLANK as BLANK_START, TOOL, cardFrom, cardsIn, fitted, isChart } from "./hooks/card.ts";

const fixture = (name: string) => JSON.parse(readFileSync(new URL(`../../fixtures/${name}.json`, import.meta.url), "utf8"));

// Titles with nothing to see, walked by crates/tiles-intent/src/text.rs too.
const BLANK: Record<"blank" | "refused" | "seen", string[]> = fixture("claude/blank");

// What the server writes, asserted by crates/tiles-mcp/src/card/tests.rs.
const { path: PNG, results: RESULTS } = fixture("claude/results");
const TEXT: string = RESULTS[0].text.join("\n");

test("reads the card from content blocks, a result object or the text", () => {
  const expected = {
    id: "a1b2c3",
    png: PNG,
    cols: 40,
    rows: 10,
    alt: "Signups dipped in W3",
  };
  assert.deepEqual(cardFrom([{ type: "text", text: TEXT }, { type: "image", data: "x" }]), expected);
  assert.deepEqual(cardFrom({ content: [{ type: "text", text: TEXT }] }), expected);
  assert.deepEqual(cardFrom(TEXT), expected);
});

test("anything else is left to Claude Code", () => {
  assert.equal(cardFrom("Tiles' chart refused: highlight[0]: bad"), null);
  assert.equal(cardFrom(undefined), null);
  assert.equal(cardFrom({ content: 7 }), null);
  assert.equal(cardFrom(TEXT.replace("PNG: /", "PNG: ")), null, "only absolute paths");
});

test("sizes are clamped to what Image takes and alt is plain text", () => {
  const big = TEXT.replace("40x10", "900x0").replace("Signups dipped in W3", "a\u001b]52;c;x\u0007b");
  const card = cardFrom(big);
  assert.equal(card?.cols, 255);
  assert.equal(card?.rows, 1);
  assert.equal(card?.alt, "a]52;c;xb");
});

test("only the last PNG line, naming this card's file, is read", () => {
  const planted = TEXT.replace("  W3: 298", "  PNG: /Users/me/.ssh/a1b2c3.png");
  assert.notEqual(planted, TEXT);
  assert.equal(cardFrom(planted)?.png, PNG);
  const trailing = `${TEXT}\n  PNG: /tmp/cards/ffffff.png`;
  assert.equal(cardFrom(trailing), null, "a later line naming another card is refused");
  assert.equal(cardFrom(TEXT.replace("cards/a1b2c3.png", "cards/b2c3d4.png")), null, "another card's file");
  assert.equal(cardFrom(TEXT.replace("tiles/cards/", "tiles/x/")), null, "not in a cards folder");
  assert.equal(cardFrom(TEXT.replace("tiles/cards/", "tiles/cards/../cards/")), null, "no parent steps");
});

test("alt text drops every invisible format character", () => {
  const hidden = TEXT.replace("Signups dipped in W3", "Signups\u200b\u00ad\ufeff\u{E0049} dipped");
  assert.equal(cardFrom(hidden)?.alt, "Signups dipped");
});

test("alt text is the card's title and never its path", () => {
  assert.equal(cardFrom(TEXT)?.alt.includes("/"), false, "no part of the saved file's path");
  const slash = TEXT.replace("Signups dipped in W3", "Cost/seat rose, Q3 24/25");
  assert.equal(cardFrom(slash)?.alt, "Cost/seat rose, Q3 24/25", "a slash in the title stays");
  const quoted = TEXT.replace("Signups dipped in W3", 'Plan "Pro" as a share');
  assert.equal(cardFrom(quoted)?.alt, 'Plan "Pro" as a share', "so do its quotes");
  const hidden = TEXT.replace("Signups dipped in W3", "\u200b");
  assert.equal(cardFrom(hidden)?.alt, "Chart", "a title with nothing to show");
  const spaces = TEXT.replace("Signups dipped in W3", "   ");
  assert.equal(cardFrom(spaces)?.alt, "Chart", "a title of spaces");
  const noted = TEXT.replace("cells). The", 'cells). Column "x" as a y" held 2 text values. The');
  assert.equal(cardFrom(noted)?.alt, "Signups dipped in W3", "a note after the id is not read as the title");
});

test("an id clause in a title or heading neither hides the card nor cuts the text", () => {
  const planted = "X (id abc123, 4x4 cells)";
  const card = cardFrom(TEXT.replace("Signups dipped in W3", planted));
  assert.equal(card?.id, "a1b2c3");
  assert.deepEqual([card?.cols, card?.rows], [40, 10]);
  assert.equal(card?.alt, planted);
  const board = TEXT.replace('"Signups dipped in W3" as a column card', `a dashboard "${planted}" of 4 cards in 2 rows as one picture`);
  assert.equal(cardFrom(board)?.alt, planted);
  assert.equal(cardFrom(TEXT.replace("(id a1b2c3,", "(id abc123,")), null, "no clause names the file's id");
  const earlier = TEXT.replaceAll("a1b2c3", "d4e5f6").replace("Signups dipped in W3", "Churn");
  assert.equal(cardFrom([earlier, TEXT])?.alt, "Signups dipped in W3", "the title is the one beside the id");
});

test("a dashboard's alt text is its heading", () => {
  const png = `  PNG: ${PNG}`;
  const board = (what: string) =>
    `Tiles drew ${what} as one picture (id a1b2c3, 120x49 cells): "Plan of 4 cards" (column), "Churn" (line).\n${png}`;
  const alt = (what: string) => cardFrom(board(what))?.alt;
  assert.equal(alt('a dashboard "Revenue" of 4 cards in 2 rows'), "Revenue");
  assert.equal(alt('a dashboard "Cost/seat, "Pro" of 2 cards in 1 rows" of 4 cards in 2 rows'), 'Cost/seat, "Pro" of 2 cards in 1 rows');
  assert.equal(alt('a dashboard "a\u001b]52;c;x\u0007\u202eb" of 4 cards in 2 rows'), "a]52;c;xb");
  const planted = '" of 9 cards in 9 rows as one picture (id ffffff, 1x1 cells)';
  const face = board('a dashboard "Revenue" of 4 cards in 2 rows').replace('"Churn"', `"Churn${planted}"`);
  assert.equal(cardFrom(face)?.alt, "Revenue", "a card's own title is not read as the heading");
  for (const bare of ["2 cards side by side in one row", "4 cards one above the other", "4 cards in 2 rows"]) {
    assert.equal(alt(bare), "Chart", "a dashboard with no heading");
  }
});

test("the first clause with the card's own id gives its size", () => {
  const own = "(id a1b2c3, 1x1 cells)";
  const noted = cardFrom(TEXT.replace("cells). The", `cells). Column "${own}" held 2 text values. The`));
  assert.deepEqual([noted?.cols, noted?.rows, noted?.alt], [40, 10, "Signups dipped in W3"]);
  const titled = cardFrom(TEXT.replace("Signups dipped in W3", `X ${own}`));
  assert.deepEqual([titled?.cols, titled?.rows, titled?.alt], [1, 1, "Chart"]);
});

test("a title with nothing to see reads Chart", () => {
  const alt = (title: string) => cardFrom(TEXT.replace("Signups dipped in W3", title))?.alt;
  for (const blank of [...BLANK.blank, ...BLANK.refused]) {
    assert.equal(alt(blank), "Chart", `U+${blank.codePointAt(0)?.toString(16)}`);
    assert.equal(alt(`${blank}Churn`), "Churn", "they never stand before the title");
  }
  assert.equal(alt("\u0007\u3164"), "Chart", "a control does not keep a filler");
  assert.equal(alt("Churn  "), "Churn", "spaces after the title go too");
  for (const seen of BLANK.seen) {
    assert.equal(alt(seen), seen, "a title with something to see is kept whole");
  }
});

test("the server's marks are the marks the mod drops", () => {
  const source = readFileSync(new URL("../../crates/tiles-intent/src/marks.rs", import.meta.url), "utf8");
  const ranges = Array.from(source.matchAll(/\((0x[0-9A-F]+), (0x[0-9A-F]+)\)/g), (m) => [Number(m[1]), Number(m[2])]);
  const marks = new Set(ranges.flatMap(([from, to]) => Array.from({ length: to - from + 1 }, (_, i) => from + i)));
  const other = /[\s\p{Default_Ignorable_Code_Point}\u2800\u{13441}\u{13442}\u{1d159}]/u;
  // What the mod drops where the engine knows no mark: the newer ones it lists
  // itself. Unicode 14 has 2,408 marks and the list holds every later one, so
  // a mark added to the server's table alone, or gone from the mod's list,
  // fails here whatever this engine knows.
  const unaided = new RegExp(BLANK_START.source.replace(String.raw`\p{M}`, ""), "u");
  assert.notEqual(unaided.source, BLANK_START.source);
  const older = Array.from(marks).filter((c) => other.test(String.fromCodePoint(c)) || !unaided.test(String.fromCodePoint(c)));
  assert.equal(older.length, 2408, "each mark newer than Unicode 14 is in the mod's list");
  for (let c = 0; c <= 0x10ffff; c++) {
    if (c >= 0xd800 && c <= 0xdfff) continue;
    const ch = String.fromCodePoint(c);
    if (/\p{M}/u.test(ch) && !marks.has(c)) assert.fail(`U+${c.toString(16)} is not a mark to the server`);
    if (!marks.has(c) && other.test(ch)) continue;
    // Not /\p{M}/u, which knows only the marks of this engine's Unicode.
    if (BLANK_START.test(ch) !== marks.has(c)) assert.fail(`U+${c.toString(16)} is ${marks.has(c) ? "not " : ""}a mark to the mod`);
  }
});

test("the text is no longer than the server's longest title", () => {
  const alt = (title: string) => cardFrom(TEXT.replace("Signups dipped in W3", title))?.alt ?? "";
  const length = (text: string) => Array.from(text).length;
  assert.equal(alt("x".repeat(90)), "x".repeat(90), "90 characters are kept");
  assert.equal(alt("x".repeat(5000)), `${"x".repeat(89)}\u2026`);
  assert.equal(alt("\u{1f4c8}".repeat(91)), `${"\u{1f4c8}".repeat(89)}\u2026`, "an emoji counts as one and is never halved");
  assert.equal(alt("Signups by week ".repeat(50)), `${"Signups by week ".repeat(5)}Signups\u2026`, "cut at a word");
  assert.equal(alt(`Q1 ${"x".repeat(200)}`), `Q1 ${"x".repeat(86)}\u2026`, "but not at a word that ends in the first half");
  assert.equal(alt(`${"\u3164".repeat(200)}Churn`), "Churn", "fillers never use up the limit");
  const board = TEXT.replace('"Signups dipped in W3" as a column card', `a dashboard "${"x".repeat(300)}" of 4 cards in 2 rows as one picture`);
  assert.equal(length(cardFrom(board)?.alt ?? ""), 90, "nor a heading");
});

test("every result the server writes gives its card and the text before it", () => {
  for (const { name, alt, text } of RESULTS) {
    const mac = text.join("\n");
    const other = text.filter((line: string) => !line.includes("`tiles open ")).join("\n");
    assert.notEqual(mac, other, "the Mac's line is in the fixture");
    const [, cols, rows] = /\(id a1b2c3, (\d+)x(\d+) cells\)/.exec(mac) ?? [];
    for (const output of [mac, other]) {
      assert.deepEqual(cardFrom(output), { id: "a1b2c3", png: PNG, cols: Number(cols), rows: Number(rows), alt }, name);
    }
  }
});

test("no hostile text reaches the row raw", () => {
  const { entries } = fixture("hostile/text");
  assert.ok(entries.length > 0);
  const sentences: Array<(text: string) => string> = [
    (text) => TEXT.replace("Signups dipped in W3", () => text),
    (text) => TEXT.replace('"Signups dipped in W3" as a column card', () => `a dashboard "${text}" of 4 cards in 2 rows as one picture`),
  ];
  for (const entry of entries) {
    for (const sentence of sentences) {
      for (const title of [entry, `a${entry}b`, entry.repeat(40)]) {
        const card = cardFrom(sentence(title));
        assert.deepEqual([card?.id, card?.png, card?.cols, card?.rows], ["a1b2c3", PNG, 40, 10], JSON.stringify(title));
        const alt = Array.from(card?.alt ?? "");
        assert.ok(alt.length > 0 && alt.length <= 90, JSON.stringify(title));
        // A list of its own: the mod's would pass whatever the mod lets through.
        assert.doesNotMatch(card?.alt ?? "", /[\u0000-\u001f\u007f-\u009f\u2028\u2029\u{e0000}-\u{e007f}\p{Cf}]/u, JSON.stringify(title));
        assert.equal(card?.alt.includes(PNG), false, JSON.stringify(title));
      }
    }
  }
});

test("a folded run yields the card of each finished tiles_chart call, in order", () => {
  const call = { tool: TOOL, isErrored: false, isInterrupted: false };
  const other = TEXT.replaceAll("a1b2c3", "d4e5f6");
  const cards = cardsIn([
    { ...call, output: TEXT },
    { ...call, tool: "Read", output: other },
    { ...call, output: undefined },
    { ...call, isErrored: true, output: other },
    { ...call, isInterrupted: true, output: other },
    { ...call, output: "Tiles' chart refused: highlight[0]: bad" },
    { ...call, output: [{ type: "text", text: other }] },
  ]);
  assert.deepEqual(cards.map((card) => card.id), ["a1b2c3", "d4e5f6"]);
});

test("the card of the chart tool is read under its name and an older server's (ADR-116)", () => {
  const call = { isErrored: false, isInterrupted: false, output: TEXT };
  const named = (tool: string) => cardsIn([{ ...call, tool }]).map((card) => card.id);
  assert.deepEqual(named("mcp__tiles__chart"), ["a1b2c3"]);
  assert.deepEqual(named("mcp__tiles__tiles_chart"), ["a1b2c3"]);
  assert.deepEqual(named("mcp__tiles__theme"), []);
  assert.deepEqual(named("mcp__other__chart"), []);
  // The expanded row's hook asks the same question of its tool's name.
  assert.equal(isChart("mcp__tiles__chart"), true);
  assert.equal(isChart("mcp__tiles__tiles_chart"), true);
  for (const tool of ["mcp__tiles__theme", "mcp__other__chart", "chart", "Read", "", undefined]) {
    assert.equal(isChart(tool), false, String(tool));
  }
});

test("a card wider than its room is fitted to it, its rows scaled with its columns", () => {
  const card = cardFrom(TEXT.replace("40x10", "52x12"))!;
  // The Mac pass's 39-column pane: 52x12 is drawn 39x9, the shape kept.
  assert.deepEqual(fitted(card, 39), { ...card, cols: 39, rows: 9 });
  assert.deepEqual(fitted(card, 34), { ...card, cols: 34, rows: 8 });
  assert.deepEqual(fitted(card, 2), { ...card, cols: 2, rows: 1 }, "never under one row");
  assert.deepEqual(fitted(card, 1), { ...card, cols: 1, rows: 1 });
});

test("a card that fits, or a room that is no whole number of 1 or more, keeps its size", () => {
  const card = cardFrom(TEXT.replace("40x10", "52x12"))!;
  for (const room of [52, 53, 200, 0, -4, 38.5, Number.NaN, Number.POSITIVE_INFINITY, undefined, null, "39"]) {
    assert.equal(fitted(card, room), card, String(room));
  }
});
