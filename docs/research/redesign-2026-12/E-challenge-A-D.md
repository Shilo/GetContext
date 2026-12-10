# E. Challenge round: reports A (Git clients) and D (developer practice)

Reviewer role: adversarial. Date: 2026-12-10. Every check below was fetched today unless marked otherwise.

Labels: **[doc]** = primary source fetched today (vendor docs, changelog, official tracker, the survey or paper itself). **[3p]** = third-party source. **[3p via search summary]** = seen only in a search-engine summary. **[unverified]** = I could not reach a primary source. **[memory, unverified]** = my own prior knowledge.

Method caveat: WebFetch passes pages through a summarizer, so short quotes can be lightly paraphrased. Where the summarizer said a phrase was *not* on the page, I treat that as a finding.

---

## 1. Verdict table: the 13 load-bearing claims

| # | Claim (report) | Verdict | Decisive evidence |
|---|---|---|---|
| 1 | GitHub Desktop 3.6 adds worktrees as a third toolbar dropdown between Repository and Branch. It appears only once a linked worktree exists. (A) | **CONFIRMED** | "The Worktree dropdown is only visible when you have at least one linked worktree". It sits "between the Repository and Branch dropdowns". Switching takes 2 steps. [doc] https://docs.github.com/en/desktop/making-changes-in-a-branch/managing-worktrees-in-github-desktop. The changelog mentions "a new Current Worktree menu in the top toolbar" and calls it "handy alongside coding agents" [doc] https://blog.github.com/changelog/2026-06-26-github-desktop-3-6-worktrees-and-deeper-copilot-integration/ (2026-06-26) |
| 2 | Reaching another repo's worktree takes "4 clicks". (A) | **WEAKENED (derived, not stated)** | No source says 4 clicks. A added two documented 2-step operations (Repository ▾ pick, then Worktree ▾ pick). That count is plausible but untested. It also ignores keyboard paths (Ctrl+T repo switcher [memory, unverified]). The figure is A's own arithmetic, not evidence of measured friction. |
| 3 | Same-basename worktrees cannot be told apart, which hits LLM-made worktrees "10–20% of the time". The Recent list holds 3 items and forgets the worktree. Multi-window was requested because of agents. (A) | **CONFIRMED for the facts, WEAKENED for the number** | #22375 (open, 2026-06-24) exists, but the rate is one reporter's guess, phrased as a question: "happens about 10%-20% of the time when asking an LLM to make a worktree?" [doc] https://github.com/desktop/desktop/issues/22375. #22376 confirms a "fixed Recent limit of three" keyed "by repository id", with **2 👍** [doc] https://github.com/desktop/desktop/issues/22376. #22427 has **10 👍**: "more common to work with more than one repository or worktree, especially with coding agents" [doc] https://github.com/desktop/desktop/issues/22427. These are real seams, but the demand is tiny (2 and 10 reactions). Do not cite them as evidence of widespread pain. |
| 4 | GitKraken says Desktop is for "one developer, one agent, one repo", and multi-repo work belongs in Kepler. (A) | **WEAKENED (misquote, gist right)** | That exact phrase is not on the page. The real wording is "one focused task, one branch, one agent" and "the tool for going deep on a single repository with an agent". Kepler is "built for going wide across many repositories at once" [doc] https://gitkraken.com/blog/gitkraken-desktop-go-deep-on-one-repo-with-an-agent-riding-along (2026-07-28) |
| 5 | Kepler is task-centric and multi-repo, with Kanban columns (exploring / in development / needs review / done). It launches agents and hands review to Desktop "to check the live diff, then commit and push". (A) | **CONFIRMED, quote WEAKENED** | Columns: "exploring, in development, needs review, done". Agents run through ACP (Claude Code, Codex, Cursor, Gemini). Desktop "offers a direct shortcut in, live diff included", to get the work "ready to commit and push". A's quoted phrase is not verbatim [doc] https://www.gitkraken.com/blog/kepler-is-in-public-preview-one-task-every-repo-every-agent (2026-07-31) |
| 6 | The GitKraken Agents view is scoped to the open repo. (A, flagged as inference) | **CONFIRMED as inference (still not stated)** | The docs say status shows when "the open repository or any of its worktrees has an agent session", and setup is "configured per repository". There is no cross-repo statement. The docs also confirm it **launches** agents. Cursor CLI "does not report live status" [doc] https://help.gitkraken.com/gitkraken-desktop/agents/ |
| 7 | Tower 18 reviews agent commits from the fork point, `gittower working-copy` opens a review diff, and AI commit needs a local Claude Code or Codex CLI. (A, D) | **CONFIRMED** | "Tower will show its Fork Point in the History view, so the commits your agent added are easy to spot". This requires `gittower branch` to record the parent first. The page also says "review the changes in a proper diff view" [doc] https://www.git-tower.com/release-notes (18.0 2026-10-06). Tower 16 says "make sure you already have the CLI version of either Claude Code or OpenAI Codex installed" [doc] https://www.git-tower.com/blog/tower-mac-16. Caveat: the fork-point view **depends on the agent having run a Tower command**. It is not automatic. |
| 8 | Claude Desktop's top review complaint is the lack of uncommitted / last-commit / session diff scopes (#52179/#32703). A calls this the "strongest signal in this research". (A) | **WEAKENED, close to WRONG as "top"/"strongest"** | #52179 has **1 👍** and was **closed as a duplicate** (2026-04-26). Its scope selector request is real ("no built-in way in Desktop to view the uncommitted working-tree diff, the last commit in isolation, or a per-session change set") [doc] https://github.com/anthropics/claude-code/issues/52179. The issue it duplicates, #32703, is about the **CLI status line**, not the Desktop diff. It was closed "not planned" as stale, with zero human comments [doc] https://github.com/anthropics/claude-code/issues/32703. The *existence* of scopes in Codex and VS Code is confirmed (claims 9 and 13). That there is user demand for them is unsupported. |
| 9 | The Codex review pane reflects the git repo, defaults to Unstaged, offers Staged / Commit / Branch / Last-turn scopes and hunk stage/revert, and leaves commit to the user. (A, D) | **CONFIRMED (the commit part is by omission)** | It "reflects the state of your Git repository, not just what Codex edited". "By default, the review pane shows Unstaged changes". It helps decide "what to stage, revert, commit, or push" [doc] https://learn.chatgpt.com/docs/code-review.md?surface=app. Worktrees: detached HEAD by default, "keeps your most recent 15", snapshot before delete, "Worktrees can take up a lot of disk space" [doc] https://learn.chatgpt.com/docs/environments/git-worktrees. Neither page says Codex commits automatically, and neither mentions commit/push buttons. D's executive summary claim of Codex "commit/push/PR" one-click mechanics is **not supported by these pages** [unverified]. |
| 10 | People still decide when to merge. `/ship` never merges, and merge/approve/auto-merge/force-push are blocked during an unattended watch. (D) | **CONFIRMED, with caveats D omits** | Step 4: "once the pull request is ready, merge it yourself". The watch blocks commands that "merge the pull request, approve it, turn on auto-merge, or force-push" [doc] https://code.claude.com/docs/en/ship-command.md. Omitted caveats: `/ship` **commits and pushes automatically after a few seconds** unless you press Esc ("before /ship continues automatically"). The watch "merges the base branch into yours" without asking. The docs warn it "could still merge a pull request" when branch rules allow. So commit and push are already **opt-out**, not human-initiated, for `/ship` users. Merge stays human. |
| 11 | Review is the bottleneck: Faros +441% median review time, LeadDev 45% "biggest bottleneck", Sonar 53% vs 18%. (D) | **CONFIRMED (numbers), WEAKENED (scope)** | Faros: "Median time in review is up 441.5%". "Pull requests merged without any review… are up 31.3%". This is 22,000 developers' telemetry, comparing each org's lowest-AI and highest-AI periods. It is vendor data, uncontrolled, and measures **PR review in teams** [doc] https://faros.ai/blog/ai-acceleration-whiplash-takeaways. LeadDev/CodeRabbit (n=377, sponsor sells review): 45% "code review capacity as the single biggest bottleneck", 82% manually review before merge [3p reporting data] https://venturebeat.com/technology/nearly-half-of-surveyed-engineers-and-leaders-say-the-ai-agents-that-write-their-code-also-review-it (2026-11-24). Sonar: 39% "completely agree… always checked before being committed", 53% vs 18% [doc] https://www.sonarsource.com/company/press-releases/sonar-releases-2027-developer-survey-report/ (2026-11-12). **The 48% → 39% trend is not on Sonar's page.** It rests on a 3p snippet of a different (January 2026) survey, so the "eroding gate" inference is [unverified]. All three samples are teams with PR processes, and all three vendors sell review tooling. |
| 12 | "Most people run 1–5 parallel sessions": SO pulse 69% single agent, and 31 of 99 use multiple agents. (D) | **WEAKENED (category error)** | SO pulse (n≈1,100, late April 2026): "Single agent 69% / multiple specialized 17% / multiple coordinated 16%", which sums to 102% [doc] https://stackoverflow.blog/2026/05/27/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work/. This asks about **agent architecture** (one agent versus orchestrated specialist agents). It does **not** ask how many concurrent sessions or worktrees a person runs. Someone running 8 Claude Code sessions in 8 worktrees could truthfully answer "single agent". The "54/85/77% daily" figures are daily *usage* by setup, **not** a coordination burden as D states. UCSD: "4 Observation participants and 31 survey respondents mention using multiple agents". Data was collected Aug–Oct 2025 [doc] https://arxiv.org/html/2512.14012. The "2–5 sessions" consensus is practitioner anecdote only [3p]. **No primary source measures concurrent sessions per person.** |
| 13 | Review happens in the agent's own UI: 9 of 13 observed developers reviewed diffs, and most did so in the agent UI. (D) | **WEAKENED** | Of 9 diff reviewers: **CLI 5, Agent UI 2, IDE diff 1, git diff 1** [doc] arXiv 2512.14012v2 Table 3. "Agent UI" covers only 2 people. The 5 "CLI" reviewers read diffs in a terminal agent's output. That still counts as "inside the agent tool", but not in a GUI review pane like the ones Codex and Claude Desktop now ship. The study ran in Aug–Oct 2025, *before* those panes existed in their current form. n=13. |
| 14 | Committing and reviewing is the stage people least want AI for: 58.7% "don't plan". (D) | **CONFIRMED, but stale and mis-scoped** | 10.2% / 22.6% / 58.7% [doc] https://survey.stackoverflow.co/2025/ai. The data is from mid-2025, when agent daily use was 14.1%. Daily use was 37% by April 2026 (SO pulse). The bucket merges committing with reviewing. It cannot support "people want to commit manually". |
| 15 | Headline adoption numbers: JetBrains "47% fully agent-written", Octoverse "agents started >40% of PRs", Robbes "median 31 vs 11 lines". (D) | **Octoverse CONFIRMED. Robbes CONFIRMED. JetBrains UNVERIFIED and mis-described.** | Octoverse: agents started over 40% of PRs by September 2026, up from 17% in March, "a floor" [doc] https://blog.github.com/news-insights/octoverse/octoverse-commits-pushes-reach-new-highs-in-2026-as-developers-build-with-agents/ (2026-10-28). Robbes: median 31 vs 11, Q3 114 vs 41, ">1000 lines almost twice as frequent", ">20 files ~30% more frequent" [doc] https://arxiv.org/html/2601.18341v2. JetBrains: 403 again. The search summary describes 47% as the **average share of a respondent's code** in the "fully agent-generated" bucket, computed from bucket midpoints, with JetBrains noting the shares can exceed 100%. It is not "47% of developers". [3p via search summary] https://blog.jetbrains.com/research/2026/08/26/how-much-code-do-developers-really-let-agents-write/ |
| 16 | VS Code kept classic SCM and built a separate agent window. Its Changes scopes are Branch / Uncommitted / Session / Last Turn, it has an Inbox, and Commit uses a generated message. (A) | **CONFIRMED, plus a detail A undersold** | "choose Branch for the branch diff, Uncommitted for pending changes", plus Session and Last Turn. "Inbox mode, pinning, and custom groups… triage what needs your attention next". Sessions can be grouped by workspace. Commit "commits all current changes" with `--no-verify`. The page also mentions **Claude and Codex harnesses** [doc] https://code.visualstudio.com/docs/agents/agents-window (dated 2026-12-09) |

