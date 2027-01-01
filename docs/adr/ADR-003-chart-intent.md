# ADR-003: The model fills a short chart intent (form, fields, claim, highlight, title); Tiles owns the spec

- Status: Accepted; amended by [ADR-012](ADR-012-prototype-parity.md) and by [ADR-066](ADR-066-distribution-forms-and-an-axis-title.md), which adds an optional `axis` key, by [ADR-135](ADR-135-a-waterfall-draws-its-closing-total-row-once.md), which adds an optional `total` key, and by [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), which adds an optional `line_unit` key and lets `fields.y` list measure columns, by [ADR-156](ADR-156-the-mark-the-title-names-takes-the-accent.md), which reads a grouped-bar or bar-line card's missing `highlight` from the line or the one series the title names and lets a bar-line highlight name its line, by [ADR-164](ADR-164-developer-data-log-scale-time-and-size-units-iso-periods-and-long-series.md), which adds an optional `scale` key, by [ADR-167](ADR-167-a-timeline-draws-each-row-from-its-start-to-its-end.md), which adds an optional `today` key, by [ADR-168](ADR-168-a-table-shows-a-dozen-rows-sorted-by-the-measure-its-title-names.md), which lets `fields.columns` and `fields.trend` list columns and `total` name a table's total row, by [ADR-165](ADR-165-a-band-line-form-a-target-rule-and-a-step-line.md), which adds optional `target` and `step` keys, by [ADR-176](ADR-176-an-unknown-form-names-the-form-nearest-it.md), which refuses an unknown form with the form nearest it, and by [ADR-177](ADR-177-a-scatter-takes-a-size-and-named-quadrants.md), which adds an optional `quadrants` key; the hosted intelligence reading ranges is superseded by [ADR-019](ADR-019-copying-without-company-data.md); for cards `tiles_chart` draws, its refusal of a highlight that names no category is superseded by [ADR-020](ADR-020-dashboards.md), which corrects the slips that draw no wrong number and says so in the result; amended 2026-12-21 (below): a highlight is kept only where the title names it
- Date: 2026-10-17
- Decision: The model fills a short chart intent (form, fields, claim, highlight, title); Tiles owns the spec

## Context

In the prototype the model writes a Vega-Lite spec or names a form and passes its rows, and Tiles restyles the result. That costs tokens and fails in known ways: 53 of the 57 gallery specs name example values, so new rows draw the wrong highlight; the colour for a bad result came from a regular expression over the title's words; and research found models pass only 26% of combined answer-plus-chart checks (Text2Vis) even when their chart choice is defensible. Hex compiles its own compact chart language to Vega-Lite with five times fewer tokens. The chart sense (which form, what to colour, what to label) is the product, so it belongs in Tiles, not in each model's prompt.

## Decision

The MCP tool's only chart input is a **chart intent**: about 50 tokens plus the data reference.

```json
{
  "v": 1,
  "form": "bar",
  "title": "Signups dipped in W3",
  "claim": { "kind": "change", "tone": "bad" },
  "fields": { "x": "week", "y": "signups" },
  "highlight": ["W3"],
  "data": { "rows": [{ "week": "W1", "signups": 412 }, { "week": "W2", "signups": 431 }, { "week": "W3", "signups": 298 }] }
}
```

| Key | Meaning | Rules |
|---|---|---|
| `v` | Intent schema version | Required. Tiles accepts the current version and the one before it |
| `form` | The chart form, from the closed list Tiles publishes | Required. An unknown form is refused with the form nearest it where one is, else with the list of forms (ADR-176) |
| `title` | The headline the reader sees: the finding in words | Required, at most 90 characters, plain text |
| `claim` | What kind of finding the title states, and its tone | `kind` from a closed list (`rank`, `change`, `compare`, `trend`, `share`, `distribution`, `relation`, `target`); `tone` is `good`, `bad` or `neutral`. The tone picks the accent colour, replacing the prototype's word list |
| `fields` | Which column fills each role the form declares | Roles per form, below. Every named column must exist in the data |
| `highlight` | The values the title names | Optional, and only when the title makes a claim about the items it names (amendment of 2026-12-21). Each value must occur in the data, or the intent is refused: no silent wrong highlight. Since ADR-240 the named mark takes the accent and the other marks keep their own category colours (bars, columns and side-by-side series) or the context greys (lines) |
| `data` | Where the rows come from | `rows` inline (at most 10,000 rows), or an Omni source (ADR-008). Exactly one |
| `subtitle` | Optional second line | At most 120 characters |

