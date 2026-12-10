# D. How developers actually work with agents and git (2025–2026)

Research date: 2026-12-10. Scope: who does each git task now, how agent output is reviewed, parallel-session practice, what Git GUIs are still used for, the role of history, and counter-evidence.

**Labels:**
- **[data]**: a primary dataset or survey page I fetched.
- **[doc]**: vendor product documentation or a vendor announcement I fetched.
- **[3p]**: a blog, forum post, press article or anecdote.
- **[3p-snippet]**: seen only in search-result excerpts, not fetched. Treat it as weaker.
- **[unverified]**: could not be confirmed.
- **[memory, unverified]**: from my own memory.

Vendor-run surveys are marked as vendor-run. Numbers and anecdotes are kept apart in each section.

---

## 0. Executive summary

1. **Code is now mostly written by agents, but git *decisions* are not.** Agents write a large and fast-growing share of code:
   - 47% self-reported "fully agent-written" in the JetBrains 2026 survey [3p-snippet].
   - 65% "AI-generated or significantly assisted" in Sonar 2027 [data, vendor].
   - Agents started more than 40% of GitHub PRs in September 2026 [3p-snippet of Octoverse 2026].

   But "committing and reviewing code" is the workflow stage developers resist delegating most, after deployment and planning. In the 2025 Stack Overflow survey, 58.7% did not plan to use AI for it [data]. Agent vendors still default to **the human decides when to commit, push and merge**. Claude Code commits only when asked. Codex leaves stage/commit/push to the user in its review pane. Copilot cloud agent cannot approve or merge, and pushes only to `copilot/*` branches [doc]. The *mechanics* of commit, message, push and opening a PR are increasingly one click or one command inside the agent tool (`/ship`, Codex "commit/push/PR", Claude Desktop "Create PR") [doc]. So the belief that manual staging is secondary holds. The belief that commit is no longer a human checkpoint does not.
2. **Review is the bottleneck, with the strongest evidence of any claim here.** Multiple independent datasets agree:
   - Faros telemetry (22k developers): median time in review up 441%, PRs merged with no review up 31%.
   - LeadDev/CodeRabbit (n=377): 45% name review capacity as *the* biggest bottleneck.
   - Sonar 2027 (n=1,026): 53% spend more time reviewing than writing, versus 18% before AI.
   - JetBrains 2026: 58% spend more time reviewing.
   - Practitioners such as Willison, Ronacher and Osmani independently name review as the limit on parallelism.
3. **Review mostly happens in the agent tool or at PR time, not in a Git GUI.** The agent apps now ship their own review surfaces: the Codex review pane (unstaged/staged/commit/branch/last-turn scopes, hunk staging and revert, inline comments back to the agent), the Claude Desktop diff with line comments, and the Cursor Agents Window review [doc]. Git-client vendors are *repositioning toward exactly this gap*:
   - GitKraken 12.x: Agent Sessions view, worktree cleanup.
   - Tower 18: an agent skill that opens branch history "so a person can review the commits".
   - GitHub Desktop 3.6: worktrees, because agents create them [doc].
4. **History matters more, but mostly as "what did this agent session/branch do", not as browsing the graph.** Agent commits are larger than human commits. The median AI-assisted commit adds 31 lines versus 11 for humans, commits over 1,000 lines are about twice as frequent, and commits touching more than 20 files are 30% more frequent [data, arXiv 2601.18341]. Vendors are building "review the agent's commits on this branch since the fork point" (Tower 18) and "session ↔ commit" linking (Entire checkpoints) [doc]. I found **no quantitative evidence** that people read git history more often than before. That remains an inference.
5. **Parallelism is real but modest for most people.** Stack Overflow's April 2026 pulse survey (n≈1,100): 69% use a single agent and 68% prefer a predictable single-agent setup [data]. Among 99 experienced developers, 31 mentioned using multiple agents [data]. Practitioner consensus is 2–5 concurrent sessions, with heavy users at 10–15 [3p]. The pain is attention, not compute. Developers miss agents waiting for input, cannot tell "is it done", lose context on return, and leave stale worktrees filling disk [3p plus vendor docs that acknowledge it].

---

## 1. Who performs each git task now

### 1a. Survey numbers [data]

**Stack Overflow Developer Survey 2025, AI section** (fielded mid-2025; the agent-usage question had n=31,877) — https://survey.stackoverflow.co/2025/ai

| Workflow stage | Currently mostly AI | Currently partially AI | Don't plan to use AI |
|---|---|---|---|
| Writing code | 16.9% | 59.0% | 28.9% |
| Testing code | 17.9% | 27.5% | 44.1% |
| **Committing and reviewing code** | **10.2%** | **22.6%** | **58.7%** |
| Deployment and monitoring | 6.2% | 10.5% | 75.8% |
| Project planning | 10.8% | 17.1% | 69.2% |

