# 07 — Stale worktrees and branches: safe cleanup and freeing disk space

Research date: 2026-11-30. Scope: why AI development fills disks with worktrees and branches, what tools and git techniques exist to clean them, a conservative safety model, and a simplicity-first design for a "Free up space" page.

This document is research and a design proposal. **Nothing here is decided.** Precedence stays PROPOSAL v0.2 > FEATURES.md > research docs. It extends the "worktree cleanup assistant" sketched in [FEATURES.md §1.8](../FEATURES.md) and the cleanup row in [02 §3](02-ai-workflow.md).

Verification labels (same as doc 02):
- **[doc]**: confirmed in the vendor's official documentation, fetched for this report.
- **[local]**: measured on this machine with read-only commands (file metadata only; no git writes, nothing deleted).
- **[3p]**: GitHub issues, forum posts or third-party write-ups. Plausible, not authoritative.
- **[unverified]**: could not be confirmed. Treat as a hypothesis.

---

## 0. TL;DR

- **The disk hog is not git.** Linked worktrees share one object database, so a checkout costs only its working files. What costs gigabytes is what gets built *inside* each worktree: `node_modules`, build output, test artefacts and caches. On this machine the single largest worktree is 11.7 GB, and 95% of it sits outside `node_modules` (what exactly it holds was not inspected) [local].
- **Every agent tool leaks worktrees, and their own cleanup is either missing or has hurt people.** T3 Code has no automatic cleanup and closed a bulk-cleanup PR unmerged in August 2026. Codex and Cursor cap by count (15 and 25), not by size. Claude's sweeps have open bugs in both directions: never cleaning, and deleting worktrees in use [3p].
- **Removing a worktree and deleting a branch are different risks.** Removing a clean worktree that sits on a branch destroys no commits. The branch stays. Deleting a branch frees almost no disk space. So the space problem is solved almost entirely by worktree removal, which can be made provably lossless. Branch cleanup is tidiness, with its own stricter proof.
- **Proposed safety model: three tiers.** *Finished* (provably nothing is lost and nobody is using it; pre-selected, one click), *Review* (something would be lost or it may be in use; never pre-selected, shows exactly what is lost), *Kept* (never offered: main checkout, locked, busy, in-progress operations).
- **Proposed design:** a "Free up space" page with one hero number, one primary button and a review list behind a disclosure. No always-visible chrome is added. A quieter second action, "Remove dependencies only", reclaims `node_modules` and build output while keeping the worktree and its uncommitted work.
- **Two technical surprises need a Phase 0 spike before any delete code is written:**
  1. `git worktree remove` on Windows is reported to follow NTFS junctions and destroy their targets (§2.1).
  2. `git worktree remove` removes its registration even when deleting the folder fails, which is the likely source of the 45 leftover T3 folders found here (§1.4).
- **The user's "about 50 GB in T3 Code" is 27 GB of worktrees today** plus 11.5 GB of T3 app data that is not git and not ours to delete [local]. The estimate is the right order of magnitude; the page must be honest about which part it can reclaim.

---

## 1. Why AI development creates sprawl

### 1.1 One session, one worktree

Each agent session gets its own linked worktree so parallel agents don't collide (doc 02 §1). Sessions are cheap to start and nothing forces them to end, so worktrees accumulate at the rate sessions are created. Reports give a sense of the rate: 22–36 worktrees per month for one Claude user, 20+ per week for a Cursor user, 118 in three days for a Codex user (§1.5).

