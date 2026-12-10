# Clone repository design handoff

**For the next agent.** Design the shortest path from a remote Git URL to a local checkout the user can review in Intuitive Git Client. The direction below is a starting point. Choose and validate the interaction before implementing it.

Today, **Add folder** discovers repositories that already exist on disk, including checkouts under watched parent folders. **Clone repository** should be discoverable as a distinct action that creates a new checkout. Start from the [simplicity review](SIMPLICITY.md), the [integrated toolbar](WINDOW-TOOLBAR.md), and the [current project status](../STATUS.md).

## User journey

1. **Find Clone repository.** Offer a searchable command in the palette. Evaluate a contextual entry during first run or in repository browsing so someone arriving with a URL can find it without knowing the shortcut. Keep the review toolbar focused on the active checkout.
2. **Enter a URL and choose where to save it.** Make the difference between the parent folder and the final repository folder clear. Suggest a folder name when the URL gives a clear one. Show the final destination before the user confirms and let them change it.
3. **Clone and follow progress.** Start only after the user chooses **Clone**. Show what is happening in plain language. Keep the current review available where practical. If the design offers cancellation, show the actual outcome and identify any files left behind.
4. **Open the new checkout.** Make the successful clone available for review without requiring a second trip through Add folder. A clone started from the empty state should have an obvious path into its checkout. If the user switched projects while cloning, give them an **Open repository** action so completion respects their current review.

## States that matter

| Situation | What the user should see or be able to do |
| --- | --- |
| URL or destination needs correction | Explain the problem beside the field and retain the rest of the form. |
| Destination already exists or is unwritable | Show the exact conflict and let the user choose a different location. Preserve existing data. |
| Clone takes time | Make the ongoing operation and destination easy to recognize. Avoid fabricated percentages when progress is unknown. |
| Authentication, network, or Git failure | Explain what happened and offer a relevant next action. Preserve the inputs for retry and keep credentials out of settings and messages. |
| Interrupted or failed clone leaves files behind | Distinguish a completed clone from a partial result. Show the location and explain what the user can do next. Any cleanup must respect the project’s data-safety rules. |
| Clone succeeds outside a watched folder | Make the checkout available in the app without quietly broadening discovery to unrelated folders. |
| Live discovery finds the same clone | Present it as one repository and keep selection predictable. |

## Decisions for the next agent

- Compare a small dialog with an existing app surface that could host the flow. Prototype the strongest route in the empty and populated app, using the existing visual language.
- Decide how to suggest destinations, remember folder choices, and keep a clone outside watched folders discoverable. Validate the behavior with similarly named repositories and Windows paths with spaces or long names.
- Decide how the app handles supported remotes, authentication, progress, cancellation, and retry. Use the existing Git and credential constraints in [AGENTS.md](../../AGENTS.md) and the [project status](../STATUS.md) as inputs. Provider-specific repository browsing and account setup are optional extensions beyond the URL-first flow.

## Acceptance checks

- A first-time user with a URL can find Clone repository and tell it apart from Add folder. An existing user can reach it through the command palette.
- Before cloning, the user can name the final destination. Keyboard users can reach every field, see progress and errors, and return to the appropriate focus target. Check the narrow Windows layout in light and dark themes.
- A successful clone is ready for review whether it lands inside or outside a watched folder. The existing checkout stays selected if the user switched to it while cloning.
- A failed or interrupted clone gives the user a clear recovery path and leaves existing data intact. Validate the flow with disposable repositories and folders.
