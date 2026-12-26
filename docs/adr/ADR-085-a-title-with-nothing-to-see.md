# ADR-085: A title with nothing to see is no title, and a filler among words is a space

- Status: Accepted; amends [ADR-024](ADR-024-security-baseline-in-ci.md)'s F6, whose list holds only format characters, and adds to the corrections of [ADR-020](ADR-020-dashboards.md); amended by [ADR-202](ADR-202-a-dashboard-of-several-cards-always-has-a-title.md), under which a new call of several cards whose dashboard title shows nothing is refused instead of drawn with no heading
- Date: 2026-11-30
- Decision: A title, subtitle, note, axis title or dashboard heading made only of characters that show nothing counts as missing, so the card takes its measure's name, and a filler among other characters is drawn as a space

## Context

U+3164, U+115F, U+1160, U+FFA0 (the Hangul fillers) and U+2800 (the blank Braille cell) have no shape of their own. They are letters and a symbol, not white space and not format characters, so the trim and the F6 check both let them through. The engine's fonts do not hold them, so a card with such a title drew a small box as its title. U+16FE4 (the Khitan filler), U+1D159 (the note with no head) and U+13441 and U+13442 (the blank hieroglyphs) did the same. A title of variation selectors or of a code point Unicode reserves to show nothing drew an empty line, and a lone combining mark drew a stray accent.

## Decision

- `tiles_intent::text::drawable` is applied to every title, subtitle, note and axis title of an intent, to a dashboard's title and note, and to a column's name wherever a card writes it: the title a card is given, the default subtitle, a dumbbell's periods, the hover text, the pane's chip. A run of fillers becomes one space, or none beside another space. A reserved blank goes, and so does a mark with no character to sit on: first in the text, or after a space.
- U+115F and U+1160 stay in a syllable of old Hangul they are part of (U+1100 U+1160 U+11A8, U+115F U+1161), and U+16FE4 after a Khitan character. A variation selector or a mark after a letter or emoji stays.
- The list is the one the Claude Code add-on drops before a title. `fixtures/claude/blank.json` is walked by the tests of both, and the add-on's test holds `tiles-intent/src/marks.rs` to the JavaScript engine's marks.
- Empty text is missing text, as blank text was before. A missing title is the measure's name, then the form's, with the sentence ADR-020 gives; a measure with nothing to see in its name gives the form's. A subtitle, note or axis title is left out. A default subtitle is left out when one of its columns' names shows nothing, and a dumbbell's period of such a name is not written over its dots. Hover text, which is a name and a value on each line, writes the role's name (`y: 412`) there.
- Nothing is refused for a filler. Refusing it costs a failed chart for a character nobody can see. A dashboard whose title was sent but shows nothing draws its cards with no heading and no bar, and the result says so, and that its note was left out when it had one. A note with no title, or with an empty one, is refused as before. A length limit counts what is drawn.
- Where blanks went and text is left, the result says what became of them: "Tiles drew the blank characters in title as spaces.", "Tiles left the blank characters out of title.", or both in one sentence. A dashboard's heading says the same of `dashboard.title` and `dashboard.note`.

## Consequences

- No golden changed: no fixture's title holds these characters.
- A filler in a category label, a series name or a data cell is not changed by this record.
- A new Unicode version's marks are added to `marks.rs` when CI's Node takes that version, since the add-on's test then fails. The add-on lists the marks of Unicode 15 to 17 itself, since the JavaScript engine it runs in may know an older Unicode than the server.
- The text Claude Code shows before a card keeps its own check (`adapters/claude/hooks/card.ts`), since it reads results of older servers too.
