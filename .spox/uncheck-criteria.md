status: completed
date: 2026-11-28
tagline: `spox uncheck` — untick criteria, so every tick, untick and status change can go through spox

# Uncheck criteria

## Intent
spox can tick a criterion but not untick one, so anything that needs to untick has to edit the spec file by hand. `spox uncheck` closes that gap, so that integrating apps can make all their spec changes through spox. That makes spox the main point of contact for people who want to work with these specs and the agents built around them. Unticking a criterion on a completed spec moves it one step back, to `pending-verification`.

## Acceptance criteria
- [x] `spox uncheck <spec> <label>` turns the checked criterion with that label back into `- [ ]`, keeps the criterion's text and label, and changes no other criterion
- [x] `spox uncheck <spec> <n>` unticks the nth checked criterion, and `spox uncheck <spec> all` unticks every checked criterion, matching the forms `spox check` takes
- [x] Unticking a criterion on a `completed` spec, by any of these forms, sets its status to `pending-verification` and prints the change
- [x] Unticking on a spec with any other status leaves the status as it is
- [x] `spox view --checked <spec>` lists the checked criteria with their labels, so a label can be found after the criterion has been ticked
- [x] `spox uncheck` refuses to write if the spec has not been read, or has changed since it was last read, as `spox check` does
- [x] An unknown label, an out-of-range position, a malformed criterion argument or a label shared by several checked criteria exits non-zero and leaves the file unchanged
- [x] The behaviour above is covered by tests that run the built binary
- [x] `spox help`, `readme.md`, the `spox` skill (including `sdd.md` and `allowed-tools`) and the permissions written by `spox init` / `spox skill install` cover `uncheck`

## Non-goals
- Changing the integrating apps themselves. They are not part of this repo.
- New commands for other kinds of spec edits (creating specs, editing criterion text or prose)
- Any change to what `spox check` or `spox status` do

## Open questions
- Which changes do the integrating apps make besides ticking, unticking and setting status? spox has no command for creating a spec or editing criterion text, Notes or Open questions, so "all spec changes through spox" only holds if the apps need none of these. Recommend: list what each app writes today and cover each real gap in a follow-up spec.
- Should unticking on a `pending-verification` spec move it further back, to `ongoing`? It currently stays where it is. Recommend: keep it, since failing verification doesn't always mean work has restarted, and `spox status` can make that move explicitly.
- Do the apps need machine-readable output? `view -c` and `view --checked` print a tree whose long lines wrap (at 80 columns when piped), which is fragile to parse. Recommend: add `--json` to the view commands if an app has to read criteria through spox.

## Notes
- Completed goes back to `pending-verification` because it is one step back in the status order: the work is built, but no longer confirmed.
- Labels are a hash of the criterion text, so a criterion has the same label ticked or unticked.
- Positions and label collisions are counted among checked criteria only, mirroring how `check` counts open ones.
- `- [X]` counts as checked too, since an editor other than spox may have written it.
- Apps should use labels rather than positions: positions shift after every tick or untick.
