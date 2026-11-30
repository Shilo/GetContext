# Archived mockup: v0.2 "three-pane" (2026-11-30)

**Frozen. Do not edit.** This is the first full mockup, kept exactly as it was so future design directions can look back at it, borrow from it, or return to it. New iterations go in [`../../mockup.html`](../../mockup.html) or a new archive folder.

- **Interactive file:** [mockup.html](mockup.html). It's a self-contained HTML file; open it in a browser. Try Ctrl+K, J/K/N/P/V, Ctrl+\ and the theme toggle.
- **Matches:** [PROPOSAL.md v0.2](../../../PROPOSAL.md), including the fixes from the challenge review (GitHub-Desktop-shaped tabs, implicit unread, visible commit box, "Changing" dot, Active/Dormant sidebar, teal colorblind additions).
- **Predates:** the AI-first one-button commit, T3 Code in "Open in", and the simplicity review ([CONCERNS.md §1](../../../CONCERNS.md)).

## Screenshots (1440×860, captured with headless Edge)

| # | Screen | |
|---|---|---|
| 01 | Changes, dark, sidebar expanded | ![](screenshots/01-changes-dark.png) |
| 02 | Changes, light, sidebar expanded | ![](screenshots/02-changes-light.png) |
| 03 | Changes, dark, **sidebar collapsed to icon rail** | ![](screenshots/03-changes-dark-collapsed-sidebar.png) |
| 04 | Changes, light, **sidebar collapsed to icon rail** | ![](screenshots/04-changes-light-collapsed-sidebar.png) |
| 05 | History, dark | ![](screenshots/05-history-dark.png) |
| 06 | Files, dark | ![](screenshots/06-files-dark.png) |
| 07 | What's new (cross-repo), dark | ![](screenshots/07-whats-new-dark.png) |
| 08 | Command palette (Ctrl+K), dark | ![](screenshots/08-command-palette-dark.png) |
| 09 | First run ("Add a folder"), dark | ![](screenshots/09-first-run-dark.png) |
| 10 | History, light | ![](screenshots/10-history-light.png) |

## What the user said about this attempt (2026-11-30)

**Liked: keep and build on**
- **The collapsed sidebar (icon rail, screenshots 03/04) is much closer to the goal.** It shows one icon tile per project, plus a What's new icon with an unread dot, and changing or unread dots on tiles. The user wants it **collapsed by default**, with expanding it as the progressive-disclosure step.
- The overall workflow and functionality make sense.
- The agent-worktree focus and hand-off ("Open in…", copy as prompt).
- The modern dark and light themes.

**Concerns: to be reviewed**
- **Too much on screen at once.** In the expanded layout, about 25–35 chrome elements compete for attention: visual clutter and cognitive load ([CONCERNS §1](../../../CONCERNS.md)).
- **Confusing sidebar categories.** The expanded sidebar mixes several different groupings, and it isn't clear what each one means or why they differ:
  - **What's new**: a cross-repo unread view;
  - **Pinned**: repos the user pinned;
  - **root-folder groups** ("PROJECTS", "WORK"): one per folder the user added;
  - an **Active / Dormant** split inside each folder group;
  - worktree rows nested under repos.
  
  That's four organizing ideas in one list.
- The rail's two-letter tiles (AP, WE, GA…) may not be recognizable enough at 10+ repos. Consider repo avatars, first-letter colors, or hover labels.
- Nothing here is final. **Everything needs to be heavily reviewed and challenged.**
