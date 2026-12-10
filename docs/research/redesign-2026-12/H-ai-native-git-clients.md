# H. AI-native Git clients and agent-review tools that earlier research missed

Research date: 2026-12-10. Scope: products NOT covered in `A-git-clients.md` or `C-adjacent-apps.md`.

Labels: **[doc]** primary source I fetched (README, docs, changelog, vendor blog, official tracker). **[3p]** third-party page I fetched. **[snippet]** search-result excerpt only, not fetched. **[memory]** my own knowledge, unverified. Page fetches go through a summarizer, so details are paraphrased; where a page did not state something I say so.

Headline: the biggest new category since the earlier research is not "AI Git clients" (mostly thin wrappers) but **local, pre-PR review tools for agent output**. Several of them have real traction (tuicr ~3.8k stars, difit ~3.4k, Codiff ~1.5k, Diffity ~0.9k, Stage ~280) and they have converged on four ideas: an agent-written **reading order** ("chapters", "walkthrough", "guide"), **viewed state that resets on change**, **comments exported as one agent prompt or read back by the agent through a CLI**, and running AI **through the user's installed agent CLI**. That last point directly validates this product's rule.

---

## 1. Product-by-product

### 1.1 Local review tools for agent changes (the strongest category)

**Codiff (nkzw-tech/codiff)**: desktop app plus TUI, "a fast local diff viewer" for reviewing and committing.
- Platform: macOS, Linux, **Windows (release zip + "Install Terminal Helper")**. Electron + TypeScript + some Rust; themes use Zed theme JSON. [doc] README
- Targets: dirty working tree by default (history if clean), one commit, branch vs target (`codiff main`), GitHub PRs and GitLab MRs with a PR browser. [doc]
- **Walkthrough (`codiff -w`)**: an LLM-written narrative walkthrough produced **through a local agent CLI** (Codex default, then Claude Code, OpenCode, Pi, Antigravity; it picks the first installed). Output is JSON against a schema that references **hunk IDs**, includes "review-order constraints", is **cached**, can be shared, and the TUI **resumes at the same stop** when you return. [doc]
- Viewed: "Toggle Viewed"; viewed **hunks** shared between TUI and desktop. Local review comments print as Markdown on quit and persist as drafts. [doc]
- Evidence of use: ~1.5k stars, 550 commits, MIT. [doc] Release dates not visible.
- Verdict: the closest existing product to our "on-click AI via the user's CLI" rule. Launches no agents. Not a multi-repo navigator.

**Stage CLI (ReviewStage/stage-cli)**: local version of the hosted "Stage" reviewer.
- A skill tells **your own agent** to group the branch's changes into **chapters** with a prologue and risk context, then opens them in a local browser UI. Run in the same agent session, it can use the plan's context. [doc] README; [3p] Show HN, 46 points / ~30 comments (~May 2026).
- Comments: inline in the browser; then `/stage-resolve` makes the agent read open threads, fix or answer, and resolve each with a summary (shown with an "Agent" badge). A `stagereview comments list|show|reply|resolve` CLI works without the server running. [doc]
- Criticism on HN: "a browser experience you trigger from the terminal"; slow on thousands of lines; some called it "git with extra steps". [3p]
- ~280 stars, MIT, Node 20+. OS not stated. [doc]
- Verdict: the clearest model for **"agent-generated reading order + review threads the agent pulls back"**, without any app-side model call.

**tuicr (agavra/tuicr)**: terminal code review with vim keys.
- One continuous diff of all files; comments on lines, ranges, files or the whole review; `-w` uncommitted, `-r main..HEAD`, `pr <n>`. Mark files or hunks reviewed with `r`; "**marks persist across sessions**"; sidebar progress. `y` copies a **numbered Markdown list of comments** for an agent; `--stdout` prints it. Can also submit to GitHub, GitLab, Gitea, Bitbucket, Azure DevOps, Gerrit. Works with **git, jj and Mercurial**. Windows config paths documented. [doc] README
- ~3.8k stars, 368 forks: the most-used tool found in this research. [doc]
- Verdict: proves that a **plain "review, then copy one prompt" loop** with persistent reviewed marks is what many users actually adopt.

**difit (yoshiko-pg/difit)**: CLI that serves a GitHub-style "Files changed" page locally.
- Per-comment **"Copy Prompt"** and **"Copy All Prompt"**; each entry starts with `path:L42` then the comment. Comments stored in browser localStorage per commit; viewed-file state exists (cleared by `--clean`). ~3.4k stars. Node 21+. [doc] README
- Verdict: same lesson as tuicr. The prompt format (path:line + note, one block) is the de facto standard.

