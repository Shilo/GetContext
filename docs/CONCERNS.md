# Concerns, open questions, and to-dos

*The single place for what is unresolved. Last updated 2026-11-30. When an item is resolved, move the decision into [PROPOSAL.md](PROPOSAL.md) or [FEATURES.md](FEATURES.md) and mark it done here.*

---

## 1. Screen density: can it be simpler without losing function? **(open, needs a dedicated review)**

### The concern (user's words, paraphrased closely)
> The workflow and functionality make a lot of sense, but I'm not sure about having so much on the screen at once. When an application has a ton of buttons and a ton of text, it becomes an overload of too much data at once. I want it to be simplicity first **without hindering the functionality**. I don't know if that's even possible, or how to improve it, but it needs to be challenged and reviewed.

This is the user's top design concern. **The design must be challenged and reviewed specifically for simplicity before UI implementation starts.** The current proposal and mockup are a functional baseline, not the final layout.

### Why the concern is justified
The [mockup](design/mockup.html) at 1440×860 shows all of these at once, before the user does anything:

| Region | What's visible |
|---|---|
| **Title bar** | Breadcrumb (folder › repo › branch › tab), search field with Ctrl+K hint, colorblind toggle, theme toggle, window controls |
| **Sidebar** | What's new, Pinned, two folder groups, Active/Dormant sections, ~10 repo or worktree rows (each with up to 2 badges and a tool icon), Add folder, two footer icons |
| **Repo header** | Repo name, branch picker, tool label, "Changing" state, Fetch (with time), Push ↑n, Open in ▾ |
| **List pane** | 3 tabs, 2-way scope switcher, a changed-files header with +/− totals, file rows (each with checkbox, status letter, path, +/−), an "updated" pill, and the **commit box** (summary, description, button) |
| **Diff pane** | Title, Changing badge, "updated 20s ago", file count, +/− totals, "0/5 viewed" progress, Unified/Split toggle; per file: a sticky header with path, +/−, change bar and Viewed checkbox; hunk headers; collapsed-lines rows; line numbers on both sides |
| **Status bar** | Watch state, fetch time, changing count, and **6 keyboard hints** |

That adds up to roughly **25–35 distinct controls or labels** competing for attention in the chrome alone, before any code. Each one is individually justified. Together they risk the "GitKraken feeling" the product exists to avoid. The challenge review ([06](research/06-challenge-review.md)) pushed toward *familiarity* (GitHub Desktop shape) and *function* (visible commit box), which made density worse, not better.

