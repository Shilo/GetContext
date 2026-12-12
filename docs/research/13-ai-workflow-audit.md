# Who checks the work when several agents finish?

December 12, 2026 · [Design decisions](../design/WORKFLOW-AUDIT.md) · [Verification](../STATUS.md) · [Earlier investigation](12-parallel-review.md)

## What we can claim

The owner routinely moves between T3 Code, Claude and Codex on Windows. The design problem is picking up changes left by any of them, including work outside an active session. We have direct evidence of that need from the [brief and feedback](../../AGENTS.md). We have no population estimate for the share of development done by agents. This review treats heavy agent use as the target context. It does not assume that most developers or commits fit it.

I compared current product documentation, official Git references, empirical studies, interaction guidance, prior prototypes, feedback, the running frontend and a local Windows build. Two independent code and visual critiques challenged the initial implementation. Their observations were hypotheses until checked in code, tests or captures. Vendor documentation describes capabilities. It cannot tell us how quickly people can complete a task here.

## The market already moved

| Existing experience | What a user can already do | Consequence for this client |
| --- | --- | --- |
| [GitKraken Desktop Agents](https://help.gitkraken.com/gitkraken-desktop/agents/) | Launch sessions and isolate work in worktrees. Multiple sessions can also use a checkout. | A worktree is a Git boundary. A tool badge cannot prove authorship, session identity or whether work is finished. |
| [Cursor Agents Window](https://cursor.com/changelog/3-0) | Run parallel agents across projects and environments. | Another agent launcher entails a second place to manage tasks. Let the user keep their original sessions. |
| [GitHub agent management](https://docs.github.com/en/copilot/concepts/agent-capabilities/choosing-and-delegating-agent-work/agent-management) | Follow delegated work through a session and a pull request. | A publication queue misses unsent edits, untracked files and work without a pull request. |
| [Claude Code Desktop](https://code.claude.com/docs/en/desktop#review-changes-with-diff-view) | Inspect changes in the session and communicate corrections. | Line feedback belongs near code. A local client adds value when the session changed or the user needs several tools in one view. |
| [Codex worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees) and [code review](https://learn.chatgpt.com/docs/code-review?surface=app) | Isolate work in linked folders and examine revisions. Detached work is a real case. | Name the folder and branch state, support revisiting a version, and avoid implying that every checkout is ready to publish. |
| [GitHub Desktop](https://docs.github.com/en/desktop/making-changes-in-a-branch/committing-and-reviewing-changes-to-your-project-in-github-desktop) | Choose changes and get help writing a commit message. | Generating text alone offers little differentiation. The harder task is finding a leftover change and knowing exactly what the writer and commit will receive. |
| [GitHub pull request review](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request) | Track viewed files and fold finished diffs. | Keep explicit progress, apply it locally before a pull request exists, and bring changed files back. |

The opportunity is a short route from *which folder needs attention?* through *what changed after I read this?* to *what should I send back or save?* The same route must work offline, without an agent account and after a tool exits. The client can observe the local Git state. It cannot infer whether the agent accomplished its task.

## What helps a human review

- [Duma et al. on reviews of AI-generated pull requests](https://arxiv.org/abs/2605.02273) found sparse recorded review and substantial automation in their GitHub sample. A lack of recorded comments does not establish that nobody read the code. We therefore avoid labeling a file reviewed because a tool inspected it or because it crossed the screen.
- [Ogenrwot and Businge](https://arxiv.org/abs/2601.17581) compared 24,014 merged agentic and 5,081 merged human pull requests. Commit counts and files touched differed. Their merged sample excludes abandoned and uncommitted work. Both papers use AIDev, so these are related observations. Neither establishes an ideal file threshold. Grouping by commit aids orientation, while a path should still have one place in a review.
- [Google’s observational case study](https://research.google/pubs/modern-code-review-a-case-study-at-google/) and [guidance on navigating a change](https://google.github.io/eng-practices/review/reviewer/navigate.html) support getting context and locating central files early. A reader can start with a route or schema, then its callers and tests. Sorting by churn as a risk score would privilege lockfiles and miss small permission changes.
- [Anthropic’s study of coding skills](https://www.anthropic.com/research/AI-assistance-coding-skills) examines learning an unfamiliar library with AI help. It suggests caution around passive delegation. It cannot predict review speed or defect detection in this app. Keep the diff directly accessible, make guidance optional, and show files the model did not mention.

These findings support the tasks. They do not prove the new UI saves time. The [participant protocol](../design/WORKFLOW-AUDIT.md#what-still-needs-people) measures comprehension, errors and completion alongside speed.

## Git semantics that change the interaction

[Git worktree](https://git-scm.com/docs/git-worktree) describes linked working trees with separate HEAD and index state. [Git status](https://git-scm.com/docs/git-status) distinguishes index, working tree and untracked changes. [Git diff](https://git-scm.com/docs/git-diff) distinguishes comparing a commit to the working tree from comparing the index to either endpoint.

Consider a tracked file with version A in HEAD, B staged and C on disk. Concatenating A→B and B→C can disclose text found only in B. A working-file draft needs A→C. A staged draft needs A→B. The prepared commit must still reject drift before writing. The fix limits the draft payload, while a separately requested reviewer may read other checkout files. These two permissions must stay distinct in Settings.

A commit list is a bounded explanation for an aggregate diff. A merge resolution or a path older than the fetched slice can lack a corresponding entry. Missing ownership supplies no evidence of age. A timeout supplies no evidence that a worktree is clean. Both cases require visible uncertainty.

## Interaction and appearance references

| Reference | Application and limit |
| --- | --- |
| [Nielsen’s heuristics](https://www.nngroup.com/articles/ten-usability-heuristics/) | Name the unit of a count. Keep recovery next to partial results. Hide credentials until needed. The number of controls alone is a weak proxy for comprehension. |
| [Microsoft Guidelines for Human–AI Interaction](https://www.microsoft.com/en-us/haxtoolkit/ai-guidelines/) | Explain who sees text, preserve user control, allow dismissal, and retire stale answers. A confident empty answer cannot guarantee correctness. |
| [Windows typography](https://learn.microsoft.com/en-us/windows/apps/design/style/typography) | Use native UI fonts, a 14 px reading baseline and quieter captions. Assess code separately from shell labels. The 13 px code size is a product choice. |
| [Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/) and [modal dialogs](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | Keep buttons operable by keyboard, expose their states, move focus to the requested file and allow Escape. Verify Enter does not also fold the destination. |
| [Text contrast](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum), [non-text contrast](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html), [use of color](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html) and [unobscured focus](https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured-minimum.html) | Aim for at least 4.5 to 1 for ordinary text and 3 to 1 for meaningful control boundaries. Preserve signs, words and focus cues. A background tint by itself cannot convey change type. Screenshots cannot certify compliance. |

## Decisions to revisit with evidence

The three-day window can hide an older clean branch. Keep search available and measure misses. The nine-file transition is an experiment that limits initial reading effort. Compare four, eight, nine and thirty files with real reviewers. Persistent controls still exceed the earlier target. A session dashboard, automated summary, cross-repository commit and inferred risk badges all introduce new decisions or permissions. Reconsider them only if participants repeatedly need them and can verify the result.
