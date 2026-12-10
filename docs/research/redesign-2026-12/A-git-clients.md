# A. Current Git clients and how they organize work (state as of 2026-12-10)

Labels: **[doc]** = official vendor source I fetched (docs, changelog, release notes, vendor blog, official issue tracker). **[3p]** = third-party blog/forum/issue/news. **[snippet]** = seen only in a search-result summary, not fetched. **[memory, unverified]** = from my prior knowledge, not checked this session. Vendor blogs are primary sources but promotional; treat their claims as the vendor's.

Note on method: page fetches go through a summarizer, so quotes are short and occasionally paraphrased. Where a page did not state something, I say so rather than infer it.

---

## 1. Product-by-product

### 1.1 GitHub Desktop (3.6.x, worktrees since June 2026)

| Aspect | Finding |
|---|---|
| Opens to | Single window, one repo at a time; toolbar = Current Repository ▾ · Current Branch ▾ · Fetch/Push, then Changes/History. [memory, unverified for 3.6 but consistent with the 3.6 changelog screenshot description] |
| Organizing unit | **Repository**. Worktrees are a *third* toolbar dropdown: "a new Current Worktree menu in the top toolbar," next to Current Repository and Current Branch. [doc] changelog 2026-06-26 |
| Worktree vs branch switch | Explicitly separated: Worktree ▾ sits **between** Repository ▾ and Branch ▾; it **only appears once the repo has ≥1 linked worktree**; first worktree is created from Repository > New Worktree… or right-click on the Repository dropdown. List is grouped "Main worktree" / "Linked worktrees", each entry shows directory name + branch, with a filter field; active marked with a checkmark. Switching = 2 clicks (open dropdown, pick). [doc] Managing worktrees docs |
| Steps to a worktree of *another* repo | Repository ▾ → pick repo → Worktree ▾ → pick worktree = **4 clicks**, plus Recent list does not remember worktrees (see issues). [doc] + issue #22376 |
| Name disambiguation | Weak. Worktree list displays and searches by **folder basename only**; same-basename worktrees are indistinguishable; reporter says LLM-created worktrees hit this "10-20% of the time". Open, backlog, not committed. Issue #22375 (2026-06-24) [doc: official tracker]. Showing the **branch name in the repository menu** has been requested since 2019 (#8158, ~21 👍), labeled not-planned in 2024, "pitch" 2026-03. [doc] |
| Multi-repo | No cross-repo dashboard; one main window only. Request "Open a repository or worktree in a new window" (#22427, 2026-06-29, ~10 👍) explicitly cites coding agents making multi-repo work common; backlog, not committed. Bulk add from parent folder: none known [memory, unverified]. |
| Prominence | Changes list + commit box + diff (GitHub-Desktop-shape). |
| AI | Copilot-powered commit message generation and merge-conflict resolution, now on the "Copilot SDK", model picker, BYOK/local model; commit-message generation reads `.github/copilot-instructions.md` and `AGENTS.md`. Requires Copilot. **Bolted onto the manual commit box.** [doc] changelog |
| Pain points | Worktree deleted by agent → Desktop showed "missing repository" (fallback only survived `rm -rf`, not `git worktree remove`/`prune`); fixed 2026-07 (#22604, PR #22606). Recent list fixed at 3 entries and forgets worktrees (#22376). Fetch/pull slowness after latest update (#23115, 2026-11). [doc: tracker] A community fork ("corvene") has added worktree path search, per-worktree Recent entries, and multiple windows/repo tabs (commits referencing #22375/#22376/#22427, Sep–Oct 2026) — i.e. users are patching exactly these gaps. [doc: tracker cross-refs] |

### 1.2 GitKraken Desktop 12.x (and GitKraken's agent products)

| Aspect | Finding |
|---|---|
| Opens to | New Tab screen with search (12.4 added Ctrl+Alt+F to focus it); repos open as **tabs**; each tab = Left Panel + Commit Graph + commit/WIP panel. [doc] release notes |
| Organizing unit | **Repo tab + commit graph.** Worktrees are inside the repo: Left Panel has a `List | Agents` toggle (List = branch-focused; Agents = worktree cards). [doc] Agents view docs |
| Worktree vs branch switch | Distinguished. "Open this worktree" switches the *current tab's* working directory; "Open worktree in new tab" opens a separate tab; since 12.4.1 (2026-09-02) **worktree tabs of the same repo are grouped** in the tab bar. Branch checked out in a worktree has no Delete; you remove the worktree (optionally with local/remote branch). Graph shows **one WIP row per worktree** with changes or an agent session (12.3.0), with an "Open Worktree" action. [doc] worktrees docs, release notes |
| Name disambiguation | 12.6.1 (2026-10-20): worktree **folder name shown under branch name** when they differ, in Left Panel and Agents panel; hover shows full path; detached worktrees show the SHA in the WIP row (12.6.1). [doc] |
| Agents view | Each card = one worktree: branch (+folder), WIP count, ahead/behind, one status row per agent session (Running, Thinking, Using tool, Awaiting approval, Needs response, Error, Waiting for input), merged-PR pill. Allow/Deny permission prompts inline for Claude Code, Codex CLI, Copilot CLI. Eye icon focuses an **external** agent's window. Search + Sort & filter (needs attention, has sessions, has changes, has PR, current). Can **start** agents (Claude Code, Codex, Copilot, Gemini, OpenCode, Cursor CLI) with setup commands. [doc] Agents docs; 12.0–12.6 release notes |
| Multi-repo | Agents view scope appears to be the **open repository** only (docs describe it per repo; not explicitly stated). [doc, inference] Local Workspaces can "Sync with local directory" to auto-add all repos in a folder and bulk Fetch/Pull; Launchpad = PRs/issues/WIPs across a **Cloud** workspace (Pro). [snippet of doc pages] |
| Prominence | Commit graph is still the centerpiece; agent status is layered *into* the graph and left panel. |
| AI | "Compose commits with AI" (needs your own API key or GitKraken AI), AI PR titles/descriptions; in-app PR review **replaced** by GitKraken Code Review on gitkraken.dev (12.3.0). [doc] |
| Positioning | GitKraken's own 2026-07-28 blog: Desktop is for "one developer, one agent, one repo"; multi-repo parallel agents belong in **Kepler**. [doc] |
| Pain points (vendor-stated) | Manual worktree creation per session, a terminal per agent, window-switching to check status, **orphaned worktrees after merge**; cleanup shipped "because of feedback from developers". [doc] blog 2026-04-16 |

**GitKraken Kepler** (public preview; blog 2026-07-31; build "0.8" per 2026-07-27 blog): organizing unit is the **Task**, started from an issue or PR, spanning **any number of repos**, each in its own worktree with an agent; views = list, **Kanban (exploring / in development / needs review / done)**, console. For review it **hands off to GitKraken Desktop** to "check the live diff, then commit and push". Windows/Mac/Linux. Explicitly "not an IDE". [doc] Kepler page + blogs. No user feedback quoted. This is the clearest counterexample to the hypothesis — but note it is a *separate product*, and it launches agents (which our product rules forbid).

### 1.3 GitButler (0.16 → 0.23)

| Aspect | Finding |
|---|---|
| Organizing unit | **Workspace of parallel/stacked branches applied to one working directory** ("virtual branches"), plus unassigned changes. Changes are *assigned* to branches rather than staged. [doc] docs; [3p] reviews |
| Worktrees | Historically avoided ("parallel agents do not require separate worktrees"). **0.23 (late Oct 2026) adds worktree support**: mix parallel branches in main checkout, isolated branches in separate dirs, and stacks; `but move` between them; `.worktreeinclude` with copy-on-write clone. Also "less gitbutler/workspace": no integration merge commit when only one branch. [doc] 0.23 post |
| UI direction | 0.23 previews an experimental **GPUI native desktop client with a "multi-project layout"** replacing the Tauri app; details not published. [doc] |
| Agents | Agents tab (0.16, ~Sep 2025): Claude Code sessions tied to branches, auto-commit to branch, per-branch token/cost. Claude Code hooks (`but claude pre-tool/post-tool/stop`) split an external session's changes into a branch per session. 0.20+: agents drive the `but` CLI via an installed skill; `but agent setup` (0.22). [doc] |
| Review | Docs "Review agent work": inspect branches/commits the agent created in TUI (`but tui`), CLI, or desktop; adjust branch assignment / commit membership / history; Timeline / `but oplog` / `but undo` as safety net. **Review = reshaping history, not reading diffs in an inbox.** [doc] |
| Warnings | Parallel branches share one filesystem, deps, generated files, app state — "not runtime isolation"; overlapping edits need stacking or worktrees. [doc] parallel-agents |
| User voice | Trigger.dev (2026-04-16) ditched worktrees for GitButler in a large monorepo (ports, DB isolation, 9.8 GB for two worktrees cited from a Cursor forum user, per-worktree installs) but **skips GitButler's hooks** because one session spans multiple branches; downsides: same-file races, no build isolation, stateful tests. [3p] |

### 1.4 Fork (Windows 2.24, 2026-11-06)

| Aspect | Finding |
|---|---|
| Opens to / unit | **Repo tabs** (since 2.22, 2026-08-28: optional **vertical tabs**) + per-repo sidebar (branches, remotes, tags, stashes, worktrees, submodules). **Workspaces** group tabs (since 1.56, 2020; window-specific since 2.71 Mac per releasebot [3p]). [doc] Windows release notes |
| Worktrees | Shown in sidebar (1.87, 2023), nested (1.88), create/delete (1.96), **listed above Pinned** (2.17, 2026-03-13), **worktree icon on branches checked out elsewhere** (2.17), Create Worktree dialog + Quick Launch command (2.17), **"Disambiguated worktree tabs and sidebar items"** (2.18, 2026-03-24), checkout remote branch as worktree (2.21), per-worktree view settings inheriting from source (2.23). Checking out a worktree's branch **opens the worktree repo** (2.0) — i.e. "switch branch" silently becomes "open checkout". [doc] |
| Disambiguation | Tab header shows first differing path component for same-name repos (2.12, 2025-09). [doc] |
| Multi-repo | **Repository Manager** (since 1.18) with folder rescan, subfolders, "recent" section. No cross-repo "what changed" view. [doc] |
| AI | Claude Code integration for branch reviews and commit messages (2.14, 2025-11; reworked branch review 2.15). [doc] Uses the user's agent CLI — notable precedent. |
| Also | "Select Stale Local Branches" in sidebar (2.16) — cleanup affordance. [doc] |

### 1.5 Tower (Mac 18.5 2026-11-25; Windows 16)

| Aspect | Finding |
|---|---|
| Unit | Repositories window (bookmarks, can "Search Local Hard Drive…" / batch add from a root folder) → one repo window with sidebar (Working Copy, branches, etc.). [doc via snippets of help pages] |
| Worktrees | Supported since 12.5 Mac [snippet]; no 2026 worktree UI changes found; Tower 16 notes only a worktree relative-path bug fix. [doc] |
| AI | Tower 16 "AI Commits": stage, then "✨ Generate" in Commit Composing area; **requires local Claude Code or Codex CLI**; presets; AI settings tab. Tower 18 adds an **Agent Skill** so you can ask your agent "show me this in Tower" (agent → client hand-off in the reverse direction). [doc] |
| Verdict | Classic manual-workflow client; AI is a button on the commit box. |

### 1.6 Sublime Merge
Repo tabs (added after years of forum requests; users complain they cannot see all tab titles, ask to rename/tint same-name tabs). Can open worktrees (forum: supported since ~build 1075/1080), but no worktree management UI found; current changelog has no worktree items. Classic stage/commit/graph. No AI found. [3p forum; doc changelog page] Dates of forum posts not visible.

### 1.7 Sourcetree
No worktree support on Windows; 2023 community question unanswered by product; 2026 Windows releases (3.4.27–3.4.30, latest confirmed 2026-03-07) are bug fixes only. Effectively in maintenance. [doc release notes; 3p community]

### 1.8 SmartGit 26.1 (GA 2026-05-18; 26.2 preview Aug 2026)
Three windows (Standard, Log, + one more) — 26.1 makes them more distinguishable. Worktrees: branches attached to worktrees show state (clean/modified) in Branches and Graph, tooltip shows worktree path, shared-worktree refresh, optional "switch to worktree" dialog. New **Commit Overlap** column in graph. AI: commit messages, rewording, "Ask AI" across selected commits, via direct API calls with templates. [doc] SmartGit historically has a multi-repo "Repositories" view [memory, unverified].

### 1.9 Lazygit (v0.67.0, 2026-12-02)
TUI panels; Worktrees pane (filter by branch name 0.65), Recent Repos menu (typing filter 0.65; improved 0.66), safer worktree create/delete (0.63), branch diff opens files from the worktree where the branch is checked out (0.66.1), auto-forward branches checked out elsewhere (0.66). No AI. [3p releasebot aggregation of GitHub releases]

### 1.10 Zed git panel
Git panel docked left with staging checkboxes and commit box; **worktree picker in title bar next to the project picker**, searchable by worktree or branch name; new worktrees start in **detached HEAD** (deliberately, to avoid branch-in-use); multi-root projects create one linked worktree per repo; AI commit message via configured LLM. Nov 2026 preview: repository selector distinguishes same-directory-name repos. [doc] git docs; [snippet] release notes. User request (Apr 2026, #53807): status bar showed branch but not which worktree, impossible to tell windows apart; worktree picker shipped in Preview soon after. [3p/doc tracker] Crystl blog (2026-07-31): community reports branch-in-use errors and "finding which worktree holds which branch, especially when agents create worktrees with generated names". [3p, vendor of competing terminal]

### 1.11 VS Code (Source Control + Agents window), docs dated 2026-12-09
- Source Control: Repositories view lists **each linked worktree as its own repository entry**; auto-detects worktrees up to `git.detectWorktreesLimit` (default 50); "Open Worktree in New/Current Window". 1.108 added an experimental Worktrees node (`scm.repositories.explorer`). Branch picker in status bar. [doc]
- **Agents window** (separate, agent-first window): unit = **session**; sidebar grouped by workspace, **Inbox mode**, pinning, custom groups; per session Changes view with scopes **Branch / Uncommitted / Session / Last Turn**; Repository picker filters Changes in multi-repo sessions; Commit with generated message (skips pre-commit hooks); worktree cleanup command that commits non-ignored changes to branches and keeps branches. [doc]
- Verdict: VS Code kept the classic SCM view and built a **separate** agent-organized surface beside it.

### 1.12 JetBrains IDEs (2026.1–2026.3)
Git tool window gets a **Worktrees tab** (shown by default once >1 worktree exists); New Worktree can copy `.worktreeinclude` files and run a setup script, then **opens the worktree as a separate project**. Limits: single-repository projects only (docs conflict on wording), cannot check out same branch twice, cannot delete main/open worktree, gitignore `.idea/workspace.xml`. [doc help pages via snippets; 3p crystl]

### 1.13 Agent apps that include Git review (not Git clients, but where review now happens)
| App | Unit | Review / Git | Source |
|---|---|---|---|
| Codex app (Win+Mac) | **Projects → chats/threads**; each chat owns one worktree | Review pane: **uncommitted / all branch changes vs base / last turn**, staged/unstaged toggle, inline comments; "Hand off" moves a chat between Local and worktree; keeps 15 most recent managed worktrees, snapshots before delete | [doc] learn.chatgpt.com |
| Claude Code desktop (redesign 2026-04-14) | **Sessions** sidebar, filter/group by project; sessions auto-archive when PR merges/closes | Rebuilt diff viewer, line comments; complaint #52179/#32703: diff counter compares to origin base, no "uncommitted only / last commit / this session" scopes | [doc] blog; [doc] issue tracker |
| Cursor Agents Window | session/agent; worktrees only UI-native here | Forum: review panel bugs in worktree mode, multi-root changes no longer split by repo, staff "working on it" (2026-04-30) | [3p] forum |
| T3 Code | projects sidebar → threads; worktrees per thread | optional diff panel, per-turn filter | [3p] guides |
| Conductor (Mac), Superset, Emdash, Nimbalyst | workspace/task per worktree | built-in diff + PR | [3p], vendor-biased comparisons |

### 1.14 New review-first tools (2025–2026)
- **GitWarren** (GPL, Electron, Win/Mac/Linux, ©2026): home screen of registered repos (incl. remote/WSL); unit = **review** (two refs, PR-like: conversation/commits/files); finds the worktree where the branch is checked out and folds staged/unstaged/untracked in; MCP so agents reply to/resolve comments. [doc] README
- **WorktreeView** (Apache-2.0, 4 stars): read-only review of worktrees/branches per repo; agents join as reviewers via MCP. [doc] README
- **Worktrunk** (CLI), lazyworktree / tui-worktree (TUIs), WorktreeWise (paid GUI), Muster, AgentsRoom, gitto. [snippets, unverified]

---

## 2. Direct answers

### 2.1 Is the owner's hypothesis right?

**Mostly yes for dedicated Git clients; no for the field as a whole.**

Evidence for:
- GitHub Desktop, Tower, Fork, Sublime Merge, SmartGit, Sourcetree, Lazygit, Zed and JetBrains all still open to a **repo → (branch) → stage/commit + diff/graph** shape. Their 2026 AI additions are **buttons on the commit box** (GitHub Desktop Copilot, Tower ✨ Generate, SmartGit, Zed, Fork) or conflict helpers. [doc, sections 1.1–1.12]
- Worktrees were added as **one more selector inside the repo** (GitHub Desktop's third dropdown that only appears after the first worktree exists; JetBrains' tab; Zed's picker; Fork's sidebar section), not as a first-class navigation unit. [doc]
- GitKraken itself says Desktop is for "one repo, one agent" and moved multi-repo agent work to a separate product. [doc]
- GitHub Desktop's issue tracker shows the seams: same-basename worktrees indistinguishable, Recent forgets worktrees and holds 3 items, no multi-window, repo menu without branch names (open since 2019). [doc tracker]

Evidence against / counterexamples:
1. **GitKraken Kepler** — reorganized around **Task (issue) × many repos × agent**, Kanban with a "needs review" column. But: separate product, preview (v0.8), launches agents, and *hands back to GitKraken Desktop* for diff/commit/push. No user feedback published yet. [doc]
2. **GitKraken Desktop 12** — partially restructured: worktree cards with agent status, per-worktree WIP rows in the graph, permission approvals, external-agent detection. Still graph-centric and per-repo. Vendor-reported need: cleanup of orphaned worktrees. [doc]
3. **GitButler** — genuinely different unit (parallel/stacked branches in one checkout, assign-don't-stage), agent hooks/CLI/skill; review = reshaping commits. Users like it for monorepos where worktrees are expensive but note same-file races and no runtime isolation; GitButler itself added worktrees in 0.23, conceding isolation matters. [doc; 3p]
4. **VS Code Agents window / Codex app / Claude Code desktop** — organized around **sessions/chats**, with review scopes (uncommitted / branch / session / last turn) and Inbox triage. These are agent hosts, not Git clients — and that is where review has migrated. Complaints there are about *missing Git-client basics*: Claude desktop lacks "uncommitted only / last commit" diff scopes; Cursor's agents window lost per-repo change splitting in multi-repo. [doc; 3p]
5. **Review-first tools** (GitWarren, WorktreeView) organize around a **review** (ref pair) and resolve the worktree automatically. Small, new, no adoption evidence. [doc README]

Net: the hypothesis is right about the incumbents' *structure*, but the gap is already being filled from two sides — agent hosts adding review panes, and GitKraken/GitButler restructuring. The open niche is a **non-launching, multi-repo, worktree-first viewer**; nobody verified here does exactly that on Windows. (GitWarren is closest in spirit but is review-centric rather than navigation-centric.)

### 2.2 Navigation patterns repo → branch/worktree, and their failure modes

| Pattern | Who | Strengths | Known failure modes at scale |
|---|---|---|---|
| **Chained dropdowns** (Repo ▾ · Worktree ▾ · Branch ▾) | GitHub Desktop 3.6 | Calm, minimal; clearly separates "open other checkout" from "switch branch" | 4 clicks to another repo's worktree; worktree menu hidden until one exists; basename-only labels collide (agent-made names); Recent = 3 items, forgets worktree; single window. [doc #22375 #22376 #22427 #8158] |
| **Combined picker** (one "repo · branch" or worktree-or-branch search) | Zed worktree picker (search by worktree *or* branch name); our current design | One search box finds everything | Branch-in-use errors; "which worktree holds which branch" confusion with generated names; detached-HEAD worktrees have no branch label to search. [doc; 3p crystl] |
| **Repo tabs (+ grouped worktree tabs / vertical tabs)** | GitKraken (grouped worktree tabs 12.4.1), Fork (vertical tabs 2.22, disambiguated tabs 2.12/2.18), Sublime Merge | Fast switching among a working set; worktree = tab is explicit | Tabs don't scale past a working set; titles truncated / same-name repos need path disambiguation (Fork added it, Sublime users still ask); no discovery of what changed in non-open repos. [doc; 3p] |
| **Per-repo sidebar tree** (branches, worktrees, stashes sections) | Fork, GitKraken List view, SmartGit, JetBrains Worktrees tab | Everything about one repo visible; icons for "checked out elsewhere" (Fork 2.17) | Per-repo only; long lists (Fork had to move worktrees above Pinned; GitKraken added search/sort/filter); Google's Antigravity forum: "Extremely long list of worktree/branches makes it impossible to select" [snippet, 3p]. |
| **Each worktree = its own repo row** | VS Code Repositories view; Codex/T3 (worktree per chat) | Simple model | Auto-detect capped at 50 by default (VS Code); list explodes with 90+ worktrees; relationship to parent repo is lost unless grouped. [doc] |
| **Card list with status + filters** | GitKraken Agents view | Attention-sorting (needs input, has changes, has PR); folder shown under branch; detached shows SHA | Per-repo scope (apparently); dependent on agent status plugins (Cursor CLI reports none). [doc] |
| **Session / Inbox list** | VS Code Agents window (Inbox, pins, groups), Claude desktop (auto-archive on PR merge), Codex | Activity-first; self-cleaning | Tied to sessions the host started; can't see work from other tools; multi-repo sessions awkward (Cursor forum; Nimbalyst critique [3p, biased]). [doc; 3p] |
| **Task board (Kanban)** | Kepler | Cross-repo; status columns incl. "needs review" | Requires issue/task setup — "its own workflow"; preview only. [doc] |
| **Repository manager / folder scan** | Fork Repository Manager, Tower Search Local Hard Drive / batch add, GitKraken local workspace "Sync with local directory" | Bulk discovery | Manual rescans; no "what changed anywhere" view in any of them. [doc; snippet] |

Disambiguation techniques that exist in shipped products: folder name shown under branch (GitKraken 12.6.1); first differing path component in tab titles (Fork 2.12); full path on hover (GitKraken, SmartGit tooltip); search by branch *and* folder (Zed, GitKraken, lazygit); SHA shown for detached HEAD (GitKraken); worktree icon on branches checked out elsewhere (Fork). No product verified here handles 150+ repos × 90+ worktrees in one view; I found no scale benchmarks.

### 2.3 Conventions that still serve agent-era developers (keep easy to find)

Evidence that these survive even in agent-first products:
- **Diff scopes: uncommitted vs last commit vs whole branch vs last turn/session** — Codex review pane, VS Code Agents Changes view, and the top Claude-desktop complaint (#52179/#32703) all centre on this. Strongest signal in this research. [doc]
- **Commit (with generated message) and push / open PR** — kept in every agent host (VS Code Agents window Commit/Create PR; Codex; GitKraken cards offer push/PR). AI commit via the user's local CLI is now shipped by Tower 16 and Fork 2.14 — validates our approach. [doc]
- **Fetch/pull/push + ahead/behind** — GitKraken cards show ahead/behind per worktree. [doc]
- **Branch switch** — still needed, but must respect "branch already used by worktree" (Codex documents the exact git error; Zed defaults detached; Fork turns branch checkout into opening the worktree). [doc]
- **History/graph** — retained everywhere; GitKraken uses it to place per-worktree WIP. SmartGit's Commit Overlap hints at graph value for spotting conflicting parallel work. [doc]
- **Discard / undo** — GitButler's oplog/undo pitched as the safety net for agent reorganizations. [doc]
- **Worktree cleanup with branch retention** — VS Code, Codex (15 most recent, snapshot before delete), GitKraken ("remove worktree and delete branch"), Fork ("Select Stale Local Branches"). Every vendor added it in 2026. [doc]
- **Open in new window / hand off** — GitHub Desktop #22427, Tower 18 agent skill (agent → client), Kepler → Desktop, GitKraken eye icon to focus an external agent window. [doc]
- **Stash** — no 2026 agent-era evidence found either way. [no evidence]
- **Line-anchored comments that go back to the agent** — Codex, Claude desktop, GitWarren/WorktreeView via MCP. Note: our "no in-app model calls" rule doesn't preclude it if comments are handed off, but it is an MCP/integration question. [doc]

---

## 3. Biggest uncertainties
- Exact current Kepler launch/GA status and any user reception (only vendor posts found).
- Whether GitKraken's Agents view spans all open repos or only the current one (docs imply per repo).
- GitButler GPUI "multi-project layout" details (not published).
- Reddit/HN user sentiment: searches returned vendor content, not community threads; user-voice evidence here comes mainly from GitHub Desktop, Claude Code, Zed and Cursor trackers/forums.
- Sublime Merge, SmartGit repositories view, Tower worktree UI: details partly [memory] or snippets.
- No source gives performance or UX data for 150+ repos / 90+ worktrees.

---

## 4. Sources (fetched unless marked [snippet])
- GitHub Desktop 3.6 changelog, 2026-06-26: https://github.blog/changelog/2026-06-26-github-desktop-3-6-worktrees-and-deeper-copilot-integration/ (served from blog.github.com)
- GitHub Desktop worktree docs: https://docs.github.com/en/desktop/making-changes-in-a-branch/managing-worktrees-in-github-desktop
- GitHub Desktop issues: https://github.com/desktop/desktop/issues?q=is%3Aissue+worktree ; #22375 https://github.com/desktop/desktop/issues/22375 ; #22376 https://github.com/desktop/desktop/issues/22376 ; #22427 https://github.com/desktop/desktop/issues/22427 ; #8158 https://github.com/desktop/desktop/issues/8158 ; #22604 https://github.com/desktop/desktop/issues/22604
- GitKraken release notes: https://help.gitkraken.com/release-notes/current/
- GitKraken 12.4 blog, 2026-08-05: https://www.gitkraken.com/blog/gitkraken-desktop-12-4-see-every-agent-approve-every-change
- GitKraken Agents docs: https://help.gitkraken.com/gitkraken-desktop/agents/ ; Worktrees docs: https://help.gitkraken.com/gitkraken-desktop/worktrees/
- GitKraken blog 2026-04-16: https://www.gitkraken.com/blog/youre-running-agents-your-tooling-is-still-catching-up
- GitKraken blog 2026-07-28: https://gitkraken.com/blog/gitkraken-desktop-go-deep-on-one-repo-with-an-agent-riding-along
- Kepler: https://www.gitkraken.com/kepler ; preview blog 2026-07-31: https://www.gitkraken.com/blog/kepler-is-in-public-preview-one-task-every-repo-every-agent ; 2026-07-27: https://www.gitkraken.com/blog/why-we-built-kepler-one-engineers-frustration-with-fifteen-open-terminals
- GitKraken Workspaces [snippet]: https://help.gitkraken.com/gitkraken-client/workspaces/
- GitButler: https://docs.gitbutler.com/ai-agents/parallel-agents ; https://docs.gitbutler.com/ai-agents/review-agent-work ; https://blog.gitbutler.com/agents-tab ; https://blog.gitbutler.com/gitbutler-0-22 ; https://blog.gitbutler.com/gitbutler-0-23 ; blog index https://blog.gitbutler.com
- Trigger.dev, 2026-04-16 [3p]: https://trigger.dev/blog/parallel-agents-gitbutler
- Fork Windows release notes: https://fork.dev/releasenoteswin ; Mac aggregation [3p]: https://releasebot.io/updates/git-fork
- Tower: https://www.git-tower.com/release-notes ; https://www.git-tower.com/blog/tower-mac-16 ; add-repo help [snippet]: https://www.git-tower.com/help/mac/manage-repositories/add-existing-repository
- SmartGit 26.1: https://www.smartgit.dev/whats-new/26_1/ ; release post [snippet]: https://blog.syntevo.com/smartgit/2026/05/18/smartgit-26-1-released.html
- Lazygit releases [3p aggregator]: https://releasebot.io/updates/jesseduffield/lazygit
- Sublime Merge [3p forum, snippets]: https://forum.sublimetext.com/t/sublime-merge-tabs-please/38995 ; https://forum.sublimetext.com/t/sublime-merge-cannot-open-git-worktree/39096 ; changelog [snippet] https://www.sublimemerge.com/download
- Sourcetree [snippets]: https://product-downloads.atlassian.com/software/sourcetree/windows/ga/ReleaseNotes_3.4.30.html ; https://community.atlassian.com/t5/Sourcetree-questions/No-support-for-git-worktrees-in-Sourcetree-for-Windows/qaq-p/2230769
- Zed: https://zed.dev/docs/git ; discussion #53807: https://github.com/zed-industries/zed/discussions/53807
- Crystl blog 2026-07-31 [3p]: https://crystl.dev/blog/git-worktrees-in-your-editor/
- VS Code (pages dated 2026-12-09): https://code.visualstudio.com/docs/agents/run/worktrees ; https://code.visualstudio.com/docs/agents/agents-window ; https://code.visualstudio.com/docs/sourcecontrol/branches-worktrees ; https://code.visualstudio.com/docs/sourcecontrol/overview ; 1.108: https://code.visualstudio.com/updates/v1_108
- JetBrains [snippet]: https://www.jetbrains.com/help/idea/use-git-worktrees.html
- Codex app: https://learn.chatgpt.com/docs/environments/git-worktrees ; Codex app docs [snippet]: https://developers.openai.com/codex/app/features
- Claude Code desktop redesign 2026-04-14: https://claude.com/blog/claude-code-desktop-redesign ; issue #52179: https://github.com/anthropics/claude-code/issues/52179 ; Nimbalyst critique [3p, competitor]: https://dev.to/stravukarl/claude-code-desktop-after-the-redesign-what-anthropic-shipped-and-what-power-users-still-miss-150h
- Cursor forum [3p]: https://forum.cursor.com/t/multi-root-support-in-agents-window/158957/10 ; worktrees docs [snippet]: https://cursor.com/docs/configuration/worktrees
- T3 Code [3p snippets]: https://www.mintlify.com/pingdotgg/t3code/guides/git-workflow
- GitWarren README: https://raw.githubusercontent.com/klarluft/gitwarren-app/main/README.md
- WorktreeView: https://github.com/peteretelej/WorktreeView
- Long worktree list complaint [snippet]: https://discuss.ai.google.dev/t/extremely-long-list-of-worktree-branches-makes-it-impossible-to-select-when-starting-new-chat/198329
- Emdash / Superset / Conductor [snippets, vendor-biased]: https://raw.githubusercontent.com/generalaction/emdash/HEAD/README.md ; https://raw.githubusercontent.com/superset-sh/superset/main/README.md ; https://www.conductor.build/workflows/run-parallel-claude-codes