| Tool | Where worktrees go | Branch | Own cleanup | Verified |
|---|---|---|---|---|
| **Claude Code CLI** | `<repo>/.claude/worktrees/<name>` (older releases: `~/.claude-worktrees`) | `worktree-<name>` | On interactive exit: removes clean unnamed worktrees with their branch, prompts otherwise. `-p` runs never clean up and leave their lock. A periodic sweep removes subagent and background worktrees older than `cleanupPeriodDays` (default 30 [3p]) unless they hold changed or untracked files or unpushed commits | [doc] |
| **Claude Desktop** | `<repo>/.claude/worktrees/` (configurable) | `claude/<slug>` (prefix configurable) | Archive deletes the worktree. With uncommitted changes it asks ("Archive anyway"), or the worktree stays and is removed about 30 days after archive or last open. Optional auto-archive after PR merge or close | [doc] |
| **Codex app** | `$CODEX_HOME/worktrees` (default `~/.codex/worktrees/<hex>/<repo>`) | Detached HEAD unless the user creates a branch | **Keeps the 15 most recent** Codex-managed worktrees by default; the limit is configurable and auto-deletion can be turned off. Deletes on chat archive. Pinned and in-progress chats are protected. **Saves a snapshot before deleting and can restore it** | [doc] |
| **T3 Code** | `~/.t3/worktrees/<repo>/t3-<hex>-<hex>` (older: `<repo>/.t3-worktrees/`) | `t3/<slug>` | **None automatic.** Deleting a thread can delete its worktree. Bulk cleanup was requested (issue #684) and implemented in PR #3034, which was **closed unmerged on 2026-08-23** | [3p + local] |
| **Cursor** | `~/.cursor/worktrees/<repo>/<name>` | varies | Since 3.5: keeps the newest **25 per machine** (`cursor.worktreeMaxCount`), checked every `cursor.worktreeCleanupIntervalHours` (6). **Also deletes worktrees it did not create** if they sit in its root. Docs say nothing about uncommitted changes or restore | [doc + 3p for path] |
| **GitKraken Desktop** | per-agent worktrees in its Agents view | per agent | 12.1 added "Remove worktree and delete branch". 12.4 offers to remove the worktree, branch and upstream together when the PR merges | [3p, vendor blog] |
| **Conductor** | configurable workspaces folder | per workspace | Saves git state (including uncommitted files) on archive. Whether the folder is removed was not confirmed | [unverified] |

The retention answer the task asked to verify: **Codex's default of 15 is confirmed** in the official docs. The docs list no age threshold.

### 1.2 The real disk hog: per-worktree dependencies and build output

Git worktrees share the repository's objects. A new worktree costs one copy of the tracked files, which is usually small. Everything else is created afterwards by the agent: it runs `npm install`, builds, runs tests and leaves the output behind. All of that is gitignored, so git reports the worktree as clean while it holds gigabytes.

Reported shapes [3p]:
- One Claude Desktop worktree: 6.3 GB = `.next` 5.0 GB + `node_modules` 1.2 GB + checkout 0.12 GB.
- A Laravel project: 530 MB `node_modules` + 350 MB `vendor` per worktree; ten worktrees reached 9.9 GB.
- A Cursor user on Windows: a 2 GB repo produced an 8.5 GB worktree in 20 minutes.

**Measured here [local]** (118 worktree folders under `~/.t3/worktrees`, `~/.codex/worktrees` and `<repo>/.claude/worktrees`; logical file sizes; reparse points not followed):

| Tool | Folders | Total | `node_modules` | Other build/cache dirs | Files |
|---|---|---|---|---|---|
| T3 Code | 108 | **27.0 GB** | 6.3 GB | 9.7 GB | 1,213,411 |
| Codex | 7 | 2.1 GB | 0.7 GB | ~0 | 247,277 |
| Claude | 3 | 1.3 GB | 1.0 GB | ~0 | 76,922 |
| **All** | **118** | **30.4 GB** | **8.0 GB** | **9.7 GB** | **1,537,610** |

- **The distribution is extremely skewed.** The median worktree is 0.07 GB. The largest is 11.74 GB (39% of the total) and the top three hold 15.3 GB (half). One repo accounts for 93 T3 folders and 20.3 GB.
- **`node_modules` is only 26% of the total here.** Build and cache directories are larger (32%). A feature that only removed `node_modules` would miss the biggest items. The "dependencies only" action must cover build output too.
- Drive C: at scan time: 899 GB used, **31.6 GB free** (3.4%). Worktrees are about as large as all the remaining free space.

"Other build/cache dirs" matched these directory names anywhere in the path: `target`, `dist`, `build`, `.next`, `.turbo`, `.venv`, `venv`, `.gradle`, `out`, `.cache`, `.svelte-kit`, `.nuxt`, `obj`, `vendor`.

### 1.3 What is *not* a worktree but also fills the disk

Agent tools keep their own state outside any repo. Measured here [local]:

| Folder | Size | What it is |
|---|---|---|
| `~/.t3/userdata` | 11.5 GB | T3 Code app data |
| `~/.claude/projects` | 6.1 GB | Claude transcripts |
| `~/.codex/sessions` + `archived_sessions` | 7.3 GB | Codex transcripts |
| `~/.codex/visualizations` | 3.0 GB | Codex output |
| `~/.t3/tools`, `~/.codex/packages`, `.sandbox-bin`, `plugins` | 3.3 GB | Tool runtimes |

That is about **31 GB of non-git agent state**, roughly the same size as all the worktrees. A git client must not delete any of it. It is listed here because the page's hero number will be smaller than the user expects unless the page says so (§4.3, "Not managed here").

### 1.4 Orphans in both directions

A worktree has two halves: the folder, whose `.git` file points at the repo, and the registration under `<repo>/.git/worktrees/<id>/`. They drift apart in two ways.

| State | How it happens | git's view | Cost |
|---|---|---|---|
| **Registered, folder missing** ("prunable") | Someone deleted the folder with Explorer or `rm -rf`; a temp folder was cleared by the OS | `git worktree list --porcelain` prints `prunable`; the branch stays "checked out" and can't be deleted | No disk, but blocks branch deletion |
| **Folder present, registration gone** ("leftover folder") | Removal deleted the registration but could not delete every file; or the tool removed the registration itself; or the repo moved | Invisible to git entirely | Disk, with no tool listing it |

The second state is the dangerous blind spot. git's removal code deletes the working folder first and then removes the registration **even if deleting the folder failed** [unverified from source in this session; consistent with the reports below]. On Windows a folder fails to delete whenever any process still holds a file open: a dev server, a test runner, an antivirus scan, an editor.

- Claude issue #45737 describes exactly this: registration removed, folder left behind, re-creation then blocked [3p].
- Codex issue #35383: 118 full copies (202 GB) in `/tmp`, of which only 1 appeared in `git worktree list`, while Codex's managed store reported zero [3p].
- **Here [local]: 45 of 108 folders under `~/.t3/worktrees` have no `.git` file at all.** 22 are empty. The other 23 hold only test artefacts (Playwright-style result folders, `.last-run.json`), 1.2 GB in total. They look like worktrees that were removed while a test run was still writing. Also 3 of 7 Codex folders have no `.git` file. Doc 02 separately noted 29 folders under `~/.codex/worktrees` with only 5 registered.

A cleanup feature that only reads `git worktree list` cannot see these. Detection must start from the **tool folders on disk** as well as from the repos (§4.7).

### 1.5 Branches left behind

- **Squash and rebase merges break git's own "merged" test.** `git branch --merged` and `git branch -d` only understand ancestry. After "Squash and merge" the commit on main has a new hash, so the local branch looks unmerged forever. One tool's docs report that 24% of deletable branches on a real repo were detectable only by content comparison [3p].
- **A branch checked out in a worktree can't be deleted**, so worktree litter pins branch litter. Users often discover the worktree problem through the `cannot delete branch` error [3p].
- Agents name branches per session. Here: 99 `t3/*`, 13 `claude/*`, 28 `origin/codex/*`, and 45 worktree branches already merged by ancestry (doc 02 §2) [local].
- Branches cost almost no disk. Cleaning them reduces clutter in pickers, not gigabytes.

### 1.6 Each tool's cleanup: known bugs and complaints

| Tool | Report | Source |
|---|---|---|
| Claude Code | "Stale worktrees are never cleaned up" (open since Feb 2026, no staff reply). Reports in the thread: 13 worktrees / 13.8 GB in 11 days; 287 worktrees across 101 repos / ~54 GB; 113 stale worktrees plus 112 stale `claude/*` branches | [3p] anthropics/claude-code#26725 |
| Claude Code | 615 orphaned detached subagent worktrees, ~21 GB; 27 abandoned worktrees, 80 GB | [3p] #58914, #63087 |
| Claude Code (Windows) | 136 registered worktrees, ~130 GB, 945,000 files. Emergency cleanup with `git worktree remove --force` **destroyed the contents of NTFS junction targets outside the worktree**. Closed as not planned by a bot | [3p] #84162 |
| Claude Code | **Automatic cleanup deleted worktrees used by three running sessions.** All three were clean and their tips were ancestors of `origin/main`. Closed as not planned by a bot | [3p] #88255 |
| Claude Code | Exit-time cleanup deleted worktrees and branches holding unpushed commits | [3p] #79899 (title only; not fetched) |
| Claude Code | After an abnormal exit the session lock persists; removal then needs `--force --force` | [3p] #26725 thread |
| Claude Desktop | Archiving releases the worktree to a reuse **pool** instead of deleting it, with no expiry. One user: 77 worktrees / 41.5 GB, of which 42 pooled / 26.1 GB that the app's own cleanup does not reach | [3p] #91246 |
| Claude Code | A user said "go ahead" to cleaning up; the agent force-removed **29 active worktrees** and all their uncommitted work | [3p] Mergify blog, 2026-04-01 |
| Codex | Keep-count not enforced; 61 registered worktrees / ~100 GB with the limit set to 10; no CLI to list or prune. No maintainer reply | [3p] openai/codex#35383 |
| Cursor | 20+ worktrees, ~140 GB in a week on Windows. Other threads report Cursor deleting active worktrees | [3p] forum.cursor.com |
| T3 Code | No bulk cleanup. The PR that added it was closed with the note that it "adds bulk worktree deletion, including forced deletion of dirty worktrees" | [3p] pingdotgg/t3code#3034 |

Two lessons run through all of these:

1. **Git state alone does not prove a worktree is unused.** "Clean and merged" also describes a read-only research session and any session between a commit and its next edit (#88255). An inactivity check and an in-use check are mandatory.
2. **`--force` is where the data loss happens**, in every incident above. T3's maintainers rejected a cleanup feature because it offered forced deletion. This app's version must never need it.

---

## 2. Existing tools and techniques

### 2.1 git itself

| Command | What it gives | Caveats that matter here |
|---|---|---|
| `git worktree list --porcelain -z` | Per worktree: `worktree <path>`, `HEAD <sha>`, `branch <ref>` or `detached`, `locked [reason]`, `prunable [reason]`, `bare` | Read-only. Lists only registered worktrees; leftover folders are invisible |
| `git worktree remove <path>` | Deletes the folder and the registration | **Refuses** if tracked files are modified or untracked files exist. **Ignored files are deleted without warning** (a `.env`, a local database). Refuses the main worktree. Refuses a locked worktree unless `--force` is given **twice**. Worktrees containing submodules need `--force`. See the two Windows hazards below |
| `git worktree prune [-n] [--expire]` | Removes registrations whose folder is gone | Never touches folders. `-n` is a dry run. Skips locked entries. Safe, but it is a write into `.git` |
| `git worktree lock / unlock` | Marks a worktree as not to be pruned or removed | Claude locks agent and background-session worktrees while they run [doc]. A lock may be stale after a crash |
| `git branch -d <name>` | Deletes if merged | "Merged" means into the branch's **upstream** if one is set, otherwise into the current `HEAD`. Not into main. Refuses squash-merged branches. Refuses branches checked out in any worktree |
| `git branch --merged <base>` | Branches whose tip is an ancestor of `<base>` | Ancestry only |
| `git merge-base --is-ancestor <tip> <base>` | Exit code 0 if merged by ancestry | The exact, cheap proof |
| `git for-each-ref --format='%(refname:short) %(upstream:short) %(upstream:track)' refs/heads` | `[gone]` when an upstream is configured but its remote-tracking ref no longer exists | **Only as fresh as the last `fetch --prune`.** The app never fetches in the background, so "gone" may be days old or missing. It is a hint, never a proof |
| `git rev-list --count <tip> --not --remotes` | Commits that exist on no remote | The "unpushed" test |
| `git rev-list --count HEAD --not --branches --remotes --tags` | For a detached HEAD: commits reachable from nowhere else | Non-zero means removing the worktree orphans real commits |

**Windows hazard 1: junctions.** Claude issue #84162 reports a controlled comparison on Windows 11 / NTFS / git 2.47.1: deleting a folder that contains an NTFS junction preserved the junction's target with `Remove-Item`, `rm -rf` and Python, but **`git worktree remove --force` destroyed the target's contents** [3p]. Claude Code's own docs now state that its removal path "deletes only the link" [doc], which implies the vendor fixed its side. Whether git 2.56 (this machine) still does this, and whether it also happens without `--force`, is **[unverified]** and is the most important thing to test before writing any removal code. It matters beyond that one user: pnpm's global virtual store and many monorepo setups put junctions inside `node_modules` that point at a shared store. Following one during cleanup would wipe dependencies for every other project.

**Windows hazard 2: half-removed worktrees.** See §1.4. If git's folder deletion fails on a locked file, the registration can still be removed, leaving an untracked leftover folder.

**Design consequence (§4.8):** the app does the heavy deletion itself, without following reparse points and after checking for open files, and calls `git worktree remove` (no `--force`) only on the small remainder so that git performs its own cleanliness check as a second guard.

### 2.2 Detecting squash-merged branches

| Technique | How | Strength | Weakness |
|---|---|---|---|
| **Ancestry** | `git merge-base --is-ancestor <tip> <base>` | Exact, instant | Misses squash and rebase merges |
| **Per-commit patch-id** | `git cherry <base> <branch>`: `-` marks commits whose patch already exists upstream | Catches rebase merges and cherry-picks | A squash of several commits has a different patch-id from each one; only works for single-commit branches |
| **Virtual squash commit** (git-delete-squashed, github-loppers, git-trim) | `git commit-tree <branch>^{tree} -p <merge-base> -m _`, then `git cherry <base> <that-commit>`; `-` means main has one commit with the same total diff | Catches GitHub "Squash and merge" on multi-commit branches | **`commit-tree` writes an object into the repo.** Fails if main changed the same lines before or during the merge (conflict resolution), or if the squash was edited |
| **Read-only patch-id** | Pipe `git diff <merge-base> <branch>` into `git patch-id --stable`; compare with the patch-ids of `git log -p <merge-base>..<base>` | Same coverage as the virtual squash, **writes nothing** | Slower on long histories; bound it to commits since the merge-base |
| **"Merging adds nothing"** | `git merge-tree --write-tree <base> <branch>`; if the resulting tree equals `<base>^{tree}`, the branch contains nothing main lacks | The most robust content test. Survives squash plus later edits on main | Writes tree objects (no refs). Needs git ≥ 2.38. Conflicts mean "can't tell" |
| **PR state** (gh-poi, gitsweeper's optional pass) | `gh pr list --head <branch> --state merged --json number,headRefOid`, and require `headRefOid` to equal the local tip | The forge's own record that this exact commit was merged. Works for any merge strategy | Needs `gh`, a network call and GitHub. A local tip *ahead* of the merged head must fail the test |
| **Upstream gone** (GitHub Desktop) | Upstream configured, remote-tracking ref missing | Cheap | Proves the remote branch was deleted, **not** that it was merged. Stale without a fetch |

To keep "never write into user repos", the object-writing techniques can run with `GIT_OBJECT_DIRECTORY` pointed at a temporary folder and `GIT_ALTERNATE_OBJECT_DIRECTORIES` pointed at the real object store. New objects then land in the temp folder, which is deleted afterwards. This is the same mechanism git uses to quarantine incoming pushes. It needs a spike on Windows [unverified here].

**How the existing tools behave:**

- **GitHub Desktop** prunes local branches automatically. From its source (`branch-pruner.ts`): it runs at most once per 24 hours per repository; candidates are branches merged into the default branch; it keeps reserved names (`main`, `master`, `gh-pages`, `develop`, `dev`, `development`, `trunk`, `devel`, `release`), anything **checked out within the last 14 days**, anything checked out in a linked worktree, anything without an upstream, and anything whose upstream still exists locally. So it deletes only branches that are merged **and** whose remote branch is gone **and** that have been idle for two weeks [doc: source]. A good conservative precedent.
- **gh poi** uses merged-PR state plus the branch's commits, never deletes branches with open PRs, supports `--dry-run`, and has a per-branch `lock` to protect a branch from cleanup [doc].
- **git-trim / git-delete-squashed / gitsweeper**: ancestry first, then the virtual-squash or patch-id pass only for the remainder, to bound the cost [3p].
- **Trail of Bits `git-cleanup` skill**: classifies branches and worktrees as merged, squash-merged, superseded or active [3p, not fetched].

### 2.3 What the agent tools and git clients offer

| Product | Cleanup UX | Takeaway |
|---|---|---|
| **GitKraken Desktop 12.4** | Deleting a branch that is checked out in a worktree offers to remove the worktree too; when an agent's PR merges it offers worktree + branch + upstream in one action | "One thing to remove" is the right unit. The article describes no check for uncommitted or ignored files |
| **Claude Desktop** | Archive a session to remove its worktree; asks before discarding uncommitted changes; auto-archive on PR merge. It also exposes a storage report and a worktree cleanup action to the agent (tools named `get_storage_usage`, `clean_up_worktrees`, `discard_kept_worktree` are visible in this session [local]; #91246 says the cleanup does not reach pooled worktrees [3p]) | Cleanup is tied to the session, so worktrees without a live session fall through |
| **Codex app** | Count cap plus **snapshot before delete, restore on reopening the chat** | The only tool with real undo. If *we* delete a Codex worktree, Codex has no snapshot of it |
| **T3 Code PR #3034** (rejected) | Per-repo dialog: managed worktrees, size per row loaded lazily, dirty flag, total reclaimable up front, per-row force toggle | The shape is right. The force toggle is what got it rejected |
| **agent-gc** (third-party TUI) | Three tiers: SAFE (bulk-selectable), CAUTION (one at a time), DANGER (locked; a `.env`, local database or key file makes an item DANGER). "Releasable" total, dry run, age preset of 30 days | The closest prior art for tiering. It does not check merge state |
| **Mopup** (macOS cleaner) | Free-space ring plus "safe to clean"; safe items pre-ticked, the rest marked "Your call" and unticked; everything goes to the Trash | Pre-tick only what is safe; label the rest as the user's decision |

### 2.4 Disk analyzers: what to borrow

- **WizTree** is fast because it reads the NTFS Master File Table directly instead of walking folders. That **requires administrator rights** and only works on local NTFS volumes. It counts hard-linked files once when totalling allocated size [3p]. Not usable here: the app must not ask for elevation.
- **WinDirStat / macOS Storage**: one total, then categories, then items sorted by size. The category is the unit of decision, not the file.
- **npkill**: lists every `node_modules` with its size as results stream in, sorted by size, one key to delete. The lesson is that **streaming results with sizes filling in** feels fast even when the scan is not.

**Sizing a folder quickly on Windows without elevation:**

- Use directory enumeration that returns sizes with the listing (`FindFirstFileExW` with `FindExInfoBasic` and `FIND_FIRST_EX_LARGE_FETCH`, or `NtQueryDirectoryFile`), never one metadata call per file. Enumeration can also return the allocation size. Published benchmarks report this is tens of times faster than per-file attribute calls [3p].
- Walk in parallel, a few directories at a time, and **never follow reparse points** (junctions and symlinks). That avoids double counting and avoids walking into a shared store.
- **Measured here [local]:** a single-threaded .NET enumeration sized all 118 folders (1.54 million files, 30.4 GB) in **38.8 s**, about 39,000 files per second, with the file cache partly warm. Individual large worktrees took 1–5 s each. A parallel Rust walker should do better; cold-cache numbers will be worse. Treat a full scan as "under a minute for this machine", not instant.

**Why reported sizes can mislead:**

| Cause | Effect | Handling |
|---|---|---|
| **Hard links** (pnpm's default store; some package managers' caches) | The same bytes appear in every worktree's `node_modules`. Deleting one worktree frees almost nothing until the last link goes | The link count is not returned by enumeration; reading it means opening each file. Detect cheaply instead: if `node_modules/.pnpm` exists, or a sample of ~50 files shows link counts above 1, label the size "shared with other projects; frees less than shown" |
| **Junctions / symlinks** (pnpm `virtualStoreType: global`) | The folder looks huge to a naive walker but holds only links | Never follow reparse points. Size is near zero, correctly |
| **Block cloning** (Dev Drive / ReFS) | Copies share blocks. One report: three worktrees showed 68 GB apparent, 3.76 GB real [3p, single anecdote] | Detect the filesystem; on ReFS say "estimate" |
| **Logical vs allocated size** | Many tiny files round up to 4 KB clusters; compressed or sparse files round down | Sum allocation sizes where the enumeration provides them; otherwise say "about" |
| **Recycle Bin** | Deleted-to-bin files still occupy the disk | See §3.5 |

Here [local]: a 900-file sample across the three T3 worktrees that have a root `node_modules` found **no hard links and no junctions** (npm with `package-lock.json`). So on this machine today, the sizes shown would be the sizes freed. That is a small sample and does not cover nested workspaces.

---

## 3. Safety model

### 3.1 Principles

1. **Two separate questions.** *Loss*: what would be destroyed, exactly? *In use*: is anyone, human or agent, still working here? "Safe" requires both answers to be "nothing" and "no", each backed by a check that is listed on screen.
2. **Prove, don't guess.** Every item carries the checks it passed as plain-language reasons. If any check errors out, times out or can't run, the item is **not** safe. Unknown never rounds up.
3. **Never `--force`.** Not once, not twice, not as a hidden option. If git refuses, the app shows git's reason and stops.
4. **Worktree removal and branch deletion are separate decisions** with separate proofs. Removing a clean worktree that is on a branch destroys no commits.
5. **Deleting is always a click, never a schedule.** No auto-cleanup, no "clean on startup" ([FEATURES §1.10](../FEATURES.md)).
6. **Re-verify at the moment of deletion.** A scan result is a snapshot. Agents may have written since. Every check is re-run for each item immediately before it is removed, and an item that no longer passes is skipped and reported.
7. **Respect ownership.** A tool that manages and can restore its own worktrees (Codex) is deferred to. A lock is always respected, even if it looks stale.

### 3.2 Worktree states and how each is detected

All reads follow the project's background-read rules (`--no-optional-locks`, `-c gc.auto=0`, `-c core.fsmonitor=false`, and so on).

| Signal | Detection (read-only) | Meaning |
|---|---|---|
| Main worktree | First entry of `git worktree list`; `.git` is a directory | **Never offered** |
| Registered vs leftover | Folder has a `.git` *file* whose `gitdir:` path exists **and** whose `gitdir` file points back at this folder | Round trip passes = registered. `.git` missing or pointing nowhere = leftover folder |
| Prunable | `prunable` in the porcelain listing | Registration without a folder |
| Locked | `locked` in the porcelain listing (with reason) | Owner says hands off |
| Operation in progress | `rebase-merge/`, `rebase-apply/`, `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `BISECT_LOG` or `index.lock` in the worktree's admin dir | Someone is mid-operation |
| Tracked changes | `git status --porcelain=v2 -z` has `1`, `2` or `u` records | Uncommitted edits or conflicts |
| Untracked files | Same command with `--untracked-files=all`, `?` records | Files git has never stored |
| Ignored files | Same command with `--ignored=traditional`, `!` records (whole directories are reported once) | Files git will delete silently on removal |
| Submodules | `.gitmodules` present and a `modules/` dir in the admin dir | Their state must be checked separately; git needs `--force` to remove |
| HEAD kind | `branch` or `detached` in the listing | Detached is normal for Codex |
| Commits only here | Detached: `git rev-list --count HEAD --not --branches --remotes --tags` | Non-zero = removal orphans commits |
| Integrated into base | §2.2 proofs against the default branch (local, and `origin/<default>` if present) | Work is finished |
| Last activity | Newest of: newest file modification time seen during the size walk (outside known cache dirs), and the modification times of the admin dir's `HEAD`, `index` and `logs/HEAD` | Quiet period |
| In use | Any of: locked; the app's own "Changing" signal; an agent session registered for this path (opt-in session files, [FEATURES §1.9](../FEATURES.md)); a process whose current directory or open files are inside (Windows Restart Manager, best effort) | Someone is here |
| Reparse points | Reparse attribute seen during the size walk | Needs link-only removal |
| Owning tool | Path signatures (doc 02 §1.9) | Deference rules |

**Classifying ignored files.** This is the check every existing tool skips, and where "safe" cleanups lose a `.env`.

| Class | Rule | Treatment |
|---|---|---|
| **Regenerable** | Path is inside a directory on the bundled list (`node_modules`, `.pnpm-store`, `dist`, `build`, `out`, `target`, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.cache`, `.parcel-cache`, `.vite`, `coverage`, `test-results`, `playwright-report`, `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.venv`, `venv`, `.gradle`, `obj`, `bin` only next to a project file, `vendor` only next to `composer.json`, …), with a user-editable override list | Not a loss. Counted as reclaimable space |
| **Copy of the original** | The file also exists at the same relative path in the main checkout **with identical content** (hash both in memory; store nothing). This is what `.worktreeinclude` produces | Not a loss |
| **Only here** | Every other ignored file: a `.env` that differs from the main checkout's, a local database, a key file, logs, anything unrecognized | **A loss.** Blocks the Finished tier. Listed by name |

Unknown defaults to "only here". The list of regenerable names ships as data, like the tool-signature table.

### 3.3 Worktree tiers

| Tier | A worktree lands here when… | What removal destroys | UI |
|---|---|---|---|
| **Finished** (safe) | **All** of: registered linked worktree (round trip passes) · not locked · no operation in progress · no tracked changes · no untracked files · no "only here" ignored files · no initialised submodules · on a branch that is integrated into the base (§3.4 proof P1–P3), **or** detached with zero commits only here · quiet for at least 24 h · no in-use signal · not Codex-managed | Regenerable folders and a checkout that git can recreate. **Nothing else.** | Pre-selected. Included in the one-click button |
| **Idle** (lossless, but unfinished) | Same as Finished, except the branch is **not** integrated, and it has been quiet for at least 14 days | Regenerable folders and the checkout. **The branch and every commit are kept.** The agent thread that used it loses its folder | Shown in the review list, unticked. One tick selects the group |
| **Review: has work only here** | Any of: tracked changes · untracked files · "only here" ignored files · detached with commits only here · initialised submodules | Exactly what is listed per item: file names and counts, commit count | Unticked. Each item is ticked individually. See §3.6 for what is offered |
| **Review: Codex-managed** | Under `$CODEX_HOME/worktrees`, registered | Codex keeps its own snapshot only when Codex deletes it | Not removable in bulk. Shows "Managed by Codex" and **Open in Codex** |
| **Kept** (never offered) | Main worktree · bare repo · locked · operation in progress · any in-use signal · quiet for less than 24 h · any check failed or could not run | — | Hidden behind "N kept" with the reason per item. No delete control exists for these |
| **Leftover folder** | Under a known tool root, no valid `.git` round trip | The folder's contents. git knows nothing about it, so there is no git safety net | **Finished** if empty or containing only regenerable paths and quiet for 24 h; otherwise Review, with its contents listed |
| **Stale registration** | `prunable`, not locked | A bookkeeping entry. No files | Finished. Fixed with `git worktree prune`, scoped to verified entries (§4.8) |

Notes on the thresholds:
- **24 h quiet for Finished** exists because of #88255: "clean and merged" also describes an active read-only session. A day of silence plus no lock plus no session is the proposed bar. It is a default, not a law; see Open questions.
- **14 days for Idle** mirrors GitHub Desktop's 14-day "recently checked out" guard.
- A worktree whose only problem is "quiet for less than 24 h" is Kept today and becomes Finished tomorrow without any action. The page can say so ("3 more become available tomorrow") only in the Kept disclosure, not in the default view.

### 3.4 Branch tiers

A branch is considered only when it is **not checked out in any worktree** (or its worktree is being removed in the same action).

**Proofs that a branch is integrated into the base** (default branch; both the local ref and `origin/<default>` are tried, and either passing is enough):

| Proof | Test | Confidence | Shown as |
|---|---|---|---|
| **P1 Ancestry** | `git merge-base --is-ancestor <tip> <base>` | Exact | "Merged into main" |
| **P2 Merged pull request** | `gh` reports a merged PR for this branch whose head commit equals the local tip | Exact for that commit; needs `gh` and network; runs only during a scan the user started | "Pull request #123 merged" |
| **P3 Same changes are in main** | Read-only patch-id match of the branch's total diff, or "merging adds nothing" (§2.2) | High, content-based. The original commits are not in main; their *changes* are | "Squash-merged: the same changes are in main" |
| (hint only) Upstream gone | `[gone]` from `for-each-ref` | **Not a proof** | "Its remote branch was deleted" |

| Tier | Rule | What deletion destroys | UI |
|---|---|---|---|
| **Finished** | P1, P2 or P3 passes · not a protected name · not checked out anywhere · no open pull request (when `gh` is available) | P1: nothing; the commits stay reachable from main forever. P2/P3: the branch name and the original un-squashed commits (kept by git for roughly two weeks, §3.5) | Pre-selected only as the companion of a Finished worktree. Standalone branch cleanup is a separate, unticked group |
| **Review: backed up on the remote** | No proof, but the tip equals its existing upstream's tip (fully pushed) | The local name only. The remote still has everything | Unticked. "Not merged. A full copy is on origin." |
| **Review: remote branch deleted** | No proof, upstream gone | Possibly real work. Shows the commit count and files that differ from main | Unticked, individually confirmed |
| **Kept** | Commits that exist on no remote and are not integrated ("N commits exist only on this computer") · protected name · checked out in a worktree that stays · open pull request | — | No delete control |

**Protected names (defaults, user-editable):** the repo's default branch, `main`, `master`, `develop`, `dev`, `development`, `trunk`, `devel`, `release`, `release/*`, `gh-pages`, `HEAD`, and **`archive/*`**. The last one is specific to this user: 48 `archive/*` branches exist here and are deliberate (doc 02 §2). A per-branch "Always keep" toggle (like `gh poi lock`) covers the rest.

**Why the app cannot simply call `git branch -d`:** `-d` tests against the branch's upstream or the current HEAD, not main, and it refuses every squash-merged branch. After the app's own proof passes, the delete step re-reads the tip, confirms it still equals the verified SHA, and then deletes. `git update-ref -d refs/heads/<name> <verified-sha>` makes that compare-and-delete atomic; `git branch -D` also cleans the branch's config section. Which to use is a small spike.

**Never delete remote branches** in this feature. That is a push, a different class of action, and out of scope.

### 3.5 Recoverability

| What was removed | Can it come back? | How |
|---|---|---|
| Tracked files of a clean worktree | **Yes, always** | They are commits. "Restore" re-creates the worktree at the same path and branch (`git worktree add`) |
| `node_modules`, build output, caches | Yes, by re-running install/build | Not automatic. The restore copy says so |
| A branch proven by ancestry (P1) | **Yes, indefinitely** | The commit is part of main. The app recorded name and SHA; "Restore branch" re-creates the ref |
| A squash-merged branch (P2/P3) | Its *changes* are in main permanently. Its original commits: **for a limited time** | Once no ref points at them, git may delete them in a later garbage collection (by default not before about two weeks). The app never runs gc. "Restore branch" works while the commit still exists and says clearly when it no longer does |
| Untracked or "only here" ignored files | **Only from the Recycle Bin** | These go to the Recycle Bin (below) |
| Uncommitted edits to tracked files | **No** (unless recycled) | This is why such worktrees are never in the Finished tier |
| A Codex worktree removed by this app | Not by Codex's snapshot restore | Codex only snapshots what Codex deletes. Hence the deference rule |

**The app's cleanup log.** Every removal writes one row to the app's own SQLite database, never into the repo: time, repo, worktree path, branch name, tip SHA, upstream name, the proofs that passed, and the size freed. It stores hashes and names only, never file contents, consistent with the project rule. This log powers a "Recently cleaned" list with **Restore** for 30 days.

**Recycle Bin or permanent?** The project already sends discarded changes to the Recycle Bin ([FEATURES §4](../FEATURES.md)). Cleanup is different, because the goal is free space and the Recycle Bin **does not free space until it is emptied**. It is also slow for hundreds of thousands of small files, and Windows silently deletes permanently anything larger than the bin's size limit. Proposed split:

| Content | Destination | Why |
|---|---|---|
| Regenerable folders and tracked files (the bulk) | **Permanently deleted** | Recoverable from git or a reinstall. Recycling them would defeat the purpose and take minutes |
| Untracked and "only here" files in a Review item the user chose to remove | **Recycle Bin** | Small, irreplaceable. Recycling them is fast and gives a real undo |

The confirmation states both numbers: how much is freed now and how much sits in the Recycle Bin.

**An undo window for the bulk delete is not honest.** Gigabytes can't be un-deleted. The design offers *Restore* (re-create the checkout and branch) rather than *Undo*, and words it that way.

### 3.6 What the app must show before deleting

For every selected item, visible without leaving the page:

1. **What it is:** repo · branch · tool. Never a hex folder name as the title.
2. **Why it is in this tier:** the checks that passed, as short reasons. For example: "Merged into main · no uncommitted changes · untouched for 12 days".
3. **What is removed:** size, split into "dependencies and build output" and "checked-out files".
4. **What is lost:** for Finished and Idle items this line reads "Nothing. Every commit stays in git." For Review items it lists file names (first few, then "and N more", expandable) and commit counts.
5. **What is kept:** "The branch `t3/fix-auth` is kept" or "The branch is deleted too (merged into main)".

For Review items with work only here, the primary offer is **not delete**. In order:
1. **Open in <tool>** / **Show changes** (hand back to the agent or review it here).
2. **Remove dependencies only** (keeps all work, frees most of the space).
3. **Remove anyway…** (individual confirmation; unique files go to the Recycle Bin).

### 3.7 Never touch

- The main worktree of any repo, and any repo's `.git` directory contents beyond the specific documented commands.
- Locked worktrees. The app never runs `git worktree unlock`. If a lock looks stale it says "Locked by Claude (session ended?)" and offers **Open in Claude**.
- Worktrees with an operation in progress or any in-use signal.
- Unmerged, unpushed commits. No bulk action can remove them.
- Lock files, the object database (`git gc`, `git prune`, `repack`), global or repo config.
- Remote branches.
- Tool state outside worktrees: `~/.t3/userdata`, `~/.claude/projects`, `~/.codex/sessions` and similar.
- Anything reached through a junction or symlink. Links are removed as links; their targets are never entered.
- Paths outside a registered worktree or a known tool worktree root. The delete routine refuses any path that fails this containment check.

---

## 4. Design

### 4.1 Fit with the product

Against the test in [FEATURES §6](../FEATURES.md): cleanup is step five of the human loop in doc 02 ("agent finishes → see → read → accept → **clean up**"). It does not launch agents, needs no model call, and hands back to the owning tool wherever that tool can do the job better. It is a destination page, but one visited occasionally, like Settings.

Against [CONCERNS §1](../CONCERNS.md): **it adds zero always-visible chrome.** Entry points are tier 3 (palette, menus) plus one conditional indicator that appears only when there is something worth doing.

### 4.2 Where it lives and how you get there

| Entry point | Tier | Behaviour |
|---|---|---|
| Command palette | 3 | "Free up space" (aliases: cleanup, clean up, disk, storage, worktrees, prune) |
| Settings | 3 | A "Storage" row that opens the page |
| Worktree switcher footer | 2 | When the current repo has Finished items: one quiet line, "6 finished worktrees · 4.2 GB · Clean up". It appears only inside the opened switcher |
| Rail indicator | conditional | A small disk glyph above Settings on the icon rail. **Hidden by default.** It appears only when the drive is low (below 10% or 20 GB free) **and** the last scan found at least 1 GB of Finished items. Tooltip: "31 GB free. 8.4 GB can be cleaned up safely." No number on the glyph, no animation |
| Low-disk nudge | conditional | One dismissible banner at the top of the app, at most once per week, when the drive falls below 5% or 10 GB free. Opt-out in Settings |
| Per-worktree | 2 | The worktree row menu gets "Remove worktree…", which opens the same confirmation for that one item |

The page is its own full view, like Settings, not a tab of a repo. It is cross-repo by nature.

Naming: **"Free up space"** as the page title and palette command. It says what the user gets. "Cleanup" survives as a search alias. In line with [FEATURES §1.1](../FEATURES.md), the page avoids the word "worktree" in primary copy and says "agent workspaces", with the tool and branch named per item. The mockup should test whether "workspace" or "worktree" reads better to this user, who knows the term.

### 4.3 Default view

One focal point: the number. One primary action. Everything else is behind a disclosure.

```
┌────────────────────────────────────────────────────────────────────────────┐
│  ←  Free up space                                                          │
│                                                                            │
│                                                                            │
│                              8.4 GB                                        │
│                     can be cleaned up safely                               │
│                                                                            │
│         23 finished agent workspaces · every commit stays in git           │
│                                                                            │
│                       [  Clean up 8.4 GB  ]                                │
│                                                                            │
│                         Review what's included ▾                           │
│                                                                            │
│  ────────────────────────────────────────────────────────────────────────  │
│   C:  ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▒▒░   31.6 GB free of 931 GB │
│                                                                            │
│   More you could free                                                      │
│   Dependencies and build output in workspaces you're keeping    9.1 GB  ›  │
│   Idle workspaces (unmerged, untouched 14+ days)                3.2 GB  ›  │
│   Workspaces with unsaved work                                 12.6 GB  ›  │
└────────────────────────────────────────────────────────────────────────────┘
```

Tier-1 chrome on this screen: back, title, hero number, caption, button, disclosure link, disk bar, three "more" rows = **10 elements**, under the ≤ 12 target. The three "more" rows are plain text rows, not cards or buttons. The disk bar's lighter segment (▒) is the part the primary button would free.

All figures in these wireframes are illustrative.

**Copy for the hero caption, by state:**

| State | Hero | Caption | Button |
|---|---|---|---|
| Finished items exist | `8.4 GB` | "can be cleaned up safely" / "23 finished agent workspaces · every commit stays in git" | `Clean up 8.4 GB` |
| Nothing safe, other tiers exist | `0 GB` | "Nothing can be cleaned up automatically right now." / "12.3 GB needs your decision. See below." | none (the "more" rows become the focus) |
| Nothing at all | (check mark) | "Nothing to clean up." / "Agent workspaces are using 1.2 GB across 4 repos." | none |
| Sizes may be overstated | `about 8.4 GB` | adds "Some dependencies are shared between projects, so less may be freed." | `Clean up about 8.4 GB` |

**"Not managed here"** (one muted line at the very bottom, collapsed, only when it is large): "Agent apps also store 31 GB of chat history and app data. That is managed in each app. T3 Code 11.5 GB · Codex 10.4 GB · Claude 6.1 GB". Each name opens the tool. This answers "why is your number smaller than my disk analyzer's" without offering to delete anything. Sizing those folders is optional and can be a later version.

### 4.4 Scanning and progress

The scan has two speeds. Git state (which worktrees exist, clean or dirty, merged or not) takes a few seconds for 118 folders. Sizes take up to a minute.

- The page opens instantly from the **last scan's cached result**, with "Checked 2 hours ago · Check again" as a small text link under the disk bar. Sizes are cached in the app database per folder and reused until the folder changes.
- A fresh scan streams: the number counts up as sizes arrive. The button is disabled until the scan finishes, because the safe set is not known until then.
- The scan never blocks the rest of the app and can be cancelled by leaving the page. It obeys the global cap on concurrent git processes and yields to the visible repo.

```
│                              5.1 GB                                        │
│                     found so far · still checking                          │
│                                                                            │
│              ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░░░░   61 of 118 workspaces              │
│                                                                            │
│                       [  Clean up  ]   (disabled)                          │
```

Copy: "found so far · still checking" → "can be cleaned up safely". If a folder can't be read: "2 workspaces couldn't be checked and were left alone." (expandable).

The scan runs only when the page is opened or "Check again" is clicked, plus one low-priority size refresh at most daily to drive the conditional indicator. That background refresh is read-only and is an open question (§ Open questions), since it adds disk activity on a machine that is already struggling.

### 4.5 The review list

"Review what's included ▾" expands the list in place. Grouped by tool, because that is how the user thinks about it ("T3 holds 50 GB"). Sorted by size within a group. One line per item, one reason line under it. No badges, no pills: typography carries the hierarchy.

```
│  Review what's included ▴                         Finished · 23 · 8.4 GB   │
│                                                                            │
│  T3 Code · 19 · 7.1 GB                                                     │
│  ☑  web-app · t3/fix-login-redirect                              2.3 GB    │
│      Merged into main 12 days ago · no uncommitted changes ·               │
│      mostly node_modules                                                   │
│  ☑  web-app · t3/add-export-csv                                  1.9 GB    │
│      Squash-merged (pull request #412) · no uncommitted changes            │
│  ☑  web-app · leftover folder                                    0.3 GB    │
│      Left behind by a removed workspace · contains only test output        │
│  ☑  api-server · t3/retry-queue                                  0.4 GB    │
│      Merged into main 3 days ago · no uncommitted changes                  │
│  … 15 more                                                                 │
│                                                                            │
│  Claude · 3 · 1.2 GB                                                       │
│  ☑  docs-site · claude/fix-nav-a41f                              1.0 GB    │
│      Merged into main 6 days ago · no uncommitted changes                  │
│  …                                                                         │
│                                                                            │
│  Codex · 1 · 0.1 GB                                                        │
│  ☑  api-server · leftover folder                                 0.1 GB    │
│      Left behind by a removed workspace · empty                            │
```

- Unticking an item updates the hero number and button immediately.
- Clicking a row (not the checkbox) expands the detail in place (§4.6).
- Hover or selection reveals tier-2 actions on the right: **Show in Explorer**, **Open in T3 Code**, **Always keep**.
- "Always keep" moves the item to Kept permanently (stored in the app database).

**Reason-line vocabulary** (the mockup should use these exact strings):

| Fact | String |
|---|---|
| Ancestry proof | "Merged into main 12 days ago" |
| PR proof | "Squash-merged (pull request #412)" |
| Content proof | "Squash-merged: the same changes are in main" |
| Detached, nothing unique | "No branch · no commits of its own" |
| Clean | "no uncommitted changes" |
| Quiet | "untouched for 12 days" |
| Size hint | "mostly node_modules" / "mostly build output" / "mostly test output" |
| Leftover | "Left behind by a removed workspace · empty" / "· contains only test output" |
| Stale registration | "Folder is already gone · only git's record remains" |
| Idle | "Not merged · branch is kept · untouched for 21 days" |
| Unsaved | "3 uncommitted files" / "2 files git doesn't track" / "1 file only here: .env" / "4 commits that exist nowhere else" |
| Kept: locked | "Locked by Claude while a session runs" |
| Kept: in use | "In use right now" / "Changed 2 hours ago" |
| Kept: busy | "A rebase is in progress" |
| Kept: main | "Your main checkout" |
| Kept: unknown | "Couldn't be checked, so it was left alone" |
| Codex | "Managed by Codex · it keeps your 15 most recent and can restore the rest" |

### 4.6 Item detail (expanded row)

```
│  ☑  web-app · t3/fix-login-redirect                              2.3 GB  ▴ │
│                                                                            │
│      Will be removed                                                       │
│        Dependencies and build output          2.2 GB   node_modules, dist  │
│        Checked-out files                      0.1 GB   all stored in git   │
│        The branch t3/fix-login-redirect                merged into main    │
│                                                                            │
│      You lose                                                              │
│        Nothing. Every commit stays in git.                                 │
│                                                                            │
│      Checked just now                                                      │
│        ✓ Merged into main (a1b2c3d, 12 days ago)                           │
│        ✓ No uncommitted or untracked files                                 │
│        ✓ No files that exist only here                                     │
│        ✓ Not locked, nothing running, untouched for 12 days                │
│                                                                            │
│      C:\Users\…\.t3\worktrees\web-app\t3-9f2c11aa-…                        │
│      Show in Explorer · Open in T3 Code · Always keep                      │
```

For a Review item the middle block changes:

```
│      You lose                                                              │
│        3 uncommitted files       src/auth/login.ts, src/auth/session.ts +1 │
│        1 file only here          .env  (differs from your main checkout)   │
│        These would go to the Recycle Bin.                                  │
│                                                                            │
│      [ Show changes ]   [ Open in T3 Code ]                                │
│      Remove dependencies only (2.2 GB, keeps your work)                    │
│      Remove anyway…                                                        │
```

### 4.7 The secondary rows ("More you could free")

Each row opens the same list UI, filtered to that tier. They are separate so that the default screen never mixes safe and unsafe items.

**Dependencies and build output in workspaces you're keeping.** The middle path, and likely the most valuable action for this user: 17.7 GB of the 30.4 GB here is dependencies and build output [local].

- Removes only directories on the regenerable list. The checkout, uncommitted edits, untracked files, `.env`, the branch and the agent thread all stay.
- Eligibility: not locked, no in-use signal, **quiet for at least 3 days** (a running dev server would break). Git state does not matter, so this works on dirty worktrees, which are 43% of them here.
- It also applies to the **main checkouts** of dormant repos (quiet 30+ days) as a later extension. That is a general `node_modules` cleaner and may be beyond this feature's scope; flagged as an open question.
- Nothing is pre-selected. A "Select all untouched for 7+ days" link is the bulk affordance.
- Reason line: "Untouched for 9 days · node_modules 1.1 GB, .next 4.8 GB". Detail: "The agent will need to reinstall dependencies (for example `npm install`) before it can run this project again."

**Idle workspaces.** Lossless but unfinished (§3.3). Copy at the top of the list: "These aren't merged yet. Removing a workspace deletes its folder only. **The branch and all commits are kept**, and you can open the branch again any time." Unticked; "Select all" is available.

**Workspaces with unsaved work.** Never bulk-selectable. Each row leads with **Show changes** and **Open in <tool>**. This list doubles as a useful "work you forgot about" view.

**Branches.** Not on the default page at all, because branches free no meaningful space. When a Finished worktree is removed, its branch goes with it if the branch itself is Finished (stated in the confirmation). Standalone branch tidying is a fourth row, shown only when there are any: "Finished branches with no workspace · 31 ›", with a count instead of a size. Same list UI; reasons from §3.4.

**Kept.** A muted link under the list: "41 kept ›". Opens a read-only list with one reason per item. There is no delete control anywhere in it. Its purpose is trust: the user can see that the app noticed these and deliberately left them.

**Discovery scope.** The scan covers (a) every worktree registered in every known repo, and (b) every folder directly inside known tool worktree roots (`~/.t3/worktrees/*/*`, `$CODEX_HOME/worktrees/*/*`, `<repo>/.claude/worktrees/*`, `~/.cursor/worktrees/*/*`, user-added roots), so leftover folders are found. Folders under (b) whose repo is not one of the user's known repos are shown as "from a repo you haven't added" and are Review at most.

### 4.8 Confirmation and execution

One confirmation for the primary action. It restates the number and the loss line, and names the irreversible part plainly.

```
┌──────────────────────────────────────────────────────────────┐
│  Clean up 8.4 GB?                                            │
│                                                              │
│  23 finished agent workspaces will be removed, along with    │
│  19 branches that are already merged into main.              │
│                                                              │
│  You lose nothing: every commit stays in git. Dependencies   │
│  and build output are deleted permanently and can be         │
│  reinstalled.                                                │
│                                                              │
│  Each one is checked again right before it's removed.        │
│  Anything that changed since the scan is skipped.            │
│                                                              │
│                          [ Cancel ]   [ Clean up 8.4 GB ]    │
└──────────────────────────────────────────────────────────────┘
```

Variants:

| Action | Title | Body (key sentences) | Button |
|---|---|---|---|
| Dependencies only | "Remove 9.1 GB of dependencies and build output?" | "From 14 workspaces you're keeping. Your files, changes and branches aren't touched. Agents will need to reinstall dependencies before running these projects." | `Remove 9.1 GB` |
| Idle | "Remove 6 idle workspaces (3.2 GB)?" | "These aren't merged. Their folders are removed. **All 6 branches and their commits are kept.**" | `Remove 6 workspaces` |
| One Review item | "Remove web-app · t3/draft-payments?" | "This permanently removes work that exists only here: **3 uncommitted files, 1 file git doesn't track (.env)**. They go to the Recycle Bin. The 2.2 GB of dependencies is deleted permanently. The branch is kept." | `Remove workspace` (not the default button; Cancel is) |
| Review item with unique commits | same title | adds "**4 commits exist only in this workspace.** Removing it makes them unrecoverable after git's next cleanup." and requires ticking "I understand these commits will be lost" | `Remove workspace` |
| Branches only | "Delete 31 finished branches?" | "All are merged into main, so no work is lost. You can restore them from Recently cleaned." | `Delete 31 branches` |

**Execution order per item** (each step stops the item on failure and reports it; nothing is forced):

1. **Re-verify** every tier check now. If anything differs from the scan, skip: "Skipped: changed since the scan."
2. **Check for open files** inside the folder (Restart Manager). If any: skip with "In use by node.exe." This prevents half-deleted folders.
3. **Remove links as links.** Walk the folder; unlink every junction and symlink without entering it.
4. **Delete regenerable directories** directly, permanently, never following reparse points, with long-path support.
5. **Recycle** any unique files (Review items only).
6. **`git worktree remove <path>`** with no `--force`. git re-checks cleanliness as an independent second guard and removes the registration. If git refuses, show its message verbatim.
7. **Delete the branch** if selected and its proof still holds, by verified SHA (§3.4).
8. **Log** the row for Restore.

For "dependencies only", steps 1–4 and 8 apply. For leftover folders, steps 1–5 and 8 (there is no registration). For stale registrations: `git worktree prune` only after confirming that every prunable entry in that repo is one the user selected; otherwise that repo's entries are left for a later version, since prune has no per-entry form.

Writes follow the existing rules: only after the click, lock check first, three polite retries, never deleting lock files, at most one git write per repo at a time.

**Progress and result:**

```
│                         Cleaning up…  14 of 23                             │
│              ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░░   5.2 GB freed            [ Stop ]  │
```

"Stop" finishes the current item and stops. Nothing is left half-removed by design.

```
│                              8.1 GB freed                                  │
│                  21 workspaces and 18 branches removed                     │
│                                                                            │
│       2 were skipped because they changed during cleanup.   Show ›         │
│                                                                            │
│       39.7 GB free on C:                Recently cleaned ›                 │
```

**Recently cleaned** (reached from the result and from a link at the bottom of the page): a list of the last 30 days. Each row: "web-app · t3/fix-login-redirect · removed 2 days ago · 2.3 GB" with **Restore**. Restore copy: "Restore this workspace? The folder and branch are re-created at commit a1b2c3d. Dependencies are not restored; the agent will need to reinstall them." If the commit is gone: "This can't be restored. Its changes are in main (squash-merged), but git has since discarded the original commits."

### 4.9 Thresholds (proposed defaults)

| Setting | Default | Why | Editable |
|---|---|---|---|
| Quiet period for Finished | 24 hours | Guards against active read-only sessions (#88255) | Settings: 1 h / 24 h / 3 d / 7 d |
| Quiet period for "dependencies only" | 3 days | A reinstall costs minutes; don't break something used this week | Settings |
| Idle (unmerged) | 14 days | GitHub Desktop precedent | Settings |
| Low-disk indicator | < 10% or < 20 GB free, and ≥ 1 GB Finished | Appears only when both useful and needed | Off switch |
| Low-disk banner | < 5% or < 10 GB free; at most weekly | The user's screen freezes at a full disk; this is the one justified interruption | Off switch |
| Restore history | 30 days | Matches the tools' own 30-day windows | — |

On this machine today, 88 of 118 folders (24.6 GB) were modified within the last 7 days [local, by top-level folder timestamp, a rough signal]. A 7-day quiet period would make the Finished tier nearly empty exactly when the user needs it; that is the argument for 24 hours. The "dependencies only" action is what reaches the recently used bulk.

### 4.10 Deference to the owning tool

| Tool | Stance | Reason |
|---|---|---|
| **T3 Code** | The app cleans up. Primary target | No automatic cleanup; bulk cleanup rejected upstream. What a T3 thread does when its worktree disappears is **[unverified]** and must be tested before shipping |
| **Claude (CLI and Desktop)** | The app cleans up Finished items; never touches locked ones | Claude's docs describe a clean recovery: a session whose worktree was removed continues in the launch directory and is told the worktree is gone [doc]. Desktop's pool registry (`git-worktrees.json`, `leasedBy`) could later serve as an extra in-use signal [3p, unverified on Windows] |
| **Codex** | Defer. Registered Codex worktrees are shown, not bulk-removed. Leftover folders with no registration are fair game | Codex has snapshot and restore; removing its worktree behind its back forfeits that. Copy: "Codex keeps your 15 most recent workspaces and removes older ones itself. To remove one now, archive its chat in Codex." + **Open in Codex** |
| **Cursor** | Defer, same as Codex (count cap of 25) | Own cleanup exists |
| **Manual / unknown** | Review at most, never Finished by default | No owner to recover from; a hand-made sibling worktree is probably deliberate |

### 4.11 What is v1, v1.1 and later

FEATURES.md currently places the cleanup assistant in **v1.1**. Given that a full disk is causing freezes today, the user may want part of it earlier; that is their call (Open questions).

| Scope | Contents |
|---|---|
| **Step 1 (smallest useful; candidate to pull forward)** | Scan and cached sizes · the page with hero number and review list · Finished tier for registered worktrees (ancestry proof only) and leftover folders · the full removal sequence of §4.8 · cleanup log · palette entry |
| **Step 2 (rest of v1.1)** | "Dependencies and build output" action · Idle tier · squash detection P3 (read-only patch-id) · branch-only tidying · Recently cleaned / Restore · Kept list with reasons · stale-registration prune · conditional rail indicator |
| **v1.2** | P2 via `gh` (with the PR status feature) · in-use detection from agent session files (opt-in) · low-disk banner · "Not managed here" sizes · Codex/Cursor deep hand-off |
| **Later** | Dormant main checkouts' dependencies · Dev Drive / shared-store guidance ("these 14 workspaces would share dependencies with pnpm") · "Create a branch to keep these commits" for detached worktrees |
| **Out** | Auto-cleanup or scheduled cleanup · `--force` in any form · `git gc` / repack · deleting remote branches · deleting agent transcripts or app data · unlocking worktrees · elevation to read the MFT |

---

## Recommendations

1. **Treat worktree removal and branch deletion as two features sharing one page.** Space comes from worktrees and can be made lossless. Branch cleanup is tidiness with a stricter proof. Never let a branch proof gate a space reclaim that doesn't need it.
2. **Adopt the three tiers** (Finished / Review / Kept) with the rule that any failed or skipped check demotes the item. Pre-select only Finished.
3. **Classify ignored files.** "Regenerable", "copy of the original" and "only here" is the distinction that prevents the lost-`.env` class of incident, and no existing tool makes it.
4. **Require a quiet period and an in-use check in addition to git state.** Clean and merged is not the same as unused.
5. **Ship "Remove dependencies and build output only" early.** It is safe on dirty worktrees, covers 58% of the bytes measured here, and needs no merge detection at all.
6. **Never pass `--force`.** Do the bulk deletion in the app, junction-safe and after an open-file check, then let `git worktree remove` act as a second guard on the remainder.
7. **Discover from disk, not only from git.** Scan the tools' worktree roots so leftover folders (45 here) are found.
8. **Keep the default screen to one number and one button**, with zero new always-visible chrome elsewhere. Show the rail indicator only when the disk is low and something safe exists.
9. **Permanent delete for regenerable bulk, Recycle Bin for unique files, and an app-side log (names and SHAs only) for Restore.** Say "Restore", not "Undo".
10. **Defer to Codex and Cursor**; be the cleanup that T3 Code lacks.
11. **Add four Phase 0 spikes** before implementation (below).
12. If this direction is accepted, FEATURES §1.8, PROPOSAL §7 and CONCERNS §6 need syncing. This document changed none of them.

**Proposed spikes (all on throwaway repos, never the user's):**

| Spike | Question |
|---|---|
| Junction safety | Does `git worktree remove` (with and without `--force`) on git 2.56 for Windows delete the contents of a junction target? Does unlinking first make it safe? |
| Partial removal | When a file inside the worktree is held open, does git leave the folder and still drop the registration? What does the user see? |
| Squash detection | Accuracy and cost of read-only patch-id vs `merge-tree` on real squash-merged branches here; does the temporary object directory trick work on Windows? |
| Sizing | Cold-cache time for a parallel Rust walk of ~1.5 million files; cost of allocation sizes; accuracy of the cheap hard-link detection |
| Tool reaction | What do T3 Code, Claude Desktop and Codex each show when a thread's worktree was removed externally? |

---

## Open questions / risks

**For the user**

1. **Is a 24-hour quiet period acceptable for one-click cleanup**, or should it be longer (safer, frees less) or shorter?
2. **Should part of this move ahead of v1.1**, given the disk is full now? Step 1 in §4.11 is the smallest useful slice.
3. **Permanent deletion of dependencies and build output**: acceptable, given that the Recycle Bin would not free space? The project's existing rule sends discards to the Recycle Bin.
4. **`archive/*` as a protected namespace by default**: correct reading of how those 48 branches are used?
5. **"Workspace" or "worktree"** in the page copy?
6. **Should the page also offer dependencies cleanup for dormant main checkouts** (not agent worktrees)? It would free more but turns the feature toward a general disk cleaner.
7. **Is a daily low-priority size refresh acceptable** to drive the indicator, or should sizes only ever be computed when the page is opened?
8. **Restore points for squash-merged branches.** Guaranteeing restore beyond git's roughly two-week window needs either a hidden ref in the repo (a write into the repo) or a bundle file in app data (a copy of content). Both conflict with current rules. Is "restorable for about two weeks, changes are in main forever" enough?

**Risks**

- **The junction hazard is unverified on the installed git.** Until the spike is done, any worktree containing a reparse point must be Review, not Finished.
- **False "merged" from content matching.** Patch-id equality can in theory match an unrelated identical diff. P3 therefore shows "the same changes are in main", never "merged", and the restore log exists as a backstop.
- **False "unused".** In-use detection on Windows is best effort. A paused agent session with no process and no recent writes looks idle. The quiet period is the mitigation; the consequence for a Finished item is a missing folder, not lost work.
- **`[gone]` and `origin/<default>` are only as fresh as the last fetch.** The app does not fetch in the background. A stale remote ref makes fewer items Finished (safe direction), never more. The page could offer "Fetch to find more" as an explicit click.
- **`git worktree prune` is all-or-nothing per repo.** It can remove registrations the user did not review. Scope it carefully or defer it.
- **Submodules.** Worktrees with initialised submodules need `--force` in git and are Review-only here. 30 submodule entries exist on this machine, so some space will stay out of reach in early versions.
- **Tool reactions are unknown.** T3 Code might show errors, recreate the folder, or lose a thread when its worktree vanishes. Needs the spike.
- **Sizes are estimates** wherever hard links, block cloning or compression are involved. The page must say "about" rather than promise a number.
- **Scan cost on a machine that is already out of disk and freezing.** Walking 1.5 million files is real I/O. Cache aggressively and never scan uninvited beyond the agreed refresh.
- **Convention churn.** Tool worktree roots, retention defaults and pool behaviour changed several times in 2026. They belong in the data-driven signature table.
- **Measurements here are a snapshot.** 27 GB of T3 worktrees today against the user's recollection of about 50 GB: the difference may be earlier manual cleanup, allocated-versus-logical size, or the 11.5 GB of T3 app data. Not resolved.

**Not verified in this research**

- git's exact behaviour when folder deletion fails mid-removal (inferred from reports, not read from source).
- Conductor's on-disk behaviour on archive; Cursor's treatment of uncommitted changes during its automatic cleanup; a forum claim of a Cursor size cap (50 GB) that the official docs do not mention.
- Claude Code's `cleanupPeriodDays` default of 30 (third-party summary; the official worktrees page links to the setting without stating the value).
- Whether Bun's installer hard-links from its cache on Windows (the 900-file sample here found none, but those projects use npm).
- Several GitHub issue details came from a single fetch of the issue page and were not cross-checked. `claudeissues.com` mirrors could not be fetched; the GitHub originals were used where possible.

---

## Sources

Claude Code / Anthropic
- Worktrees (cleanup, sweep, locks, Windows link handling): https://code.claude.com/docs/en/worktrees.md
- Desktop app (archive, 30-day removal, auto-archive): https://code.claude.com/docs/en/desktop.md
- Stale worktrees never cleaned up: https://github.com/anthropics/claude-code/issues/26725
- Windows junction targets destroyed, 130 GB: https://github.com/anthropics/claude-code/issues/84162
- Automatic cleanup deletes worktrees in use: https://github.com/anthropics/claude-code/issues/88255
- Desktop pooled worktrees never reclaimed: https://github.com/anthropics/claude-code/issues/91246
- Related mirrors found by search (not fetched): https://claudeissues.com/issue/63087-agent-worktrees-are-never-cleaned-up-silently-consuming-disk-space , https://claudeissues.com/issue/58914-detached-worktrees-from-subagent-isolation-accumulate-silently-with-no-lifecycle , https://claudeissues.com/issue/45737-bug-worktree-cleanup-removes-git-worktrees-entry-but-leaves-claude-worktrees-dir
- The day my AI agent deleted 29 git worktrees: https://mergify.com/blog/the-day-my-ai-agent-deleted-29-git-worktrees

OpenAI Codex
- Worktrees (15 most recent, snapshot and restore): https://learn.chatgpt.com/docs/environments/git-worktrees (redirect from https://developers.openai.com/codex/app/worktrees)
- Lifecycle broken, 202 GB / 100 GB reports: https://github.com/openai/codex/issues/35383

T3 Code
- Bulk delete request: https://github.com/pingdotgg/t3code/issues/684
- Repo-level worktree housekeeping PR (closed unmerged): https://github.com/pingdotgg/t3code/pull/3034

Cursor
- Worktrees (25 per machine, interval, deletes unmanaged worktrees): https://cursor.com/docs/configuration/worktrees
- Windows disk space report, ~140 GB: https://forum.cursor.com/t/windows-request-to-disable-automatic-worktree-creation-critical-disk-space-issue/146189

Git clients and cleanup tools
- GitKraken: https://www.gitkraken.com/blog/every-ai-agent-you-add-leaves-something-behind-to-clean-up , https://www.gitkraken.com/blog/gitkraken-desktop-12-4-see-every-agent-approve-every-change
- GitHub Desktop branch pruner source: https://raw.githubusercontent.com/desktop/desktop/development/app/src/lib/stores/helpers/branch-pruner.ts ; announcement: https://github.blog/changelog/2019-07-02-github-desktop-branch-pruning
- gh poi: https://github.com/seachicken/gh-poi
- gitsweeper detection strategy: https://gitsweeper.readthedocs.io/en/latest/explanation/detection-strategy/
- git-delete-squashed: https://npmjs.com/package/git-delete-squashed ; github-loppers: https://github.com/betaorbust/github-loppers ; git-trim: https://github.com/cpetersen/git-trim/wiki
- Git mailing list, detecting squash-merged branches: https://lore.kernel.ime.usp.br/git/Z08o-O5eiu_ZsYrp@framework/t/
- agent-gc: https://raw.githubusercontent.com/williamjeong2/agent-gc/HEAD/README.md
- Mopup: https://mopup.online/
- Cross-tool cleanup guide (2026-11-16): https://techbytes.app/posts/how-to-clean-up-the-worktrees-claude-code-cursor-and/
- Trail of Bits git-cleanup skill (not fetched): https://trailofbits.com/skills/git-cleanup/

git
- git-worktree reference: https://git-scm.com/docs/git-worktree
- `worktree remove` error wording and untracked-file refusal: https://lore.kernel.org/r/20190813180244.28641-1-szeder.dev@gmail.com

Disk, sizing and sharing dependencies
- pnpm and git worktrees (global virtual store): https://pnpm.io/git-worktrees
- Deduplicating worktrees with hard links, T3 worktree sizes: https://ma.ttias.be/deduplicating-git-worktrees-ext4-jdupes/
- Copy-on-write worktrees (ReFS anecdote): https://engineered.at/articles/copy-on-write-git-worktrees
- WizTree and the MFT: https://windowsforum.com/news/wiztree-fast-ntfs-mft-scans-explained-admin-setup-folder-modes-and-windirstat.447023/ , https://diskanalyzer.com/
- `FindFirstFileEx` large fetch: https://devblogs.microsoft.com/oldnewthing/20131024-00/?p=2843 ; attribute query benchmark: https://www.wholetomato.com/blog/how-to-query-file-attributes-50x-faster-on-windows/
- Recycle Bin size limits: https://devblogs.microsoft.com/oldnewthing/20140701-00/?p=603 , https://www.howtogeek.com/366395/how-to-change-recycle-bin-settings-on-windows-10/

Local evidence (read-only, 2026-11-30): file-metadata enumeration of `~/.t3`, `~/.codex/worktrees`, `~/.claude` top-level folders and `<repo>/.claude/worktrees` under `C:\Programming_Files`; a 900-file link-count sample; `git --version` (2.56.0.windows.4); volume free space. No git command that writes was run, nothing was deleted, and no transcript or credential contents were read.
