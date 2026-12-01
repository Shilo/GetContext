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

The separate-switcher proposal has 12 default controls in the dirty Changes state. Count each independent hit target and each independently drawn status label outside repeated content rows. Record exceptional states separately. Working viewport checks will use the same counting rules.

## Comparisons

| Reference | Published evidence | Pattern to test |
|---|---|---|
| GitHub Desktop | Six controls in the GitHub documentation crop of the repository bar and tabs, including the disabled select-all. | Give the current checkout a stable location and change the sync verb with state. [GitHub Desktop guide](https://docs.github.com/en/desktop/overview/creating-your-first-repository-using-github-desktop#the-github-desktop-repository-bar) |
| Linear | Three controls in the published Inbox header crop. Linear supports collapsing the sidebar by mouse, keyboard and command menu. | Keep details in rows and give navigation several discoverable entry points. [Inbox screenshot](https://linear.app/changelog/2024-03-20-new-linear-ui) · [Collapsible sidebar](https://linear.app/changelog/unpublished-collapsible-sidebar) |
| Arc on Windows | Command actions and shortcut hints with access to the app menu while the sidebar is hidden. | Give Commands one persistent entry. [Windows release notes](https://resources.arc.net/hc/en-us/articles/22513842649623-Arc-for-Windows-2023-2026-Release-Notes) · [Arc command actions](https://start.arc.net/command-bar-actions) |
| Things and Apple Notes | Things shows two non-window header controls in the published Mac Today crop, excluding task checkboxes. Apple Notes documents a menu route to restore folders. | Make the current context actionable. Preserve the list and detail relationship while hiding outer navigation. [Things features](https://culturedcode.com/things/features/) · [Apple Notes guide](https://support.apple.com/en-bh/guide/notes/apd8b73d28be/mac) |

Published crops have different boundaries. The counts describe each crop and inform control placement.

## Independent critique

- Collapse the rail at every width on first run. Remember the user's explicit choice. A rail tile should reopen the last reviewed checkout for that project and expose its name on hover and keyboard focus.
- Freeze activity ordering while a switcher is open. Search `repo · branch` and allow one-step jumps to matching checkouts. Disambiguate duplicate names with a location.
- Give branch comparison a read-only state with a way back to local changes. Show the commit action only where users can see and select the files it will commit.
- Keep progress in the commit area while the CLI writes the message. Show Edit and Undo after committing. Also make them available in History while the commit remains unpushed HEAD.
- Give T3 Code the same position as Claude and Codex in Open in. Gate exact checkout hand-off on verified routing. Label a copy-path fallback by that action.
- In Free up space, show estimated reclaimable space and available disk space together. One button opens the rebuildable-file review. Finished worktrees, leftover folders, Review and Kept each have a disclosure row. Confirm precise scope and surface skips and partial results.

## Five-second check

Show the default Changes state for five seconds. Hide it and ask participants familiar with GitHub Desktop to identify the checkout, name one changed file, and say where they would start reviewing. Then reopen the view and ask them to switch to a different repo's T3 worktree and find its hand-off without shortcuts. Record unaided answers and first interactions for each layout. Expert walkthroughs can find layout problems. Participant comprehension still needs direct observation.
