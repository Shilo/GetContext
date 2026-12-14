# 03 — App shell and frontend stack

Researcher 3 of 5. Date of research: 2026-11-30. Scope: desktop shell, web-only feasibility, frontend framework, diff/code-viewing stack, a bundle-size spike, and Windows-first packaging.

Status labels used below: **[verified]** = checked against a primary source or measured locally today; **[secondary]** = from blogs or aggregators with stated methodology; **[unverified]** = estimate or a figure I could not confirm. Treat unverified figures as orders of magnitude, not facts.

---

## TL;DR

- **Shell: Tauri 2 is the right choice, but for the right reasons.** Its real wins on Windows are a ~3-10 MB installer (vs ~100 MB for Electron), no bundled Node or Chromium, a Rust backend where Git work belongs (gix/git2, file watching, repo discovery), and a mature updater, signing and plugin story. It does **not** give a big RAM win over Electron on Windows. WebView2 *is* Chromium, and independent Windows measurements put an idle Tauri app within about 5-20% of Electron. The RAM win comes from **architecture**: one window, a lean frontend, virtualized rendering, and heavy work in Rust, not in JS.
- **Web-only: no.** A pure browser or PWA can't do this job. A Ungit-style local server plus browser UI works, but it is strictly worse than Tauri for a desktop review tool. Verdict below.
- **Framework: Svelte 5 (runes) + plain Vite**, without SvelteKit. Use bits-ui (with shadcn-svelte copy-in components where useful), TanStack Virtual, and runes-based class stores.
- **Diff stack:** Rust computes the diff, word-level intraline ranges and syntax tokens for the visible window only. A custom virtualized Svelte row renderer draws split and unified views. Use **Shiki with the JS regex engine in a Web Worker** as the bootstrap or fallback highlighter. Load CodeMirror 6 lazily, and only if a full "file viewer with search/selection" is required. **Do not use Monaco** (800 KB gz minimum, 3.2 MB gz full). @pierre/diffs is the best off-the-shelf option, if one is wanted for an MVP.

---

## 1. Shell options compared

### 1.1 Current versions (verified 2026-11-30 via GitHub/npm APIs)

| Project | Latest | Date | Notes |
|---|---|---|---|
| Tauri (core, CLI, @tauri-apps/api) | **2.13.0** | 2026-11-28 | 2.12.6 on 2026-11-16; 2.12.0 2026-09-26 |
| Electron | 45.5.0 (stable lines 43/44/45) | 2026-11-24 | E40 shipped Jan 2026 with Chromium 144 |
| Wails | **v3.1.0** (v3.0.0 final 2026-10-26) | 2026-11-01 | v3 finally stable; v2.17.1 maintained |
| Electrobun | v2.0.8 betas (v1 stable Feb 2026) | 2026-11-29 | Bun runtime; system webview or CEF |
| Neutralinojs | v6.11.0 | 2026-11-30 | |
| Iced | 0.14.0 | 2025-12-07 | No release in ~12 months; a11y only in a fork |
| Slint | 1.19.1 | 2026-11-24 | |
| egui | 0.37.0 | 2026-10-15 | |
| Dioxus | 0.7.11 / 0.8.0-alpha.4 | 2026-11-27 | Native renderer (Blitz) still alpha-grade |
| gpui (crates.io) | 0.2.2 (stale); Zed itself v1.30.2 | 2026-11-25 (Zed) | Official crate frozen, several forks; gpui-component 0.7.0 [secondary] |
| Avalonia | 12.2.0 (11.3.23 LTS) | 2026-11-23 | SourceGit on 11.3.22 per its notes [verified] |
| GitButler (Tauri+SvelteKit Git client) | 0.23.5 | 2026-11-20 | Precedent for exactly this stack |
| SourceGit (Avalonia Git client) | v2026.25 | 2026-11-30 | |
| WebView2 runtime on this machine | 158.0.4370.45 | — | Evergreen, already installed on Windows 11 |

### 1.2 The honest Windows RAM picture

The claim that Tauri uses a tenth of Electron's RAM does **not** hold on Windows:

- **Tauri issue #5889** (Postman engineer, Windows 10, Resource Monitor) measured Tauri at 399 MB against Electron at 318 MB for postman.com, and 370 MB against 312 MB for vscode.dev. Tauri was *higher*. On Linux with USS/PSS, the two were roughly equal (Tauri 125/185 MB, Electron 118/207 MB). [verified, https://github.com/tauri-apps/tauri/issues/5889]
- **Dawloom, Oct 2026** (Windows 11, Tauri 2.12.3 vs Electron 44.4.5): private memory was 142 MB for Tauri and 149 MB for Electron, within 5%. They recommended WPF or Avalonia for lowest RAM. [secondary; original post not found, reported by tech-insider.org]
- **Better Stack, Jul 2026** (same app, FFmpeg bundled): Tauri 57 MB bundle / 311 ms start / 109 MB idle; Electron 323 MB / 273 ms / 128 MB; Electrobun 418 MB / 773 ms / 208 MB. [secondary, https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/]
- Blog figures such as 42 MB vs 168 MB are mostly macOS (WKWebView) or unsourced.

