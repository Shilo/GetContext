# 08 - Cleanup disk spike: measured worktree and branch numbers

*Read-only measurement, 2026-11-30, on the user's machine (Windows 11, Git 2.56, Node 25). Scripts: [`../spikes/cleanup/`](../spikes/cleanup/README.md). Nothing was deleted, pruned, fetched or changed. Repo names are anonymized; raw output stays outside the repo.*

---

## 0. Headline

- **C: is 930.4 GiB, with 31.6 GiB free (3.4 %).**
- **Agent worktrees hold 37.6 GB in 156 folders**, not 50 GB. T3 Code holds **27.0 GB** of it, Codex 2.2 GB, Claude 2.0 GB, and other worktrees 6.4 GB.
- **Only 3.9 GB is removable today under the strict tiers** (A + B + orphans). The reason is that 68 of 86 registered worktrees were touched in the last 24 hours, so they land in the "active" tier.
- **With the recency rule switched off, 8.4 GB is merged or orphaned** (A 2.0 + B 5.1 + O 1.4). The other 29.2 GB sits in worktrees that are dirty or hold unmerged work.
- **Regenerable build folders are the real prize: 24.0 GB (64 %) of all worktree bytes**, and 99.8 % of that is git-ignored. `node_modules` alone is 9.4 GB. These can be removed without touching any commit, branch or source file.
- **Branches:** 284 non-default local branches across 165 repos. **140 are safe to delete** (merged and not checked out). 43 of the merged ones are only detectable with `git cherry`.
- **Scan time:** sizing 1.78 million files took **40 s cold, 11 s warm**. The merge checks took **155 s**, and 130 s of that was a squash check that found nothing.

## 1. Method

1. **Discovery.** Walk `C:\Programming_Files` to depth 4 and stop at each folder that has a `.git`. Add the tool containers `~/.t3/worktrees`, `~/.codex/worktrees`, and every `.claude/worktrees` and `.t3-worktrees` found on the way. Follow each container folder's `.git` pointer to its repo, which also catches repos outside the root (there was 1).
2. **Registration.** `git worktree list --porcelain` in each of the 165 main repos gives the registered worktrees, with locked and prunable flags. A container folder that no repo registers is an **orphan**. A registration without a folder is a **stale registration**.
3. **Sizing.** A Node stat walk with 16 parallel directory readers, one worktree at a time. It records logical bytes, allocated bytes, file count, hard-link bytes, the newest mtime outside heavy folders, and each outermost heavy folder (`node_modules`, `target`, `build`, `dist`, `.next`, `.venv`, `Library`, `.godot` and about 25 more names). Symlinks and junctions are counted, never followed. `git check-ignore` then says which heavy folders are ignored.
4. **State.** `git status --porcelain=v1 -z --untracked-files=normal --ignored=traditional` per worktree gives tracked changes, untracked files and ignored entries.
5. **Merged?** HEAD is tested against the local default branch and `origin/<default>` as last fetched, in four ways:
   - ancestry (`merge-base --is-ancestor`);
   - per-commit patch equivalence (`git cherry`);
   - whole-branch squash (the patch-id of `diff base..HEAD` matched against the patch-id of every commit on the default branch since the base);
   - content-equal (every file the branch touched is identical on the default branch).
6. **Pushed?** `rev-list --count HEAD --not --remotes` counts commits that exist on no remote-tracking ref.
7. **Branches.** `for-each-ref` over `refs/heads` in every main repo, with the same merge checks.

Every git call used `--no-optional-locks`, `core.fsmonitor=false`, `gc.auto=0`, `maintenance.auto=false`, `GIT_OPTIONAL_LOCKS=0` and `GIT_TERMINAL_PROMPT=0`, through a wrapper that refuses any subcommand outside a read-only allow-list.

**Limits of the numbers:**

