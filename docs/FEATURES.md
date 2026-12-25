# Feature overview

*Every planned feature, grouped by purpose, AI-native features first. Status tags: **v1**, **v1.1**, **v1.2**, **later**, **out**. Rationale and evidence live in [PROPOSAL.md](PROPOSAL.md) and [research/](research/). Updated 2026-12-22 for [everyday Git](PROPOSAL.md#everyday-git-2026-12-22).*

The five work-first redesign steps are merged on `main`. [STATUS.md](STATUS.md) tracks native acceptance and release gates. Features tagged **v1 · redesign** come from the redesign the owner approved on 2026-12-10. The [prototype](design/redesign/ui/index.html) also demonstrates planned details.

**Implemented in [Readable review](design/READABLE-REVIEW.md)**

- The sidebar lists the open folder's changed files under its row: progress, what is reviewed, new, deleted or changed again, and where the page is. A click goes there.
- Lines left out of a diff say how many they are and which function follows, and unfold in place, by pointer or keyboard.
- Each file has a **Reviewed** checkbox. The interface says "reviewed" and "left", and no longer "unread".

**Implemented in [Review actions](design/REVIEW-ACTIONS.md)**

- The active Review tab opens the changed-file list. Its arrow and the separate commit menu arrow need no permanent text. Browse repo opens the full tree. Collapsed worktree groups identify hidden revisions. Enter on an ambiguous filter focuses the first result.
- Choosing a subset of several files starts empty. More than eight paths enable search. A path with staged and working changes requires the version form before any draft or write. An unsaved note stays separate from copied feedback.
- Skip wait reveals the controls until a new save in that folder, a checkout switch or commit.

**Implemented in [Simpler review](design/QUIET-REVIEW.md)**

- One worktree count follows the active filter. Folder names, duplicate qualifiers, changed files, feedback and recent activity warnings remain visible. Other details are in hover text and the accessible name.
- The active Review tab opens path search, progress, the next file to review, revisit and scan choices. N still jumps directly. History and Files keep single-click entry. Inactive Review returns to the diff without opening the list.

**Implemented in [Worktree reader](design/WORKTREE-READER.md)**

- Filter large queues by project, folder or tool, including work beyond a repository’s initial five siblings. Each count in the compact list follows the active filter.
- Open the file list from the active Review tab at every width. Search paths or choose Not reviewed. Press N to open the next path to review without marking anything. Progress remains visible when notes open.
- Refresh the active checkout on filesystem events. Reopen an affected inactive checkout with a fresh read. Keep drafts and flag changed context.

**Implemented in [Return to review](design/RETURN-TO-REVIEW.md)**

- One searchable repository and branch switcher, with a separate main-folder action where needed. Commands and Fetch remain available through the switcher and Ctrl+K.
- Return to a file and unfinished note after switching work. Keep saved notes visible across filters and launches. A failed tool launch keeps feedback available for retry.
- Ask the selected reviewer for findings or a reading order. The main commit action stays available while review is in progress. File activity describes what changed without inferring who is working.
- Navigate History and Files lists with arrows and Enter. A pending refresh is available on every tab. History marks reconcile with the current aggregate comparison. Disk usage reports partial coverage and explicitly describes its read-only scope.

**Implemented in the [workflow audit](design/WORKFLOW-AUDIT.md)**

- With the sidebar hidden, scan paths before opening code when more than eight files are to be reviewed. Jump to changed-since-review paths. File notes use the available review width. Keyboard line navigation announces code.
- Retry missing summaries and show partial results. The next folder follows the complete order even when the sidebar promotes the current row.
- Preserve the previewed handoff, expire AI answers on page refresh and bound patch reads for a requested review. A working-file draft compares directly with HEAD. Confirm partial commits with the repository, folder, branch and selected count in view.

## The guiding idea

> **This app is part of the AI development experience, not its own workflow.**

The user works in Claude Desktop, Claude Code, Codex and T3 Code. Those tools do the work. This app is where the human **sees, understands and accepts** what the agents did, across every repo, and then **hands control straight back** to the agent. It never tries to become the place where work happens.

What that means in practice:

| The app does | The app does not |
|---|---|
| Understand how agents use git (worktrees, branches, trailers) | Launch, run, schedule or orchestrate agents |
| Show agent output clearly, live, across all repos | Host a terminal, chat panel or task queue |
| Hand context back to the agent in one click (notes, prompts, "Open in…") | Run AI without a click, or switch the tool, model or account on its own. AI help (commit messages, pull request text, review findings, a reading order) runs through the route chosen in Settings › AI: the user's agent CLI or, for drafts, a direct API call with a key kept in Windows Credential Manager |
| Stay out of the agents' way (lock-free reads, no repo writes) | Change agent config, hooks or repo settings on its own |
| Work with *any* agent tool | Tie itself to one vendor |

The user confirmed this direction: the agent-worktree focus and the hand-off model are exactly the improvements they wanted. **Keep future features on this side of the line.** If a feature idea makes the app a destination instead of a companion, it is out of scope.

---

## 1. AI-native features

### 1.1 Agent worktrees as first-class citizens: **v1** (listing changed by the redesign)
- **Why:** coding tools can use separate worktrees or share a checkout. This machine has **91 linked worktrees across 10 repos**: 74% T3 Code, then Claude and Codex. Seeing only one checkout at a time can hide work elsewhere.
- **What:**
  - Each worktree with something to read is a row in **Recent work**, under its repository ([§2](#2-multi-repo-features)). A row shows a letter for the associated tool, when detected (T for T3 Code, C for Claude, X for Codex), the branch, when it last changed, and how many files are waiting.
  - They are never shown as hex folder names, and the word "worktree" stays out of the main UI. A checkout with no branch is named by its work: "coupon.ts and 1 more".
  - Worktrees are found by reading each repo's `.git/worktrees/`, so **Codex worktrees in `~/.codex/worktrees` (outside your folders) still show up**, as do worktrees in any custom location.
  - A repository shows five matches, plus the selected match if needed, then "+N more". The collapsed row flags any hidden changes since review.
  - Detached HEAD (normal for Codex) is labelled "no branch", not treated as an error.

### 1.2 Live view of agent changes: **v1**
- **Why:** agents leave a lot uncommitted (43% of worktrees here are dirty), and review increasingly happens *before* commit.
- **What:**
  - Each worktree's **Review** updates live while the agent writes.
  - Recent work says **just changed** after filesystem events. **Files changed just now** explains the pause before committing. Neither identifies who made the changes.
  - **No reflow:** the diff never jumps under your eyes. A "3 files updated · R" pill appears instead.
  - After a file event, the next step waits briefly ([§1.5](#15-the-next-step-ai-first-commit-and-pull-request-v1-commit-v1--redesign-one-button-pull-request)).
  - Write storms (`npm install`, formatters) are debounced. Paths that sit inside a parent repo, such as `.claude/worktrees/**` and `.t3-worktrees/**`, are excluded from the parent's view.

### 1.3 Review: one continuous read, with marks that survive a commit: **v1 · redesign**
- **Why:** with many agents across many repos, the question is "what have I not read yet?" Agent work arrives partly committed and partly not, so the read cannot be split between a Changes tab and History.
- **What:**
  - **One Review per piece of work.** It shows everything that work changed against its base branch on one page: "Uncommitted" first, then each commit under its subject line. The overview shows scope, review progress and all paths including generated files. Open it from Review above the diff at every width. The margin holds notes and findings when needed. Selecting a path opens the file, and <kbd>J</kbd> and <kbd>K</kbd> step through the files.
  - **Reviewed**, a checkbox on each file, folds it where it stands and moves to the next one to review. A commit whose files are all reviewed folds to one line. Marking is explicit: nothing is marked by opening or scrolling.
  - **Review all**, for one folder or for the whole list, is the same mark set on many files with one click. Point at a folder in To review and its letter becomes the checkbox. **Reviewed all** above the list takes every folder in it, or only the matching ones while a filter is typed. **Undo** in the message takes back exactly those marks. There is no second state such as "cleared" or "archived".
    - A click marks the versions the list had counted. What was written or committed after that stays to review. So does a conflict, which has no version to mark. The message says how many files are left.
  - A review mark is keyed by **git blob ID** (file content), so:
    - **reviewing uncommitted work carries over when the agent commits it**, and you never re-read it;
    - it survives the agent amending or rebasing;
    - a file the agent edits again comes back marked **"Changed since you read it"**. **Show only what is new** compares against the reviewed blob when Git already has it. For a missing blob, the page keeps the badge and shows the full diff. Per-line amber markers are prototype-only.
  - **Generated files fold.** Lockfiles and generated code sit under one line per group ("2 generated files") and are not counted as files to read. They are never hidden.
  - **Recent work** has two filters. To review covers unread files in folders active over the last three days. Uncommitted covers local edits of any age, including reviewed edits ([§2](#2-multi-repo-features)). Reviewed work whose commits no remote has waits in one folded line below, "2 folders to push", without counting as something to review.
  - First run: commits older than 24 h start as reviewed. Uncommitted work is always shown.
- **AI help with reading, on a click:**
  - **Ask** names the configured reviewer. Choosing **Review changes** runs the user's agent CLI over the unread changes and puts its findings beside the lines. Each finding has **Add to notes** and **Dismiss**. The button names the CLI that will run.
  - **Walk me through it** has the same CLI put the files in a reading order, with a sentence on each. Every file stays on the page, so the guide cannot hide code.
  - Nothing runs until the click. Review uses the configured CLI. The writer route is separate.
- Concerns and open questions, including how "Show only what is new" finds the earlier version: [CONCERNS §2b](CONCERNS.md).

### 1.4 Hand-off to agents: **v1**, notes on lines **v1 · redesign**
- **Why:** the app returns the human to the agent with context, instead of keeping them inside the app.
- **What:**
  - **Notes on lines (v1 · redesign, was v1.1):** click a line of code, type a note, press Enter. Notes collect in a margin beside the code, each with its file and line. Findings kept from an AI review join them. A note follows its line when the code above it changes, and says when that line is gone.
  - **One button under the notes copies a prompt.** The T3 Code and Codex routes then ask the tool to open that folder. Claude uses the clipboard only. Paste and submit in the agent tool when ready. The app supplies no prefilled messages.
  - **See the prompt** freezes a preview for confirmation. If copying or opening the folder fails, the notes remain. After success the app clears only the copied notes. The notes go out as one prompt in the `path:line` form that other review tools use.
  - **Copy as prompt (v1):** `@path:line` plus the selected code, formatted the way Claude Code and Codex accept `@path` mentions. Paste it straight into the agent chat.
  - **Open in… (v1)** offers T3 Code or Codex first for a matching worktree. Copy the checkout path, or open the folder in VS Code, Cursor, Explorer or Windows Terminal. Claude handoff uses the clipboard.

  This closes the loop: *agent writes → you review → feedback goes back to the agent*.

### 1.5 The next step: AI-first commit and pull request: **v1** (commit), **v1 · redesign** (one button, pull request)
- **Why:** the user rarely wants to write commit summaries by hand, and with agents the message, the pull request title and its description are all delegated. What stays human is the decision. Most Git clients put empty text fields first and treat automation as an extra. This app **inverts that**: automatic is the default, and manual writing is the progressive-disclosure path.
- **One button at the top right of the Review is always the next step.** Review and feedback take visual priority while work remains.

  | State of the work | Button | In the menu beside it |
  |---|---|---|
  | Recent file changes | "Files changed just now", with **Skip wait** | |
  | Uncommitted files | **Commit 1 file**, **Commit all N files** or **Check versions** | Choose which files · Write the message myself · Commit and push |
  | Committed, not pushed, on its own branch | **✦ Open pull request**. It says "N files not reviewed" when some are | Push only · Open as draft · Write the title and description myself |
  | Pull request open | Its number and checks, and **Open on GitHub** | |
  | No remote on GitHub | **Push N commits** or **Publish branch**, never a pull request | |
  | `gh` can’t say | Its reason, and **Try again**. Push stays in the header | |
  | Main folder with commits to push | **Push N commits** | |
  | Everything committed, no remote | **Publish to GitHub…** | |

- **Commit when each path has one version:**
  1. Clicking uses the configured writer from Settings → AI. The writer receives the included patch and writes a summary and a description. Inline progress reads "Writing message…" and can be cancelled. It also receives recent subjects. Files that usually hold secrets are named without their contents. Context from convention files is planned.
  2. The app commits immediately. Hooks run normally. Two cases open the form instead: a new file that usually holds secrets, which stays unticked, and a message whose layout needs a look.
     When a hook refuses the commit, **Copy for your agent** copies the hook’s output, the exact files and what the agent may not do.
  3. A message shows what was committed, with **Edit message** and **Undo** for eligible app commits. The backend checks HEAD, the reflog and local remote-tracking refs. Publishing elsewhere can escape those local checks. See [CONCERNS §2](CONCERNS.md#2-ai-commit-new-feature-see-features-15-concerns).
- **Selected files.** Choose which files to commit starts empty for several paths. Select a path to prepare a patch. Check versions opens the form with all paths included when there are partial stages. An optional draft fills an empty message without committing. Changing the selection clears an untouched draft or warns about edited text. Confirm separately.
- **Pull request:**
  1. The chosen writer writes the title and description from the branch's commit messages and the names and line counts of its files. With a pull request template, the form opens with the template below the draft.
  2. Once `gh` has read the repository, the app pushes the branch and runs `gh pr create`. From a person’s fork it opens the pull request upstream. From an organization’s fork, which `gh` doesn’t support, it opens GitHub’s own page in the browser.
  3. A message shows the number and title, with **Edit title and description** and **Open on GitHub**. Editing reads the text on GitHub first and warns when it changed. There is no preview first, by the owner's decision, and a pull request has no Undo ([CONCERNS §2b](CONCERNS.md)).
  4. From then on the header shows the pull request's number and checks. Its state is read through `gh` when the checkout is opened or fetched, also for the one restored at startup, and when its branch changes. That is the only network request without a click, and it only reads. Nothing polls in the background.
  - **Generate title and description** in the manual form fills both fields for editing when the configured writer is available. Publishing requires the form's Open pull request button. The app does not merge.
- **Nothing commits, pushes or opens a pull request without a click.** A first push also asks before setting the branch's upstream in local Git config. This includes Commit and push and pull requests for branches without an upstream.
- **Manual work and previews.** "Write the message myself" opens the summary and description fields. "Choose which files" opens the same form with the checkboxes expanded. Use Generate message there to review a draft before committing.
- **Fallback.** Without a writer the form opens for manual entry. If `gh` is missing or signed out, the next step can offer Push and explain how to enable pull requests.
- **Rules:** drafting runs non-interactively with no tools, after a one-time disclosure per route that names the recipient and who pays. A draft over the input limit, or any failure, falls back to manual entry and never to another route. AI review shares the Settings › AI switch and is read-only inside the checkout.
- **Routes (2026-12-11):** drafts through Claude Code (subscription or Anthropic key), Codex (ChatGPT plan or OpenAI key), OpenCode with a chosen model, or the DeepSeek or OpenAI API. Review through Claude Code or OpenCode. API keys live only in Windows Credential Manager. Evidence and the routes left out (Vercel AI SDK and Gateway, OpenRouter) are in the [decision record](spikes/ai-commit/MODULAR-AI.md).
- Concerns and open questions: [CONCERNS §2](CONCERNS.md) and [§2b](CONCERNS.md).

### 1.6 Agent recognition: **v1** (labels only)
- **Signals:**
  - **Worktree paths:** `<repo>/.claude/worktrees/*`, `~/.codex/worktrees/<hex>/<repo>`, `~/.t3/worktrees/*`.
  - **Branch prefixes:** `claude/`, `worktree-`, `codex/`, `cursor/`, `copilot/`, `t3/`.
- **How it's used:**
  - A folder shows the tool's letter and name. Signals are **display only** and never change behaviour.
  - Commits carry no agent badge. Agents almost always commit as the human, and trailers are inconsistent: a 26% median per repo here. A badge that is right a quarter of the time misleads.

- **First-class tools:** Claude (Code and Desktop), Codex, and **T3 Code**, the most-used tool on this machine (67 of 91 worktrees). Cursor and Copilot are recognized too.

### 1.7 Coexisting safely with running agents: **v1**
- Background reads never take git locks (`--no-optional-locks`), so the app can't cause the "`index.lock` exists" failures agents hit with other tools.
- Writes happen only on your click. They check for locks first, retry politely, and **never delete lock files**.
- Worktrees an agent has locked (Claude locks running sessions) have destructive actions disabled.
- An unfinished rebase or merge, whoever started it, replaces the next step with what is left: the files in conflict, continue, or abort ([§4](#4-git-actions)).
- Nothing is written into your repos or global git config without an explained opt-in.

### 1.8 Free up space on Windows

Choose **Cleanup** in the sidebar footer or on the collapsed rail. **Settings → Free up space** and **Ctrl+K** also open it. The palette matches “cleanup”, “clean up”, “disk” and “storage”. Scanning starts on entry and makes no project changes. Add a parent folder to discovery from **Scan locations**. Check registered worktrees even outside those folders, standard agent locations and local branch history. The gauge shows free capacity on each represented fixed local drive. Cleanup skips projects with a registration on an unsupported drive. File sizes are logical bytes and never a promise of space reclaimed. See the [interaction design](design/CLEANUP.md), [earlier measurements](research/08-cleanup-disk-spike-results.md) and [agent research](research/14-agent-cleanup.md).

- **Compress build files** applies NTFS compression in place to eligible files in ignored top-level build folders of quiet linked checkouts. A tracked ignore rule and a verified inventory are required. This preserves contents even when a build folder contains something unique. Savings vary.
- **Remove worktrees** permanently removes a verified, clean, merged, quiet, ordinary linked checkout while retaining its branch. Unknown data, ignored files, ambiguous ownership, locks, the open checkout and recognized managed worktrees prevent removal. A paused custom session can escape detection. Close sessions before confirming.
- **Delete local branches** requires an unused local topic, at least 24 hours since recorded activity and proof that the primary branch retains the tip and all recorded earlier tips. The action deletes the reflog. **Cleanup history** can recreate an unused name while the saved commit is still reachable from that primary branch.
- **Kept out of cleanup** explains exclusions and shows unmatched folders, possible extra copies with identical origin URLs, main repositories and protected work. No repository deletion. Tool names are hints. Opt in per visit to see the thread ID from a matching Codex ownership record. No transcript, general session database or agent API access.
- Nothing starts selected. Filter by target drive and search. Choose individual rows, all matches in a group or a shortcut above the results. **Select all** stays visible for a single eligible match and disappears for zero matches. Checkouts with saved notes or an unfinished draft are protected from removal. **Review all folders** combines eligible build files and worktrees. Branches require a deliberate choice. **Skip remaining branches** keeps completed folder checks usable. **Review** lists every selected path, including filtered-out rows. Cancel revokes the confirmation. Each item is rechecked after confirmation. A failure stops the remaining batch. Interrupted work can be partial. Inspect the result and [safety limits](CONCERNS.md#4b-free-up-space).
- No automatic or scheduled cleanup, forced removal, remote writes, pruning, garbage collection, ignored-file deletion, process management, or agent data cleanup.

**Later workflow ideas**
- **Overlap warning:** flags files touched by more than one active worktree of the same repo, before parallel agents collide.
- **"Settled" notification (opt-in):** an OS toast such as "web-app: 12 files changed, settled", sent when an agent stops writing.

### 1.9 Deeper agent integration: **v1.2**
- **`getcontext` CLI and `getcontext://` deep links:** `getcontext open <path>` focuses a worktree. `getcontext notify --cwd … --event done` lets a **Claude Code `Stop` hook** or **Codex `notify`** mark a worktree "ready for review". The app provides copy-paste hook snippets but never edits agent config itself.
- **Session awareness (opt-in, read-only):** reads `~/.claude/sessions`, Codex's thread list and T3 Code's local state (to be researched) to show "Agent working" and a readable session title. It reads only cwd, status and title; never transcripts or credentials. The redesign works on what Git knows. Session titles on Recent work rows are a later, optional overlay.
- **Pull requests from cloud agents** that have no folder on this computer, listed in Recent work: later and opt-in, because they need network calls in the background. Creating a pull request and showing its status for the open checkout moved to [§1.5](#15-the-next-step-ai-first-commit-and-pull-request-v1-commit-v1--redesign-one-button-pull-request).

### 1.10 Deliberately **out**
Launching or orchestrating agents · built-in chat or terminal · API keys anywhere but Windows Credential Manager · switching AI routes on the user's behalf · any AI run the user did not click for (background review, automatic diff summaries, risk scores) · committing, pushing or opening a pull request without a click · issues and team features · transcript or checkpoint viewers · injecting messages into running agent sessions · auto-deleting worktrees · MCP server in v1. An MCP endpoint that lets an agent *pull the human's review notes* is the one idea worth revisiting later, and it fits the hand-off philosophy.

The sanctioned AI features are commit messages, pull request titles and descriptions, review findings and a reading order. Each runs on a click through the selected route. Direct APIs are for drafts only. AI review was on this list until 2026-12-10, when the owner approved it on those terms ([REDESIGN §9](design/REDESIGN.md)).

---

## 2. Multi-repo features

| Feature | Status | Notes |
|---|---|---|
| Add 1..n root folders; repos **stream in** as found | v1 | 177 repos in 0.2 s here; no import step |
| Clone repository from a Git URL | v1, Windows | Empty workspace and command palette. Choose the exact destination and review the checkout when ready. [Clone design](design/CLONE.md) |
| Live discovery | v1 | Watches root folders for new or removed repos |
| Submodules | v1 | Read from `.gitmodules` |
| Nested repos inside ignored paths | v1 | Hidden by default; "Scan inside repos" is manual |
| Sidebar: **Recent work** | v1 · redesign | Every piece of work with unread files that changed in the last 3 days, grouped by repository. The repository heading opens the main folder. **Uncommitted** lists every available folder with local edits regardless of age or review state. Both filter counts refer to folders. **Open on first run, then as the user left it.** Collapsed, it is a rail with Work (and its count) and Settings. [Redesign](design/REDESIGN.md) |
| Fast repo and worktree switching | v1 · redesign | The repository name opens the switcher, which identifies the folder and offers other checkouts. The branch name has its own menu (§4). Ctrl+P searches all checkouts. Ctrl+Shift+J visits the next recent folder to review outside the write window. Existing rows keep their relative order during pointer and keyboard interaction. |
| What a row says | v1 · redesign | The tool's letter, the branch or the work's name, when it last changed, files to review, and uncommitted files. No separate badges. Two rows that would read the same get the folder name. In To review, pointing at a row turns its letter into the Reviewed checkbox for the folder ([§1.3](#13-review-one-continuous-read-with-marks-that-survive-a-commit-v1--redesign)) |
| Hide repo, remove folder | v1 | — |
| Missing repo | v1 | Greyed state with Locate… / Forget |
| Cross-repo search (commit subjects, file names) | v1.1 | — |

## 3. Reading and reviewing

| Feature | Status | Notes |
|---|---|---|
| Tabs: **Review · History · Files** | v1 · redesign | Review replaces Changes ([§1.3](#13-review-one-continuous-read-with-marks-that-survive-a-commit-v1--redesign)) |
| Diff viewer | v1 | **Unified is always the default** (user decision); split is opt-in via the diff menu or `S` and remembered once chosen. Word-level changes; syntax highlighting; find; copy |
| Multi-file diff | v1 | One page for the whole piece of work, with sticky file headers |
| Large or awkward files | v1 | Binary placeholder; image preview; a diff over 20,000 lines is drawn only on a click; "line endings only" notice; generated/lock files collapsed |
| Diff scope | v1 · redesign | One scope: everything against the base branch, grouped as Uncommitted and then each commit. The `Uncommitted · Branch vs base` switch goes |
| History | v1 | Virtualized, unreviewed commits marked. Search, one file’s history and commit actions in [§4](#4-git-actions) |
| Files | v1 | Lazy tree plus read-only viewer at any ref; changed files marked; Ctrl+P go-to-file |
| Blame | out | Ask the agent |
| Single-lane graph gutter | later | — |
| Show only what is new | v1 · redesign | On a file that changed after it was reviewed ([§1.3](#13-review-one-continuous-read-with-marks-that-survive-a-commit-v1--redesign)). Replaces the v1.2 "since you looked" interdiff. How the earlier version is found without copying file contents is open ([CONCERNS §2b](CONCERNS.md)) |

## 4. Git actions

What accepting, rejecting and shipping agents' work needs, and nothing more. Each action appears where its situation does: the next-step button, a file's or commit's ⋯ menu (also on right-click), the branch menu or the palette. The branch name is the only always-visible control the everyday Git work added. [Why these](PROPOSAL.md#everyday-git-2026-12-22)

| Feature | Status | Notes |
|---|---|---|
| **✦ AI-first commit** | v1 | The next-step button generates the message via the user's agent CLI and commits. Edit or undo afterwards. Manual fields are progressive disclosure (see §1.5) |
| **✦ Pull request** | v1 · redesign | One click pushes the branch and runs `gh pr create` with an AI-written title and description. Status for the open checkout (see §1.5) |
| Choosing files | v1 | All files are included. "Choose which files" in the commit menu shows per-file checkboxes, with "Select reviewed" |
| Any file, any hook | v1 | Binary, large, LFS and non-UTF-8 files, renames and links commit like in Git. Hooks and signing run without a time limit and can be stopped. A hook that reformats files gives a version to review first |
| Fetch / Pull / Push / Publish | v1 | Shown when relevant. Fetch gets every branch and forgets deleted ones. A branch without its own remote branch is published under its own name, never onto another one. The main button shows how far a push is, and it can be stopped |
| Diverged branch | v1 | A choice: merge the remote's commits, or replace the remote after its commits are listed (force with lease) |
| Branches | v1 | From the branch name: switch, create, check out a remote branch, rename, delete with undo. Local changes come along; when Git would overwrite some, they can be set aside first. A branch open in another folder opens that folder |
| Update from the base, merge into the base | v1 | Conflicts are predicted before anything starts. "Merge into main" accepts work without a pull request, with its commits kept or as one commit. In the branch menu, beside Pull request and Push, and in the palette |
| Conflicts and unfinished operations | v1 | The files in conflict, each with "use this side", open in the editor, or one prompt for the agent. Continue or abort a merge, rebase, cherry-pick or revert, whoever started it. No merge editor |
| Discard | v1 | The current version goes to the Recycle Bin first. Undo in the message |
| Set aside (Git stash) | v1 | Per branch, with untracked files. Restored exactly, or not at all |
| Ignore a file, its type or folder | v1 | Adds one line to `.gitignore` |
| Undo last commit, revert a commit | v1 | Undo while it is unpushed; the message goes back into the form. Revert adds a commit |
| History | v1 | Search by text, author or ID; one file's history; the full message; copy the ID; view on GitHub |
| Create a repository, publish it to GitHub | v1 | In a folder that has none. Private unless changed |
| Amend, partial-file commits, blame, graph, tags, interactive rebase, cherry-pick UI, merge editor, LFS, submodule and remote management | out | An agent or a terminal does these on request. Undo and commit again covers amend |

## 5. Shell and experience

| Feature | Status | Notes |
|---|---|---|
| Command palette | v1 | Ctrl+K, with Ctrl+Shift+P as an alias; every action with its shortcut shown |
| Keyboard accelerators | v1 | J/K between files, Enter on a code line starts a note, arrow keys in menus, Ctrl+K, Ctrl+P; listed in a `?` sheet; everything also clickable. The redesign's full key list is not settled |
| Themes | v1 | Dark / light / match Windows. The standard green and red are chosen so that colorblind people can tell them apart, and signs and bars say it too. Settings has teal and orange colors as well |
| Responsive | v1 | The sidebar collapses to a rail on narrow windows. The diff stays unified at every width unless the user chose split. The work list folds to a rail at 900 px. Notes move below the diff at 810 px and narrower |
| Settings access | v1 | A settings button in both sidebar states, plus the command palette |
| Settings and onboarding | v1 | Settings view; a screen when Git is missing or too old; folders Git won't read because of their owner; missing repositories; About with diagnostics to copy |
| Startup problems | v1 | Damaged or locked app data is explained in a dialog and set aside only on a click. A second launch focuses the first window |
| Mica / vibrancy window materials | later | — |
| macOS and Linux | later | — |

---

## 6. How to judge a new feature idea

Ask, in order:
1. **Does it help the human see, understand or accept what an agent did?** → candidate.
2. **Does it hand control back to the agent with better context?** → strong candidate.
3. **Does it make the app a place where work happens** (running agents, chatting, editing code, terminals)? → **out**.
4. **Does it run AI without a click, or outside the route the user chose?** → out. Use the chosen route on a click instead, as AI commit does.
5. **Would a GitHub Desktop user understand it without a tutorial?** If not, hide it behind the palette.
6. **Does it add another always-visible control?** → justify it against the visual-clutter and cognitive-load criteria ([CONCERNS §1](CONCERNS.md)), or put it in tier 2 (hover/selection) or tier 3 (menus/palette).
