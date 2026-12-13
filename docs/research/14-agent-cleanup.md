# Agent worktrees, branches and session evidence

Reviewed 2026-12-12 using public documentation, upstream code and issue reports. This updates the tool lifecycle findings in [07](07-stale-worktrees-and-branches-cleanup.md). [02](02-ai-workflow.md) and [08](08-cleanup-disk-spike-results.md) supply older layout observations. No live user sessions, profiles, agent processes or real repositories were inspected for this investigation.

## What the cleanup page can say

A folder can outlive its Git registration. A registration can outlive its folder. A branch can outlive both, while several sessions can share one checkout. [Git's worktree documentation](https://git-scm.com/docs/git-worktree#_details) explains the private administrative directory and the links in both directions. A locked or missing worktree may be on temporarily unavailable storage.

The [origin helper](../../crates/getcontext-core/src/cleanup/origin.rs) keeps three kinds of evidence separate.

- **Folder layout.** Match components at the expected checkout depth, including for leftover paths. A T3 folder with a Claude-looking branch suggests T3 as the host. The model and writer are unknown.
- **Branch prefix alone.** Accept local short names and `refs/heads/…`. Treat even documented prefixes as weak hints. Anyone can create, rename or reuse a branch. `grok/` and `opencode/` are literal tool-name guesses. No default prefix for either was established. Never extract a session from a branch, a random folder token, a commit trailer or a commit message.
- **Thread recorded for this checkout.** Only on explicit opt-in, return a validated identifier from the worktree's own Codex metadata as described below. Omit the identifier for other tools or ambiguous records. A missing match says nothing about active sessions.

All three are display information. None establishes who created a branch, whether work was saved, whether a session can be restored, or whether a folder can be removed. Keep Git status, reachability, lock, activity, ignored-file and filesystem safety decisions independent. Never use these labels to authorize deletion.

Six Windows unit tests passed with synthetic paths and small metadata files. They cover component boundaries, conflicting hints, ordinary and canonical Windows paths, stale registrations, branch mismatches, relative and network pointers, bad schemas, invalid identifiers, oversize files and hard links. This verifies the reader against fixtures. Compatibility with a live installed agent remains untested.

## What actually frees space

Git worktrees share the common object store and each has private state. [Pruning](https://git-scm.com/docs/git-worktree#_commands) can remove stale administrative records for missing checkouts. A directory left behind with no registration needs a separate inventory. A duplicate origin also says nothing about local branches, ignored credentials or unpushed history. Compare origins locally as a clue and protect all main copies.

Default [Git status](https://git-scm.com/docs/git-status) omits ignored paths. [Claude’s worktree guide](https://code.claude.com/docs/en/worktrees) describes both copying ignored configuration and cleanup cases where Git-ignored files do not count. A clean-looking index can also retain [conflict recovery data](https://git-scm.com/docs/git-ls-files). The [Windows safety experiments](../spikes/cleanup/TREES.md) are why the app refuses unknown paths and preserves ignored data. [File compression](../spikes/cleanup/COMPRESSION.md) offers a separate way to reduce allocation while retaining contents.

Deleting a merged [local branch](https://git-scm.com/docs/git-branch) mainly reduces clutter. Its commits are still retained by the primary branch and the original reflog is deleted. A vanished upstream, closed chat or old commit date alone proves neither reachability nor inactivity. The [transaction experiment](../spikes/cleanup/BRANCHES.md) includes reflog tips, recent checkout activity, concurrent Git changes, checked-out branches and restore collisions.

## Storage roots worth recognizing

Depth counts path components **below** the given root. Prefer Git registrations for discovery. Only a scoped scan of a known worktree root can also see leftover folders. A root hint does not authorize scanning its parent or treating every child as disposable.

| Product | Root | Depth | Typical suffix |
| --- | --- | --- | --- |
| Claude Code CLI and Desktop | `<repo>/.claude/worktrees` | 1 | `<name>` |
| Codex | `$CODEX_HOME/worktrees`, usually `~/.codex/worktrees` | 2 | `<four hex digits>/<repo>` |
| T3 Code | `~/.t3/worktrees` | 2 | `<repo>/t3-<token>-<token>` |
| T3 Code legacy, from [02](02-ai-workflow.md) | `<repo>/.t3-worktrees` | 1 | `<name>` |
| Grok Build Terminal UI | `~/.grok/worktrees` | 2 | `<repo>/<name>` |
| Cursor, reported layout | `~/.cursor/worktrees` | 2 | `<repo>/<name>` |
| OpenCode, default data location | `<opencode data>/worktree`, singular | 2 | `<project ID prefix>/<name>` |

The helper recognizes these literal path shapes, including `opencode/worktree`. A custom root can remove all recognizable segments. Use an explicit mapping if one is available. Avoid guessing from generic folders such as `worktrees`, `.worktrees` or `tmp`.

## Lifecycle evidence and counterexamples

### Claude Code and Claude Desktop

[CLI worktrees](https://code.claude.com/docs/en/worktrees) default to `worktree-<name>` branches. A session can switch worktrees. Clean unnamed interactive sessions can remove both checkout and branch on exit. Another session, changes or a named session can change that outcome. Headless `-p` runs leave worktrees and locks. The periodic sweep for older subagent and background worktrees uses [cleanupPeriodDays](https://code.claude.com/docs/en/settings-reference#cleanupperioddays), normally 30. That interval cannot date an individual checkout or certify inactivity.

[Desktop](https://code.claude.com/docs/en/desktop#run-a-session-in-its-own-worktree) starts in the project folder unless isolation is enabled. Worktree location and branch prefix are configurable. The shared location cannot distinguish Desktop from CLI. Treat `claude/` as a convention. [Archiving](https://code.claude.com/docs/en/desktop#archive-a-session) can follow PR closure or merge. Ignored files may disappear. A retained local checkout with changes can expire about 30 days after archive or last opening, whichever came later. [Report #91246](https://github.com/anthropics/claude-code/issues/91246) describes pooled, reusable worktrees persisting after archive. [Report #84162](https://github.com/anthropics/claude-code/issues/84162) describes lost Windows junction targets during forced cleanup. Neither report establishes a universal behavior. No stable dedicated exact-path record was verified for Claude.

### Codex

[App worktrees](https://developers.openai.com/codex/app/worktrees/) start detached from the selected branch and can carry local changes. Users can create branches, move chats and change the root. The default retention count is 15, with settings for changing or disabling cleanup. Pinned and running chats have protection. Archive or retention pressure can remove a worktree after a snapshot. That restore route belongs to Codex. External deletion cannot promise the same result. [Windows report #56200](https://github.com/openai/codex/issues/56200) describes an archived chat and a saved snapshot alongside a directory still held by helpers. [CLI/TUI report #66097](https://github.com/openai/codex/issues/66097) describes hidden untracked files missed during removal.

The upstream [bucket allocator](https://github.com/openai/codex/blob/48056df0e4609ead93c7224c0a0d15f8aa107ecb/codex-rs/worktree/src/paths.rs) uses four random hex digits. The separate [owner record](https://github.com/openai/codex/blob/48056df0e4609ead93c7224c0a0d15f8aa107ecb/codex-rs/worktree/src/metadata.rs) stores `version` and `ownerThreadId` in `codex-thread.json` in the checkout's private Git directory. This is a stronger association than a working directory in the [thread database](https://github.com/openai/codex/blob/48056df0e4609ead93c7224c0a0d15f8aa107ecb/codex-rs/state/migrations/0001_threads.sql), which also stores titles and rollout locations.

The opt-in lookup requires a registered checkout supplied by the caller under the trusted home's default bucket layout. It checks the absolute `.git` pointer, ordinary `.git/worktrees/<id>` layout, exact reverse `gitdir`, `commondir` and matching branch or detached HEAD. It accepts only version 1 with a nonzero UUID-shaped ID. Reads are limited to 8 KiB per file. On Windows it checks for fixed local drives, excludes reparse points and rejects hard-linked metadata. Relative links, custom roots, inaccessible files and version drift can leave the session unknown. These checks are a best-effort snapshot. Local records can be edited and paths can change during a read. Show the identifier as text, without inferring a working deep link or session state.

### T3 Code

The earlier claim that T3 has no automatic cleanup is outdated. [Project settings](https://github.com/pingdotgg/t3code/blob/2f9b3d97e93c8e232a300cec7d32b05cec46db14/docs/user/project-settings.md) document optional rules, off by default, for inactivity, settlement, merged PRs and settled or archived work without additional commits. Thread deletion has a separate setting. Ignored files can be removed under the default local-change protection. Unowned folders can appear in the report. [Cleanup code](https://github.com/pingdotgg/t3code/blob/2f9b3d97e93c8e232a300cec7d32b05cec46db14/apps/server/src/storageCleanup.ts) keeps branches and accounts for archived threads. Roots can change while old folders remain. The default `t3/` prefix can be replaced with semantic or custom naming. [Temporary names](https://github.com/pingdotgg/t3code/blob/2f9b3d97e93c8e232a300cec7d32b05cec46db14/packages/shared/src/git.ts) include flattened eight-hex forms when nested refs collide.

[Threads](https://t3.codes/docs/thread-sidebar) can share a worktree, move to a different folder, settle or be archived. [Issue #11735](https://github.com/pingdotgg/t3code/issues/11735) reports setup failing after Git created a folder and branch. [Issue #17811](https://github.com/pingdotgg/t3code/issues/17811) describes a prior omission of archived sharers from cleanup. The [V2 index](https://github.com/pingdotgg/t3code/blob/2f9b3d97e93c8e232a300cec7d32b05cec46db14/apps/server/src/persistence/Migrations/106_WorktreePathKeyIndex.ts) normalizes paths extracted from thread JSON, including lowercasing. This is a loose search index inside general application state. It cannot guarantee an exact, unique session. Leave it unopened.

### Grok Build

The [Terminal UI](https://docs.grok.com/build/features/worktrees) can copy uncommitted work into a new checkout or start clean from a specified ref. Forks and subagents can isolate work. Ending or deleting a session can leave the checkout. Documented age collection applies to session worktrees on macOS and Linux after seven days, throttled to once per six hours. Manually created worktrees do not age out that way. The [upstream guide](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-pager/docs/user-guide/17-sessions.md#worktree-sessions) distinguishes registry entries, untracked directories and redirected artifacts. A registered Git ref can lag a later branch switch.

The separate [Agents Window](https://docs.grok.com/build/agents-window/configuration/worktrees) documents a machine-wide cap of 25, including externally created checkouts in its root. It can remove dirty worktrees after a short grace period when no window or agent holds them. Its setup files and setting names use Cursor conventions. A `.cursor/worktrees.json` file cannot identify the creator.

Grok's [worktree registry](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-fast-worktree/src/db/schema.rs) is promising. `worktrees.db` has a unique path and nullable `session_id`, but [worktree creation](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-pager/src/app/worktree_session.rs) can use provisional `pager-…` identifiers. A path may also be reused. No lookup here until the binding can be verified without touching a live database. SQLite's [read-only WAL rules](https://www.sqlite.org/wal.html#read_only_databases) allow sidecar creation in some circumstances, and [immutable mode](https://www.sqlite.org/uri.html#uriimmutable) assumes the file never changes.

### Cursor, VS Code and OpenCode

A [Cursor forum investigation](https://forum.cursor.com/t/the-worktree-is-deleted-after-archiving-the-main-session-even-though-a-forked-session-still-exists/170429) considered both archive and count-based cleanup for a shared checkout. The report alone cannot distinguish the causes. [VS Code agent cleanup](https://code.visualstudio.com/docs/agents/run/worktrees) can commit nonignored edits, retain branches and remove worktrees. A subsequent session restore can recreate the folder. [OpenCode's configured strategy](https://github.com/anomalyco/opencode/blob/1537876b9f59c312748e85033197f8049e6ea157/packages/core/src/worktree/strategies.ts) uses the first six project ID characters by default, then [allocates a name](https://github.com/anomalyco/opencode/blob/1537876b9f59c312748e85033197f8049e6ea157/packages/core/src/worktree.ts). None of these conventions provides a unique session identifier.
