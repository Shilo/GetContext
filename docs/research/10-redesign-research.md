# 10 — Redesign research: what a Git client is for when agents write the code

*2026-12-10. Evidence for [the redesign proposal](../design/REDESIGN.md). Written for [REDESIGN-HANDOFF.md](../design/REDESIGN-HANDOFF.md).*

Four research agents each wrote a report from primary sources. Two more agents then attacked those reports and re-fetched the sources behind every load-bearing claim. The full reports, with their source lists, are in [redesign-2026-12/](redesign-2026-12/):

| Report | Subject |
| --- | --- |
| [A](redesign-2026-12/A-git-clients.md) | Current Git clients and how they organize repos, branches and worktrees |
| [B](redesign-2026-12/B-agent-tools.md) | What Claude, Codex, Cursor / Grok Build and T3 Code already do across the loop |
| [C](redesign-2026-12/C-adjacent-apps.md) | Parallel-agent workspaces, attention and triage patterns, AI-code review tools |
| [D](redesign-2026-12/D-developer-practice.md) | Who does each Git task now: surveys, telemetry and practitioner accounts |
| [E](redesign-2026-12/E-challenge-A-D.md) | Challenge of A and D: verdict per claim, attacks on the inferences |
| [F](redesign-2026-12/F-challenge-B-C.md) | Challenge of B and C |
| [G](redesign-2026-12/G-design-critique.md) | Red-team review of the proposed design |
| [H](redesign-2026-12/H-ai-native-git-clients.md) | A later sweep for AI-native Git clients and local review tools the first reports missed. **Not challenged by a second agent** |

Where this page and a report disagree, this page is the later reading: it applies the challenge verdicts. The reports are kept as written.

## 1. Is the traditional Git client model out of date?

**For dedicated Git clients, mostly yes. For the field as a whole, no.**

