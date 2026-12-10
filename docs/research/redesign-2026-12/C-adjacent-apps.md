# C. Adjacent apps for parallel agent work, attention/triage patterns, and AI-code review

Research date: 2026-12-10. Labels: **[doc]** vendor docs, changelog, README, PR or official blog. **[3p]** third-party article, review or aggregator. **[unverified]** a claim I could not confirm against a primary source. **[memory, unverified]** from prior knowledge and not re-checked.

Method: web search plus page fetches. I saw no screenshots directly; where layouts are described, the description comes from page text or image alt text, as noted. Several vendor pages (Conductor docs and changelog entries) give only titles or one-line bullets; I list what the text says and do not infer more.

---

## Part 1. Parallel-agent workspaces and worktree managers

### Summary table

| App (status, late 2026) | Primary unit | How the list is organized | Row signals | Review entry | "Needs you" signal | Finish/cleanup |
|---|---|---|---|---|---|---|
| Conductor (Mac) | Workspace = worktree + branch | Status groups (backlog / in progress / in review / done), optional group-by-repo, user "sections" | PR title as label, GitHub status (merged, failing CI, conflicts), needs-permission, unread | Diff viewer per workspace; files "mark viewed", reset on change | Unread workspaces; click again jumps to oldest unread chat | Archive workspace |
| Claude Code Desktop | Session (optional worktree) | One sidebar across repos; filter by status/project/env; group by project | `+N -N` change counts in a Changes card; PR + CI status | Click line counts → diff; batched line comments | OS notification when a session finishes and you aren't viewing it | Auto-archive on PR merge/close; worktree removed ~30 days later |
| Codex app | Thread inside a project | Pinned / Projects / Recents; project-grouped or chronological | (not documented) | Review pane: staged/unstaged, vs main, "Last turn changes" | (not documented in fetched pages) | Archive thread deletes managed worktree; keeps 15 most recent; snapshot before delete |
| Cursor 3 Agents Window | Agent chat | Sidebar of all sessions across repos, grouped by repo (git remote) | (not documented) | (not documented) | — | — |
| T3 Code Sidebar v2 (beta) | Thread | **Flat list across projects**, active cards on top, dimmed "Settled" tail; project filter chips | Left-edge strip: approval / working / failed / ready; project name, age, title | Diff side panel, filter by turn | Approval-blocked threads never auto-settle | Auto-settle after N idle days (default 3) or PR merged/closed; snooze |
| Paradev (was Superset) | Workspace = worktree | All sessions in one list grouped by project | Working indicator, needs-you flag | Diff viewer, line comments → agent, PR checks | Chime on finish, dock badge on needs-attention | Workspace persists until deleted |
| cmux (Mac terminal) | Workspace tab | Vertical tabs | Branch, PR status/number, cwd, ports, **latest notification text** | n/a (terminal) | Blue ring on pane, lit tab, notification panel, jump-to-latest-unread | — |
| GitKraken Desktop 12 | **Worktree card** (observes external agents) | Agent Sessions panel in left panel; sort/filter by status or branch; search | Branch, uncommitted changes, ahead/behind, PRs, agent status (Running / Needs response / error), pending permission | Standard GitKraken diff | Agents toggle shows highest-priority status per repo | "Remove worktree and delete branch" |
| GitKraken Kepler | Task (multi-repo) | Agent View, kanban by state, dense list | Live status | Diff beside the Task | (mobile answering) | PR |
| Vibe Kanban (sunsetting) | Issue → workspace | Kanban: To Do / In Progress / In Review / Done | Card column | Click card in In Review → Diff icon; batched comments | Auto-move to In Review | PR then merge |
| Nimbalyst (Crystal successor) | Session card | Kanban board with phases and tags | Phase, tags | File list in card sidebar → inline diff | iOS push / desktop | (not documented) |
| Emdash (Win/Mac/Linux) | Task in worktree | (not documented) | Lifecycle-hook status | Diff review, CI, merge | Notifications via hooks | PR/merge |
| Worktrunk (CLI) | Worktree by branch | `wt list` table | Dirty, ahead/behind, lines vs default, CI, integrated/safe-to-delete | n/a | n/a | `wt merge`, `wt remove` |
| Sculptor (Imbue) | Agent per worktree | "Every active agent visible from one surface" | (not documented) | Per-workspace diff | — | Agents push to a local remote; you fetch/checkout |
| Claude Squad | Session = tmux + worktree | TUI list | (not verified) | In-TUI diff [memory, unverified] | — | — |
| Terragon | Cloud task | — | — | — | — | **Shut down; open-sourced 2026-01-16** |
| Graphite | PR | Inbox sections | Review state, CI | PR page | "Needs your review" section | Merge queue |

