// Reads the card a Tiles chart result describes, for the mod's Image.
//
// The result's text says `(id a1b2c3, 52x12 cells)` and, as its last
// `PNG:` line, `PNG: <cache>/cards/a1b2c3.png`; the MCP server's text result carries both. The output a ToolResult row
// or a ToolGroup call carries may be the content blocks, a result object
// holding them, or the joined text, so all three are read.

export interface CardRef {
  id: string;
  png: string;
  cols: number;
  rows: number;
  alt: string;
}

function texts(output: unknown): string[] {
  if (typeof output === "string") return [output];
  if (Array.isArray(output)) return output.flatMap(texts);
  if (output && typeof output === "object") {
    const o = output as { type?: unknown; text?: unknown; content?: unknown };
    if (o.type === "text" && typeof o.text === "string") return [o.text];
    if (o.content !== undefined) return texts(o.content);
  }
  return [];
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

/** The server's longest title, in characters (tiles_intent's MAX_TITLE_CHARS). */
const MAX_ALT_CHARS = 90;

/** The marks Unicode 15 to 17 added: the JavaScript engine's own list is as
 * old as the engine, and the server's is Unicode 17 (tiles-intent's marks.rs). */
const NEWER_MARKS =
  String.raw`\u{897}\u{cf3}\u{ece}\u{1acf}-\u{1add}\u{1ae0}-\u{1aeb}\u{10d69}-\u{10d6d}` +
  String.raw`\u{10efa}-\u{10eff}\u{11241}\u{113b8}-\u{113c0}\u{113c2}\u{113c5}\u{113c7}-\u{113ca}` +
  String.raw`\u{113cc}-\u{113d0}\u{113d2}\u{113e1}-\u{113e2}\u{11b60}-\u{11b67}\u{11f00}-\u{11f01}` +
  String.raw`\u{11f03}\u{11f34}-\u{11f3a}\u{11f3e}-\u{11f42}\u{11f5a}\u{13440}\u{13447}-\u{13455}` +
  String.raw`\u{1611e}-\u{1612f}\u{1e08f}\u{1e4ec}-\u{1e4ef}\u{1e5ee}-\u{1e5ef}\u{1e6e3}\u{1e6e6}` +
  String.raw`\u{1e6ee}-\u{1e6ef}\u{1e6f5}`;

/** The blank characters before a title, but for a Hangul filler that leads a
 * syllable of old Hangul. */
export const BLANK = new RegExp(
  String.raw`^(?:(?!\u115f(?:[\u1161-\u11a7\ud7b0-\ud7c6]|\u1160[\u11a8-\u11ff\ud7cb-\ud7fb]))[\s\p{Default_Ignorable_Code_Point}\p{M}\u2800\u{13441}\u{13442}\u{1d159}${NEWER_MARKS}])+`,
  "u",
);

/** What Claude Code shows in the picture's place: `title` made safe, without
 * the blank characters before it (spaces, the fillers, variation selectors,
 * marks with no letter to sit on: what tiles_intent::text drops), at most
 * MAX_ALT_CHARS long and cut at a word, much as the server cuts a title, or
 * `Chart` when nothing of it can be seen. */
function altFrom(title: string): string {
  const seen = clean(title).replace(BLANK, "").trimEnd();
  const chars = Array.from(seen);
  if (chars.length <= MAX_ALT_CHARS) return seen || "Chart";
  const cut = chars.slice(0, MAX_ALT_CHARS - 1);
  const word = cut.lastIndexOf(" ");
  return `${cut.slice(0, word > cut.length / 2 ? word : cut.length).join("").trimEnd()}…`;
}

const clamp = (n: number) => Math.min(255, Math.max(1, Math.round(n)));

export function cardFrom(output: unknown): CardRef | null {
  const text = texts(output).join("\n");
  // The server writes its own `PNG:` line after the value lines, so the
  // last one is the card's; it must name that card's file in a `cards`
  // folder, which no value line can fake. The file names the id, so an id
  // clause the model wrote into a title is not taken for the card's.
  const png = Array.from(text.matchAll(/^\s*PNG: (\/.+\.png)\s*$/gm)).at(-1)?.[1];
  const id = /\/cards\/([0-9a-f]{6})\.png$/.exec(png ?? "")?.[1];
  if (!png || !id || png.split("/").includes("..")) return null;
  const clause = new RegExp(`\\(id ${id}, (\\d{1,4})x(\\d{1,4}) cells\\)`).exec(text);
  if (!clause) return null;
  const [, cols, rows] = clause;
  // Claude Code shows `alt` until it draws the picture, so it holds the
  // card's title, or the heading of a dashboard of several cards, and never
  // the path. Only the text before the id, on its line, is read: a dashboard
  // lists its cards' titles after.
  const [, title, heading] =
    /^Tiles drew (?:"(.*)" as a |a dashboard "(.*)" of \d+ cards in \d+ rows as one picture )/.exec(
      text.slice(0, clause.index).split("\n").at(-1) ?? "",
    ) ?? [];
  return {
    id,
    png,
    cols: clamp(Number(cols)),
    rows: clamp(Number(rows)),
    alt: altFrom(title ?? heading ?? ""),
  };
}

/** The columns left of a standalone tool row's result block: the `  ⎿  `
 * Claude Code draws it under. A folded group's lines start at the
 * conversation's left edge, and so do the cards the mod draws there. */
export const RESULT_INDENT = 5;

/** `card` within `room` columns, its rows scaled with its columns so the
 * picture keeps its shape. Claude Code scales a picture to fill its box and
 * cuts a box wider than the conversation at the edge, so a card made for a
 * wider pane lost its right side. A card that fits is
 * drawn at its own size, never wider; a room that is not a whole number of 1
 * or more leaves it so. */
export function fitted(card: CardRef, room: unknown): CardRef {
  if (!Number.isInteger(room) || (room as number) < 1 || card.cols <= (room as number)) return card;
  const cols = room as number;
  return { ...card, cols, rows: clamp((card.rows * cols) / card.cols) };
}

/** The chart tool as Claude Code names it (ADR-116). */
export const TOOL = "mcp__tiles__chart";
/** The same tool under an older Tiles server's name, whose cards still show. */
const OLD_TOOL = "mcp__tiles__tiles_chart";

/** Whether a tool call is the chart tool, under either name: both hooks ask. */
export function isChart(tool: unknown): boolean {
  return tool === TOOL || tool === OLD_TOOL;
}

/** The cards a folded run of tool calls holds, in the order the model made them. */
export function cardsIn(
  calls: ReadonlyArray<{ tool: string; isErrored: boolean; isInterrupted: boolean; output?: unknown }>,
): CardRef[] {
  return calls.flatMap((call) => {
    if (!isChart(call.tool) || call.isErrored || call.isInterrupted) return [];
    const card = cardFrom(call.output);
    return card === null ? [] : [card];
  });
}