**Diffity (nilbuild/diffity)**: "Mac app to review the code written by you or your agent with Claude in the loop."
- Targets: uncommitted, commit, range, branch, checked-out PR (submit review back to GitHub). [doc] README
- Comments: on lines, files or the whole diff; click **Claude** to have it fix them and reply in each thread, or tell a terminal agent "**address my Diffity review**" and it reads open comments and resolves fixed threads. AI requires Claude Code, Codex, OpenCode or Pi installed. [doc]
- **Viewed files get a badge when they change again, and one click shows only what changed.** [doc]
- macOS 13.3+ and Linux only, no Windows. ~934 stars, MIT. [doc]
- Note: its "click Claude to fix" runs the agent from the app, which crosses our "launch no agents" line; the "address my review" pull model does not.

**Pyor (pyor.review)**: PR review app (desktop + web), with **Local reviews** of a branch before a PR exists.
- Windows, macOS, Linux; Local reviews are desktop-only. Committed diff vs base plus a **separate bucket for uncommitted changes, live**. Private notes exported as **Markdown and JSON** for an agent. Free for individuals; Teams $7.99–9.99/seat/mo; has a backend for sign-in and billing. [doc] FAQ
- Marketing claims: AI groups files "by importance or walkthrough", separates hand-written core changes from codemod output, config and lockfiles; `/pyor:review` in an agent session opens the working-tree diff "grouped and hinted by the session that wrote the code". [snippet] directory listings; whether Pyor calls models itself is not stated on the FAQ.
- Interdiff: select any commit range; threads stay anchored to the version they were written on instead of going "outdated"; the post recommends `git range-diff` for rebased changes. [doc] vendor dev.to post (Jul 2026)
- Verdict: good evidence that **"hand-written core vs mechanical noise"** is a useful first cut. Account/backend model is the opposite of our approach.

**LaReview (puemos/lareview)**: "turns a PR or diff into a structured review plan, grouped by flows and **ordered by risk**".
- Launches ACP-capable agent harnesses already on PATH (e.g. `gemini --acp`) and requires the harness to call LaReview's MCP server. Output: Issue Checklist, Feedback, Review Tasks grouped by flow (tree, each task To Do / In Progress / Done), **Files Heatmap of risk**. Markdown export. macOS, Linux, WSL2; **no native Windows**. v0.1.x, ~40 stars. [doc] README v0.1.5
- Verdict: interesting artefacts (risk heatmap, task tree), small adoption, and it spawns the agent itself.

**Oil Git (oil-oil/oil-git)**: "a read-only desktop viewer for local Git repositories", aimed at seeing what AI tools changed.
- **Tauri 2 + Rust, macOS and Windows x64.** Never commits, stages, checks out, fetches or writes config; LFS pointers read without download. Workspace sidebar; branch/tag selection **filters history without checkout**; worktrees observable the same way. Ships a CLI (`oil-git open . --view changes`, `oil-git inspect . --json`) and an **Agent Skill** so the agent can open the viewer. ~100 stars. [doc] wiki/README
- Verdict: the nearest architectural twin (Tauri, Windows, read-only, agent-skill hand-off). No read tracking, no multi-repo inbox, no AI. Useful as a benchmark and a warning that "read-only viewer" alone is not differentiated.

**Yenpo**: macOS 14+ app for reading what an agent changed (commit / branch vs main / uncommitted incl. untracked), LSP go-to-definition, optional "AI Reader" with your own provider, read-only by default. Posted 2026-10-30, no replies. [3p] Cursor forum post by the author. No adoption evidence.

**Critiq**: "code review-first Git client with AI triage + LSP brain"; Win/Mac/Linux; $29 one-time; BYO model endpoints (Claude, Gemini, ChatGPT, LM Studio…); launched 2025-12-03 with **5 upvotes**. [doc] Product Hunt. "Reviewed" marks that persist across pulls and a risk "Triage" command are described only by AlternativeTo and a low-quality blog. [snippet] Little evidence of use.

**Smaller / unverified**: iReview (browser, staged+unstaged+recent commits, Markdown export for the agent), Glimpse, diffium, diffx, Diffsmith, Humanic Code (hackathon; per-hunk low/medium/high risk), Sego, Revieko (architecture drift), git-lrc. [snippet] all.

### 1.2 Agent-hosting apps with review (launch agents, so for reference only)