- Nothing was fetched, so "merged" is a lower bound: merges that happened on the remote after the last fetch are not seen.
- Sizes are logical GiB. Allocated size is 39.8 GB, about 6 % higher.
- Hard links are negligible here (0.18 GB), so per-worktree sizes are real reclaimable bytes. A pnpm-heavy machine would differ.
- The walk does not descend into repos, so worktrees nested inside other worktrees are not found.

### Tier definitions

| Tier | Rule |
|---|---|
| **A, safe** | Registered, unlocked, no tracked changes, no untracked files, HEAD merged, and the only ignored content is regenerable heavy folders |
| **B, likely safe** | As A, but with untracked files or ignored files that are not regenerable (local config, reports, notes) |
| **C1, review** | Not merged, but clean and every commit exists on a remote |
| **C2, review** | Tracked changes, or unmerged commits that exist only locally |
| **L, locked or active** | `git worktree lock`, or any activity signal in the last 24 hours |
| **O, orphan** | A folder in a tool container that no repo registers |
| **M, stale registration** | Registered, folder missing |

## 2. Disk and tool homes

| | GiB |
|---|---:|
| C: total | 930.4 |
| C: free | 31.6 |
| All worktree folders | 37.6 |

Worktrees are 4 % of the disk and roughly equal to all the free space that is left.

The tool home folders hold more than worktrees:

| Folder | Total GB | Worktrees GB | Largest other items |
|---|---:|---:|---|
| `~/.t3` | 39.7 | 27.0 | `userdata` 11.5 GB, `tools` 1.1 GB |
| `~/.codex` | 19.1 | 2.1 | `sessions` 5.8 GB, top-level database and log files 3.8 GB, `visualizations` 3.0 GB, `archived_sessions` 1.5 GB |
| `~/.claude` | 6.2 | 0 (they live inside each repo) | `projects` 6.1 GB |

So T3's footprint is close to 40 GB, which is likely where the "50 GB" impression comes from. **About 12.7 GB of it is not worktrees and is outside what a git client should touch.**

## 3. Worktrees by tool

| Tool | Folders | Registered | GB | GB in heavy folders | Median GB | Largest GB |
|---|---:|---:|---:|---:|---:|---:|
| T3 | 106 | 63 | 27.03 | 16.03 | 0.07 | 11.74 |
| Codex | 30 | 5 | 2.22 | 1.17 | 0.00 | 1.16 |
| Claude | 9 | 7 | 1.99 | 1.47 | 0.14 | 1.00 |
| Other | 11 | 11 | 6.38 | 5.35 | 0.23 | 4.18 |
| **All** | **156** | **86** | **37.63** | **24.03** | **0.07** | **11.74** |

"Other" means worktrees registered in a repo but outside any known tool folder, typically a sibling folder created by hand or by a script.

The distribution is very uneven:

| Repo | Worktrees | GB | Tools |
|---|---:|---:|---|
| repo-A | 63 | 21.37 | T3, Claude, Other |
| repo-B | 8 | 6.60 | T3, Codex |
| repo-C | 1 | 4.18 | Other |
| repo-D | 3 | 1.36 | T3, Claude |
| repo-E | 1 | 1.30 | T3 |
| all 6 others | 10 | 1.46 | mixed |

- Only **11 of 165 repos** have any linked worktree. One repo owns 73 % of them and 57 % of the bytes.
- **One worktree is 11.7 GB**, of which 9.0 GB is build output. The top 3 worktrees hold 18.2 GB, nearly half the total.
- The median worktree is 70 MB. Most worktrees are cheap; a few are enormous.

## 4. Worktrees by tier

Count / GB, with the 24-hour recency rule applied:

