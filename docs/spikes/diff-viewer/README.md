# Diff viewer bake-off

**Recommend @pierre/diffs 1.7.2 behind an app-owned adapter, loaded on demand.** It preserved Git’s hunks and found deleted as well as added text. Both viewers copied a 200-line addition exactly. Pierre’s highlighting startup and installed asset footprint are the main risks to check in the Tauri spike before freezing the viewer.

## Run

From this directory, use Node 25, Git and Edge.

```powershell
npm ci
npm run benchmark
```

`DIFF_RUNS` sets the number of repetitions per configuration (default three). `DIFF_BROWSER_PATH` overrides the Edge executable with another Chromium executable. The runner writes [results.json](results.json) and serves the Vite production output on an ephemeral loopback port while it runs. It creates a new Git repository under the system temporary directory, uses an empty Git configuration, and removes the fixture repository once Git has produced the snapshots and patches. The fixture data is served from memory.

## Method

- One JavaScript file with 50,000 lines before and after. Git reports 25,200 additions and 25,200 deletions over 25 hunks, including a pure insertion, a pure deletion and 23 replacements. Both viewers receive the same snapshots. Pierre parses Git’s patch. CodeMirror uses its own diff in one configuration and a small `diffConfig.override` adapter fed by Git’s zero-context patch in the other. CodeMirror uses its JavaScript grammar. Pierre uses one module worker with the Shiki JavaScript engine.
- Fresh headless Edge page and browser context for each run, with configuration order reversed every other run. Test initial unified layout at 1,440 and 540 pixels wide. Record mount time through two animation callbacks and elapsed localhost navigation time to the first visible syntax tokens.
- Send a wheel event to the viewer. Then advance its actual scrollbar by 180 pixels per animation callback for 2.5 seconds. Count callback intervals, intervals over 20 ms and viewport-center samples without a code row or collapsed-hunk placeholder. Jump individually to 25%, 50%, 75% and 95% of the current scroll extent and check a row or placeholder appears at the center. Callback cadence is a headless Chromium proxy for responsiveness. The jump checks confirm eventual rendering at scattered positions.
- Click the start of the first added line, scroll the other endpoint into view, Shift-click line 200 and send Ctrl+C. Check the headless browser clipboard against the complete fixture text for those 200 lines, normalizing CRLF. Pierre uses its line-number selection UI plus a small Ctrl+C adapter that reads the selected same-side range from the source model. CodeMirror uses its built-in text selection and copy. Pierre’s adapter would need a serializer for mixed-side selections.
- Use each viewer’s find panel. Search for one unique added marker and one unique deleted marker, both near the end, and verify that find-next scrolls a matching row into view when the panel reports a match. This exercises viewer search across virtual rows.
- Gzip each minified production asset independently with Node’s default gzip settings. Report the static import graph for the shared harness and each viewer, loopback asset requests through the first visible syntax tokens, and the full emitted Pierre asset set excluding the harness and CodeMirror. The generated fixture, tooling and Vite manifest are excluded. These byte counts measure build artifacts. Tauri installer compression and WebView2 performance still need measurement.

API references are the [Pierre viewer documentation](https://diffs.com/docs) and the [CodeMirror reference](https://codemirror.net/docs/ref/).

## Results

Three runs per configuration on Windows 11 with headless Edge. Times and frame rates are medians unless a range is shown. Asset sizes use KiB.

| Measure | Pierre CodeView | CodeMirror unified | CodeMirror unified with Git ranges |
|---|---:|---:|---:|
| Unified on initial load at 1,440 and 540 px | 3/3 | 3/3 | 3/3 |
| Hunks or chunks | 25 | 1 | 25 |
| Lines reported changed on each side | 25,200 | 49,008 | 25,200 |
| Mount, including two animation callbacks | 98 ms | 65 ms | 49 ms |
| Navigation to visible syntax tokens | 6.87 s | 182 ms | 156 ms |
| Continuous scroll, median (min–max) | 60.0 (57.2–60.0) FPS | 60.0 (57.6–60.0) FPS | 60.0 (57.6–60.0) FPS |
| 95th-percentile frame interval | 16.7–16.8 ms | 16.7–16.8 ms | 16.8 ms |
| Empty viewport-center samples during scroll | 0 | 0 | 0 |
| Mounted code rows across the four jump targets | 49–61 | 2,101 | 101–1,096 |
| Clipboard matched all 200 selected added lines | 3/3 | 3/3 | 3/3 |
| Found and reached added marker | 3/3 | 3/3 | 3/3 |
| Found and reached deleted marker | 3/3 | 0/3 | 0/3 |
| Viewer static import graph, gzip | 161.1 | 136.1 | 136.1 |
| Assets requested through visible syntax tokens, gzip, including harness | 328.1 | 138.3 | 138.3 |

Each configuration had one callback interval over 20 ms across three runs. All 36 scroll jumps reached a mounted code row or collapsed-hunk placeholder. Pierre’s top-of-file JavaScript highlights appeared after 6.18–7.06 seconds. Its full Vite asset set was 21.49 MiB raw and 4.39 MiB when each asset was gzipped independently. The package emitted lazy grammars and engines beyond those requested by this fixture. Both figures matter for Tauri because bundled lazy assets still ship with the app.

CodeMirror’s default merge reported its one broad chunk as precise even though its changed line counts differed from Git’s by 23,808 on each side. Git ranges restored line-level parity on this fixture. CodeMirror’s search operates on the current text document, so supplying Git’s ranges left the deletion widget outside built-in find. The Git adapter supplies line ranges and would also need token-level change ranges to match Pierre’s intra-line diff behavior.

Keep Pierre as the candidate for the review view and load it after the app shell. Before freezing it, measure plain-text-first rendering and a reduced grammar set in WebView2 against the starter budgets for frontend size and installer size. Keep CodeMirror with Git-sourced ranges as the fallback if the highlighting footprint proves too high. That fallback would need search and navigation across deleted rows. This experiment covers one synthetic JavaScript fixture, same-side added-line clipboard copy and headless Edge. It leaves mixed-side copy, other file shapes, installer size and compositor performance for app integration testing.