- Agent use at work in 2025: 14.1% daily and 37.9% "no, and don't plan to".
- Among agent users (n=12,823), 70.1% say agents cut task time. Only 17.3% say agents improved team collaboration.
- Caveat: "committing **and reviewing**" merges two tasks. It cannot be split into "who types `git commit`" versus "who reviews".

**Stack Overflow 2026 pulse survey** (late April 2026, about 1,100 developers and working professionals; Stack Overflow, 2026-05-27) — https://stackoverflow.blog/2026/05/27/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work/
- Agent use at work: 59%, up from 31% in 2025. Daily use: 37%, up from 14%.
- "63% of technologists still rarely or never let agents run entirely on autopilot."
- 60% block agents from making unapproved system changes.
- Setups: 69% single agent, 17% multiple specialised agents, 16% multiple coordinated agents.
- No git-specific questions.

**Stack Overflow Developer Survey 2026** (more than 30,000 respondents; published 2026-10-06) — https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/
- Among AI users, 66% use coding agents. The leading agents are Claude Code (66%) and Copilot (59%).
- 73% of AI-tool users use them daily. 31% of daily users spend 4 or more hours a day with AI tools.
- Main uses: generating code in familiar areas (67%) and debugging (61%). Only 20% use AI for deploy/operate.
- The blog post has no git or commit breakdown.

**JetBrains Developer Ecosystem 2026** (May–July 2026; 15,000+ professional developers) [3p-snippet; JetBrains pages returned 403 to my fetches] — https://blog.jetbrains.com/research/2026/08/how-much-code-do-developers-really-let-agents-write/
- Self-reported code shares: 47% fully agent-written, 38% AI-assisted, 27% manual. A critic notes the shares sum to about 112%.
- 90% use agents at work weekly and 68% daily.
- About 31% are "agentic coders" and about 23% are "manual coders".
- Codex users: 42% generate more than 80% of their code with agents. Claude Code users: 32%.

**Delegation readiness, JetBrains 2026 versus 2025** [3p secondary summary of the JetBrains October 2026 post] — https://magica.com/news/jetbrains-developer-ai-delegation-survey → primary https://blog.jetbrains.com/research/2026/10/dynamics-of-sentiment-and-attitudes-toward-ai-among-developers/

| Task | 2025 | 2026 |
|---|---|---|
| Boilerplate | not given | 80% |
| Tests | 50% | 75% |
| Refactoring | 38% | 60% |
| Application logic | 18% | 50% |
| **Code review, full delegation** | 33% | **43%** |
| **Debugging, "not ready to delegate"** | 76% | 54% |

Commit, git and version control are not reported.

**JetBrains 2026 via SD Times (2026-11-24)** [3p] — https://sdtimes.com/softwaredev/state-of-developer-ecosystem-report-2026/
- 58% spend more time reviewing AI code, and 42% more time correcting or rewriting it.
- 46% say their sense of code ownership decreased because of AI.

**Anthropic internal study** (survey of 132 engineers and researchers, 53 interviews, 200k internal Claude Code transcripts; Aug 2025; published 2025-12-02) [data] — https://www.anthropic.com/research/how-ai-is-transforming-work-at-anthropic
- More than half say they can "fully delegate" only 0–20% of their work.
- People delegate easily verifiable, low-stakes, boring or self-contained work. They keep design, "taste" and high-stakes work.
- Maximum consecutive autonomous tool calls rose from 9.8 to 21.2. Human turns per transcript fell from 6.2 to 4.1.
- Git appears only as something Claude helps non-engineers with ("troubleshooting… Git operations").

**Anthropic "Agentic coding and persistent returns to expertise"** (about 400k Claude Code sessions, Oct 2025–Apr 2026; published 2026-06-16) [data] — https://www.anthropic.com/research/claude-code-expertise
- Users make about 70% of planning decisions. Claude makes about 80% of execution decisions.
- About 10 Claude actions per prompt, and about 4 turns per session.
- Commits and PRs are used as *evidence of verified success*, which implies a commit marks "done" in practice. No separate git statistics.

**GitHub Octoverse 2026** (12 months to 2026-09-30; published 2026-10-28) [3p-snippet; github.blog redirected and I did not fetch the final page] — https://github.blog/news-insights/octoverse/octoverse-commits-pushes-reach-new-highs-in-2026-as-developers-build-with-agents/
- Annual totals: 17.9B pushes, 34.3B commits and 1.3B merged PRs.
- Agents *started* more than 40% of PRs in September 2026 (110M), up from 17% in March.
- 87% of agent-started PRs touch multiple files, versus 79% of other PRs.
- Repos with an agent config file have about 8× the commits of a typical new repo.
- GitHub calls its agent detection "a floor".

**Commit attribution on public GitHub** [3p-snippet]
- SemiAnalysis, February 2026: Claude Code authored about 4% of public commits.
- About 4.5% of weekly commits by mid-March 2026.
- These counts rely on Co-Authored-By trailers that users can disable.