Not re-verified (low priority or unreachable): GitButler 0.23 worktrees, Fork 2.17/2.18, Zed picker, SmartGit, lazygit (via an aggregator), Sublime and Sourcetree (snippets), the JetBrains delegation table (via magica.com), SemiAnalysis 4%, Amazon sign-off.

---

## 2. Attacks on the inferences

### (a) Is "open to review of unseen agent work" supported, or do agent apps' review panes make it redundant?

**The strongest case for redundancy:**
- The Codex pane is already a Git-state review client. It "reflects the state of your Git repository, not just what Codex edited". It has five scopes, hunk stage/revert, and comments that go back to the agent (claim 9).
- The VS Code Agents window already has an **Inbox**, **grouping by workspace**, four diff scopes and one-click commit. It also hosts Claude and Codex harnesses (claim 16). That is close to the "cross-session review queue" that A calls the "open niche".
- Claude Desktop has diff, line comments, Create PR, Merge when ready, auto-archive and finish notifications (desktop docs).
- What a separate client adds is (i) work from tools the user did not open in that host and (ii) commits already made. Both are real gaps, but neither report shows **anyone asking for them**. The GitHub Desktop issues have 2–10 reactions. The Claude scope issue has 1 reaction and was closed.
- The one piece of observed review behaviour (UCSD) shows people reviewing **inside the agent tool**, and zero in a Git GUI. D admits there is no usage data for reviewing in a Git GUI.
- A review screen without a feedback channel is a dead end. The panes that win have "comment → agent fixes" built in, and our product rules forbid in-app model calls.

