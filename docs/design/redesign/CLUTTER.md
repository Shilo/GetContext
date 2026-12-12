# Review controls in the Windows app

**December 12, 2026.** The application adopted the current-file recommendation. See [the updated counts and tradeoffs](../PARALLEL-REVIEW.md#visual-hierarchy-and-density). The inventory below describes the previous build.

At 1440 × 900, headless Edge rendered the actual Svelte app with fake IPC and Claude responses. The dirty Review showed **15 persistent app controls with Recent work open and 14 collapsed**. It also showed six file-header actions and three section toggles in both states. The open sidebar added a repository heading and a checkout row, for **26 visible targets open and 23 collapsed**. Windows caption controls are outside this browser count.

The source inventory below projects what happens when the same Review also has both sidebar disclosure rows present and when Fetch becomes available. The [comparison sheet](clutter-review.html) is a cropped design study of one change.

| Area | Open | Collapsed | What counts |
|---|---:|---:|---|
| Toolbar | 4–5 | 4–5 | Repo, branch, Open in, Commands, and Fetch when offered |
| Sidebar or rail | 4 | 2 | Hide, Settings and two group disclosures, or Work and Settings |
| Review bar | 8 | 8 | Three tabs, file jump, two Claude buttons, and two Commit buttons |
| **Persistent app controls** | **16–17** | **14–15** | Each split button has two independently actionable targets |
| File header actions in this scene | 6 | 6 | Fold and Mark reviewed on each of three files |
| Window caption | 3 | 3 | Windows minimize, maximize and close |

The 12-control budget should apply to persistent app controls. Checkout rows and actionable repository headings are work navigation and belong in a separate count of visible choices. Include the repeated file actions in that count too. A sidebar overflow disclosure, a generated group, an available Only new button or a refresh pill adds another choice where it appears. Each patch’s Find, Split and Copy controls appear on hover or focus.

## Recommendation for the owner’s choice

- **Show Mark reviewed on the current file.** Keep it available on other files through pointer hover and keyboard focus. With three files in view, this removes two repeated buttons from the scene. It preserves the chosen layout and the visible next step. The five-second and pointer tasks should include marking a file other than the current one.
- **A separate trim is available in the toolbar.** Combining Open in and Commands saves one persistent control and adds a step to hand-off. Moving Settings into that menu saves another and makes it harder to find from the collapsed rail. Either merits its own comparison after the file-action choice.

The recommendation reduces repetition within the page. The persistent app controls still exceed the budget in this state.
