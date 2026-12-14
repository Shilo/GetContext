# Code style and practices

How to write, test and commit code in this repository. Product decisions live in [PROPOSAL](PROPOSAL.md) and [FEATURES](FEATURES.md); safety rules in [HANDOFF §7.1](../HANDOFF.md).

## Code

- Rust: Git, discovery, storage, watching, AI and cleanup logic belong in `crates/getcontext-core`. Keep `src-tauri` commands thin: IPC, argument checks and window handling.
- Run background Git only through `background_command` in [git.rs](../crates/getcontext-core/src/git.rs) (no optional locks, gc, maintenance or fsmonitor; quotepath off; no terminal prompt). Never spawn git another way.
- Platforms: the app runs on Windows, macOS and Linux. In Rust, keep each platform's code behind `#[cfg(windows)]`, `#[cfg(target_os = "macos")]` or `#[cfg(unix)]` in the module that owns the behavior, and give the others a clear "not available" message rather than a silent no-op. In the UI, take shortcuts and platform words from [platform.ts](../src/platform.ts): Ctrl is ⌘ on macOS.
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
- Unit tests: `npm test [-- <file filter>]`, `cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml` and `cargo test --locked --manifest-path src-tauri/Cargo.toml`
- UI tests: `npm run test:e2e` (Playwright against Vite, `tests/frontend/`): Edge as the Windows app and WebKit as the macOS and Linux apps; add `--project=edge` or `--project=webkit` for one
- Native smoke: `node tests/e2e/native.mjs [--review | --cleanup]` on Windows; read [tests/e2e/README.md](../tests/e2e/README.md) first
- Packaged launch: `node tests/e2e/native-launch.mjs --bundle nsis|app|deb` after a `--debug` build; CI runs it on each system
- Installer: `npm run tauri build` makes this system's formats. Releases are built only by hand, with the Release workflow on GitHub; CI (`.github/workflows/ci.yml`) checks every push on all three systems
- Website: `npm run site:build`, `npm run site:serve` and `npm run site:shots`; read [WEBSITE.md](WEBSITE.md) first

## Testing

- While iterating, run only the test that covers your change. When done, run check, `npm test` and `cargo test` once, plus the UI or native specs for what you changed. Docs-only changes need none.
- Test at the cheapest level that proves it: Rust tests for Git and cleanup logic, Vitest for TS logic, Playwright for UI wiring, native smoke for IPC and real desktop behavior. Code for macOS or Linux is proven in CI or a Linux container, never assumed.
- Use generated, disposable repositories ([tests/fixtures/](../tests/fixtures/README.md)). Test cleanup only on disposable folders.
- Rerun a passed check only after changing code it covers. A failure your change can't explain: rerun it once alone; if it passes, report a suspected flake.
- Add a test only for changed behavior no existing test catches: a bug fix gets one regression test, a behavior change updates the tests that cover it, refactors and styling get none.
- If another agent started you, run no checks, builds or servers unless your brief names the exact command.
- Never weaken, skip or delete a test or change its expected values just to make it pass; if the test is wrong, fix it and say why. Record native verification in [STATUS](STATUS.md).

## Practices

- Think before coding: state non-obvious assumptions. If a request is ambiguous, contradicts the code or docs, or has a simpler alternative, say so; ask only when a wrong guess is costly to undo. Push back with evidence.
- Goal-driven: before changing behavior, decide how you will prove it works (for a bug, a failing test first), then iterate until that check passes.
- KISS and YAGNI: no feature, dependency, option or abstraction without a real need.
- DRY: search for an existing helper, type or constant before writing one and reuse it; extract shared code when a second caller needs it, not before.
- Fix the root cause in the code all callers share, not only where the symptom shows.
- Stay in scope: no unrequested refactors, renames, reformatting or restyling; mention unrelated issues instead.
- Never revert, stash, reformat or commit changes you did not make; the owner and other agents work in this tree.
- Surface errors: no empty catch, placeholder value or silent fallback unless documented as intended.
- For material UI changes, capture before and after in both themes and exercise the real task.
- Delete code your change makes dead; no commented-out code. Comments explain why, not what changed.
- Report what you verified, what failed and what you skipped; never claim a check you did not run.
- Use American English and no em dashes.
- Follow the [Conventional Commits](https://www.conventionalcommits.org/) standard for every commit (for example `feat: ...`, `fix: ...`, `docs: ...`). Don't push or add a remote unless asked.
