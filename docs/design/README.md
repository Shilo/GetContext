# Design

| Path | What it is |
|---|---|
| [mockup.html](mockup.html) | The **working** mockup. Future design iterations edit this file (or replace it), after archiving the previous version first. Small fixes since the v0.2 archive: the diff is **unified by default at all widths**, and the collapsed rail now shows a **settings button**. |
| [archive/](archive/) | **Frozen** past attempts, each with its HTML, screenshots, and the user's feedback on it. Never edit an archived attempt. |

## Working-mockup screenshots

| Folder | What |
|---|---|
| [screenshots/free-up-space/](screenshots/free-up-space/) | The **Free up space** page (2026-11-30): the low-disk indicator in the rail, scanning, the overview in dark and light, each disclosure section, and both confirmations. Captured with [tools/capture-free-up-space.mjs](tools/capture-free-up-space.mjs). Reach it in the mockup via Ctrl+K → "Free up space…", Settings, or the disk icon in the rail. Spec: [research 07](../research/07-stale-worktrees-and-branches-cleanup.md); numbers: [08](../research/08-cleanup-disk-spike-results.md). Its default view has about 14 chrome elements, slightly over the ~12 target, which the simplicity review should address. |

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