**The best defence of review-first:**
- The user's documented workflow (VS Code to read AI diffs across many repos) is exactly the cross-host, cross-repo case that no single agent pane covers.
- Codex prunes worktrees to 15 and Claude Desktop deletes archived worktrees after about 30 days. Each host sees only its own sessions.
- Tower 18 and GitKraken are betting on the same "review in a Git client" position (vendor bets, not demand data).

**Net:** "open to review" is supported **only** as "open to *what changed across hosts and repos since you last looked*". It is not supported as "a better diff pane". The diff pane itself is commoditised. If the first screen duplicates one host's pane for one worktree, it is redundant.

### (b) Is there evidence that demoting manual commit harms trust or usability?

There is **no direct evidence either way**. Neither report cites a study of trust versus commit UI. The indirect evidence cuts both ways.

**Against demoting:**
- In 2025, 58.7% did not plan AI for "committing and reviewing".
- 63% rarely or never let agents run on autopilot, and 60% block unapproved changes (SO pulse).
- Neither Claude Desktop nor Codex commits by default. The Claude Desktop docs repeatedly say "commit them" yourself. Uncommitted work piles up and is at risk of deletion (Claude Desktop removes worktrees with uncommitted changes "about 30 days after" archive).
- So commit is the **save** action for agent work, not just a ceremony. Hiding it risks data loss, not just trust.

