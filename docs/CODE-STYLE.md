# Code style and practices

How to write, test and commit code in this repository. Product decisions live in [PROPOSAL](PROPOSAL.md) and [FEATURES](FEATURES.md); safety rules in [HANDOFF §7.1](../HANDOFF.md).

## Code

- Rust: Git, discovery, storage, watching, AI and cleanup logic belong in `crates/igc-core`. Keep `src-tauri` commands thin: IPC, argument checks and window handling.
- Run background Git only through `background_command` in [git.rs](../crates/igc-core/src/git.rs) (no optional locks, gc, maintenance or fsmonitor; quotepath off; no terminal prompt). Never spawn git another way.
- Svelte: runes only (`$state`, `$derived`, `$props`, `$effect`); no `export let` or stores. Put logic in a plain `.ts` module beside the component with a colocated `*.test.ts`; components mostly render. IPC wrappers live in `*-client.ts`.
- Styling: use the tokens in [shell.css](../src/shell.css) and [work.css](../src/work.css); add no new color literals. Dark and light only.
- Diff viewer: read [src/diff/README.md](../src/diff/README.md); syntax highlighting stays in the worker.
- Add a dependency only with a real need (size and startup are goals), pin the exact version (`npm install -E`) and commit the lockfiles.

## UI

- Justify every new always-visible control against the clutter concern ([CONCERNS §1](CONCERNS.md)). Prefer tooltips, accessible names, menus and the Ctrl+K palette.
- Keep keyboard and touch cues, checkout identity, write scope and warnings visible.
- Unified diff is the default at every width; split is opt-in.
- Use the Impeccable skill for UI design and review, with [PRODUCT.md](../PRODUCT.md) and [DESIGN.md](../DESIGN.md) as context.
- Design options: one side-by-side sheet, one variable at a time, both themes, one recommendation.
- Archive a mockup (HTML, screenshots, feedback) under [design/archive/](design/README.md) before a new direction replaces it; never edit an archived attempt.

## Commands

Run from the repo root.

- Dev: `npm run dev` (Vite, port 1420) or `npm run tauri dev`
- Type check: `npm run check` (fails on warnings)
- Unit tests: `npm test [-- <file filter>]` and `cargo test --locked --manifest-path crates/igc-core/Cargo.toml`
- UI tests: `npm run test:e2e` (Playwright against Vite, `tests/frontend/`)
- Native smoke: `node tests/e2e/native.mjs [--review | --cleanup]`; read [tests/e2e/README.md](../tests/e2e/README.md) first
- Installer: `npm run tauri build -- --bundles nsis`

## Testing

- While iterating, run only the test that covers your change. When done, run check, `npm test` and `cargo test` once, plus the UI or native specs for what you changed. Docs-only changes need none.
- Test at the cheapest level that proves it: Rust tests for Git and cleanup logic, Vitest for TS logic, Playwright for UI wiring, native smoke for IPC and real Windows behavior.
- Use generated, disposable repositories ([tests/fixtures/](../tests/fixtures/README.md)). Test cleanup only on disposable folders.
- Never weaken, skip or delete a test to make it pass. Record native verification in [STATUS](STATUS.md).

## Practices

- KISS and YAGNI; reuse before writing a new helper; fix root causes in shared code.
- Stay in scope: no unrequested refactors, renames or restyling. Never revert or commit changes you did not make.
- Surface errors: no empty catch or silent fallback unless documented as intended.
- Delete code your change makes dead. Comments explain why, not what changed.
- Report what you verified, what failed and what you skipped.
- Commit subjects are short imperative sentences without prefixes, matching the history. Don't push or add a remote unless asked.
