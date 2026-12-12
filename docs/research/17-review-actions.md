# Finding the next review action

December 12, 2026 · [Decisions and captures](../design/REVIEW-ACTIONS.md) · [Prior research](16-review-clutter.md)

## What the reviewers actually did

The owner had no time to run the exercise. GPT-6.3 Astra at high reasoning and Claude Opus 5.5 at medium effort independently inspected the existing designs and first-click tasks at `1cb26e8`. I reviewed the implementation, made the final choices and implemented them. This is an expert walkthrough. No human first clicks, hesitation times or preference scores were collected. The original exercise repeated three goals on two screenshots. Its six trials did not cover feedback or a crowded workspace.

| Goal | Worktree reader | Simpler review | Decision |
| --- | --- | --- | --- |
| Find everything touched in one checkout | The overview shows a filename and may look limited to that path. | The active tab looks already selected. Files next to it leads to the repository tree. | Spell out Changed files on Review. Call the full tree Browse repo. |
| Return after a second edit | The warning competes with times, tool names and two counts. | The warning is easier to isolate. A revised sixth sibling can still disappear under the limit. | Preserve the amber line. Count revised folders in collapsed overflow and files within a visible folder. |
| Save only the header | The sparkle suggests automation without disclosing selection. | The same small arrow is next to a potentially immediate write. A user expecting a form could click Commit. | Name both sides of the split. Default the explicit subset path to no checked files for multi-file changes. |

## Evidence and tradeoffs

- [GitHub’s review guidance](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/reviewing-changes-in-pull-requests/reviewing-proposed-changes-in-a-pull-request) gives changed paths their own scope with filtering. [OpenAI’s review workflow](https://learn.chatgpt.com/docs/code-review?surface=app) also separates a change inventory from wider context. These are examples of product vocabulary. Neither establishes how often readers will click an already active tab. Keep one target and the keyboard behavior in the [tabs pattern](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/). Retain the visible words in the accessible name for [voice input](https://www.w3.org/WAI/WCAG22/Understanding/label-in-name.html).
- [Microsoft’s split-button guidance](https://learn.microsoft.com/en-us/windows/apps/develop/ui/controls/buttons) separates an immediate operation from related choices. [GitHub Desktop](https://docs.github.com/en/desktop/making-changes-in-a-branch/committing-and-reviewing-changes-to-your-project-in-github-desktop) supports excluding paths from a selection that starts full. That is efficient when keeping almost everything. The client already has an all-files path. A user specifically choosing a subset often wants one stray file. They can check it directly, or Select all and exclude an exception. The extra cost is one click for the latter case.
- [Git’s index semantics](https://git-scm.com/docs/git-add) mean a staged snapshot can differ from the file an agent just edited. A broad commit that prefers staged versions could send unexpected text for drafting. I made a version check mandatory for this case even when the writer is already authorized. The choice defaults to Staged and can be changed before requesting a draft. The writer receives the prepared selection. The user confirms the commit separately.

## Where I disagreed

Opus proposed clicking section counts to open the file list. A section describes only part of the list, and its button already folds that section. I kept one entry point. I also kept unread instead of left, since the work is reading and the nearby commit count has a different meaning. Tool detection is a hint, so I declined to credit authorship with “by T3 Code.” The inline label says AI finding. The findings card names the reviewer. Saved AI notes have no reliable historical provider identity.

Astra recommended keeping both filter counts and clarifying units. I kept them so older reviewed edits can be found without changing filters. Search results can include duplicate task names. Enter moves focus to the first of several matches and only opens a unique match immediately. The first implementation moved focus and then activated the row with the same keystroke. Edge exposed this and the handler now cancels the key’s default action.

Both reviewers supported keeping the continuous diff and the two-column layout. Restoring the prior toolbar would consume reading height. The extra words cost horizontal room, particularly near the sidebar breakpoint. The narrow bar wraps before clipping the actions. The revised copy has not been tested with Narrator, enlarged Windows text or unfamiliar participants.

## What can be measured

The [labelled comparison](../design/first-click.html?labels) compares the preceding and current default screens. It randomizes order, uses less literal tasks, and separates a click on the all-file write from other misses. The [original comparison](../design/first-click.html?previous) remains available. Both stay local. Each version uses a single state to control the comparison. Repeated exposure can teach targets. Only first exposures should be compared across people. Automated clicks test coordinates and scoring only.

More useful live scenarios include an eighth hidden sibling edited since review, six identically named tasks, a selected path outside a search filter, a changed checkout during writer disclosure and two saved notes beside one unfinished draft. [Verification](../STATUS.md) covers functional outcomes. Successful automation cannot predict a new reader’s preference or hesitation.
