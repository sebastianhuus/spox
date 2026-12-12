status: pending-verification
date: 2026-12-12
tagline: Tell agents that long notes live in Markdown documents beside a spec, plus one project brief

# Spec documents

## Intent
The board app shows Markdown documents kept beside specs, but nothing in spox told agents the convention exists. `format.md` and both skills describe it, so agents write long material as documents and read them before working.

## Acceptance criteria
- [ ] `format.md` has a "Documents" section: the per-spec folder, the brief at `.spox/docs/brief.md`, the reserved name `docs`, that `spox` never reads the folders, and what an orphan is
- [ ] `format.md` tells agents to read the brief if it exists, and a spec's documents before working on it if its folder exists
- [ ] `skills/spox/SKILL.md` and `skills/new-spec/SKILL.md` say the same in a line or two
- [ ] No new commands and no parsing changes

## Non-goals
- `spox` reading, listing or validating documents
- Enforcing the reserved name `docs` in the binary

## Open questions
- `format.md` is copied into every project, and its last sentence names "the board's Checks list", which a reader without the board app does not know. Recommend: say "the board app's Checks list".
- Should `readme.md` mention documents too? Recommend: yes, one bullet, once the uncommitted `uncheck` work in the main checkout is committed, since it also touches the readme.

## Notes
- The convention was decided in the `spox-board` repo, in its `spec-docs` spec; the `format.md` section follows the draft there, with the two reading rules added.