- **Reviu**: native GPUI (Rust) app, **Windows x64/ARM64**, macOS, Linux; launches your agent CLI locally; line comments batched into one prompt with file/line/side context; Pro adds PR dock and inbox. v1.7.1. [3p] EveryDev listing. Earlier research saw it only via a VS Code page.
- **Codiff vs Reviu naming confusion**: some listings conflate them. [3p]
- **Gitton**: Git client with an **integrated terminal** to run Claude Code / Cursor CLI, $19.99. [snippet] Thin wrapper.
- **Lanes, Code Bar, Agent Deck, Grove**: session/worktree managers that start agents. Agent Deck (tmux) labels sessions running / waiting / idle / error, polls every 2 s, filter keys per status, `worktree finish` merges+removes. [snippet] Grove (`iheanyi/wt`) has **`grove review`: a queue of workspaces with uncommitted changes** (`--json`), detects Claude Code sessions per worktree; macOS/Linux; 72 stars. [doc] README

### 1.3 "Which checkout needs me": status surfaces

A wave of macOS menu-bar apps appeared in late 2026: **Waiting** (Claude Code + Codex; clears when you open the tab; 0 stars) [doc], **SwitchStation Rail** (Apache-2.0, "no network code", states Waiting for you / Done / Working / Idle that "come from the agents' own lifecycle hooks", "does not guess and does not summarise"; sort by state or group by project; added 2026-12-01) [3p AlternativeTo], Agent Island, Clawdboard, Muster, AgentBar [snippet]. **tmux-agent-sidebar** shows per-pane status with a documented precedence (running > permission > background > waiting > idle), wait reason, last prompt, response preview, elapsed time, branch, worktree marker. [doc]
- Universal finding: **every "needs you" signal is hook-driven**. None of these is Windows-native.
- **AgentsView (kenn-io/wesm agentsview)**: local-first indexer that reads agent session files **read-only** from `~/.claude/projects/`, `~/.codex/sessions/`, `~/.copilot/` and 14–20 other agents into SQLite with full-text search; MIT. [snippet] PyPI/pkg.go.dev listings; Thoughtworks Radar recommends it as the local alternative to Entire. [3p] This is the only hook-free route found.
- Multi-repo status dashboards: drydock (watcher; uncommitted/unpushed/unreleased across repos), gitpane (marks repos with a live tmux pane), git-scope (dirty filter), CodeBoard. [snippet] None is AI-native; they confirm the "dirty anywhere" list is a known want.

### 1.4 Session provenance: Entire

- **Entire CLI (entireio/cli)**: captures agent sessions as **checkpoints linked to commits**: prompt, transcript, tool calls, changed files, **line attribution**, tokens. Stored as Git refs `refs/entire/checkpoints/…` (earlier versions used an `entire/checkpoints/v1` branch), **pushed with your code by default**; commits get an `Entire-Checkpoint:` **trailer**. `entire enable` installs agent hooks and git hooks. Windows supported (PowerShell installer). Agents: Claude Code, Codex, Cursor, Copilot CLI, OpenCode, Antigravity, Droid, Pi. `entire checkpoint explain <id>`, `entire trail` multi-agent reviews, semantic search. [doc] README, docs
- Thoughtworks Radar vol. 35 (Nov 2026): **Assess**; useful for seeing how teammates prompt; **developers pushed back on a permanent, team-readable record of prompts**. [3p]
- Relevance: if a repo already uses Entire, an observer could **read** the trailer and refs to show "the prompt behind this commit" with zero writes.

### 1.5 AI commit splitting and stacked PRs

- **GitHub native stacked PRs: GA 2026-10-06** on all github.com plans. "Rebase stack" keeps approvals on unchanged code; stack enters merge queue as one group; Shift+J/K between PRs in a stack; `stacked` webhook action; `gh stack` extension gained **worktree support**. Private preview 2026-04-13, public 2026-07-30. **Not supported in GitHub Desktop.** [doc] changelog; [snippet] docs, InfoQ
- **Devin PR stacks** (2026-07-30): Devin splits large work into a named stack (e.g. schema → API → UI), or derives a stack from an existing big PR; "if the change doesn't break into steps that each make sense alone, it ships as one PR"; builds on GitHub native stacks. [doc] blog
- **Devin Review**: "Guide view" groups related edits across files with explanations next to the diff; **copied/moved code shown as a move**, not delete+add; findings sorted Needs your attention / Devin is fixing / Fixed / Invalidated; per-file Viewed. Paid (ACUs), PR-only. [doc] docs
- **GitBrain** (macOS): splits uncommitted changes into multiple AI commits you can reorder, edit, merge, discard. Free beta; PH commenters report a force-quit and no privacy policy. [snippet] Thin.
- CLIs: lgit "compose mode", aicmt, CommitLoom, GroupIt, Split Commit (split staged changes into atomic commits via API keys). [snippet] git-absorb 0.9.0 (non-AI: staged hunks become fixups to the right earlier commits; only your own commits by default). [snippet, manpages]

