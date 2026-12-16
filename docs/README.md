# GetContext documentation

Know what your AI agents changed. A desktop Git client for AI-assisted development: review changes across repos, turn review notes into AI prompts, commit with AI in one click, and clean up stale branches and worktrees.

The Windows app is in integration and hardening. Start with the [user guide](../README.md), [current status](STATUS.md) and [remaining work](../TODO.md). The [project guide](../AGENTS.md) explains decisions and the reading order.

| Doc | What it covers |
|---|---|
| [Brand assets](brand.md) | Download logos and icons, link to GetContext and rebuild the artwork |
| [FEATURES.md](FEATURES.md) | **Start here.** Every feature by status, the AI-native features (including AI-first commit and T3 Code), and how to judge new ideas |
| [CONCERNS.md](CONCERNS.md) | **Open concerns and to-dos:** simplicity review (visual clutter / cognitive load), AI commit, T3 Code, risks, unanswered questions, backlog |
| [PROPOSAL.md](PROPOSAL.md) | **The authoritative decisions (v0.2):** positioning, scope, stack, architecture, concurrency rules, error states, roadmap, risks, decision log |
| [Design index](design/README.md) | [Current review design and screenshots](design/REVIEW-ACTIONS.md), earlier prototypes, tests and archives |
| [Review actions](research/17-review-actions.md) | Two independent expert critiques, commit safety, labels and test design |
| [Review clutter](research/16-review-clutter.md) | Disclosure, keyboard access, control budget and a local first-click test |
| [Review layout](research/15-review-layout.md) | Evidence for worktree navigation, density and independent review marks |
| [Interrupted review](research/14-interrupted-review.md) | Resuming a file, recovering feedback, keyboard interaction and open questions |
| [AI workflow audit](research/13-ai-workflow-audit.md) | Competitors, empirical studies, Git semantics, accessibility and design tradeoffs |
| [Parallel review research](research/12-parallel-review.md) | Primary sources and product decisions behind the review update |
| [Work-first research](research/10-redesign-research.md) | Earlier product and workflow evidence following the [challenge round](research/09-challenge-round.md) |
| [Remote environments](research/11-remote-environments.md) | Deferred indefinitely |
| [The app as a website](research/18-web-version.md) | Research spike: what a static page on GitHub Pages can and cannot do, how existing web Git tools reach a repository, and the one route that gives a review-only web edition |
| [research/01-competitive-landscape.md](research/01-competitive-landscape.md) | About 25 Git GUIs and AI-era tools, a comparison matrix, gaps, patterns to steal |
| [research/02-ai-workflow.md](research/02-ai-workflow.md) | How Claude Code, Codex, Cursor, T3 and others use git; measured data from this machine. *Partly superseded; see its banner* |
| [research/03-app-shell-and-frontend.md](research/03-app-shell-and-frontend.md) | Tauri vs Electron vs native; web-only feasibility; Svelte; the diff and highlighting stack; bundle sizes; packaging |
| [research/04-git-engine-and-architecture.md](research/04-git-engine-and-architecture.md) | git CLI vs gix vs libgit2; repo discovery; refresh; agent concurrency safety; IPC; benchmarks on 500 local repos |
| [research/05-ux-and-visual-design.md](research/05-ux-and-visual-design.md) | Information architecture, flows, keyboard model, OKLCH tokens, wireframes. *Partly superseded; see its banner* |
| [research/06-challenge-review.md](research/06-challenge-review.md) | Adversarial review that produced proposal v0.2 |
| [research/07-stale-worktrees-and-branches-cleanup.md](research/07-stale-worktrees-and-branches-cleanup.md) | Why AI development leaks worktrees and branches; each tool's cleanup and its bugs; squash-merge detection; the safety model; the "Free up space" page design |
| [research/08-cleanup-disk-spike-results.md](research/08-cleanup-disk-spike-results.md) | Read-only measurements of worktree disk usage, safety tiers and stale branches on this machine |
| [spikes/](spikes/README.md) | Read-only benchmark and bundle-size scripts behind the numbers |

**Precedence:** where docs disagree, PROPOSAL v0.2 wins over FEATURES.md, which wins over the research docs. Keep FEATURES, PROPOSAL, CONCERNS and AGENTS.md in sync when scope changes.
