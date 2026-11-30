# Design

| Path | What it is |
|---|---|
| [mockup.html](mockup.html) | The **working** mockup. Future design iterations edit this file (or replace it), after archiving the previous version first. Small fixes since the v0.2 archive: the diff is **unified by default at all widths**, and the collapsed rail now shows a **settings button**. |
| [archive/](archive/) | **Frozen** past attempts, each with its HTML, screenshots, and the user's feedback on it. Never edit an archived attempt. |

## Archive

| Attempt | Summary | User verdict |
|---|---|---|
| [2026-11-30-v0.2-three-pane](archive/2026-11-30-v0.2-three-pane/README.md) | Three panes (sidebar · list · diff), tabs, visible commit box, cross-repo "What's new" | Function is right, but too much on screen. The **collapsed icon-rail sidebar is the preferred default**. The sidebar categories are confusing |

## Rule for new design directions
Before changing `mockup.html` substantially:
1. Copy it to `archive/<date>-<short-name>/mockup.html`.
2. Capture screenshots with [tools/capture-screenshots.mjs](tools/capture-screenshots.mjs). It uses headless Edge through `playwright-core` and needs no browser download. Run `npm i playwright-core` in a scratch folder, then `node capture-screenshots.mjs <abs-path-to-mockup.html> <out-dir>`. It drives the mockup's global `S` state and `render()`, so adjust the shot list for new mockups.
3. Write a short README with what the attempt was and the user's feedback on it.
4. Add a row to the table above.
