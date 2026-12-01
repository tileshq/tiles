# Architecture decision records

Each record states one decision, why it was made, and what it costs us. A changed decision takes a new record that supersedes the old one, and both stay; a correction to an old record links to the record that supersedes or amends it.

Older records cite `docs/playbook.md`, `tests/reference.rs` and `tools/`, which live in the private design repository ([ADR-038](ADR-038-open-core-split.md)); [docs/card-rules.md](../card-rules.md) lists the playbook's rules.

`python3 scripts/adr_index.py` prints the table of records from each record's `- Decision:` line; the table is not kept in a file, where the rows of two open pull requests would conflict.

When a decision changes, add `ADR-NNN-short-title.md` with the next number, set the old record's status to "Superseded by ADR-NNN", and link both ways. Take a number no open pull request holds: two records with one number merge without a conflict and then fail CI on main.

Template:

```markdown
# ADR-NNN: Title stated as the decision

- Status: Proposed | Accepted | Superseded by ADR-NNN
- Date: YYYY-MM-DD
- Decision: The decision in one sentence, on this one line

## Context
## Decision
## Consequences
```