### Conductor (conductor.build)
- Unit: each workspace is "a separate, git-backed copy of a project for one stream of work" with its own branch. The branch is the primary identifier and the directory gets a secondary city-style name (e.g. `warsaw-v2`). The agent renames the branch to match the task on the first chat. [doc] https://www.conductor.build/docs/concepts/workspaces-and-branches (fetched 2026-12-10)
- Lifecycle per docs home: workspace → review diff → PR → merge → archive. [doc] https://www.conductor.build/docs/
- Sidebar history from the changelog (titles and short bullets only) [doc] https://www.conductor.build/changelog :
  - 0.25.11 (2025-12-13): "mark workspaces as unread".
  - 0.29.1 (2026-01-08): mark files as viewed; **a viewed file returns to "Ready for review" if it changes afterwards.**
  - 0.35.0 (2026-02-11): "Workspaces are now organized by status: backlog, in progress, in review, and done", labeled by PR title when available.
  - 0.35.2 (2026-02-12): "You can now group workspaces by repository!" One day after status grouping, which suggests users wanted repo grouping back. That reading is my inference, not stated.
  - 0.44.0 (2026-03-24): "new, simplified sidebar" showing GitHub status (merged, failing CI, conflicts) and needs-permission. Hover shows metadata and next actions; clicking an already-selected workspace jumps to its oldest unread chat.
  - 0.85.0 (2026-09-09): user-defined sidebar "sections".
- Diff viewer: a file list, unified option, filter by commit to review one commit at a time, line comments sent to the agent, and GitHub review comments shown in app. [doc] https://www.conductor.build/docs/reference/diff-viewer
- Opens to: not documented.
- Platform: Mac. [3p] https://www.morphllm.com/conductor-ai-coding

### Claude Code Desktop (redesign 2026-04-14)
- "A single sidebar lists all active and recent sessions… filter by status, project, or environment, or group them by project." "Sessions archive automatically when their pull request merges or closes." Rationale: "many things in flight, and you in the orchestrator seat." [doc] https://claude.com/blog/claude-code-desktop-redesign
- Docs: the diff opens by clicking the `+12 -1` line counts in the Changes card (Cmd+Shift+D). Line comments are batched and submitted together (Ctrl+Enter), and Claude answers with a new diff. PR + CI status sits in the Changes card. Auto-archive after PR merge/close is a setting. An OS notification fires "when a Code session finishes a task and you aren't currently viewing that session." Worktrees under `.claude/worktrees/` are removed ~30 days after archive. [doc] https://code.claude.com/docs/en/desktop
- The diff is unified-only. [3p] The New Stack via search snippet (2026-04).
- Critique from a competing vendor's CEO: still "mostly browsing, not searching"; wants a board view of blocked vs finished agents. [3p, vendor-motivated] https://dev.to/stravukarl/claude-code-desktop-after-the-redesign-what-anthropic-shipped-and-what-power-users-still-miss-150h (2026-07)

