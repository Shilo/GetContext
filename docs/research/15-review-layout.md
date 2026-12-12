# Where should attention go between agent runs?

December 12, 2026 · [Decision and measurements](../design/WORKTREE-READER.md) · [Previous research](14-interrupted-review.md)

The owner asked us to challenge the whole arrangement. The test case is a reader with several parallel changes who needs to find the right folder, check one concern, give feedback, then decide whether a leftover file belongs in a commit. We have no evidence for a particular percentage of all development being AI-written. This is a product choice for that audience.

## Where another client helps

- [Codex worktrees](https://learn.chatgpt.com/docs/environments/git-worktrees) allow parallel chats and handoff between local and worktree contexts. [Claude Code Desktop](https://code.claude.com/docs/en/desktop) documents configurable worktree locations and branch prefixes. Treat the checkout path as identity. Agent initials help recognition but a branch prefix cannot prove who wrote a file, which session is active or where to send feedback.
- [Codex code review](https://learn.chatgpt.com/docs/code-review?surface=app) already combines discussion, findings and diffs for pull requests. A second chat would duplicate that experience. Our useful gap is the local inventory across projects, including untracked files, pending notes and work that never reached a PR. No provider invocation on discovery, navigation or refresh.
- [Git worktree](https://git-scm.com/docs/git-worktree) describes shared objects and refs alongside worktree-specific HEAD and index. A shared-ref event can affect many checkouts. Refresh summaries across the affected set but give the foreground read to the person looking at a specific checkout. Keep the existing click and version checks for writes. See [the earlier Git and route audit](13-ai-workflow-audit.md).

## What the review evidence supports

- [Bouraffa and colleagues](https://arxiv.org/abs/2506.10654) analyzed comments on 23,241 pull requests across 100 Java and Python repositories. Comment order was nonalphabetical on 44.6% of PRs. Comments are an imperfect proxy for reading. This supports testing flexible navigation. It cannot identify the best file to open. Keep the natural page order, allow jumping, and make a model-suggested walkthrough optional.
- [The effects of change decomposition on code review](https://pmc.ncbi.nlm.nih.gov/articles/PMC7924728/) compared tangled and separated changes in a controlled experiment with 28 developers. Separating concerns reduced false positives. A compact path list does not recreate that experiment. Preserve commit context, keep generated changes accessible and measure whether a reviewer misses a relevant file while skimming.
- [GitHub review guidance](https://docs.github.com/en/pull-requests/how-tos/review-pull-requests/reviewing-proposed-changes-in-a-pull-request) uses filtering and explicit viewed state. Keep navigation and acknowledgment independent. A folder with zero unread paths can still need a commit or contain notes. Keep the two scopes separate.
- [Microsoft’s spacing guidance](https://learn.microsoft.com/en-us/windows/apps/design/style/spacing) addresses information density and compact layouts. Compress repeated metadata first. Give code its own larger line height. Eight folders is a local working hypothesis, independent of the eight-file folding threshold.
- [WAI keyboard practices](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/) distinguish selection and visible focus and describe predictable focus movement. File search and next unread move focus to the actual file. Navigating cannot mark it reviewed. Keep the same entry point when notes occupy the side or bottom. A browser focus assertion cannot establish Narrator usability.

## Evidence against the preferred design

A visible file tree saves an interaction for frequent nonsequential jumps. The old design may win for these readers. The new guide costs vertical space and two persistent targets. High density removes visible timestamps from large queues. A slower device or many large repositories could make lazy reload on return costly. Test these costs with people before making claims about comprehension. The [comparison protocol](../design/WORKTREE-READER.md#participant-check) includes a task that favors the old design.
