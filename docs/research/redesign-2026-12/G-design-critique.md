# G. Design critique: layout D ("work list")

Reviewer role: adversarial design critic. Date: 2026-12-10.
Method: I drove the prototype (`go2.sh D` and `go2.sh A`, runs `gD0` to `gD10` and `gA0` in `scratchpad/runs/`), read `prototype.js` and `fixture.js`, and checked them against AGENTS.md, REDESIGN-HANDOFF.md, CONCERNS §1, FEATURES §1.4/1.5/1.9/1.10/6 and research reports E and F. I ran no git commands.

Bottom line: D gets the core idea right. One review surface per checkout, measured against the base, with reviewed marks keyed to blobs and opening kept separate from switching, beats A. But D ships that idea inside **the three-pane layout the owner already rejected**, at **33 interactive controls on launch**. It also adds three AI and network features that cross the "companion" line as written, and it lets the user commit or switch branches **under an agent that is still writing**. Most of the fixes are cuts, not additions.

---

## Ranked change list (most important first)

| # | Change | Why | Evidence |
|---|---|---|---|
| 1 | **Collapse the sidebar to the rail by default, and give the header a real `repo · branch ▾` picker whose first section is the same Recent work list.** Remember the user's last sidebar choice. Show the sidebar expanded only on first run and after an absence of more than 8 h, as a morning catch-up. | D's default is sidebar + file list + diff: three panes, and the owner archived exactly this as "too much on screen". With the rail collapsed, D can switch repository **only** through Ctrl K, because the repo name in the header is plain text. | gD0: 33 interactive chrome controls vs 14 for A. gD2 (collapsed): the header shows "api-server" as plain text with no picker. CONCERNS §1 "collapsed sidebar by default". |
| 2 | **Turn "Ask Claude to review" into a hand-off: "Ask T3 Code / Claude / Codex to review" opens the tool in that folder with a review prompt pre-filled.** Do not show findings inline in v1. | FEATURES §1.10 lists "AI review" as **out** by name. Every agent tool already ships a reviewer (Codex `/review`, Grok Agent Review, T3 PR review, Claude). D also runs **Claude** on a **T3** checkout, because `writer()` maps T3 to Claude. The hand-off keeps the owner's "AI reviewing" steer and stays inside §6 rule 2. | gD3: the T3 checkout shows "Claude flagged 2". B §1–5, line 193 matrix. FEATURES §1.10. |
| 3 | **Gate writes on "settled".** When a checkout changed less than 90 s ago (or `claude agents --json` / `t3 thread list --json` reports working), disable Commit, Push and Switch branch. Replace them with "T3 Code is still writing · last change 4 s ago" and offer "Commit anyway" in the menu. | In D, the busy checkout shows "changing now" next to an enabled **Commit 1 file**, **Push 4** and a branch menu offering "Switch this folder to another branch". That captures half-written files and moves HEAD under the agent. It is the "never fight the agents" rule in practice, not only lock hygiene. | gD1, gD4. AGENTS.md "Never fight the agents". F §2.3 (state sources). |
| 4 | **Make the primary button follow review state.** While anything is unreviewed, the primary is **"Next file"** or **"Mark reviewed and next"**. Commit or PR becomes primary only when To review = 0, or appears as "Open pull request · 3 not reviewed" in neutral styling. | D offers **Open pull request** as the big blue button on a checkout with 3 of 3 commits unreviewed, with **Push 3** in the header as a second path to the same push. The design claims "review first" but nudges "ship first". | gD9. |
| 5 | **Remove rows that have nothing to review from Recent work.** That means the pinned "main 2 days / main 4 days / main 12 days" rows and the "Show N more, nothing to review" folds. Clicking a repository header opens its main folder. | 4 of 14 launch rows (29%) carry no work. "Show 8 more" opens 8 stale, merged rows (gD7) that belong in Free up space, not in a review list. | gD0, gD7. |
| 6 | **Use a flat list, sorted by "first became unreviewed", with the repository as the row's first token. Group by repository only when one repository has 4 or more rows.** | Measured: 10 active checkouts in 24 h across 6 repositories. A grouped list spends 6 header rows on 10 items. Sorting by *last activity* reorders rows while the agent writes, and moves whole repository groups. | Machine scan in the brief. `workRepos()` sorts by `c.last`. |
| 7 | **One row = one line, one unit.** Label = branch with the tool prefix and random suffix removed, truncated in the middle. The right side shows the age and a tool glyph. The second line appears on hover or selection only. Count **files** to review (the same number as the Review tab), not "N uncommitted · N commits". | Rows wrap to 3 lines at 288 px ("claude/checkout-error-states-a3f2"). The tool appears twice (the `t3/` prefix plus "T3 Code"). The row says "1 uncommitted · 2 commits to review" while the tab says "Review 5". | gD0, gD1. Median branch length is 31 characters. |
| 8 | **Never let "to review" silently expire.** Past the 3-day horizon, unreviewed *committed* work becomes quiet: it goes under Other repositories, unbadged. *Uncommitted* work older than 3 days goes into one line, "Unsaved work in 4 folders", that links to Free up space → Review. Add "Mark all reviewed" per checkout and per repository. | Today docs-site, with an uncommitted file 3 days and 2 h old, disappears from Recent work. Tool cleanup deletes such folders (Codex keeps 15; Claude deletes archived worktrees after about 30 days). A badge that never reaches 0 trains users to ignore it. | fixture `docs-main`. E §2(b). FEATURES §1.8. |
| 9 | **Treat PR features as opt-in v1.2, read-only.** No background PR polling across all repositories. Do not show cloud-agent PRs with no local folder as rows in v1. "Open pull request" calls `gh pr create` on click only, and only when `gh` is installed and authenticated. | Item 6 needs enumerating PRs on GitHub for 168 repositories in the background, plus fetching remote diffs. That is network activity and rate limits, and it turns the app into a GitHub PR client. FEATURES §1.9 has PR status as v1.2 via `gh`. Agents already create PRs (Claude Desktop "Create PR", T3 `?pr=`, `/ship`). | gD8. B line 49, 193. FEATURES §1.9. |
| 10 | **Fix the switching dead end.** The branch menu says "13 other branches … are open in their own folders. Open them from the list on the left", but the list hides most of them and is gone when collapsed. List them (search + top 8 by activity) in the menu, as A does. Hide "Switch this folder" for agent worktrees; offer it only for the main folder. | At 76 checkouts this reads "75 other branches … open them from the list on the left", and the list shows 5. | gD4. `branchLayer()`. |