### Codex app (OpenAI)
- Sidebar: Pinned / Projects / Recents (docs mockup). Threads are grouped under projects, with a filter to switch to Chronological. [doc] https://learn.chatgpt.com/docs/features ; [doc via search snippet] https://developers.openai.com/codex/app/troubleshooting
- Review pane: staged vs unstaged, branch vs main, and **"Last turn changes"** for only the agent's last turn. [doc via search snippet] https://developers.openai.com/codex/app/features.md
- Worktrees: Local (foreground) vs Worktree (background, detached HEAD). "Hand off" moves a chat and its code between them. Keeps 15 most recent managed worktrees; archiving a chat deletes its worktree after a snapshot, and reopening offers restore. [doc] https://learn.chatgpt.com/docs/environments/git-worktrees
- Complaint: worktree threads did not group under their project and appeared only in the chronological view. [3p] https://community.openai.com/t/codex-app-does-not-display-worktree-threads/1373261
- Complaint: reviewing changes across multiple repos/worktrees per project. [3p, title only] https://community.openai.com/t/reviewing-changes-from-multiple-git-repos-worktrees-per-project/1384405

### Cursor 3 Agents Window (2026-04-02)
- "run many agents in parallel across repos and environments: locally, in worktrees, in the cloud, and on remote SSH." [doc] https://cursor.com/changelog/3-0
- The sidebar groups chats by repository (git remote), so worktrees and clones of the same repo merge into one section; per-worktree grouping was "being worked on". [3p forum via search] https://forum.cursor.com/t/worktrees-in-agents-window/158956
- User complaint "Lost in new UIs" (2026-04-28): two windows and a confusing switch between them; the Agents window's left nav lists all projects, which felt cluttered, and there was no single-project toggle. [3p] https://forum.cursor.com/t/lost-in-new-uis/159278