| Tier | Claude | Codex | Other | T3 | All |
|---|---:|---:|---:|---:|---:|
| A safe | 0 / 0.00 | 0 / 0.00 | 1 / 0.20 | 1 / 0.54 | **2 / 0.75** |
| B likely safe | 1 / 1.00 | 0 / 0.00 | 0 / 0.00 | 4 / 0.80 | **5 / 1.81** |
| C1 review, pushed | 0 / 0.00 | 3 / 0.57 | 2 / 4.52 | 2 / 1.07 | **7 / 6.16** |
| C2 review, local work | 0 / 0.00 | 2 / 1.65 | 0 / 0.00 | 2 / 0.56 | **4 / 2.21** |
| L locked or active | 6 / 0.84 | 0 / 0.00 | 8 / 1.66 | 54 / 22.84 | **68 / 25.34** |
| O orphan | 2 / 0.14 | 25 / 0.00 | 0 / 0.00 | 43 / 1.21 | **70 / 1.36** |
| M stale registration | 0 | 0 | 0 | 0 | **0** |

The same worktrees with the recency rule switched off:

| Tier | Claude | Codex | Other | T3 | All |
|---|---:|---:|---:|---:|---:|
| A safe | 0 / 0.00 | 0 / 0.00 | 2 / 0.28 | 18 / 1.76 | **20 / 2.03** |
| B likely safe | 2 / 1.19 | 0 / 0.00 | 0 / 0.00 | 20 / 3.85 | **22 / 5.05** |
| C1 review, pushed | 0 / 0.00 | 3 / 0.57 | 2 / 4.52 | 2 / 1.07 | **7 / 6.16** |
| C2 review, local work | 5 / 0.65 | 2 / 1.65 | 7 / 1.59 | 23 / 19.13 | **37 / 23.03** |
| O orphan | 2 / 0.14 | 25 / 0.00 | 0 / 0.00 | 43 / 1.21 | **70 / 1.36** |

What makes up C2 (37 worktrees): 18 have tracked changes, 17 are clean but hold commits that exist on no remote, and 2 are in repos with no remote at all. 11 of the 18 dirty worktrees have a HEAD that is already merged, so the uncommitted edits are the only thing at risk.

### State details (86 registered worktrees)

| Measure | Count | GB |
|---|---:|---:|
| Locked (`git worktree lock`) | 0 | 0 |
| Detached HEAD | 20 | 4.60 |
| Dirty (tracked changes) | 18 | 4.64 |
| Untracked files only | 18 | 3.97 |
| Clean | 50 | 27.66 |
| Clean, but with ignored files that are not regenerable | 22 | |
| HEAD merged by ancestry | 11 | 3.13 |
| HEAD merged, visible only with `git cherry` | 42 | |
| HEAD merged, visible only with the squash or content checks | 0 | |
| HEAD not merged | 33 | 27.20 |
| Not merged, every commit on a remote | 7 | |
| Not merged, has local-only commits | 24 | |

### Activity

| Touched within | Worktrees (any signal) | GB | Newest source file | Worktree index / HEAD / reflog | HEAD commit date |
|---|---:|---:|---:|---:|---:|
| 1 h | 5 | 2.19 | 5 | 4 | 1 |
| 6 h | 66 | 22.97 | 65 | 65 | 52 |
| 24 h | 68 | 25.34 | 67 | 67 | 60 |
| 7 days | 72 | 26.65 | 70 | 72 | 63 |
| 30 days | 85 | 35.93 | 85 | 85 | 83 |

61 worktrees went from untouched to touched between 1 and 6 hours before the scan, and 51 of them got a new HEAD commit in that window. That is either a very busy day or a batch operation (a rebase of every branch onto the default branch would look exactly like this). The scan cannot tell the two apart.

### Orphans

| Tool | Orphans | Empty | Marker file only | Leftover content | GB |
|---|---:|---:|---:|---:|---:|
| T3 | 43 | 25 | 5 | 13 | 1.21 |
| Codex | 25 | 0 | 25 | 0 | 0.00 |
| Claude | 2 | 1 | 0 | 1 | 0.14 |

- All 70 orphans have **no `.git` pointer at all**. They are what is left after a worktree was removed: an empty folder, a tool marker file, or ignored content (`node_modules`, build output, logs) that `git worktree remove` or the tool left behind.
- The opposite case does not occur: there are no registrations pointing to a missing folder, and no broken `.git` pointers.
- **45 % of all worktree folders are orphans, but they hold only 3.6 % of the bytes.** They are clutter more than a disk problem.

