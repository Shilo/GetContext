# Reviewing several agents’ work on one computer

> See the [follow-up evidence review](13-ai-workflow-audit.md) for the broader comparison, Git semantics and the implementation that retries missing summaries.

December 12, 2026 · [Implementation and visual review](../design/PARALLEL-REVIEW.md)

## The opportunity

The owner’s workflow starts outside the Git client. After several conversations, which folders have code worth reading, which edits are still on disk, and what should go back to the tool? Those are three different questions. A checkout can have reviewed local changes, unread committed changes, both, or neither.

The earlier [challenge](09-challenge-round.md), [competitive review and counterarguments](10-redesign-research.md) and [local measurements](../spikes/redesign/README.md) make a case for testing this workflow. They do not establish how often all developers use agents or that any current tool lacks AI. The following primary sources were checked for this pass. Product documentation establishes capabilities, not usability or adoption.

## What existing tools already cover

| Evidence | Consequence for this client |
| --- | --- |
| [Codex worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees) describes concurrent chats, a detached starting state and moving work back to the local checkout. [Git worktree](https://git-scm.com/docs/git-worktree) describes main and linked folders and branchless checkouts. | A branch cannot identify every active folder. Preserve checkout identity and path, show useful names for detached work, and allow reading it even when commit is unavailable. |
| [Claude Code desktop](https://code.claude.com/docs/en/desktop#review-changes-with-diff-view) already shows per-file changes, comments and review findings inside a session. [Codex code review](https://learn.chatgpt.com/docs/code-review?surface=app) describes a cross-repository PR inbox, a summary and revision-specific viewed state. | Focus on the period before publication and across tools. Use local Git facts for the overview. Keep line notes near the change and make the outgoing prompt inspectable. |
| [GitKraken Workspaces](https://help.gitkraken.com/gitkraken-desktop/workspaces/) can group repositories from a directory and run operations across them. | Directory discovery is a starting point. Group several checkouts under each repository, navigate across them quickly, and keep writes scoped to the chosen checkout. No bulk commit. |
| [GitHub Desktop commit selection](https://docs.github.com/en/desktop/making-changes-in-a-branch/committing-and-reviewing-changes-to-your-project-in-github-desktop) offers selected changes and Copilot-generated commit text. | Keep familiar checkboxes in the optional commit form. Bind drafting and confirmation to the same prepared selection. Changing a file or version invalidates an untouched draft. |
| [GitHub’s review guidance](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request) uses file navigation, explicit viewed marks, collapse and progress. | Show progress alongside the file list. Include generated files with a separate count. Jumping, reading an AI finding or using search must never grant a review mark. |
| [W3C target sizing](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html) sets a 24 CSS pixel minimum with exceptions. | Preserve the full button hit area while revealing secondary actions on hover or keyboard focus. Test the narrowest supported window and the keyboard path. This is a design constraint, not a WCAG certification. |

## Findings from the project

The [original comparison](../design/redesign/CLUTTER.md) separated chrome from repeated content. The [previous layout](../design/archive/2026-12-12-one-page/README.md) reserved a permanent notes column and counted unreviewed folders near a file count with the same wording. In the code, a recent folder with zero unread files missed the recent list, while its age excluded it from the older-edits disclosure. Generated-only edits had the same problem. Finding those changes required already knowing where to look.

The app already receives the number of local edits, the review state of each file and the exact paths in a prepared commit. This makes the change possible without another repository scan, a model-generated summary, background network calls or storage of file text. The [live Git experiments](../spikes/live-git/README.md) also explain why a reviewer should control when to replace a displayed diff.

## Limits

The three-day review window remains a heuristic. Uncommitted is independent of it. Neither view can account for hidden, unavailable or unsuccessfully scanned folders. The native summary reader has a 500-checkout limit and a 60-second deadline per batch. A recent write is a file event, not proof of authorship or of a running agent. No transcript reading, completion inference, risk scores or remote environment changes were added. The [participant tasks](../design/PARALLEL-REVIEW.md#participant-check) remain necessary.