### 1.6 Research worth knowing

- **ARCTIC** (arXiv 2607.29516, 2026-07-31; authors include Nagappan and Rigby): reframes review as **Intent** (predict why, from conversation logs; F1 0.86), **Drift** (divergence of agent output from intent; QWK 0.907 vs humans; rollout cut misalignment by 5.76 points, p=0.026) and **Spotlight** (rank diff regions needing scrutiny; 2.4× better than baseline AI reviewer with 5× fewer tokens). [doc] abstract. Organisation not on the page [memory: likely Meta].

### 1.7 Jujutsu (jj) and non-Git-shaped tools

- **GG (gulbanana/gg)**: Tauri GUI for jj, **winget on Windows**; log pane + revision pane; drag revisions to rebase, drag files to squash or discard, drag bookmarks; **every action undoable from a ⟲ control** backed by the op log. 887 stars. No agent features. [doc] README. JayJay (macOS SwiftUI over jj-lib, pushed 2026-05) [snippet]; jjui, tij TUIs [snippet].
- Practitioner reports (tumf, 2026-01-06): with four parallel Claude Code instances, **jj workspaces keep going on conflict** (conflicts stored in commits, resolve later), **working copy auto-snapshotted** on every save (no staging), descendants auto-rebase, `jj op log` / `jj op restore` as the safety net; downsides: learning curve, weak IDE integration, not worth it for 1–2 agents. [3p] Many agent "skills" for jj exist. [snippet]
- No jj GUI targets agent review. The transferable ideas are the **operation log / undo** and **automatic snapshots**, not jj itself.

### 1.8 Materially new for already-covered products (last ~2 months)
Only GitHub's stacked PRs GA (above), which affects the planned "next step" button. I did not re-check the covered list.

---

## 2. Ideas worth borrowing (ranked)

**1. Agent-written reading order, run through the user's CLI on a click.**
- Idea: one "Walk me through it" click asks the installed agent CLI for a JSON guide (chapters → hunk IDs, a one-line "why" per chapter, order constraints), cached by diff hash and resumable at the last stop.
- Who: Codiff `-w` (JSON + hunk IDs + cache + resume) [doc], Stage chapters [doc], Devin Review Guide view [doc], LaReview flows [doc].
- Fit: excellent. No in-app model call, no key; output is data the app renders in its own diff. It answers the LeadDev finding that reviewers don't know what needs scrutiny (from C).
- Verification: medium. The schema and hunk-ID round-trip are testable with fixtures; guide quality needs participant testing. Ensure every hunk lands in some chapter ("uncovered hunks" bucket) so the guide can never hide code.

**2. Viewed state per hunk that resets on change, plus "only what changed since I viewed".**
- Who: Diffity badge + one-click delta [doc], tuicr persistent hunk marks [doc], Codiff viewed hunks [doc], Pyor interdiff/range-diff [doc], Devin Review [doc]; Conductor/GitHub (from C).
- Fit: excellent and pure git. Store hunk content hashes in app SQLite (never file copies). This is the mechanism behind "one continuous review that survives the agent committing": key marks by content hash, not commit, so a commit moves hunks but does not reset them.
- Verification: easy and deterministic (unit tests over synthetic repos: edit, commit, amend, rebase).

**3. Notes handed back as one prompt, plus a pull path the agent can read.**
- Who: tuicr numbered Markdown list [doc], difit Copy All Prompt with `path:Lnn` [doc], Pyor MD+JSON export [doc], Stage `stagereview comments` CLI + `/stage-resolve` [doc], Diffity "address my Diffity review" [doc].
- Fit: very good. Push = copy to clipboard / "Open in agent" with the text. Pull = a tiny read-only CLI or file in the app's data dir that a skill tells the agent to read; resolved state flows back when the agent writes replies through that CLI. Keep the notes **out of the user's repo** (rule: never write into repos).
- Verification: easy for format; medium for the round trip across Claude/Codex/T3.