**For demoting:**
- `/ship` already commits and pushes **by default after a few seconds' Esc window**.
- VS Code's Commit "commits all current changes" and skips hooks.
- Agents start more than 40% of GitHub PRs.
- The mechanics have moved into agents with no reported backlash in the sources reviewed.

**My reading:** D's framing ("commit is the verb at the end of review") is a *design hypothesis*, not a finding. D's support for it is the 48% → 39% Sonar trend, and that trend is unverified (claim 11).

### (c) Does team and PR evidence apply to a solo developer running many local agents across many repos?

**Mostly no.** Faros (teams on a platform), LeadDev (engineers and leaders), Sonar (developers and managers), Octoverse (PRs) and Copilot agent rules (PR gates) all measure **PR review latency in organisations**. A solo developer with about 177 local repos may never open a PR in most of them. For that developer:
- the bottleneck is plausibly *finding* what changed and *saving* it, not reviewer queue time;
- "82% review before merge" describes team policy, not personal habit.

The only solo-ish data is practitioner anecdote (Willison, Ronacher, Osmani) and UCSD (n=13 observed, 2025). D concedes this in §8 ("PR-centric findings may not apply"), but still leads with "review is the bottleneck, strongest evidence of any claim". That is the strongest evidence **for teams**. For the target user it is anecdote-level.

