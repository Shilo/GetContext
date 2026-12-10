# Project status

## Windows integration and hardening

- The [handoff prototype](design/archive/2026-11-30-v0.2-cleanup-baseline/README.md) is archived. The [online research and two-round design debate](design/SIMPLICITY.md) settled on one combined checkout picker, a collapsed rail, visible Open in, and a unified diff. The [working prototype](design/mockup.html) and three [comparison layouts](design/simplicity/README.md) are available.
- Rust 1.100.1 MSVC, rustfmt and Clippy are installed for the current user. Visual Studio Community 2026 already has the C++ x64 toolchain and Windows SDK 10.0.26100.0. The Cargo bin directory is available at `%USERPROFILE%\.cargo\bin`.
- Tauri 2.13 is selected. Its blank Windows shell used 69.88 MiB idle private working set, reached readiness in 524 ms median on warm launches, and produced a 1.09 MiB unsigned installer. Pierre is the diff integration candidate. [Spike results](spikes/README.md)
- The native app connects streaming discovery, worktree switching, live Changes, History, Files, branch comparison, persisted review state, What’s new, manual commit, sync, checkout handoff, and cleanup inventory. WebView2 found 21 repositories and 12 linked worktrees in the test fixture and delivered a targeted external T3 worktree event in 337 ms. The same run verified the exact target in the app and opened the review tabs. [Windows acceptance](../tests/e2e/README.md)
- The Windows clone flow is available from the empty workspace and command palette. WebView2 cloned from a disposable remote inside and outside watched folders and selected both same-named checkouts after a reload. Edge exercised keyboard focus, retry, and switching during a clone at 640 × 480 in light and dark themes. [Clone design](design/CLONE.md) · [Windows acceptance](../tests/e2e/README.md)
- A [redesign proposal](design/REDESIGN.md) answers the [redesign handoff](design/REDESIGN-HANDOFF.md) with four prototypes, three rounds of simulated first-use tests and [new research](research/10-redesign-research.md). The owner approved it on 2026-12-10 and chose the UI: layout A, a [working prototype](design/redesign/ui/index.html) in dark and light ([REDESIGN §11](design/REDESIGN.md)). Two AI participants completed its 14 first-use tasks. [FEATURES](FEATURES.md), [PROPOSAL](PROPOSAL.md) and [CONCERNS](CONCERNS.md) describe the redesigned scope as of 2026-12-10. The app is unchanged so far, and every test used AI participants, so the participant gates below stay open.
- Delivery uses the defaults in [HANDOFF §9](../HANDOFF.md) and the [decision log](PROPOSAL.md#10-decision-log-v01--v02-from-the-challenge-review).

## Run and verify

The [user README](../README.md) has setup, launch, build and verification commands. Set up the scripted [Git fixture world](../tests/fixtures/README.md) for development and acceptance tests.

## Windows measurements

| Check | Result |
|---|---:|
| Unsigned x64 NSIS installer | 4.77 MB |
| Initial frontend | 68.9 kB gzip |
| Cached workspace launch | 346 ms p50 |
| Hot checkout status through IPC | 82.6 ms p50 |
| Idle private working set, app and WebView2 | 87.1 MiB median |
| Scroll through the large fixture diff | 59.5 fps |

The optimized benchmark build uses the temp-only `fixture-profile` feature. NSIS installed and uninstalled successfully in a temporary location with the feature disabled. A separate read-only scan of `C:\Programming_Files` saved 202 repositories and found 131 available linked worktrees in 6.2 seconds. It reported one discovery warning. The cleanup scan completed with 344 checkout entries after the time budget was raised. [Windows test and benchmark commands](../tests/e2e/README.md)

The 31-minute WebView2 soak passed on integration build `7e5be89`. It processed 465 fixture commits and 918 concurrent status reads across 155 bursts, and checked 20,803 frames for movement before refresh. Private working set rose by 58.0 MiB between the early and late sample windows, just below the 60 MiB growth limit. The final toolbar build passed the 20-second regression smoke and the expanded native acceptance test. The Windows core suite passed 125 tests with one manual benchmark skipped. Seven Tauri tests, 17 frontend unit tests, and three Playwright scenarios passed.

## Release gates

- The five-second comprehension test and pointer-only test still need participants, including the choice between Add folder and Clone repository. Automated keyboard and pointer walkthroughs check interactions in Edge and WebView2.
- The installed launch needs an isolated Windows profile to avoid migrating an existing app database. Post-reboot cold startup needs its own run.
- The app provides copy-path handoff for agent tools. Direct T3, Claude and Codex handoff needs proof that the installed Windows builds reach the target checkout without silently starting a different workflow.
- Claude and Codex generated synthetic commit messages. A deployment still needs real provider tool-isolation verification before enabling automatic commit messages. The normal build offers manual commit.
- Free up space measures candidate folders. Deletion needs proof of rebuildability, safe handling of Windows alternate data streams and extended attributes, and agent lifecycle verification for whole worktrees. Shell path-based recycling also hit replacement and symlink races. [Windows cleanup findings](spikes/cleanup/WINDOWS-SAFETY.md) · [Recycle Bin findings](spikes/cleanup/WINDOWS-RECYCLE-BOUNDARY.md)
- Git sync uses configured credentials. The default build leaves automatic SSH askpass disabled after the bundled helper corrupted a Unicode passphrase in a disposable fixture. WebView2 verified the integrated window controls, the narrow layout, and the system-frame option. Native Snap Layout hover remains a system-frame feature. [Window toolbar research](design/WINDOW-TOOLBAR.md)
- Clone uses configured Git credentials. Live HTTPS and SSH sign-in still need verification with a test account.
- The redesign is approved and not started. Its build order is in [PROPOSAL §7](PROPOSAL.md): Recent work list and header, continuous Review, next-step button, notes hand-off, AI review. It brings notes to the agent, branch switching and pull requests into v1.
- AI review and the reading order need the same provider tool-isolation proof as automatic commit messages, with read access and no writes. Pull requests need `gh` installed and signed in. [CONCERNS §2b](CONCERNS.md)
- v1.1 and v1.2 work is deferred while Windows release gates remain. This includes branch creation, expanded cleanup and restore, cross-repo file search, CLI/deep links, session awareness, and pull requests from cloud agents.