### T3 Code Sidebar v2 (beta, nightly, July 2026)
This is the most directly relevant data point: it moved **from a project tree to a flat inbox**.
- PR description (#4068, closed 2026-07-30; the sidebar landed via #4026): "flat list across projects", active threads as cards, dimmed "Settled" tail. **Static creation order, newest first; activity does not reorder rows**, and only settling moves them. A left-edge strip shows approval / working (pulsing) / failed / ready. Approval-blocked and live threads never auto-settle. Auto-settle after N inactive days (default 3) or PR merged/closed. Settling the active thread moves to the next active card. Filter chips: All / per project. Worktree cleanup is offered only for clean, non-ahead worktrees and is re-checked at click time. [doc] https://github.com/pingdotgg/t3code/pull/4068
- Rationale (reviewer's paraphrase): the project tree became "a long, permanently-expanded tree" with a few projects plus old threads; an inbox that surfaces active work and settles finished work fits agentic batches. [3p, AI-maintained aggregator] https://openclawdatabase.com/news/videos/2026-07-27-t3-code-sidebar-v2/
- Earlier layout: project list → thread list → chat. The diff panel is unified and filterable by conversation turn. [3p] https://www.mintlify.com/pingdotgg/t3code/guides/web-interface

### Paradev (formerly Superset)
- Renamed 2026-10-26; the CLI is still `superset`. [3p] https://thebridge.jp/2026/10/paradev-superset-yc-parallel-coding-agents-seed-funding ; README confirms "previously named Superset" [doc] https://raw.githubusercontent.com/superset-sh/superset/main/README.md
- README: "Every task gets its own worktree, branch, and terminal." The sidebar lists all sessions grouped by project, with working indicators and flags for workspaces that need you. Status depends on the agent: Claude Code reports finished and waiting for input, while some agents report only completion. Chime on finish, dock badge on attention. The diff viewer has line comments → agent, then commit/push/PR and checks. macOS only; Linux AppImage experimental; no Windows. [doc] same README.
- Show HN praise: base-vs-target comparison including committed changes. [3p] https://hn.svelte.dev/item/46368739

### cmux
- Built because Claude Code's notification was always generic ("Claude is waiting for your input") and tab titles were unreadable with many tabs. The vertical tab row shows branch, PR status/number, cwd, ports and **latest notification text**. Blue ring on panes needing input, a notification panel, and Cmd+Shift+U jumps to the most recent unread. [doc] https://raw.githubusercontent.com/manaflow-ai/cmux/main/README.md

### GitKraken Desktop 12: an observer, the closest analogue to this product
Official release notes [doc] https://help.gitkraken.com/release-notes/current/ :
- 12.0.0 (2026-04-14): Agent Sessions View. **Each worktree is a card** showing branch, uncommitted changes, ahead/behind, and PRs. With Claude Code it shows working / waiting for input / errors, driven by installed hooks. Supports Claude Code, Codex CLI, OpenCode, Copilot CLI, Gemini CLI.
- 12.1.0: "Running" status; fixed "Needs response" disappearing. 12.1.2: sort/filter worktree list by status or branch. 12.3.0: text search by branch or directory, and agent status shown on commit-graph WIP rows for other worktrees.
- 12.3.1 (2026-07-21): **"bring external agent window to foreground"** from the status (eye icon), with a fallback toast to relaunch in GitKraken's terminal. The Agents toggle shows the highest-priority status across the repo's sessions.
- 12.4.0: pending Claude Code permission requests with allow/deny. Note: answering permission prompts conflicts with this project's hands-off rule.
- 12.6.1 (2026-10-20): cards show folder name when it differs from branch. This is a direct answer to "pick the right checkout among similar names."

### GitKraken Kepler (ADE, preview mid-2026)
- Unit: **Task**, possibly multi-repo, with one worktree per agent. Views: Agent View, kanban by state, dense list. Hero alt text: "tasks in progress by status, and 1 'in development' task selected highlighting the diff". [doc] https://gitkraken.com/kepler
- Launch timing conflicts (June 15 vs July 2026). [3p] search snippets.

### Vibe Kanban (BloopAI)
- README: "Vibe Kanban is sunsetting" (undated in README). [doc] https://raw.githubusercontent.com/BloopAI/vibe-kanban/main/README.md
- Review flow: a finished task auto-moves to In Review; click card → Diff icon; line comments are collected into one review and sent as **one message**; the task moves back to In Progress. [doc] https://vibekanban.com/docs/core-features/reviewing-code-changes
- Implication: a board as the primary organizing model did not sustain this product. Sunsetting can have many causes, so this is weak evidence.

### Nimbalyst (successor to Crystal; Crystal discontinued Feb 2026)
- "Every session is a card on a kanban board" with phases and tags; optional worktree per session; the card sidebar lists changed files with inline diff; iOS review. [doc] https://www.nimbalyst.com/parallel-claude-code-sessions/ ; Crystal discontinued [3p] https://nimbalyst.com/crystal

### Emdash
- Win/Mac/Linux; worktree per agent; issues from Linear/GitHub/Jira; diff review, CI checks, merge; status via agent lifecycle hooks. Sidebar layout not documented. [doc] https://github.com/generalaction/emdash

### Worktrunk (CLI)
- `wt list` columns: branch, status symbols, uncommitted ±, ahead/behind default, lines a merge would add/delete, optional LLM summary, remote ⇅, CI, path, age, message. Symbols include `_` safe to delete, `⊂` integrated, `✗` merge would conflict, `⊟` prunable, `⊞` locked. [doc] https://worktrunk.dev/list/
- This is a good reference for a dense row vocabulary and for "safe to clean" states that feed Free up space.

### Sculptor (Imbue)
- "every active agent visible from one surface"; each agent has its own worktree, branch, terminal and diff. Agents push to a local git remote, and you `git fetch`/`checkout` from your normal repo; Sculptor "doesn't touch your editor". Still a research preview. [doc] https://imbue.com/product/sculptor ; https://imbue.com/blog/sculptor (2026-04-29 per search snippet)

### Claude Squad, Terragon, Async
- Claude Squad: TUI, tmux + worktree per session; a fork (Loom) diverged April 2026. [3p] search snippets. I could not fetch layout details.
- Terragon: open-source snapshot "at the time of shutdown", 2026-01-16. [doc] https://raw.githubusercontent.com/terragon-labs/terragon-oss/main/README.md
- "Async": I could not identify an authoritative product; results conflicted (an open-source "Async IDE"). [unverified]

### GitHub Agent HQ / mission control and Graphite
- GitHub mission control: a sessions list ("Pick up where you left off", View all); completed session → jump to PR; sessions can be archived but not deleted. [doc] https://docs.github.com/en/copilot/how-tos/copilot-on-github/use-copilot-agents/manage-and-track-agents
- GitHub PR dashboard GA (2026-07-09): an **Inbox** with sections for review requests waiting on you, PRs that need fixes (failing CI, new comments), and PRs ready to merge. Sections can be reordered or hidden; j/k keyboard navigation; agent-authored PRs are included in the author filter. [doc] https://blog.github.com/changelog/2026-07-09-new-pull-requests-dashboard-is-now-generally-available/
- Graphite PR inbox ("like an email client"): six default sections (Needs your review, Approved, Returned to you, Merging and recently merged, Drafts, Waiting for review). Sections are customizable, reorderable and shareable; inbox limited to default repos (3 on free, 30 paid). [doc] https://graphite.com/docs/use-pr-inbox . Cursor acquired Graphite Dec 2025. [3p] search snippet.

### User feedback themes (Part 1)
- **The bottleneck is the human, then review.** "My four agents finished in 25 minutes. Reviewing and merging their work took me three hours." [3p] https://pub.towardsai.net/i-ran-4-claude-code-agents-in-parallel-the-bottleneck-was-me-f596bc7f393e . Ask HN: most run 2–3 sessions, "worktrees can pile up", and reviewing parallel output is most of the effort. [3p mirror] https://hn.nuxt.dev/item/47573483
- **Attention signals must say *which* session and *why*.** This was cmux's founding complaint. [doc]
- **Project-grouped trees bloat.** T3 Code replaced its tree [doc/3p above], and Cursor users found an all-projects nav cluttered [3p].
- **Grouping is contested.** Conductor shipped status grouping, then repo grouping a day later, then custom sections [doc]. Codex and Claude both offer project-grouped or chronological views [doc]. No vendor settled on a single answer; all ship a toggle.
- **Boards are a minority choice.** Vibe Kanban (sunsetting), Nimbalyst and Kepler use boards. Conductor's "status" grouping is a board rendered as a list.
- Osmani (2026-04-07): an "ambient anxiety tax" from unchecked threads; "comprehension debt"; aim for roughly 3–4 threads; judgment calls "can't be batched like email." [3p, credible engineer blog] https://addyosmani.com/blog/cognitive-parallel-agents/

### Which ideas transfer to a client that does not launch agents
Transferable, because they derive from git state, files or hooks:
- worktree card anatomy (GitKraken);
- PR/CI status;
- auto-settle on merge or idle (T3, Claude);
- viewed-file reset on change (Conductor, GitHub);
- turn or commit filters (Codex "Last turn", Conductor commit filter, T3 per-turn);
- "bring agent window to foreground" (GitKraken 12.3.1), the exact analogue of "return to the right agent";
- folder-name-when-it-differs-from-branch (GitKraken 12.6.1);
- safe-to-delete states (Worktrunk);
- jump-to-oldest-unread (Conductor).

Not transferable, or in conflict with this project's rules: answering permission prompts, starting sessions, and chat/terminal. Live "working / needs input" status requires hooks or reading session metadata; GitKraken installs hooks, which may count as writing config without opt-in.

---

## Part 2. Attention and triage patterns outside coding agents

- **Linear Inbox**: all notifications land there; J/K or arrow navigation; snooze. A **Priority tab** (2026-09-03) separates what "needs your attention" from what can wait, because the inbox "previously treated them all equally"; Linear auto-selects what goes in it. [doc] https://linear.app/changelog/2026-09-03-priority-inbox ; https://linear.app/docs/inbox . **Triage** is a separate team intake queue with single-key actions: Accept (1), Decline (2), Duplicate (3), Snooze (H). [doc] https://linear.app/docs/triage
- **GitHub Files changed / Viewed**: marking a file Viewed collapses it; a header progress bar counts viewed files; if a file changes after viewing, the mark is removed and a "Changed since last view" badge appears. [doc] https://github.blog/news-insights/product-news/mark-files-as-viewed/ ; https://docs.github.com/pull-requests/collaborating-with-pull-requests/reviewing-changes-in-pull-requests/reviewing-proposed-changes-in-a-pull-request . Bitbucket uses the same reset-on-new-commit rule, with reported refresh bugs. [doc/3p] https://jira.atlassian.com/browse/BCLOUD-23683
- **GitHub notifications inbox**: triage via done/save/filters. [doc] https://docs.github.com/en/subscriptions-and-notifications/how-tos/viewing-and-triaging-notifications (not fetched in detail)
- **Superhuman Split Inbox**: rule-based tabs (sender/subject/label queries); counts show total, not unread; hide empty splits; drag to reorder. [doc] https://help.superhuman.com/article/441-splits
- **Slack Activity 2.0** (design write-up, © 2026): separates *recall* (find something half-remembered) from *triage* (process what you missed). The 1.0 version did recall but not triage; users "couldn't tell what was urgent", kept switching surfaces and felt overwhelmed. Research found four overlapping behaviors (Keep, Move, Read = zero unreads, Skim) that are not fixed personas; the same person changes mode with load. Principle: simple by default, capable for power users. 80% engagement after launch. [doc, vendor design blog] https://slack.design/articles/no-small-task-evolving-the-way-millions-catch-up-in-slack/ . Activity has an Unreads filter, swipe to clear, a "Cleared items" view, and bulk mark-read. [doc] https://slack.com/help/articles/46751260742035
- **Things "Today" / Todoist Today / Raycast**: open-to-a-curated-today-list and keyboard-first launcher patterns. [memory, unverified; not researched this session]
- **Hidden navigation (NN/g)**: across 179 users and 6 sites (2015–16), hidden navigation was used less and was harder to find, and the effect was worse on desktop than mobile. On a desktop site with a hamburger only, 17% used navigation vs 42% average. "On the desktop we witnessed many sessions where people did not even see the menu icon." [doc] https://www.nngroup.com/articles/find-navigation-desktop-not-hamburger/ (2016-07-24); https://www.nngroup.com/articles/hamburger-menus/ . This bears directly on a collapsed icon rail and a dropdown-only `repo · branch` picker: first-time users underuse hidden navigation.
- **Trees at scale**: design-system guidance says to use trees for multi-level data, load children lazily, add search for large sets, persist expand state, and "avoid using trees as the primary navigation." [doc] https://www.carbondesignsystem.com/components/tree-view/usage ; https://patternfly.org/components/tree-view/design-guidelines ; https://develop.kde.org/hig/components/editing/tree . Wikipedia notes deep or large trees become "visually disorderly". [3p] No NN/g tree-scaling study found.
- **Master–detail with next/previous**: Oracle Alta and KDE HIG recommend Previous/Next (or gestures) on the detail view to avoid round-trips to the list. [doc] https://www.oracle.com/webfolder/ux/mobile/pattern/masterdetail.html ; https://develop.kde.org/hig/patterns-navigation/master . In shipped products: GitHub and Linear use j/k; T3 moves to the next active card on settle; Conductor jumps to the oldest unread.
- **Resumption after interruption** (relevant to "continue a review after the agent commits"): HCI work on resumption lag (Altmann & Trafton's memory-for-goals model; Iqbal & Horvitz on disruption and recovery) shows that explicit cues about where you left off speed resumption. [memory, unverified]

---

## Part 3. Reviewing AI-generated changes

### Evidence that review is the bottleneck
- LeadDev AI Code Review Report (survey of 377, Sept–Oct 2026, sponsored by CodeRabbit). 45% name review as the biggest delivery bottleneck; 70% don't fully understand the AI code they approve; 50% report PRs per dev up ≥25%; 67% say PRs got larger; only 18% say reviewers regularly have enough context for blast radius; **68% say reviewers don't consistently know which changes need deeper scrutiny**; 47% let the same agent review its own code. [3p reporting a vendor-sponsored survey] https://sdtimes.com/coderabbit-survey-finds-most-engineers-dont-fully-understand-the-ai-generated-code-they-approve/ (2026-11-24)
- Faros AI 2025: high-AI-adoption teams merge 98% more PRs, review time +91%, PR size +154% (correlational, 10k devs). A 2026 follow-up reportedly found median review time +441%. [doc for 2025] https://www.faros.ai/blog/ai-productivity-paradox-report-2025 ; 2026 figure [unverified]
- arXiv 2605.02273 (EASE 2026, submitted 2026-05-04): most AI-generated PRs get no review; when reviewed, AI agents dominate; humans mostly guide agents rather than assess code. [doc] https://arxiv.org/abs/2605.02273
- arXiv 2601.20106 (MSR '26): agent PRs are rarely modified by reviewers; peripheral developers more often merge without CI passing. [doc] https://arxiv.org/abs/2601.20106
- File order affects review: in 219k PRs, earlier files drew more comments; in an experiment, one defect type was missed far more often when its file came last (64% lower odds). [doc, ESEC/FSE 2022] https://arxiv.org/pdf/2208.04259 . The effect size is debated. [3p] https://shape-of-code.com/2022/08/14/impact-of-number-of-files-on-number-of-review-comments/

### Patterns shipping for agent output
- **Per-turn / last-turn diff**: Codex "Last turn changes" [doc]; T3 Code turn filter [3p]; Reviu and turnguard snapshot per turn [3p] https://code.visualstudio.com/learn/foundations/reviewing-and-controlling-agent-changes . Open question flagged by Reviu: when a later turn edits a file already reviewed, does status reset? GitHub and Conductor answer yes (reset on change). [doc]
- **Review by commit vs whole change**: Conductor filters by commit; Paradev compares base vs target including committed changes. [doc]
- **Batched inline comments → one prompt**: Claude Code Desktop, Vibe Kanban, Paradev, Conductor. [doc] This is the universal convergence. For a hands-off app, the equivalent is to compose the batch and copy it, or hand it off to the agent's own app.
- **Guided review order / walkthrough**: Claude Code `/code-review` findings card with "Walk through in changes". [doc] https://code.claude.com/docs/en/desktop . I found no observer tool with a guided order. [unverified gap]
- **Intent next to the diff**: Worktrunk's optional LLM summary column [doc]; PR titles as workspace labels (Conductor) [doc]. The LeadDev data says intent/context is what reviewers lack [3p].

---

## Answers

### Which organizing model? (observer app: git state plus optional read-only session metadata)

**(a) Repo tree with expandable checkouts**
- For: stable sense of place; answers "which repo am I in"; good for browsing an unfamiliar repo; GitKraken's observer keeps worktrees under the repo.
- Against: T3 Code abandoned it because it bloats into "a long, permanently-expanded tree"; Cursor users found the all-projects nav cluttered; design systems advise against trees as primary nav; freshness is invisible unless you expand nodes; at ~177 repos it needs search and lazy loading.
- Verdict: good secondary/browse surface, poor home.

**(b) Attention inbox sorted by freshness, repo as a label**
- For: T3 v2, GitHub PR Inbox (2026), Graphite and Linear Priority all converged on this; it surfaces "fresh work" first; with settle/snooze it stays short.
- Against: Slack 1.0 showed an inbox can overwhelm when urgency isn't distinguished. Freshness sort reorders rows under the user (T3 deliberately uses **static creation order** and does not reorder on activity). An inbox loses place ("where am I in this repo?"), and stale items accumulate without auto-settle. Pure git observation can't tell "agent still working" from "ready" without session metadata.

**(c) Hybrid: queue on top + browsable repo tree below**
- For: matches Slack's "recall vs triage" split and Claude/Codex's pinned + projects + recents. T3 v2 keeps a project filter; Conductor offers both status and repo grouping. It serves both first-time triage and "find a checkout in an unfamiliar repo".
- Against: two lists cost more attention (the clutter concern); items appear twice; vendors still ship toggles, which suggests no stable answer.
- Verdict: **best fit on the evidence**, if the tree is collapsed or searchable and the queue is short (auto-settled).

**(d) Board by state**
- For: Kepler, Nimbalyst and Vibe Kanban; a clear state model.
- Against: Vibe Kanban is sunsetting and Conductor turned the board into list groups. States like backlog and in progress need agent/task knowledge an observer lacks, and boards use horizontal space a diff needs.
- Verdict: poor fit.

**(e) Tabs per checkout**
- For: cmux vertical tabs carry rich rows and work well for an active set.
- Against: tabs need opening/closing management (a workflow of their own), are invisible beyond ~8, and don't help discovery.
- Verdict: optional "recently opened", not the organizer.

### Row anatomy that tools converge on (pick 3–5)
1. **Branch/task name**, with the PR title when available (Conductor), and the folder name only when it differs (GitKraken 12.6.1).
2. **Repo label** (chip or filter) when the list is cross-repo (T3, GitHub inbox).
3. **State strip/dot**: working / needs you / ready / failed (T3 left strip, GitKraken status, cmux ring). For git-only, the observer proxies are: dirty, new commits since last viewed, ahead/behind, merged.
4. **Change size `+N −N`** or uncommitted count (Claude, GitKraken, Worktrunk).
5. **Recency/age** (T3, Worktrunk).

Optional: PR/CI badge; unread/unviewed dot; latest agent message text (cmux).

### What they open to
Mostly **the last-used session/workspace** or a new-task composer [memory, unverified for most; not documented in fetched pages]. GitHub mission control opens to "Pick up where you left off" [doc]. Slack Activity opens to all notifications with an Unreads filter [doc]. No agent app documented opening to a dashboard. For a first-time user, "pick up where you left off" plus "needs review" is the documented pattern closest to the goal.

### Known failure modes
- **Inbox homes**:
  - noise and equal treatment of items (Linear's reason for Priority, Slack 1.0);
  - generic alerts that don't name the session (cmux);
  - rows jumping as activity reorders them (T3 chose static order);
  - stale items without auto-settle;
  - lost sense of place, so a scoping filter is needed;
  - status that depends on agent hooks, which some agents don't report (Paradev).
- **Tree sidebars**:
  - permanent expansion and bloat (T3);
  - clutter across all projects (Cursor);
  - worktrees collapsed under one repo node so you can't tell them apart (Cursor groups by remote; Codex worktree threads missing from the project view);
  - hidden or collapsed nav is under-discovered on desktop (NN/g: 17% vs 42%);
  - freshness hidden behind expansion.

### Biggest uncertainties
- No vendor publishes usability data for its sidebar choice. Evidence is changelogs, design rationale and small-sample reactions.
- T3 Sidebar v2 is beta; it is unknown whether it became the default.
- Status signals ("needs input") require session metadata or hooks. Accuracy from git alone is unproven.
- What each app opens to on launch is largely undocumented.
- The LeadDev and Faros data are vendor-sponsored or correlational.
