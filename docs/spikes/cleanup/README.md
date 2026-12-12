# Cleanup spike: worktree and branch disk measurement

For the implemented Windows actions, start with [compression](COMPRESSION.md), [linked worktree removal](TREES.md) and [local branch deletion and recovery](BRANCHES.md). The measurement scripts below predate those decisions. Their eligibility tiers and size estimates do not authorize any app action.

Measures how much disk agent worktrees (T3 Code, Claude, Codex, others) hold, how many of them and how many local branches are stale, and how long such a scan takes. Results are in [research/08](../../research/08-cleanup-disk-spike-results.md).

The separate [Phase 0 Windows safety fixture](WINDOWS-SAFETY.md) runs removal experiments inside a fresh temporary repo. Its setup, teardown and results are documented alongside the fixture.

The [Windows Recycle Bin fixture](WINDOWS-RECYCLE-BOUNDARY.md) tests whether a queued Shell deletion retains file identity across replacement of the file or its parent.

## Safety

**The three measurement scripts below only read repository and tool data.**

- Every git call goes through one wrapper in `scan.mjs` that refuses any subcommand outside a read-only allow-list: `worktree list`, `status`, `for-each-ref`, `merge-base`, `cherry`, `rev-list`, `log`, `diff`, `patch-id`, `rev-parse`, `symbolic-ref` (read form only), `ls-files` and `check-ignore`.
- Every git call uses `--no-optional-locks`, `-c core.fsmonitor=false`, `-c gc.auto=0`, `-c maintenance.auto=false`, `GIT_OPTIONAL_LOCKS=0` and `GIT_TERMINAL_PROMPT=0`. Diffs use `--no-ext-diff --no-textconv`. Nothing is fetched.
- File contents are never read. The walk reads names, sizes, link counts and mtimes only, plus the one-line `.git` pointer file that links a worktree to its repo.
- Symlinks and junctions are counted but never followed.
- The only file written is `scan.json`, in the `--out` folder you pass.

## Run

```sh
# 1. Scan (about 5 minutes on the reference machine). --out must be OUTSIDE any repo: scan.json contains private paths.
node scan.mjs --out "%TEMP%\cleanup-spike" [--root C:\Programming_Files] [--depth 4] [--skip-size]

# 2. Print anonymized aggregate tables (Markdown) from the raw scan.
node summarize.mjs "%TEMP%\cleanup-spike\scan.json" [--active-hours 24]
```

```sh
# Optional: sizes of the top-level children of ~/.t3, ~/.codex, ~/.claude (names and sizes only).
node homes.mjs [minMB=50]
```

Needs Node 20+ and git on `PATH`. No dependencies.

## What it looks at

- Tool containers: `~/.t3/worktrees`, `~/.codex/worktrees`, `~/.claude/worktrees`, `~/.cursor/worktrees`, and every `.claude/worktrees` and `.t3-worktrees` found under `--root`.
- Every main repo under `--root` (to `--depth`), plus any repo outside the root that a container folder points to. Each repo's `git worktree list --porcelain` supplies the registered worktrees.
- A folder in a container that no repo registers is an **orphan**. A registration whose folder is gone is a **stale registration**.

## Caveats

- Sizes are logical bytes (`GB` = GiB). Allocated size is reported once in the totals.
- Hard-linked files (pnpm) are counted in every worktree that links them. `GB excl. hard links` is the conservative figure for what deleting one worktree frees.
- "Merged" is measured against the local default branch and `origin/<default>` **as last fetched**. Nothing is fetched, so merges that happened on the remote since the last fetch are not seen. The merged counts are a lower bound.
- Tiers are computed in `summarize.mjs`, so they can be retuned without rescanning.
