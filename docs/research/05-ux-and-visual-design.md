# 05 - UX, Information Architecture and Visual Design System

> **Implementation update:** the [simplicity review](../design/SIMPLICITY.md) and [proposal §6](../PROPOSAL.md#6-ux-and-visual-design) supersede this document's navigation, commit, sync and diff-default layout. Keep the visual-token research as a starting point.

> **⚠ Partly superseded by [PROPOSAL.md v0.2](../PROPOSAL.md) (§6, §10) and [06-challenge-review.md](06-challenge-review.md). The [mockup](../design/mockup.html) reflects the current design.** The reference study, visual tokens (§5, with the CB and hover tokens already updated), typography scale, motion and accessibility rules all still hold. These parts changed:
> - **The default screen is a GitHub-Desktop-shaped repo view** (Changes · History · Files), not the Inbox. "What's new" is the first sidebar entry, not the home screen. §1, §3.2, §3.4, §4.1 and §6.1 describe the older Inbox-first model.
> - **"Seen" is implicit, like unread email:** a file or commit is marked when opened for about 1 s, with an optional quiet "Viewed" checkbox. It is keyed by git blob ID. The `V`-driven triage loop is optional, not the core flow.
> - **Diff scopes are `Uncommitted · Branch vs base`.** "Since last seen" is cut from v1.
> - **The commit box is always visible** at the bottom of Changes. Push, Pull and Fetch are visible header buttons. Staging appears only as per-file checkboxes.
> - **"Agent live" (violet pulse) became a static "Changing" dot** that pulses once on change. Tool identity is an icon on rows and commits.
> - **Sidebar:** Pinned, then per folder **Active** and collapsed **Dormant (n)**. Worktrees appear as "repo · branch" rows, never hex folder names.
> - **Shortcuts:** `Ctrl+Shift+P` is a palette alias, not Push; Push has no default chord. `Ctrl+Z` is never git-undo.
> - **First run:** a 24 h unread baseline plus "Current changes", not "everything seen".
> - **Colorblind additions** are teal (about hue 200), not blue.
> - **Responsive:** unified diff below about 1400 px; the sidebar collapses to an icon rail.
> - **UI font:** Segoe UI Variable / system-ui by default (Inter optional); JetBrains Mono for code.

*Research date: 2026-11-30. Researcher 5 of 5 (UX, IA, visual design).*

**How this was checked.** Live web search and page fetches on 2026-11-30. Primer diff colors were pulled straight from the published `@primer/primitives@10.7.0` CSS on unpkg. Every OKLCH token below was converted to sRGB and contrast-checked against WCAG 2.x with a short script (OKLab to linear sRGB to relative luminance). The ratios quoted are from that script. Claims from memory are marked **(unverified)**. Sources are tagged [S#] and listed at the end.

**Design language in one sentence:** *A calm, near-monochrome, keyboard-first reading surface (Linear's restraint, GitHub's diff vocabulary, Raycast's palette), where color is spent only on change (diff), state (agent live, dirty, ahead/behind) and the one accent for focus and selection.*

---

## 1. TL;DR

1. **The one primary screen is the Review screen.** It's a single three-pane layout: sidebar, change list, diff. Its default scope is "Inbox: everything unseen across all repos". Clicking a repo in the sidebar only narrows the same screen's scope. Changes, History and Inbox are **scopes of one review surface**, not separate apps.
2. **IA:** a sidebar (Inbox, then repos grouped by parent folder, with worktrees nested); a center list (unseen items: working-tree changes and commits); a right diff pane; Ctrl+K for everything else. Files, Branches/Worktrees and Settings are secondary routes reached by tabs, the palette or shortcuts.
3. **"Seen" is the core primitive.** Reuse GitHub's "Viewed" checkbox semantics, where a file auto-unmarks if it changes again [S1][S2], and apply them per file per working-tree snapshot and per commit. Everything else (inbox counts, "since I last looked") derives from it.
4. **Visual system:** cool, very low-chroma neutrals (hue 265, chroma ≤ 0.012). One blue accent (hue 258). A dimmed sidebar (Linear 2026 [S5]). GitHub-derived diff colors re-expressed in OKLCH, plus a blue/orange colorblind mode (mirrors Primer's colorblind themes [S3]). Inter plus JetBrains Mono, or Geist plus Geist Mono, all OFL. Lucide icons. 13px base UI, 12.5px code.
5. **Cut from the main screen:** the commit graph, the staging area as a concept, stash, rebase/cherry-pick/merge UI, remotes management, tags, blame, submodules, settings, agent launching. All of these sit behind the palette, a context menu, or a "More" route.

---

## 2. Reference study: what makes each feel simple and modern

| Reference | Patterns worth taking | Avoid |
|---|---|---|
| **GitHub Desktop** | One repo, one branch, one list of changed files with checkboxes, one diff, and a commit box pinned bottom-left. The "Current repository / Current branch / Fetch" toolbar triplet states exactly where you are. Empty states always offer the one next action. The commit box is always visible but small. | Flat repo list with no folders; no graph and no file browser [S4]; 275 MB Electron install (see 01 report). |
| **Fork** | The Repository Manager scans several "source code directories" and can keep the folder structure (see 01 report). Fast native feel; quick-launch (Ctrl+P) for repos; word-level highlighting inside changed lines; vertical tabs (2.22). | Dense toolbar and a lot of git vocabulary up front. |
| **Sublime Merge** | Speed as a feature: a custom Git reader and toolkit [S6]. Character-level intra-line diff [S7]. Select two commits to diff between them [S6]. Syntax highlighting in diffs. Every command is in the palette. | A graph-first layout intimidates non-experts. |
| **GitButler** | Tauri + Svelte (our stack). An "Unassigned changes" lane: uncommitted work is a first-class list [S8]. An operations log with snapshots before every operation, so undo is always available [S8][S9]. A dedicated "review agent work" doc page [S10]. | Virtual-branch lanes and kanban drag-and-drop are a novel mental model; don't adopt it. |
| **Linear** | LCH/OKLCH theme generation from **three inputs (base, accent, contrast)**, not 98 variables [S11]. Elevation computed in a perceptual space. Accent chroma restrained for a neutral look [S11]. 2026 refresh: **sidebar a few shades dimmer than content**, fewer and smaller icons, fewer separators [S5][S12]. An Inbox grouped by type. Inter / Inter Display [S11]. | Board/timeline views; we only need lists. |
| **Raycast** | One input, results below, **Enter = primary action, Ctrl+K = action panel** for the selected item, with shortcuts shown right-aligned so the palette teaches them [S13]. Principles: "fast, simple, delightful" [S14]. | Extension-store sprawl. |
| **Zed** | A multibuffer "Review Changes": every edited hunk of every file in **one scroll**, with per-file +/- counts in the headers, and accept/reject per hunk or for all [S15]. Minimal chrome; panels toggle with keys. | Being an editor. We read, we don't edit. |
| **Vercel Geist** | High-contrast, accessible color scale with a numbered 100-1000 step system; Geist Sans / Geist Mono, both OFL 1.1 [S16][S17]. Hairline borders over shadows; generous whitespace. | Pure black-and-white branding is too stark for long reading sessions. |
| **GitHub Primer** | The canonical diff vocabulary: line background, word background (stronger), line-number gutter background, hunk header in accent-muted. Separate colorblind themes swap green/red for **blue/orange** [S3]. Exact values in §5.3. | Primer dark `#0d1117` is quite blue; we use a more neutral hue. |
| **Radix Colors** | A 12-step scale contract: 1-2 app/subtle backgrounds, 3-5 component backgrounds (rest, hover, active), 6-8 borders (8 = focus ring), 9-10 solid fills, 11-12 text [S18]. Our token names map onto these roles. | Shipping all 30 hues. |
| **Apple HIG (macOS)** | Sidebars use the user's **system accent color** for icons and selection [S19]. Materials split into "Liquid Glass" for controls/navigation floating over content, and standard materials for the content layer [S20]. WWDC25: the legacy sidebar material is unnecessary when the sidebar sits on glass [S21]. | Glass behind text-dense diffs hurts legibility. |
| **Windows 11 Fluent / Mica** | Mica is an **opaque** wallpaper-tinted backdrop for long-lived windows. It is sampled once (cheap), applied **once** at the base layer and visible in the title bar, with content on a low-opacity layer on top. It falls back to a solid color when transparency is off, in battery saver, on low-end hardware, or **when the window is inactive** [S22]. | Applying it per element. |
| **GitHub PR "Files changed"** (new default since 2026-01-22) | A resizable file tree with comment/error indicators. A **"Viewed" checkbox per file** that collapses the file, plus a header progress count; a file **un-marks itself if it changes after you viewed it**; a filter hides viewed files; a commit-by-commit selector on the same page; virtualization for large PRs [S1][S2][S23]. | |
| **Graphite** | Keyboard-first review (`?` lists shortcuts; `F` toggles the file tree; `S` opens the stack; chorded R then A / R then C to finish a review). Comments float beside code instead of interrupting the diff. Unified/split and whitespace options tucked into a "diff settings" menu. A review **inbox** across repos [S24][S25][S26]. | |

**Synthesis: the six things "simple and modern" actually means here:**
1. **One surface, scoped:** Inbox, repo and worktree are filters on the same list+diff view (GitHub Desktop, Zed multibuffer).
2. **Progress you can see:** viewed checkboxes plus an "N of M reviewed" count (GitHub, Graphite).
3. **Monochrome chrome, colored content:** a dim sidebar, hairline borders, one accent; color only for diff and state (Linear, Geist).
4. **Every action is in the palette, with its shortcut shown** (Raycast, Sublime Merge).
5. **Always undoable:** an operation log, never a scary confirm dialog (GitButler, jj).
6. **Fast is a feature:** instant cold start, virtualized lists, no spinner over 100 ms without a skeleton (Sublime Merge, GitHub's large-PR virtualization).

---

## 3. Information architecture

### 3.1 Object model (what the user thinks about)

```
Root folder (e.g. C:\Programming_Files)        <- user adds 1..n
 └─ Repo (main working tree)                    <- auto-discovered, streamed in
     ├─ Worktree (branch, path)                 <- where agents work
     │   ├─ Working changes (uncommitted)       <- "Changes"
     │   └─ Commits (branch history)            <- "History"
     └─ Files @ any ref                         <- "Files"
Review item = a working-tree snapshot OR a commit, with a per-file "seen" state
```

A **worktree is shown as a child row of its repo**, not as a separate repo. Agents' parallel worktrees then read as "this repo has 3 things going on".

### 3.2 Top-level layout

```
┌ Title bar (custom; Mica base on Win11, plain on others) ─ scope breadcrumb ─ Ctrl+K hint ┐
├ Sidebar (240px, dim) ┬ List pane (340px, resizable) ┬ Detail pane (flex)                ┤
│ Inbox  (n)           │ items in current scope       │ diff / file viewer               │
│ ─ Folder A           │                              │                                  │
│   repo  ●3 ↑2        │                              │                                  │
│    └ wt feat-x ◉     │                              │                                  │
│ ─ Folder B           │                              │                                  │
├──────────────────────┴──────────────────────────────┴──────────────────────────────────┤
│ Status bar (24px): watcher state · last fetch · undo hint                              │
└─────────────────────────────────────────────────────────────────────────────────────────┘
```

- **Sidebar** (Linear-style dimmed, `--bg-sidebar`):
  1. `Inbox` with an unseen count. This is the default selection.
  2. Optional `Pinned` group (user-pinned repos).
  3. One collapsible group per **root folder**, using the folder's name with its full path in a tooltip. Repos are sorted by last activity by default (alphabetical is an option).
  4. Repo row: name, plus at most **two** badges on the right, chosen by priority (see 3.3). Its worktrees are indented beneath it as `⎇ branch-name` rows, shown only if the repo has more than one worktree. When there are more than three, they collapse to "+N worktrees".
  5. Footer: `+ Add folder` and a settings gear.
- **List pane:** the items of the current scope (see 3.4). It has a header with a **scope switcher** (segmented control) and a filter field.
- **Detail pane:** a diff (unified by default) or a file viewer. Its sticky header shows the file path, +/- counts, a `Seen` checkbox (`V`), and a `⋯` menu (split view, whitespace, word-diff toggle, open in editor).
- **Per-repo tabs** live in the list-pane header when a repo or worktree is selected: `Changes · History · Files · Branches`. Inbox has no tabs.

### 3.3 Sidebar status badges (compact, max two per row, priority order)

| Priority | State | Glyph / treatment | Token | Meaning |
|---|---|---|---|---|
| 1 | **Agent live** | `◉` 6px dot with a slow 2 s opacity pulse (static when reduced motion is on) | `--status-agent` (violet) | Files in this worktree changed in the last ~30 s, from the file-watcher heuristic |
| 2 | Conflict / rebase in progress | `!` | `--status-danger` | Needs a human |
| 3 | Unseen items | count pill, e.g. `5` | `--accent` subtle pill | Unseen commits or changed files |
| 4 | Dirty | `●` plus file count | `--status-warning` (amber) | Uncommitted changes (seen or not) |
| 5 | Ahead/behind | `↑2 ↓1` in tabular mono | `--text-secondary` | Relative to upstream; neutral, not alarming |
| 6 | Worktrees | `⎇3` | `--text-muted` | Only if more than one and the row is collapsed |

Rules: never more than two badges; hovering the row reveals the full set in a tooltip. Colors are always paired with a glyph (never color alone, per WCAG 1.4.1).

### 3.4 Scopes and views

| View | Contents | Default sort | Primary action |
|---|---|---|---|
| **Inbox** (global) | One row per *review item* across all repos: "repo / worktree · 3 files changed (uncommitted)" or "repo · commit subject · author/agent · 2h". Grouped by **Today / Yesterday / Earlier**, or by repo (toggle). Only **unseen** items by default; `Show seen` is a toggle. | Newest first | `Enter` opens it; `V` marks seen; `Shift+V` marks the whole item seen |
| **Changes** (repo/worktree) | Uncommitted files (staged and unstaged merged into one list; the staged state appears only as a small checkbox when "Commit mode" is on). Diff scope switcher: `Uncommitted · Since last seen · Branch vs base`. | Path | Review; then optionally commit |
| **History** | Commit list (subject, author/agent avatar, relative time, +/-). Unseen commits get a 2px accent left bar. Selecting a commit shows its file list collapsed into the diff pane as a **multibuffer** (all files in one scroll, Zed-style). Optional single-lane graph gutter (off by default). | Topo/date | Read; `Ctrl+click` two commits to compare |
| **Files** | A light tree (lazy, filterable) plus a read-only viewer with syntax highlighting, at the `HEAD` ref by default; a ref picker sits in the header. Changed files carry a dot. | Tree | Read; `Ctrl+P` fuzzy-find file |
| **Branches / Worktrees** | Table: branch, worktree path, ahead/behind vs base, last commit, agent-live dot. Actions: open, compare to base, remove worktree (with undo). | Last activity | Jump to Changes for that worktree |

### 3.5 "Seen" model (drives everything)

- **Commit seen:** keyed by `(repo, commit SHA)`. Immutable, so seen is permanent.
- **Working change seen:** keyed by `(worktree, path, blob hash of the current content)`. If the agent edits the file again, the hash changes and the file **becomes unseen again**, matching GitHub's auto-unmark of a re-changed file [S2]. "Since last seen" diffs the last-seen blob against the current one, so you only re-read what changed since you looked.
- Marking a working-change file seen never stages it. Seen and staged are independent concepts; staging is hidden unless you commit.

### 3.6 Command palette (Ctrl+K)

- One input. Results are grouped: **Go to** (repos, worktrees, branches, files with Ctrl+P prefill), **Actions** (context-aware for the current selection: Commit, Push, Pull, Fetch all, Open in editor, Open in Claude, Open in Codex, Copy path, Reveal in Explorer/Finder, Undo last operation), **Settings** (theme, diff mode, colorblind diffs, density).
- Each result shows its shortcut right-aligned (Raycast pattern [S13]). `Enter` runs the item; `Tab` or `→` opens a sub-menu (for example, pick which agent); `Esc` or Ctrl+K again closes the palette.
- Prefix modes: `>` actions only, `@` repos, `#` branches, `/` files.

### 3.7 Keyboard map (default)

| Key | Action | Key | Action |
|---|---|---|---|
| `Ctrl+K` | Palette | `Ctrl+P` | Go to file |
| `G I` / `G C` / `G H` / `G F` / `G B` | Go to Inbox / Changes / History / Files / Branches | `Ctrl+1..9` | Jump to the Nth repo in the sidebar |
| `J` / `K` | Next / previous item in the list | `N` / `P` (or `]` / `[`) | Next / previous file or hunk in the diff |
| `V` | Toggle seen on the file | `Shift+V` | Mark the whole item seen and advance to the next unseen |
| `Space` | Page the diff | `U` / `S` | Unified / split |
| `E` | Open in editor (at line) | `A` | Send to agent (opens the comment-to-prompt box) |
| `C` | Commit (opens the composer) | `Ctrl+Shift+P` | Push |
| `Ctrl+Z` | Undo last git operation (op log) | `?` | Shortcut sheet |
| `F` | Toggle the list/tree pane (Graphite) | `Ctrl+\` | Toggle the sidebar |

### 3.8 Onboarding (first run)

1. Empty window, centered: app mark, one line ("See what your agents changed, across every repo."), one primary button **Add a folder…**, secondary text "or drop a folder here". There's no sign-in, account or tour.
2. The user picks `C:\Programming_Files`. The sidebar immediately shows the folder group with a thin indeterminate progress line and "Scanning… 14 repos found". **Repos stream in alphabetically as they're discovered** (skeleton rows while they load); each row's badges fill in as status computes.
3. The Inbox fills at the same time. The first-run rule: **everything existing is marked "seen" at the moment of adding**, so the Inbox starts at zero and only shows *new* activity. An inline banner offers "Show the last 24 h of activity instead". Without this, the first run shows 10,000 unseen commits.
4. A one-time toast: "Tip: Ctrl+K does everything." Then you're done. An optional second step in Settings adds more root folders, sets the editor, and toggles the agent CLIs it detects.

---

## 4. Primary user flows

### 4.1 Morning catch-up across repos
1. Open the app. It lands on **Inbox** (it remembers the last scope, but Inbox is the default after more than 8 h away). The header reads "23 unseen in 6 repos · 2 agents live".
2. The list groups items by repo. The first item auto-selects and its diff shows.
3. Press `J`/`K` to move between items, `N` to step through files and hunks, and `V` per file (or `Shift+V` for the whole item) to mark seen; this auto-advances to the next unseen. GitHub's flow, without the mouse.
4. On something odd, press `A` on a line. An inline comment box opens ("Ask agent…"), and you can queue several comments (§4.4).
5. When the Inbox is empty, the screen shows a calm empty state ("All caught up · last activity 4 min ago in repo-x"). No confetti.

### 4.2 Reviewing what an agent just did (live)
1. A sidebar repo shows `◉` (agent live) under worktree `feat-auth`. Click it, or press Ctrl+K, type "auth", then Enter.
2. It opens on **Changes** for that worktree, with scope `Since last seen` preselected if you've seen anything in it before, otherwise `Uncommitted`.
3. While the agent keeps writing, files that change again **re-enter unseen** with a subtle "updated" tag. The diff does **not** jump under your cursor; a small "3 files updated · R to refresh" pill appears instead. This is a no-surprise-reflow rule.
4. Switch the scope to `Branch vs base` to see the whole branch (committed plus uncommitted) against `main`, which is the "what will the PR look like" view.
5. When it's done, the agent-live dot clears after 30 s idle. Mark it seen.

### 4.3 Committing and pushing (secondary, but one keystroke away)
1. In Changes, press `C`. The **commit composer** slides up from the bottom of the list pane: summary field, optional description, and the file list gains checkboxes, all checked by default (staging appears only now).
2. Optionally press "Draft message", which reads the agent's last message or AGENTS.md conventions **(unverified feasibility; a later spike)**.
3. `Ctrl+Enter` commits. The status bar shows "Committed a1b2c3d · Ctrl+Z to undo". `Ctrl+Shift+P` pushes; the ahead badge animates `↑1` to cleared.
4. If push is rejected, an inline banner offers "Pull (rebase) and push", with the op log snapshot taken first.

### 4.4 Jumping to Claude, Codex or the editor with context
1. **Editor:** `E` on a diff line opens `code -g path:line` (or Zed or Cursor, as configured) in that worktree's folder.
2. **Agent, with comments:** select lines and press `A`. Type a comment; repeat for others. A footer tray shows "3 comments for agent". **Send to…** offers `Copy as prompt` (default, always works), `Open in Claude Code` (launch `claude` in a terminal in that worktree with the prompt prefilled), `Open in Codex`, or `Open in Claude desktop`. The prompt format: repo, branch, commit/scope, then per comment `path:line-range`, a quoted snippet, and the comment.
3. We don't run or host the agent (see the competitive report: agent-agnostic wedge). We hand off context and get out of the way.

---

## 5. Visual design system

### 5.1 Principles
- **Neutral first.** Chrome is grey (chroma ≤ 0.012). Color appears only for diff, state and focus.
- **The content layer is brightest; the sidebar is dimmest** in both themes (Linear 2026 [S5]). Dark: sidebar L 0.165 < content L 0.20 < elevated L 0.24. Light: sidebar L 0.975 (grey) < content L 1.0 (white).
- **Hairline borders over shadows.** Shadows appear only on floating layers (palette, menus, toasts).
- **Theme = f(base hue, accent hue, contrast)**, as Linear does it [S11]. All tokens below are generated from neutral hue 265 and accent hue 258, so a future "contrast" slider only moves L values.

### 5.2 Core palette (OKLCH, contrast-checked)

Contrast numbers are WCAG 2.x ratios against `--bg-surface` unless noted. Hex values are approximate sRGB equivalents, given for design tools.

**Dark**

| Token | OKLCH | ≈ Hex | Notes |
|---|---|---|---|
| `--bg-app` / sidebar | `oklch(0.165 0.006 265)` | `#0d0e11` | dimmest |
| `--bg-surface` (content) | `oklch(0.20 0.006 265)` | `#151619` | |
| `--bg-elevated` (palette, menus) | `oklch(0.24 0.008 265)` | `#1d1f23` | |
| `--bg-hover` | `oklch(0.255 0.008 265)` | `#212327` | |
| `--bg-selected` | `oklch(0.30 0.06 258)` | `#1a2e4c` | accent-tinted; text-primary on it 11.8:1 |
| `--border` | `oklch(0.30 0.008 265)` | `#2c2e32` | decorative dividers |
| `--border-strong` | `oklch(0.38 0.01 265)` | `#404248` | |
| `--border-control` | `oklch(0.52 0.01 265)` | `#66696f` | inputs/checkboxes, 3.29:1 (WCAG 1.4.11) |
| `--text-primary` | `oklch(0.95 0.004 265)` | `#edeef1` | 15.7:1 |
| `--text-secondary` | `oklch(0.80 0.008 265)` | `#bbbec3` | 9.7:1 |
| `--text-muted` | `oklch(0.66 0.012 265)` | `#8f929a` | 5.8:1 (5.3 on elevated) |
| `--accent` (solid fill) | `oklch(0.55 0.16 258)` | `#2d6fcd` | white text on it 4.9:1 |
| `--accent-hover` | `oklch(0.51 0.16 258)` | darker than accent | white on it >=4.5:1 (was 0.60, failed at 4.0:1) |
| `--accent-text` (links, selected icons) | `oklch(0.76 0.12 258)` | `#80b3fd` | 8.4:1 |
| `--focus-ring` | `oklch(0.72 0.14 258)` | `#6ba5fb` | 7.3:1 vs surface |

**Light**

| Token | OKLCH | ≈ Hex | Notes |
|---|---|---|---|
| `--bg-app` / sidebar | `oklch(0.975 0.003 265)` | `#f6f7f9` | |
| `--bg-surface` | `oklch(1 0 0)` | `#ffffff` | |
| `--bg-elevated` | `oklch(1 0 0)` + shadow | `#ffffff` | |
| `--bg-hover` | `oklch(0.955 0.004 265)` | `#eff0f3` | |
| `--bg-selected` | `oklch(0.95 0.02 258)` | `#e6effd` (approx.) | accent text on it 5.3:1 |
| `--border` | `oklch(0.915 0.005 265)` | `#e1e3e6` | |
| `--border-strong` | `oklch(0.85 0.007 265)` | `#cbced2` | |
| `--border-control` | `oklch(0.64 0.01 265)` | `#898c92` | 3.36:1 |
| `--text-primary` | `oklch(0.22 0.012 265)` | `#181b20` | 17.3:1 |
| `--text-secondary` | `oklch(0.42 0.014 265)` | `#494d55` | 8.5:1 |
| `--text-muted` | `oklch(0.53 0.014 265)` | `#686c74` | 5.3:1 (4.9 on sidebar) |
| `--accent` | `oklch(0.55 0.19 258)` | `#156cdd` | white on it 5.0:1 |
| `--accent-hover` | `oklch(0.50 0.17 258)` | `#145ec1` | |
| `--accent-text` | `oklch(0.50 0.18 258)` | `#085dc7` | 6.2:1 |
| `--focus-ring` | `oklch(0.58 0.19 258)` | `#2275e8` | 4.4:1 |

On macOS, optionally map `--accent` to the system accent color via Tauri (the HIG expects sidebar selection to follow it [S19]). Keep our blue as the fallback.

### 5.3 Diff colors

**Baseline reference (GitHub Primer, `@primer/primitives` 10.7.0) [S3]:**

| Primer token | Light | Dark | Light colorblind | Dark colorblind |
|---|---|---|---|---|
| additionLine bg | `#dafbe1` | `#2ea04326` | (success-muted) | `#388bfd26` |
| additionWord bg | `#aceebb` | `#2ea04366` | `#b6e3ff` | `#388bfd66` |
| additionNum bg | `#aceebb` | `#3fb9504d` | `#b6e3ff` | `#58a6ff4d` |
| deletionLine bg | `#ffebe9` | `#f851491a` | (danger-muted) | `#db6d2826` |
| deletionWord bg | `#ffcecb` | `#f8514966` | `#ffd8b5` | `#db6d2866` |
| deletionNum bg | `#ffcecb` | `#f851494d` | `#ffd8b5` | `#db6d284d` |
| hunk line bg | `#ddf4ff` | `#388bfd1a` | `#f6f8fa` | `#212830` |
| text on all | `fgColor-default` | `fgColor-default` | same | same |

Primer's pattern to copy: **text stays default-colored on every diff background**. Only the background carries meaning. Word bg is the line color at about 2.5x the alpha, and the gutter (number) background is between the two.

**Our tokens (opaque OKLCH, so contrast is deterministic).** Green is hue 155 and red hue 22. Colorblind mode is blue (hue 250) for additions and orange (hue 55-70) for deletions.

| Token | Dark | Light | Text-primary on it (dark / light) |
|---|---|---|---|
| `--diff-add-line` | `oklch(0.265 0.045 155)` | `oklch(0.97 0.035 155)` | 13.0 / 16.1 |
| `--diff-add-word` | `oklch(0.37 0.085 155)` | `oklch(0.89 0.085 155)` | 8.7 / 12.9 |
| `--diff-add-gutter` | `oklch(0.30 0.06 155)` | `oklch(0.93 0.06 155)` | n/a |
| `--diff-add-fg` (the `+` sign, stat counts) | `oklch(0.78 0.15 155)` | `oklch(0.50 0.13 150)` | 9.6 / 5.7 vs surface |
| `--diff-del-line` | `oklch(0.265 0.05 22)` | `oklch(0.965 0.016 20)` | 13.5 / 15.4 |
| `--diff-del-word` | `oklch(0.37 0.10 22)` | `oklch(0.89 0.05 20)` | 9.5 / 12.2 |
| `--diff-del-gutter` | `oklch(0.30 0.065 22)` | `oklch(0.93 0.035 20)` | n/a |
| `--diff-del-fg` | `oklch(0.74 0.15 22)` | `oklch(0.52 0.18 25)` | 7.4 / 6.1 vs surface |
| `--diff-hunk-bg` | `oklch(0.23 0.02 258)` | `oklch(0.965 0.015 258)` | 14.6 / 15.7 |
| **Colorblind** `--diff-add-line` | `oklch(0.27 0.05 250)` | `oklch(0.965 0.018 245)` | 13.0 / 15.6 |
| CB `--diff-add-word` | `oklch(0.38 0.10 250)` | `oklch(0.89 0.05 245)` | 8.7 / 12.5 |
| CB `--diff-add-fg` | `oklch(0.76 0.12 250)` | `oklch(0.50 0.16 255)` | 8.5 / 6.1 |
| CB `--diff-del-line` | `oklch(0.27 0.045 55)` | `oklch(0.965 0.025 70)` | 13.2 / 15.5 |
| CB `--diff-del-word` | `oklch(0.38 0.085 55)` | `oklch(0.89 0.07 70)` | 8.9 / 12.3 |
| CB `--diff-del-fg` | `oklch(0.78 0.13 60)` | `oklch(0.55 0.14 50)` | 8.8 / 5.1 |
> **Revision (after review 06):** colorblind additions moved from blue (hue 245-255) to **teal (hue 200)** so they don't collide with the blue accent and selection. Dark: line `oklch(0.27 0.045 200)`, word `oklch(0.38 0.07 200)`, gutter `oklch(0.31 0.055 200)`, fg `oklch(0.78 0.11 200)` (text 12.8:1 on line, 8.2:1 on word). Light: line `oklch(0.965 0.022 200)`, word `oklch(0.89 0.06 200)`, gutter `oklch(0.93 0.04 200)`, fg `oklch(0.50 0.085 210)` (5.8:1). The §5.7 block below is updated.

Word-vs-line luminance separation is 1.4-1.5:1 in dark and about 1.25:1 in light, comparable to Primer. Syntax-highlighted tokens on these backgrounds must keep at least 4.5:1, so the syntax theme is tuned against `--diff-*-word` (the darkest case), not against the surface.

**Non-color cues (required, WCAG 1.4.1):** a `+`/`−` glyph column is always shown. Deletion rows can get an optional subtle strike texture in the gutter. In high-contrast mode, word changes get a 1px `outline` in `--diff-*-fg`. Colorblind mode is a single setting toggle (`data-diff="cb"`) and is offered in onboarding if the OS reports high contrast.

### 5.4 Status colors

| Token | Dark | Light | vs surface (D / L) | Use |
|---|---|---|---|---|
| `--status-success` | `oklch(0.76 0.15 155)` | `oklch(0.52 0.14 150)` | 9.0 / 5.2 | pushed, clean, CI ok |
| `--status-warning` (dirty) | `oklch(0.82 0.14 80)` | `oklch(0.55 0.12 70)` | 10.2 / 5.0 | uncommitted changes |
| `--status-danger` | `oklch(0.72 0.17 22)` | `oklch(0.54 0.19 25)` | 6.8 / 5.6 | conflict, failed push |
| `--status-info` | `oklch(0.74 0.12 240)` | `oklch(0.52 0.13 245)` | 8.0 / 5.5 | fetching, behind |
| `--status-agent` (live) | `oklch(0.74 0.15 300)` | `oklch(0.52 0.20 300)` | 7.5 / 6.1 | agent writing right now |

Violet is reserved for "agent". It is never used for accent, so the eye learns that violet means a machine is working.

### 5.5 Typography

| Role | Primary pick | Alternative | License |
|---|---|---|---|
| UI | **Inter** 4.x variable (with `opsz`; Inter Display cut for large titles) | **Geist Sans** (if a slightly more "Vercel" geometric feel is wanted) | Both SIL OFL 1.1 [S27][S16] |
| Code / diff | **JetBrains Mono** (tall x-height, distinct `0O1lI`, optional ligatures, off by default for diffs) | **Geist Mono**; IBM Plex Mono for a warmer look | All OFL 1.1 [S28][S16][S29] |
| Fallback stack | `"Inter", "Segoe UI Variable", system-ui, -apple-system, sans-serif` | | |

**Recommendation:** Inter + JetBrains Mono for legibility at 12-13px on Windows ClearType. Geist + Geist Mono is the designer-preferred "modern" alternative; make the pair one token swap so we can A/B it in the mockup. Self-host the WOFF2 subsets in the Tauri bundle (about 300 KB each, variable) with no CDN fetch at runtime.

**Type scale** (1.125 minor-second ratio around a 13px base, matching desktop-app density, like Linear/VS Code):

| Token | Size / line-height | Weight | Use |
|---|---|---|---|
| `--fs-xs` | 11px / 16px | 500 | badges, status bar, kbd hints |
| `--fs-sm` | 12px / 16px | 400 | secondary metadata, sidebar folder labels (uppercase plus 0.04em tracking) |
| `--fs-base` | 13px / 20px | 400 / 500 | default UI, list rows |
| `--fs-md` | 14px / 20px | 500 | pane titles, commit subject in detail |
| `--fs-lg` | 16px / 24px | 600 | view titles, empty-state headline |
| `--fs-xl` | 20px / 28px | 600 | onboarding only |
| `--fs-code` | 12.5px / 20px | 400 | diff and file viewer (user-adjustable 11-16) |

Use `font-variant-numeric: tabular-nums` for every count, hash and time. Apply `-webkit-font-smoothing: antialiased` on macOS only.

**Density:** two modes via `data-density`. **Comfortable** (default) has 28px list rows, a 20px diff line and 32px controls. **Compact** has 24px rows, an 18px diff line and 28px controls.

### 5.6 Spacing, radius, elevation, motion, icons

- **Spacing (4px base):** `2, 4, 6, 8, 12, 16, 20, 24, 32, 48`. Pane padding 12; list row x-padding 12; sidebar indent per level 12.
- **Radius:** `--r-xs 3px` (badges, kbd), `--r-sm 5px` (rows, inputs, buttons), `--r-md 8px` (cards, menus), `--r-lg 12px` (palette, dialogs), `--r-full`. Windows 11 uses 8px top-level window corners; match `--r-md` for menus.
- **Elevation:** level 0 (flat panes, separated by 1px `--border`); level 1 (sticky headers, `--bg-surface` plus a bottom border); level 2 (menus/popovers: `--bg-elevated`, `--shadow-2`); level 3 (palette/dialog: `--shadow-3` plus a 1px inner highlight in dark). In dark, elevation is expressed mostly by **lighter surface L**, with shadows barely visible.
- **Motion:** `--dur-instant 80ms` (hover/press), `--dur-fast 140ms` (menus, toggles), `--dur-base 200ms` (pane slide, composer), `--dur-slow 320ms` (onboarding stream-in). Easing: `--ease-out cubic-bezier(0.2, 0, 0, 1)` (enter), `--ease-in cubic-bezier(0.4, 0, 1, 1)` (exit), `--ease-standard cubic-bezier(0.2, 0, 0.2, 1)`. Under `prefers-reduced-motion: reduce`, durations go to 0 except opacity fades of 80 ms or less, the agent pulse becomes a static dot, and there are no list stream-in transforms. **Never animate the diff content itself.**
- **Icons: Lucide** (ISC; 24-grid, 2px stroke; `lucide-svelte` available) [S30][S31]. Render at 16px with `stroke-width: 1.75` (1.5 at 14px) to match Inter's weight. Phosphor (MIT, 6 weights) is the alternative if filled/duotone states are wanted; Lucide's single consistent stroke fits "calm" better, and Linear's 2026 lesson is *fewer, smaller icons* [S5]. Text labels beat icons for git actions (a "Push" label, not a cloud-arrow alone).
- **Window materials:**
  - **Windows 11:** apply **Mica** (not Acrylic) as the base backdrop via Tauri `windowEffects` / `window-vibrancy` [S32][S33]. It shows **only in the title bar plus the sidebar**; content panes stay opaque `--bg-surface` (Microsoft's own layering guidance [S22]). Because Mica falls back to solid when the window is inactive, in battery saver, or with transparency off, the sidebar token must look right **without** it. Sidebar CSS uses `color-mix(in oklch, var(--bg-app) 72%, transparent)` only when `data-material="mica"` is set.
  - **macOS:** use the `sidebar` vibrancy material for the sidebar only. Never put glass behind diffs or text-dense lists (HIG: glass is for controls/navigation; content gets standard materials [S20]).
  - **Linux:** opaque. Window effects are unsupported there [S32].
  - Ship materials **off by default in v1** behind a setting ("Translucent sidebar"). It's polish, not identity, and transparent Tauri windows have resize-perf caveats with Acrylic [S32].

### 5.7 CSS custom properties (both themes, ready to use)

```css
/* ===== Design tokens v0.1 — intuitive-git-client =====
   Theme: [data-theme="dark"|"light"] on <html>; default follows OS.
   Diff palette: [data-diff="cb"] for blue/orange colorblind mode.
   Density: [data-density="compact"]. Material: [data-material="mica"|"vibrancy"]. */

:root {
  /* --- generator inputs (Linear-style) --- */
  --hue-neutral: 265;
  --hue-accent: 258;

  /* --- type --- */
  --font-ui: "Inter", "Segoe UI Variable", system-ui, -apple-system, sans-serif;
  --font-mono: "JetBrains Mono", "Cascadia Mono", ui-monospace, "SF Mono", Menlo, Consolas, monospace;
  /* alt pair: --font-ui: "Geist", ...; --font-mono: "Geist Mono", ...; */
  --fs-xs: 11px;  --lh-xs: 16px;
  --fs-sm: 12px;  --lh-sm: 16px;
  --fs-base: 13px; --lh-base: 20px;
  --fs-md: 14px;  --lh-md: 20px;
  --fs-lg: 16px;  --lh-lg: 24px;
  --fs-xl: 20px;  --lh-xl: 28px;
  --fs-code: 12.5px; --lh-code: 20px;
  --fw-regular: 400; --fw-medium: 500; --fw-semibold: 600;

  /* --- space / radius --- */
  --sp-0_5: 2px; --sp-1: 4px; --sp-1_5: 6px; --sp-2: 8px; --sp-3: 12px;
  --sp-4: 16px; --sp-5: 20px; --sp-6: 24px; --sp-8: 32px; --sp-12: 48px;
  --r-xs: 3px; --r-sm: 5px; --r-md: 8px; --r-lg: 12px; --r-full: 9999px;

  /* --- layout --- */
  --sidebar-w: 240px; --list-w: 340px; --titlebar-h: 40px; --statusbar-h: 24px;
  --row-h: 28px; --control-h: 32px; --diff-row-h: var(--lh-code);

  /* --- motion --- */
  --dur-instant: 80ms; --dur-fast: 140ms; --dur-base: 200ms; --dur-slow: 320ms;
  --ease-out: cubic-bezier(0.2, 0, 0, 1);
  --ease-in: cubic-bezier(0.4, 0, 1, 1);
  --ease-standard: cubic-bezier(0.2, 0, 0.2, 1);

  /* --- icons --- */
  --icon-sm: 14px; --icon-md: 16px; --icon-stroke: 1.75;

  color-scheme: light dark;
}

/* ---------- DARK (default when OS is dark) ---------- */
:root, [data-theme="dark"] {
  --bg-app:       oklch(0.165 0.006 var(--hue-neutral)); /* sidebar, title bar */
  --bg-surface:   oklch(0.20  0.006 var(--hue-neutral)); /* content panes */
  --bg-elevated:  oklch(0.24  0.008 var(--hue-neutral)); /* menus, palette */
  --bg-hover:     oklch(0.255 0.008 var(--hue-neutral));
  --bg-active:    oklch(0.28  0.009 var(--hue-neutral));
  --bg-selected:  oklch(0.30  0.06  var(--hue-accent));
  --bg-inset:     oklch(0.145 0.006 var(--hue-neutral)); /* code wells, inputs */

  --border:         oklch(0.30 0.008 var(--hue-neutral));
  --border-strong:  oklch(0.38 0.010 var(--hue-neutral));
  --border-control: oklch(0.52 0.010 var(--hue-neutral)); /* >=3:1 */

  --text-primary:   oklch(0.95 0.004 var(--hue-neutral));
  --text-secondary: oklch(0.80 0.008 var(--hue-neutral));
  --text-muted:     oklch(0.66 0.012 var(--hue-neutral));
  --text-on-accent: oklch(1 0 0);

  --accent:         oklch(0.55 0.16 var(--hue-accent));
  --accent-hover:   oklch(0.51 0.16 var(--hue-accent)); /* darker on hover: white text stays >=4.5:1 */
  --accent-text:    oklch(0.76 0.12 var(--hue-accent));
  --accent-subtle:  oklch(0.30 0.06 var(--hue-accent));
  --focus-ring:     oklch(0.72 0.14 var(--hue-accent));

  --status-success: oklch(0.76 0.15 155);
  --status-warning: oklch(0.82 0.14 80);
  --status-danger:  oklch(0.72 0.17 22);
  --status-info:    oklch(0.74 0.12 240);
  --status-agent:   oklch(0.74 0.15 300);

  --diff-add-line:   oklch(0.265 0.045 155);
  --diff-add-word:   oklch(0.37  0.085 155);
  --diff-add-gutter: oklch(0.30  0.06  155);
  --diff-add-fg:     oklch(0.78  0.15  155);
  --diff-del-line:   oklch(0.265 0.05  22);
  --diff-del-word:   oklch(0.37  0.10  22);
  --diff-del-gutter: oklch(0.30  0.065 22);
  --diff-del-fg:     oklch(0.74  0.15  22);
  --diff-hunk-bg:    oklch(0.23  0.02  var(--hue-accent));
  --diff-hunk-fg:    var(--text-muted);

  --shadow-2: 0 4px 12px oklch(0 0 0 / 0.40), 0 0 0 1px var(--border);
  --shadow-3: 0 16px 48px oklch(0 0 0 / 0.55), 0 0 0 1px var(--border-strong),
              inset 0 1px 0 oklch(1 0 0 / 0.04);
  --scrim: oklch(0 0 0 / 0.45);
}

/* ---------- LIGHT ----------
   The app always resolves "system" to an explicit data-theme on <html>
   (matchMedia('(prefers-color-scheme: light)') + change listener / Tauri theme event),
   so no duplicated @media block is needed. Same specificity as :root; declared later, so it wins. */
[data-theme="light"] {
  --bg-app:       oklch(0.975 0.003 var(--hue-neutral));
  --bg-surface:   oklch(1 0 0);
  --bg-elevated:  oklch(1 0 0);
  --bg-hover:     oklch(0.955 0.004 var(--hue-neutral));
  --bg-active:    oklch(0.93  0.005 var(--hue-neutral));
  --bg-selected:  oklch(0.95  0.02  var(--hue-accent));
  --bg-inset:     oklch(0.965 0.003 var(--hue-neutral));

  --border:         oklch(0.915 0.005 var(--hue-neutral));
  --border-strong:  oklch(0.85  0.007 var(--hue-neutral));
  --border-control: oklch(0.64  0.010 var(--hue-neutral));

  --text-primary:   oklch(0.22 0.012 var(--hue-neutral));
  --text-secondary: oklch(0.42 0.014 var(--hue-neutral));
  --text-muted:     oklch(0.53 0.014 var(--hue-neutral));
  --text-on-accent: oklch(1 0 0);

  --accent:         oklch(0.55 0.19 var(--hue-accent));
  --accent-hover:   oklch(0.50 0.17 var(--hue-accent));
  --accent-text:    oklch(0.50 0.18 var(--hue-accent));
  --accent-subtle:  oklch(0.95 0.02 var(--hue-accent));
  --focus-ring:     oklch(0.58 0.19 var(--hue-accent));

  --status-success: oklch(0.52 0.14 150);
  --status-warning: oklch(0.55 0.12 70);
  --status-danger:  oklch(0.54 0.19 25);
  --status-info:    oklch(0.52 0.13 245);
  --status-agent:   oklch(0.52 0.20 300);

  --diff-add-line:   oklch(0.97  0.035 155);
  --diff-add-word:   oklch(0.89  0.085 155);
  --diff-add-gutter: oklch(0.93  0.06  155);
  --diff-add-fg:     oklch(0.50  0.13  150);
  --diff-del-line:   oklch(0.965 0.016 20);
  --diff-del-word:   oklch(0.89  0.05  20);
  --diff-del-gutter: oklch(0.93  0.035 20);
  --diff-del-fg:     oklch(0.52  0.18  25);
  --diff-hunk-bg:    oklch(0.965 0.015 var(--hue-accent));
  --diff-hunk-fg:    var(--text-muted);

  --shadow-2: 0 4px 12px oklch(0.2 0.01 265 / 0.10), 0 0 0 1px var(--border);
  --shadow-3: 0 16px 48px oklch(0.2 0.01 265 / 0.18), 0 0 0 1px var(--border);
  --scrim: oklch(0.2 0.01 265 / 0.25);
}

/* ---------- Colorblind diff (blue / orange) ---------- */
[data-diff="cb"] {
  --diff-add-line: oklch(0.27 0.045 200); --diff-add-word: oklch(0.38 0.07 200); /* teal: clear of accent 258 */
  --diff-add-gutter: oklch(0.31 0.055 200); --diff-add-fg: oklch(0.78 0.11 200);
  --diff-del-line: oklch(0.27 0.045 55);  --diff-del-word: oklch(0.38 0.085 55);
  --diff-del-gutter: oklch(0.31 0.06 55); --diff-del-fg: oklch(0.78 0.13 60);
}
[data-theme="light"][data-diff="cb"] {
  --diff-add-line: oklch(0.965 0.022 200); --diff-add-word: oklch(0.89 0.06 200);
  --diff-add-gutter: oklch(0.93 0.04 200); --diff-add-fg: oklch(0.50 0.085 210);
  --diff-del-line: oklch(0.965 0.025 70);  --diff-del-word: oklch(0.89 0.07 70);
  --diff-del-gutter: oklch(0.93 0.05 70);  --diff-del-fg: oklch(0.55 0.14 50);
}

/* ---------- Density ---------- */
[data-density="compact"] { --row-h: 24px; --control-h: 28px; --lh-code: 18px; }

/* ---------- Window material (opt-in) ---------- */
[data-material="mica"] .sidebar,
[data-material="mica"] .titlebar,
[data-material="vibrancy"] .sidebar {
  background: color-mix(in oklch, var(--bg-app) 72%, transparent);
}

/* ---------- Focus & motion ---------- */
:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 2px; border-radius: var(--r-sm); }
@media (prefers-reduced-motion: reduce) {
  :root { --dur-fast: 0ms; --dur-base: 0ms; --dur-slow: 0ms; }
  .agent-dot { animation: none; }
}
@media (forced-colors: active) {
  .diff-word { outline: 1px solid CanvasText; }
}
```

(Hue is factored into `--hue-*` so the "base, accent, contrast" generator can be added later.)

---

## 6. ASCII wireframes (desktop, about 1280x800, dark)

### 6.1 Inbox / overview (the primary screen, global scope)

```
┌─────────────────────────────────────────────────────────────────────────────────────────────┐
│ ◧  Inbox                                            ⌕ Search or run…  Ctrl K      ─  □  ✕   │
├────────────────────┬──────────────────────────────────┬─────────────────────────────────────┤
│ ▣ Inbox        23  │ Inbox · 23 unseen · 2 agents live│ api-server / feat-auth  (uncommitted)│
│                    │ [Unseen ▾] [Group: Repo ▾]   ⌕   │ src/auth/session.ts   +42 −7  ☐ Seen │
│ PROGRAMMING_FILES  │──────────────────────────────────│─────────────────────────────────────│
│ ▾ api-server  ◉ 5  │ ● api-server                     │ @@ -18,9 +18,14 @@ export function  │
│     ⎇ feat-auth ◉  │ ┃◉ feat-auth · 5 files changed   │ 18  18    const ttl = cfg.ttl;      │
│     ⎇ fix-cache ●2 │ ┃  uncommitted · updated 20s ago │ 19     −  if (!token) return null;  │
│   web-app      3   │ ┃  a91f2c3 Add refresh tokens    │     19 +  if (!token) {             │
│   cli-tools ↑2     │ ┃  Claude · 14m · +120 −31       │     20 +    log.warn("no token");   │
│   infra        ●1  │   b77e010 Cache user lookups     │     21 +    return null;            │
│                    │   Codex · 1h · +18 −4            │     22 +  }                         │
│ SHILOCITY          │ ● web-app                        │ 20  23    return verify(token, ttl);│
│ ▸ game-jam    ↑1↓3 │   3c4d5e6 Fix header layout      │ ··· 12 unchanged lines ···          │
│ ▸ site             │   9a8b7c6 Bump deps              │                                     │
│                    │ ● cli-tools                      │ src/auth/refresh.ts  +78  new  ☐    │
│                    │   ...                            │ ...                                 │
│ + Add folder    ⚙  │                                  │       1 of 5 files seen  ▓▓░░░░░    │
├────────────────────┴──────────────────────────────────┴─────────────────────────────────────┤
│ ● Watching 41 repos · fetched 3m ago                    J/K items · N/P files · V seen · ?  │
└─────────────────────────────────────────────────────────────────────────────────────────────┘
 ┃ = unseen accent bar    ◉ = agent live (violet)   ● = dirty (amber)   ↑↓ = ahead/behind
```

### 6.2 Repo Changes review (worktree scope)

```
┌─────────────────────────────────────────────────────────────────────────────────────────────┐
│ ◧  api-server › ⎇ feat-auth  ◉ agent writing                ⌕ Ctrl K    [Open in ▾]  ─ □ ✕  │
├────────────────────┬──────────────────────────────────┬─────────────────────────────────────┤
│ (sidebar)          │ Changes  History  Files  Branches│ src/auth/session.ts  +42 −7         │
│                    │ ( Uncommitted |●Since seen| vs main)  [Unified|Split] ⋯  ☐ Seen (V)│
│                    │──────────────────────────────────│─────────────────────────────────────│
│                    │ 5 files · 2 seen     +248 −40    │ 19     −  if (!token) return null;  │
│                    │ ☐ src/auth/session.ts   +42 −7 ⟳ │     19 +  if (!token) {             │
│                    │ ☐ src/auth/refresh.ts   +78   new│     20 +    log.warn("no token");   │
│                    │ ☑ src/auth/index.ts     +2  −1   │              ┌────────────────────┐ │
│                    │ ☑ tests/auth.test.ts   +120 −30  │      ◆ 20 ── │ Ask agent: why warn│ │
│                    │ ☐ package.json          +6  −2   │              │ instead of throw?  │ │
│                    │                                  │              │ [Add] Ctrl+Enter   │ │
│                    │  ⟳ = changed again since seen    │              └────────────────────┘ │
│                    │                                  │                                     │
│                    │ ┌ 3 files updated · R refresh ┐  │                                     │
│                    │──────────────────────────────────│─────────────────────────────────────│
│                    │ [ C  Commit… ]                   │ 1 comment for agent  [Send to ▾]    │
└────────────────────┴──────────────────────────────────┴─────────────────────────────────────┘
```

The commit composer (after `C`) replaces the bottom of the list pane:

```
│ Summary  [Add refresh-token rotation__________]  │
│ Description (optional)                           │
│ [_____________________________________________]  │
│ ☑ all 5 files    ✦ Draft from agent             │
│ [ Commit  Ctrl+Enter ]  [ Commit & Push ]   Esc  │
```

### 6.3 History with inline diff

```
├────────────────────┬──────────────────────────────────┬─────────────────────────────────────┤
│ (sidebar)          │ Changes [History] Files Branches │ a91f2c3  Add refresh tokens         │
│                    │ ⌕ filter commits    ⎇ feat-auth ▾│ Claude · 14 min ago · 3 files +120−31│
│                    │──────────────────────────────────│ Co-authored-by: Claude …  ▸ more    │
│                    │ ┃a91f2c3 Add refresh tokens  14m │─────────────────────────────────────│
│                    │ ┃  ✦Claude          +120 −31     │ ▾ src/auth/refresh.ts  +78 new  ☐   │
│                    │ ┃b77e010 Cache user lookups   1h │   1 + import { sign } from "./jwt"; │
│                    │    ✦Codex            +18 −4      │   ...                               │
│                    │  e5f6a7b Merge main         3h   │ ▾ src/auth/session.ts  +40 −29  ☐   │
│                    │    Shilo             merge       │  18  18  const ttl = cfg.ttl;       │
│                    │  0c1d2e3 Init auth module   1d   │  19    − return verify(t);          │
│                    │    Shilo             +300        │      19 + return verify(t, ttl);    │
│                    │  ··· load more ···               │ ▸ tests/auth.test.ts  +2 −2  ☑      │
│                    │                                  │   (seen files collapse, GitHub-style)│
└────────────────────┴──────────────────────────────────┴─────────────────────────────────────┘
  ┃ = unseen commit.  ✦ = agent-authored (from Co-authored-by trailer / author email heuristics).
  The diff pane is a multibuffer: all files in one scroll, N/P to jump.
```

### 6.4 Files viewer

```
├────────────────────┬──────────────────────────────────┬─────────────────────────────────────┤
│ (sidebar)          │ Changes History [Files] Branches │ src/auth/session.ts   @ HEAD ▾       │
│                    │ ⌕ Go to file  Ctrl P   @ HEAD ▾  │ 142 lines · TypeScript · ● modified │
│                    │──────────────────────────────────│ [View] [Diff vs HEAD] [Blame]  E edit│
│                    │ ▾ src                            │─────────────────────────────────────│
│                    │   ▾ auth                       ● │   1  import { verify } from "./jwt";│
│                    │       index.ts                   │   2  import { cfg } from "../cfg";  │
│                    │       refresh.ts          new  ● │   3                                 │
│                    │     ▸ session.ts            ●    │   4  export function getSession(    │
│                    │   ▸ db                           │   5    token?: string               │
│                    │   ▸ routes                       │   6  ) {                            │
│                    │ ▸ tests                          │  ...                                │
│                    │   package.json                ●  │                                     │
│                    │   README.md                      │  (read-only; gutter marks changed   │
│                    │                                  │   lines in add/del colors)          │
└────────────────────┴──────────────────────────────────┴─────────────────────────────────────┘
```

### 6.5 Command palette (Ctrl+K, over any screen)

```
                ┌──────────────────────────────────────────────────────────┐
                │ ⌕  auth                                                  │
                ├──────────────────────────────────────────────────────────┤
                │ GO TO                                                    │
                │ ▸ ⎇ api-server / feat-auth        ◉ agent live    ↵     │
                │   ▢ src/auth/session.ts           api-server     Ctrl P │
                │ ACTIONS · feat-auth                                      │
                │   ✦ Open in Claude Code (with 1 comment)             A  │
                │   ↗ Open in VS Code                                  E  │
                │   ✓ Mark all as seen                           Shift V  │
                │   ● Commit…                                          C  │
                │   ↑ Push                                  Ctrl Shift P  │
                │   ↶ Undo last operation  (commit a91f2c3)       Ctrl Z  │
                ├──────────────────────────────────────────────────────────┤
                │ ↑↓ navigate   ↵ run   Tab more   >actions @repos /files │
                └──────────────────────────────────────────────────────────┘
   640px wide, --bg-elevated, --r-lg, --shadow-3, 8 results visible, scrim behind.
```

---

## 7. Challenge: where this risks complexity creep

1. **Three nouns for one thing.** Inbox, Changes and History each show "diffs to review". If they become three screens with three layouts, the app turns into GitKraken. **Fix:** one Review screen whose list is scoped (global, repo, worktree) and whose items are review items (snapshot or commit). The tabs are filters, not destinations.
2. **The staging area.** For an AI-written-code reviewer, staging is noise. **Fix:** hide it entirely. Commit takes all files by default; per-file inclusion appears only inside the composer; there's no hunk staging in v1 (palette-only later).
3. **The graph.** Everyone asks for it; almost no reviewer needs it. **Fix:** a single-lane gutter, off by default. The full graph is a v2 "More" route, if ever.
4. **Agent orchestration temptation.** Showing agent status leads to approve-permissions buttons, then launching agents, then a terminal pane. That's the GitButler/GitKraken trajectory (see 01 report). **Fix:** read-only signals (the live dot) plus handoff (`Send to…`). Never host a terminal.
5. **Badge soup in the sidebar.** Five status types times many repos becomes a Christmas tree. **Fix:** at most two badges, by priority (§3.3); ahead/behind in neutral grey; only the agent and the unseen count get color.
6. **Settings explosion.** Diff options (whitespace, word diff, split, wrap, font size, tab width, syntax theme). **Fix:** three are visible in the diff `⋯` menu (Unified/Split, Hide whitespace, Wrap); everything else lives in Settings.
7. **Discovery noise.** `node_modules` vendored repos, submodules, archived clones. **Fix:** default ignore globs, depth limit 4, and a "Hide repo" context action; hidden repos live in Settings.
8. **"Seen" on day one.** If initial state is "unseen", the first run is unusable (§3.8). Treat this as a hard requirement.

### What stays OFF the main screen (progressive disclosure)

| Feature | Where it lives |
|---|---|
| Commit graph | History toggle (gutter) or a v2 route |
| Staging / hunk staging | Inside the commit composer only |
| Stash, cherry-pick, rebase, merge, reset, revert | Palette (`>`) plus the commit context menu |
| Remotes, tags, submodules, LFS | Settings › Repository, or palette |
| Blame | Files viewer toggle |
| Branch create/delete/rename | Branches tab plus palette |
| Fetch / pull | Automatic background fetch (configurable); manual via palette; push shows only when ahead |
| Op log / undo history | `Ctrl+Z` plus a toast; full list via palette "Undo history…" |
| Split diff, whitespace, wrap | Diff `⋯` menu |
| Theme, density, fonts, colorblind diff | Settings plus palette |
| Account / auth / hosting (GitHub PRs) | Not in v1 |

### The one primary screen

**Review (scope = Inbox)**: sidebar, unseen-items list, multibuffer diff with Seen checkboxes and an "N of M seen" progress bar. Every other surface is a scope change (pick a repo or worktree), a tab (Files, Branches), or a palette action. If the user does nothing but press `J`, `N`, `V` all morning, the product has succeeded.

---

## Recommendations

1. **Build one Review screen first** (sidebar, list, multibuffer diff) with scopes Inbox, repo and worktree. Ship Changes and History as list filters on it. Files and Branches come second.
2. **Make "seen" the core data model:** per commit SHA and per (worktree, path, blob hash), with auto-unseen on re-change. On first add, mark everything seen.
3. **Keyboard model:** `J/K` items, `N/P` files, `V` seen, `Shift+V` all seen and advance, `C` commit, `E` editor, `A` ask agent, `Ctrl+K` palette, `?` sheet. Show shortcuts in the palette.
4. **Adopt the token block in §5.7 as-is for the mockup.** Neutral hue 265 at low chroma, accent 258, violet 300 reserved for "agent live", Primer-derived diff colors in OKLCH, and a blue/orange CB toggle.
5. **Fonts:** Inter + JetBrains Mono (default); Geist + Geist Mono as a one-variable alternate to A/B in the mockup. All OFL; self-host.
6. **Icons:** Lucide at 16px with 1.75 stroke, used sparingly; text labels for git verbs.
7. **Materials:** off in v1. Later, Mica (Windows 11) or sidebar vibrancy (macOS) on the sidebar and title bar only; never behind diffs.
8. **Agent integration = handoff only:** the live-dot heuristic, inline comments to a prompt, and "Send to Claude Code / Codex / clipboard". No embedded terminal.
9. **Live-update etiquette:** never reflow the diff under the reader; show an "N files updated · R" pill.
10. **Validate in the HTML mockup:** the dim-sidebar contrast in both themes, the word-diff visibility in light mode (1.25:1 separation is the weakest number here), and the 13px Inter rendering on Windows.

## Open questions / risks

- **Agent-live detection** is a heuristic (file mtime churn in a worktree). False positives come from builds, formatters and `npm install`. It needs ignore globs and perhaps reading `.claude/` / `.codex/` session files **(unverified)**.
- **Agent attribution** (`✦ Claude`) relies on `Co-authored-by` trailers and author emails; uncommitted changes have no author. It may need opt-in agent hooks later.
- **Light-mode word-diff separation** (about 1.25:1 vs line bg) matches GitHub but may be weak on low-quality panels. Consider an `outline` on word spans as a user option.
- **OKLCH support:** WebView2 (Chromium) and WKWebView (Safari 15.4+) support `oklch()` and `color-mix()`. Older WebKitGTK on some Linux distros may not **(unverified)**, so pre-compute hex fallbacks at build time if Linux matters.
- **Mica in Tauri** requires a transparent window, which has known resize-performance quirks [S32]. Test before enabling.
- **Scale:** 40+ repos with live watchers, and diffs of 5k+ lines. List and diff virtualization is mandatory from day one (GitHub had to add it [S23]).
- **"Since last seen" for working changes** requires storing the seen blob content (or a hash plus a git object). If the agent rewrites history (amend/rebase), commit seen-state is orphaned, so fall back to patch-id matching.
- **Geist vs Inter** is a taste call; decide in the mockup.
- **macOS accent following** vs a fixed brand blue: pick one before the mockup is finalized.

## Sources

- [S1] GitHub changelog, "Improved pull request Files changed page on by default" (2026-01-22): https://github.blog/changelog/2026-01-22-improved-pull-request-files-changed-page-on-by-default/
- [S2] GitHub Docs, "Reviewing proposed changes in a pull request" (Viewed checkbox, auto-unmark): https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request
- [S3] `@primer/primitives` 10.7.0 functional theme CSS (light, dark, light-colorblind, dark-colorblind): https://unpkg.com/@primer/primitives@10.7.0/dist/css/functional/themes/dark.css (and `light.css`, `light-colorblind.css`, `dark-colorblind.css`); Primer color overview: https://primer.style/foundations/color/overview
- [S4] See `01-competitive-landscape.md` (GitHub Desktop, Fork notes and their sources).
- [S5] Linear changelog, "UI refresh" (2026-03-12): https://linear.app/changelog/2026-03-12-ui-refresh
- [S6] Sublime Merge home and FAQ: https://www.sublimemerge.com/ , https://sublimemerge.com/docs/faq
- [S7] Sublime Merge description (side-by-side and character diff): https://www.softpedia.com/get/Programming/Other-Programming-Files/Sublime-Merge.shtml
- [S8] GitButler docs, virtual branches / unassigned changes: https://docs.gitbutler.com/features/virtual-branches ; release 0.15 blog: https://blog.gitbutler.com/gitbutler-15-quirky-quinceanera
- [S9] GitButler overview (operations log, snapshots): https://docs.gitbutler.com/overview
- [S10] GitButler, "Review agent work": https://docs.gitbutler.com/ai-agents/review-agent-work
- [S11] Linear, "How we redesigned the Linear UI": https://linear.app/blog/how-we-redesigned-the-linear-ui
- [S12] Linear, "Behind the latest design refresh": https://linear.app/blog/behind-the-latest-design-refresh
- [S13] Raycast Manual, Action Panel: https://manual.raycast.com/action-panel ; Keyboard shortcuts: https://manual.raycast.com/keyboard-shortcuts
- [S14] Raycast blog, "A fresh look and feel": https://raycast.com/blog/a-fresh-look-and-feel
- [S15] Zed docs, Agent Panel (Review Changes multibuffer): https://zed.dev/docs/ai/agent-panel
- [S16] Geist font (OFL 1.1): https://github.com/vercel/geist-font ; https://vercel.com/font
- [S17] Vercel Geist Design System: https://vercel.com/geist
- [S18] Radix Colors, "Understanding the scale": https://www.radix-ui.com/colors/docs/palette-composition/understanding-the-scale
- [S19] Apple HIG, Sidebars: https://developer.apple.com/design/human-interface-guidelines/sidebars
- [S20] Apple HIG, Materials: https://developer.apple.com/design/human-interface-guidelines/materials
- [S21] WWDC25, "Build an AppKit app with the new design": https://developer.apple.com/videos/play/wwdc2025/310/
- [S22] Microsoft Learn, "Mica material" (updated 2026-07): https://learn.microsoft.com/en-us/windows/apps/design/style/mica
- [S23] GitHub changelog, Files changed Feb 5 updates: https://github.blog/changelog/2026-02-05-improved-pull-request-files-changed-february-5-updates/ ; commit-by-commit review (2025-12-11): https://github.blog/changelog/2025-12-11-review-commit-by-commit-improved-filtering-and-more-in-the-pull-request-files-changed-public-preview/
- [S24] Graphite docs, PR page overview: https://graphite.com/docs/pr-page-overview
- [S25] Graphite blog, PR page redesign: https://graphite.com/blog/pr-page-redesign
- [S26] Graphite inbox: https://graphite.dev/features/inbox ; review docs: https://graphite.dev/docs/review-pull-requests
- [S27] Inter typeface (OFL 1.1): https://rsms.me/inter/ ; https://github.com/rsms/inter **(license from memory; verify)**
- [S28] JetBrains Mono (OFL 1.1): https://github.com/JetBrains/JetBrainsMono **(license from memory; verify)**
- [S29] IBM Plex (OFL 1.1): https://github.com/IBM/plex **(license from memory; verify)**
- [S30] Lucide license (ISC): https://lucide.dev/license ; Lucide v1 news (InfoQ, 2026-06): https://infoq.com/news/2026/06/lucide-v1-icons
- [S31] Phosphor vs Lucide comparison: https://www.allsvgicons.com/compare/phosphor-vs-lucide/ ; phosphor-svelte: https://npmjs.com/package/phosphor-svelte
- [S32] Tauri `WindowEffect` enum (Mica, Acrylic, platform notes): https://docs.rs/tauri-utils/2.8.0/tauri_utils/enum.WindowEffect.html
- [S33] tauri-apps/window-vibrancy: https://github.com/tauri-apps/window-vibrancy
- WCAG 2.2 Understanding 1.4.11 Non-text Contrast and 1.4.1 Use of Color: https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html , https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html
- Superhuman, "How to build a remarkable command palette": https://blog.superhuman.com/how-to-build-a-remarkable-command-palette/