Each form is a data file (ADR-002) that declares its roles and how they map to marks, so validation, the tool description and the drawing all come from the same definition. The form list the model sees is generated from the shipped form files. Roles in use:

| Roles | Forms that use them (examples; the engine round fixes the v0.1 list) |
|---|---|
| `x` (category or time) and `y` (number) | bar, column, line, area, lollipop, dot plot |
| `x`, `y` and `series` | grouped bar, multi-line, slope, stacked bar |
| `x`, `lo`, `hi` | dumbbell, range bar |
| `x`, `y`, optional `size` and `label` | scatter, bubble |
| `y` and optional `target` | big number, bullet |
| `x`, `y` with signed steps | waterfall |

Tiles, not the model, decides the rest from the form, the claim and the data: sort order, the accent on highlighted marks only, values on bars, the axis treatment, number formats, and the zero baseline for bars (`docs/playbook.md`).

### Validation

- Parsing rejects unknown keys and wrong types, so a typo fails loudly instead of being ignored.
- Numbers must be finite. Strings are plain text: control characters are refused (ADR-009).
- Every refusal names the key, the problem and the fix in one line, because the reader is a model that will retry.
- The MCP tool's input schema is generated from the Rust types in `tiles-intent`, so the schema the model sees and the parser cannot drift apart.
- A change of shape bumps `v`. The parser keeps accepting the previous version for one release, with a fixture for each.

### Later

- **Vega-Lite bridge:** a model-written Vega-Lite spec compiled in a sandboxed embedded engine with no network and no file access, its scene drawn by our renderer and card. It covers the long tail; the native forms stay the default.
- **Filters** (stage 2, ADR-001) arrive as a new key with a version bump.
- **Shape-only hosted intelligence** (ADR-005) can fill an intent from column types and ranges without seeing values.

## Amendment, 2026-12-21: a highlight only where the title names it

The highlight rule was settled on 21 Dec 2026: a card highlights only when its title makes a claim about specific items, such as "Signups dropped in W3" or "Berlin leads". A plain trend or overview chart gets no highlight, so one series draws every mark in the accent (playbook K3) and several series keep their category colours. K1, the accent only on what the title names, stays for titles that name items.

