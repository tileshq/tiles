# ADR-117: The house type is the maintainer's pick A: the dashboard heading and every card title in the bundled static Inter Medium

- Status: Accepted; supersedes [ADR-020](ADR-020-dashboards.md)'s heading "one step above a card title (18 px against 15)"
- Date: 2026-12-03
- Decision: The dashboard heading is set in the bundled static Inter Medium (500) at 16 px on a 20 px line, tracked -0.01 em; card titles are set at 500 tracked -0.01 em and values at 500; two other type options, B and C, are kept here as documented alternatives and are not shipped

## Context

The heading of a dashboard was the card title's type scaled by 1.2 (18 px on a 22.8 px line at the title's weight, 600), and card titles and values were set at 600. Next to the cards the heading read loud, and the titles heavier than the marks they name.

The maintainer compared four real four-card dashboards, drawn by `tiles mcp` through scratch switches on the Mac, and picked A:

| Option | Heading | Card titles | Values | Font |
|---|---|---|---|---|
| Today | 18 px, 600, 0 em | 15 px, 600, 0 em | 600 | bundled static Inter |
| **A** | **16 px on 20, 500, -0.01 em** | **15 px, 500, -0.01 em** | **500** | **bundled static Inter** |
| B | 16 px on 20, 510, -0.012 em | 15 px, 590, -0.01 em | 510 | variable Inter |
| C (calm) | 15 px on 19, 510, -0.01 em | 14 px on 18, 510, -0.006 em | 510 | variable Inter |

## Decision

- **The heading.** `layout::heading` (the bar of a dashboard) and `layout::heading_in` (the interactive pane) set their title in Inter at weight 500, 16 px, a 20 px line and -0.01 em tracking. These four values are engine constants, as the heading's scale was before: a design pack carries no heading field, so every pack keeps loading.
- **Card titles and values.** They come from the type tokens: `title_weight` 500, `title_tracking_em` -0.01, `value_weight` 500. The plain tokens in `assets/plain/tokens.json` take them in this change. The house tokens live in the design pack ([ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md)), so the house build takes the same three values from design pack 2, which is pack 1 with those three values and nothing else changed. Pack 2 is made in the private design repository; its file name and SHA-256 join `scripts/design-pack.sha256` when it comes.
- **One font, three static weights.** A uses the Inter Medium the engine already bundles (`assets/fonts/Inter-Medium.ttf`, 500). No variable font is added: B and C need one (weights 510 and 590), and both stay out of the bundle.
- **B and C are alternatives for later.** B is a firmer A on the variable font; C is a calmer, smaller scale. Either would need the variable Inter in the bundle, a fourth weight in `Style::drawn_weight`, and its own goldens. They are recorded here so a later iteration can start from these values instead of the demo.
- **Tests.** Card rule T10 in `tests/rules.rs`: the heading's style in the bar and the pane at three widths and in every theme, a wrapped heading's line step, the tokens' title and value weights and title tracking with every form's title, and the drawn heading's ink box and ink mass against the bundled `Inter-Medium.ttf` drawn on its own at 16 px and -0.16 px a letter (a measure that tells SemiBold, 18 px and no tracking apart). The plain goldens were blessed for this change ([ADR-006](ADR-006-quality.md)).

## Consequences

- Every plain golden with a title, value or heading changed: each form in both themes, the column at 2x, the three headings in both themes and the worst cases.
- The heading's bar is shorter by the line's 2.8 px before it snaps to whole cells, so a dashboard can lose a row in some cell heights.
- A build with design pack 1 draws the new heading with pack 1's card titles and values, the house numbers before A, until pack 2 is pinned: the T10 test of the tokens fails on such a build, which is meant: it says the pack is not A's.
- Related: [ADR-010](ADR-010-engine-v0-1.md), [ADR-020](ADR-020-dashboards.md), [ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md), [ADR-037](ADR-037-plain-theme-for-builds-from-source.md), [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md).