## 5. Heavy folders

| Folder | Occurrences | Worktrees | GB | Git-ignored GB | Files |
|---|---:|---:|---:|---:|---:|
| `node_modules` | 220 | 57 | 9.35 | 8.82 | 808,895 |
| `target` | 7 | 1 | 7.71 | 7.71 | 25,044 |
| `build` | 170 | 5 | 4.86 | 4.85 | 57,842 |
| `.next` | 2 | 2 | 1.00 | 1.00 | 133 |
| `.godot` | 5 | 5 | 0.61 | 0.60 | 46,719 |
| `dist` | 33 | 23 | 0.19 | 0.19 | 3,953 |
| `bin` | 183 | 7 | 0.10 | 0.06 | 694 |
| `.cache`, `.gradle` | 8 | 6 | 0.14 | 0.14 | 959 |
| **All heavy** | | | **24.03** | **23.97** | |

Per tier (recency rule off), git-ignored heavy folders plus `node_modules`:

| Tier | Worktrees | Total GB | Heavy GB | of which `node_modules` | Left after removing heavy |
|---|---:|---:|---:|---:|---:|
| A | 20 | 2.03 | 0.21 | 0.11 | 1.82 |
| B | 22 | 5.05 | 3.05 | 3.01 | 2.00 |
| C1 | 7 | 6.16 | 4.73 | 0.00 | 1.43 |
| C2 | 37 | 23.03 | 15.44 | 5.70 | 7.59 |
| O | 70 | 1.36 | 0.53 | 0.53 | 0.83 |

- **Removing only regenerable folders from the "review" worktrees frees 20.2 GB** while keeping every commit, every uncommitted edit and every untracked file.
- **Deleting A, B and O entirely, plus heavy folders in C1 and C2, frees 28.6 GB of 37.6 GB (76 %)** without touching unmerged or uncommitted work.
- `node_modules` is 39 % of the heavy bytes. One Rust `target` tree and five `build` trees are bigger than all 220 `node_modules` folders together. **A `node_modules`-only feature would miss most of the win.**
- 35 of 86 registered worktrees have no `node_modules` at all.

## 6. Branches

284 non-default local branches in 165 repos (163 have a default branch):

| Prefix | Branches | Merged (ancestry) | Merged (patch only) | Unmerged | Upstream gone | No upstream | Local-only commits | In a linked worktree | Safe to delete |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `t3/` | 99 | 49 | 40 | 10 | 4 | 94 | 47 | 47 | 48 |
| `claude/` | 12 | 7 | 0 | 5 | 1 | 8 | 5 | 4 | 6 |
| `codex/` | 1 | 0 | 0 | 1 | 0 | 0 | 0 | 1 | 0 |
| `cursor/` | 3 | 3 | 0 | 0 | 3 | 0 | 0 | 0 | 3 |
| `worktree-` | 2 | 2 | 0 | 0 | 0 | 2 | 0 | 0 | 2 |
| `archive/` | 51 | 36 | 0 | 15 | 37 | 7 | 11 | 3 | 36 |
| other | 116 | 49 | 3 | 64 | 16 | 41 | 15 | 11 | 45 |
| **All** | **284** | **146** | **43** | **95** | **61** | **152** | **78** | **66** | **140** |

"Safe to delete" means merged by ancestry or patch equivalence and not checked out in any worktree.

