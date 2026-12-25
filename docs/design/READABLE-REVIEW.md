# Readable review

December 23, 2026 · [Before and after, switched with the keyboard](screenshots/readable-review/compare.html) (open the file in a browser) · [Prototypes](archive/2026-12-23-readable-review/README.md) · **Approved** December 25, 2026

The owner found the app still not intuitive or readable enough, the diff above all, and asked for a redesign that challenges GitHub, GitKraken, GitHub Desktop and other diff readers. Three models (Opus 5.6, Fable 5.2 and GPT 6.3 astra) worked apart on one brief, each with a prototype. The result was built in the app, and the same three then tried to break it. GPT then worked on two more questions, [color blindness](#colors-for-colorblind-people) and [the rest of the app](#the-rest-of-the-app), and reviewed the outcome.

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
| Syntax | Four hues, none of them red or green. Removed code has one muted ink. The teal and orange palette has its own strings |
| Bars and signs | Added has `+` and a solid bar at the line number, removed has `−` and a broken bar |
| Word marks | One range per edited line. A line is compared with the one it resembles, not with the one in the same position. No marks when both lines are mostly rewritten |
| Folded lines | "12 unchanged lines" and the function below them. A click, or Tab and Enter, unfolds 20 lines at each end, in Review, History and Compare |
| Long lines | Wrap, indented under their own code. Diffs of more than 20,000 lines scroll sideways instead, because wrapping made them take twice as long to draw |
| Files | Cards with a sticky header, name before folder, and a **Reviewed** checkbox |
| File list | Under the open folder in the sidebar: progress, what is reviewed, new, deleted or changed again, and where the page is |
| Words | "Reviewed" and "left". "Unread" is gone |

Measured on the demo at 1440 by 900:

| | Before | After |
| --- | ---: | ---: |
| Window tinted | 40% | 10% |
| Dark: how far an added line, then its changed words, stand out (OKLab step) | 12.3, 11.0 | 7.2, 18.0 |
| Light: the same | 4.9, 14.1 | 3.4, 12.6 |
| Lowest contrast of code, dark and light | 4.7, 4.5 | 7.2, 5.9 |

The tinted share comes from the prototype, the other figures from the final tokens. [contrast.test.ts](../../src/contrast.test.ts) holds them to at least 4.5:1, 7:1 inside word marks, in both palettes, on the selected line and under a note.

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

## Colors for colorblind people

About 1 man in 12 and 1 woman in 200 has some red-green color blindness. The first redesign passed every contrast check and still failed them: contrast compares text with its background, not green with red. Simulated for people without green cones, an added and a removed line were the same color. GetContext 0.1.1 had the same fault.

How far added is from removed, as row / line number / changed words (OKLab distance × 100; about 2 is the least a person notices side by side):

| Standard colors | All cones | No green cones | No red cones | No blue cones |
| --- | ---: | ---: | ---: | ---: |
| Light, before | 3.9 / 8.8 / 16.3 | 0.7 / 0.2 / 0.7 | 2.3 / 4.1 / 7.0 | 4.1 / 9.2 / 17.0 |
| **Light, now** | 5.4 / 11.8 / 22.4 | 3.0 / 5.4 / 9.8 | 4.8 / 9.4 / 17.6 | 6.3 / 13.7 / 26.7 |
| Dark, before | 5.6 / 10.0 / 17.3 | 1.0 / 1.7 / 2.0 | 2.1 / 3.5 / 7.4 | 6.9 / 12.2 / 20.0 |
| **Dark, now** | 7.9 / 12.3 / 18.4 | 3.2 / 5.8 / 7.3 | 5.9 / 10.2 / 13.7 | 9.9 / 15.1 / 21.9 |

| Teal and orange setting | All cones | No green cones | No red cones | No blue cones |
| --- | ---: | ---: | ---: | ---: |
| Light, now | 5.9 / 12.6 / 22.7 | 5.1 / 10.7 / 18.7 | 5.4 / 11.7 / 21.6 | 6.3 / 13.7 / 26.4 |
| Dark, now | 8.1 / 12.9 / 18.0 | 6.8 / 10.8 / 14.8 | 7.4 / 11.9 / 16.3 | 9.3 / 13.7 / 19.1 |

- **Green and red stay the standard.** Everyone knows them, and most people never open a setting. Green moved toward mint and red toward coral, about as far as they can go before they read as teal and orange. Removed is also darker than added, because lightness survives when hue does not.
- **Shape says it too.** A solid bar for added and a broken one for removed, with bold signs. GPT first advised against bars beside every sign as clutter. The simulated screens decided it: without them, a removed line above four added ones was one block. GPT agreed after seeing them.
- **One setting, teal and orange, made stronger.** For people without green cones its changed words are now 18.7 apart in light and 14.8 in dark, from 14.7 and 13.4. Blue was rejected because it sits too close to the purple accent. A separate palette for people without blue cones was rejected because the standard colors already serve them better.
- **The test suite holds it.** [contrast.test.ts](../../src/contrast.test.ts) sets a least distance for all three kinds in both palettes, and a browser test checks the bars and signs.

These are simulations (Machado, Oliveira and Fernandes, 2009) of a missing cone type, the strongest form. Most people have a milder one. No test with colorblind participants has been run.

## The rest of the app

The first redesign gave the window neutral surfaces instead of purple-tinted ones, put the file list and its progress in the sidebar, and made each file a card with a header that stays in view. The second pass looked at how the sections are told apart:

| Before | Now |
| --- | --- |
| History filled four things purple at once, Browse repo three | The purple fill, with a bar at its edge, marks only what is being read. The open folder is a bordered card on every tab |
| The sidebar's filters looked like buttons | They look like the tabs they are, with an underline |
| Commit titles in the file list looked like file names | Bold headings |
| In History the file's name stood in another column than its diff | The name is above the diff, as in Review |
| Settings and Cleanup showed a folder and branch above them, which have nothing to do with either page | They show the app's name. A running push, pull or fetch brings the folder back, with its Stop button |
| Folding a section left the sidebar pointing at a file that was no longer on the page | It moves to the file in view, or names none |

GPT's review of this pass found the last fault only half fixed, line numbers at 4.2:1 on a selected line with a note, a card too faint to notice, and tests that passed without the bars. All four were fixed.

**Not changed:** the two bars at the top, and the layout of the Browse repo, Settings and Cleanup pages. **Left alone on purpose:** "2 of 10 reviewed" above the file list repeats the tab's "8 left", but it is the only exact total.

## Decisions this overturns, and what it costs

- **"No permanent file list"** ([CONCERNS §1](../CONCERNS.md)). The list takes no new column, but it pushes other folders down. It scrolls on its own past 46% of the window height. With the sidebar hidden, the Review tab opens the list as before.
- **A review of more than eight files opens as a list of paths.** With the list in the sidebar it opens on the code. With the sidebar hidden nothing changed.
- **Syntax follows a known theme.** The colors are the app's own, so Browse repo and the diff look like no editor.

**Rejected:** one bar at the top instead of two. All three prototypes drew one, but the app's controls need 1,424 px in English and 1,598 px in French, and a 1440 px window has 1,164 px for them.

## What is not known

Nobody outside the project has used it, no test with colorblind participants has been run, and no controlled study of diff tints or word marks was found. The strongest argument against the design: a plain row means "unchanged" in an edited file and "all new" in a new one, and every other tool has taught people that added means green. Show someone the middle of a new file and ask what changed. If they get it wrong, tint new files again.