---

## 1. Rule violations and scope risks

| Item | Real violation? | Smallest change that keeps the AI-first steer |
|---|---|---|
| **"Ask Claude to review" with inline findings** | **Yes, as written.** FEATURES §1.10: "AI review, diff summaries, risk scores" are out; commit messages are "the one sanctioned AI feature". It is also a spec conflict: §1.5 says the CLI runs "with no tool use", but a useful review must read surrounding files, so it needs read tools and a much longer, costlier run (tens of seconds to minutes, on the user's subscription, with nondeterministic results). The tool choice is wrong too: T3 checkouts get Claude. | Make it a hand-off: "Ask \<tool that made it\> to review" opens the tool in that folder with `/review` or a review prompt plus the diff scope pre-filled. Findings come back where the agent lives. If the owner explicitly wants inline findings later, the owner should amend §1.10 first. Then: user click only, the same tool as the checkout, the same one-time disclosure as AI commit, and findings stored as hashes or line anchors with no code copies. |
| **AI-written PR title and description, plus push** | **No**, if it stays on click through the user's CLI and `gh`. It is the same pattern as AI commit. | Keep it, but make it the primary action only once the work is reviewed (change 4). It requires `gh`; without it, show "Push only" and "Open on GitHub to create". |
| **PR status / checks shown on rows** | **Strained.** Background network calls for every row conflict with "lightweight". FEATURES §1.9 puts this in v1.2. | Show status only for the *open* checkout, fetched on open and on Fetch; no polling. Rows show only `PR #18` from a cached value. |
| **Cloud-agent PRs with no local folder as rows** | **Scope creep.** Reviewing them needs the remote diff (API or fetch), and a fetch *writes* refs into the user's repository. Notes have nowhere to go except GitHub comments, which is posting publicly on the user's behalf. This makes the app a PR review client. | Cut from v1. Later: one "Pull requests from cloud agents (3)" line that opens GitHub. |
| **Commit / Push / Switch branch on a checkout that is "changing now"** | **Yes, in spirit.** "Writes only on a user click" is met, but "never fight the agents" is not. Committing mid-turn races the agent's own `git add`/commit, can hit `index.lock`, and moves HEAD under the agent. | Settled gate (change 3). |
| **"Commit" as primary in agent worktrees whose tool commits itself** | **Risky.** T3, Claude Desktop and Codex all have their own commit and PR flows (B matrix row 6). Committing in the app diverges from what the agent expects. | In linked agent worktrees, make the default next step "Send notes to \<tool\>" when notes exist; otherwise Commit. In the main folder, Commit stays primary. |
| **Notes → "Send N notes to \<tool\>"** | **No**, this is §1.4 v1.1 moved into v1. That is fine, and it is the strongest AI-native piece. | Keep. The note sits on the line, the button sits in the header, and the prompt is pre-filled but never auto-sent (Claude CLI 5,000 characters, T3 8,000; F 5b/5d). |
| **"Open in T3 Code" on a main folder no tool made** | Minor: the default is guessed. | Default to the tool used last in that repository; otherwise show a neutral "Open in ▾". |

## 2. Clutter audit

Counted from the prototype's own control list at 1440×860. Content (file rows and diff lines) is excluded.

**D, launch (gD0), sidebar open: 33 interactive chrome controls, about 45 chrome elements including labels.**
- Header (7): repo name (text), branch chip, "Main folder" label, Push 1, Open in T3 Code, ▾, Commands with the Ctrl K hint.
- Sidebar (23 controls, about 60 text fragments): "Recent work", Hide sidebar, 4 repository headers with counts, 14 work rows (each with a dot, name, age and a second line), "Show 8 more", "Other repositories 24", Settings.
- List pane (9): 3 tabs with a count, "To review 2", Ask Claude to review, "Uncommitted" heading, Commit, ▾, and the permanent caption "Claude writes the message. You can edit or undo it afterwards."
- Diff header (5): path, +/−, Mark reviewed, "Uncommitted" banner, and the permanent hint "Click a line to leave a note for T3 Code".

**D, sidebar collapsed (gD2): 14 interactive controls, about 19 elements.** That is the same as A.
**A, launch (gA0): 14 interactive controls, about 17 elements.** Picker, Push, Open in, Commands, What's new, AP tile, Expand, Settings, 3 tabs, Commit, Write message myself, Mark reviewed.

Neither meets the ≤12 target. D's default is **2.4× A**. It also has two competing focal points: the bold unread list in the sidebar and the diff, both with blue dots.

**Does D repeat the three-pane mistake? Yes.** Sidebar + file list + diff, open by default, is the v0.2 layout the owner called too much on screen and archived. The only difference is the content of the sidebar.

**Cut or move:**
- Tier 2 (hover/selection): the second line of each row; Mark reviewed (show it in the file row on hover, plus the `V` key); the "Click a line to leave a note" hint (show it once, then remove it); the commit caption (show it in a tooltip, or once).
- Tier 3: "Ask \<tool\> to review" (Open-in menu and palette); "Main folder" label (tooltip on the branch chip); the Ctrl K hint text (keep a search icon).
- Remove: the empty main rows and the "Show N more, nothing to review" folds; the duplicate Push when a PR action is primary; the repository count badges when grouping is flat.
- Result with the sidebar collapsed: picker, branch chip, Sync, Open in ▾, Commands, rail (Recent work with badge, Settings), 3 tabs, one primary + ▾. That is **11**.

## 3. Failure cases at real scale, with git-only knowledge

| Case | What D does now | Rule |
|---|---|---|
| **76 checkouts in one repository** | The fixture has only 15 in storefront. At 76, every fresh row is listed under one header, which floods the sidebar, and the "Show N more" fold holds about 60 rows. The branch menu points to "the list on the left". | Show at most 5 rows per repository in Recent work, then "+N more with changes in storefront", which opens the picker filtered to that repository. The fold "nothing to review" is removed (change 5). |
| **48 active checkouts in a week** | The 3-day horizon shows about 25. At two lines each (about 50 px), that is 1,250 px of sidebar: it scrolls, and the "Other repositories" entry falls below the fold (already off screen in gD0). | Recent work = unreviewed **and** activity in the last 3 days, capped at 12 rows. Overflow goes to "+N older", sorted the same way. Keep "Other repositories" pinned to the bottom of the sidebar, not in the scroll. |
| **First run (everything unreviewed)** | Every checkout's whole branch-vs-base diff is "to review". Long-lived branches show hundreds of commits; the badge shows 25+. | FEATURES §1.3 already says commits older than 24 h start as reviewed and uncommitted work shows as current. Apply that per checkout. Also cap "commits to review" at 20 per checkout with "+N earlier" behind a fold, and offer "Mark all reviewed" once, in an empty-state banner. |
| **Agent still mid-edit** | "changing now" is shown, but every write action stays enabled. Reviewed marks flip back to "Changed since you reviewed it" every few seconds while the agent rewrites a file. | Settled = no write events for 90 s in tracked paths. Use `claude agents --json` / `t3 thread list --json` when present (F #10). While unsettled: keep the row's place, show a live dot, disable writes (change 3), and do not reopen the "changed since you reviewed" state until the checkout settles. |
| **Detached checkouts (37 measured)** | "Detached · 9f3c2a1 · folder 4e1b": two hex strings, unreadable. | Label = latest commit subject or, when uncommitted, the most-changed file ("Codex · coupon.ts and 1 more"). Use the session title from Claude/T3 JSON when available. Folder hex appears only in the tooltip. |
| **Long, shared-prefix branch names (median 31 characters)** | Rows wrap to 2–3 lines. End-truncation would remove the distinguishing tail (`checkout-flow-redesign / -tests / -copy / -spike`). | Remove the tool prefix (the tool glyph replaces it) and random suffixes (`-a3f2`, 8-hex). Truncate in the middle, keeping the last word. Show the full name on hover. One line per row. |
| **Rows reordering under the user** | Repositories and rows sort by `last`, so any agent write moves the row (and its whole repository group) to the top while the user is reading or about to click. | Sort by *the time the item became unreviewed*. Freeze order while the pointer is over the sidebar or within 2 s of a click. Show new items as a "2 new" pill at the top; they enter on click or on window refocus. Never move the selected row. |
| **Stale "to review" items** | Unreviewed items silently leave Recent work after 3 days. Unsaved work leaves with them. | Change 8: committed → quiet; uncommitted → "Unsaved work" line → Free up space Review tier. The badge counts only Recent work. |
| **Two checkouts on the same commit** | The fixture shows "folder a07c" vs "folder 4e1b". | When labels collide, add the difference in work ("2 files" vs "no changes") before falling back to the folder. Hide the no-change one (change 5). |
| **Duplicate repository names** | "web-app in D:\Projects": works. | Keep it. |

## 4. The strongest alternative: "calm checkout + inbox picker" (A, upgraded)

- **Screen:** A's two panes (file list + unified diff) with D's **Review tab** (base-relative, reviewed marks, committed groups, "changed since you reviewed it").
- **Header:** one `repo · branch ▾` picker. Its first section is **Recent work**: a flat list, one line per row, repository first, sorted by first unreviewed, at most 12 rows. Then "All repositories" and search. Ctrl R opens it; `N` jumps to the next unreviewed checkout.
- **Rail** (always): a Recent work icon with a count, Settings. Expanding it docks the same list as a sidebar (opt-in, remembered).
- **After the last file is reviewed**, the footer offers "Next: web-app · nav-polish →" next to Commit / Send notes. This gives queue flow without a queue screen.
- **AI:** commit and PR through the CLI on click, review as a hand-off.

**When it beats D:**
- with the owner's measured load (about 10 active checkouts per day), a 12-row popover holds everything;
- for every user who reviews 1–3 checkouts at a time;
- on 1366-px laptops, where D's diff shrinks to about 760 px;
- on the owner's stated preference (rail by default, calm single focus);
- it meets ≤12 controls (about 11).

**When D beats it:**
- morning catch-up across 6–9 repositories, where ambient awareness of other agents' activity matters;
- comparing sibling checkouts of one repository (storefront-like);
- first-time users, who under-discover a picker (F §2.4: hidden navigation is used 27% vs 48% for visible navigation, on first use).

Hence change 1's compromise: sidebar expanded on first run and after an 8 h absence, collapsed otherwise.

**Another option, flat cross-repo queue with no sidebar (layout C):** best for pure triage, worst for "where am I". It loses the 5-second orientation test once inside an item, and it duplicates the per-host inboxes of VS Code Agents and T3 (E §2a). I would not choose it.

## 5. Things D gets right (keep them)

- One base-relative review per checkout that survives the agent committing, verified with blob IDs in a disposable repository. This is the product's real differentiator; no agent tool has viewed-tracking for local work (B line 213).
- Opening a folder never changes a branch; the branch chip is the only place that switches.
- Commits shown by subject as groups in the review list.
- Notes on diff lines → "Send N notes to \<tool\>" as the main hand-off.
- AI-first commit as a single split button with no text fields.
