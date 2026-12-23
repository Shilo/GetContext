# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

The web interface runs in a Windows desktop app with local filesystem and Git access through Tauri.

## Stack

The Windows client uses Tauri 2, Rust, Svelte 5, TypeScript, Vite, the system Git CLI, SQLite and a lazy-loaded Pierre diff viewer.

## Users

Developers who review what coding agents changed across several local projects and worktrees. The primary user works with T3 Code, Claude, and Codex on Windows 11.

## Product Purpose

See the [brand guide](docs/brand.md#product-copy) for the approved GetContext catchphrase and description.

Find projects from parent folders, switch to the relevant checkout, review the changes, and bring context back to the agent. The client also covers the everyday Git that accepting, rejecting and shipping that work needs, and helps identify disk space held by old agent worktrees.

## Product Principles

- Use the arrow on Review for changed files. Browse repo opens the full tree. Avoid permanent text explaining familiar controls. Reserve permanent space for decisions that recur across checkouts. Show one file count per folder under the chosen filter.
- Give cross-project triage a full-height list. Keep file navigation stable when the first note appears. Reserve foreground reads for the active checkout.
- Keep saved feedback reachable after review. Restore drafts and the reading position for an interrupted checkout. State what a handoff copies and what still needs a paste.
- Keep the review focused on one checkout and keep switching to another agent's work easy.
- Put the changes and diff first. Use progressive disclosure for secondary actions and show a unified diff by default.
- Use Git blob IDs to carry review state with the content across commits and rebases.
- Run background Git reads without optional locks. Git writes require an explicit action, and cleanup requires fresh evidence.
- Keep the changed files in sight beside the code. Highlight edits made after a human review. Keep file marks explicit and describe gaps in coverage.
- Show the destination and selected versions before confirming a partial commit. Reuse the exact preview when handing off notes.
- Distinguish work to review from uncommitted files. Keep reviewed local edits easy to find.
- Run AI only on a click using the chosen writer or reviewer. Keep direct APIs limited to drafts. Return feedback to the user's coding tool.

## Accessibility & Inclusion

Dark, light and system themes, change colors that colorblind people can tell apart, a stronger teal and orange palette, keyboard navigation with discoverable shortcuts, and reduced motion are part of v1.

## Evidence on Hand

[Current decisions and captures](docs/design/REVIEW-ACTIONS.md), [expert review](docs/research/17-review-actions.md), [layout research](docs/research/15-review-layout.md), [workflow research](docs/research/13-ai-workflow-audit.md) and [interruption research](docs/research/14-interrupted-review.md) cover the current application.

[The original brief and user feedback](AGENTS.md), [the handoff](HANDOFF.md), [the feature list](docs/FEATURES.md), and [the archived prototypes](docs/design/README.md) record the product decisions.