Why: a WebView2 app spawns browser, GPU, renderer, network and utility processes, which is the same multi-process Chromium model as Electron. Tauri saves Node.js and some per-app Chromium duplication. Process sharing only happens when apps use the *same user data folder*, and they don't. Task Manager attributes the processes to the host app, so they count against you. When measuring, sum the private working set of the app exe **plus all child `msedgewebview2.exe` processes**.

**Local baseline on this machine (measured today, PowerShell `Get-Process`):** VS Code ran 20 processes at **945 MB working set / 2,183 MB private**. That is the pain point. A realistic Tauri target for this app is **roughly 90-150 MB total at idle** (WebView2 baseline about 70-100 MB plus the Rust core plus a lean UI), **6-15x less than this VS Code instance**. The gain comes mostly from not being an extensible IDE, not from Tauri versus Electron. [estimate; build a measurement harness in the first prototype]

### 1.3 Comparison table

Installer, idle-RAM and cold-start figures are realistic ranges for a small single-window app on Windows. Sources and confidence are in the notes column.

| Shell | Installer (Win) | Idle RAM (Win) | Cold start | DX | Theming | Text / diff rendering | Accessibility | Cross-platform maturity | Hiring / ecosystem | Notes |
|---|---|---|---|---|---|---|---|---|---|---|
| **Tauri 2** (Rust + WebView2/WKWebView/WebKitGTK) | **3-10 MB** NSIS/MSI (WebView2 bootstrapper adds 0-1.8 MB; offline runtime about 127 MB) [verified, Tauri docs] | 90-150 MB (≈ Electron ±20%) [secondary] | 0.3-0.6 s [secondary] | Good. Vite HMR plus Rust; Rust compile times are the main tax | Full CSS | Browser-grade text (DirectWrite via Chromium on Win); excellent | Browser a11y tree (good) | Win/mac good; Linux WebKitGTK weak | Web devs plus some Rust | Rendering differs per OS engine (WebKit vs Chromium) |
| **Electron** | 80-110 MB [secondary] | 110-200 MB [secondary] | 0.3-1 s | Best-in-class tooling | Full CSS | Identical Chromium everywhere; excellent | Good | Excellent, identical on all OSes | Largest | Node backend; Git via child process or nodegit |
| **Wails v3** (Go + system webview) | 8-15 MB [unverified] | ≈ Tauri (same WebView2) | ≈ Tauri | Good, Go is simple | Full CSS | Same as Tauri | Same as Tauri | v3 only stable since Oct 2026 | Go devs | Go Git libs (go-git) weaker than gix/libgit2 for diffs |
| **Electrobun** (Bun + webview/CEF) | ~13-16 MB with system webview; much larger with CEF [verified, Electrobun docs] | 208 MB in Better Stack's test [secondary] | 773 ms [secondary] | TS end-to-end; bsdiff delta updates (~14 KB) | Full CSS | Same as host webview | Same | v1 Feb 2026, now v2 betas; Win ARM beta | Small | Promising, too young for a bet |
| **Neutralinojs** | 1-3 MB [unverified] | ≈ WebView2 baseline | Fast | Weak native API, extension process model | Full CSS | Same as Tauri | Same | Mature but niche | Tiny | No real backend language for Git |
| **gpui** (Zed) | 15-40 MB [unverified] | Zed: 142-222 MB with a project open [secondary]; a small app is far lower | Very fast | Hard. Crate frozen at 0.2.2, forks, sparse docs | Code-level theming | Best-in-class GPU text (DirectX 11 on Win) | Weak | Win port shipped 2025, still young | Very small | Ideal *quality*, worst *risk* |
| **Iced** | 5-15 MB [unverified] | 30-80 MB [unverified] | Fast | Elm-style, verbose | Code themes | Good (cosmic-text) | Fork only | Moderate; last release Dec 2025 | Small | |
| **Slint** | 5-10 MB [unverified] | 20-60 MB [unverified] | Fast | DSL plus Rust; good tooling | Styles | Good | AccessKit (winit backend) | Good, embedded heritage | Small | GPLv3, royalty-free desktop, or commercial |
| **egui** | 5-10 MB [unverified] | 30-80 MB [unverified] | Fast | Easiest Rust GUI | Limited "pretty" | OK; immediate mode redraws | AccessKit on by default | Good | Medium (Rust) | Looks like a tool, not a "modern pretty UI" |
| **Dioxus native / Blitz** | Small | Low | Fast | React-like Rust | CSS subset | Immature | Partial | Alpha | Small | Not production-ready for this |
| **Avalonia (C#)** — SourceGit | 20-60 MB (NativeAOT about 18 MB+) [secondary/unverified] | 60-150 MB [unverified] | 0.3-1 s (NativeAOT faster) | Very good (XAML, Rider/VS) | Strong styles, Fluent | Good (Skia); AvaloniaEdit for code | Good on Win | Mature (v12 in 2026) | .NET devs | Strongest *native* alternative; proven by SourceGit |
| **WinUI 3** | 40-80 MB self-contained [unverified] | 60-120 MB [unverified] | Moderate | OK, tooling friction | Fluent | Excellent DirectWrite | Excellent (UIA) | **Windows only** | .NET devs | Rules out macOS/Linux "later" |
| **Qt 6** (QML/Widgets) | 30-60 MB [unverified] | 40-100 MB [unverified] | Fast | C++/QML; heavy toolchain | QML styles | Excellent | Good | Excellent | Medium | LGPL obligations or a commercial licence |
| **Flutter desktop** | 20-30 MB [unverified] | 80-150 MB [unverified] | Fast | Excellent hot reload | Strong | Good, but non-native text selection quirks | Improving | Good | Large (Dart) | No great code-editor widgets; Dart Git libs weak |

### 1.4 Tauri 2 specifics

- **WebView engines:** WebView2 (Chromium, evergreen) on Windows; WKWebView (Safari engine) on macOS; WebKitGTK on Linux.
- **Linux pain points** [verified, https://v2.tauri.app/develop/debug/linux-graphics/]: blank windows and artifacts on NVIDIA/DMABUF, worked around with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. There are also silent software WebGL fallbacks and slow layout/scroll after resize (WebKit bug 305290). WebKitGTK is generally slower at large DOM and scroll workloads, which is relevant for diff views. WebKitGTK 2.50's Skia threaded rendering helps. Plan for Linux to be the weakest platform, and keep the DOM small through virtualization.
- **IPC** [verified, https://v2.tauri.app/develop/calling-rust/]:
  - *Commands*: typed `invoke()` request/response with serde JSON, and `async` commands run off the main thread.
  - *Events*: fire-and-forget, JSON only, may arrive out of order.
  - *Channels*: ordered, high-throughput streaming, recommended for things like progressive repo scans.
  - *`tauri::ipc::Response`*: returns raw bytes with no JSON cost. Use it for blobs and packed token arrays.
  - Design rule: never ship a whole 50k-line diff as JSON. Send a compact row index, then page token and text windows on scroll.
- **Plugins** (official): fs, dialog, shell, store, updater, process, window-state, single-instance, global-shortcut, notification, os, opener, log, deep-link. A capability/permission ACL system gates what the frontend may call.
- **Updater** [verified, https://v2.tauri.app/plugin/updater/]: it needs its own minisign-style signing key, which can't be disabled. A `.sig` ships per artifact, and a static JSON endpoint or GitHub Releases works.
- **Code signing:** use Authenticode via `bundle.windows.signCommand`, for example Azure Artifact Signing (formerly Trusted Signing, renamed in 2026) or Key Vault with relic [verified, https://v2.tauri.app/distribute/sign/windows/].
- **Precedent:** GitButler is a production Git client on **Tauri 2 + SvelteKit + Rust** [secondary, multiple sources], so the exact proposed stack has been proven for Git UIs.

### 1.5 Shell verdict

**Tauri 2.** It's right because:

1. Git work belongs in a native backend (gix/git2, notify-based watchers, parallel repo discovery), and Rust is the best ecosystem for that.
2. Installer and update size are an order of magnitude smaller than Electron.
3. The web UI delivers "modern, pretty, dark/light" for the least effort, with browser-grade text and accessibility.
4. GitButler proves the stack.

Be honest in product messaging: on Windows, idle RAM is about Electron-class. Lightness has to be engineered through one webview, virtualization, a Rust-side model and no runtime plugin system.

**The serious alternative** is Avalonia (C#), as SourceGit shows: lower RAM, native rendering, good editor control. Choose it only if the team is .NET-first. gpui has the best ceiling but the worst risk (frozen crate, thin docs). Electron is only defensible if Linux rendering consistency matters more than size.

---

## 2. Web-based feasibility

*[Research 18](18-web-version.md) (2026-12-13) checks the pure-browser row in depth and reaches the same verdict.*

| Approach | What works | Blockers | Verdict |
|---|---|---|---|
| **Pure browser / PWA** (File System Access API + isomorphic-git) | Read-only browsing of small repos in Chromium | `showDirectoryPicker` is **Chromium-only**. Firefox's vendor position is negative and Safari opposes it on security grounds [verified, https://caniuse.com/mdn-api_window_showdirectorypicker]. Permission must be re-granted per directory or session, and you can't silently auto-discover repos under parent folders. isomorphic-git has **no worktree, rebase or submodule commands** [verified, https://isomorphic-git.org/docs/en/alphabetic], **no SSH**, and needs a **CORS proxy** for every push/pull because Git hosts send no CORS headers [verified, https://www.npmjs.com/package/@isomorphic-git/cors-proxy]. Pure-JS packfile and index handling is slow on large repos. It can't use the user's git config, credential helper or hooks, and it can't watch the file system. | **Not viable** |
| **Local companion server + browser UI** (Ungit style) | Full git CLI or libgit2 on the server; any browser UI | A localhost server needs auth tokens, CSRF and DNS-rebinding protection, plus port management and a lifecycle (start-on-login). There is no native window, tray, file dialogs or OS integration, and the browser tab shares the browser's memory and process. In practice it's Tauri minus the window, plus a security surface. | Viable, but worse |
| **Hybrid** (Tauri shell; the same UI could also be served by the Rust core over localhost for remote/headless use) | Everything | Little extra cost if the UI only talks through a thin transport interface | **Recommended: Tauri, with a transport-agnostic API layer** |

**Verdict.** The answer to "web-based or entirely native?" is neither extreme. Use a **native Rust core with a web UI in the OS webview**, which is what Tauri is. That approach keeps all of Git (real `git` binary or gix, SSH, credential helpers, worktrees) and the web's UI productivity. Put the API behind a small `GitClient` TypeScript interface, so a later "serve over localhost" or "remote review" mode stays possible without rework.

---

## 3. Frontend framework

### 3.1 Svelte 5 vs SolidJS vs React (for this app)

| | Svelte 5 (5.59.2) | SolidJS (2.0.4) | React (19.3.1) |
|---|---|---|---|
| Runtime size | Measured: 13.2 KB gz for a runes app (spike) | ~7 KB gz [secondary] | ~45 KB gz react + react-dom [secondary] |
| Update model | Compiled fine-grained signals (runes) | Fine-grained signals | VDOM plus compiler memoization |
| js-framework-benchmark | Near Solid, within ~5% [secondary] | Top tier | 12-18% slower than vanilla [secondary] |
| UI library ecosystem | Good: bits-ui, shadcn-svelte, melt | Thin (Kobalte, Ark) | Huge |
| Diff/code components | Few native; use vanilla (CM6, @pierre/diffs vanilla API) | Few | Most (@pierre/diffs React, react-diff-view, Monaco wrappers) |
| AI-codegen familiarity | Good, though runes are newer than much training data | Lower | Highest |
| Tauri precedent | GitButler | Few | Many |

**Choose Svelte 5.** It has the smallest real runtime, fine-grained updates suited to large lists, a terse code base for a small team, and a proven Tauri Git-client precedent. React's main advantage, ready-made diff components, matters less because the recommended diff renderer is custom or vanilla. Solid 2.0 is technically excellent but has a thin component ecosystem.

### 3.2 Plain Svelte + Vite vs SvelteKit (adapter-static)

Tauri's guide [verified, https://v2.tauri.app/start/frontend/sveltekit/] requires adapter-static with `fallback: 'index.html'`, `ssr = false` and no prerendering. In that mode SvelteKit is just an SPA router with file-based routes.

**Recommendation: plain Svelte 5 + Vite.** The app is a single-window, panel-based tool (repo list | history | diff | file). URL routing adds little, and global state matters more than routes. Plain Vite means fewer moving parts, no SSR footguns, a faster build and simpler mental model.

Choose SvelteKit (3.4.1, adapter-static 4.0.1) only if you want file-based routing for many settings or onboarding screens. GitButler does use SvelteKit, so it's not wrong, just unnecessary.

### 3.3 Libraries

- **Headless and components:** **bits-ui 2.22** (Svelte 5 native, accessible primitives), plus **shadcn-svelte 1.8** components copied into the repo and styled with Tailwind 4 CSS variables for dark/light tokens. Use `melt` (0.44, the Svelte 5 successor to `@melt-ui/svelte`, which has been dormant since Mar 2025) only for primitives bits-ui lacks.
- **Virtualization:** **@tanstack/svelte-virtual 3.13** (measured at **10.6 KB gz**) for commit history, file lists and diff rows. It supports dynamic row heights and is framework-agnostic. **virtua** (0.56) is a lighter alternative. For diff rows use **fixed line height** (monospace, no wrapping by default) so virtualization stays O(1).
- **State:** Svelte 5 runes in `.svelte.ts` class stores (`class RepoStore { repos = $state([]) … }`), one per domain: workspace/repos, selection, diff view, settings. Rust is the source of truth. The frontend holds view state and caches keyed by `(repo, oid, path)`. Rust pushes changes from file watchers over a Channel. No Redux-style library is needed. Use `@tanstack/svelte-query` only if request caching becomes complex.
- **Theme:** CSS custom properties on `:root` with `prefers-color-scheme` plus a manual override, following the Tauri window theme (`getCurrentWindow().theme()`). Syntax themes map to the same tokens: Shiki's dual themes, or CSS classes from Rust tokens.

---

## 4. Diff, code viewing and highlighting

### 4.1 Options

| Option | Measured weight (spike, gzip) | Strengths | Weaknesses for read-mostly review of large diffs |
|---|---|---|---|
| **CodeMirror 6** read-only viewer (1 lang) | 122.9 KB | Virtualized viewport rendering, search, selection, folding, a11y, themes | Heavier than needed if only reading; each pane is an editor instance |
| **CodeMirror 6 + @codemirror/merge** (3 langs, search) | **190.2 KB** | Split (`MergeView`) and unified (`unifiedMergeView`), `collapseUnchanged`, word-level highlighting. A diff `timeout` with `precise` flag was added in 6.12.1 (Mar 2026) [verified, changelog] | Diff is computed in JS on the UI thread and falls back to "whole doc changed" on large or very different files. One merge view per file means a multi-file review needs many instances |
| **Monaco** (editor.api + diff, 1 worker) | **800 KB** (3.16 MB raw) | VS Code-grade diff editor | The heaviness the user is fleeing. The full package is **3.2 MB gz / 13.7 MB raw** across 93 files. Not recommended |
| **Shiki** core + JS regex engine, 3 langs, 2 themes | **52.9 KB initial / 84.6 KB total** | TextMate-grammar accuracy (VS Code quality), dual light/dark themes, all built-in grammars run on the JS engine since 3.9.1 [verified, https://shiki.style/guide/regex-engines] | Highlighting cost on the main thread, so run it in a worker. Output is HTML strings or tokens |
| **Shiki** core + Oniguruma WASM | 36.1 KB initial / **222.9 KB total** (WASM inlined as base64) | Maximum grammar compatibility | +140 KB gz versus the JS engine for no benefit on supported langs |
| **Shiki** full bundle | 47 KB initial / **1.75 MB gz total** (388 lazy chunks, 9.5 MB raw) | Everything lazy-loaded | Installer bloat if shipped whole. Pick languages |
| **highlight.js** core + 3 langs | **12.7 KB** | Tiny and fast | Lower accuracy (regex heuristics), weaker themes |
| highlight.js full | 298.5 KB | Auto-detect | Heavy for little gain |
| **diff2html** (core + CSS) | **16.8 KB** | Parses unified diff text into split/inline HTML, word matching | Renders the whole diff as DOM, with no virtualization. Large diffs freeze, and it uses highlight.js for colour |
| **@pierre/diffs** 1.7.2 (vanilla `FileDiff`) | **93.2 KB initial**; 2.23 MB gz total if every Shiki lang/theme ships | Shiki-based, split/unified, worker pool for highlighting, `CodeView` virtualized multi-file scroll container, dark/light themes. Vanilla JS works in Svelte via an action [verified, https://diffs.com/llms.txt] | React/vanilla only. A young, fast-moving API (1.2 → 1.7 within 2026) |
| **jsdiff** (`diff` 9.0) | **3.5 KB** | Word-level (`diffWordsWithSpace`) and structured patches | Only an algorithm |
| **Rust: syntect / tree-sitter-highlight** to tokens over IPC | 0 KB JS (adds about 2-8 MB to the binary [unverified]) | Highlighting off the UI thread, natively. Tree-sitter is incremental and accurate. Syntect uses Sublime grammars (broad) | You build the renderer, plus a token-to-CSS-class mapping and theme files |
| **Rust: imara-diff / similar** for line and word diffs | 0 KB JS | Fast (imara-diff is gix's histogram/Myers diff). `similar` does inline word diff | — |

Baseline for context: a Svelte 5 runes "hello" app is 13.2 KB gz, and TanStack Virtual is 10.6 KB gz.

### 4.2 Recommended combination (best quality-to-weight for large read-mostly diffs)

1. **Diff model in Rust.** gix or git2 produces hunks. imara-diff (histogram) does line alignment and `similar` does word-level intraline ranges, all computed off the UI thread in Rust. Rust builds a **row model** for split and unified layouts (row kind, old/new line numbers, text offsets, intraline ranges). The frontend requests **windows of rows** (`get_rows(diffId, start, count)`) as packed binary through `ipc::Response`.
2. **Highlighting:**
   - **v1 (simplest):** Shiki core + JS engine running in a **Web Worker**, with languages loaded lazily per file extension. That's about 53 KB gz initial, and only highlights visible rows plus a margin.
   - **v2 (lightest RAM and CPU at scale):** move to **tree-sitter-highlight** (or syntect) in Rust, returning token spans in the same row window, so the frontend gets pre-tokenized rows and maps scopes to CSS classes shared with Shiki-equivalent themes.
   - Make the renderer accept tokens from either source.
3. **Renderer:** a custom Svelte component with **@tanstack/svelte-virtual**, fixed-height monospace rows, CSS-grid split view (two gutters plus two code columns) and unified view. Long lines get a horizontal scroll per pane or soft wrap off by default. Collapsed unchanged regions are expandable. Multi-file review renders in one virtual scroll container with sticky file headers (the GitHub-style "Files changed" page).
4. **Big-file guardrails:**
   - Skip highlighting above about 1-2 MB or 20k lines, or for lines over about 2-4k chars. Show a "render anyway" button.
   - Detect binary or LFS files, and treat generated or minified files (e.g. `*.lock`, `*.min.js`) as collapsed by default.
5. **File viewer:** use the same virtual renderer in "single file" mode. Lazy-load **CodeMirror 6 (≈123 KB gz)** only if in-file search, selection semantics or folding become requirements.
6. **Off-the-shelf alternative for a fast MVP:** **@pierre/diffs** vanilla `FileDiff`/`CodeView` with a restricted Shiki language set (≈93 KB gz initial). It is the strongest ready-made, Shiki-quality, virtualized diff viewer as of late 2026. The cost is dependence on a young API and JS-side diffing.
7. **Avoid:** Monaco (weight), diff2html (no virtualization), the Shiki full bundle unpruned, and highlight.js (quality).

---

## 5. Spike results (measured 2026-11-30)

Location: `C:\Users\shilo\AppData\Local\Temp\claude\5e59450a2ebf023b\3041afb2-e200-44b9-a3ee-fbca99badcda\scratchpad\stack-spike\` (script `build.mjs`, entries in `entries/`).

Toolchain: Node v25.0.0, Vite 8.4.0 (Rolldown), @sveltejs/vite-plugin-svelte 7.3.2, Svelte 5.59.2, target es2022. Each candidate is built separately as a production bundle. "Initial" is the entry chunk plus its static imports, per the Vite manifest. "Total" includes all lazy chunks, workers and WASM. Gzip is level 9.

| Entry | Files | Initial raw | Initial gz | Total raw | Total gz |
|---|---|---|---|---|---|
| svelte-baseline (runes counter) | 1 | 34.1 KB | **13.2 KB** | 34.1 KB | 13.2 KB |
| cm6-viewer-only (view+state+language+lang-js) | 1 | 364.3 KB | **122.9 KB** | 364.3 KB | 122.9 KB |
| cm6-merge-3langs (+merge, search, rust, python) | 1 | 547.9 KB | **190.2 KB** | 547.9 KB | 190.2 KB |
| shiki-core-jsengine-3langs (2 themes) | 6 | 162.0 KB | **52.9 KB** | 444.0 KB | 84.6 KB |
| shiki-core-wasm-3langs (2 themes) | 7 | 112.0 KB | 36.1 KB | 601.0 KB | **222.9 KB** |
| shiki-bundle-full (`codeToHtml`) | 388 | 153.4 KB | 47.1 KB | 9,461 KB | **1,753 KB** |
| hljs-core-3langs | 1 | 33.8 KB | **12.7 KB** | 33.8 KB | 12.7 KB |
| hljs-full | 1 | 899.1 KB | 298.5 KB | 899.1 KB | 298.5 KB |
| monaco-editor-api-diff (editor.api + diff + 1 worker) | 3 | 2,823 KB | **703.2 KB** | 3,156 KB | **800.1 KB** |
| monaco-full (`import 'monaco-editor'`) | 93 | 4,175 KB | 1,032 KB | 13,729 KB | **3,220 KB** |
| diff2html-core (+CSS) | 2 | 68.0 KB | **16.8 KB** | 68.0 KB | 16.8 KB |
| @pierre/diffs FileDiff (default config) | 403 | 326.8 KB | **93.2 KB** | 11,003 KB | 2,231 KB |
| jsdiff (`diff` 9.0) | 1 | 9.4 KB | **3.5 KB** | 9.4 KB | 3.5 KB |
| @tanstack/svelte-virtual | 1 | 36.8 KB | **10.6 KB** | 36.8 KB | 10.6 KB |

Reading the numbers:

- In Tauri, assets load from disk, so "gz" mainly matters for installer size, since NSIS/MSI compress. "Raw" matters for parse time and memory.
- **Monaco's diff editor alone is ~6x CodeMirror-merge raw, and ~50x Svelte + Shiki-JS initial.**
- @pierre/diffs and the Shiki full bundle ship every grammar as lazy chunks by default (~9-11 MB raw on disk). Restricting languages is mandatory.
- The Shiki WASM build inlines onig.wasm as base64 into JS, which costs about 140 KB gz more than the JS engine.

**Projected frontend total for the recommended stack:**

- Svelte (13) + bits-ui subset (~20-40, unverified) + TanStack Virtual (11) + Shiki-JS core with ~15 common langs lazy (~53 initial) + jsdiff (3.5) + app code ≈ **<150 KB gz initial**, and about 1-2 MB raw on disk.
- Shell: the Tauri binary (~3-8 MB) brings the expected NSIS installer to **≈ 4-10 MB**.

Not done: no Tauri binary was built (no Rust toolchain, per instructions), so the installer and RAM numbers for Tauri itself are from sources, not measured.

---

## 6. Packaging and distribution (Windows-first)

- **Formats:** Tauri bundles **NSIS** (`-setup.exe`, supports per-user install without admin, which is recommended) and **MSI** (WiX, per-machine, for enterprise/GPO). Ship NSIS as the default. The WebView2 install mode can be `downloadBootstrapper` (default, +0 MB), `embedBootstrapper` (+~1.8 MB), `offlineInstaller` (+~127 MB) or `fixedVersion`. Windows 11 always has WebView2, so keep the default [verified, Tauri docs].
- **Auto-updater:** use tauri-plugin-updater with a static `latest.json` on GitHub Releases. Updater signatures are mandatory and separate from Authenticode. The NSIS updater runs the installer in passive mode. Electrobun's ~14 KB bsdiff deltas are a nice idea, but Tauri sends full installers, which is fine at about 5-10 MB.
- **Code signing (Windows):** since mid-2023, OV/EV certificates require hardware tokens or cloud HSMs. The cheapest path is **Azure Artifact Signing** (formerly Trusted Signing). It has Basic (5,000 signatures/month) and Premium (100,000) tiers, and Microsoft says it gives "base reputation" for SmartScreen. Pricing on Microsoft's page rendered without values, and the historical price was about **$9.99/month** for Basic **[unverified for 2026]**. Eligibility (organisation or individual identity validation, region) must be checked. Alternatives: OV certificates from about $200-400/year on cloud HSM [unverified]. Unsigned builds get the SmartScreen "unknown publisher" warning. Wire it up with `bundle.windows.signCommand`.
- **winget:** submit a manifest to `microsoft/winget-pkgs` (use `wingetcreate` or the `winget-releaser` GitHub Action on each release). Signed installers pass validation more smoothly, and per-user NSIS installers are supported. Scoop and Chocolatey are optional extras.
- **CI:** use `tauri-apps/tauri-action` on GitHub Actions to build Win/macOS/Linux and publish releases plus `latest.json`.
- **macOS later:** you need an Apple Developer Program membership ($99/year), a Developer ID certificate and notarization (Tauri supports both). Ship a universal or arm64 `.dmg`. WKWebView means Safari-engine CSS and JS quirks, so test there early.
- **Linux later:** AppImage, `.deb` and `.rpm` from Tauri; Flatpak via the community. Budget for WebKitGTK rendering and performance issues (section 1.4) and a `WEBKIT_DISABLE_DMABUF_RENDERER` fallback.

---

## Recommendations

1. **Adopt Tauri 2.13 + Svelte 5 + plain Vite + TypeScript.** It's the proposed stack, minus SvelteKit. Rust owns all Git, file system, watching and diff computation. The webview owns only view state.
2. **Market and engineer lightness honestly.** On Windows, the win over VS Code comes from scope and architecture, not from WebView2 being leaner than Electron. Set a budget: under 150 MB total private working set at idle with 20 repos discovered, and cold start under 1 s. Measure it in CI or with a script that sums app plus `msedgewebview2` child processes.
3. **IPC design:** use commands for queries, a Channel for repo-discovery and status streams, and `ipc::Response` binary for row and token windows. Never send whole diffs or blobs as JSON.
4. **Diff stack:** Rust row model (imara-diff + similar) feeds a custom virtualized Svelte renderer (TanStack Virtual), highlighted by Shiki core + JS engine in a worker with lazy languages. Later, move to tree-sitter-highlight in Rust. Keep @pierre/diffs as the "buy, don't build" fallback for an MVP. Use CodeMirror 6 only if editing or search becomes a requirement. No Monaco.
5. **UI kit:** bits-ui + shadcn-svelte (copied in), Tailwind 4 with CSS-variable themes, and runes class stores.
6. **Distribution:** NSIS per-user installer, Azure Artifact Signing, tauri-plugin-updater on GitHub Releases, winget via a CI action. Add macOS notarization and Linux AppImage later.
7. **Keep a transport-agnostic `GitClient` TS interface**, so a localhost "serve UI in browser" mode stays possible without committing to it.

## Open questions / risks

- **Windows RAM is unmeasured for our app.** All Tauri RAM figures are secondary. The first prototype must include a measurement script (app + WebView2 children, private working set). If it lands well above 150 MB, consider memory-reduction flags and keep a single webview.
- **The WebView2 runtime is shared and evergreen.** A Chromium update can change behaviour under us. If that becomes a problem, `fixedVersion` mode is an option, at a ~150 MB size cost.
- **Linux WebKitGTK performance** for large virtualized lists is the biggest platform risk. Prototype the diff renderer on Linux early.
- **No Rust toolchain on the dev machine yet.** Tauri builds need rustup + MSVC Build Tools, and compile times hurt iteration on the Rust side.
- **@pierre/diffs is young** (1.2 to 1.7 within 2026), with no Svelte wrapper. Its license wasn't confirmed here, so check before adopting.
- **gpui and Avalonia remain credible "fully native" pivots** if WebView2 overhead proves unacceptable. Avalonia is the lower-risk one (SourceGit shows it works).
- **Code-signing eligibility and price** for an individual developer on Azure Artifact Signing in 2026: pricing values were not visible, so verify.
- **Unverified figures:** idle RAM and installer sizes for Iced, Slint, egui, Qt, Flutter, WinUI 3, Wails and Neutralino are estimates. The Dawloom Windows benchmark's original post could not be located. SourceGit's Windows asset size could not be read from the release page.

## Sources

- Tauri releases / versions: https://github.com/tauri-apps/tauri/releases ; https://v2.tauri.app/release/tauri/v2.12.6/ ; GitHub API `repos/tauri-apps/tauri/releases` (tauri-v2.13.0, 2026-11-28)
- Tauri IPC: https://v2.tauri.app/develop/calling-rust/
- Tauri SvelteKit guide: https://v2.tauri.app/start/frontend/sveltekit/
- Tauri Linux graphics issues: https://v2.tauri.app/develop/debug/linux-graphics/ ; WebKit bug https://bugs.webkit.org/show_bug.cgi?id=305290 ; https://webkitgtk.org/2025/11/26/webkitgtk-2.50.html
- Tauri updater: https://v2.tauri.app/plugin/updater/ ; Windows signing: https://v2.tauri.app/distribute/sign/windows/
- Tauri vs Electron memory (Windows): https://github.com/tauri-apps/tauri/issues/5889
- Better Stack comparison (Jul 2026): https://betterstack.com/community/guides/scaling-nodejs/tauri-vs-electron-vs-deno-vs-electrobun/
- Dawloom Windows 11 benchmark as reported by: https://tech-insider.org/tauri-vs-electron-desktop-app-framework-2026/
- Other Tauri/Electron figures: https://dev.to/gethopp/tauri-vs-electron-performance-bundle-size-and-the-real-trade-offs-1el4
- Electron 40 / releases: https://www.electronjs.org/blog/electron-40-0 ; https://releases.electronjs.org/
- Electrobun: https://blackboard.sh/electrobun/docs/guides/bundling-and-distribution ; https://blackboard.sh/blog/electrobun-v1/ ; https://framework.blackboard.sh/electrobun/guides/compatability/
- Wails v3: https://github.com/wailsapp/wails/releases ; https://newreleases.io/project/github/wailsapp/wails/release/v3.0.0
- gpui: https://docs.rs/crate/gpui/latest ; https://zed.dev/blog/windows-progress-report ; https://tech-insider.org/zed-vs-vscode-2026/
- egui accessibility: https://raw.githubusercontent.com/emilk/egui/main/docs/accessibility.md ; AccessKit: https://github.com/AccessKit/accesskit ; Slint a11y: https://github.com/slint-ui/slint/issues/32
- Avalonia 12: https://avaloniaui.net/blog/avalonia-12 ; https://docs.avaloniaui.net/docs/deployment/native-aot
- SourceGit: https://github.com/sourcegit-scm/sourcegit/releases
- GitButler stack: https://deepwiki.com/gitbutlerapp/gitbutler ; https://github.com/gitbutlerapp/gitbutler
- File System Access API support: https://caniuse.com/mdn-api_window_showdirectorypicker ; https://web-platform-dx.github.io/web-features-explorer/features/file-system-access
- isomorphic-git commands: https://isomorphic-git.org/docs/en/alphabetic ; CORS proxy: https://www.npmjs.com/package/@isomorphic-git/cors-proxy
- Shiki regex engines: https://shiki.style/guide/regex-engines
- @codemirror/merge changelog: https://cdn.jsdelivr.net/npm/@codemirror/merge@6.12.1/CHANGELOG.md ; https://discuss.codemirror.net/t/incorrect-diff-for-large-files-in-merge-view/7411
- @pierre/diffs: https://diffs.com/llms.txt ; https://diffs.com/docs
- Framework benchmarks (secondary): https://www.pkgpulse.com/guides/solidjs-vs-svelte-5-vs-react-reactivity-2026 ; official suite https://github.com/krausest/js-framework-benchmark
- Azure Artifact Signing pricing: https://azure.microsoft.com/pricing/details/artifact-signing/
- npm registry versions (queried 2026-11-30): svelte 5.59.2, @sveltejs/kit 3.4.1, adapter-static 4.0.1, solid-js 2.0.4, react 19.3.1, bits-ui 2.22.0, shadcn-svelte 1.8.2, melt 0.44.0, @tanstack/svelte-virtual 3.13.56, virtua 0.56.0, shiki 4.6.0, @codemirror/merge 6.13.0, monaco-editor 0.58.0, @pierre/diffs 1.7.2, diff2html 3.4.66, diff 9.0.0, highlight.js 11.12.0, isomorphic-git 1.44.19, vite 8.4.0, electron 45.5.0
