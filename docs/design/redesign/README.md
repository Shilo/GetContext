# Redesign prototypes

*2026-12-10. Four ways to organize the same work, on one fixture. The write-up is [REDESIGN.md](../REDESIGN.md).*

Nothing here runs Git or calls a model. Actions change an in-memory fixture and say what the app would do.

## Open a layout

Open [index.html](index.html) in a browser and choose the layout in the address:

| Address | Layout |
| --- | --- |
| `index.html?concept=worklist` | **D, recommended.** Recent work grouped by repository, one Review per checkout, one AI-first next step |
| `index.html?concept=current` | A. The shipped layout: rail, one `repo · branch` picker, Changes · History · Files |
| `index.html?concept=tree` | B. Every repository in a sidebar tree that expands to all its checkouts |
| `index.html?concept=queue` | C. Opens to a review queue, one item at a time, no sidebar |

Add `&side=hidden` to start with the sidebar collapsed to the rail, `&theme=light` for light mode, and `&checkout=sf-redesign` to start on a given checkout.

## What is in the fixture

28 repositories, built to match what the scan of a real projects folder found ([research 10 §6](../../research/10-redesign-research.md)):

- `storefront` has 14 checkouts. Four branches share the prefix `t3/checkout-flow-`. Two Codex checkouts have no branch and sit on the same commit.
- Two repositories are both named `web-app`, in different parent folders.
- One checkout is being changed right now. One has a file that was reviewed and then edited again.
- 22 quiet repositories, 7 of them with old uncommitted files.
- One pull request from a cloud agent has no folder on the computer.

## Files

| File | What |
| --- | --- |
| [fixture.js](fixture.js) | The shared data |
| [prototype.js](prototype.js), [prototype.css](prototype.css) | All four layouts. Colors and type come from the app's `src/shell.css` |
| [drive.mjs](drive.mjs) | Steps through a layout from the command line and prints the numbered controls plus a screenshot. Used for the first-use tests |
| [tests/](tests/) | The task briefs given to test participants, and a runner script |
| [round-1/](round-1/) | The prototype as it was for the first test round. Frozen |
| [screenshots/](screenshots/) | The recommended layout, dark and light |

## Run a walkthrough

The driver uses the installed Edge through `playwright-core`. Install that in a scratch folder, not in the repo.

```powershell
$env:PLAYWRIGHT_CORE = "<scratch>\node_modules\playwright-core"; node drive.mjs D demo
```

Each further argument is a step: `e12` clicks control e12 from the previous output, `"type:text"` types, `key:Escape` presses a key. Steps replay from launch every time.

Layouts are lettered A to D so that a test participant is not told which design they are looking at.
