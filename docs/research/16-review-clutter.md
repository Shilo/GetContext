# Fewer decisions before the first line of code

December 12, 2026 · [Design and verification](../design/QUIET-REVIEW.md) · [Previous evidence](15-review-layout.md)

## Why change the previous design?

The owner still found the review cluttered after the worktree redesign. The old application exposed a separate navigation row, a file name above the same path, a meter with its numeric equivalent, the comparison base, primary Git and AI actions, and two counts on most work rows. The first question for the person at the keyboard is which checkout to read. A second question is how far through it they are. Tool attribution and a complete change inventory matter at the point of choosing a file or sending feedback.

- [Nielsen Norman Group on minimalist design](https://www.nngroup.com/articles/aesthetic-minimalist-design/) argues that excess information competes with important information. Use one scope per count. A row in To review counts unread files. A row in Uncommitted counts local changes. Pending notes, duplicate names, lack of a branch and edits since review remain visible because they change the decision.
- [Progressive disclosure](https://www.nngroup.com/articles/progressive-disclosure/) suggests moving less frequent choices to a secondary surface. This does not decide which choices a developer uses often. We kept both filters, the named reviewer, the agent handoff, the review mark and both commit targets. We deferred precise progress, the base, generated-file totals and scan actions to the list of changed files. The test should specifically look for people who never find that list.
- [The WAI tabs pattern](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/) describes horizontal arrows, Home and End, and Shift+F10 for an associated popup. We use a searchable dialog, so the active tab announces a dialog. Down also opens it, an app-specific shortcut. Enter on an inactive tab switches views. Escape returns to the tab. Choosing a path instead places focus on that path, consistent with [dialog focus guidance](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/). Test with Narrator before claiming accessibility.
- [HMRC’s first-click research](https://lifeathmrc.blog.gov.uk/2019/01/17/getting-the-first-click-right/) uses a single unprompted location to investigate navigation. [MeasuringU on static and live click testing](https://measuringu.com/do-click-tests-predict-live-site-clicks/) motivates following up in the actual application. A screenshot cannot capture hover, keyboard use, subsequent steps or the cost of correcting a wrong action.

## Protocol for people

1. Use a desktop monitor and a reader unfamiliar with this client. Avoid teaching the menus. Before the clicking exercise, briefly show one version for five seconds, hide it, and ask which work is open, what remains and how many files would be committed.
2. Open the [local first-click exercise](../design/first-click.html?previous) with its screenshots directory. It uses the OS theme and randomizes which layout appears first. It records three initial choices per layout, normalized coordinates, elapsed time and an unsure option. Results remain in the window. Compare first exposures separately because repeating tasks can teach the answer. Inspect misses manually, especially around the edge of each target. The automated smoke checks only the apparatus.
3. In the live app, ask the reader to find the changed path, send a correction back to the right coding tool, return to an interrupted draft and save exactly one working version. Repeat with keyboard and scaled text. Use [the existing safety stop conditions](../design/WORKTREE-READER.md#participant-check).
4. Record missed entry points, incorrect scope, hesitations, wrong-folder writes and feedback believed to be delivered. Reconsider a separate file-list affordance if readers repeatedly open Files instead of the review list. Consider revealing timestamp details on keyboard focus if age is a deciding factor. Do not infer comprehension from button counts or simulated clicks.

The 12-button budget is a project criterion from [the original concerns](../CONCERNS.md). None of the external sources establishes that threshold.
