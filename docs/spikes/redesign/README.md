# Redesign spikes

*First run 2026-12-10 for the [redesign proposal](../../design/REDESIGN.md). Windows 11, Git 2.56, Node 25. All four were run again the same day from the scripts in this folder, and every number below reproduced.*

Results are discussed in [research 10 §6](../../research/10-redesign-research.md#6-spikes-on-this-machine).

| Script | Question | Touches |
| --- | --- | --- |
| [scan.mjs](scan.mjs), [summarize.mjs](summarize.mjs) | How much parallel work is on a real machine, and how recent is it? | Read-only Git queries under a root folder, with the background-read flags |
| [session-titles.mjs](session-titles.mjs) | Can a checkout be labelled with its agent session's title? | Read-only opens of Claude, Codex and T3 Code local state: folder, title and name fields only |
| [worktree-mechanics.sh](worktree-mechanics.sh) | Do review marks, the continuous diff and the branch rules work the way the design assumes? | A fresh temporary repository with its own Git configuration. Nothing else |
| (commands below) | Can pull requests and AI review run through the user's own CLIs? | `--help` output only |

The raw scan output lists private paths and branch names. It is written outside the repository and is not kept here.

## Run them

```powershell
node scan.mjs C:\Programming_Files $env:TEMP\redesign-scan.json
```

```powershell
node summarize.mjs $env:TEMP\redesign-scan.json
```

```powershell
node session-titles.mjs $env:TEMP\redesign-scan.json
```

```powershell
sh worktree-mechanics.sh
```

## 1. Inventory

The scan took 17 seconds with six Git processes at a time.

| Measure | Result |
| --- | ---: |
| Repositories | 168 |
| Checkouts | 269 |
| Missing or unreadable | 0 |
| Repositories with linked worktrees | 13 |
| Checkouts in those repositories | 76, 9, 5, 4, 3, 3, then 2 each in seven |
| Linked worktrees by owner | T3 Code 70, temp folders 17, Claude 6, Codex 5, other 3 |
| Detached checkouts | 37 |
| Locked worktrees | 0 |
| Linked worktrees ahead of main | 53 |
| Linked worktrees merged and clean | 25 |
| Linked branch name length | median 31, 90th percentile 35, longest 38 |
| Linked branches sharing their first two name parts with a sibling | 21 |

Activity is the later of the newest uncommitted file and the newest reflog entry.

| Last activity | Checkouts | With uncommitted files | Linked | Repositories active within this window |
| --- | ---: | ---: | ---: | ---: |
| Under 1 hour | 2 | 0 | 0 | 2 |
| 1 to 24 hours | 8 | 2 | 4 | 6 |
| 1 to 3 days | 15 | 3 | 14 | 8 |
| 3 to 7 days | 23 | 10 | 22 | 9 |
| 7 to 30 days | 68 | 33 | 54 | 22 |
| Over 30 days | 153 | 49 | 7 | 168 |

The last column is cumulative. So 25 checkouts in 8 repositories changed in the last three days.

## 2. Session titles

| Tool | Result |
| --- | --- |
| Claude Code | 2 live session files, both with a name. Neither was in a linked worktree |
| Codex | 7,533 threads. 279 are in linked worktrees found by the scan. 149 of those have a short name (median 34 characters). The `title` field is the prompt: median 1,376 characters, 53 of 279 under 80 |
| T3 Code | 70 T3 worktrees. The thread table read here held no worktree paths, so 0 matched. The supported route is `t3 thread list --json`, not tried |

Codex threads in those worktrees were started by Codex Desktop, `codex exec` and T3 Code.

Conclusion: titles are an optional overlay. Labels must work from what Git knows.

## 3. Git mechanics

All eight checks pass, with `core.autocrlf=true`.

| Check | Result |
| --- | --- |
| `for-each-ref --format=%(worktreepath)` names the folder of each checked-out branch | Pass |
| Switching to a branch held by another folder is refused, and the message names the folder | Pass (exit 128, "already used by worktree at …") |
| The blob ID of an uncommitted file equals the blob at HEAD after the commit | Pass |
| Editing a reviewed file again changes its blob ID | Pass |
| `git diff <merge-base>` lists the same files before and after a commit | Pass |
| An untracked file is absent from that diff and present in `git status` | Pass. The app must merge the two |
| The per-folder reflog gives the time of the last commit | Pass |
| A detached folder has no branch | Pass. `git name-rev` reports a nearby ref ("main") instead. Do not show it |

## 4. Command-line tools for the AI-first actions

Checked from `--help` only. Nothing was sent anywhere.

| Tool | Found |
| --- | --- |
| `gh` 2.103.3 | `gh pr create` takes `--title`, `--body`, `--body-file`, `--draft`, `--base` and `--fill` |
| `codex` | `codex review [PROMPT]`: "Run a code review non-interactively" |
| `claude` | `claude -p`, already used for commit messages ([ai-commit spike](../ai-commit/README.md)) |

Not yet verified: an end-to-end pull request against a disposable remote, and the time and cost of an AI review of a real change.

## 5. First-use tests

The simulated first-use tests are not in this folder. Their task sheets and driver are in [design/redesign/tests/](../../design/redesign/tests/), and the results are in [REDESIGN.md §4](../../design/REDESIGN.md#4-first-use-tests). The participants were AI agents, not people.
