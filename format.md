status: reference

# Spec format

Each spec is a single Markdown file in this folder. The first line is always:

```
status: <value>
```

followed immediately by a second line giving the spec's creation date:

```
date: <YYYY-MM-DD>
```

`date` is set once, when the spec is created, and never edited afterward — it's used to sort specs within a status group, newest first. Specs written before this field existed have no `date` line; they sort as oldest within their group.

Optionally, a third frontmatter line gives a one-line, glanceable description of the spec:

```
tagline: <short one-line description>
```

`tagline` is shown by `spox list -t`. It's optional — specs without one still list normally under `-t`, just with no tagline text.

Valid statuses:

| Status | Meaning |
|---|---|
| `draft` | Being written, not ready to implement |
| `ongoing` | Actively being built |
| `pending-verification` | Built, awaiting confirmation it works as intended |
| `completed` | Built and verified |
| `discarded` | Decided against — keep the file for context |

## File naming

Use short kebab-case names that describe the feature or system, not the task.
Good: `map-grid.md`, `pawn-needs.md`, `trust-system.md`
Avoid: `implement-map.md`, `fix-camera.md`

## Structure

After the status and date lines, each spec follows this shape:

```markdown
status: ongoing
date: 2026-03-14

# Title

## Intent
What this is for and why it exists. One paragraph max.

## Acceptance criteria
- [ ] Something verifiable — can be checked by running the game or a test
- [ ] Another criterion

## Non-goals
What's explicitly out of scope for this spec. Optional — omit if there's nothing worth excluding.

## Open questions
Optional — omit if there are none.
- A non-blocking question? Recommend: a suggestion, if you have one.

## Notes
Design decisions, answered questions as "Decided: ...", or implementation detail worth preserving.
```

Acceptance criteria should be things you can actually check — visible in the running game,
covered by a test, or confirmed by reading the output. Vague criteria ("feels good", "works well")
belong in Notes, not criteria.

Open questions are optional. One bullet per unresolved, non-blocking question, with `Recommend: ...`
when there's a suggestion. A question that blocks the work is asked at once, not recorded here. When a
question is answered, remove it and record the outcome in Notes as `Decided: ...`. Never write a
question as `- [ ]` — spox counts every `- [ ]` as an acceptance criterion.

Non-goals are optional but useful whenever a feature request could plausibly be read as bigger
than intended — they record what was deliberately excluded, not just what wasn't mentioned.

## Documents

Long notes, research and big decisions do not belong inside a spec; write them as Markdown
documents beside it. A spec's documents are the `.md` files in a folder named after it
(`trust-system.md` has `trust-system/handoff-2026-11-22.md`); the spec itself stays loose in
`.spox`. The project's own brief, one document about the whole project, is `.spox/docs/brief.md`.
The folder name `docs` is reserved: no spec is called `docs`.

Read `.spox/docs/brief.md` if it exists. Before working on a spec, read its documents if its
folder exists — `spox view` shows only the spec file.

Only the spec file is read for `status:`, criteria and open questions; `spox` never opens the
folders, so a `- [ ]` in a document is never counted.

A document has no fixed shape (a short one that works: Context, Decision, Why, Alternatives).
A folder with documents but no spec of that name is an orphan, which the board's Checks list shows.
