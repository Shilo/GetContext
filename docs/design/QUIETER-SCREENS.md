# Less text across the workspace

December 12, 2026 · [Review actions](REVIEW-ACTIONS.md) · [Checks](../STATUS.md)

The owner pointed out that labelling familiar arrows added reading without explaining anything new. I applied that observation to the rest of the app. For each screen I asked what someone coming back from an agent needs to distinguish, what the control already conveys, and what could go wrong if the wording disappeared.

The [earlier research](../research/16-review-clutter.md) and [independent reviews](../research/17-review-actions.md) raised discoverability and unintended writes as separate concerns. This pass uses the owner's feedback and rendered comparisons. No new participant data was collected.

## What changed

- **Finding work.** The welcome screen explains local discovery on Add folder, beside the alternative to clone. A check marks the open checkout while the keyboard highlight moves independently. Paths, tool names and counts stay visible. The search tooltip and dialog description explain that choosing a folder leaves Git branches alone.
- **Reading.** The file list pairs its heading with the comparison base and puts progress beside the counts. Generated files have the same disclosure arrow as other sections. The whole row still toggles. More siblings retain a count and any changed-since-review warning.
- **Responding.** [Add note appears on the hovered line](screenshots/quiet-screens/after/line-hover.png). Touch users get a tap hint and keyboard users get line text and the Enter shortcut. Saved notes and an unfinished draft share one status line in Recent work. The note's trash button sits beside its location. The editor shows the location and puts the Enter shortcut on Add note. The copy button still names the destination. Draft exclusion and the need to paste remain explicit.
- **Looking up code.** History gives the subject the space formerly occupied by identical icons. The tooltip includes date and full commit ID. Browse repo keeps path, size, line endings and revision in one wrapping header. Metadata and contents share a file read.
- **Managing the workspace.** Back sits beside the page title in Settings and Free up space. A refresh arrow starts another scan. Eligible build folders explain compression once per group, with the individual reason available on expansion. Warnings, protected items, scan coverage, deletion consequences, selection and confirmation stay explicit.

The pass leaves the two review filters, one-click commit scope, mixed-version preview, AI route disclosures, clone destination, pull request details and cleanup checks intact. Each answers a question about scope, cost or consequences that an icon alone cannot answer.

## Same fixtures before and after

Before comes from `9e4343b`. The captures use synthetic projects in Edge. At 1440 × 900, the four-entry file menu is about 56 px shorter. Each one-line saved note uses about 29 px less height. These are layout measurements. They do not measure comprehension or speed. For History and Browse repo the later captures also wait for Recent work to finish loading.

| View | Before | After |
| --- | --- | --- |
| Feedback | ![Feedback before](screenshots/quiet-screens/before/notes-light.png) | ![Feedback after](screenshots/quiet-screens/after/notes-light.png) |
| Changed files | ![Changed files before](screenshots/quiet-screens/before/overview-dark.png) | ![Changed files after](screenshots/quiet-screens/after/overview-dark.png) |
| Checkout switcher | ![Checkout switcher before](screenshots/quiet-screens/before/picker.png) | ![Checkout switcher after](screenshots/quiet-screens/after/picker.png) |
| Welcome | ![Welcome before](screenshots/quiet-screens/before/welcome.png) | ![Welcome after](screenshots/quiet-screens/after/welcome.png) |
| Settings | ![Settings before](screenshots/quiet-screens/before/settings.png) | ![Settings after](screenshots/quiet-screens/after/settings.png) |
| Free up space | ![Free up space before](screenshots/quiet-screens/before/cleanup-dark.png) | ![Free up space after](screenshots/quiet-screens/after/cleanup-dark.png) |
| History | ![History before](screenshots/quiet-screens/before/history.png) | ![History after](screenshots/quiet-screens/after/history.png) |
| Browse repo | ![Browse repo before](screenshots/quiet-screens/before/files.png) | ![Browse repo after](screenshots/quiet-screens/after/files.png) |
| Review in dark mode | ![Review in dark mode before](screenshots/quiet-screens/before/parallel-dark.png) | ![Review in dark mode after](screenshots/quiet-screens/after/parallel-dark.png) |
| Review in light mode | ![Review in light mode before](screenshots/quiet-screens/before/parallel-light.png) | ![Review in light mode after](screenshots/quiet-screens/after/parallel-light.png) |
