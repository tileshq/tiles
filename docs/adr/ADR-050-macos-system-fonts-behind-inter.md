# ADR-050: macOS system fonts set what Inter cannot, an emoji joiner is accepted, and a cut right-to-left label ends on its left

- Status: Accepted; amended by [ADR-157](ADR-157-the-daily-run-fails-while-no-macos-font-baseline-is-checked.md): a Mac whose fonts differ from the record says SKIPPED, naming them, in the run and the job summary, and CI's daily run fails on it; amended 2026-12-27 (below): PingFang SC has no Korean, so Apple SD Gothic Neo, tried last, sets Hangul; amended by [ADR-215](ADR-215-a-wrapped-texts-lines-run-as-the-whole-text.md): each line of a wrapped title, subtitle, note or heading runs as the whole text does, right to left when its first letter is Hebrew, Arabic, Syriac, Thaana or N'Ko
- Date: 2026-10-21
- Decision: On macOS, PingFang SC, Geeza Pro, Apple Color Emoji and Apple SD Gothic Neo set the characters Inter lacks (emoji in colour), Skia's own fallback stays off, and the goldens for them run only on a Mac whose fonts match the recorded digests; an intent may hold a zero width joiner between two emoji; a cut right-to-left label puts its ellipsis on its left

## Context

The worst-case goldens ([ADR-049](ADR-049-worst-case-cards.md)) showed three faults that needed more than a local fix:

- The engine bundles Inter 400, 500 and 600 and turns font fallback off (playbook T1, [ADR-002](ADR-002-native-engine.md), [ADR-010](ADR-010-engine-v0-1.md)), so 王秀英, نور الهدى عبد الرحمن, 🦊 and 👩🏽 drew as empty boxes on every form.
- A model that sent `👩🏽‍💻 Priya` was refused with "contains the invisible character U+200D", while `text::strip_format` keeps that same joiner in an Omni cell ([ADR-024](ADR-024-security-baseline-in-ci.md), F6).
- A label too wide for its room kept its first characters and put the ellipsis after them. For an Arabic name that cut is right, since the name reads from the right, but the ellipsis then drew on the name's right, away from the cut.

Tiles ships for macOS only ([ADR-035](ADR-035-macos-package-and-tiles-setup.md)), and every Mac carries fonts for these scripts.

## Decision

- **Four macOS fonts sit behind Inter.** On macOS, `text::Fonts` asks Skia's font manager for PingFang SC (Chinese and Japanese), Geeza Pro (Arabic), Apple Color Emoji and Apple SD Gothic Neo (Korean, amendment of 2026-12-27), at 400, 500 and 600, and registers each one the machine has. The paragraph tries Inter first, then those four in that order, for each character. Skia's own fallback stays off, so no other system font is ever used, and no font is added to the binary. PingFang SC, Geeza Pro and Apple SD Gothic Neo glyphs are drawn as unhinted outlines like Inter's. Apple Color Emoji glyphs are colour pictures with no outline, so they are drawn as glyphs in their own colours, taking only the item's fade and opacity.
- **A card is the same on one machine, and the goldens are the same in CI.** The system fonts change between macOS releases, so a card with CJK, Arabic or emoji text can differ from one Mac to another, and stays the same on any one Mac. A card in Inter alone is unchanged everywhere. Off macOS, or where a font is missing, those characters draw as empty boxes, as before. The worst-case goldens in `worst-case/` are drawn with `Engine::inter_only` on every machine. The worst cases holding a character Inter lacks are also drawn with the system fonts against `worst-case-macos/`, whose `fonts.txt` records each font's family, weight and a digest of its `head` table. A machine whose fonts differ from that record, Linux and the macOS CI runner among them, prints that it checked those cases with Inter alone; `TILES_BLESS=1` on a Mac redraws them and rewrites the record.
- **An intent may hold a zero width joiner between two emoji.** `text::first_refused` is the input check for every text the model sends, a dashboard's title and note and a missing title's fallback to the measure's column name included: every unsafe character ([ADR-009](ADR-009-security-baseline.md)) is refused as before, except U+200D with an emoji on each side, an emoji presentation selector allowed before it, which is the rule `strip_format` already applies to fetched cells. A joiner between letters, at either end, or beside another joiner is still refused. Printed text is unchanged: every output path still removes the joiner, so the terminal shows `👩🏽💻` where the card draws one emoji. The hostile corpus holds both an emoji sequence, which an intent accepts, and a joiner between letters, which it refuses.
- **A cut right-to-left label has its ellipsis on its left.** When a label's first letter is Hebrew, Arabic, Syriac, Thaana or N'Ko, the engine still keeps its logical start and cuts its end, and puts the ellipsis before the kept text, so it draws at the label's visual left where the cut is. Where two such labels would print alike and each shows the word where it differs, an ellipsis on one side only of that word likewise goes to the other logical end, so it draws on the side of its cut; an ellipsis between two kept parts or on both sides is unchanged.

## Amendment, 2026-12-27: Korean is set in Apple SD Gothic Neo

This record said PingFang SC sets Chinese, Japanese and Korean. It has no Hangul: on a Mac, its faces hold no precomposed syllable (U+AC00 to U+D7A3) and no Hangul letter (U+1100 to U+11FF, U+3130 to U+318F), so every Korean label fell through to Inter's empty boxes, as off macOS. Apple SD Gothic Neo, on every Mac, holds them.

- **Apple SD Gothic Neo is the fourth font, tried last.** It also holds Chinese characters, kana and some symbols, so it comes after PingFang SC, Geeza Pro and Apple Color Emoji: a character one of those sets stays in it, Chinese keeps PingFang SC, and only characters that drew as boxes change. Kana is one of those where PingFang SC has none, as on the macOS 15 CI runner: there it was drawn as boxes, and is now set in Apple SD Gothic Neo. A test in `text.rs` checks that Korean is set in Apple SD Gothic Neo and Chinese in PingFang SC on macOS, that kana is set in one of the two, and that all stay in Inter elsewhere.
- **A Korean worst case is checked on the Mac.** `column-korean` holds precomposed Korean in its title and labels. Its Inter-only golden draws boxes, as every Korean worst case does off macOS; its `worst-case-macos/` baseline draws the Korean, and `fonts.txt` records Apple SD Gothic Neo's digests beside the other three, which are unchanged. With the fourth font loaded, every earlier macOS baseline drew pixel for pixel as before.

## Consequences

- The release card can show Chinese, Japanese, Korean, Arabic and emoji labels. A Mac without one of the four fonts draws boxes for that script only.
- Only a Mac whose fonts match `fonts.txt` checks the system-font goldens. Neither CI runner does, so a change to how they draw is seen on that Mac, not in CI.
- The Inter-only goldens of `multi-line-worst` and `slope-worst` change: their boxed Arabic name is cut, and its ellipsis moves to the left. `column-zwj` draws instead of being refused, and `multi-line-rtl` adds a long Arabic name that is cut.
- A label that starts in Latin and ends in Arabic keeps its ellipsis on the right, which can sit away from the cut.
