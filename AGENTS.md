# GetContext

Know what your AI agents changed. A desktop Git client for AI-assisted development: review changes across repos, turn review notes into AI prompts, commit with AI in one click, and clean up stale branches and worktrees.

A free, open-source (MIT), lightweight, AI-first desktop Git client built for how developers work now: AI agents write most of the code, often several at once across repositories, branches and worktrees. The traditional Git client workflow of staging by hand, writing commit messages and navigating feature-heavy UIs no longer fits. GitKraken charges for features that matter less, GitHub Desktop is simple but has nothing for AI work, and VS Code is slow to open with a weak Git view. This app keeps the simplicity and replaces the rest with what AI development needs.

The developer's job shifts from writing changes to reviewing them, so review comes first. Repositories are discovered from parent folders, and every repository, branch and agent worktree with recent or uncommitted work appears in one list. Each checkout opens as one continuous review of local edits and commits; review marks follow file versions, so new edits come back to your attention. Line notes become one prompt to paste back into the agent's conversation, and one click drafts the commit message with AI and commits. Not every pain point is solved yet; when choosing what to build, favor what makes reviewing and steering parallel AI work faster.

Stack: Tauri 2 with a thin Rust core, Svelte 5 runes with plain Vite and strict TypeScript (no SvelteKit), the Git CLI, SQLite and a unified diff viewer.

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
- Website and live demo: [docs/WEBSITE.md](docs/WEBSITE.md); rerun the captures after a visible UI change.
- Remote repositories are deferred indefinitely; don't build them ([research 11 §9](docs/research/11-remote-environments.md)).
- When scope changes, keep FEATURES, PROPOSAL, CONCERNS, TODO and this file in sync.

## Localization

The app's interface speaks ten languages through whisper-i18n: every text a user sees comes from `src/locales/en.json`, with no hard-coded text in components (text from the Rust core, Git and the AI routes stays English). Edit `en.json` only; the other locale files are written by the tools, and every command needs `--dir src/locales` because the `whisper-i18n` block in package.json is the website's. Translations may lag during everyday work: `npm run check` runs `check:locales`, which reports them without failing. Before a release, run `npx whisper-i18n todo --dir src/locales`, translate what it lists following `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md` and [src/locales/TRANSLATING.md](src/locales/TRANSLATING.md), apply it with `npx whisper-i18n apply --dir src/locales <file>`, and make `npm run check:locales:release` pass.