### 1b. Vendor defaults: who commits, pushes and merges [doc]

- **Claude Code CLI:** The system prompt reportedly says commit only when the user asks. I saw this only in third-party copies [3p, unverified as current].
  - `/ship` (official docs) commits uncommitted work, pushes, opens a PR, reviews it and "watches" it. It gives an `Esc to cancel` window before the commit and again before the push.
  - It never merges: "merge it yourself". Claude Code blocks merge, approve, auto-merge and force-push while a watch acts unattended.
  - https://code.claude.com/docs/en/ship-command.md
- **Claude Code worktrees:** `--worktree` creates `.claude/worktrees/<name>` on branch `worktree-<name>`. It auto-removes *clean* unnamed worktrees on exit and prompts when work exists. A periodic sweep removes subagent and background worktrees after `cleanupPeriodDays`. Gitignored files such as `.env` are lost on removal. https://code.claude.com/docs/en/worktrees.md
- **Claude Desktop:** worktree per session is *off by default*. It provides:
  - a diff view per session ("review modifications file by file before creating a pull request");
  - `+` line comments that go back to Claude;
  - `/code-review` cards;
  - Create PR, Auto-fix, and "Merge when ready" (squash auto-merge);
  - auto-archive on PR merge;
  - a notification when a session finishes.

  Archiving can discard uncommitted work after warning. Worktrees with changes are removed about 30 days after archive. https://code.claude.com/docs/en/desktop.md
- **Codex app:**
  - The review pane "reflects the state of your Git repository, not just what Codex edited".
  - It defaults to **Unstaged**, with Staged / Commit / Branch / **Last turn** scopes.
  - Stage and revert work for the whole diff, a file or a hunk. Inline comments become "review guidance" for the agent.
  - The docs do **not** say Codex commits by default.
  - Worktrees start in **detached HEAD**. "Create branch here" uses a `codex/` prefix.
  - It auto-keeps the 15 most recent managed worktrees and snapshots work before deleting. "Worktrees can take up a lot of disk space."
  - https://learn.chatgpt.com/docs/code-review.md?surface=app and https://learn.chatgpt.com/docs/environments/git-worktrees
- **GitHub Copilot cloud/coding agent:** pushes only to `copilot/*`, opens a PR, cannot mark it ready, approve or merge. The requester cannot approve it, and Actions need approval to run [doc via search excerpts of docs.github.com] — https://docs.github.com/en/copilot/concepts/agents/cloud-agent/risks-and-mitigations
- **Cursor Agents Window (Cursor 3, 2026):** agents run locally, in worktrees or in the cloud. Review is file-level stage/unstage/revert plus checkpoints. Forum threads complain that it is hard to see what changed per thread [3p-snippet, forum.cursor.com].
- **Aider:** **auto-commits after every edit by default**, with `/undo` and `--no-auto-commits` [doc-snippet, aider.chat/docs/git.html]. It is the main counter-example where the agent commits by default, and practitioners split on it: some prefer granular revertable history, others want to batch [3p].
- **GitButler:** Claude Code/Cursor hooks auto-sort each session's edits into virtual or stacked branches, and "each [agent] committing to their attached branches" [doc-snippet, docs.gitbutler.com]. Trigger.dev reports that the hooks model hard-wires one session to one branch and moved to a skill calling the `but` CLI [3p].

### 1c. Merge conflicts, rebase, revert and cleanup
- Vendors are moving AI conflict resolution into the review loop, but always as "propose, human accepts":
  - GitHub Desktop 3.6 can "explain the conflicting changes and suggest a resolution that you can review, accept, or edit" [doc] — https://blog.github.com/changelog/2026-06-26-github-desktop-3-6-worktrees-and-deeper-copilot-integration/
  - Cursor has "Resolve in Chat" [doc-snippet].
  - GitLab has an agent for conflicts on long-running branches [doc-snippet].
  - Claude `/ship` watches *merge the base branch into yours* to resolve conflicts, without asking in auto mode [doc].
