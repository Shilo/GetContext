# Concerns, open questions, and to-dos

*The single place for what is unresolved. Updated 2026-12-12. [TODO](../TODO.md) tracks outstanding work. When an item is resolved, move the decision into [PROPOSAL.md](PROPOSAL.md) or [FEATURES.md](FEATURES.md) and mark it done here.*

The [workflow audit](design/WORKFLOW-AUDIT.md) addresses incomplete summaries, late results crossing checkouts, missing commit ownership, outdated findings, note preview drift and intermediate staged text reaching a working-file draft. Verify the first-run choice, list threshold, focus after row removal, highlights, Narrator and display scaling with people. The cost of restoring a visible diff remains open. [Measurements](STATUS.md#workflow-audit-december-12-2026)

---

## 1. Visual clutter and cognitive load: can it be simpler without losing function? **(participant testing open)**

**Review all (2026-12-25).** [One visible control was added](PROPOSAL.md#review-all-2026-12-25): "Reviewed all", above To review, only while there is something to review. The line it stands in lost the words "Folders" and "Files to review" and says only "Last 3 days". The checkbox on a folder shows only under the pointer or the focus. In exchange the rows that only waited for a push fold into one line. The risk is a click that hides work nobody read. Undo stays in the message until it is closed, a file that changes again comes back, and both the open folder and its history still show everything. Watch whether people find the folder's checkbox, and whether they expect "Reviewed all" to do something to their files.

**Readable review (2026-12-23).** [The sidebar now lists the open folder's changed files](design/READABLE-REVIEW.md), which reverses "no permanent file list". It adds content and no control: the list is one Tab stop, takes no new column and goes with the sidebar. The cost is real: with a dozen files it fills over half of the sidebar's height and pushes other folders down, and four counts are in view. Watch whether people still notice work in other folders. Each file's Reviewed checkbox is always visible, where the button used to appear on hover. In return the `@@` rows, most of the tint and the word "unread" are gone.

**Everyday Git (2026-12-22).** Branches, discard, set aside, merging, conflicts, history actions, publishing and repository setup added **one** always-visible control: the branch name became its own menu button. The desktop fixture now has 14 controls expanded and 12 collapsed. It earns its place because switching, creating and merging branches is what a GitHub Desktop user looks for first, and the name was on screen already. Everything else lives in a ⋯ or right-click menu, the arrow beside the next step, the palette, or a state that needs it (a conflict, a branch without a remote, set-aside changes). Two rules keep it that way: a new action first looks for the object it acts on and joins that menu, and nothing explains itself with permanent text. Test with first-time users whether they find Discard and Merge without the palette.

**Earlier layout, December 12.** The [Cleanup shortcut](design/CLEANUP.md#workspace-shortcut) adds one persistent action beside Settings, bringing the desktop fixture to 13 buttons expanded and 11 collapsed. Check whether first-time users find it and understand that opening it scans across projects and leaves files untouched. The earlier target was about 12. [Review actions](design/REVIEW-ACTIONS.md) uses familiar arrows on Review and Commit. Write scope stays visible. The owner found the permanent menu labels distracting. [Two expert critiques](research/17-review-actions.md) predicted confusion. Human first-use performance is still unknown. Track a click on the write target separately from other misses. Check mixed versions, filtering with hidden selections, unfinished notes and duplicate branches.

**Previous layout.** [Simpler review](design/QUIET-REVIEW.md) meets the 12-button default budget, with 10 when collapsed. A large workspace still adds a search field. Recheck whether unfamiliar readers can find the overview on the active tab, distinguish folder and file counts, and choose the right checkout when age moves into the tooltip. Keep the extra click for next unread under review. [First-click comparison](design/first-click.html)

**Previous layout.** The [worktree reader](design/WORKTREE-READER.md) adds two persistent navigation buttons. Count them alongside the shell, giving 14 controls expanded and 12 collapsed. The earlier visible list made arbitrary jumps quicker. Compare wrong-folder selections, time to find a nonadjacent path, lost context on first note and compact row recognition before treating the change as validated. The compact sidebar also adds a search field above eight folders.

**Earlier December 12 review.** [Parallel review](design/PARALLEL-REVIEW.md) adopts the current-file action recommendation and uses the notes column for navigation when empty on wide screens. Filter counts are folders, file counts are paths. Validate that people distinguish these and can find an already-reviewed edit. [Return to review](design/RETURN-TO-REVIEW.md) met the 12-control target in the wide default fixture. Check discoverability of Commands and Fetch, the two-step Ask menu and notes on a clean folder. Content controls and conditional actions still add targets. Test the cost of the extra choices against scan time and wrong-folder mistakes before removing direct access to AI help or hand-off.

**Redesign update (2026-12-10):** the owner approved the work-first redesign and chose its layout. It tests better on finding parallel work and it puts more on screen than the target below allows. See [the redesign's standing against this concern](#work-first-redesign-approved-2026-12-10).

**Implementation update:** the [simplicity review](design/SIMPLICITY.md) compared three layouts, researched current Git and non-Git products, and reached agreement on a combined checkout picker with labeled Open in. WebView2 verified exact target switching and the review tabs. First-time participant and installed UI checks are still pending. [Current status](STATUS.md)

### The concern (user's words, paraphrased closely)
> The workflow and functionality make a lot of sense, but I'm not sure about having so much on the screen at once. When an application has a ton of buttons and a ton of text, it becomes an overload of too much data at once. I want it to be simplicity first **without hindering the functionality**. I don't know if that's even possible, or how to improve it, but it needs to be challenged and reviewed.

This is the user's top design concern. **The design must be challenged and reviewed specifically for simplicity before UI implementation starts.** The current proposal and mockup are a functional baseline, not the final layout.

### The exact problem, named precisely
This was first written down as "screen density", which is **not** the right term. Information density is a neutral dial: dense UIs (code editors, Bloomberg terminals, Linear's compact mode) can be excellent. The issue to avoid is:

| Term | Meaning here | Is it the problem? |
|---|---|---|
| **Visual clutter** | Many elements competing for attention with no clear hierarchy: "a ton of buttons and a ton of text" | **Yes, the core problem** |
| **Cognitive load** | How much the user must scan, interpret and decide just to orient themselves | **Yes, the effect to minimize** |
| **Feature creep / bloat** | Each feature earns its own permanent button until the screen is a control panel (the GitKraken trap) | **Yes, the cause to guard against** |
| **Chrome vs content** | Chrome is the interface around the content (toolbars, badges, tabs, pills, status bars); content is the code, diffs and file names being reviewed | **Too much chrome is the problem; content is not** |
| **Information density** | How much fits per pixel (row height, font size, spacing) | **No.** A dense diff is fine because the code *is* the content. The compact/comfortable density setting in [05 §5.5](research/05-ux-and-visual-design.md) is unrelated to this concern. |

**Precise statement of the goal:** *simplicity first means **low visual clutter and low cognitive load**. Each screen shows the content plus only the chrome needed right now, has one obvious focal point, and keeps every function reachable.* High density of content can coexist with a very low density of chrome. The fix is **cutting competing chrome and strengthening hierarchy**, not just adding whitespace or making things bigger.

### Established guidelines this design must satisfy
- **Nielsen's usability heuristic #8, "Aesthetic and minimalist design":** interfaces shouldn't contain information that is irrelevant or rarely needed, because every extra unit of information competes with the relevant ones and diminishes their visibility. This is the most-cited formal statement of this concern.
- **Progressive disclosure:** show only what the current task needs; reveal advanced or rare options on demand (hover, selection, menus, palette).
- **Hick's law:** decision time grows with the number of visible choices, so fewer simultaneous choices means faster orientation.
- **Visual hierarchy / signal-to-noise:** one thing is clearly most important on each screen. Rank elements with typography and spacing, not with more borders, pills and badges.
- **Apple HIG, "defer to content":** the interface recedes so the content leads.

### Success criteria for the review
- Every screen has **one obvious focal point** (usually the diff or the changed-files list).
- **≤ ~12 always-visible (tier-1) chrome elements** per screen, outside the content itself.
- A first-time GitHub Desktop user can say what changed and what to do next within **5 seconds**.
- **No function in [FEATURES.md](FEATURES.md) becomes unreachable**; things only move between tiers.
- Nothing animates or updates in the chrome unless it means something changed right now.

### Why the concern is justified
The [v0.2 mockup](design/archive/2026-11-30-v0.2-three-pane/mockup.html) at 1440×860 shows all of these at once, before the user does anything:

| Region | What's visible |
|---|---|
| **Title bar** | Breadcrumb (folder › repo › branch › tab), search field with Ctrl+K hint, colorblind toggle, theme toggle, window controls |
| **Sidebar** | What's new, Pinned, two folder groups, Active/Dormant sections, ~10 repo or worktree rows (each with up to 2 badges and a tool icon), Add folder, two footer icons |
| **Repo header** | Repo name, branch picker, tool label, "Changing" state, Fetch (with time), Push ↑n, Open in ▾ |
| **List pane** | 3 tabs, 2-way scope switcher, a changed-files header with +/− totals, file rows (each with checkbox, status letter, path, +/−), an "updated" pill, and the **commit box** (summary, description, button) |
| **Diff pane** | Title, Changing badge, "updated 20s ago", file count, +/− totals, "0/5 viewed" progress, Unified/Split toggle; per file: a sticky header with path, +/−, change bar and Viewed checkbox; hunk headers; collapsed-lines rows; line numbers on both sides |
| **Status bar** | Watch state, fetch time, changing count, and **6 keyboard hints** |

That adds up to roughly **25–35 distinct controls or labels** competing for attention in the chrome alone, before any code. Each one is individually justified. Together they risk the "GitKraken feeling" the product exists to avoid. The challenge review ([06](research/06-challenge-review.md)) pushed toward *familiarity* (GitHub Desktop shape) and *function* (visible commit box), which added chrome and made clutter worse, not better.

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

### Candidate direction: "switcher-first", GitHub Desktop's progressive disclosure made multi-repo and AI-native (user-proposed, 2026-11-30)

**The user's observation:** GitHub Desktop has similar functionality but relies on **progressive disclosure** instead of putting everything in your face. Traditional Git clients focus on **one repository and one worktree at a time**. This app needs that same calm single focus, but must make **swapping between all repos and agent worktrees very easy and AI-native**. A sidebar that toggles, or something similar, might do it.

**What GitHub Desktop does:**
- Its main screen has a three-part toolbar: **Current repository ▾ · Current branch ▾ · Fetch/Push**. Below it are a changed-files list, a diff, and a commit area.
- The repo list is a **filterable dropdown**, opened on demand, not a permanent sidebar. The branch list is a second dropdown.
- **Why it feels simple:** the chrome is minimal and the focus is singular. Switching context is one click plus typing.
- **Where it falls short for us:** it is blind to other repos (nothing tells you an agent is changing repo B while you look at repo A), and it has no notion of agent worktrees.

**The direction to evaluate:** replace the always-visible sidebar with **two switchers**, modelled on GitHub Desktop's toolbar but AI-native.

```
┌──────────────────────────────────────────────────────────────────────────┐
│ [▣ api-server ▾ ·3]  [⎇ claude/fix-auth  ✦Claude ● ▾]      [↑2 Push]    │  ← the only chrome row
├───────────────────────┬──────────────────────────────────────────────────┤
│ 5 changed files       │  diff (content: as dense as it likes)            │
│ ...                   │                                                  │
│ [ ✦ Commit 5 files ]  │                                                  │
└───────────────────────┴──────────────────────────────────────────────────┘
```

1. **Repo switcher** (`api-server ▾`, also Ctrl+R or Ctrl+K):
   - A searchable popover. It is **sorted by agent relevance, not alphabetically**: *changing now* first, then *unread / new commits*, then *dirty*, then recent, then the rest.
   - Each row shows the repo name, its active agent worktrees (with tool icons: Claude / Codex / T3), and at most one status mark.
   - Root folders and Dormant repos appear only as filter chips or a footer, not as a tree.
2. **Worktree switcher** (`claude/fix-auth ✦Claude ▾`): replaces GitHub Desktop's branch dropdown.
   - Lists the **main checkout plus every agent worktree** of the current repo as "branch · tool · changing/dirty/unread".
   - Swapping worktree is **one click**. This is the AI-native core: each agent session is one row away.
   - Branch switching or creation lives inside it as a secondary section.
3. **Cross-repo awareness without a sidebar:** the repo switcher button carries a small aggregate badge (e.g. `·3` = three *other* repos or worktrees have new agent activity). "What's new" becomes the top section of the repo switcher. You learn something happened elsewhere without the elsewhere taking up screen space.
4. **Optional sidebar, off by default:** a toggle (`Ctrl+\`, or pinning the switcher open) docks the same list as a sidebar for people who want the overview permanently: a power-user tier-2 view, not the default.
5. **Fast keyboard swapping:**
   - `Ctrl+R` opens the repo switcher; `Ctrl+Shift+W` (or similar) opens the worktree switcher; both are type-to-filter.
   - `Alt+←/→` or `Ctrl+Tab` jumps back and forth between the last two worktrees (like alt-tab).
   - "Next changing worktree" jumps straight to wherever an agent is working.
6. **Hand-off stays one click away:** the worktree switcher row and the toolbar offer "Open in Claude / Codex / T3 Code" for the current worktree.

**Why this addresses the clutter concern:**
- The always-visible chrome shrinks to **about 4–6 elements**: two switchers, one sync button, maybe one "Open in" button. That is well under the ≤ 12 target.
- The screen gets one focal point (the changes and the diff).
- No function is lost: every repo and worktree is one click or keystroke away, and the sidebar still exists as an opt-in.

**Risks and questions to test in the review:**
- **Discoverability of other repos' activity:** is a badge on a button enough, or will users miss agent work in other repos? Possibly mitigated by the opt-in "settled" OS notifications (FEATURES §1.8).
- **Morning catch-up across many repos** is harder with no persistent list. Maybe "What's new" should open as a **full-screen overview** on launch and after long absences, then get out of the way.
- **Switch latency:** swapping must feel instant (cached status, prefetch of the top entries in the switcher).
- **Two dropdowns vs one combined "repo › worktree" picker:** test both.
- **Sidebar toggle default:** off for simplicity, but remember the user's last choice.

Build this as one of the 2–3 alternative layouts in step 4 below, and compare it directly against the current three-pane mockup.

### User feedback on the v0.2 mockup: collapsed sidebar by default; categories confusing (2026-11-30)

The full v0.2 mockup is archived with screenshots in [design/archive/2026-11-30-v0.2-three-pane](design/archive/2026-11-30-v0.2-three-pane/README.md).

- **The collapsed sidebar (icon rail) is much closer to the goal.** One icon tile per project, a What's new icon, and small changing/unread dots (screenshots 03/04). The user wants the **sidebar collapsed by default**, with expanding it as the progressive-disclosure step. This combines naturally with the switcher-first direction above: rail by default, expandable to the full list, plus repo and worktree switchers.
- **The sidebar categories are confusing.** The expanded sidebar mixes four organizing ideas:
  1. **What's new** (cross-repo unread);
  2. **Pinned**;
  3. **root-folder groups** (one per added folder, e.g. "PROJECTS", "WORK");
  4. **Active / Dormant** inside each folder;
  
  plus worktrees nested under repos. The review must decide which of these survive, or find a single organizing principle (for example, "sorted by recent agent activity" with folders as a filter only).
- **Rail tile recognizability:** two-letter tiles (AP, WE, GA…) may not scale to 10+ repos. Consider hover labels, distinct colors or avatars, and which repos the rail shows at all (active only?).
- **Nothing is concrete yet.** The user stressed that all of this, including these preferences, still needs heavy review and challenge.

### Work-first redesign (approved 2026-12-10)

The owner approved [REDESIGN.md](design/REDESIGN.md) and chose layout A, "One page". It replaces the repository-only sidebar with a visible "Recent work" list, and it tested better than the earlier layout on finding and choosing parallel work.

Where it stands against the success criteria above:

| Criterion | Standing |
|---|---|
| One obvious focal point | Met by design: the next step is the only high-contrast button, and the code is the page |
| About 12 always-visible controls | The merged app measured 15 persistent app controls open and 14 collapsed in the browser fixture. The historical prototype counts used a different definition. [Inventory and comparison](design/redesign/CLUTTER.md) |
| Say what changed and what to do next in 5 seconds | Not tested with people |
| No function unreachable | Met in the prototype |
| Nothing animates unless something changed | Met, with one exception by design: a status the user is waiting on ("still writing", "Claude is reading") pulses while it lasts |

Decisions that changed what this section recorded earlier:

- **The sidebar opens on first run, then stays as the user left it.** This reverses "collapsed by default". The first-use tests favored open, and the header menu and the rail count work either way.
- **The four sidebar categories are gone.** Recent work groups folders by repository. On December 12, To review and Uncommitted replaced the two folded lines.

The count is the open part. It is the owner's stated top concern and the approved design does not meet the number. Either the design comes down, or the target is restated for a screen whose content is a list of work.

### How to run the review (to-do)
1. **Element inventory:** list every visible control or label in the mockup, assign each a tier (1/2/3), and target **≤ 12 tier-1 elements** outside the code itself.
2. **Benchmark against calm references:** GitHub Desktop, Linear, Things, Apple Notes and Arc. Count their visible controls per screen.
3. **Design critique pass** with the `impeccable` skill (critique and distill), plus an adversarial reviewer told to *remove* things.
4. **Produce 2–3 alternative layouts** in the mockup and compare them side by side. One must be the **switcher-first** layout described above. Others could be the current three-pane layout and a two-pane variant.
5. **Five-second test:** show each layout for 5 seconds. Can the user say what changed and what to do next?
6. **Constraint:** no feature in [FEATURES.md](FEATURES.md) may become unreachable. It may only move tiers.

---

## 2. AI commit (new feature, see [FEATURES.md §1.5](FEATURES.md)): concerns

The user wants committing to be **AI-first**: one button writes the message and commits; editing is optional, afterwards. Concerns to resolve during design and implementation:

| Concern | Detail | Current thinking |
|---|---|---|
| **The "no built-in AI" rule** | The original rule forbade in-app LLM calls and API keys | Refined again on 2026-12-11: AI runs only through the **route chosen in Settings › AI**: an installed agent CLI (Claude Code, Codex, OpenCode) or, for drafts, a direct DeepSeek or OpenAI API call. Keys live only in Windows Credential Manager, and nothing falls back to another route ([decision record](spikes/ai-commit/MODULAR-AI.md)). |
| **Latency** | A CLI round-trip may take 3–20 s | Show inline progress ("Writing message…") and allow cancel. Never block the UI. Consider a cheap/fast model flag if the CLI supports one (unverified). |
| **Edit and Undo after external publishing** | Local remote-tracking refs can show that a commit was published. An explicit URL push, a remote without a matching fetch refspec, or a concurrent publisher can leave those refs unchanged. The reflog checks protect the local HEAD only. | Keep the existing local guard pending an owner decision. Consider disabling rewrites for remote-configured checkouts, or offering an explicit replace action with the limitation explained. Online checks of configured remotes still miss direct and concurrent publishes. |
| **Privacy** | The diff is sent to the agent vendor's service | It's the same vendor the user already sends code to. Show a one-time disclosure naming the tool. Exclude untracked or ignored files the user didn't select. |
| **Large diffs** | Token limits, cost | Drafting falls back to manual entry when the commit patch exceeds the input cap. Summaries for oversized patches are a proposal. |
| **Message quality and conventions** | Should match repo style | Commit drafting sends the selected patch and recent subjects. Passing explicit convention notes remains a proposal. A message with an unusual layout opens the form instead of being committed. |
| **Agent CLI side effects** | An agent CLI could try to edit files or run tools | **Verified 2026-12-10 for Claude Code 2.1.345** ([spike](spikes/ai-commit/README.md)): with the app's flags the model gets no tools, and a fake model's forced write, delete, shell, fetch, outside-read and MCP calls were all refused. Every run also checks Claude's init event for no tools and discards the draft otherwise. **Codex is not proven**: its tool list depends on the model (`gpt-5.5` still gets `apply_patch`, stopped only by the read-only sandbox), so it stays off. |
| **No CLI installed** | Some users have neither | Built: on by default when Claude Code is installed; otherwise, or when turned off in Settings › AI, the button opens the manual form and its menu says why. |
| **Secrets sent to a model or committed** | `.env` files, keys and credentials | One list by file name: such files are named without contents in every AI request, and reviewers may not read them. A new one is left out of a one-click commit until the user ticks it. A secret inside an ordinary source file is not recognized. |
| **Code that reads differently from how it runs** | Hidden characters that turn the reading direction ("Trojan Source") in an agent's or a stranger's change | Review names the first line that has one, and says so for a file name. They are allowed, since right-to-left languages use them in text. |
| **A repository that arrives with its own `.git` folder** | A zip with hooks or settings that run a program | Background reads run no filter, hook, file monitor or diff program of the repository. A commit, fetch or push runs its hooks as Git does, and Git itself refuses folders owned by someone else. No extra warning: it would show for every project with Husky. |
| **Commit hooks** | `commit-msg` hooks may rewrite or reject the message | Run hooks normally; show the hook output on failure, with **Copy for your agent** beside it. The copied text tells the agent not to skip or edit the hook. |
| **Partial commits** | The user may untick some files | Generate the message only from included files. |
| **Trust** | Auto-committing a wrong summary | Optional setting "Review message before committing" (off by default, per the user's preference). The result toast always shows the message with **Edit** and **Undo commit**. |
| **Attribution** | Should the commit get an AI trailer? | Default none (the user turned off Claude's attribution trailer globally). Make it a setting. |

---

## 2b. The redesign's new features: concerns

*Features are in [FEATURES §1.3 to §1.5](FEATURES.md). The five redesign steps are merged on `main`. [STATUS](STATUS.md) records the audit and test gates.*

| Concern | Detail | Current thinking |
|---|---|---|
| **Pull request has no Undo** | A commit can be undone; a published pull request cannot. In two test rounds participants wanted to see the AI-written title first | One click stays the default, as the owner approved. The message that follows offers "Edit title and description". "Open as draft" is in the button's menu. **Open:** a one-line preview |
| **Pull requests need `gh`** | Installed, signed in, and online. GitHub only. | Push remains available without `gh` and when it fails, with the reason and "Try again". A repository without a GitHub remote is never offered a pull request. A first publish prompts before saving the upstream in local config. One private GitHub fixture passed with real Claude drafting. [Native acceptance](STATUS.md#native-windows-follow-up) |
| **When pull request state is read** | Showing checks needs a network call | When a checkout is opened or fetched. No background polling. Cloud-agent pull requests, which need polling, are later and opt-in |
| **AI review must read around the diff** | The CLI needs context beyond the patch. | The large synthetic run used Read and Grep and found a bug in an omitted file. The loopback fixture checked direct outside paths. The app relies on Claude's path permissions, and this is not a test of Windows junctions or every filesystem layout. Codex has no verified read-only review route. [Spike](spikes/ai-commit/README.md) |
| **AI review cost and latency** | The 64 KiB input cap applies to the initial request. Tool reads and additional turns can increase model usage. | One live 27-file synthetic run took 11.6 s, with a CLI estimate of US$0.243. The CLI can omit patches from the initial request and may read the files it needs. Quality and cost across real changes remain open. |
| **Wrong or noisy findings** | A model can flag things that are fine, or miss things | **Built:** findings are suggestions in the margin, marked "✦ Claude" on their lines. Add to notes turns one into an ordinary note labelled "From Claude" (and "From Claude’s review:" in the prompt); Dismiss removes it. They never block a commit and are never stored. The prompt asks for real problems only, not style, and the app keeps at most 8. A finding hides when its file changes after Claude read it, so it cannot point at a moved line. "Flagged nothing" says it is a suggestion, not a check. **Open:** how often findings are right on real work; the live runs found the planted bugs, and one finding named the planted instruction as a prompt injection |
| **A reading order could hide code** | "Walk me through it" reorders the files | **Built as designed:** every file stays on the page; the guide only orders and annotates. Files it did not place follow under "Claude didn’t place these files", with no invented sentence, then reviewed and generated files in their sections. "Back to commit order" restores the page |
| **"Show only what is new" needs the old version** | A review mark is a blob ID. The reviewed blob can exist if it was staged or committed. A worktree-only version may never have entered Git. | The existing code tests object availability. Fixtures verify comparison for a stored blob and the badge-only fallback for a missing blob. Full coverage of never-stored versions would require retaining content, which the current data rule forbids. |
| **"Still writing" is a guess** | Git cannot say an agent is done. A build or a formatter can look like an agent | Inferred from recent file events, with "Skip wait" available. Session state from the tools' own CLIs would make it exact; that is optional and later |
| **The hand-off still needs a paste** | Every route uses the clipboard. | Native T3 Code hand-off reached the exact fixture checkout. The Codex button copied the note and dispatched the folder link, and its receiving window still needs confirmation. Claude stays copy-only because its link opened the main checkout. [Native acceptance](STATUS.md#native-windows-follow-up) |
| **The 3-day window** | Work older than that leaves Recent work | It fits the measured load (about 25 checkouts of 269). One constant to tune. Unread uncommitted work stays reachable under "Older uncommitted work" |
| **Only AI participants** | Every first-use run used AI agents, and the fixes after the last run are untested | Run the tasks with people before release ([§6](#6-to-do-backlog)) |
| **AI settings** | One switch controls drafting and review. | A separate review preference and whether to build Codex support remain owner decisions. |
| **API credentials** | Built 2026-12-11: key routes for Claude Code, Codex, DeepSeek and OpenAI, with keys in Windows Credential Manager. The subscription routes verify that no key overrides the login. | Open: Claude Code and Codex with a **valid** key, and OpenAI direct, are untested because no key was available. Codex review stays off: its read-only sandbox blocks reads on Windows. [T3 Claude setup](https://t3.codes/docs/providers-claude) · [T3 Codex setup](https://t3.codes/docs/providers-codex) |
| **Long-page scroll** | The historical FPS number came from a single large diff. | The native diagnostic visited 13 of 30 fixture files at 60 fps. A release-budget run and larger workloads remain open. [Native measurements](STATUS.md#native-windows-follow-up) |

---

## 2c. Repositories on remote machines (SSH, T3 Code environments) **(deferred indefinitely, owner decision 2026-12-10)**

*Research: [11](research/11-remote-environments.md), 2026-12-10. The owner deferred this indefinitely after reading the research. It is not in FEATURES or PROPOSAL. To revive it, follow [11 §9](research/11-remote-environments.md#9-if-this-is-ever-revived).*

- **The short answer:** yes, it is possible. Run read-only `git` on the other computer over the user's own SSH, and show the output here. About 2 weeks for status, 3–4 more for diffs and history. Other Git clients lack it mainly because they read `.git` from disk directly; this app runs the `git` command, so that obstacle does not apply.

- **The need:** with a T3 Code environment on a developer machine over SSH, it is hard to tell whether its repositories have been updated. The repositories, T3 worktrees and git state live only on that machine. T3, Claude Desktop and Codex all keep remote work remote, and no Git GUI supports repositories on a remote host.
- **Plan if revived:** nothing built yet. Rely on agents pushing and on Fetch. If the owner confirms that unpushed remote work is what they miss, and a 1-day read-only spike on the machine passes, build "Remote folders, status only" in v1.1 (~2 weeks), after the redesign's Recent work and Review. It uses plain `ssh` running read-only `git`, installs nothing, stores no secret, and adds no always-visible control. A read-only remote Review (3–4 weeks) comes only if that stage is used.
- **Rejected:** SSHFS or network shares, reading T3's internal API or MCP (stored token, one-tool coupling), a remote server like VS Code's, and commit or push on the remote from this app.
- **Open for a revival:** the owner's questions in [11 §8](research/11-remote-environments.md#8-questions-only-the-owner-can-answer), above all whether remote work often sits unpushed and what T3's own view fails to show.

---

## 3. T3 Code integration: concerns

- T3 Code is the **most-used agent tool on this machine** (67 of 91 worktrees; 99 `t3/*` branches). It must be first-class alongside Claude and Codex in detection, labels and "Open in…".
- **Detection is already designed:** `~/.t3/worktrees/<repo>/t3-*`, `<repo>/.t3-worktrees/*`, `t3/` branches, and the `T3-Head-Moved-At:` trailer (its meaning is unverified).
- **Opening T3 Code at a folder is verified (2026-12-10).** T3 Code Nightly ships its own CLI, `%USERPROFILE%\.t3\bin\t3.cmd` (not on PATH). `t3 app <folder>` asks the running app, over a named pipe, to open or reuse the project at that folder and start a new thread; the test opened exactly the throwaway folder. The app runs the same bundled CLI as an argument vector, without the `.cmd` shell. It needs T3 Code to be running. Details: [HANDOFF](spikes/ai-commit/HANDOFF.md).
  - A folder passed to the exe is ignored, and `t3code://` links route only `new`, `threads` and `pair`.
  - `t3code://new?prompt=…` drafts a prompt without sending it, but it targets a GitHub repository, not a local folder, so the notes still go through the clipboard.
  - Open: whether `t3 app` on a folder that is already a project creates a duplicate, and whether the new thread persists when nothing is typed.
- **Session awareness for T3** (which T3 thread owns a worktree, busy or idle) needs research into T3's local state. Same opt-in, read-only, cwd/status/title-only rules as Claude and Codex.
- T3 Code is fast-moving (Nightly channel). Keep its signatures in the data-driven signature table.

---

## 4b. Free up space

[Design](design/CLEANUP.md) · [Tool research](research/14-agent-cleanup.md) · [Scope](FEATURES.md#18-free-up-space-on-windows)

| Risk | Decision and remaining boundary |
| --- | --- |
| A clean-looking folder holds unique data | The [original spike](spikes/cleanup/WINDOWS-SAFETY.md) reproduced loss of ignored files. Whole-checkout removal requires the complete approved file set, clean index including conflict recovery data, byte checks, no extra paths and verified NTFS metadata. Build output is eligible for [compression](spikes/cleanup/COMPRESSION.md) only. |
| Sessions outlive Git operations | Tool conventions can overlap and roots can move. Protect recognized managed folders. Show likely tool and optional Codex owner ID separately. A paused, custom session can be invisible. The user must still close sessions before removal. |
| A late write changes what gets removed | Operate only on exclusively opened, verified entries and refuse nonempty directories. A process adding an NTFS stream or extended attribute after the final query remains a narrow race. External tools can create new Git registrations during a ref transaction. Cooperative local tools and trusted Git configuration are assumed. |
| Interruption | [Removal](spikes/cleanup/TREES.md) and multi-file compression can finish partly. Stop at the first error. Store an attempt before mutation, then the outcome. Review the retained branch, surviving paths and Git registration before retrying. Never auto-undo or erase a lock. |
| Recoverability | Prove ancestry, including recorded earlier branch tips. Never infer it from a squash merge, a missing remote branch or age alone. [Restore](spikes/cleanup/BRANCHES.md) recreates a name at the recorded commit if still on the primary branch. Reflog contents are lost. There is no fixed restore window. |
| Git reports success with a surviving log | [Confirmed on Windows](research/15-cleanup-review.md#five-findings-checked). Guard parent metadata and leaf files, inspect warnings and verify the ref and log separately. Preserve unexpected survivors and report a partial change. |
| A scan probes an unsupported drive or updates Git metadata | Verify both directions of each local registration and exclude redirects before enumerating worktrees. Finish active status checks and pause queued ones. Skip dependent index reads if shared index files are present. A relative registration or stale shared index can exclude an otherwise usable project. |
| Removing a worktree hides feedback | Exclude checkouts with saved notes and nonblank drafts. Recheck saved notes when applying. Only checkout IDs cross the cleanup boundary. |
| SSD pressure | The [older survey](research/08-cleanup-disk-spike-results.md) counted 156 folders, 70 without matching registrations, and 22 apparently clean checkouts with unique ignored files. File lengths include data the user must keep. Show free capacity separately. Check scan cost on large generated projects and under low free space before release. |
| Scope | Scans cover discovered projects, their registered checkouts and known agent locations. A shared origin does not mean copies are interchangeable. No automated changes, whole repositories, loose orphan removal, private agent state, process cleanup or blind disk crawl. |

## 4. Technical and product risks (carried from [PROPOSAL §8](PROPOSAL.md))

| Risk | Status | Mitigation |
|---|---|---|
| WebView2 RAM higher than hoped | Open | Measure in Phase 0; freeze the shell then |
| Recursive watchers on ~230 worktrees too costly | Open | Phase 0 storm test; fallback to hot-repo watcher + `.git` fingerprints |
| Bought diff viewer is a young API (@pierre/diffs) | Open | Wrap it; CodeMirror 6 as the stable alternative |
| Windows git spawn cost (23–30 ms) | Partly solved | File reads for refs, coalesced reads and no Git processes while idle. A persistent `cat-file --batch` or gix only if a measurement needs it |
| Agent convention churn (paths, prefixes, trailers) | Ongoing | Bundled signature table plus user overrides |
| Discovery noise (two-thirds of found repos are nested; 271 inside ignored paths) | Designed | Pass 1 only, hide ignored, Active/Dormant |
| Unread layer may nag instead of help | Open | Implicit "seen on open"; validate in use; keep it removable |
| "Changing" dot false positives (builds, installs) | Open | Ignore globs; storm detection |
| GitButler or the GitHub Copilot app adds multi-repo review | Watch | Stay agent-agnostic; move fast |
| Solo effort (~9–13 weeks for v1 after Phase 0; estimate) | Open | Cut line defined in PROPOSAL §7 |
| Visual clutter / cognitive load (§1) | **Open, high priority** | The current app exceeds the 12-control target in the audited Review state. Compare the proposed file action and test with people. [Clutter review](design/redesign/CLUTTER.md) |
| Pull requests need `gh`, a sign-in and the network (§2b) | Open | On a click only; state read on open or fetch |
| AI review cost, latency and wrong findings (§2b) | Open | On a click only; findings are suggestions the user keeps or dismisses |
| "Still writing" is inferred from file events (§2b) | Open | "Skip wait" reveals options after recent changes |
| Windows won’t rename or move a folder above a watched worktree while the app runs | Accepted | Each watch holds its folder open, so its parents are locked. The folder itself can be renamed or removed. Quit the app to rename a parent. One shared watch higher up would report far more files |

---

## 5. Defaults for autonomous implementation

From [PROPOSAL §9](PROPOSAL.md) and [HANDOFF §9](../HANDOFF.md). Unless marked answered, each item is **decided by default (autonomous), revisit with the user**.

1. ~~Browse with unread dots and a separate What's new view.~~ **Superseded 2026-12-10:** the app opens on Recent work.
2. ~~Mark seen after about one second on open, with an optional Viewed control.~~ **Superseded 2026-12-10:** explicit "Mark reviewed".
3. ~~Which agent tools must be recognized on day one?~~ **Answered:** Claude, Codex **and T3 Code**.
4. Windows first, with portable code where practical.
5. Target a small download with Tauri.
6. Support HTTPS through Git Credential Manager and SSH with askpass.
7. Deliver the full v1 in the handoff.
8. The owner chose GetContext. Publication remains deferred.
9. Detect Claude Code first and Codex second, with a Settings override. Commit locally by default, with Commit & push available separately.
10. Use manual commit fields when no supported agent CLI is available.
11. Ship Free up space Step 1 in v1.
12. Use a 24-hour quiet period.
13. Confirm permanent removal of regenerable files and use the Recycle Bin for unique files.
14. Aim for about two weeks of branch restore while the Git objects are retained.
15. Protect `archive/*` by default. Use "worktree" in Settings and technical copy. Show `repo · branch` in review. Measure sizes on page open and check free space separately.

---

## 6. To-do backlog

The current, consolidated list is [TODO.md](../TODO.md). This section keeps the history of the backlog; add new items to TODO.md.

### Design
- [x] Simplify the sidebar's organizing model. Done twice: a single repository list in the [simplicity review](design/SIMPLICITY.md), then **Recent work grouped by repository** in the [redesign](design/REDESIGN.md). The sidebar now opens on first run and remembers its state (owner decision, 2026-12-10).
- [x] **Simplicity review: visual clutter and cognitive load** (§1). Done in [SIMPLICITY.md](design/SIMPLICITY.md). Its five-second test with people is still open.
- [x] AI-first commit flow and T3 Code in "Open in": both are in the [working prototype](design/redesign/ui/index.html).
- [x] **Build the five redesign steps** in [PROPOSAL §7](PROPOSAL.md). They are merged on `main`.
- [ ] **Run the redesign's first-use tasks with people** ([design/redesign/tests/](design/redesign/tests/)). Every run so far used AI participants, and the fixes made after the last run and the design review are untested.
- [ ] Bring the redesign's default screen toward the clutter target, or decide the target does not fit a work list (§1).
- [x] Draw the colorblind diff mode in the redesign's palette. Done on 2026-12-23, and the standard colors were changed for colorblind people too ([READABLE-REVIEW.md](design/READABLE-REVIEW.md)).
- [ ] Design the redesign below about 1040 px wide, and finish its keyboard paths.
- [ ] Decide whether a pull request gets a one-line preview before it is published (§2b).
- [ ] Decide light-mode word-diff contrast (1.25:1 separation is the weakest token; 05 §5.3).

### Verify (facts not yet confirmed)
- [ ] Include finding **Clone repository** from the empty workspace in first-time participant testing. Verify that people with a Git URL distinguish it from **Add folder**. [Clone design](design/CLONE.md)
- [ ] T3 Code: whether `t3code://` or the exe can open a folder; the meaning of `T3-Head-Moved-At`; T3's local session state.
- [ ] Exact non-interactive, no-tools flags for `claude -p` and `codex exec` when used as a commit-message generator.
- [ ] The same for AI review and the reading order, which need to read files around the diff but must never write (§2b).
- [x] Verify the existing "Show only what is new" behavior for stored blobs and worktree-only versions (§2b).
- [ ] Claude Desktop's default branch prefix; Cursor's local worktree folder; whether Codex `/undo` still exists (02 open questions).
- [ ] Azure Artifact Signing 2026 price and individual eligibility (03).
- [ ] WebKitGTK `oklch()` support, if Linux ever matters (05).

### Phase 0 spikes (see [PROPOSAL §7](PROPOSAL.md))
- [ ] (a) Install Rust and MSVC Build Tools; Tauri hello-world; RAM and cold/warm start measurement; freeze the shell.
- [ ] (b) Recursive-watcher storm test on ~230 worktree roots.
- [ ] (c) Diff viewer bake-off: @pierre/diffs vs CodeMirror 6 MergeView.
- [ ] (d) Streaming discovery over a Tauri channel.
- [ ] (e) Blob-OID hashing parity under `core.autocrlf=true`.
- [x] (g) [Windows cleanup safety experiments](spikes/cleanup/README.md) on disposable projects, including late writers, junctions, partial outcomes, branch protection and NTFS compression.
- [ ] Check cold sizing at large scale, abrupt interruption and accessibility on disposable data. Squash-only inference and external removal of managed sessions remain excluded.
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
