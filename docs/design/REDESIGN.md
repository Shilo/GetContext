# Redesign proposal: work first

*2026-12-10. Answers [REDESIGN-HANDOFF.md](REDESIGN-HANDOFF.md). **Status: the owner approved the direction and every recommended answer in [§9](#9-decisions-for-the-owner) on 2026-12-10, and asked for a ground-up visual redesign before implementation. They chose layout A, which is now a working prototype ([§11](#11-the-ui-round)). [FEATURES](../FEATURES.md), [PROPOSAL](../PROPOSAL.md) and [CONCERNS](../CONCERNS.md) were brought in line on 2026-12-10. The app is unchanged.***

- Try the chosen UI: [redesign/ui/index.html](redesign/ui/index.html)
- The four layouts that were compared: [redesign/index.html](redesign/index.html) ([how to open each](redesign/README.md))
- Evidence: [research 10](../research/10-redesign-research.md) and the seven reports behind it

![Launch screen of the recommended layout](redesign/screenshots/01-launch-dark.png)

## 1. The proposal in one minute

A Git client used to be where you made commits. With agents writing the code, it is where you **read what they did and decide what happens to it**. The proposal reorganizes the app around that:

1. **The app opens on work, not on a repository.** A "Recent work" list shows every folder your agents changed that you have not read yet, across all repos and all tools, grouped by repository. Parallel work is on screen at launch. Quiet repositories stay folded away.
2. **One Review per piece of work.** It shows everything that work changed against its base branch, whether the agent has committed it or not. Files you have read drop into "Reviewed". When the agent commits, your place is kept. When it edits a file you already read, that file comes back marked "Changed since you reviewed it".
3. **The Git chores are one AI-written click.** One button at the bottom of the review is always the next step: **✦ Commit 2 files**, then **✦ Open pull request**, then the pull request's status. Your own agent CLI writes the message, title and description. Writing them yourself, choosing files, and "push only" are in the menu beside the button.
4. **Feedback goes back to the agent that did the work.** Click a diff line, type a note, and one button takes the notes to that agent's tool, in that folder, with file and line attached.
5. **A second opinion is one click.** "Ask Claude to review" runs your CLI over the unread changes and pins its findings to the lines. You pass on the ones you agree with as notes.
6. **Opening a folder and switching its branch are different controls.** The repository name opens other work. The branch name switches this folder's branch, and says which folder it will change.

What stays familiar: History and Files tabs, Push / Pull / Fetch in the header, unified diff, Open in, the command palette, and commit-by-hand for anyone who wants it.

## 2. What was challenged, and the verdicts

| Question from the handoff | Verdict | Why |
| --- | --- | --- |
| Are today's Git clients organized around manual Git work? | **Yes for dedicated clients.** Agent tools and two vendors are already moving | [Research 10 §1](../research/10-redesign-research.md) |
| Which tasks do people still do themselves? | **Reading the change, deciding to commit, push and merge.** Writing messages, creating branches and worktrees, and opening PRs are delegated | [Research 10 §2](../research/10-redesign-research.md) |
| Does code review deserve more prominence? | **Yes. It becomes the main screen.** Review is the bottleneck on every dataset found, and no agent tool remembers what you read across tools and repos | [Research 10 §2–3](../research/10-redesign-research.md) |
| Does Git history deserve more prominence? | **Unread commits do. The graph does not.** Agent work increasingly arrives already committed, so unread commits join the same review as uncommitted files. Full history stays one tab away | Report D §7d |
| Do manual commits belong in a secondary flow? | **The typing does. The decision does not.** Commit stays the visible end of a review, AI-written by default. Message field, file choice and hunk staging move behind the menu | Report D §7c. For Claude Desktop and Codex users commit is also "save", because archived worktrees are deleted |
| Is the reported navigation regression real? | **Yes.** In the current layout both test participants miscounted the fresh work in a repo, and neither could switch a folder's branch | [§4](#4-first-use-tests) |

## 3. Four layouts, one fixture

Each layout was built as a working prototype on the same 28-repository fixture ([what is in it](redesign/README.md#what-is-in-the-fixture)).

| | Layout | Idea |
| --- | --- | --- |
| A | **Current app** | Rail, one `repo · branch` picker, Changes · History · Files |
| B | **Repo tree** | Sidebar tree of every repository, expanding to all its checkouts |
| C | **Review queue** | Opens to a flat queue of unread work, one item at a time, no sidebar |
| D | **Work list** | Sidebar of recent work grouped by repository, every other repository folded below |

A and B use the classic Changes tab (uncommitted files only). C and D use the continuous Review described above.

## 4. First-use tests

**Read this first:** the participants were AI agents playing a first-time user. Each got only a task sheet and a numbered list of the controls on screen, with a screenshot at every step. They were not told which design they had. This finds missing labels, dead ends and extra steps cheaply. **It is not a test with people**, and the participant gate in [STATUS.md](../STATUS.md) stays open.

The task sheets are in [redesign/tests/](redesign/tests/).

### Round 1: all four layouts

Two participants per layout. Steps are clicks to finish. The handoff's four questions are tasks 1 to 4.

| Task | A current | B tree | C queue | D work list |
| --- | --- | --- | --- | --- |
| 1. Count the fresh work in an unfamiliar repo and open the newest (answer: 5) | **Both answered 4.** 4–5 attempts | 5, after about 12 steps | 5 in 1 step, unsure the queue was complete | **5 in 1–2 steps** |
| 2. Pick the right checkout among look-alike names | 3–4 steps, by searching | 2 | 1 | **1** |
| 3. Continue a review after the agent committed (5 files left) | 5 steps through History, unsure | About 6 | 1 | **1–2** |
| 4. Send one line back to the right agent | 8–9, unsure it arrived | 8–10, unsure | 6–7, unsure | 7, unsure |
| 5. Commit with your own message and push | 4 | 4 | 5–6 | 5 |
| 6. Switch the main folder to another branch | **Both gave up** | 4 | 5 | 4 |

What each layout showed:

- **A hides the information needed to choose.** The picker lists names and paths with no sign of what changed or when. The commit-only checkout was missed by both participants. There is no way to switch a folder's branch.
- **B shows everything and ranks nothing.** Fourteen near-identical rows in alphabetical order, with a dot that nobody could interpret. The one participant who found recency found it "by luck".
- **C is fastest to the first item and weakest on place.** Participants could not tell whether the queue was complete, and had no "where am I" at launch.
- **D answered the first three tasks in one or two steps with the highest confidence.** Its weak points were shared with every layout: nobody discovered line notes unaided, and nobody was sure the agent had received the note.

C was dropped. Its queue survives inside D as a "Next: …" button that appears when a review is finished.

### Round 2: D revised, with AI-first tasks

Changes before this round: review list grouped by the agent's commits, one note flow, the AI-first next-step button, AI review, pull request rows, and a collapsed-rail variant. Three new participants, eleven tasks. **All three finished every task.**

| Task | Steps (sidebar open ×2, rail collapsed ×1) | Notes |
| --- | --- | --- |
| Count fresh work, open the newest | 1 · 1 · 2 | All correct |
| Open the tests work, not the redesign | 1 · 1 · 2 | |
| Open the Codex checkout with uncommitted files | 1 · 1 · 2 | Correct, but nobody saw its twin, which was folded away |
| List files still to read, and which are committed | 1 · 1 · 3 | All correct, from the commit headings |
| Send a line back to the agent | 7 · 6 · 7 | **"Send" read as delivered.** It opened the tool and copied the note |
| Commit the quick way | 1 · 1 · 1 | All named the AI-written message and who wrote it |
| Commit with your own message, then push | 5 · 6 · 5 | |
| Open a pull request | 2 · 3 · 3 | One looked in the header first |
| Find a cloud agent's pull request | 1 · 1 · 2 | |
| Get an AI review and pass one finding on | 4 · 4 · 5 | Same "Send" doubt |
| Switch the main folder's branch | 3 · 3 · 4 | One clicked the repository name first, expecting it to open the folder |

- **The collapsed rail costs one extra click on every task**, and its participant said it was "not obvious" that the icon with a number opens the list of work.
- **The most confusing thing, for all three, was "Send to T3 Code".** No tool accepts a message from outside without the person pressing Enter ([research 10 §5](../research/10-redesign-research.md)), so the label promised more than any hand-off can do.
- **The most helpful things** were the single blue next-step button and the list rows that say what each piece of work needs.

### Round 3: after the design critique

The changes in [§5](#5-the-design-critique-and-what-was-done-with-it) were applied, then two new participants ran the same eleven tasks, one with the sidebar open and one with it collapsed. **Both finished every task with no wrong turns.**

| What changed | Round 2 | Round 3 |
| --- | --- | --- |
| Hand-off label and message | All three unsure whether the agent had the note | Both said correctly: the tool is open in the right folder, the note is on the clipboard, and they still have to paste it. One still called the paste step the most confusing thing |
| Main folder opened from the repository heading | 1 click on a "main" row | 1 click on the heading, both participants |
| Checkout with no branch, named by its files | Picked correctly from "Detached · 9f3c2a1 · folder 4e1b" | Picked correctly from "coupon.ts and 1 more · Codex · no branch" |
| Pull request with unread files | No warning | The careful participant noticed "3 files not reviewed yet" and still wanted a preview of the title |
| Collapsed rail | 1 extra click per task | Still 1 extra click per task. The participant used the rail icon and did not try the header menu |

Still open after round 3:

- Whether a file is committed is told only by the group headings. Both participants inferred it correctly and both said they had to infer it.
- The second of two same-commit Codex checkouts is folded away with the folders that have nothing to review. Nobody opened the wrong one, and nobody saw that a twin existed.
- The settle gate ("still changing files here") was on screen but no task committed in that checkout, so it is untested.
- One participant wanted to see an AI-written pull request title before it is published. The commit has Undo. A pull request does not, so it may deserve a one-line preview.

## 5. The design critique, and what was done with it

A separate agent was asked to attack D. Its full review is [report G](../research/redesign-2026-12/G-design-critique.md). Its headline: the core of D is right and beats A, but D puts it inside the three-pane layout the owner already rejected, and it lets you commit under an agent that is still writing.

| Critique | Decision | Reason |
| --- | --- | --- |
| D can only change repository through the palette once the sidebar is collapsed | **Adopted.** The repository name in the header opens the same Recent work list | It also restores the familiar `repo ▾ · branch ▾` header |
| Commit, push and branch switch are offered while the agent is still writing | **Adopted.** The next step waits ("T3 Code is still changing files here"), with "Commit anyway". The branch menu will not switch a folder that is changing | This is "never fight the agents" in practice |
| "Open pull request" is the big button while three files are unread | **Adopted in part.** The button stays, and says "3 files not reviewed yet" | Commit and PR stay one click, which is the owner's AI-first steer. The app should not block, only inform |
| Empty "main" rows take 4 of 14 lines | **Adopted.** The repository heading is the main folder: click it to open it. It shows the main folder's branch | A round-2 participant clicked the heading expecting exactly this |
| Rows should count one unit | **Adopted.** Rows and the Review tab both count files to review | |
| Tool named twice (`t3/` prefix and "T3 Code") | **Adopted.** The prefix is dropped from the row. The header shows the full branch | |
| Detached checkouts read as two hex strings | **Adopted.** A checkout with no branch is named by its work: "coupon.ts and 1 more" | 37 checkouts on the owner's machine have no branch |
| Unreviewed uncommitted work silently leaves the list after 3 days | **Adopted.** One line, "Older uncommitted work", keeps it reachable | Agent tools delete old worktrees. This work is what gets lost |
| The branch menu points at "the list on the left", which may be hidden | **Adopted.** It has a button that shows that repository's folders | |
| Collapse the sidebar by default | **Left to the owner** ([decision 2](#9-decisions-for-the-owner)) | The tests favor open on first use. The owner's stated preference favors the rail. Both now work |
| Make AI review a hand-off, with no findings in the app | **Left to the owner** ([decision 3](#9-decisions-for-the-owner)) | It conflicts with FEATURES §1.10 as written, and with the owner's newer "AI-first… reviewing" steer the other way |
| Cut pull requests from cloud agents | **Left to the owner** ([decision 4](#9-decisions-for-the-owner)) | It tested well but needs the network |
| One line per row, flat list instead of repository groups | **Rejected** | Participants named the second line ("what each piece of work needs") as the most helpful thing on screen. The grouped list answered "how many in this repo" in one step, and the flat queue (layout C) left people unsure it was complete |
| Primary button should be "Next file" until everything is read | **Rejected** | A review mark survives a commit here, so committing early costs nothing, and for worktree users commit is how the work gets saved. "Mark reviewed" now moves to the next unread file instead |

Scale rules taken from the critique for the real app:

- At most 5 rows per repository in Recent work, then "+N more with changes".
- Rows keep their order while the pointer is over the list. New work enters on refocus.
- On first run, commits older than 24 hours start as reviewed (FEATURES §1.3 already says this).
- Pull request state is read when a checkout is opened or fetched. No background polling.

## 6. How it works

### Recent work

![Review with a note and the settle gate](redesign/screenshots/03-review-notes-settling.png)

- A piece of work is listed when it has files you have not reviewed and it changed in the last 3 days. On the owner's machine that is about 25 checkouts in 8 repositories, out of 269.
- A row says what it is, when it last changed, how many files are waiting, how many are uncommitted, and which tool made it.
- The repository heading opens the main folder. A repository with nothing new is under "Other repositories".
- Two rows that would read the same get the folder name. Two repositories with the same name get the parent folder.
- With the sidebar collapsed, the rail shows a count and the header's repository name opens the same list.

### Review

- Everything is measured against the base branch with `git diff <merge-base>`, plus untracked files from `git status`.
- A review mark is the file's blob ID. The spike confirmed that it survives a commit and that a later edit brings the file back ([research 10 §6.3](../research/10-redesign-research.md)).
- The list is grouped the way the agent delivered it: "Uncommitted" first, then one group per unread commit under its subject line.
- "Mark reviewed" moves to the next unread file. When nothing is left, a "Next: …" button leads to the next piece of work.

### The next step

![Open pull request as the next step](redesign/screenshots/04-open-pull-request.png)

| State of the work | Button | In the menu |
| --- | --- | --- |
| Agent is still writing | Waits: "still changing files here" | Commit anyway |
| Uncommitted files | **✦ Commit N files** | Commit and push · Write the message myself · Choose which files |
| Committed, not pushed, own branch | **✦ Open pull request** | Push only · Write the title and description myself |
| Pull request open | PR number and checks, Open on GitHub | |

The ✦ actions run the user's own CLI (`claude -p`, `codex exec`, `gh pr create`), on a click, exactly as AI commit does today. The app makes no model call and stores no key.

### Back to the agent

- Click a line, type, Enter. The note sits on the line.
- The header button changes to match what will really happen: **"Open Claude with 2 notes"** where the tool accepts a prefilled message, **"Copy 2 notes, open T3 Code"** where it does not.
- The message says the rest: nothing is sent until you press Enter there.

## 7. Tradeoffs

- **More is on screen than today.** Counting every clickable thing at launch: the current app has 14, this design has 32 with the sidebar open and 15 with it collapsed. Ten of the 32 are the work rows themselves. The [CONCERNS §1](../CONCERNS.md) target of about 12 is not met by either design. The owner archived a three-pane layout once for this reason, and that is why [decision 2](#9-decisions-for-the-owner) is theirs.
- **Scope grows.** AI review and AI-written pull requests are new AI features. FEATURES §1.10 lists AI review as out. Pull requests need `gh` and the network, in an app that is otherwise local.
- **AI review costs the user's subscription** and takes tens of seconds, because a useful review has to read around the diff.
- **Git cannot say "the agent is done".** "Still changing" is inferred from recent writes. Session state from `claude agents --json` and `t3 thread list --json` would make it exact, and is optional.
- **The hand-off is honest but not seamless.** No tool lets another app send a message for you. T3 Code, the owner's most-used tool, gets the clipboard.
- **The 3-day window is a guess.** It fits the measured load. It is one constant to tune.

## 8. Ideas from the later research sweep

A further research pass ([report H](../research/redesign-2026-12/H-ai-native-git-clients.md), summarized in [research 10 §7](../research/10-redesign-research.md)) found a group of local review tools for agent work. They confirm the proposal's core and add ideas. **None of these is in the prototype and none has been tested.**

| Idea | Seen in | Fit | Recommendation |
| --- | --- | --- | --- |
| "Show only what changed since I reviewed it" on a file that came back | Diffity, Pyor | Pure Git, no AI. Completes "Changed since you reviewed it" | **Add to the proposal** |
| Collapse mechanical files (lockfiles, generated code, snapshots) under one line with a count. Never hide them | Pyor, LaReview | Rules, no AI. Shortens every agent review | **Add to the proposal** |
| Notes go out as one prompt in the `path:line` form the other tools use | tuicr, difit, Pyor | Already how the notes hand-off works. Adopt their format | **Add to the proposal** |
| "Walk me through it": the user's agent CLI writes a reading order for the change. Every hunk must land somewhere, so the guide cannot hide code | Codiff, Stage, Devin Review | Same pattern as AI commit. An alternative or a companion to AI review findings | **Owner decides** ([decision 3](#9-decisions-for-the-owner)) |
| Undo for the app's own writes (commit, branch switch, pull request excluded) | GG, GitButler | Makes one-click AI actions safer. Must refuse if the agent moved HEAD since | **Later**, after the next-step button exists |
| The agent pulls your notes through a small read-only CLI, instead of you pasting | Stage CLI, Diffity | Would fix the paste step for T3 Code. Needs a CLI and a skill per tool | **Later**. Worth a spike |
| Review marks per hunk instead of per file | tuicr, Codiff | More exact on big files. More state to keep right | **Later** |
| Moved code shown as a move | Devin Review | Depends on the diff viewer | **Later**. Check Pierre |
| Split a large change into commits or a pull request stack, as a plan you approve first | Devin, `gh stack` | Must prove nothing is lost before applying | **Later** |

## 9. Decisions for the owner

**Decided 2026-12-10.** The owner's answer, verbatim: "i approve of everything you recommend." Every row below stands as recommended. That includes row 5: nothing commits without a click.

| # | Decision | Recommendation |
| --- | --- | --- |
| 1 | Approve the direction: Recent work, one continuous Review, one AI-first next step | **Yes** |
| 2 | Sidebar open or collapsed by default | **Open on first run, then whatever you last chose.** The header menu and rail count work either way |
| 3 | AI help with reading, run on a click through your CLI. This reverses FEATURES §1.10. Two forms: **findings** pinned to lines (prototyped and tested), and a **guided reading order** ([§8](#8-ideas-from-the-later-research-sweep), not prototyped) | **Yes to findings, on click only. Prototype the guide next** and keep whichever reads better, or both. The fallback is a hand-off: open the agent's tool with a review prompt and show nothing in the app |
| 4 | Pull requests: create through `gh` on a click, show status for the open checkout, list cloud-agent pull requests that have no folder | **Yes to create and status. Cloud-agent rows later, as an opt-in**, since they need background network calls |
| 5 | Should anything ever commit without a click? | **No.** "Writes only on a user click" stays. "Commit and push" is one click |
| 6 | Hold the next step while an agent is still writing | **Yes**, with "Commit anyway" |
| 7 | Read session titles from the tools' own CLIs to label rows | **Later, optional.** The design works on what Git knows |

## 10. If approved

Approved, and the UI is chosen and prototyped ([§11](#11-the-ui-round)). Steps 1 and 2 were done on 2026-12-10. Step 3 is next and has not started. It builds the UI in [redesign/ui/](redesign/ui/index.html), not prototype D's.

1. **Done.** The earlier `mockup.html` is frozen in [archive/2026-12-10-checkout-picker](archive/2026-12-10-checkout-picker/README.md), and [redesign/ui/](redesign/ui/index.html) is the working prototype. The old file stays where it was, marked superseded, because older documents link to it.
2. **Done.** FEATURES (§1.1 to §1.5, §1.9, §1.10 and the tables), PROPOSAL (scope, §6, roadmap, risks and a [decision-log table](../PROPOSAL.md#work-first-redesign-2026-12-10)), CONCERNS (§1 and a new §2b) and AGENTS.md describe the redesign.
3. Build in this order, each step usable on its own: Recent work list and header → continuous Review → next-step button → notes hand-off → AI review.
4. Run the first-use tasks in [redesign/tests/](redesign/tests/) with people before release.

## 11. The UI round

With the approval the owner asked for one more round, verbatim: "do a round of redesigning the UI from the ground up also with the new workflow design in mind. only need a dark and light mode, but the UI needs to remain modern, intuitive and compliment our workflow".

The first attempt showed three sketches in three different palettes, one theme each. The owner could not tell colour differences from layout differences and asked for a side-by-side with a recommendation. The second attempt holds the palette constant and varies only the layout, in dark and light: [redesign/ui-options/compare.html](redesign/ui-options/compare.html).

![Two layouts in the same colours, dark and light](redesign/ui-options/compare.png)

| | A · One page (recommended) | B · List and page |
| --- | --- | --- |
| Columns | Recent work, then one page | Recent work, a file list, then the page |
| Files | A menu in the page header. Every changed file is read by scrolling | A list that is always open, drawn as a line of commits, newest first |
| Notes and AI findings | A margin beside their lines, with the hand-off button under them | Between the code lines |
| Next step (Commit, Open pull request) | Top right | Under the file list, where the tested prototype had it |
| Cost | The file list is one click away. The next-step button moves, so the first-use tasks must be run again | A third column: more on screen, less room for code |

Shared by both: Bahnschrift for the interface and Cascadia Code for code (both ship with Windows 11, so nothing is bundled), one coloured letter per agent tool, amber for "changed since you read it" and "an agent is still writing", and a single high-contrast button for the next step.

**Decided 2026-12-10.** The owner's answer, verbatim: "build layout A with your work-first AI-first design".

### Layout A, built

Try it: [redesign/ui/index.html](redesign/ui/index.html). Nothing in it runs Git or calls a model. [How to open each state](redesign/README.md#the-chosen-ui).

![Layout A in dark: notes and a finding from Claude beside the code](redesign/ui/screenshots/05-notes-and-findings-dark.png)

![The same state in light](redesign/ui/screenshots/06-notes-and-findings-light.png)

It is the approved work-first design ([§6](#6-how-it-works)) in the chosen layout. What moved, compared with prototype D that the earlier rounds tested:

| | Prototype D | Layout A, built |
| --- | --- | --- |
| Files | A list column, one file open at a time | One page with every file, under "Uncommitted" and under each commit. A menu in the page bar jumps to a file; <kbd>J</kbd> and <kbd>K</kbd> step through them |
| Reviewed work | Moves to a "Reviewed" group | Folds where it stands: a file to its header row, a fully reviewed commit to one line |
| Notes and AI findings | Between the code lines | In a margin beside their lines, with the hand-off button under them |
| Next step | Under the file list | Top right, the only inverse-ink button on screen |
| After a commit | A message | A message with **Edit message** and **Undo** |

Four ideas from [§8](#8-ideas-from-the-later-research-sweep) are prototyped here for the first time:

- **Show only what is new.** A file that changed after it was marked reviewed shows an amber bar on the new lines, and one button hides the rest.
- **Generated files fold.** Lockfiles and generated files sit under one line per group and are not counted as files to review.
- **Walk me through it.** The user's agent CLI puts the files in a reading order with a sentence on each. It sits in the menu beside "Ask Claude to review".
- **See the prompt.** The notes can be previewed in the `path:line` format before they go to the agent.

What each colour means, in both themes: a lettered disc is the agent tool that made the work (T for T3 Code, C for Claude, X for Codex, an empty ring for none); amber is "changed since you read it" or "an agent is still writing"; green and red are the diff; the inverse-ink button is the next step.

### First-use test of the built UI

Two AI participants ran 14 tasks: the eleven from round 3, plus "show only what is new", "where to start reading" and "explain two different file counts". The brief is [redesign/tests/participant-brief-ui.md](redesign/tests/participant-brief-ui.md). One used dark with the sidebar open, the other light with the sidebar hidden.

**Both completed all 14 tasks. No task took more than six steps, and neither reported a wrong turn.** The two controls that moved (the next-step button and the file list) cost nothing measurable: commit took one step, a pull request two or three, and both listed the five unread files and their commits correctly from the page alone.

| What they stumbled on | Who | What was done |
| --- | --- | --- |
| "Review 4" beside "Commit 6 files": neither could explain the difference. The generated-files line was off screen | Both | The Uncommitted heading now reads "6 files: 4 to read, 2 generated and folded below" |
| In "only what is new", one counted the context lines as new and the other was unsure what the amber bar meant | Both | New lines keep their colour and bar; the line either side is plain grey; the label counts the new lines |
| "writing" against "40 min": is the one being written the most recent? | Both | The row says "writing now" |
| With the sidebar hidden, the icon that opens it was not recognised | One | The collapsed rail has labelled buttons: Work, with the count, and Settings |
| A pull request opened in one click with no look at its title first | Both | The message now offers "Edit title and description". One click stays the default, as approved in [§9](#9-decisions-for-the-owner) |
| "Copy 1 note, open T3 Code": both understood only from the result that they must paste | Both | Unchanged. It is what the app can do until the T3 Code hand-off is verified ([STATUS](../STATUS.md)) |

Limits: the participants were AI agents, not people. The fixes in the table were made after the run and have not been tested.

### Design review of the built UI

An independent reviewer (an AI agent with no part in the build) compared all the screenshots with the chosen layout A and returned 15 fixes. It judged the match by eye; nothing was measured. The ones that mattered:

| Found | Fixed |
| --- | --- |
| The arrow on the next-step button was dim and vanished on hover. A sidebar style had leaked onto it. "Commit myself" sits behind that arrow | The arrow has its own style |
| The next-step button was not the only inverse-ink thing: messages, "Add note" and the count on the collapsed sidebar were too | Those three are quiet now. Only the next step is inverse ink |
| Marking the last file reviewed sent the user away: the work left the sidebar and the page offered "Next: ..." while two files were still uncommitted | The work stays in the list. The page says what is left ("2 files are not committed yet. The button at the top right commits them.") and offers other work only when nothing is left |
| Amber and green were used outside their meanings ("3 files not reviewed" in amber, green ticks in menus) | Both are plain ink |
| In light, a line with a note looked like selected text, and its line number was hard to read. A finding kept from Claude was labelled "Your note" | Lighter tint in light, full-ink line numbers, and the label says "From Claude" |
| No keyboard path: Enter did nothing in Search, the arrow keys did nothing in menus, and a note needed a mouse | Enter runs the first result, the arrow keys move through any menu, and the code lines take Tab, the arrow keys and Enter |
| At a narrow window the file name lost its ending, and "changed" was a colour alone | The name shortens with an ellipsis, and the labels shorten to "Changed" and "Only new" |
| History and Files stopped short of the window edge | Full width. The file tree has no rules between rows |
| The first screen showed filler code | The checkout the app opens on has real code, as most of the storefront redesign already had. Every other checkout in the fixture still shows filler |
| Settings: the chosen theme was not marked in light, and there was no way back to "match Windows" | Three choices, with Match Windows first. "Back to the work" is at the top |

Also done: four type sizes in place of seven, a visible scrollbar, a lighter backdrop behind dialogs in light, and the cloud pull request uses the full width, since notes cannot go anywhere from it.

Two suggestions were not taken. Both would remove a label: "Main folder" beside the branch in the top bar, and the branch name on each repository heading in the sidebar. Both participants used the top bar's words to say where they were, and the repository heading is the way to that repository's main folder. This is the builder's judgement and is open to the owner.

The fixes were checked by script and in new screenshots. They have not been tested with participants, and the reviewer has not seen them.

### Costs

- **More is on screen than in prototype D.** Counting every clickable thing outside the code at launch: 38 with the sidebar open and 21 with it hidden, against 32 and 15 for D and 14 for the current app. The six extra are the page's own controls: each file has a fold and a "Mark reviewed" button, and the menus beside "Ask Claude to review" and the file name are new. The [CONCERNS §1](../CONCERNS.md) target of about 12 is still not met.
- **Keyboard use is partial.** Code lines, menus and Search work from the keyboard after the design review. Nothing else was checked, and no screen reader was used.
- **Not designed below about 1040 pixels wide.** At 1100 the file path shortens and the "changed" label becomes its amber bar alone.
- **No syntax colouring.** The app's diff viewer supplies it.