- I found **no survey numbers** on who resolves conflicts or rebases. A dataset of merge conflicts in agent PRs exists (AgenticFlict, AIware '26, arXiv 2604.03551), but I could not read its results.
- **Revert/undo:** agent tools supply their own (Codex hunk revert, Cursor checkpoints, Aider `/undo`). In the "Don't vibe" study, only 4 of 112 participants mentioned version control *for rollbacks* [data]. Rollback via git is not the main undo path in practice. Agent-tool checkpoints are.
- **Cleanup:** handled partly by agent tools, which auto-sweep clean or old worktrees (Codex keeps 15, Claude Code sweeps). It is also a documented pain (section 3).

---

## 2. How people review agent output

### Numbers [data unless marked]
- **Sonar State of Code 2027** (1,026 developers and managers; vendor; 2026-11-12) — https://www.sonarsource.com/company/press-releases/sonar-releases-2027-developer-survey-report/
  - 39% completely agree AI code is *always* checked before it is committed, down from 48% in Sonar's January 2026 survey of more than 1,100 [3p-snippet, The Register 2026-01-09].
  - 94–96% don't fully trust AI code.
  - 53% spend more time reviewing than writing, versus 18% pre-AI. 76% generate code faster than they can verify it.
  - AI generates or significantly assists 65% of committed code.
- **LeadDev AI Code Review Report 2026** (377 engineers and leaders in the US and EU, 325 complete, fielded 2026-09-29 to 10-17; sponsored by CodeRabbit; via VentureBeat 2026-11-24) [3p reporting data] — https://venturebeat.com/technology/nearly-half-of-surveyed-engineers-and-leaders-say-the-ai-agents-that-write-their-code-also-review-it
  - 82% say developers still manually review most or all AI code before merge.
  - 47% say agents review code the agents wrote.
  - 67% say PRs grew in size, and 50% say PRs per developer rose by 25% or more.
  - 45% say review capacity is the #1 delivery bottleneck. 38% say review cycles slowed and 25% say they sped up.
  - Understanding: 26% are very confident they understand AI changes as well as human ones, 58% understand the intent but not every detail, and 11% mostly check only that it runs and passes tests.
  - 18% say reviewers have enough context to judge blast radius.
- **Faros AI "Acceleration Whiplash"** (telemetry from 22,000 developers and 4,000+ teams over two years; vendor; compares each organisation's low- and high-AI periods; 2026-04-12) — https://faros.ai/blog/ai-acceleration-whiplash-takeaways
  - Median time in review +441.5% and average +199.6%. Time to first review +156.6%.
  - **PRs merged without any review +31.3%.**
  - Incidents per PR +242.7%, bugs per developer +54%, and churn (deleted relative to added lines) +861%.
  - Task throughput +33.7%, PR merge rate per developer +16.2%.
  - "Daily PR contexts per developer" +67.4%, and in-progress tasks idle 7 or more days +26%.
  - Faros 2025 (earlier dataset) showed review time +91%, merged PRs +98% and PR size +154% [3p-snippet].
- **Agentic PRs on GitHub** (9,427 resolved agentic PRs from Claude Code, Cursor, Copilot and Codex in repos with 100+ stars; MSR '26; arXiv 2601.20106) — https://arxiv.org/html/2601.20106v1
  - 74.1% of accepted agentic PRs were merged *unmodified*.
  - Peripheral contributors merged without any CI checks 19.1% of the time, versus 11.2% for core maintainers. Core maintainers wrote a median of 3.6 review comments versus 2.0.
- **"Professional Software Developers Don't Vibe, They Control"** (Huang et al., UCSD; 13 observed experienced developers plus 99 surveyed; v2 2026-08-18) — https://arxiv.org/html/2512.14012
  - 9 of 13 observed developers reviewed the diffs: 1 in an IDE diff, 1 with `git diff`, and the rest in the agent's own UI. 3 of 13 let agents drive and verified by running the UI or tests.
  - 50 of 99 said they drive architecture and design. 31 of 99 mentioned using multiple agents.
  - Splitting work into smaller commits was described as a task where the agent "can [get] stuck and do bad things."
  - Version control was rated suitable for agents by 2 and unsuitable by 4.

### Where review happens
- **Agent app diff pane before commit:** this is now the vendors' designed default: Codex review pane, Claude Desktop Changes/diff, and Cursor Review [doc]. In the UCSD observations most reviewers used the agent UI, and only 1 used `git diff` and 1 an IDE diff [data, small n].
- **At PR time:** dominant in teams. 82% review before merge (LeadDev), and Octoverse shows agent-started PRs at 40%+ [data/3p]. Agent self-review (`/code-review`, Codex `/review`, Copilot code review) is now inserted before human PR review [doc].
- **Git GUI:** vendors are now *pitching* the Git GUI as the review surface:
  - Tower 18: `gittower working-copy` "to review the changes in a proper diff view" before commit, and open a branch's history "so a person can review the commits" [doc] — https://www.git-tower.com/release-notes
  - GitKraken: "Agent tools show you terminal output. GitKraken Desktop shows you the full code history." [doc, vendor marketing]

  I found **no usage data** showing that people actually review agent work in Git GUIs.
- **Terminal / lazygit:** I found only anecdotes [3p]. No numbers.

### Anecdotes on review fatigue [3p]
- Simon Willison (2025-10-05): with parallel agents, he can only review and land one significant change at a time — https://simonwillison.net/2025/Oct/5/parallel-coding-agents/
- Pragmatic Engineer (2025-10-30), quoting Armin Ronacher: "only so much my mind can review" — https://blog.pragmaticengineer.com/new-trend-programming-by-kicking-off-parallel-ai-agents/
- Addy Osmani (2026-04-07) names "comprehension debt" and the "ambient anxiety tax". Under load, reviewers accept output without careful checking. He recommends about 3–4 threads — https://addyosmani.com/blog/cognitive-parallel-agents/
- Amazon (March 2026): reports say senior sign-off is required on AI-assisted changes after outages. Amazon disputed the scope [3p news, e.g. https://www.techradar.com/pro/amazon-is-making-even-senior-engineers-get-code-signed-off-following-multiple-recent-outages].

---

## 3. Parallel work in practice

**Numbers [data]**
- Stack Overflow pulse, April 2026: 69% single agent, 17% multiple specialised agents, 16% multiple coordinated agents.
- Daily coordination/monitoring burden: 54% for single-agent setups, 85% for multiple specialised, 77% for coordinated.
- "Don't vibe": 31 of 99 mention multiple agents, 17 of 99 for parallelising tasks. Observed participants assigned about 1.8 steps per prompt.

**Anecdotes on counts [3p]**
- Practitioner guides cluster at 2–5 sessions.
- Claude Code's creator reportedly runs 10–15.
- Superset says 5–7 is reliably manageable.
- Osmani recommends 3–4 at most.

**Pain points, mostly [3p] with vendor acknowledgement [doc]**
1. **Agent waiting unnoticed / "is it done?"**
   - A Product Hunt post: "an agent silently waiting 40 minutes for approval", 11 tabs, no clear way to tell whether a feature was done — https://www.producthunt.com/p/wrangler/how-many-coding-agents-do-you-run-in-parallel-and-what-breaks-first
   - Commenters on CrewTower (Indie Hackers) report noticing waiting agents about 20 minutes late.
   - Vendors respond with OS notifications (Claude Desktop [doc]) and GitKraken's Agent Sessions View showing running / waiting for input / done [doc]. GitKraken's own framing: "how do I run more than one at a time without losing my mind?" — https://www.gitkraken.com/blog/youre-running-agents-your-tooling-is-still-catching-up (2026-04-16)
2. **Context reload on return:** Osmani says the cost is recovery time, and trust must be recalibrated per thread [3p]. Faros reports daily PR contexts per developer +67% [data, vendor].
3. **Stale worktrees and disk:**
   - Codex docs warn that worktrees take a lot of disk and cap them at 15 [doc]. Claude Code sweeps them [doc].
   - Anecdotes: "15 forgotten worktrees consuming gigabytes"; a Laravel app reaching 9.9 GB across 10 worktrees; 20 stale worktrees after 3 weeks [3p-snippet].
   - A Claude Code issue (May 2026) titled "Agent worktrees are never cleaned up, silently consuming disk space" [3p-snippet].
   - GitKraken 12.4 (2026-08-10) removes worktree, branch and upstream together on PR merge, because branch deletion is blocked while a branch is checked out in a worktree [doc] — https://www.gitkraken.com/blog/every-ai-agent-you-add-leaves-something-behind-to-clean-up
4. **Isolation leaks:** worktrees isolate files, not ports, services or `.env`. This explains `.worktreeinclude` in both Claude Code and Codex [doc]. Shared ports and merge conflicts are where the pattern breaks [3p].
5. **Naming / "which worktree was that":** agents name things for you:
   - Claude Code: `worktree-<name>` or random names such as `bright-running-fox`.
   - Codex: detached HEAD, then `codex/`.
   - Copilot: `copilot/`.

   I found no study of this. The exact phrases had no search hits. I treat it as plausible, not evidenced.
6. **Cross-tool fragmentation:** running Claude Code and Codex in the same day means the transcripts are not even in the same tool [3p-snippet]. GitKraken 12.4.1 tracks Claude Code, OpenCode and Codex sessions [doc-snippet].

---

## 4. What people still use a Git GUI / IDE source-control panel for

- **Evidence of what they stopped using:** none quantitative. No survey I found asks about GUI-client usage before and after agents.
- **What vendors are doing [doc]**, which reveals where they think demand is:
  - **GitKraken 12.0 (2026-04):** Agent Sessions view, agent launch from an integrated terminal, worktrees on the commit graph. 12.4 (2026-08) adds "see every agent, approve every change" and teardown of merged worktrees. 12.4.1 tracks Codex sessions. Kepler (private preview) is an agentic dev environment.
  - **GitHub Desktop 3.5 (2025-06):** Copilot commit messages GA. **3.6 (2026-06-26):** worktrees ("handy alongside coding agents, which often spin up worktrees"), AI merge-conflict help, model picker and BYOK, and commit messages that read `AGENTS.md`.
  - **Tower 16 (Mac spring 2026, Windows about November 2026):** AI commit messages and a redesigned Working Copy view. **Tower 18 (2026-10-06):** an agent skill "show me this in Tower", `gittower working-copy/status` for review before commit, and branch history with the fork point to review the agent's commits.
  - **GitButler 0.16+:** an Agents tab with agents committing to virtual branches.
- **Inference:** Git-GUI vendors are converging on three roles: (a) a better diff and review surface than the agent's terminal; (b) worktree and session visibility plus cleanup; (c) AI commit messages. None of them is removing staging. They layer AI on top of it.

---

## 5. Git history's role

- **Agent commits are bigger and feature-heavy [data]** (Robbes et al., 128,018 GitHub projects, Jan 2025–Feb 2026; arXiv 2601.18341v2, revised 2026-04-08) — https://arxiv.org/html/2601.18341v2
  - Agent adoption is detected in 22–29% of active projects.
  - Lines added per commit: median 31 for AI-assisted versus 11 for humans. Third quartile 114 versus 41.
  - Commits over 1,000 lines are about 2× more frequent. Commits touching more than 20 files are 30% more frequent.
  - Claude commit types: feat 35.7%, fix 29.9%, docs 10.9%. Human commits in prior work were mostly chore at 31%.
  - Squash merges blur attribution.
- **PRs are bigger:** 67% say PRs grew (LeadDev). Faros 2025 reported PR size +154% [3p-snippet]. GitClear reports rising copy/paste and churn, with copy/paste at 15.7% of changed lines in H1 2026 [3p-snippet, vendor].
- **Message quality:** the agents now write conventional, verbose messages. 65% of sampled Claude commits matched Conventional Commit prefixes [data]. I found no study saying agent messages are *worse*. Complaints focus on size and granularity, not text.
- **Checkpoint commits:** Aider commits every edit, and some practitioners prefer one clean commit over 15 granular ones that need squashing [3p]. Claude Desktop "Merge when ready" requests **squash** merges by default [doc], which pushes granularity concerns to PR level.
- **Reading history to understand agents:**
  - Tower 18 explicitly supports reviewing an agent's commits on a branch since its fork point [doc].
  - Entire.io stores agent session transcripts as checkpoints linked to commits on a side branch [doc-snippet] — https://docs.entire.io/guides/checkpoints/overview
  - "Agent Note" (git notes for the "why") [3p].
  - No data shows people read history more often. The evidence is vendor bets plus the logic that agent work arrives as commits and branches you did not watch being made.

---

## 6. Counter-evidence: where manual git still dominates

- **Majority resistance in 2025:** 58.7% did not plan to use AI for committing and reviewing, and 37.9% did not plan to use agents at all (Stack Overflow 2025) [data]. By 2026 adoption had jumped (59% agent use, 37% daily), but 63% still rarely or never let agents run on autopilot. **60% block unapproved system changes** [data].
- **Code review is the least-delegated task:** only 43% are ready to fully delegate it, versus 75% for tests (JetBrains 2026) [3p secondary].
- **Experienced developers keep control:** 11 of 13 observed controlled design. Business logic, decision-making and security-critical code are rated unsuitable for agents [data, UCSD]. Anthropic engineers fully delegate 0–20% of their work [data].
- **Enterprise and regulated settings:**
  - Governance guidance puts `git push` behind "ask", forbids pushes to protected branches, and requires human approval gates [3p, vendor and blog templates].
  - GitHub's own agent cannot approve or merge [doc].
  - Claude `/ship` can be disabled by managed settings, and a `git push` deny rule stops it [doc].
  - Amazon's reported senior sign-off rule after outages [3p news].
  - I found no regulator-level rule.
- **Commit as checkpoint:**
  - Sonar data shows the "always verify before commit" share *falling* from 48% to 39% [data/3p]. That means many people still treat the commit as the verification gate, and it is eroding.
  - Reasons people commit manually: batching related changes and staying aware of the code. Pragmatic Engineer's author hand-edits small changes to stay aware of the codebase [3p].
  - The 46% who report reduced code ownership (JetBrains 2026) [3p] are a risk group, for whom an explicit commit step may be a deliberate ownership ritual.
- **Productivity is contested:** METR's 2025 randomised trial found a 19% slowdown. Its 2026 follow-up estimates −4% to −18% with CIs including zero, plus selection bias [doc-snippet, metr.org 2026-02-24]. Faros: throughput up but incidents and bugs per developer up sharply [data, vendor].

---

## 7. Direct answers

### 7a. Task → who does it

| Task | Status (late 2026) | Confidence | Best sources |
|---|---|---|---|
| Writing code / commit *content* | **Mostly delegated** (about half or more of code) | High | JetBrains 2026 [3p-snippet]; Sonar 2027 [data]; Octoverse 2026 [3p-snippet]; Robbes et al. [data] |
| Writing commit messages | **Mostly delegated** whenever the agent or `/ship` commits; GUIs add AI messages (GH Desktop, Tower 16) | Medium (no usage %) | Claude `/ship` docs; GH Desktop 3.5/3.6; Tower; 65% Conventional-Commit share [data] |
| Deciding *when* to commit / the commit as checkpoint | **Mixed, leaning human.** Agents commit on request; Aider is the exception. "Always verify before commit" fell from 48% to 39% | Medium | SO 2025 (58.7% won't use AI for commit/review); Sonar 2026/2027; vendor defaults |
| Staging / selecting files and hunks | **Mixed.** Codex exposes hunk staging in its review pane; `/ship` commits everything uncommitted ("delete or stash what you don't want"). Most agent flows skip selective staging. | Medium-low (inferred from docs) | Codex review docs; `/ship` docs |
| Creating branches | **Mostly delegated / automatic** (`worktree-*`, `codex/*`, `copilot/*`) | High (docs) | Claude Code, Codex and Copilot docs |
| Creating worktrees | **Mostly delegated / automatic** in agent apps; manual in CLI setups | High (docs), medium (practice) | Claude Code and Codex worktree docs; GH Desktop 3.6 |
| Pushing | **Mixed.** One command inside the agent (`/ship`, Codex push); often behind "ask" in enterprises | Medium | `/ship` docs; governance templates [3p] |
| Opening PRs | **Mostly delegated where agents are used** (>40% of GitHub PRs agent-started) | High for GitHub | Octoverse 2026 [3p-snippet]; Copilot agent docs |
| Reviewing | **Still human, increasingly AI-pre-reviewed.** 82% review most or all AI code before merge; 47% let agents review agent code; only 43% ready to fully delegate; PRs merged without review up 31% | High (multiple sources) | LeadDev 2026; Faros 2026; JetBrains 2026; SO 2025 |
| Merging into main | **Still human** (Copilot cannot merge; `/ship` "merge it yourself"; auto-merge needs opt-in) | High (docs) | Copilot, Claude docs |
| Resolving merge conflicts | **Mixed / moving to agent-proposes, human-accepts** | Low (no usage data) | GH Desktop 3.6; Cursor; `/ship` watch |
| Rebasing / history rewriting | **Still human or avoided**; agents are told never to amend or force-push; splitting commits is hard for agents | Low-medium | `/ship` blocks force-push; UCSD S16 quote; GitGoodBench exists [3p-snippet] |
| Reverting / undoing agent changes | **Mixed. Agent-tool checkpoints and hunk revert dominate before commit**; git revert after commit is human | Medium-low | Codex review docs; Cursor checkpoints; Aider `/undo`; UCSD (4/112 mention rollbacks) |
| Cleaning up branches / worktrees | **Partly automated by agent tools, but a recognised pain**; leftovers are common | Medium | Codex (keep 15), Claude sweep docs; GitKraken 12.4; disk anecdotes [3p] |

### 7b. Should a companion client open to review of fresh agent work rather than a staging/commit screen?

**For:**
- Review is the bottleneck on every dataset found (Faros, LeadDev, Sonar, JetBrains, practitioners).
- The agent vendors themselves made review the primary surface. Codex defaults its pane to *Unstaged changes = review*, and Claude Desktop's Changes card is a review diff with comments.
- 82% still review before merge, so review demand is universal, while staging demand is not.
- Most agent work arrives either as uncommitted changes in a worktree or as commits on an agent branch. Both are "review" objects.
- Git-GUI incumbents (Tower 18, GitKraken 12.x) are pivoting exactly here, which validates demand. They are also competition.

**Against:**
- The agent app already provides an in-context review pane with the key affordance this client lacks: **comment → agent fixes it** (Codex, Claude Desktop).
  - A separate client that opens to review competes with that pane.
  - It must offer something extra: a cross-session/cross-repo queue, a better diff, history since the last look, and visibility into worktrees the agent UI hides.
  - Without a way to send feedback to the agent, review in the companion is a dead end, so a hand-off ("Open in Claude/Codex/T3") is essential.
- Only 26% are very confident they understand AI changes. Some reviewers check only tests (11%). A review-first screen must help triage (file list, risk, size) rather than present a wall of diff. PRs are 67% bigger.
- In team settings, review happens at PR time on GitHub. A desktop client's review is the *pre-PR* review, which Sonar shows is eroding (48% → 39%).

**Verdict:** Yes, open to **"what changed that you haven't looked at yet"**: uncommitted agent changes plus new agent commits, grouped by repo/worktree/session. Keep the commit action *on* that review screen as the natural "accept" step, rather than a separate staging screen.

### 7c. Should manual commit be secondary?

**Yes for the *staging mechanics* and the *message*:**
- Agents and `/ship` write messages. GUIs auto-generate them.
- Hunk staging appears mainly as an *accept part of the agent's work* tool, which is a review action.

**It would be a mistake if:**
1. The commit is the user's only review checkpoint. For people who don't use PRs (solo or local repos, which describes this client's target), "commit = I accept this" is the gate. Removing or hiding it removes the moment of acceptance. Sonar shows that gate already eroding.
2. The agent tool doesn't commit by default. Claude Code and Codex both leave commits to the user unless asked, so uncommitted agent work piles up in worktrees. A one-click "accept & commit" is then the *main* path to finish the loop, not a secondary one.
3. Enterprise or regulated users or ownership-conscious developers deliberately commit themselves. This group is a majority in 2025 surveys, and JetBrains 2026 reports 46% with reduced ownership. Commit must remain obvious and one click away.
4. Partial acceptance is needed: hunk or file revert and stage when the agent did too much. Commits over 20 files are up 30%.

**Recommended framing:** commit isn't a mode or screen, it's the *verb at the end of review* ("Accept & commit", AI message, editable). Staging granularity is progressive disclosure.

### 7d. Should history get more prominence?

**For:**
- Agent work increasingly arrives *already committed*: Aider and GitButler auto-commit, `/ship`, Copilot branches, and Codex "Create branch here".
- More than 40% of GitHub PRs are agent-started, so they come as commits on a branch.
- Agent commits are about 3× larger.
- Vendors (Tower 18 "review the commits an agent made" from the fork point; Entire's session↔commit checkpoints; GitKraken's "full code history" pitch) bet on history as the review object.
- Faros shows PRs merged without review up 31%. After-the-fact review is how you catch what slipped through.
- "What happened since I last looked" maps directly onto the parallel-session pain (agents finishing while you were elsewhere).

**Against / caution:**
- There is no data that users read history more.
- Classic history (graph, blame, log browsing) is not what's needed. What's needed is a **per-branch / per-session "agent's work since fork/last seen"** view, which is effectively review again.
- Squash merges (the Claude Desktop default) collapse that history, so after merge the fine-grained story is lost.
- Big agent commits make commit-by-commit reading less useful than a combined diff.

**Verdict:** Give *unseen agent commits* first-class prominence, merged into the same review queue as uncommitted changes. Keep the full graph and log as secondary.

### 7e. Top 5 moments where people lose time or context (ranked by strength of evidence)

1. **Reviewing: too much, too big, not enough context.** Strongest evidence:
   - Faros 22k-developer telemetry: median review time +441%.
   - LeadDev n=377: 45% say review is the #1 bottleneck; 67% say PRs grew; 18% have enough context.
   - Sonar n=1,026: 53% spend more time reviewing than writing; 76% generate faster than they verify.
   - JetBrains 2026: 58%.
   - Plus consistent practitioner testimony.
2. **Feedback round-trips after review: correcting and rewriting agent output.**
   - JetBrains 2026: 42% spend more time correcting.
   - SO 2025: 66% cite "almost right, but not quite" [3p-snippet].
   - UCSD: modified output "about half the time" (mean 3.0/5); agent revised in 8 of 13 observed sessions.
   - Faros: work restarts +13.8%.
   - Vendors built "comment on diff → agent fixes" (Codex, Claude Desktop), which shows this loop is central.
3. **Context switching and returning to a session.**
   - Faros: daily PR contexts per developer +67%; idle in-progress tasks +26% [data, vendor].
   - SO pulse: multi-agent setups need daily coordination 77–85% of the time, versus 54% for single-agent setups.
   - Osmani and Willison on reload cost.
   - Evidence is moderate: telemetry exists but is indirect.
4. **Discovering that an agent finished, stalled, or is waiting for input.**
   - Product Hunt and Indie Hackers anecdotes: 20–40 minute delays.
   - Vendors responded: GitKraken status view; Claude Desktop notifications.
   - GitKraken: agents can "silently error out".
   - Anecdotal plus vendor acknowledgement; no measured data.
5. **Finishing and cleanup: stale worktrees and branches, disk, lost `.env`/untracked work on removal.**
   - Vendor docs explicitly warn and auto-sweep (Codex cap of 15; Claude Code sweep and 30-day archive deletion; work-loss warnings).
   - GitKraken 12.4 built teardown.
   - Disk anecdotes and a Claude Code issue.
   - Ranked last only because the evidence is anecdotal and vendor-side; severity per incident is high (the user's own SSD incident fits this pattern).

*Not ranked for lack of evidence:* "which worktree was that" naming confusion; merge conflicts *between* parallel agents. Both are plausible and mentioned in guides [3p], but no data.

---

## 8. Biggest uncertainties
- **No dataset separates "who types `git commit`/stages/pushes" from "who reviews".** Stack Overflow merges them, and no 2026 primary I found asks about git operations specifically.
- **Several headline 2026 numbers were seen only via search excerpts or secondary sources** (JetBrains 47%, Octoverse 40%+, the SemiAnalysis 4%). JetBrains and github.blog pages blocked or redirected my fetches. Verify them before quoting externally.
- **Vendor bias:**
  - Faros, Sonar, CodeRabbit/LeadDev and GitClear sell review or quality tooling.
  - GitKraken and Tower sell Git GUIs.
  - Anthropic and OpenAI sell agents.
- **Sample skew:** Stack Overflow and JetBrains respondents skew professional and team-based. The target user (solo, many local repos, heavy parallel agents) is a minority segment ("agentic coders" ≈31% in JetBrains 2026), for whom PR-centric findings may not apply.
- **No evidence either way** on whether Git-GUI usage rose or fell with agents, or whether people read history more.
