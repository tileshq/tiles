# List the forms

`tiles forms` prints every chart form with one line on when to use it and, under it, each role with its kind, whether it is required and what it means. A model or a person reads it to write an intent.

## Sub-features

- `forms-list` lists all 32 forms in a stable order.
- `forms-roles` lists each form's roles with kind and requirement.
- `forms-options` names, in a form's line, the options beside its roles that it takes: a target rule, a step line, a log scale.

## How a user gets there

- Run `tiles forms`.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.

- **List.** Run `verify/cli/scripts/drive.sh <run> forms forms`. Exit 0; the transcript starts with `column` and lists, in order, `bar`, `line`, `area`, `area-labelled`, `big-number`, `multi-line`, `grouped-bar`, `stacked-bar`, `stacked-100-bar`, `lollipop`, `dot-plot`, `slope`, `dumbbell`, `bullet`, `waterfall`, `scatter`, `histogram`, `box-plot`, `range-bands`, `funnel`, `diverging-bar`, `bump`, `small-multiples`, `calendar-heatmap`, `bar-line`, `donut`, `matrix`, `timeline`, `table`, `band-line` and `flow`.
- **Options.** In the same transcript, `column`'s line ends `Takes a target rule.`, `area`'s and `area-labelled`'s `Takes a target rule and a step line.`, `line`'s and `multi-line`'s `Takes a target rule, a step line and a log scale.`, and `scatter`'s `Takes a log scale.` (ADR-164, ADR-165).
- **Roles.** In the same transcript, `scatter` lists `x` and `y` as `Number, required`, `label` as `Category, optional` and `size` as `Number, optional`.
- **New roles.** In the same transcript, `histogram` lists `x` as `Number, required` and `y` and `threshold` as `Number, optional`, `calendar-heatmap` lists `x`, `row` and `y`, `bar-line` lists `x`, `y` and `line` as required and `series` as optional, `donut` lists `x` as `Category, required` and `y` as `Number, required`, `matrix` lists `x`, `row` and `y`, `timeline` lists `x`, `start` and `end` as `Category, required` (start and end take numbers or ISO dates) and `progress` as `Number, optional`, `table` lists `x` and `y` as required and `columns`, `trend` and `chip` as optional, and `flow` lists `x`, `to` and `y` as required and `label` as optional.

## Gotchas

- A form added in a debug build through `TILES_DEV_ASSETS` does not appear in the release binary; the doctor checks the release binary.