### The tension
- **Simplicity** wants fewer things visible, a single focus, and calm.
- **Function** (multi-repo, worktrees, unread state, live changes, commit/push, hand-off) needs *some* surface for each feature.
- **Discoverability** (a GitHub Desktop user shouldn't need a tutorial) argues against hiding everything behind the palette or keyboard.

The open question is whether there is a layout that keeps every function **reachable** while showing far fewer things **at once**.

### Ideas to evaluate in the review (not decisions)
- **Two panes by default instead of three.** Merge the file list into the diff (a sticky file navigator at the top of the diff, or a collapsible strip), or show the list *or* the diff at narrow widths.
- **One badge per sidebar row, not two.** Hover shows the rest. Hide ahead/behind entirely in the sidebar.
- **Sidebar shows only Active by default.** Dormant repos, Pinned and folder headers are reachable but not always rendered. Consider a single flat "recent activity" list instead of a folder tree.
- **Collapse the commit box to a single button**, "✦ Commit 5 files". This pairs naturally with the AI-first commit flow in §2: no text fields on screen at all by default.
- **Contextual actions on hover or selection only** (Viewed checkbox, Open in, per-file actions) rather than permanently rendered.
- **Remove secondary telemetry from always-on view:** "updated 20s ago", the "0/5 viewed" progress, fetch time, keyboard hints in the status bar (keep `?`), +/− totals in multiple places (show once).
- **Drop the status bar entirely**, and put the remaining state in the sidebar footer.
- **Merge header rows.** One header per pane maximum. Branch, tool and changing state as one compact line.
- **A "reading mode"** that hides the sidebar and list and shows only the diff, entered automatically when scrolling a diff (like Ctrl+\ but automatic).
- **Progressive disclosure tiers:**
  - Tier 1 is always visible (repo list, changed files, diff, one primary action).
  - Tier 2 appears on hover or selection.
  - Tier 3 lives in menus or the palette.
  
  Assign every control in the table above to a tier explicitly.
- **Typography over chrome:** use weight, size and spacing to group and rank instead of borders, pills and badges.

### How to run the review (to-do)
1. **Element inventory:** list every visible control or label in the mockup, assign each a tier (1/2/3), and target **≤ 12 tier-1 elements** outside the code itself.
2. **Benchmark against calm references:** GitHub Desktop, Linear, Things, Apple Notes and Arc. Count their visible controls per screen.
3. **Design critique pass** with the `impeccable` skill (critique and distill), plus an adversarial reviewer told to *remove* things.
4. **Produce 2–3 alternative layouts** in the mockup (for example "current", "two-pane", "focus") and compare them side by side.
5. **Five-second test:** show each layout for 5 seconds. Can the user say what changed and what to do next?
6. **Constraint:** no feature in [FEATURES.md](FEATURES.md) may become unreachable. It may only move tiers.

---

## 2. AI commit (new feature, see [FEATURES.md §1.5](FEATURES.md)): concerns

The user wants committing to be **AI-first**: one button writes the message and commits; editing is optional, afterwards. Concerns to resolve during design and implementation:

| Concern | Detail | Current thinking |
|---|---|---|
| **The "no built-in AI" rule** | The original rule forbade in-app LLM calls and API keys | Refined: the app makes **no model calls of its own and stores no API keys**. AI commit runs through the user's **installed agent CLI** (Claude Code, Codex; T3 if it offers one). The user's existing subscription pays for it. |
| **Latency** | A CLI round-trip may take 3–20 s | Show inline progress ("Writing message…") and allow cancel. Never block the UI. Consider a cheap/fast model flag if the CLI supports one (unverified). |
| **Edit after commit = amend** | Changing the message means `git commit --amend` | Allow only while the commit is HEAD and **unpushed**. After push, disable with a reason. Never auto-amend if the agent has committed on top in the meantime: re-check HEAD. |
| **Privacy** | The diff is sent to the agent vendor's service | It's the same vendor the user already sends code to. Show a one-time disclosure naming the tool. Exclude untracked or ignored files the user didn't select. |
| **Large diffs** | Token limits, cost | Send `--stat` plus truncated hunks above a size cap. Summarize per file. |
| **Message quality and conventions** | Should match repo style | Pass the last ~10 commit subjects plus any convention notes in `AGENTS.md`/`CLAUDE.md` (Conventional Commits, etc.). |
| **Agent CLI side effects** | An agent CLI could try to edit files or run tools | Pipe the diff on stdin and run in a no-tools / print-only mode. **Verify the exact flags** (`claude -p …`, `codex exec …`). |
| **No CLI installed** | Some users have neither | Fall back to the manual message fields as the default. Detect at startup. |
| **Commit hooks** | `commit-msg` hooks may rewrite or reject the message | Run hooks normally; show the hook output on failure. |
| **Partial commits** | The user may untick some files | Generate the message only from included files. |
| **Trust** | Auto-committing a wrong summary | Optional setting "Review message before committing" (off by default, per the user's preference). The result toast always shows the message with **Edit** and **Undo commit**. |
| **Attribution** | Should the commit get an AI trailer? | Default none (the user turned off Claude's attribution trailer globally). Make it a setting. |

---

## 3. T3 Code integration: concerns

- T3 Code is the **most-used agent tool on this machine** (67 of 91 worktrees; 99 `t3/*` branches). It must be first-class alongside Claude and Codex in detection, labels and "Open in…".
- **Detection is already designed:** `~/.t3/worktrees/<repo>/t3-*`, `<repo>/.t3-worktrees/*`, `t3/` branches, and the `T3-Head-Moved-At:` trailer (its meaning is unverified).
- **"Open in T3 Code" launch mechanism is unverified.**
  - On this machine, T3 Code (Nightly) is installed at `%LOCALAPPDATA%\Programs\t3code\` and registers a **`t3code://` URL protocol**.
  - Whether that protocol (or launching the exe with a folder argument) can open or focus a specific project or worktree is **not documented**.
  - A `t3code .` CLI is reported as planned, not shipped [Better Stack guide].
  - Options to test:
    1. `t3code://…` with a path;
    2. `"T3 Code (Nightly).exe" <path>`;
    3. fall back to focusing T3 Code and copying the path or prompt to the clipboard.
- **Session awareness for T3** (which T3 thread owns a worktree, busy or idle) needs research into T3's local state. Same opt-in, read-only, cwd/status/title-only rules as Claude and Codex.
- T3 Code is fast-moving (Nightly channel). Keep its signatures in the data-driven signature table.

---

## 4. Technical and product risks (carried from [PROPOSAL §8](PROPOSAL.md))

| Risk | Status | Mitigation |
|---|---|---|
| WebView2 RAM higher than hoped | Open | Measure in Phase 0; freeze the shell then |
| Recursive watchers on ~230 worktrees too costly | Open | Phase 0 storm test; fallback to hot-repo watcher + `.git` fingerprints |
| Bought diff viewer is a young API (@pierre/diffs) | Open | Wrap it; CodeMirror 6 as the stable alternative |
| Windows git spawn cost (23–30 ms) | Open | Persistent `cat-file --batch`, file reads for refs; gix later |
| Agent convention churn (paths, prefixes, trailers) | Ongoing | Bundled signature table plus user overrides |
| Discovery noise (two-thirds of found repos are nested; 271 inside ignored paths) | Designed | Pass 1 only, hide ignored, Active/Dormant |
| Unread layer may nag instead of help | Open | Implicit "seen on open"; validate in use; keep it removable |
| "Changing" dot false positives (builds, installs) | Open | Ignore globs; storm detection |
| GitButler or the GitHub Copilot app adds multi-repo review | Watch | Stay agent-agnostic; move fast |
| Solo effort (~9–13 weeks for v1 after Phase 0; estimate) | Open | Cut line defined in PROPOSAL §7 |
| Screen density (§1) | **Open, high priority** | Dedicated simplicity review before UI build |

---

## 5. Unanswered questions for the user

From [PROPOSAL §9](PROPOSAL.md), plus new ones:

1. Browse (GitHub Desktop + unread dots) or triage (inbox to zero)?
2. Is "seen" automatic on open, or only when you tick it?
3. ~~Which agent tools must be recognized on day one?~~ **Answered:** Claude, Codex **and T3 Code**.
4. Is Windows-only OK for v1?
5. Does "lightweight" mean a tiny download (Tauri vs Electron)?
6. Push credentials: HTTPS through GCM, SSH with passphrase, or both?
7. Smaller v1 in ~2–3 months, or fuller in ~5–6?
8. Open source? A real name?
9. **New:** for AI commit, which CLI by default (Claude Code, Codex, or ask)? Should "Commit" also push by default, or stay separate?
10. **New:** if no agent CLI is installed, is an optional API-key provider acceptable, or stay CLI-only?

---

## 6. To-do backlog

### Design
- [ ] **Simplicity / density review** (§1): element inventory, tiers, 2–3 alternative layouts, five-second test.
- [ ] Update the [mockup](design/mockup.html) for the **AI-first commit** flow: a single "✦ Commit" button, generated-message toast with Edit / Undo, manual fields behind "Write message myself".
- [ ] Add **T3 Code** to the mockup's "Open in" menu and its tool icons. The mockup shows T3 rows but the menu lists only Claude and Codex.
- [ ] Decide light-mode word-diff contrast (1.25:1 separation is the weakest token; 05 §5.3).

### Verify (facts not yet confirmed)
- [ ] T3 Code: whether `t3code://` or the exe can open a folder; the meaning of `T3-Head-Moved-At`; T3's local session state.
- [ ] Exact non-interactive, no-tools flags for `claude -p` and `codex exec` when used as a commit-message generator.
- [ ] Claude Desktop's default branch prefix; Cursor's local worktree folder; whether Codex `/undo` still exists (02 open questions).
- [ ] Azure Artifact Signing 2026 price and individual eligibility (03).
- [ ] WebKitGTK `oklch()` support, if Linux ever matters (05).

### Phase 0 spikes (see [PROPOSAL §7](PROPOSAL.md))
- [ ] (a) Install Rust and MSVC Build Tools; Tauri hello-world; RAM and cold/warm start measurement; freeze the shell.
- [ ] (b) Recursive-watcher storm test on ~230 worktree roots.
- [ ] (c) Diff viewer bake-off: @pierre/diffs vs CodeMirror 6 MergeView.
- [ ] (d) Streaming discovery over a Tauri channel.
- [ ] (e) Blob-OID hashing parity under `core.autocrlf=true`.
- [ ] (f) **New:** AI commit spike. Time `claude -p` / `codex exec` message generation on real diffs, check output quality against repo style, and confirm no side effects.

### Documentation hygiene
- [ ] Keep FEATURES.md, PROPOSAL.md, CONCERNS.md and AGENTS.md in sync when scope changes. (`CLAUDE.md` stays a one-line `@AGENTS.md` import.)
- [ ] After the simplicity review, mark which parts of [05](research/05-ux-and-visual-design.md) and the mockup are superseded.

---

## Sources (for new items in this doc)
- T3 Code desktop app guide: https://www.mintlify.com/pingdotgg/t3code/guides/desktop-app
- T3 Code overview, including the planned `t3code .` command: https://betterstack.com/community/guides/ai/t3-code/
- T3 Code repository notes (the `t3code://` protocol, worktree setup via `t3.json`): https://raw.githubusercontent.com/pingdotgg/t3code/main/AGENTS.md
- Local check, read-only (2026-11-30): registry key `HKCU\Software\Classes\t3code` → `T3 Code (Nightly).exe "%1"`.
