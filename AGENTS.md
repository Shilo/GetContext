# Intuitive Git Client

A lightweight desktop companion for reviewing AI agent work across many Git repositories and worktrees. It discovers repositories under parent folders, opens on Recent work and gives each checkout one continuous review (Review, History, Browse repo). Stack: Tauri 2 with a thin Rust core, Svelte 5 runes with plain Vite and strict TypeScript (no SvelteKit), the Git CLI, SQLite and a unified diff viewer.

Design: simplicity first, with GitHub Desktop-style progressive disclosure and dark and light themes. The app complements Claude Code, Codex and T3 Code and never becomes its own workflow: no launching agents, no terminal or chat. AI commit, pull request and review actions run only on a click, through the route chosen in Settings › AI, with no fallback. Nothing writes, pushes or deletes without a click; background Git takes no locks; API keys live only in the OS credential store (Windows Credential Manager); the owner's projects under C:\Programming_Files are read-only.

## Docs

- Mandate and definition of done: read [HANDOFF.md](HANDOFF.md) first; its safety rules (§7.1) are non-negotiable.
- Code style, commands and testing: follow [docs/CODE-STYLE.md](docs/CODE-STYLE.md) before editing code.
- What's left: [TODO.md](TODO.md); add new items there first.
- Verification and release gates: [docs/STATUS.md](docs/STATUS.md); record native checks there.
- Features: [docs/FEATURES.md](docs/FEATURES.md); test every new idea against §6.
- Decisions: [docs/PROPOSAL.md](docs/PROPOSAL.md) wins over FEATURES, which wins over docs/research/ and the older HANDOFF layout.
- Risks and the clutter concern: [docs/CONCERNS.md](docs/CONCERNS.md); justify any new always-visible control against §1.
- UI: [DESIGN.md](DESIGN.md), [PRODUCT.md](PRODUCT.md) and [docs/design/](docs/design/README.md) for current designs and the archive.
- AI routes: [docs/spikes/ai-commit/MODULAR-AI.md](docs/spikes/ai-commit/MODULAR-AI.md).
- Remote repositories are deferred indefinitely; don't build them ([research 11 §9](docs/research/11-remote-environments.md)).
- When scope changes, keep FEATURES, PROPOSAL, CONCERNS, TODO and this file in sync.
