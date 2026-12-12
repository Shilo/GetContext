# What a reviewer needs after switching projects

December 12, 2026 · [Design and captures](../design/RETURN-TO-REVIEW.md) · [Test record](../STATUS.md)

The [product comparison and evidence review](13-ai-workflow-audit.md) covers eight development experiences, studies of code review, Git semantics, accessibility and the limits of tool attribution. This follow-up examines a gap that a feature comparison missed. Leave a note on a committed file, finish reading, open another project, then find the feedback again. At `3a74490` both folder counts could correctly be zero while a note still needed attention. Adding a third mutually exclusive work filter would have made the reader responsible for remembering to check it.

## Additional research

| Evidence | What it changes | Limit |
| --- | --- | --- |
| Parnin and Rugaber, [Resumption strategies for interrupted programming tasks](https://chrisparnin.me/pdf/parnin-sqj11.pdf) | Their analysis of 10,000 sessions from 86 programmers and a survey of 414 show how often developers navigate to recover context. Keep a file anchor and fold decisions. Reopen the file with an unfinished note when the reader returns. | The study predates these agent tools and concerned programming. It cannot predict seconds saved in review. |
| Microsoft HAX [Remember recent interactions](https://www.microsoft.com/en-us/haxtoolkit/guideline/remember-recent-interactions/) | Preserve short-term intent per checkout across tab, settings and project changes. Cache a draft in memory, retain explicit notes in SQLite and expire reading positions when the displayed revision changes. | A folder may serve multiple sessions. Automatically addressing the last conversation would be an unsafe assumption. |
| Microsoft HAX [Support efficient correction](https://www.microsoft.com/en-us/haxtoolkit/guideline/support-efficient-correction/) | Give feedback its own visible end state. Let the user recover from a failed clipboard or tool operation. Keep the preview and copied prompt identical. | Opening a folder supplies no proof that feedback was delivered or acted on. Successful copying still requires a human paste. |
| W3C APG [Developing a keyboard interface](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/) | Separate keyboard focus from selection in long lists. Move focus with arrows, Home and End. Use activation to read the next patch or blob. Put initial focus on the first action that actually rendered in Open in. | These are button lists. This does not claim complete ARIA tree interaction or screen-reader validation. |

## What the two independent critiques exposed

One reviewer challenged the visual priority of committing, the disappearance of notes, the language of agent activity, duplicated counts, the switch from overview to margin and ambiguity about who receives text. Another traced History marks, refresh, navigation loss, long keyboard sequences, cross-folder status messages, comparison and incomplete disk scans. I checked the claims against the implementation, previous captures and task fixtures before choosing changes. The [design review](../design/RETURN-TO-REVIEW.md) records alternatives and remaining tradeoffs.

Two implementation details mattered in testing. Opening a folded file low in a long list could leave the patch out of reach of the viewport. The review now brings that file into view. The tool action in Open in could appear after the browser had assigned initial focus, so the application waits for the menu to render. Assertions check a real line interaction and the actual focused button.

## What would falsify this design

Observe first-time users who routinely move between two tools and several worktrees. Compare the prior and current builds in balanced order with equivalent disposable tasks. Record first action, wrong-folder choices, rediscovery time, unintentional disclosure, whether the reader notices an updated file, and predictions before copying and committing. A smaller control count is only a constraint. A higher error rate or failure to find Commands, review, or feedback would outweigh it. No participant results are claimed.
