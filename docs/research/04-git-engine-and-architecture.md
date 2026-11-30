# 04 - Git engine, repo discovery and multi-repo architecture

Design spike for a simplicity-first, lightweight desktop Git client for reviewing AI-agent-written code across many repos. This file covers the git and data layer behind the shell (Tauri + Svelte is assumed but not required).

- Research date: 2026-11-30. Every version claim has a source in [Sources](#sources). Anything I could not confirm is marked **[unverified]**.
- The benchmark ran on the user's own machine and was strictly read-only. See [section 6](#6-benchmark-spike-on-this-machine-read-only).

---

## TL;DR

| Decision | Recommendation |
|---|---|
| Git engine | **Hybrid.** Use the **git CLI** (system git 2.56) for every write and every network or hook operation, and for `status` of the visible repo. Use **gix (gitoxide 0.91)** in-process for hot reads: history walks, commit and tree reads, tree-to-tree diffs, blob loading and cheap ref or HEAD checks for sidebar badges. Do **not** use libgit2/git2. |
| Discovery | Two-pass streaming walker. Pass 1 stops at the first repo root and found 177 top-level repos in **0.2 s** warm. Pass 2 runs in the background and finds nested repos, submodules and worktrees. Worktrees are enumerated from `.git/worktrees/*` rather than by walking, because Codex puts them outside the parent folder. |
| Refresh | Three tiers. **Hot** (the open repo): watcher plus `git status` with a debounce. **Warm** (sidebar): cheap HEAD, index and ref mtime fingerprints, with a full status only on change. **Cold** (offscreen): checked on focus or on a slow timer. All tiers go through one global job scheduler with a concurrency of about 8. |
| Concurrency safety | Every read uses `--no-optional-locks` and `GIT_OPTIONAL_LOCKS=0`. The client never takes or holds `index.lock`. Writes retry with backoff when they see lock contention. Any in-progress state (rebase, merge, cherry-pick, bisect) puts the repo into a read-only banner state. |
| Biggest numbers | On Windows the floor for spawning `git.exe` is **~23-30 ms per process**. Warm `status` costs **31 ms p50** per repo, and about 75% of that is spawn cost. 500 repos take **20.9 s** sequentially and **3.9 s** at a parallelism of 8. |

---

## 1. Git engine

### 1.1 The three candidates in late 2026

| | git CLI (git 2.56, Git for Windows 2.56.0.windows.4) | libgit2 via git2-rs (git2 0.21.0, libgit2 1.9.7, 2.0.0-rc.1) | gitoxide / gix 0.91.0 |
|---|---|---|---|
| Maturity | Reference implementation | Stable but slow-moving. 1.9.x is mostly security fixes in 2026. 2.0 is at RC. | Pre-1.0 and releases roughly every 2-4 weeks, with breaking minor releases. Several plumbing crates are "production grade" or "stabilization candidates". |
| status | Complete, with fsmonitor and untracked cache | Complete, but no fsmonitor and no untracked cache | index-to-worktree and untracked listing are done. Untracked-cache acceleration and fsmonitor-for-status are **not** done. |
| diff | Complete, including every heuristic and textconv | Complete | Tree-tree is done. Tree or index vs worktree is done. Blob diff uses imara-diff. Patch text generation and exact git heuristic parity are **open**. |
| blame | Complete | Complete | Single-file blame works, but `gix-blame` is "very early". Rename tracking is **open**. |
| log/graph | Complete. Uses commit-graph when present. | Revwalk is fine | Fast traversal that reads commit-graph |
| worktrees | Complete | Basic read and add | Read and create work. Move, remove and repair are **open**. |
| fetch | Complete | Yes, with its own transports | Done. SSH runs the external `ssh`, the same as git. |
| push | Complete | Yes | **Not implemented** |
| credential helpers | Native | Callbacks only, so the app has to reimplement helper discovery (via the `auth-git2` crate etc.) | Helper cascade is implemented |
| SSH | OpenSSH, so it honours `~/.ssh/config` and the agent | libssh2 by default, with a lot of config drift. An OpenSSH exec transport exists. | Runs system `ssh` |
| hooks | Native | None (needs the `git2-hooks` crate) | **Not implemented** |
| LFS | git-lfs filters | None natively | No tracked status |
| sparse checkout and sparse index | Complete | Partial at best **[unverified]** | **Not implemented** |
| fsmonitor | Built-in daemon on Windows and macOS (since 2.37) and Linux (since 2.55) | No | Client protocol only, not used by status |
| partial clone / promisor | Complete | No | **Not implemented** (missing objects are not fetched on demand) |
| signing (GPG/SSH) | Complete | Manual | **Not implemented** |
| rebase/merge/reset | Complete | Partial | Tree merge only. Rebase and reset are **open**. |
| Per-call cost on Windows | **23-30 ms** for process creation alone (measured, section 6) | In-process, microseconds | In-process, microseconds |
| Binary size | Needs git installed or bundled | Plus ~1-2 MB | Plus a few MB depending on features |

Sources for the gix rows are `crate-status.md` and README in the gitoxide repository. Sources for the libgit2 rows are its releases page and crates.io.

**What the gaps mean.** gix is very good at reading. It cannot yet be the whole engine, because it has no push, hooks, signing, sparse checkout, LFS or partial-clone fetch-on-demand, and its blob-diff output does not exactly match git's. libgit2 has the opposite problem. It covers more but trails git's features, and on Windows its SSH and credential handling diverges from the user's terminal setup. GitKraken publicly moved from libgit2 to the git executable for this reason: it said libgit2 targets hosting providers rather than clients, and it cited LFS performance, SSH config handling and SSH signing.

### 1.2 What comparable clients chose

| Client | Engine | Evidence / why |
|---|---|---|
| **GitButler** (Tauri + Rust + Svelte, the closest analogue) | gix as the strategic engine, plus legacy git2 (a fork) that is being removed, plus the **system git executable for all remote operations** | Its workspace `Cargo.toml` pins `gix 0.91.0` and `git2 0.21.0` (patched fork). The `but-oxidize` bridge is marked "Soon obsolete … once `git2` is gone", and legacy `gitbutler-*` crates are marked "To be removed and ported". Its docs say "GitButler uses your system Git executable to communicate with remotes" and that it no longer offers separate SSH-key or credential-helper modes. Upstream, the "Oxidize GitButler" tracking issue was closed on 2026-07-22 and moved to a Discussion. It still lists status (WIP), fetch with credentials, rebase and signing as gaps. GitButler also uses `notify 8.2.0`, pinned to a git revision for the Windows no-follow APIs, plus `git2-hooks`. |
| **Zed** | The **git CLI** in `RealGitRepository`, via a `GitBinary` wrapper | status, diff (`diff`, `diff-tree --raw`, `--numstat`), `cat-file --batch`, `rev-list --parents` for the graph, `update-index` for staging and `worktree list --porcelain` all shell out. I found no git2 or gix calls in the part of the file I fetched (the file was truncated). |
| **Lazygit** (Go) | git CLI | It sets the optional-locks environment variable to 0 on **every command by default**, and only the foreground files refresh opts back in. |
| **SourceGit** (Avalonia, C#) | git CLI | It spawns `git` with `--no-pager -c core.quotepath=off -c credential.helper=…`, and uses itself as `SSH_ASKPASS`. It does **not** set optional locks, and has no index-lock handling. |
| **GitHub Desktop** (Electron) | git CLI through `dugite` | `status` runs `--no-optional-locks status --untracked-files=all --branch --porcelain=2 -z`. |
| **Fork** | **[unverified]** It is closed source. It is commonly reported to bundle its own git and shell out, but I could not find a primary source. | Not confirmed |
| GitKraken | Moved from libgit2 to the git executable (2023) | Feature lag and SSH, LFS and signing issues |
| SourceTree | Reported that libgit2 submodule loading was slower than calling git | Atlassian blog |

The convergent pattern: **every mature client trusts the git CLI for writes and remotes.** The Rust-native clients (GitButler) add gix for fast in-process reads. Nobody new picks libgit2.

### 1.3 Recommended hybrid

```
                    +-------------------------- engine router --------------------------+
 UI request  --->   | read-only, hot, high-frequency      ->  gix (in-process, pooled    |
                    |   log page / graph walk                 ThreadSafeRepository)      |
                    |   commit metadata, refs, HEAD, ahead/behind (merge-base)           |
                    |   tree-tree diff (commit vs parent) -> file list + blob pairs      |
                    |   blob read for file viewer, untracked/ignored probe              |
                    |   warm-tier fingerprint (HEAD oid, index checksum)                 |
                    |                                                                    |
                    | read-only, correctness-sensitive    ->  git CLI (--no-optional-locks)|
                    |   status of visible repo (fsmonitor + untracked cache + sparse)    |
                    |   patch text when exact git parity matters (diff.algorithm, attrs, |
                    |   textconv, LFS pointers -> smudged content via `git show`)        |
                    |   blame (until gix-blame matures; supports -M/-C, ignore-revs)     |
                    |   worktree list --porcelain (authoritative)                        |
                    |                                                                    |
                    | writes / network / hooks            ->  git CLI only               |
                    |   add/restore --staged, commit (hooks, signing), push, pull/fetch, |
                    |   (credential helpers, SSH config, LFS, partial clone)             |
                    +--------------------------------------------------------------------+
```

The rules:

1. **Writes and the network always go through git.** That gives correct hooks, signing, LFS, credentials, `~/.ssh/config`, sparse and partial clones, and it never surprises the agent running next to us. GitButler took the same route.
2. **gix is only for reads, and only behind a trait** (`GitRead`), so any single operation can fall back to the CLI. Run with a CLI fallback when gix returns an unsupported-feature error. Examples: an index extension it doesn't understand, sparse index, a promisor repo with missing objects, or SHA-256 repos if those are not enabled.
3. **Never let gix write.** Open repositories read-only. Do not enable any index write-back, and do not call APIs that refresh the index and write it. The `gix status` *CLI* "auto-writes changed indices", so audit the library calls. Treat any index write as a bug.
4. **Version-pin gix and wrap it.** It ships breaking minors every 2-4 weeks (0.87 to 0.91 between August and November 2026), so keep all gix usage inside one crate (`engine-gix`).
5. **Use the system git, with a minimum version.** Require git >= 2.37 for the fsmonitor daemon on Windows and macOS, and recommend >= 2.45. Bundling MinGit is the fallback when git is missing. Bundling makes the installer bigger but removes "which git" support issues. Decide this in the shell research.
6. **Call the real git binary on Windows, not the `cmd\git.exe` launcher.** Resolve `git --exec-path` once and spawn `<prefix>\ucrt64\bin\git.exe` (or `mingw64`) directly. This saved **~6.6 ms per spawn** here (23.2 ms vs 29.8 ms p50).

Why not gix for status everywhere? Because untracked-cache and fsmonitor acceleration are not done in gix, and third-party measurements are mixed: gix is slower on small clean trees in one report, and faster on some large ones. For the warm tier, where spawn cost dominates, an in-process gix status may win, but only a Rust spike can show it (see the open questions).

---

## 2. Repo discovery

### 2.1 What the spike taught us

On this machine (`C:\Programming_Files`, section 6):

- **Top-level repos are cheap. Nested repos are expensive.** Stopping at the first `.git` found **177 repos while visiting 7,523 directories, in 0.2 s warm**. A full descent found 500 working repos but visited **79k directories: 3.4 s warm and 21.7 s cold**.
- **Two-thirds of the repos are nested** (323 of 500). Of those, **271 sit in paths the parent repo ignores**. These are vendored clones, caches such as `uv-cache`, `.local` checkouts and copies of upstream projects. A further **33 are submodule gitlinks**, **7 are linked worktrees inside the parent** (under dot-folders such as `.claude/worktrees`), and **12 are untracked, non-ignored nested repos**.
- There are **12 linked worktrees**, and 7 of them live under dot-directories. Claude Code puts worktrees in `<repo>/.claude/worktrees/<name>` by default. **Codex puts them in `$CODEX_HOME/worktrees` (`~/.codex/worktrees`), outside any parent folder the user adds**, so a walker can never find Codex worktrees.
- **There are real-world oddities**: 10 repos failed `status` with "dubious ownership" (`safe.directory`) or "invalid gitfile format". The walker also detected 26 bare-repo-shaped directories, which are probably caches or mirrors. The product must show these states and not crash.

### 2.2 Algorithm

```mermaid
flowchart TD
  A[User adds parent folder] --> B[Pass 1: breadth-first walk, stop descending at repo roots]
  B -->|each repo found| S[stream RepoFound to UI immediately]
  B --> C[Pass 2 background: descend into repos, honour parent .gitignore + skip list]
  C -->|nested repo / submodule| S
  S --> W[For each repo: read .git/worktrees/*/gitdir -> linked worktrees anywhere on disk]
  W --> S
  S --> P[(SQLite cache: repos, last_seen, fingerprint)]
  P --> R[Next launch: render cached list instantly, then revalidate]
  R --> B
```

**Walker.** The Rust implementation is `ignore::WalkBuilder` (ignore 0.4.35, Nov 2026). It walks in parallel (`build_parallel`), honours `.gitignore` and `.ignore`, and supports custom filters and `max_depth`. `jwalk` 0.9.0 is the alternative for raw parallel readdir. I prefer `ignore` because nested-repo classification needs the parent's gitignore anyway. The spike used Node with 32 concurrent `opendir` calls.

**Per-directory decision** (applied as `filter_entry`):

1. **`.git` is a directory** means a normal repo. Emit it. Never descend into `.git`.
2. **`.git` is a file** (`gitdir: …`). If the target contains `/worktrees/`, it is a **linked worktree**. Attach it to its main repo via `commondir`. If it contains `/modules/`, it is a **submodule**. Anything else is an unusual gitfile, which gets flagged.
3. **Bare repo heuristic**: `HEAD` file plus `objects/` and `refs/` directories. Only list it if the user opts in, because bare repos have no worktree to review.
4. **Skip list** (by name, case-insensitive on Windows): `node_modules`, `target`, `.venv`, `venv`, `__pycache__`, `.tox`, `.mypy_cache`, `.pytest_cache`, `build`, `dist`, `out`, `bin`, `obj`, `.next`, `.nuxt`, `.svelte-kit`, `.turbo`, `.cache`, `.gradle`, `.idea`, `.vs`, `Library` (Unity), `Temp`, `Logs`, `DerivedData`, `Pods`, `.godot`, `.import`, `vendor`, `packages`, `.pnpm-store`, `.yarn`, `coverage`, `.terraform`, `site-packages`, `$RECYCLE.BIN`, `System Volume Information`. Make it user-editable. The spike skipped 3,596 directories by name.
5. **Symlinks and junctions are not followed.** Node reports Windows junctions as symlinks (80 skipped). Rust needs `follow_links(false)`, and on Windows the reparse-point check needs care: `std::fs::symlink_metadata` plus `FILE_ATTRIBUTE_REPARSE_POINT`. Dedupe by canonical path or `(volume serial, file id)` so the same repo is never listed twice.
6. **Depth cap** defaults to 8 below each parent folder. The spike hit its depth-12 cap 642 times, all inside deep nested trees. Show "some folders were not scanned" and let the user raise the cap.
7. **Nested repos in Pass 2**: inside a repo, skip directories the parent's `.gitignore` ignores **unless** the user enables "include ignored nested repos". Always include submodules, using `.gitmodules` and gitlinks instead of walking. Always include linked worktrees, using `.git/worktrees/*`.

**Worktrees.** For every main repo, read `.git/worktrees/<id>/gitdir` with plain file reads (or `git worktree list --porcelain`). This catches Codex's `~/.codex/worktrees/*` and any custom `WorktreeCreate` hook location. Group worktrees under their main repo in the UI, and label the agent where the path makes it obvious (`.claude/worktrees`, `.codex/worktrees`). Prune entries whose `gitdir` target no longer exists, but only from the UI and never on disk.

**Streaming.** Send each `RepoFound` over a Tauri **channel**, which is ordered and fast. Do not use global events, which Tauri documents as "not designed for low latency or high throughput". Batch the messages, for example every 50 ms or 32 repos, whichever comes first. The first repo arrived at **2.6 ms**, the median repo at 6.5 s and p90 at 11.5 s in the cold full walk. In stop-at-root mode all 177 roots arrived within 0.2 s warm.

**Caching and rescans.**

- Keep the repo list in SQLite with `path`, `kind`, `main_repo_id`, `parent_folder_id`, `last_seen_at` and `missing_since`. On launch, render it at once and then revalidate in the background.
- **Newly created repos**: put one non-recursive watcher on each parent folder and its first-level children (cheap), plus a Pass 1 rescan when the app regains focus or every 10 minutes. Watch every repo's `.git/worktrees/` directory so new agent worktrees appear within seconds. A full Pass 2 rescan is manual or runs daily.
- Respect `safe.directory`. Show "ownership check failed" with a one-click explanation. **Never** write `safe.directory` into global config on the user's behalf without explicit consent.

---

## 3. Status and change detection at scale

### 3.1 The options

| Mechanism | Pros | Cons for us |
|---|---|---|
| **notify** crate (notify 9.0.0 on docs.rs, GitButler uses 8.2.0): ReadDirectoryChangesW / FSEvents / inotify | In-process and immediate | **Windows**: if the buffer overflows, everything is discarded and zero bytes come back (`ERROR_NOTIFY_ENUM_DIR`), so you must rescan. Network shares are capped at 64 KB. Directory renames may emit no event. One recursive handle per repo is fine. **macOS** FSEvents: the combined roots limit is `RLIMIT_NOFILE/12` (21 with the default 256), so use `update_paths` batching. **Linux** inotify: one watch per directory, default `max_user_watches` is often 8192, and 100 repos with `node_modules` blow straight through it. |
| **Polling** | Always works, including on network drives and WSL | Costs grow with repos times frequency. On Windows each `git status` is at least 23 ms of spawn time. |
| **git builtin fsmonitor** (`core.fsmonitor=true`) | git itself becomes fast: Chromium status drops from 17.6 s to 0.83 s with the untracked cache. Windows and macOS since 2.37, Linux since 2.55. | One **daemon per worktree**, so 100 repos means 100 daemons and handles. Setting it **writes repo config**. The first run after start is slow. It refuses network mounts by default. Cookie files go in `.git`. |
| **untracked cache** (`core.untrackedCache`) | About a 2x speedup of untracked scans | Stored in the index, so it has to be written, which is not done on the `--no-optional-locks` read path |

### 3.2 Recommendation: tiered refresh

```
 HOT  (1 repo: the one on screen, plus its worktree if open)
   notify recursive watch on worktree root (filtered by .gitignore via `ignore` matcher)
   + watch .git/{HEAD,index,refs,packed-refs,logs/HEAD,MERGE_HEAD,rebase-*}
   -> debounce (trailing 300 ms, max-wait 2 s) -> `git --no-optional-locks status --porcelain=v2 -z --branch`
   -> diff the result against the last snapshot -> push "changes" over channel
   If the user's repo already has core.fsmonitor=true, git uses it automatically (free speed-up).

 WARM (sidebar: every repo/worktree visible in the list, ~10-500)
   NO recursive watchers. Every 5-15 s (adaptive), per repo, stat a fingerprint:
     mtime+size of .git/index, .git/HEAD, .git/packed-refs, .git/refs/heads (dir mtime),
     .git/FETCH_HEAD, .git/logs/HEAD, plus worktree-specific gitdir equivalents
   Fingerprint changed -> enqueue a status job (low priority).
   Fingerprint unchanged but dirty-worktree edits are invisible to it -> also run a
   full status on a slow rotation (every ~60 s, round-robin, at most N per tick).
   Badges show: branch, ahead/behind (gix, no spawn), dirty count, "agent active" (index mtime < 10 s).

 COLD (collapsed groups, repos not touched in N days)
   Status only on expand/focus/app start; fingerprint check every few minutes.
```

**One global scheduler.** Run a priority queue (hot > user-initiated > warm > cold) with a **concurrency limit of about 8**. In the spike, going from 8 to 16 cut the total only from 3.9 s to 3.1 s, while each call's p50 doubled from 47 to 78 ms. That contention would hit the hot repo. Coalesce duplicate jobs per repo, cancel stale ones, and give each repo a minimum interval between full statuses (for example 1 s for hot and 10 s for warm).

**Debouncing mass agent edits.** Agents write hundreds of files in bursts, and `npm install` or `cargo build` write thousands.

- Filter watcher events through the repo's ignore matcher **before** debouncing, and drop everything under `.git/objects`.
- Use a trailing debounce of 300 ms with a 2 s max-wait, so status updates continue while an agent is still writing.
- If an event storm exceeds a threshold (more than 2,000 events per second, or Windows buffer overflow), switch the repo to "busy" mode. Poll its status every 2 s until the storm stops, then return to watching.
- Notice `index.lock` appearing and disappearing. That is a cheap signal that an agent is in the middle of a git command, so wait for it to disappear before running status.

**fsmonitor policy.** **Do not** set `core.fsmonitor` on user repos by default, because it writes config and starts per-repo daemons. Instead, detect it, and offer an opt-in "speed up this large repo" toggle for repos where hot status takes more than 300 ms. The spike's slowest warm status was 542 ms. For 100 or more small repos, our own fingerprinting is cheaper than 100 daemons.

---

## 4. Concurrency safety with AI agents

Agents (Claude Code, Codex) run `git add/commit/rebase/worktree add` in the same repos, often at the same moment we refresh.

1. **Read paths never take locks.** Every CLI read gets `--no-optional-locks` **and** `GIT_OPTIONAL_LOCKS=0`. Without them, `git status` refreshes the index and briefly takes `index.lock`, which can make an agent's `git commit` fail with "index.lock exists". This happens in practice: there is a public Claude Code bug report asking it to use `--no-optional-locks` for its own status-line git calls. GitHub Desktop and Lazygit do the same thing for this reason.
2. **Disable side-effects on read paths**: add `-c core.fsmonitor=false` when we must not start a daemon (the warm and cold tiers, unless the user has opted in), `-c gc.auto=0`, `-c maintenance.auto=false`, and `GIT_TERMINAL_PROMPT=0`. Set `GIT_ASKPASS` to our helper only on user-initiated network operations. Use `LC_ALL=C` and `-z` porcelain formats for parsing.
3. **gix reads** open repos read-only and never write the index or refs. Note that a concurrent `index.lock` does not block readers, because git writes the index atomically via rename.
4. **Writes (stage, commit, push, pull)**:
   - Pre-check for `index.lock` (or `HEAD.lock`, `refs/...lock`). If one is present, show "Agent is using this repo" and wait.
   - Run git. On a failure matching `Unable to create '.*\.lock': File exists`, retry with jittered exponential backoff (100 ms, 200 ms, 400 ms … up to about 5 s total), then surface a message.
   - **Never delete a lock file automatically.** Offer "Remove stale lock" only when it is older than a few minutes **and** no git process has that repo open. On Windows, check with `NtQuerySystemInformation` or a Restart Manager handle query **[unverified feasibility]**. Otherwise just warn.
   - Make stage, commit and push explicit user actions, never automatic.
5. **Detect in-progress operations** with plain file checks, no spawn needed: `.git/MERGE_HEAD`, `.git/rebase-merge/`, `.git/rebase-apply/`, `.git/CHERRY_PICK_HEAD`, `.git/REVERT_HEAD`, `.git/BISECT_LOG`, `.git/sequencer/`. For linked worktrees, check under that worktree's own gitdir. While any of these is present, show a banner ("Agent is rebasing: read-only") and disable writes.
6. **Worktree-shared state**: refs, objects and config are shared across worktrees, while `HEAD` and `index` are per worktree. Status on worktree A never locks worktree B, but a commit in any worktree moves shared refs. Refresh sibling worktrees' ahead/behind when `packed-refs` or `refs/heads` changes.
7. **Torn reads**: a ref can change between a `log` page and a `diff` request. Pin every UI view to **commit OIDs**, never to branch names. A review mark is attached to an OID or a tree-diff identity, so it is stable while agents keep committing.

---

## 5. Architecture

### 5.1 Rust core modules

```
core/
  app_state        - registry of open repos, settings, scheduler handle
  discovery        - ignore::WalkBuilder walker, classifier (repo/worktree/submodule/bare), stream
  scheduler        - priority job queue, per-repo coalescing, concurrency limit, cancellation
  watch            - notify wrapper (hot repo), .git fingerprint poller (warm/cold), storm detection
  engine/
    mod.rs         - traits GitRead, GitWrite; router; error taxonomy (Locked, InProgress, Auth, Unsupported)
    cli.rs         - git binary resolver (exec-path, version check), spawn with env policy,
                     porcelain v2 -z parser, streaming stdout parser, askpass helper
    gix.rs         - pooled gix::ThreadSafeRepository per repo, log walk, tree diff, blob read
  graph            - lane layout (incremental, runs in core)
  diff             - hunk model, imara-diff for in-process diffs, word-diff refinement, size guards
  review           - review marks keyed by (repo, commit oid, path, blob oid)
  store            - SQLite (rusqlite) cache: repos, worktrees, review marks, settings, scan state
  ipc              - Tauri commands + channels; DTOs (serde), pagination cursors
```

### 5.2 Data model

```mermaid
classDiagram
  class ParentFolder { id; path; max_depth; include_ignored_nested; last_scan_at }
  class Repo { id; common_dir; kind(normal|bare); parent_folder_id; display_name; group; pinned; missing_since }
  class Worktree { id; repo_id; path; git_dir; is_main; head_ref; head_oid; locked; agent_hint(claude|codex|none) }
  class Branch { name; oid; upstream; ahead; behind; is_head }
  class Commit { oid; parents[]; author; author_time; committer_time; subject; refs[] }
  class Change { path; old_path; status(A/M/D/R/C/T/U/?); staged; unstaged; old_blob; new_blob; binary; lfs }
  class StatusSnapshot { worktree_id; taken_at; branch; upstream; ahead; behind; in_progress; changes[]; fingerprint }
  class ReviewState { repo_id; commit_oid; path; blob_oid; state(unseen|seen|approved|flagged); note; updated_at }
  ParentFolder "1" --> "*" Repo
  Repo "1" --> "*" Worktree
  Repo "1" --> "*" Branch
  Worktree "1" --> "1" StatusSnapshot
  Commit "1" --> "*" Change
  ReviewState --> Commit
```

Status, branches and commits are **derived** from git and held only in memory plus a small LRU. The repo list, worktree list, review states, settings and scan state are **persisted**.

### 5.3 IPC contract (core to UI)

The rules: **commands** are for request and response, **channels** are for streams and progress, and a few small global **events** are for "something changed, re-query". Commands that return large blobs return `tauri::ipc::Response` raw bytes **[unverified: page on raw responses not fetched]**, or are paginated.

```ts
// ---- commands (invoke) ----
addParentFolder(path, opts) -> ParentFolderId
startScan(folderId, onRepo: Channel<ScanMsg>) -> ScanId          // ScanMsg = {repos: RepoDto[]} | {progress} | {done, stats}
listRepos() -> RepoDto[]                                         // from SQLite cache, < 1 ms
getStatus(worktreeId) -> StatusDto                               // hot path; ~1-5 KB typical (p50 4 lines, p99 3.1k lines)
getLog(worktreeId, cursor?: string, limit = 200) -> {commits: CommitRowDto[], lanes: LaneRowDto[], nextCursor}
getCommitChanges(repoId, oid) -> ChangeDto[]                     // file list only
getFileDiff(repoId, base: Oid|"index"|"worktree", head, path, opts) -> DiffDto  // hunks; capped, "load more"
getFileContent(repoId, rev, path, range?) -> bytes                // raw response for the viewer
blame(repoId, rev, path) -> stream via Channel<BlameChunk>
stage(worktreeId, paths[]) / unstage / commit(msg, opts) / push / pull(onProgress: Channel<Progress>)
setReview(repoId, oid, path, blobOid, state, note?)
subscribe(worktreeIds[], tier) -> void                            // tells scheduler what is hot/warm

// ---- global events (tiny payloads, coalesced) ----
"repo:changed"   {worktreeId, what: ("status"|"refs"|"head"|"inprogress")[], fingerprint}
"repo:added"     {repoId}           "repo:missing" {repoId}
"repo:busy"      {worktreeId, reason: "index.lock"|"rebase"|"storm"}
```

Payload limits:

- 200 log rows with refs come to about 35-53 KB of raw git output (measured), or about 60 KB as JSON. That's fine per page.
- Diffs are capped at about 5k lines or 1 MB per file, with "load full diff" for anything larger. Binary and LFS files show as metadata only.
- Status of a huge dirty tree (the p99 was 3,105 lines) is sent as one channel message per 1k entries.

```mermaid
sequenceDiagram
  participant UI
  participant Core
  participant Git as git.exe / gix
  UI->>Core: subscribe([wt1], hot)
  Core->>Git: status (no-optional-locks)
  Git-->>Core: porcelain v2
  Core-->>UI: event repo:changed{wt1,status}
  UI->>Core: getStatus(wt1)
  Note over Core: agent writes 300 files
  Core->>Core: notify events -> ignore filter -> debounce 300ms
  Core->>Git: status
  Core-->>UI: event repo:changed{wt1,status}
```

### 5.4 Persistence

- **SQLite** (rusqlite, WAL mode) in the app data dir. JSON is fine for settings alone, but review marks can grow to tens of thousands of rows per repo and need indexed queries such as "unseen changes in commit X". Tables: `parent_folder`, `repo`, `worktree`, `review_mark(repo_id, commit_oid, path, blob_oid, state, note, updated_at)`, `setting(key, json)` and `scan_state`.
- Key review marks by **blob OID** as well as path. If an agent amends or rebases, a file whose content is unchanged keeps its "reviewed" state across the new commit OID. That is a cheap, useful property for agent workflows.
- **Never** store anything inside the user's repos. No `.git/config` writes, no notes, no refs.

### 5.5 Commit-graph lane layout

- **Where**: in the Rust core, computed incrementally per page and cached per `(worktree, head oid)`. The UI receives `LaneRowDto {col, color, edgesUp: [(fromCol,toCol,color)], edgesDown: [...]}` per commit and only draws them, with a virtualised list and canvas or SVG per row.
- **Order**: topological order, with ties broken by committer date (git's `--topo-order` / `--date-order`). Use gix's walk, which can read generation numbers from `commit-graph` when present. **Only 4 of 500 repos here have a commit-graph file**, and for deep repos `git log --topo-order -200` cost a p50 of 44 ms and a max of **393 ms**, vs a 50 ms max without topo order. The reason is that topo order without generation numbers must walk the whole history before it can emit the first commit. Options: (a) gix in-process walk, (b) stream `git rev-list --parents` (Zed does this) in date order and fix up the layout as rows arrive, (c) let the user opt in to "write commit-graph" (`git commit-graph write`, a repo write). Default to (a) with (b) as fallback.
- **Algorithm**: a straight-branch lane assignment (pvigier's write-up). Each active lane holds the expected next OID. A commit takes the leftmost lane that expects it, and its first parent inherits that lane, which keeps branches straight. Extra parents take the first free lane ("forbidden columns" avoid edge overlaps). Freed lanes become empty slots and are not compacted, so columns don't jump. Lane state at the page boundary is the pagination cursor, so page N+1 continues exactly. Cost is O(rows × active lanes). Cap the visible lanes at about 12 and collapse the rest into a "+n" gutter.

### 5.6 Diff computation

| Source | Use |
|---|---|
| **git diff / show** (CLI) | Canonical patch text for the working tree and index (respects `.gitattributes`, `diff.algorithm`, textconv, LFS smudge, CRLF and `core.autocrlf`), and blame. This is what the agent and the user would see in a terminal. |
| **gix tree-tree diff + imara-diff 0.2** (in-process) | Commit vs parent file lists with renames, plus per-file hunks for history browsing where speed matters and attributes rarely matter. imara-diff's histogram algorithm beats Myers by 10-100% and avoids `similar`'s pathological runtime. gix already depends on it as `gix-imara-diff`. |
| **similar** | Only for word- or char-level refinement inside a changed line pair (small inputs). Not for whole files. |

Guardrails: skip binary files (NUL in the first 8 KB, or `-diff` in attributes), and LFS pointers (offer "show smudged"). Cap at 1 MB or 5k lines. Show line-ending-only changes as a toggle.

Default to the CLI for worktree and index diffs, because they are rare and correctness-sensitive. Default to gix plus imara-diff for commit diffs while scrolling history. If the two disagree in a QA corpus, the CLI wins.

---

## 6. Benchmark spike on this machine (read-only)

**Setup.** Windows 11 Home 10.0.26200, 24 logical CPUs, Git 2.56.0.windows.4, Node 25.0.0. Scripts:

- `C:\Users\shilo\AppData\Local\Temp\claude\5e59450a2ebf023b\3041afb2-e200-44b9-a3ee-fbca99badcda\scratchpad\git-spike\spike.mjs`
- `C:\Users\shilo\AppData\Local\Temp\claude\5e59450a2ebf023b\3041afb2-e200-44b9-a3ee-fbca99badcda\scratchpad\git-spike\discover.mjs`
- `C:\Users\shilo\AppData\Local\Temp\claude\5e59450a2ebf023b\3041afb2-e200-44b9-a3ee-fbca99badcda\scratchpad\git-spike\nested.mjs`
- `C:\Users\shilo\AppData\Local\Temp\claude\5e59450a2ebf023b\3041afb2-e200-44b9-a3ee-fbca99badcda\scratchpad\git-spike\spawn.mjs`

Raw output is in `run1.txt` and `results.json` in the same folder.

**How the scripts stayed read-only.** Every git call used `--no-optional-locks`, `GIT_OPTIONAL_LOCKS=0`, `-c core.fsmonitor=false` (so no daemon started) and `GIT_TERMINAL_PROMPT=0`. The only git commands were `status`, `log`, `ls-files`, `check-ignore` and `--version`. There was no fetch, gc or config change.

### 6.1 Discovery (`C:\Programming_Files`, 32 concurrent `opendir`, skip list, no symlink follow)

| Variant | Cache | Total | First repo | Repos | Dirs visited | Notes |
|---|---|---:|---:|---:|---:|---|
| Full descent, depth 12 | **cold** (first run) | **21.7 s** | **2.6 ms** | 526 (449 normal, 34 submodule, 12 worktree, 5 odd gitfile, 26 bare-shaped) | 78,926 | Median repo found at 6.5 s, p90 at 11.5 s. 3,596 dirs skipped by name, 80 symlinks or junctions skipped, 642 depth-cap hits. |
| Full descent, depth 12 | warm | 3.4 s | 2 ms | 500 (excluding bare) | 79,416 | |
| **Stop at repo root**, depth 12 | warm | **0.20 s** | 2 ms | **177** | 7,523 | Pass 1 of the proposed design |
| Skip all dot-dirs, depth 12 | warm | 1.3 s | 2 ms | 411 | 55,252 | Loses `.claude/worktrees` and must be paired with `.git/worktrees` enumeration |
| Full descent, depth 6 | warm | 0.59 s | 2 ms | 406 | 22,176 | |
| Stop at root, depth 6 | warm | 0.12 s | 2 ms | 176 | 3,989 | |

**Nested repo classification** (323 nested of 500, using read-only `ls-files --stage` and `check-ignore`):

| Relationship to nearest parent repo | Count |
|---|---:|
| Inside a path the parent **ignores** | 271 |
| Submodule (gitlink in the parent index) | 33 |
| Linked worktree inside the parent tree | 7 |
| Untracked, not ignored | 12 |

Of the 12 linked worktrees, 7 live under a dot-directory.

### 6.2 Process spawn floor (Windows)

| Command | p50 | p90 | min |
|---|---:|---:|---:|
| `C:\Program Files\Git\cmd\git.exe --version` (launcher on PATH) | 29.8-33.7 ms | 34-42 ms | 26-29 ms |
| `C:\Program Files\Git\ucrt64\bin\git.exe --version` (real binary) | **23.2 ms** | 24.1 ms | 22.4 ms |
| `cmd.exe /c exit` (baseline) | 15.9 ms | | |

Even a no-op process costs 16 ms here, and git costs 23 ms or more before doing any work. Antivirus scanning is a plausible contributor **[unverified]**. This is the single most important number for the design. **Badges for 500 repos cannot come from one spawn per repo per tick.**

### 6.3 `git --no-optional-locks status --porcelain=v2 --branch` over 500 working repos

490 succeeded and 10 failed. The sampled failures were `safe.directory` "dubious ownership" and "invalid gitfile format" (a cache directory).

| Run | Total wall | p50 / repo | p90 | p99 | max |
|---|---:|---:|---:|---:|---:|
| Sequential, **cold** (first touch) | **51.4 s** | 46.5 ms | 122 ms | 1,314 ms | 4,590 ms |
| Sequential, warm | **20.9 s** | 31.1 ms | 52.8 ms | 251 ms | 542 ms |
| Parallel 4, warm | 5.8 s | 36.0 ms | 53.6 ms | 253 ms | 643 ms |
| **Parallel 8**, warm | **3.9 s** | 47.1 ms | 75.9 ms | 324 ms | 765 ms |
| Parallel 16, warm | 3.1 s | 77.9 ms | 117 ms | 445 ms | 1,055 ms |

- Output size: p50 is 4 lines, p90 is 14, and the max is 3,105 (one very dirty repo).
- **The slowest repos are not the largest.** The 542 ms repo tracks 11.5k files. A 71k-file repo with an 11.6 MB index took 251 ms. Several 2k-file repos took 350-450 ms, probably because of large untracked or ignored trees. None of the 8 slowest had a commit-graph file.
- Warm p50 (31 ms) minus spawn (23 ms) means **about 8 ms of real git work in a typical repo**. An in-process engine could therefore bring a full warm pass over 500 repos from about 4 s down to well under 1 s **[to be validated in a Rust spike]**.

### 6.4 `git log -200 --topo-order --format=%H%x00%P%x00%an%x00%ae%x00%at%x00%D%x00%s`

| Set | p50 | p90 | p99 | max |
|---|---:|---:|---:|---:|
| All 477 repos with history | 28.3 ms | 46.9 ms | 217 ms | 910 ms |
| Output bytes (200 commits) | 0.5 KB (p50; most repos are young) | 35 KB | 43 KB | 53 KB |
| 10 repos with at least 200 commits, `--topo-order` | 44.4 ms | 393 ms | | 393 ms |
| Same 10 repos, default order | 34.1 ms | 50 ms | | 50 ms |

Only **4 of 500** repos have `.git/objects/info/commit-graph`. Topo ordering without generation numbers is the outlier cost, which supports doing graph walks in gix or streaming date-order output.

---

## Recommendations

1. **Engine:** a hybrid with **git CLI for writes, network, hooks, blame and visible-repo status**, and **gix 0.91 (pinned, wrapped behind a `GitRead` trait with CLI fallback) for history, commit and tree reads, commit diffs, blobs and cheap warm-tier checks**. Skip libgit2. This is the direction GitButler took, and it is aligned with Zed, Lazygit, GitHub Desktop and SourceGit on the CLI side.
2. **Spawn the real git binary** (resolved from `git --exec-path`), not the `cmd\git.exe` launcher. Use one global scheduler with **about 8 concurrent git processes**.
3. **Discovery:** Pass 1 stops at repo roots and streams over a Tauri channel in batches. Pass 2 runs in the background for nested repos, honouring the parent's `.gitignore` (hiding the 271 "ignored nested" repos by default behind a toggle). Always include submodules and worktrees. **Enumerate worktrees from `.git/worktrees/*`**, because Codex places them outside parent folders. Cache the list in SQLite and render it instantly on launch.
4. **Refresh:** hot gets a watcher and status. Warm gets `.git` fingerprint polling (stat only, no spawn), with status only on change plus a slow round-robin. Cold is checked on demand. Use a 300 ms trailing and 2 s max-wait debounce with storm detection and an `index.lock` "agent busy" signal.
5. **Safety:** set `--no-optional-locks`, `GIT_OPTIONAL_LOCKS=0`, `gc.auto=0` and `core.fsmonitor=false` on background reads. Writes retry with backoff on lock errors. Never auto-delete locks. Make in-progress operations read-only. Never write config into user repos without explicit opt-in. This covers fsmonitor, safe.directory and commit-graph.
6. **Data:** pin views to OIDs. Key review marks by `(commit oid, path, blob oid)` so they survive agent amends. Run graph lane layout in Rust, incrementally, with lane state as the pagination cursor.

## Open questions / risks

- **Windows spawn cost (23-30 ms per git process)** dominates multi-repo refresh. The mitigation depends on gix being good enough for warm-tier checks. **Run a Rust spike** comparing `gix` status (index-worktree plus untracked) against `git status` on these 500 repos before committing. Public data is mixed.
- **gix churn**: about monthly breaking minors, and pre-1.0 crates such as `gix-blame`, `gix-fsmonitor` and `gix-status` features. Mitigate with a single wrapper crate, pinned versions and a CLI fallback for every read.
- **gix must never write**: audit for index write-back and similar paths. A bug here could collide with agents' `index.lock`.
- **Diff parity**: gix and imara-diff hunks may differ from `git diff` (heuristics, attributes, textconv, CRLF). The mitigation is CLI-by-default for anything the user acts on.
- **Watch limits**: Linux inotify (8192 default) and the macOS FSEvents roots limit (about 21). That is why watchers are restricted to the hot tier. Windows buffer overflow forces a rescan.
- **Nested-repo policy**: two-thirds of discovered repos here are nested, and most are ignored vendored clones or caches. The default must hide noise without hiding agent worktrees.
- **safe.directory / dubious ownership** (most of the 10 status failures here): how to explain and fix it without silently editing global config.
- **Codex worktrees outside parent folders**, and Claude Code `WorktreeCreate` hooks that put worktrees anywhere. Enumeration from `.git/worktrees` handles both. Pruned or moved worktrees leave stale entries.
- **Bundled git or system git** (MinGit size and updates vs user configuration), to settle with the shell research.
- **Not verified**: Fork's engine, libgit2's sparse checkout support, the details of Tauri's raw-bytes `ipc::Response`, whether antivirus causes the spawn cost, and a feasible stale-lock-holder check on Windows.
- The "bare-shaped" detections (26) are heuristic and probably include caches. They need a stricter check, such as `core.bare` or `git rev-parse --is-bare-repository`.

## Sources

- gitoxide crate status (feature checklist): https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/crate-status.md
- gitoxide README (maturity tiers, missing push/rebase/reset/hooks): https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/README.md
- gix on crates.io (0.91.0, 2026-11-22. 0.87.1 to 0.91.0 between Aug and Nov 2026): https://crates.io/api/v1/crates/gix
- git2 on crates.io (0.21.0, 2026-10-06): https://crates.io/api/v1/crates/git2
- libgit2 releases (1.9.7 on 13 Aug, 2.0.0-rc.1 on 14 Oct): https://github.com/libgit2/libgit2/releases
- "Oxidize GitButler" tracking issue (closed 2026-07-22): https://github.com/GitoxideLabs/gitoxide/issues/1287
- GitButler workspace Cargo.toml (gix 0.91, git2 0.21 fork, but-oxidize "soon obsolete", notify 8.2): https://raw.githubusercontent.com/gitbutlerapp/gitbutler/master/Cargo.toml
- GitButler fetch/push troubleshooting ("uses your system Git executable"): https://docs.gitbutler.com/troubleshooting/fetch-push
- Zed `RealGitRepository` (git CLI via GitBinary): https://raw.githubusercontent.com/zed-industries/zed/main/crates/git/src/repository.rs
- Zed Git announcement: https://zed.dev/blog/git
- Lazygit optional-locks default: https://raw.githubusercontent.com/jesseduffield/lazygit/master/pkg/commands/git_cmd_obj_builder.go
- SourceGit command runner: https://raw.githubusercontent.com/sourcegit-scm/sourcegit/develop/src/Commands/Command.cs
- GitHub Desktop status args: https://raw.githubusercontent.com/desktop/desktop/development/app/src/lib/git/status.ts
- dugite: https://github.com/desktop/dugite
- GitKraken libgit2 to git executable migration (2023): https://gitkraken.com/blog/gitkraken-client-migrating-from-libgit2-to-git-executable
- SourceTree libgit2 vs git submodule performance: https://www.atlassian.com/blog/sourcetree/making-you-faster-with-sourcetree-2-4-for-windows
- git `--no-optional-locks`: https://git-scm.com/docs/git
- git fsmonitor--daemon: https://git-scm.com/docs/git-fsmonitor--daemon
- GitHub blog, builtin FSMonitor (2.37, Windows and macOS, benchmarks): https://github.blog/engineering/infrastructure/improve-git-monorepo-performance-with-a-file-system-monitor/
- Git 2.55 Linux fsmonitor (secondary coverage): https://linuxiac.com/?p=215137
- Claude Code issue about `--no-optional-locks` for its git calls (third-party mirror): https://claudeissues.com/issue/47721-bug-claude-code-should-use-no-optional-locks-for-all-internal-git-operations-and
- ReadDirectoryChangesW (overflow, 64 KB network limit): https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw
- notify crate docs (9.0.0, known limitations): https://docs.rs/notify/latest/notify/
- ignore crate (0.4.35): https://crates.io/api/v1/crates/ignore
- jwalk crate (0.9.0): https://crates.io/api/v1/crates/jwalk
- imara-diff (0.2.0): https://docs.rs/crate/imara-diff/latest
- Tauri v2, calling the frontend (events vs channels): https://v2.tauri.app/develop/calling-frontend/
- Claude Code worktrees (`.claude/worktrees/<name>`): https://code.claude.com/docs/en/worktrees
- Codex app worktrees (`$CODEX_HOME/worktrees`): https://developers.openai.com/codex/app/worktrees
- Commit graph drawing algorithms (pvigier): https://pvigier.github.io/2019/05/06/commit-graph-drawing-algorithms.html
- Third-party gix vs libgit2 vs git.exe microbenchmarks (Windows, 2026-07-27, process-elimination evidence): https://docs.rs/crate/weavatrix-git/latest/source/BENCHMARKS.md
- gix status performance discussions (mixed evidence): https://github.com/Byron/gitoxide/discussions/1351 and https://github.com/GitoxideLabs/gitoxide/issues/1771
