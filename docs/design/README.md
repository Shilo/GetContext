# Design

| Path | What it is |
|---|---|
| [mockup.html](mockup.html) | The **working** mockup with the combined checkout picker, collapsed rail, visible Open in and AI-first commit. |
| [SIMPLICITY.md](SIMPLICITY.md) | Online comparison, control inventory, reviewer debate, decision and participant test plan. |
| [CLONE-HANDOFF.md](CLONE-HANDOFF.md) | User journey, interaction states, and acceptance checks for cloning a remote repository. |
| [REDESIGN-HANDOFF.md](REDESIGN-HANDOFF.md) | Research and design mandate for rethinking the AI-native workflow. |
| [REDESIGN.md](REDESIGN.md) | **Proposal awaiting approval:** work-first layout, one continuous Review, AI-first commit and pull request. Evidence, tradeoffs and the decisions needed. |
| [redesign/](redesign/README.md) | Four interactive layouts on one fixture, the first-use task sheets, a command-line driver and screenshots. |
| [CLONE.md](CLONE.md) | URL-first clone interaction, destination handling and recovery. |
| [simplicity/](simplicity/) | Three interactive layout comparisons with matching fixtures and screenshots. |
| [archive/](archive/) | **Frozen** past attempts, each with its HTML, screenshots, and the user's feedback on it. Never edit an archived attempt. |

## Working-mockup screenshots

| Folder | What |
|---|---|
| [screenshots/simplicity-review/](screenshots/simplicity-review/README.md) | Desktop, narrow, light, dark and colorblind Changes, checkout browsing, commit, hand-off and simplified cleanup. |

## Archive

| Attempt | Summary | User verdict |
|---|---|---|
| [2026-11-30-v0.2-three-pane](archive/2026-11-30-v0.2-three-pane/README.md) | Three panes (sidebar · list · diff), tabs, visible commit box, cross-repo "What's new" | Function is right, but too much on screen. The **collapsed icon-rail sidebar is the preferred default**. The sidebar categories are confusing |
| [2026-11-30-v0.2-cleanup-baseline](archive/2026-11-30-v0.2-cleanup-baseline/README.md) | Handoff baseline with unified diff, Settings in the rail, and Free up space | The simplicity review carries forward the feedback on the three-pane attempt. The cleanup screen awaits evaluation |

## Rule for new design directions
Before changing `mockup.html` substantially:
1. Copy it to `archive/<date>-<short-name>/mockup.html`.
2. Capture screenshots with [tools/capture-screenshots.mjs](tools/capture-screenshots.mjs). It uses headless Edge through `playwright-core` and needs no browser download. Run `npm i playwright-core` in a scratch folder, then `node capture-screenshots.mjs <abs-path-to-mockup.html> <out-dir>`. It drives the mockup's global `S` state and `render()`, so adjust the shot list for new mockups.
3. Write a short README with what the attempt was and the user's feedback on it.
4. Add a row to the table above.