**4. Deterministic "noise vs core" grouping before any AI.**
- Who: Pyor (core vs codemod, config, lockfiles) [snippet], LaReview risk heatmap [doc], ARCTIC Spotlight [doc], Humanic per-hunk risk [snippet].
- Fit: very good if done without AI: classify lockfiles, generated files (`linguist-generated`, common paths), snapshots, tests, config, docs; collapse them by default under "Mechanical". AI ranking can come later through the CLI.
- Verification: easy (rule table + fixtures). Risk: misclassifying a hand-edited "generated" file, so never hide, only collapse with a count.

**5. Show moved code as moves.**
- Who: Devin Review [doc]. Git already supports `--color-moved` [memory].
- Fit: good; cuts agent refactor noise sharply with no AI. Check whether the chosen diff viewer (Pierre) can render move blocks.
- Verification: easy with fixtures.

**6. Read-only intent from session files and commit trailers.**
- Who: AgentsView reads `~/.claude/projects`, `~/.codex/sessions` [snippet]; Entire trailer + refs [doc]; ARCTIC "Intent" [doc].
- Fit: good in principle and the only hook-free "needs you" proxy found: last user prompt as the review's title, "last activity" time, and whether the last message was from the agent (likely waiting). Must stay read-only and opt-in for privacy (Thoughtworks pushback on prompt records).
- Verification: hard. File formats are undocumented and change; T3 Code's storage is unknown. Treat as best-effort decoration, never as state.

**7. Commit split / stack as a reviewed plan, executed by git.**
- Who: GitBrain, lgit compose, aicmt [snippet]; Devin PR stacks [doc]; GitHub native stacks GA + `gh stack` [doc].
- Fit: partial. The agent CLI proposes groups of hunk IDs and messages; the app shows the plan and applies it with `git apply --cached` per group only on click. For PRs, the "next step" button could offer "Open as stack" via `gh stack` when a plan has >1 group. Devin's rule ("only stack if each step makes sense alone") is a good default.
- Verification: hard. Must prove the split loses nothing (tree of final commit equals original working tree) before showing success.

**8. App-level undo log for the app's own writes.**
- Who: GG ⟲ via jj op log [doc]; GitButler oplog (from A).
- Fit: good. Record refs and index tree before every user-clicked write; offer "Undo last action" restoring refs (never deleting files). Matches "never fight the agents" if undo refuses when HEAD moved since.
- Verification: medium.

**9. Cross-repo "left behind" queue.**
- Who: Grove `review` queue [doc], drydock, git-scope dirty filter [snippet].
- Fit: confirms the planned Recent work list; nothing new beyond `--json` output, which suggests exposing our own list to agents via the same read-only CLI as idea 3.

**10. Agent → client hand-off skill.**
- Who: Oil Git skill + `oil-git open . --view changes` [doc]; Tower 18 (from A).
- Fit: good and cheap: the agent can end a task with "open this in the client". Verify: easy.

---

## 3. Attractive but avoid