- **189 of 284 branches (67 %) are merged; 140 (49 %) can go right now.** The other 49 merged branches are held by a worktree, so they become deletable when the worktree is removed.
- Branches are as concentrated as worktrees: the median repo has 1 branch, 4 repos have more than 10, and the top two have 103 and 63.
- **"Upstream gone" is a weak signal here.** 94 of 99 `t3/` branches never had an upstream, so GitHub Desktop's and VS Code's "prune branches whose remote is gone" would find 4 of them.
- **"Local-only commits" overstates risk.** 47 `t3/` branches have commits on no remote, yet 89 of the 99 are merged. With a rebase or cherry-pick workflow the branch's own commit objects are never pushed even though their content is on the default branch.
- 3 default branches have unpushed commits. 16 repos have no remote at all. In 52 repos the default branch had to be guessed because `origin/HEAD` is not set.
- 7 unmerged branches were too far diverged (more than 2,000 commits ahead or 5,000 behind) for the patch checks and were left as unmerged.

## 7. Timing

| Phase | Cold | Warm | Notes |
|---|---:|---:|---|
| Discovery to depth 4 | 68 ms | 58 ms | 1,936 directories read |
| Sizing | **39.9 s** | **11.3 s** | 1,783,066 files, 211,968 directories; 45,000 files/s cold, 158,000 files/s warm |
| `git status` + `check-ignore`, 86 worktrees | 4.9 s | 5.1 s | 4 in parallel; median 65 ms, p90 465 ms, max 1.96 s |
| Repo metadata and merge checks, 165 repos | 156.9 s | 154.8 s | 4 repos in parallel |
| **Whole scan** | **3 min 22 s** | **2 min 51 s** | 3,537 git processes |

Where the git time goes (summed across parallel processes, warm run):

| Subcommand | Calls | Summed s | Mean ms |
|---|---:|---:|---:|
| `log -p` piped to `patch-id` (squash check) | 84 | 129.9 | 1,546 |
| `cherry` | 229 | 56.4 | 246 |
| `merge-base` | 655 | 20.2 | 31 |
| `rev-list` | 662 | 17.3 | 26 |
| `status` | 86 | 15.8 | 183 |
| `for-each-ref` | 807 | 15.2 | 19 |
| `diff` piped to `patch-id` | 120 | 11.3 | 94 |
| everything else | 894 | 17.3 | 19 |

- Sizing per worktree: median 13 ms, p90 117 ms, max 1.1 s warm (3.3 s cold). **Sizing is not the bottleneck.**
- The per-repo cost is extremely skewed: median 157 ms, p90 697 ms, max 154 s. **Three repos take 223 of the 283 summed seconds.**
- **The squash check cost 46 % of all git time and found 0 extra merges.** The content-equal check also found 0. `git cherry` found 42 worktrees and 43 branches that ancestry missed.
- Without the squash check the scan should drop to roughly 1 to 1.5 minutes cold. This is an estimate from the table above, not a measured run.

## 8. Surprises

1. **The total is 37.6 GB, not 50 GB**, and T3's worktrees are 27 GB. Another 12.7 GB under `~/.t3` is app data, not worktrees.
2. **Almost nothing is "safe" by the strict rule (2 worktrees, 0.75 GB).** Recency is the reason: 79 % of registered worktrees were touched in the last 24 hours.
3. **Most disk is in unmerged or dirty worktrees (29.2 GB of 37.6 GB).** A cleanup that only removes merged worktrees tops out at 8.4 GB.
4. **Build output beats `node_modules`.** One `target` folder (7.7 GB) and five `build` folders (4.9 GB) outweigh 220 `node_modules` folders (9.4 GB).
5. **Ancestry finds 11 merged worktrees; `git cherry` finds 53.** The main repo's branches reach the default branch by rebase or cherry-pick, so ancestry-only detection (what `git branch --merged` and most clients use) misses 79 % of them.
6. **No worktree is locked.** None of the three tools uses `git worktree lock`, so lock state says nothing about whether an agent is active.
7. **70 orphan folders, all without a `.git` pointer, and 0 stale registrations.** Tools unregister correctly but leave the folder behind. `git worktree prune` would do nothing useful on this machine.
8. **Codex leaves a one-file marker folder for every removed worktree** (25 of its 30 folders). T3 leaves 25 empty folders and 13 with leftover ignored content.
9. **22 clean worktrees contain ignored files that are not regenerable**: test results, analysis reports, plan and review notes, local properties files, agent override files. Deleting those worktrees loses files git cannot bring back.
10. **20 worktrees are on a detached HEAD.** For those there is no branch to fall back on: if the commit is unmerged, removing the worktree leaves it reachable only through the reflog.
11. **Hard links are a non-issue here** (0.18 GB), and only 28 symlinks or junctions exist in 1.78 million files.
12. **Scanning is cheap; proving "merged" is expensive** and concentrated in a few large repos.

