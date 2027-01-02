# ADR-117: The house type is the maintainer's pick A: the dashboard heading and every card title in the bundled static Inter Medium

- Status: Accepted; supersedes [ADR-020](ADR-020-dashboards.md)'s heading "one step above a card title (18 px against 15)"; amended 2027-01-01: the pane's heading has its own type and pane card titles take 15/19, 500 and -0.01 em whatever the tokens say, while the chat dashboard heading and chat cards keep A
- Date: 2026-12-03
- Decision: The chat dashboard heading is set in the bundled static Inter Medium (500) at 16 px on a 20 px line, tracked -0.01 em, and chat card titles are set from the tokens at 500 tracked -0.01 em with values at 500; the pane's heading is 18 px on a 24 px line at weight 600 tracked -0.015 em with a 12/16 note, and pane card titles are 15 px on a 19 px line at 500 tracked -0.01 em whatever the tokens say; two other type options, B and C, are kept here as documented alternatives and are not shipped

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

- **The heading.** `layout::heading` (the bar of a chat dashboard) sets its title in Inter at weight 500, 16 px, a 20 px line and -0.01 em tracking. The interactive pane's heading (`layout::heading_in` and the kept `layout::heading_kept`) has its own engine constants: 18 px on a 24 px line, weight 600, tracked -0.015 em, its note 12 px on a 16 px line at weight 400 in the muted ink, its text at the card's outer edge 2 px into the tile. Neither carries a heading field in a design pack, so every pack keeps loading.
- **Card titles and values.** On the chat they come from the type tokens: `title_weight` 500, `title_tracking_em` -0.01, `value_weight` 500. The plain tokens in `assets/plain/tokens.json` take them in this change. The house tokens live in the design pack ([ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md)), so the house build takes the same three values from design pack 2, which is pack 1 with those three values and nothing else changed. Pack 2 is made in the private design repository; its file name and SHA-256 join `scripts/design-pack.sha256` when it comes. On the pane only, a card title is always 15 px on a 19 px line at weight 500 tracked -0.01 em whatever the tokens say (ADR-204): these are the approved pane measures (page heading 18/24/600/-0.015 em; heading note 12/16/400 muted; pane card title 15/19/500/-0.01 em), so a design pack with another title size draws its pane titles at 15/19 and its chat titles at its own size.
- **One font, three static weights.** A uses the Inter Medium the engine already bundles (`assets/fonts/Inter-Medium.ttf`, 500). No variable font is added: B and C need one (weights 510 and 590), and both stay out of the bundle.
- **B and C are alternatives for later.** B is a firmer A on the variable font; C is a calmer, smaller scale. Either would need the variable Inter in the bundle, a fourth weight in `Style::drawn_weight`, and its own goldens. They are recorded here so a later iteration can start from these values instead of the demo.
- **Tests.** Card rule T10 in `tests/rules.rs`: the chat heading's style at 16/20 weight 500 and the pane heading's at 18/24 weight 600 tracked -0.015 em at three widths and in every theme, a wrapped heading's line step, the tokens' title and value weights and title tracking with every form's title, and the drawn heading's ink box and ink mass against the bundled `Inter-Medium.ttf` drawn on its own at 16 px and -0.16 px a letter (a measure that tells SemiBold, 18 px and no tracking apart). The plain goldens were blessed for this change ([ADR-006](ADR-006-quality.md)); since the pane got its own heading type, the pane heading and waiting-card baselines carry it.

## Consequences

- Every plain golden with a title, value or heading changed: each form in both themes, the column at 2x, the three headings in both themes and the worst cases.
- The heading's bar is shorter by the line's 2.8 px before it snaps to whole cells, so a dashboard can lose a row in some cell heights.
- A build with design pack 1 draws the new heading with pack 1's card titles and values, the house numbers before A, until pack 2 is pinned: the T10 test of the tokens fails on such a build, which is meant: it says the pack is not A's.
- Related: [ADR-010](ADR-010-engine-v0-1.md), [ADR-020](ADR-020-dashboards.md), [ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md), [ADR-037](ADR-037-plain-theme-for-builds-from-source.md), [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md).