- **Running the agent from inside the review** ("click Claude to fix", Diffity; Reviu; Gitton's terminal; LaReview spawning ACP harnesses). Breaks "launch no agents" and turns the client into an agent host. Use the pull model (idea 3) instead.
- **Installing hooks to get "needs you" status** (Waiting, SwitchStation, tmux-agent-sidebar, Entire, GitKraken). Accurate, but it writes agent config and, for Entire, pushes prompt records with the code. At most an explained opt-in, never default.
- **Embedded or BYO-key models** (Gitnado/Leviathan's ~2 GB local model, Critiq, GitBrain). Violates "no in-app model calls, no stored keys", and adds weight.
- **Automated AI bug-hunting as the default review** (Devin Review findings, Entire Trails, ARCTIC-style drift scores). Expensive, noisy, and C notes 47% already let the same agent review itself; keep AI review on-click.
- **Auto-split commits without a reviewed plan** (GitBrain style). High risk of silently dropping or misattributing hunks.
- **Browser-served review UIs and sidecar daemons** (Stage, difit, Sidebranch). Fine for CLIs, but a desktop app gains nothing and HN users complained about the browser hop.
- **Adopting jj as the engine.** Steep learning curve and weak tooling per its own advocates; the user's repos are plain git.
- **Menu-bar-only status.** Every example is macOS; on Windows a tray badge could complement but not replace the in-app list.
- **Kanban/plan trees as the home** (LaReview task tree; C already documents board failures).

---

## 4. Biggest uncertainties

- Stars and launch claims come from README/listing captures; release dates were rarely visible, so recency of Codiff, tuicr, difit and Diffity activity is unconfirmed.
- Whether walkthrough/chapter quality is good enough to trust as a reading order: only anecdotal HN praise; no study. ARCTIC is the only quantitative evidence, and it is from a large internal deployment, not from local tools.
- Session file formats (Claude, Codex, T3 Code) are undocumented; AgentsView's coverage was seen only in listings.
- Pyor's AI grouping and whether it calls models itself were not confirmed on primary pages.
- Whether Pierre (our diff viewer) supports move detection and hunk-level IDs stable enough for walkthrough JSON.
- No Windows-native "needs you" surface found; whether Windows users want a tray badge is unknown.
- `gh stack` CLI specifics and API surface beyond the webhook were not documented on the GA page.

---

## 5. Sources

Fetched (date shown where visible):
- Codiff README: https://github.com/nkzw-tech/codiff
- Stage CLI README: https://github.com/ReviewStage/stage-cli ; Show HN mirror: https://hn.svelte.dev/item/48050732
- tuicr README: https://github.com/agavra/tuicr
- difit README: https://github.com/yoshiko-pg/difit
- Diffity README: https://github.com/nilbuild/diffity/wiki
- Pyor FAQ: https://pyor.review/faq ; interdiff post (Jul 2026): https://dev.to/pyor/re-reviewing-a-pr-after-changes-the-interdiff-problem-26i6
- LaReview README v0.1.5: https://raw.githubusercontent.com/puemos/lareview/v0.1.5/README.md
- Oil Git: https://github.com/oil-oil/oil-git/wiki
- Yenpo (2026-10-30): https://forum.cursor.com/t/yenpo-a-separate-mac-app-for-reading-what-your-agent-changed-no-cursor-integration/176771
- Critiq Product Hunt: https://www.producthunt.com/products/critiq-codereviews-rewired/launches
- Reviu listing [3p]: https://www.everydev.ai/tools/reviu
- Sidebranch [3p]: https://www.producthunt.com/posts/sidebranch
- Gitnado (URL hegsie/Leviathan redirected to it): https://github.com/hegsie/Leviathan
- Grove: https://github.com/iheanyi/wt
- Waiting: https://github.com/silas/waiting ; SwitchStation Rail [3p] (2026-12-01): https://alternativeto.net/software/switchstation-rail/about/ ; tmux-agent-sidebar: https://hiroppy.github.io/tmux-agent-sidebar/features/agent-pane/
- Entire: https://raw.githubusercontent.com/entireio/cli/main/README.md ; https://docs.entire.com/guides/checkpoints/review-checkpoints ; Thoughtworks Radar vol. 35 [3p]: https://www.thoughtworks.com/en-au/radar/tools/entire-cli
- GitHub stacked PRs GA (2026-10-06): https://blog.github.com/changelog/2026-10-06-stacked-pull-requests-generally-available/
- Devin PR stacks (2026-07-30): https://devin.ai/blog/introducing-pr-stacks ; Devin Review docs: https://docs.devin.ai/work-with-devin/devin-review
- ARCTIC (2026-07-31): https://arxiv.org/abs/2607.29516
- GG: https://github.com/gulbanana/gg
- jj workspaces for parallel agents (2026-01-06) [3p]: https://dev.to/tumf/jj-workspace-parallel-development-with-vibe-coding-without-getting-stopped-by-conflicts-3m9k

Snippet only (not fetched): AgentsView https://pypi.org/project/agentsview/0.40.0/ and https://github.com/kenn-io/agentsview ; Agent Deck https://pkg.go.dev/github.com/asheshgoplani/agent-deck ; GitBrain https://www.producthunt.com/posts/gitbrain ; lgit https://pypi.org/project/lgit-cli ; aicmt https://pypi.org/project/aicmt/ ; git-absorb https://docs.rs/crate/git-absorb/latest ; GitHub stacked PR docs https://docs.github.com/en/pull-requests/reference/stacked-pull-requests ; InfoQ https://www.infoq.com/news/2026/04/github-stacked-prs/ ; JayJay https://awesome.ecosyste.ms/projects/github.com%2Fhewigovens%2Fjayjay ; drydock https://github.com/yetidevworks/drydock/wiki ; gitpane https://docs.rs/crate/gitpane/0.13.0 ; Humanic Code https://devpost.com/software/humanic-code ; iReview https://github.com/suhothayan/iReview ; Gitton https://github.com/gitton-dev/gitton ; Pyor listing https://www.everydev.ai/tools/pyor ; Critiq AlternativeTo https://alternativeto.net/software/critiq/about
