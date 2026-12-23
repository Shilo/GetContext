# Readable review

December 23, 2026 · [Prototypes and the app before](archive/2026-12-23-readable-review/README.md) · Owner feedback: pending

The owner found the app still not intuitive or readable enough, the diff above all, and asked for a redesign that challenges GitHub, GitKraken, GitHub Desktop and other diff readers. Three models (Opus 5.6, Fable 5.2 and GPT 6.3 astra) worked apart on one brief, each with a prototype. The result was built in the app, and the same three then tried to break it.

## What was wrong

Contrast was fine. The trouble was that everything was equally loud, and some of it misled.

- Tint covered 40% of the window, most of it one new file where every line was green and none stood out.
- In dark mode a changed line stood out more than the word that changed in it.
- Keywords were red and tags green, the colors of removed and added code.
- Line numbers ran backwards (19, 8, 20), because one column mixed two files.
- Unrelated lines were compared word by word, long lines were cut off without a sign, and `@@ -13,7 +13,10 @@` was the loudest row on the page.
- No visible list said how many files there were or which were left.

## What the other tools do better, and what they do not

| Tool | Taken | Left |
| --- | --- | --- |
| GitHub | Gutter stronger than row, a card and sticky header per file, a Viewed checkbox that is state and action in one, the function name between hunks | 12 px text on 24 px rows, comments at 2.8:1 on marked words in dark, red keywords, new files filled green, alphabetical order |
| GitHub Desktop | One marked range per edited line, in plain ink | 11 px text, one file at a time |
| GitKraken | Nothing | Three view switches, wrap, blame and a revert button on every hunk |
| Sublime Merge, VS Code, Zed | A quiet row for folded lines, name before folder, one scroll | Three columns, split by default, stage buttons on every hunk |
| Kaleidoscope, Beyond Compare, delta, Difftastic, Gerrit, Graphite, Reviewable | Unfolding in place, version-aware marks | More layouts to choose from, hiding "unimportant" edits, marking on view |

**GitHub is the most familiar, not the most readable.** Its order of emphasis and its navigation are good. Its letters are smaller and its marked words harder to read than this app's were before the change. Only GitHub was measured; the others were judged from their documentation.

## What was built

| Part | Now |
| --- | --- |
| Order of emphasis | The changed words, then the gutter, then the row, which is faint |
| New and deleted files | Plain code with a colored gutter and a label. A tint on every line marks nothing |
| Syntax | Four hues, none of them red or green. Removed code has one muted ink. The colorblind palette has its own strings |
| Word marks | One range per edited line. A line is compared with the one it resembles, not with the one in the same position. No marks when both lines are mostly rewritten |
| Folded lines | "12 unchanged lines" and the function below them. A click, or Tab and Enter, unfolds 20 lines at each end, in Review, History and Compare |
| Long lines | Wrap, indented under their own code |
| Files | Cards with a sticky header, name before folder, and a **Reviewed** checkbox |
| File list | Under the open folder in the sidebar: progress, what is reviewed, new, deleted or changed again, and where the page is |
| Words | "Reviewed" and "left". "Unread" is gone |

Measured on the demo at 1440 by 900:

| | Before | After |
| --- | ---: | ---: |
| Window tinted | 40% | 10% |
| Dark: how far a changed line, then its changed words, stand out (OKLab step) | 12.3, 11.0 | 5.5, 17.5 |
| Light: the same | 4.9, 14.1 | 3.6, 13.6 |
| Lowest contrast of code, dark and light | 4.7, 4.5 | 5.9, 5.6 |

The tint, step and contrast figures come from the prototype with the same tokens. [contrast.test.ts](../../src/contrast.test.ts) holds the tokens to at least 4.5:1, 7:1 inside word marks, in both palettes and on the selected line.

## What the second round changed

- The viewer had been told not to match lines, so an edit below an added line was compared with the wrong one. Over 400 commits of this repository, matching gives 354 pairs a better partner and 12 a worse one.
- Hiding a removed line's old number was reversed. Two of three reviewers found the missing number worse than numbers that run backwards.
- A note on an unfolded line could reach the agent as "removed" or "changed since". It now names the line as it is in the file.
- Unfolding a file that an agent had edited meanwhile did nothing. It now says why.
- The selected line had the lowest contrast on the page (2.5:1 for its number, 3.6:1 for comments). Both are above 4.5:1.
- "Add note" covered code. It now sits on the last row of a wrapped line, and a label that stays has room of its own.

The browser tests and the website's captures then found three more:

- Diffs are drawn as they come into view, and one drawn above the reader pushed the code away, by 100 px in the test. The page now holds the file being read in place, and a file that "Only what is new" shortens is read from its top.
- Side by side, Tab and Enter could not unfold lines.
- In the smallest window a changed file's header pushed its checkbox off the card. There it now leaves out the line counts and the word "Reviewed", which the other files keep.

## Decisions this overturns, and what it costs

- **"No permanent file list"** ([CONCERNS §1](../CONCERNS.md)). The list takes no new column, but it pushes other folders down. It scrolls on its own past 46% of the window height. With the sidebar hidden, the Review tab opens the list as before.
- **A review of more than eight files opens as a list of paths.** With the list in the sidebar it opens on the code. With the sidebar hidden nothing changed.
- **Syntax follows a known theme.** The colors are the app's own, so Browse repo and the diff look like no editor.

**Rejected:** one bar at the top instead of two. All three prototypes drew one, but the app's controls need 1,424 px in English and 1,598 px in French, and a 1440 px window has 1,164 px for them.

## What is not known

Nobody outside the project has used it, and no controlled study of diff tints or word marks was found. The strongest argument against the design: a plain row means "unchanged" in an edited file and "all new" in a new one, and every other tool has taught people that added means green. Show someone the middle of a new file and ask what changed. If they get it wrong, tint new files again.