- **The model is told the rule.** The chart tool's description, the `highlight` key's description and the session instructions say it, each with one example of a title that names an item and one of a plain overview title.
- **The engine drops a highlight the title does not name.** In the correction pass of the cards `tiles_chart` draws (ADR-020), after a value is read as its row's category, each highlighted label is kept only if the title holds it, or the text the call sent for it ("Orders peaked at 9" keeps a highlight sent as `9`), as written, case ignored, as whole words: `Berlin` is named in "BERLIN leads", `ENTERPRISE` in "Enterprise leads", and `W3` in "Signups dropped in W3", but `W3` not in "W30 set a record", and `New York` is not named in "York and Berlin trail". A label that starts or ends with a sign or a bracket, such as `[10, 20]`, needs no word edge on that side. A label of one or two characters is often also a common word, so it is named only as written: "Revenue by country in 2026" does not name `IN`, while "Plan A leads" names `A`. A single letter that is one of the card's own series or categories, standing as the title's first word, which is capitalized anyway, is ambiguous, not unnamed: a highlight the call sent for it is kept ("B beat A on conversion" keeps `B`, and "A look at plan revenue" keeps a highlight sent as `A`), but with no highlight sent, a series that is such a letter makes the card read nothing from the title rather than fall back to another series, though a line the title names still takes the accent, while a single-letter category is read like any other category subject (ADR-156). A date period, as Omni and warehouse sources write it (`2026-07`, `2026-07-01`, `2026-Q3`), is also named by its month's name, full or three-letter, or its quarter, but only where it is the card's only period in that month or quarter, and, where the year of one of the card's periods sits right beside the month or quarter word ("July 2026", "2026 Q3"), only a period of that year (a year elsewhere in the title, as in "July topped 2025's record", or any other four-digit number, such as a count of 1500, restricts nothing): "July was the busiest month" names `2026-07-01` on a card of one day per month, and "Q3 led" names `2026-Q3`, while "Daily signups in July" names no day of a daily card, "Q3 orders by month" names none of Q3's three months, and "July 2026 set a record" names `2026-07` but not `2025-07`. A day `YYYY-MM-DD` is also named by its month's name beside its day number, also written as an ordinal with the ending that fits the number ("July 4", "4 July", "Jul 4", "July 4th", "July 21st", but not "July 4st"), kept to the card year beside that pair, so "Signups spiked on July 4" and "Signups spiked on July 4th" name `2026-07-04` on a daily card. A month word that is also a common word, "may", "march" or "mar", names a month only where it is capitalized, or beside a card year or a day number, so "Signups peaked in May" and "Revenue fell in March" name `2026-05` and `2026-03`, while "Signups may recover" names no `2026-05`. As the title's first word, which is capitalized anyway, it names its month unless the word after it, as a whole word with only space between, shows the common word (any punctuation after the first word, as in "May: the busiest month" or "March, the record month", or a compound such as "May all-time high" or "March on-time deliveries", means the month): after "may" a subject or determiner, or there (we, you, I, they, he, she, it, this, these, those, the, our, your, all, each, every, some, there, their, his, her, its, my, no), after "march" or "mar" forward, onward, onwards, the, our or your, or to followed by a determiner or possessive (a, an, the, our, your, their, its, my, his, her, this, that, these, those), so "March ahead of forecast", "March on track for record signups", "March to June signups", "March to Q2 revenue" and "March to year-end" still name the month. A known limit: a range written with a determiner after "to", as in "March to the end of June signups" or "March to this year's peak", reads "March" as the verb, so it names no month. So "May was the busiest month", "March set a record" and "Mar signups peaked" name `2026-05` and `2026-03`, also on a line or grouped-bar card whose series are `EU` and `US`, while "May we suggest a look at 2026", "May the best plan win", "May there be growth", "March forward: monthly revenue", "March to a record" and "Mar the record?" name no month. A year-only label such as `2026` is named as written. Any other label must appear as written, so "Berlin leads" does not name `Berlin, DE`. The same rule tells which line or series a grouped-bar or bar-line title names when no highlight is sent (ADR-156). Of several labels, the named ones stay; with none named, the card draws as an overview, unless the line or one series the title names then takes the accent (ADR-156), and the result says the rest was left out. On bar-line, a highlight naming the line keeps the line alone only where the title names the line; otherwise the line is left out like any other label and the rest are judged on their own, so "Trials peaked in Jun" keeps `Jun`. A highlight the title names is never dropped by this check. The result says what was left out, quoting only what the call sent, never a label read from rows the model may not see (ADR-013).
- `tiles render` draws an intent unmended, as before, so the engine's fixtures and goldens are unchanged.

## Consequences

- A model only has to pick a form, name the columns and state the finding, which weaker models do reliably.
- Every form is authored by us. Adding one is a form file plus its golden images, unless it needs a mark type the core lacks. The 57 prototype specs are the reference for which forms to build first.
- The intent is the format the eval set (ADR-006) and the preference data record.