GitHub Desktop, Tower, Fork, Sublime Merge, SmartGit, Sourcetree and the JetBrains and Zed panels still open to the same shape: pick a repo, pick a branch, stage, write a message, commit. Their 2026 AI features are buttons on the commit box. Worktrees arrived as one more selector inside the repo. GitHub Desktop 3.6 added a Worktree dropdown between Repository and Branch that appears only once a linked worktree exists (confirmed, [E #1](redesign-2026-12/E-challenge-A-D.md)).

The gap is being closed from two sides:

- **Agent tools grew their own review panes.** Codex has five diff scopes with hunk staging and inline comments. Claude Desktop, T3 Code and the Cursor / Grok Build agents window have diff views with line comments that go back to the agent. Each covers its own sessions well.
- **Two Git vendors restructured.** GitKraken Desktop 12 shows worktree cards with agent status, and its separate Kepler product organizes work as tasks across repos. GitButler replaced the one-branch checkout with parallel branches.

One claim in report B did not survive: "no agent tool shows another tool's sessions". The VS Code Agents window lists external Claude Code and Codex sessions ([F #6](redesign-2026-12/F-challenge-B-C.md)).

What nobody verified here does on Windows is the narrow thing this app is for: a viewer that launches nothing, covers every repo and every tool's worktrees, and remembers what you have already read.

## 2. Who does each Git task now

From [report D §7a](redesign-2026-12/D-developer-practice.md), with the challenge caveats applied.

| Task | Late 2026 | Confidence |
| --- | --- | --- |
| Writing the code | Mostly the agent | High |
| Creating branches and worktrees | Mostly automatic in agent tools | High |
| Writing commit messages | Mostly generated | Medium |
| Opening pull requests | Mostly delegated where agents are used | High for GitHub |
| Choosing files and hunks to stage | Mostly skipped. It survives as "accept part of the agent's work" | Medium-low |
| Deciding when to commit | Mixed, leaning human. Claude Code and Codex commit only when asked | Medium |
| Pushing | Mixed. One command, but a person usually starts it | Medium |
| **Reviewing** | **Still human**, often with an AI first pass | High |
| **Merging** | **Still human**. `/ship` and Copilot's agent both refuse to merge | High |
| Reverting agent changes | Mixed: tool checkpoints before commit, a person after | Medium-low |
| Cleaning up worktrees and branches | Partly automated, and a known source of lost work and full disks | Medium |

Two readings follow, and both matter to the design:

1. **The mechanics moved to AI. The decisions did not.** Typing a message, choosing files and writing a PR description are chores people hand over. Reading the change and deciding whether it ships are the parts they keep.
2. **Review is the bottleneck.** Every dataset found agrees: review time is up, pull requests are larger, and people say reviewing is the limit on how many agents they can run. The numbers are team and vendor data ([E](redesign-2026-12/E-challenge-A-D.md) weakens how far they apply to one developer working alone), but the direction is consistent and matches the brief.

The challenge round added a point report D understated: for someone using Claude Desktop or Codex worktrees, **commit is also "save"**. Both tools delete archived worktrees, and uncommitted work in them goes with it. So a commit button is not legacy furniture. It is how a finished review gets kept.

## 3. What the agent tools already cover, and what is left

From the loop matrix in [report B §7](redesign-2026-12/B-agent-tools.md).

| Step of the loop | Inside one agent tool | Across tools and repos |
| --- | --- | --- |
| Start parallel work | Handled well by all five | Not this app's job |
| Notice finished work | Handled for the tool's own sessions | **Missing** |
| Read the change before commit | Handled well by Codex and T3 Code, partly by the others | Diff panes are a commodity |
| Remember what you already read | **Missing everywhere for local work** | **Missing** |
| Read the work after it is committed | Weak: mostly "see the PR" | **Missing** |
| Send feedback to the agent | Handled well, inside the tool | Deep links exist ([§5](#5-hand-off-what-can-be-sent-to-each-tool)) |
| Commit, push, open a PR | Handled well by all | Worth offering, not worth competing on |
| Clean up safely | Ranges from safe (Codex) to "does not check git status" (Grok Build) | Covered by Free up space |

So the app earns its place with three things the agent tools lack: one list of fresh work across every tool and repo, a review that survives the agent committing, and a way back to the right agent with the context attached. A better diff pane is not enough on its own ([F §2](redesign-2026-12/F-challenge-B-C.md)).

## 4. How to organize many checkouts

[Report C](redesign-2026-12/C-adjacent-apps.md) compared five organizing models used by shipping tools.

| Model | For | Against |
| --- | --- | --- |
| Repo tree with checkouts under each repo | Stable sense of place | Freshness is hidden until you expand. Grows into a long permanently open tree |
| Attention inbox sorted by freshness | Surfaces fresh work first | Loses "where am I". Rows jump. Goes stale without auto-settling |
| **Short attention list above a browsable repo list** | Serves both triage and finding | Two lists cost attention unless the second stays collapsed |
| Board by state | Clear state model | Needs task states a viewer cannot know. Takes the width a diff needs |
| Tabs per checkout | Good for a small working set | Tabs need managing and do not help discovery |

The row anatomy tools converge on is: name of the work, repo, a state mark, the size of the change, and age.

Corrections from the challenge round:

- T3 Code's redesigned sidebar exists (merged behind beta flags) and does move finished threads to the top. Report C's "static order" claim was out of date.
- The NN/g hidden-navigation figures were misquoted. The controlled desktop result is that hidden navigation was used in 27% of cases against 48% when visible. It is a 2016 study of websites, so it is a direction, not a number to design to.
- Vibe Kanban shut down for business reasons. It is not evidence against boards.

## 5. Hand-off: what can be sent to each tool

All confirmed against vendor documentation in [F #5a–5e](redesign-2026-12/F-challenge-B-C.md). **None of them sends the message. Every one leaves it for the person to press Enter.**

| Tool | Open a folder with a prefilled prompt | Limits |
| --- | --- | --- |
| Claude desktop | `claude://code/new?folder=<abs>&q=<prompt>` | Opens a new session. No documented link to an existing Code session |
| Claude Code CLI | `claude-cli://open?cwd=<abs>&q=<prompt>` | 5,000 characters. The handler is registered only after the first interactive prompt |
| Codex | `codex://threads/new?path=<abs>&prompt=<text>`, or `codex://threads/<id>` | The thread id comes from undocumented local state |
| T3 Code | `t3 app <path>` opens the folder. Prompt links are web links with no path parameter | So the prompt travels on the clipboard |
| Cursor / Grok Build | `cursor://anysphere.cursor-deeplink/prompt?text=` | No folder parameter. 10,000 characters |

Supported ways to read session titles and state, all optional: `claude agents --json` (returns `cwd`, `name` and a state of working, blocked, done, failed or stopped), `t3 thread list --json`, `grok worktree list`.

The Cursor to Grok Build rename rests on the documentation redirect (confirmed) plus press reports of the acquisition (not confirmed from a primary source). Nothing in the design depends on it.

## 6. Spikes on this machine

All read-only, with the background-read flags from [AGENTS.md](../../AGENTS.md). No repo was fetched, checked out or reconfigured. The scripts and full result tables are in [spikes/redesign/](../spikes/redesign/README.md). They were run a second time from those scripts and every number reproduced.

### 6.1 How much parallel work is there?

A scan of the projects folder took 17 seconds: **168 repos, 269 checkouts**, none missing.

| Changed within | Checkouts | With uncommitted files | Linked worktrees |
| --- | --- | --- | --- |
| 1 hour | 2 | 0 | 0 |
| 24 hours | 10 | 2 | 4 |
| 3 days | 25 | 5 | 18 |
| 7 days | 48 | 15 | 40 |
| 30 days | 116 | 48 | 94 |
| Older | 153 | 49 | 7 |

(Rows are cumulative except the last.)

- 13 repos have linked worktrees. One has 76 checkouts, the next has 9, the rest have 5 or fewer.
- Worktrees by owner: T3 Code 70, temp folders 17, Claude 6, Codex 5, other 3.
- 37 checkouts are detached. They have no branch name to show.
- Linked branch names have a median length of 31 characters. 21 share their first two name segments with a sibling in the same repo.

What this means for the layout:

- **A full inventory is the wrong default.** 269 rows hide the 25 that matter this week. A full tree of one repo can be 76 rows of near-identical names.
- **A recency window is small enough to show whole.** Three days of activity is 25 checkouts in 8 repos.
- **Names alone cannot tell checkouts apart.** Rows need a second signal: what changed, when, which tool, and the folder when two rows would otherwise read the same.

### 6.2 Can session titles replace branch names?

Partly, and never reliably.

- Claude: `~/.claude/sessions` has a name and a folder for live sessions only (2 files at the time).
- Codex: `threads.title` is the prompt itself (median 1,376 characters; 53 of 279 are under 80). A short `name` existed for 149 of the 279 threads in linked worktrees.
- T3 Code: titles live in an 11.4 GB internal database, and the thread table read here held no worktree paths, so none of the 70 T3 worktrees matched. The supported route is `t3 thread list --json`, which was not tried.

Titles are an optional overlay. The design has to work with what Git knows: branch, last commit subject, folder.

### 6.3 Do the Git mechanics behind the design hold?

Tested in a disposable repo with `core.autocrlf=true`. All passed.

| Question | Result |
| --- | --- |
| Can one call map every branch to the folder that has it checked out? | Yes: `git for-each-ref --format=%(worktreepath)` |
| Does Git stop a folder switching to a branch another folder holds? | Yes, with "already used by worktree at …". The app can explain it before the click |
| Does a review mark survive the agent committing the file? | Yes. The blob ID of the uncommitted file equals the blob at HEAD after the commit |
| Does a reviewed file that the agent edits again come back? | Yes. The edit produces a new blob ID |
| Is `git diff <merge-base>` one continuous view across a commit? | Yes, except untracked files, which must be merged in from `git status` |
| Can commit times be read per checkout? | Yes, from the per-checkout reflog |
| Can a detached checkout be given a branch-like name? | No. `git name-rev` gave a misleading name. Name it by its work instead: the changed files or the last commit subject |

### 6.4 Are the AI-first actions available without an in-app model?

- `claude -p` and `codex exec` are installed and already write commit messages for the shipped app.
- `codex review` exists ("Run a code review non-interactively").
- `gh` 2.103 is installed. `gh pr create` takes `--title`, `--body-file`, `--draft` and `--base`.

So an AI-written pull request and an AI first-pass review can both run through the user's own CLIs. Neither needs a model call or a stored key in the app.

## 7. A later sweep: AI-native Git clients and local review tools

[Report H](redesign-2026-12/H-ai-native-git-clients.md) looked for products the first four reports missed. Unlike A to D, no second agent re-checked it, so treat star counts and feature claims as one reading of each project's own pages.

**Most "AI Git clients" are thin.** The ones found either run agents inside the client (Gitton, Reviu), bundle or require a model (Gitnado, Critiq, GitBrain), or have almost no users. None changes the picture in [§1](#1-is-the-traditional-git-client-model-out-of-date).

**The real new category is local review of agent work before a pull request.** These tools have users: tuicr (about 3.8k GitHub stars), difit (3.4k), Codiff (1.5k), Diffity (0.9k), Stage CLI (0.3k). They have converged on four ideas:

| Idea | Who does it | What it means here |
| --- | --- | --- |
| "Viewed" marks that reset when the code changes, with one click to see only what changed since | Diffity, tuicr, Codiff, Pyor | Confirms the continuous Review. Several track per hunk, not per file |
| Review notes leave as one prompt, each line starting `path:line` | tuicr, difit, Pyor | Confirms the notes hand-off and gives it a de facto format |
| The agent can pull the notes itself through a small CLI | Stage CLI, Diffity | A way round "no tool accepts a message from outside": the agent is told to read them |
| An agent-written reading order, run through the user's own agent CLI | Codiff (walkthrough), Stage (chapters), Devin Review (guide) | Validates "AI through the user's CLI on a click". Codiff caches a JSON guide keyed to diff hunks |

Other findings that bear on the design:

- **Oil Git** is the nearest twin in build: Tauri, Windows, read-only, with a skill so the agent can open the viewer. It has no read tracking, no cross-repo list and no AI. A read-only viewer alone is not a difference.
- **Every "which session needs me" surface found is driven by hooks installed into the agents**, and all are macOS menu-bar apps. The one hook-free route (reading the tools' session files) was seen only in search results.
- **GitHub's stacked pull requests became generally available on 2026-10-06**, and `gh stack` supports worktrees. GitHub Desktop does not support stacks.
- **Entire** links commits to agent sessions with a commit trailer and stores prompts as Git refs pushed with the code. Thoughtworks reports developers objecting to that permanent record.
- **Jujutsu GUIs have no agent features.** The ideas worth taking are undo for any action and automatic snapshots, not the tool.

What the report says to avoid matches the project rules: running agents from the review screen, installing hooks by default, embedded models or stored keys, automatic AI bug-hunting, and splitting commits without a reviewed plan.

How these ideas are ranked for this app is in [REDESIGN §8](../design/REDESIGN.md#8-ideas-from-the-later-research-sweep).

## 8. What the research does not settle

- **No human has used the prototypes.** The first-use tests in the proposal used AI participants. They find missing labels, dead ends and extra steps. They cannot stand in for people. The participant gate in [STATUS.md](../STATUS.md) stays open.
- **The review-bottleneck data is from teams.** Whether a solo developer reads agent work the same way is inferred.
- **Git cannot tell "still being written" from "ready".** Only session state can, and only Claude's CLI documents a supported way to read it.
- **Nobody publishes usability data for their sidebar.** The comparison of organizing models rests on changelogs and design notes.
- **Pull request state needs the network.** Everything else in the design is local.
