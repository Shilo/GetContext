# Design spike — docs index

Research and design for a lightweight, AI-era Git client that reviews agent-written code across many repos. No app code exists yet.

| Doc | What it covers |
|---|---|
| [PROPOSAL.md](PROPOSAL.md) | **Start here.** The combined decisions: positioning, scope, stack, architecture, UX, roadmap, risks |
| [research/01-competitive-landscape.md](research/01-competitive-landscape.md) | About 25 Git GUIs and AI-era tools, a comparison matrix, gaps, patterns to steal |
| [research/02-ai-workflow.md](research/02-ai-workflow.md) | How Claude Code, Codex, Cursor and others use git (worktrees, branches, trailers); measured data from this machine; feature ranking |
| [research/03-app-shell-and-frontend.md](research/03-app-shell-and-frontend.md) | Tauri vs Electron vs native; whether a web-only app is feasible; Svelte; the diff and highlighting stack; measured bundle sizes; packaging |
| [research/04-git-engine-and-architecture.md](research/04-git-engine-and-architecture.md) | git CLI vs gix vs libgit2; repo discovery; tiered refresh; safety when agents run git at the same time; IPC; benchmarks on 500 local repos |
| [research/05-ux-and-visual-design.md](research/05-ux-and-visual-design.md) | Information architecture, user flows, keyboard model, OKLCH design tokens (dark and light), wireframes |
| [research/06-challenge-review.md](research/06-challenge-review.md) | Adversarial review of the proposal |
| [design/mockup.html](design/mockup.html) | Interactive visual mockup (open it in a browser) |

The spike scripts (read-only benchmarks and bundle-size builds) were kept outside the repo, in the session scratchpad.
