# Spikes

These are the throwaway scripts behind the measured numbers in the research docs. They were run once on 2026-11-30 (Windows 11, Git 2.56, Node 25) and kept here so the numbers can be reproduced. Raw outputs that list private repo names were left out on purpose. The aggregate results are in the docs listed below.

| Folder | What it measures | Results in |
|---|---|---|
| `git-engine/` | Repo discovery under a root folder (`discover.mjs`, `nested.mjs`), git process spawn cost (`spawn.mjs`), and `status` / `log` timing across all repos (`spike.mjs`) | [research/04 §6](../research/04-git-engine-and-architecture.md) |
| `ai-workflow/` | `scan.sh`: AI-trailer share, worktree inventory, branch naming, dirty counts | [research/02 §2](../research/02-ai-workflow.md) |
| `bundle-size/` | Production bundle sizes for Svelte 5 plus diff and highlighting candidates (CodeMirror 6, Shiki, Monaco, @pierre/diffs…). Run `npm install`, then `node build.mjs`. `results.json` holds the measured output. | [research/03 §5](../research/03-app-shell-and-frontend.md) |
| `cleanup/` | Disk held by agent worktrees, safety tiers, stale branches and scan timing (`scan.mjs`, `summarize.mjs`, `homes.mjs`). Has its own [README](cleanup/README.md). | [research/08](../research/08-cleanup-disk-spike-results.md) |

**Safety:** the git scripts are strictly read-only. They use `--no-optional-locks`, `GIT_OPTIONAL_LOCKS=0`, `-c core.fsmonitor=false`, and only the commands `status`, `log`, `ls-files` and `check-ignore`. The default root is `C:\Programming_Files`; pass a different path as the first argument.
