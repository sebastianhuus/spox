status: completed
date: 2026-12-16
tagline: `spox answer` — write the user's answer under an open question, so apps never edit a spec themselves

# Answer open questions

## Intent
The user (2026-12-16) has far more open questions than they can get through, and wants to answer them where they read them in the board app: by taking the recommendation, or in their own words. The board changes a spec only through `spox`, and `spox` cannot edit open questions (noted in `uncheck-criteria`). `spox view --questions` lists a spec's open questions with labels, `spox answer` writes an `Answer:` line under one and `spox unanswer` takes it back. The question stays under Open questions until an agent has acted on the answer. The board's side is its `swift-answer-questions` spec.

## Acceptance criteria
Written by the agent on 2026-12-16; they need the user's confirmation.
- [x] `spox view --questions <spec>` lists the spec's open questions, each with a 4-char hex label, and shows the answer of one that has it
- [x] A question is a top-level bullet or numbered item in a section whose heading (level 2 or deeper) contains "open question", outside code fences; indented lines under it belong to it
- [x] A question's label is made from its text as a criterion's is, from all its lines without the answer, so it stays the same when the question is answered and when other questions come and go
- [x] `spox answer <spec> <label> <text>` writes `  Answer: <text>` under the question's last line, and no other byte of the file changes (line endings and the final newline included)
- [x] Answering an answered question replaces its answer, and `spox unanswer <spec> <label>` removes it, leaving the file as it was before the answer
- [x] An answer of several lines has every further line indented under `Answer:`, with blank lines left out, so that no line of it can read as a criterion, a question, a heading or the status line
- [x] `spox answer` and `spox unanswer` also take the question's position number, as `check` does
- [x] Both refuse to write if the spec has not been read, or has changed since it was last read, as `check` does
- [x] An unknown label, an out-of-range position, a label that two questions share, an empty answer and an answer with a line that would open a code fence each exit non-zero and leave the file unchanged
- [x] The behaviour above is covered by tests that run the built binary
- [x] `format.md` and the skill (`SKILL.md`, `sdd.md`) say what an `Answer:` line means: the agent working on the spec does what it asks, then moves the question and answer to Notes as `Decided: ...`; `as recommended` means take the `Recommend:`
- [x] The skill says answering is the user's act, and neither `allowed-tools` nor the permissions written by `spox init` and `spox skill install` allow `answer` or `unanswer`, so an agent cannot quietly answer its own question
- [x] `spox help` and `readme.md` cover the three new forms

## Non-goals
- Choices written per question (several named options to pick from).
- Moving an answered question to Notes, or acting on it: that is the agent's work.
- Changing a question's text, adding questions or editing Notes.
- Counts of open questions in `spox list` or `spox attention`.

## Open questions
- Should `spox answer` add the date to the answer? Recommend: no; git records when, and whoever moves it to Notes dates the `Decided:` line.
- Should the other ways a question can be written (a bold numbered line, a paragraph that asks, an "Open question:" heading) be answerable? Recommend: no; the board still counts them, and they can be rewritten as list items.
- Should `spox view -c` also mention that answers are waiting, so an agent does not miss them? Recommend: yes, one line such as `2 answers waiting`, since the skill has agents run `view -c` before they check.

## Notes
- The list rule follows the board's counting rule (`OpenQuestions.swift` in spox-board, ported from its earlier Python version) for list items. Two cases there must be followed too: where a section has bold numbered lines, those are the questions and the bullets under them are not; a section that only says "None" holds no question.
- Why a separate `Answer:` line and not Notes: an answer may ask for work, and a line in Notes reads as settled.
- `check` rebuilds the file from `lines()`, which turns Windows line endings into `\n`. `answer` must not.
- `criterion_label` in `src/main.rs` can be used for the label as it is.