The parallelism numbers (claim 12) do not measure concurrent sessions. There is therefore **no primary evidence** about how many worktrees or sessions a solo heavy user runs, and the design target (150+ repos, 90+ worktrees) rests on the owner's own machine.

### (d) Contradictions between A and D

1. **Where review happens.**
   - A §2.1: review has "migrated" to agent hosts, and the open niche is a "navigation-centric" multi-repo viewer.
   - D §7b: open the client to review.
   - If A is right, a review-first opening screen competes head-on with the hosts. A navigation or "what changed" index that hands off to the host (or to a diff on demand) is more consistent with A.
2. **Diff scopes as "strongest signal".** A rates it the strongest signal, but the underlying issue has 1 reaction and is a closed duplicate (claim 8). D does not mention it and ranks review volume first. The two reports disagree on *what* about review hurts: missing scopes (A) versus too much to review (D).
3. **Codex commit behaviour.** D's executive summary lists Codex "commit/push/PR" one-click mechanics. D §1b, A, and the Codex docs fetched today say nothing about Codex committing. This is an internal inconsistency in D.
4. **Commit as checkpoint.**
   - A: "AI commit via the user's local CLI… validates our approach", which makes commit a button.
   - D §7c: commit is the user's acceptance gate and must stay obvious.
   - They agree on one click, but disagree on whether that click is *ceremony* (A) or *gate* (D).
5. **History.**
   - D: history becomes "agent's work since fork/last seen".
   - A: history and graph are "retained everywhere".
   - Neither report has user data. Tower's fork-point view needs the agent to call `gittower branch` first, so it is weaker evidence of a history-first need than D implies.

---

## 3. What is still unknown, and the cheapest test for each

| Unknown | Why it matters | Cheapest settling test |
|---|---|---|
| How many concurrent agent sessions and worktrees solo heavy users actually keep | Sets list density, sorting and whether a "queue" is needed | Read-only count on 5–10 volunteer machines: `git worktree list` per repo plus last-modified times. Or a 3-question poll in an agent-tool community. Our owner's machine is n=1. |
| Do users review in the agent pane, a Git GUI, or not at all, now that Codex, Claude and VS Code panes exist? | Decides review-first versus index-first | Ask 5 users to screen-record one day, or run a diary study. Count review moments by surface. |
| Is commit a "save", a "gate" or a ceremony for solo users? | Decides commit prominence | Run a 5-user task test on two prototypes: (A) commit as a primary button on the review screen, (B) commit in an overflow menu. Measure uncommitted work left behind and a trust rating. |
| Is "what changed since I last looked" across hosts the unmet need, or is per-host Inbox enough? | Core value proposition versus VS Code Agents window | Show 5 Codex/Claude/T3 users a static mock of a cross-repo "unseen changes" list against their own host's inbox. Ask which one they would open first tomorrow. |
| Does the Sonar "always checked before commit" figure really fall from 48% to 39%? | D's "gate is eroding" argument | Fetch Sonar's January 2026 report directly and check that the question wording matches. |
| What do JetBrains 2026 figures actually say (47% is a mean share, not a share of people)? | Headline accuracy | Fetch the JetBrains post from a browser (WebFetch gets 403). |
| Does the GitKraken Agents view span tabs or repos? | Is A's "open niche" already taken? | Install GitKraken 12.6 on a sandbox and open two repos with sessions. |
| Does the VS Code Agents window show Claude Code CLI or T3 sessions started outside it? | Same question as above, for the strongest-looking competitor | 15-minute sandbox test with two repos and one external CLI session. |
| Can a basename-collision problem be shown on the user's machine? | Justifies disambiguation work | Count duplicate worktree basenames across `C:\Programming_Files` using read-only `git worktree list` output. |

**Bottom line:** the incumbent facts in A largely hold, with misquotes in claims 4 and 5. D's survey numbers are mostly real, but they describe **teams, PRs and agent architecture**, not a solo developer juggling many local sessions. The design inferences drawn from them (review-first opening screen, commit as the verb at the end of review, 1–5 sessions) are hypotheses that need the small user tests above. They are not settled findings.
