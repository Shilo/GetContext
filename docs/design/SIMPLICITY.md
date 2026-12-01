# Simplicity review

The common task is to identify a checkout, see which files changed, read the diff, and return to the agent with context. Use the same dirty T3 Code worktree and selected file when comparing layouts. Keep unified diff as the initial view at every width.

## What the baseline exposes

An independent review counted 29 interactive controls outside repeated content rows and native window buttons in the first archived collapsed Changes screen. The handoff baseline adds Settings to the collapsed rail. Passive labels and telemetry also compete for attention.

| Baseline area | Tier 1 · visible by default | Tier 2 · shown for the task or state | Tier 3 · switcher, menu, Settings or Commands |
|---|---|---|---|
| Title bar | Commands with `Ctrl+K` | — | Theme and colorblind palette. The checkout header replaces the breadcrumb. |
| Sidebar | What's new, one stable project shortcut, expand, Settings | Low-disk alert may replace the shortcut. Expanded rail shows named projects and a single activity signal. | Add or manage folders, folder filter, hidden repositories. Use one activity order in the expanded rail and repository selector. |
| Checkout header | Repository selector, checkout selector with branch and tool, one Sync action | Quiet exceptional state for rebase, merge, lock, detached HEAD, or missing location. | Alternate sync actions, Open in, all checkout and agent metadata. |
| Review list | Changes, History, Files, and `Commit N files` when eligible. Put the local changed-file count on Changes. | Choose files reveals checkboxes and Select all. Show comparison base when comparing. Preserve the visible content when an update arrives and offer a refresh cue. | Branch comparison, manual commit, Commit & push, file search, and staging actions. |
| Diff | Selected file heading and the diff are content. | File actions, Viewed, folding, per-file totals, line selection, and Copy as prompt. Make actions available on focus and through Commands. | Split/unified, wrap, whitespace, and find. Keep the menu for these within reach from the selected file. |
| Footer | — | Show transient progress, result, or actionable error at the affected region. | Shortcut sheet, sync recency and details. |

The first separate-switcher proposal had 12 default controls in the dirty Changes state with hand-off inside a menu. Count each independent hit target and each independently drawn status label outside repeated content rows. Record exceptional states separately.

## Comparisons