## 9. Implications for the design

**What to offer**

1. **Lead with "free build folders", not "delete worktrees".** It reaches 24.0 GB against 8.4 GB, it needs no merge analysis, and it cannot lose work as long as it only removes folders that are both git-ignored and on a known regenerable list. It is also valid for active worktrees, with the cost of a rebuild.
2. **Size the list from `check-ignore`, not from names alone.** 0.06 GB of heavy-named folders were tracked or not ignored (mostly `bin`). The name list proposes; git's ignore rules confirm.
3. **Offer worktree removal as a second step, in tiers.** A is one click. B needs a line saying which untracked or ignored files would be lost. C1 and C2 are per-item decisions and should never be bulk-selected by default.
4. **Offer orphan cleanup as its own small item.** It is 70 folders and 1.4 GB: low value in bytes, high value in clutter, and it needs no git at all. Empty and marker-only folders (55 of 70) are trivially safe. The 15 with content need the same "ignored files would be lost" note as tier B.
5. **Pair branch cleanup with worktree removal.** 49 merged branches are pinned by a worktree. Removing the worktree should offer to delete its merged branch in the same step.

**How to decide "safe"**

6. **Use `git cherry`, and skip the squash and content checks in v1.** Ancestry plus cherry found every merge the expensive checks found. This needs re-testing on a repo that uses GitHub squash-merge, which this machine's main repo does not.
7. **Never use "upstream gone" or "has unpushed commits" as the main signal.** Both are wrong for local-only agent branches in a rebase workflow.
8. **"Merged" depends on the last fetch.** The app never fetches in the background, so the cleanup view should show the last fetch time and offer a fetch on click before judging.
9. **Recency needs a better definition than mtime.** A batch rebase touches every worktree and makes all of them look active. Options to evaluate: a longer idle window as a user setting, a check for a running process with its working directory inside the worktree, or the tool's own session state. Lock state is useless, since no tool sets it.
10. **Detached worktrees with unmerged commits need a stronger warning** than branch worktrees, or an offer to create a branch first.
11. **Treat ignored, non-regenerable files as user data.** 22 clean worktrees have them. This is the difference between tiers A and B and must stay visible.

**Scan UX**

12. **Progressive results, not one spinner.** Discovery and `worktree list` return in well under a second, so the list of worktrees can appear at once. Sizes fill in over 10 to 40 s. Merge state fills in last and can take minutes for one or two big repos.
13. **Sort the sizing queue by likely size** (largest repos first), because 3 worktrees are half the bytes. The user sees the big numbers in the first seconds.
14. **Cache sizes and merge results** keyed by worktree path plus HEAD plus default-branch tip. A warm rescan is then close to free, and the cold cost is paid once.
15. **Give per-repo merge checks a time budget** and show "not checked" instead of blocking. The squash check, if it ever returns, must be opt-in per repo.
16. **Scope disclosure.** Tell the user that tool app data (`~/.t3/userdata`, Codex sessions, Claude projects: about 36 GB together) is outside this feature, so the freed number is not a surprise.

**Non-negotiables this touches**

- Deleting is a write and happens only on a user click, with the list of what goes shown first.
- Never auto-delete lock files and never run `git worktree prune` or `gc` in the background.
- Removing a tool's worktree behind the tool's back may leave that tool with a dead session entry. Whether T3 Code, Codex and Claude tolerate this is **not verified** and belongs in the open questions.