| Reference | Published evidence | Pattern to test |
|---|---|---|
| GitHub Desktop | Six controls in the GitHub documentation crop of the repository bar and tabs, including the disabled select-all. | Give the current checkout a stable location and change the sync verb with state. [GitHub Desktop guide](https://docs.github.com/en/desktop/overview/creating-your-first-repository-using-github-desktop#the-github-desktop-repository-bar) |
| Linear | Three controls in the published Inbox header crop. Linear supports collapsing the sidebar by mouse, keyboard and command menu. | Keep details in rows and give navigation several discoverable entry points. [Inbox screenshot](https://linear.app/changelog/2024-03-20-new-linear-ui) · [Collapsible sidebar](https://linear.app/changelog/unpublished-collapsible-sidebar) |
| Arc on Windows | Command actions and shortcut hints with access to the app menu while the sidebar is hidden. | Give Commands one persistent entry. [Windows release notes](https://resources.arc.net/hc/en-us/articles/22513842649623-Arc-for-Windows-2023-2026-Release-Notes) · [Arc command actions](https://start.arc.net/command-bar-actions) |
| Things and Apple Notes | Things shows two non-window header controls in the published Mac Today crop, excluding task checkboxes. Apple Notes documents a menu route to restore folders. | Make the current context actionable. Preserve the list and detail relationship while hiding outer navigation. [Things features](https://culturedcode.com/things/features/) · [Apple Notes guide](https://support.apple.com/en-bh/guide/notes/apd8b73d28be/mac) |

Published crops have different boundaries. The counts describe each crop and inform control placement.

### Current Git and agent tools

| Reference | What the current product documents | Implication |
|---|---|---|
| GitHub Desktop 3.6 | Repository, Worktree and Branch are separate. Worktree shows branch and directory, with a search field and main/linked groups. | Named scopes and visible checkout identity are familiar. The handoff's pre-3.6 comparison is superseded. [Worktree guide](https://docs.github.com/en/desktop/making-changes-in-a-branch/managing-worktrees-in-github-desktop) |
| Fork and Tower | Fork combines Quick Launch with tabs, including vertical tabs, and remembers view state per worktree. Tower can discover repos for batch import and open a worktree from the sidebar or branch. | Preserve the review position per checkout. Use paths to disambiguate and keep search convenient. [Fork for Windows](https://git-fork.com/releasenoteswin) · [Tower worktrees](https://www.git-tower.com/help/guides/worktrees/checkout/windows) · [Tower discovery](https://www.git-tower.com/help/guides/manage-repositories/add-existing-repository/windows) |
| Sublime Merge and OpenTig | Sublime Merge combines repository tabs and a Switch Repository command. OpenTig preserves project order, separates repo/worktree/branch selection, and waits for fresh Git state before writes after switching. | Preserve a stable navigation route and keep cached review coupled to its checkout identity. [Sublime Merge releases](https://www.sublimemerge.com/download) · [OpenTig workflows](https://opentig.com/docs/features/) |
| GitKraken and GitButler | GitKraken groups repo and worktree tabs and filters by branch or folder. GitButler supports both ordinary linked worktrees and shared-folder parallel branches. | Search the working directory identity and branch together. Maintain compatibility with standard Git worktrees and keep GitButler's parallel-branch state outside the review model. [GitKraken worktrees](https://help.gitkraken.com/gitkraken-desktop/worktrees/) · [GitButler parallel agents](https://docs.gitbutler.com/ai-agents/parallel-agents) |
| VS Code, T3 Code, Claude and Codex | VS Code can focus Changes on one repo or worktree and clean up its agent checkouts. T3 offers local diff and commit review. Claude and Codex include in-session review. | Judge the client on finding changes across tools and preserving review state after an agent commits, against the user's existing workflow. [VS Code repositories](https://code.visualstudio.com/docs/sourcecontrol/repos-remotes) · [VS Code worktree cleanup](https://code.visualstudio.com/docs/agents/run/worktrees#clean-up-session-worktrees) · [T3 source control](https://github.com/pingdotgg/t3code/blob/main/docs/user/source-control.md) · [Claude Code desktop](https://code.claude.com/docs/en/desktop) · [Codex review](https://developers.openai.com/blog/mastering-codex-remote-for-engineering) |
| Kepler and Worktrunk | Kepler puts selected lines and an optional note into an agent hand-off. Worktrunk focuses its first-level commands on list, switch, and remove. | Preserve the file, line and selected snippet in Copy as prompt. Keep cleanup a separate destination. [Kepler review](https://help.gitkraken.com/kepler/review-changes/#review-comments) · [Worktrunk](https://worktrunk.dev/) |
| Raycast and Outlook | Raycast offers useful choices before typing and contextual actions after choosing a result. Outlook distinguishes selection, a delay and explicit read actions. | Give the picker meaningful initial rows. Scope automatic viewed state to rendered content and keep it reversible. [Raycast search](https://manual.raycast.com/search-bar) · [Outlook reading pane](https://support.microsoft.com/en-us/outlook/mark-a-message-as-read-or-unread-in-outlook) |

Findlater and McGrenere's 27-person experiment found its static split menus faster than its adaptive implementation. Cockburn et al. modeled novice visual search and learned selection separately. Bergman et al.'s file retrieval studies found participants favored navigation. These studies support stable ordering and a browse path alongside search. Checkout selection has its own usability questions. [Static and adaptive menus](https://doi.org/10.1145/985692.985704) · [Menu performance](https://ir.canterbury.ac.nz/items/fd5ec0a7-03bf-4b08-a1a9-ba211be3d837) · [File retrieval](https://doi.org/10.1145/1402256.1402259)

## Independent critique

- Collapse the rail at every width on first run. Remember the user's explicit choice. A rail tile should reopen the last reviewed checkout for that project and expose its name on hover and keyboard focus.
- Freeze activity ordering while a switcher is open. Search `repo · branch` and allow one-step jumps to matching checkouts. Disambiguate duplicate names with a location.
- Give branch comparison a read-only state with a way back to local changes. Show the commit action only where users can see and select the files it will commit.
- Keep progress in the commit area while the CLI writes the message. Show Edit and Undo after committing. Also make them available in History while the commit remains unpushed HEAD.
- Give T3 Code the same position as Claude and Codex in Open in. Gate exact checkout hand-off on verified routing. Label a copy-path fallback by that action.
- In Free up space, show estimated reclaimable space and available disk space together. One button opens the rebuildable-file review. Finished worktrees, leftover folders, Review and Kept each have a disclosure row. Confirm precise scope and surface skips and partial results.

## Design debate and agreement

The first round defended three options. Rail-first excels at visiting a small fixed set and becomes harder to scan when projects have similar initials or the working set grows. Separate repository and checkout selectors expose the distinction immediately and make pointer-only discovery clear. A combined selector keeps checkout selection atomic and frees a toolbar position for the hand-off, but needs an obvious way to browse without remembering a name.

In the second round, reviewers exchanged those objections and agreed to a **single repository and checkout selector with a visible Open in action**. The first view lists the current repository's checkouts under its name. **Browse repositories** remains above the scrollable results. Opening a repository there shows its checkouts while the current diff stays in place. Choosing a checkout changes the review target. Global search matches repo, branch, folder, path and commit ID. The selected checkout and any ambiguous result show the shortest useful path qualifier. Detached checkouts also show a short Git object ID. Tool labels describe recognizable provenance, and recent changes describe file activity.

| Task | Agreed combined selector | Two selectors with the same labeled hand-off |
|---|---|---|
| Switch within the current repo | Open picker, choose checkout | Open checkout picker, choose checkout |
| Open a known checkout in another repo | Open picker, type, choose exact result | Open picker with global results, type, choose exact result |
| Browse to an unfamiliar repo's specific checkout | Open picker, Browse repositories, choose repo, choose checkout | Open repo picker, choose repo, open checkout picker, choose checkout |
| Return to an agent | Open in, choose tool | Open in, choose tool |
| Dirty Changes controls | 12 | 13 |

The combined budget is four rail targets (What's new, stable project shortcut, Expand, Settings), four header controls (picker, one state-specific Sync action, Open in, Commands), and four review controls (Changes, History, Files, Commit). A low-space shortcut may use the stable project slot when actionable. The unified diff and file list are the main content. Keep the tier table as the placement map for secondary actions. The other layouts are retained as [interactive comparisons](simplicity/README.md).

The [working prototype](mockup.html) passed automated Edge checks at 1440, 900, and 720 px with 12 default dirty Changes controls and no standalone badges. The walkthrough exercised keyboard and pointer selection, duplicate and detached checkout search, disappearing results, AI commit progress and cancellation, and cleanup confirmation and partial results with fixtures. [Captures and checks](screenshots/simplicity-review/README.md)

Hold order and highlighted identity steady while a picker is open. Match duplicate names by path and keep an unavailable result in its position while the view is open. Escape returns focus to the trigger. Switching and searching select a directory for inspection. Sync, commit and hand-off bind to that exact target, even if the reader changes views while an action is pending. Open in uses the verified destination where available and labels copy-path and prompt fallbacks by what they do. [Combobox keyboard guidance](https://www.w3.org/WAI/ARIA/apg/patterns/combobox/)

The deciding counterexample is failure to find Browse repositories with a pointer when the separate repository trigger works unaided. Reconsider the combined design if users also take more wrong-target actions in duplicate-name or detached-checkout scenarios. Keep the hand-off visible in both test variants so the test can distinguish navigation from command discovery.

## Five-second check

Randomly assign a first exposure to a layout. Show default Changes for five seconds. Hide it and ask participants familiar with GitHub Desktop to identify the checkout, name one changed file, and say where they would start reviewing. For interactive tasks, counterbalance the two finalist layouts. Use a catalog of 200 repos, duplicate repo names, two detached worktrees at the same commit, live discovery, and exact and unnamed targets. Ask for an in-repo switch, a pointer-only browse using a parent-folder clue, a search for a known checkout, finding unattended changes, and a hand-off to the correct T3 checkout. Record unaided answers, first clicks, time, backtracking and wrong destinations. Check the unnamed-change task once in the participant's current agent tool. Expert walkthroughs can find layout problems. Participant comprehension still needs direct observation.
