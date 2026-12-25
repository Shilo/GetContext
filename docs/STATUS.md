# Project status

## Review all, 0.3.0, December 25, 2026

[Release](https://github.com/Shilo/GetContext/releases/tag/v0.3.0) · [Decision](PROPOSAL.md#review-all-2026-12-25) · [What it does](FEATURES.md#13-review-one-continuous-read-with-marks-that-survive-a-commit-v1--redesign)

To review can be emptied, by folder or as a whole, with Undo. Marked files on a page are now compared with their marks together, so the limit of 40 is gone: past it, a reviewed file showed as changed.

| Check | Result |
| --- | --- |
| Rust | 468 core and 72 app tests pass. |
| Frontend | 289 unit tests and 232 browser tests in headless Edge pass. Three of them depended on how fast the PC was and no longer do. |
| Native app in WebView2, on generated repositories | `--review` with 2 and with 38 folders, `--everyday` and the default mode pass with no page errors. Git's status and HEAD stay as they were, a later edit brings its folder back, and Undo returns the rest. `--cleanup` and `--ui` were not run. Only the wording above the list changed after these runs. |
| Languages | The release check passes for all nine. The button was looked at on screen in each. |
| Website | Built, smoke-tested and all captures retaken. The row with the marks picture is level again: its size on the page was still the one from before 0.2.0. |
| People | Nobody has tried it yet. |

Marking 37 folders took 19 s when it read each folder again, and takes 0.2 s now. Both were timed in debug builds on a busy PC, where reading the list took the same 15.6 s before each.

## Readable review, 0.2.0, December 25, 2026

[Release](https://github.com/Shilo/GetContext/releases/tag/v0.2.0) · [Decision, measurements and costs](design/READABLE-REVIEW.md) · [Before and after](design/screenshots/readable-review/compare.html) · **Approved** December 25, 2026

The diff, the file cards, the theme and the sidebar's file list were redesigned after comparing GitHub, GitKraken, GitHub Desktop and other diff readers. A second pass changed the colors so that colorblind people can tell added from removed, and made the sections outside the diff easier to tell apart. Only the frontend changed.

| Check | Result |
| --- | --- |
| Frontend | 284 unit tests, 226 browser tests in headless Edge and 4 viewer tests pass. Two of them depended on how fast the PC drew a file and no longer do. Svelte reports no errors or warnings. |
| Languages | The release check passes for all nine. A changed file's header fits the smallest window in English, Spanish and French. The other languages were not looked at on screen. |
| Color blindness | Measured in simulation for people without red, green or blue cones, and held by a unit test. No test with colorblind participants has been run. |
| Website | Built, smoke-tested and all captures retaken. |
| Native app in WebView2, on generated repositories | `--review`, `--everyday`, `--cleanup`, the default mode and `--ui` pass with no page errors, on a desktop nobody sees (December 25). |
| Rust core | Not run, because nothing in it changed. |
| People | Nobody outside the project has tried it. |

Optimized builds of 0.1.1 and this branch, timed in turns on December 25, three rounds and 21 warm starts each. The computer was busy with other work, so compare the columns with each other and not with earlier tables:

| | 0.1.1 | This branch | Budget |
| --- | ---: | ---: | ---: |
| Warm start to the saved workspace, p50 | 447 ms | 487 ms | 1,000 ms |
| First screen, gzip | 141 kB | 144 kB | 150 kB |
| Idle private memory | 100.3 MiB | 102.1 MiB | 95.0 MiB, missed by both |
| Scrolling 30 open files, 3/4 of a screen per frame | 59 to 60 fps | 56 to 58 fps | none |

Hot checkout status is work of the Rust core, which did not change. It misses its 100 ms in both. The benchmark opens only the first file, and 0.1.1 opened a large review as a list of closed files, so for the scrolling row every file was opened first in both.

The first attempt at this release stopped at the browser tests on GitHub's machine and published nothing. One of the two failures was a fault in the redesign: a diff of 20,001 lines took 4.3 to 4.9 seconds to draw, against 2.4 to 2.9 in 0.1.1, because the viewer measures every line it may have to wrap. Diffs of more than 20,000 lines, which are drawn only when asked for, no longer wrap and take 2.9 to 3.4 seconds. The other failure was a test that read a line while it was being drawn again.

## Commits with Git LFS, 0.1.1, December 22, 2026

[Release](https://github.com/Shilo/GetContext/releases/tag/v0.1.1)

Running the core tests three times in a row on GitHub's machine made one fail once, and that was a fault in the app. Git reads a file again when it is as new as the index, as after a clone or checkout, and runs its clean filter to do so. The app let staging start such a filter, but not the steps that write the commit's own index, so `git write-tree` stopped with `clean filter 'lfs' failed`. Nothing was lost, and the commit worked once another Git command had refreshed the index.

Those steps may now start filters too, take as long as the filters need, and end when the user stops the commit. A regression test fails every time without the fix. A commit beside a real 3 MB Git LFS file failed before it and passes with it.

## First release, 0.1.0, December 22, 2026

[Release](https://github.com/Shilo/GetContext/releases/tag/v0.1.0) · [How to release](RELEASING.md)

The [release workflow](../.github/workflows/release.yml) built it from commit 25614bc on a clean Windows Server 2025 machine, after every test passed there: 465 core and 71 app tests, 268 unit and 215 browser tests, and an install, start and uninstall.

The first attempt stopped at four core tests and published nothing. The app was right each time; the tests depended on the machine:

| Test | Why it failed there |
| --- | --- |
| Clone into a long path | The path was only long enough with a long temporary folder. |
| Index refresh between preview and commit | Git compares file times in whole seconds, and a faster machine rewrote the file within one. |
| Set aside without permission to save | The attempt before it, within the same second, had already saved identical objects. |
| Discard every kind of change | The temporary folder was on a drive without a Recycle Bin. The app refused and changed nothing, as intended. |

The published installer was then downloaded and tested on this PC: 6.03 MB, the hash in `SHA256SUMS.txt` matches, and it installs, opens and uninstalls without leaving anything. It is not code signed, and the app does not update itself.

## Everyday Git and a full review of the app, December 22, 2026

[Decision](PROPOSAL.md#everyday-git-2026-12-22) · [Features](FEATURES.md#4-git-actions)

The app gained the Git actions that accepting, rejecting and shipping agents' work needs: branches, discard, set aside, updating from and merging into the base, conflicts and unfinished operations, revert and undo, ignore, file history, creating a repository and publishing it. Every existing area was reviewed and challenged as well: commit, sync, review, history, startup, AI routes, cleanup, security and speed. The commits on this branch name each fix.

| Check | Result |
| --- | --- |
| Rust core and app, on the final code | 462 core tests and 71 app tests pass. Clippy has no warnings. |
| Frontend | 268 unit tests and 215 browser tests in headless Edge pass. Svelte reports no errors or warnings. |
| Native app in WebView2, on generated repositories | `--everyday`, `--review`, `--cleanup` and the default mode pass with no page errors. They now run on a desktop nobody sees. `--ui` passes there too, last run just before the final merge. |
| Languages | The release check passes for all nine. 260 captures over 13 screens at 1280 and 900 px show no cut-off or overflowing text. |
| Website | Built, smoke-tested and all captures retaken. |
| Installer | 6.02 MB. It holds the app, the license and both third-party notice files. Installed, reinstalled and uninstalled on this PC, open and closed. |
| Permanent ID | The identifier is `dev.shilogic.getcontext`, and the former name is gone from saved keys, clone folders, test settings and temporary folders. Data and keys saved under the former ID are not carried over: no release used it. |

Optimized builds of `main` and this branch, timed in turns on a quiet computer, three rounds and 21 warm starts each. The branch is a little slower and larger on every line:

| | `main` | This branch | Budget |
| --- | ---: | ---: | ---: |
| Warm start to the saved workspace, p50 | 331 ms | 402 ms | 1,000 ms |
| Hot checkout status, p50 | 115 ms | 134 ms | 100 ms, missed by both |
| First screen, gzip | 128 kB | 141 kB | 150 kB |
| Idle private memory | 95.6 MiB | 102.0 MiB | 95.0 MiB, missed by both |
| Scrolling 30 files | not measured | 60 fps | none |

The most useful finding came from running the real app: its own background status reads kept files open, which made Discard and Set aside fail halfway on Windows. Reads and file-changing writes now take turns.

### Safety, signing and live tests, later the same day

Before merging, three separate passes tried to break the branch. Each fix has a regression test, unless noted.

| Area | Checked | Fixed |
| --- | --- | --- |
| No action may lose or half-finish work | Each action ran during constant reads, with files held open, denied or read-only, while an agent kept writing, and with Git or the app killed midway | Set aside no longer uses `git stash push`, which deleted files created meanwhile and stopped halfway on an open file. Discard, its undo and conflict choices look at each file once more before replacing it. A stopped undo or revert names the changed files. An abort can go on after it was cut off |
| Signing and hooks | GPG and SSH signing for commit, merge, squash and revert; Husky, lint-staged and commitlint | A signing key with a passphrase nobody can enter fails at once with a plain reason |
| Installer and shell | Install, reinstall, uninstall with and without data, second launch, window place, reload and print keys, held updates, data dialogs, links, a network share on this PC | Uninstalling an open app removes all its data. The window comes back when its monitor is gone. R, F5 and Ctrl+R read a network folder at once. A build from a linked worktree names its own commit (checked by building) |
| AI, live | Commit and pull request drafts on the Claude, Codex and OpenCode logins and a DeepSeek key, reviews with Claude and OpenCode, and stopping mid-answer | A stopped run removes its folder. Pull request text no longer mentions withheld files (a prompt change, checked live) |
| GitHub, live | On a private test repository: publish, push, pull, pull requests with every check state, sign-in failures and stopping them; `native.mjs --ui` | A fork of a fork opens its pull request on the right project. Quitting leaves no frozen `git.exe` |

Known limits:

- An edit made in the last instant before Git replaces a file can still be lost in a discard: 1 in 42 tries with an agent writing without pause.
- Set aside refuses while an agent keeps rewriting a changed file, and when a submodule change is staged. If a clean filter such as Git LFS fails while files are put back, the folder stays half cleared, but every edit is in the saved entry.
- Merge and revert have no Stop while a GPG prompt waits. Cancel the prompt itself.
- Ending the app from Task Manager can leave a frozen `git.exe` that keeps its folder in use.

Not verified:

- API keys for Claude, Codex and OpenAI, Git Credential Manager's own window, and a real pull request from an organization fork.
- A second monitor, a share on another PC, a full disk, a drive without a Recycle Bin, a real LFS server, and killing a pull.
- The nine translations by a native speaker, and the site in Firefox and Safari.

## Website: Recent work, ten languages and demo guards, December 14, 2026

[How the site is built](WEBSITE.md)

The page now leads with Recent work and its two tabs, puts each section's words before its image, and reads in ten languages. The demo can no longer drift from the app unnoticed: a publish stops when the type check, the unit tests, the language check or a smoke run of the built site fails.

Checked the built site in headless Edge at the `/GetContext/` sub-path. The earlier pass of 83 checks still holds after the rebuild. A second pass of 87 checks covered languages: English requests neither the language module nor a language file, the menu switches and remembers, Automatic follows the browser again, `?lang=` wins for one visit, nine browser languages each get their match, a returning reader never sees English first, a release in German keeps its version line, a running demo survives a language change, a choice made while another language loads wins, and a missing file or module leaves a visible English page. Every language fit at 320, 390, 820 and 1440 px with no sideways scroll, no clipped button or heading and level tile rows.

Svelte reported zero errors and warnings. All 78 unit tests passed, including four that hold the demo to the app and six that hold the page, its script and the language files together. `npm run site:smoke` opened the built demo and switched the page to German and back.

The page is 3,450 px tall at 1440 × 900, up from 2,880, and 4,730 px on a 390 px phone.

The sample data gained one old uncommitted file, in the `t3/healthcheck` worktree, so the Uncommitted tab lists a folder the To review tab does not. Every capture was retaken. The hero, Recent work, changed-file and commit captures came out different.

Not verified: the nine translations were written and cross-checked by AI, and no native speaker has read them. The new publish steps had not run on GitHub's Linux runner before this push. Firefox and Safari remain unchecked, and the 85 Edge tests of the app were not rerun, because `src/` did not change.

Later the same day the language menu became the page's own instead of the browser's, drawn like the app's menus. In Edge, 25 checks covered it at 1440, 390 and 320 px in both themes: it stays inside the window, opens on the chosen language, follows the arrow, Home, End, Escape and Tab keys, closes on a press elsewhere, and a choice changes the page and is remembered. The 87 language checks and 83 page checks still pass. Not checked in Firefox or Safari, or with a screen reader.

The header then gained a Features link and a Download button that becomes a split button once a release has an installer for the visitor's platform. Links to GitHub open in a new tab, the whole demo card starts the demo, the hero note no longer mentions a coming installer, and the footer lost its legal line. In Edge, 68 checks covered the header at 1440, 900, 820, 640, 390 and 320 px in both themes, with no release, with a simulated Windows release seen from Windows and from a Mac, in four languages, by keyboard, and the demo started from the card's bar. The 83 page checks and 87 language checks still pass. The split button has only been seen with a simulated release, since none is published. Not checked in Firefox or Safari, or with a screen reader.

Last, the hero went down to one button, Try the demo, over "Free and open source". It no longer shows a download or source button at any stage, so a release changes only the header and the download section. The header checks (67), page checks (82) and language checks (87) were updated for that and pass in Edge.

The first screen then got one main-colored button at a time, and narrow headers kept Download as an icon. Header checks (72) now also cover 480, 360 and 320 px; page checks (82) and language checks (87) pass in Edge.

## Website, December 13, 2026

[How the site is built](WEBSITE.md)

Rebuilt the GitHub Pages site as one landing page with a live demo: the real frontend running on sample data in the browser. The page mirrors the app's colors and type from `src/shell.css` and follows the visitor's theme. It is just over three screens long at 1440 × 900 and about five on a 390 px phone.

Checked the built site in headless Edge at the `/GetContext/` sub-path, in both themes at 320, 360, 390, 820 and 1440 px. No width scrolled sideways, and no page logged a console error, a warning or a failed request. A scripted pass of 83 checks covered the demo starting in place from the hero button and from the hero window, navigation inside it, a theme change while it runs, closing it when the window narrows, the new tab at tablet and phone widths with the demo usable on a 390 px touch screen, the capture chosen at each width, the saved theme, keyboard order, the not-found page, print colors and the page without JavaScript.

No release exists yet, so downloads were checked against simulated GitHub responses: a Windows-only release, a visitor on a platform without an installer, all three platforms, an asset from another site, and GitHub unreachable. The page showed a download only for installers from this repository's releases. A real installer download was not tested.

Svelte reported zero errors and warnings, and all 68 unit tests passed. The 85 Edge tests last ran before this work. Since then `src/` changed in one place, the brand image path in `App.svelte`. The demo has not been opened in Firefox or Safari, and the published site was checked only for loading.

## Product copy, December 13, 2026

Checked the rebuilt debug app in an isolated Windows profile. First run and Settings showed the horizontal GetContext wordmark. Changing themes loaded the matching artwork. Neither the catchphrase nor the description appeared in the visible UI. The app and NSIS setup executables both reported GetContext for ProductName and FileDescription. No installation was performed.

Checked the local brand page in both themes at 320, 375, 500, 768 and 1280 px. The copy fit without horizontal scrolling.

## Inverse Spark, December 13, 2026

[Windows captures and design history](design/archive/2026-12-13-inverse-spark/README.md) · [Published assets](https://shilo.github.io/GetContext/)

Verified the README and brand artwork in GitHub light and dark modes. All 16 public assets returned HTTP 200. GitHub GraphQL confirmed a custom social image. Its SHA-256 matched both the Pages image and the local 1280 × 640 PNG.

Verified the [approved GetContext identity](brand.md) on Windows 11 at 100% scaling. The debug app and NSIS installer showed Orchid taskbar icons. Checked the custom app wordmark, installer title icon and welcome artwork. A temporary notification icon loaded from the shipping ICO showed the optical cut in the expanded tray and was removed. GetContext has no persistent tray feature. No installation or upgrade was performed.

## GetContext rename, December 12, 2026

The debug Windows smoke verified the GetContext page title and passed on 22 repositories and 12 linked worktrees with one scan warning and no page or console errors. The debug NSIS bundle built with GetContext product metadata. Installation and upgrade from an older build were not tested. The app identifier and credential targets remain unchanged for compatibility.

Svelte checks and 68 frontend tests passed. The Windows long-path clone fixture failed under the longer temporary root. It passed unchanged under a shorter root, followed by the complete core suite (233 passed, 6 ignored).

## Cleanup shortcut, December 12, 2026

[Placement and captures](design/CLEANUP.md#workspace-shortcut) show the new entry point on the integrated review and cleanup screens. The existing cleanup commit `4378150` is an ancestor of the visual pass `d979c6c`. There are no changes to the Rust cleanup engine or its confirmation dialog since that cleanup commit.

All 85 Edge tests passed, including direct entry, keyboard focus, a resize to 500 px, keeping a selection on a second click, starting a fresh scan empty, and finding the command by “cleanup”. The desktop control inventory was 13 expanded and 11 collapsed. All 68 unit tests passed. Svelte reported zero errors and warnings. The production build passed with the existing chunk-size warning. The cleanup page is still loaded separately.

Both [native WebView2 scenarios](../tests/e2e/README.md) passed on one fresh debug build with zero scan warnings, page errors or console errors. Cleanup opened from the shortcut, stopped for late content and pending feedback, preserved split-index timestamps, then removed two local branches and one ordinary worktree after confirmation. Reopening through Settings restored one branch name from history. Review committed only the chosen file version and recovered a pending note after reload. Both scenarios used isolated profiles and disposable repositories.

## Less text across the workspace, December 12, 2026

[Decisions and ten paired captures](design/QUIETER-SCREENS.md) cover the app after the compact menu change. The baseline at `9e4343b` passed 13 focused browser checks. During iteration the hover assertion initially sampled a line during startup. Waiting for the active checkout and testing the rendered cue resolved that failure. The welcome test now checks that Add folder describes local discovery and linked worktrees.

The final run passed 84 Edge tests in 1.9 minutes with two workers, including pointer, emulated touch, keyboard, notes, file selection, scan coverage and cleanup confirmation. All 68 unit tests passed. Svelte reported zero errors and warnings. The production build passed with the existing large chunk warning. The design scanner flagged one image without a static source. Browse repo sets its blob URL when the preview mounts and revokes it on teardown.

These checks used the frontend fixtures. The native checkout test now checks the dialog's accessible description and passed a syntax check. Native Windows integration and participant testing were outside this pass.

## Free up space, December 12, 2026

The [new page and five captures](design/CLEANUP.md) replace the inventory-only view. [Research](research/14-agent-cleanup.md) covers agent lifecycles, Git safety and session attribution. The [follow-up review](research/15-cleanup-review.md) records the initial five findings and two more rounds of challenges against the integrated application. Opening the page scans locally. Users can confirm individual items or a batch of NTFS file compression, ordinary linked worktree removal and local branch deletion. History can recreate a branch name at its saved commit. No cleanup ran on user projects.

| Check | Result |
| --- | --- |
| Windows WebView2 | Debug build passed the isolated [native cleanup scenario](../tests/e2e/README.md). The worktree shortcut opened a review. A late ignored file and a note saved during confirmation each stopped removal. Discovery left a split index timestamp unchanged. A subsequent confirmed batch deleted two local branches and one verified checkout, retaining that checkout’s branch. Reload and restore passed. The synthetic Codex record, ignored configuration and unregistered folder survived. The separate native review run passed selected-file commit and pending-note recovery. Both runs had zero console errors, page errors and discovery warnings. |
| Core and Tauri | 176 core unit tests, 57 core integration tests and 25 app tests passed. Seven manual or fixture-dependent checks were ignored across both crates. Both crates passed rustfmt and Clippy with warnings denied. The long-path clone fixture used a short disposable TEMP directory. |
| Interface | 68 Vitest checks passed. Svelte reported zero errors and warnings. All 82 Edge tests passed in a single cold run, including all 13 cleanup scenarios. The [watcher timeout](research/15-cleanup-review.md#integrated-review) reproduced with two Vite reloads during initial diff loading. Pre-bundling both lazy dependencies eliminated the reloads. The unchanged test passed in 694 ms without retries or timeout increases. |
| Safety | [19 tree tests](spikes/cleanup/TREES.md), [21 branch and ownership tests](spikes/cleanup/BRANCHES.md), [9 compression tests](spikes/cleanup/COMPRESSION.md), six origin tests and three registration preflight tests are included in the core results. The app checks selection order, scope, expiration, replay, cancellation and persisted history. |

Open checks include first-time comprehension, assistive technology, large generated roots on a nearly full drive and interruption beyond the tested failure points. No live agent sessions, user checkout cleanup, installer changes, real remote operations or process cleanup were involved. [Safety limits](CONCERNS.md#4b-free-up-space)

## Compact menus, December 12, 2026

[Toolbar comparison](design/REVIEW-ACTIONS.md) · [Current exercise](design/first-click.html)

The owner preferred familiar arrows to extra labels on the reading surface. In both themes at 1440 × 900, Review now takes 143 px and the commit arrow takes 36 px. That frees 177 horizontal pixels in total. The reader starts at the same height. Before integrating the concurrent cleanup update, all 70 Edge tests passed in the full suite. The six focused checks covered the two themes, compact sizing, menu accessibility, selected drafts, filtering and the next action after commit. Svelte check, the official autofixer and Impeccable reported no issues. All 64 unit tests and the Vite production build passed. The existing deferred chunk warning remains. After integration, 68 unit tests, 11 focused Edge tests, Svelte check and the production build passed. The dark and light desktop captures were byte-identical across the integration. The native run below predates this presentation change.

## Review actions, December 12, 2026

[Decisions and paired screenshots](design/REVIEW-ACTIONS.md) · [Independent critiques and research](research/17-review-actions.md) · [14 new captures](design/screenshots/review-actions/) · [Labelled comparison](design/first-click.html?labels)

| Check | Result |
| --- | --- |
| Source and build | Svelte check passed with zero errors and warnings. The official autofixer found zero issues in all eight edited components and offered advisory suggestions. Impeccable detect returned no findings. Vitest passed 64 tests in nine files. Production Vite and the embedded debug Tauri build passed. Vite still warns about deferred chunks over 500 kB. |
| Edge | All 69 tests passed in one full run. The first focused run exposed Enter switching to a duplicate match after focus moved. Preventing default activation fixed it. The next nine focused checks passed. Five focused confirmation and sizing checks then passed. Synthetic clicks verified both exercise variants and the separate all-file target score. |
| Safety | An incoming save during the first writer disclosure blocked the automatic commit. Switching folders and another save both reset Skip wait. With mixed versions even an authorized writer reached the version form first. A search hiding one selected path drafted only that file. Copying saved notes left the unsaved draft in place. These browser tests used simulated IPC. |
| Real Git and WebView2 | The focused Windows review run used six disposable repositories and 37 linked worktrees. Zero scan warnings, page errors or console errors. Twelve full rows fit at 1200 × 800. The first diff was 914 px wide. The queue appeared in 4666 ms. Eight switches took 664, 627, 604, 598, 618, 602, 616 and 586 ms, median 610 ms. The sample is too small for a performance claim. |
| Native behavior | Eight incoming edits, explicit refresh, detached checkout, version selection, commit, History, Browse repo and saved-note recovery passed. Git read back the chosen working version without the staged intermediate text and reported the extra file as untracked. Gzip-equivalent resources measured 111,218 bytes on welcome and 920,374 for review. |

No changes to Rust, no repeated Rust library suite, no external AI or publishing runs in this pass. The previous subscription check below applies to the previous build. Independent humans, Narrator and Windows scaling remain unverified. The model walkthroughs supplied design hypotheses only.

## Simpler review, December 12, 2026

[Decisions and comparison](design/QUIET-REVIEW.md) · [Research](research/16-review-clutter.md) · [14 new captures](design/screenshots/quiet-review/) · [First-click exercise](design/first-click.html?previous)

| Check | Evidence |
| --- | --- |
| Visual budget | 12 persistent buttons with the sidebar and 10 with the rail. The reading area begins at y = 92 px in both themes at 1440 × 900, gaining 43 px. Busy workspaces still add a filter field. The wide fixture counts the split button as two. |
| Static and unit | Svelte check found zero errors and warnings. The official Svelte autofixer returned zero issues across eleven changed components. Impeccable detect found no violations in the changed frontend sources. Vitest passed 64 tests. Vite and the embedded Tauri debug build succeeded. No Rust source changed or Rust library suite rerun. |
| Browser | 64 distinct Edge tests passed across the full run and focused follow-up. The full run passed 63. One assertion expected a removed sparkle. It now verifies the accessible writer description, disclosure and actual draft and commit calls. The 10 affected follow-up scenarios passed. Checks include the first-click page with synthetic clicks, resizing across 500–1440 px after the sidebar responds, count switching, avoiding accidental writes and rapid menu reopening. |
| Native review | The [37-worktree test](design/QUIET-REVIEW.md#measurement) passed in WebView2 with zero scan warnings, console or page errors. After removing the redundant handoff badge, the final rebuild passed the focused two-repository native test with one detached checkout. Welcome and rendered review resources totaled 110,029 and 919,204 gzip-equivalent bytes respectively. Vite still warns about large deferred chunks. |
| Live subscriptions | In a disposable repository with a local bare origin, the actual Claude Code and Codex subscription routes produced two commits via the UI and two PR drafts through IPC. Claude Code review flagged the cents problem in cart.ts. The harness reached review after checking a mismatched route, Stop and an edit during drafting. The branch contained only the two expected commits. No hosted repository or PR was created. |

The live subscription run used a build before the final menu race and handoff badge fixes. Both writers used the existing signed-in tools and synthetic file changes. The fixture's app commits inherited the machine's Git author identity locally. The harness now pins the fixture identity for future runs. No API keys were added or replaced. No real user repository was used as an AI fixture.

The live command exited with a teardown error after the provider checks. Git rejected a working-tree stash command on the bare origin. The corrected check uses refs on both repositories and validates discarded draft content. Running the corrected checks against the retained fixture verified the working file, actual branch commits, unreferenced draft, worktree registration and empty stash refs before cleanup. The fixture was removed. The provider calls were not repeated after that fix. A rebuild attempted while the executable was still open hit a Windows file lock. Rebuilding after exit succeeded.

The resizing check initially sampled the old sidebar width while the window was transitioning. It now waits for the expected rail or sidebar and still tests horizontal overflow. Quickly pressing Escape and Shift+F10 exposed an earlier close event erasing the newly opened dialog. The affected controls now ignore close events while open. Independent user results, Narrator and display scaling remain open. See the [test protocol](research/16-review-clutter.md#protocol-for-people).

## Worktree reader, December 12, 2026

[Layout comparison](design/WORKTREE-READER.md) · [Research](research/15-review-layout.md) · [21 Edge captures](design/screenshots/worktree-reader/) · [Windows fixture](../tests/e2e/worktree-scale.mjs)

| Check | Result |
| --- | --- |
| Frontend | Svelte check reported zero errors and warnings. The official Svelte autofixer reported zero issues in eight modified components. Impeccable detect returned no findings on changed frontend sources. Vitest passed all 64 tests with four workers. |
| Rust | Locked library tests passed for getcontext-core (115 passed, one ignored) and src-tauri (21 passed, one ignored). Tauri Clippy with warnings denied passed. Rustfmt checked the changed Rust files with the 2024 edition. |
| Browser | Full Edge run passed all 63 scenarios with simulated transport. Includes both themes, 500 px width, 73 folders, notes and marks across switches, failed reads, live edits, keyboard navigation and selected drafts. The expanded control count including navigation is 14 against a target of 12. |
| Windows | Vite build and embedded Tauri debug build passed. The [native comparison](design/WORKTREE-READER.md#windows-comparison) measured 12 visible rows, a 912 px viewer and a 644 ms median across eight first switches. No scan warnings, page or console errors. Eight simulated saves, selected local commit, History, Files and recovered feedback passed. The slowest switch increased by 35 ms. |
| Resources | Welcome loads 110,837 gzip-equivalent bytes under the 150,000 target. Rendered Review loads 920,007 bytes. Vite warns about deferred chunks including the minified 550.57 kB viewer. |

No participant sessions, Narrator or DPI testing, installed release build, live model, real project scan, remote writes, agent handoffs, deletion tests or long soak in this comparison. The [participant protocol](design/WORKTREE-READER.md#participant-check) remains open.

## Return to review, December 12, 2026

The [design and 19 captures](design/RETURN-TO-REVIEW.md) and [interruption research](research/14-interrupted-review.md) extend the workflow audit at `3a74490`. Earlier measurements below belong to their own builds.

| Check | Result and scope |
| --- | --- |
| Svelte and design | `npm run check` reported zero errors and warnings. The official Svelte autofixer found no issues in the 15 modified components. Impeccable reported one image warning. The Files preview sets its object URL in the Svelte attachment and revokes it on teardown. The static check cannot see that assignment. |
| Unit checks | Vitest passed 64 tests with four workers. Locked library tests passed for getcontext-core (115 passed, one ignored) and src-tauri (21 passed, one ignored). The core suite passed under a shorter temp path after its Windows path fixture hit a length limit. Tauri Clippy with warnings denied and rustfmt checks on the changed Rust files using the project’s 2024 edition passed. |
| Edge | 59 distinct scenarios passed with simulated transport. The full run passed 57. Two updated checks then passed in isolation. One expected the old menu order. The other now waits for the animation-frame layout and requires both the line and note to exist within the same 10 px tolerance. Focused reruns covered menu focus, keyboard activation, Files metadata and refresh. The expanded and collapsed control counts are 12 and 10 in the wide AI-enabled fixture. |
| Interaction regressions | Opening a folded file near the bottom now scrolls it into view. The test types a note there, switches folders and returns to the open file and draft. Open in, Ask and commit menus focus the first rendered action. Other checks cover a clean review with pending feedback, launch failure, changing filter width, a 100-commit list, History marks, Files refresh and clearing the comparison base. |
| Windows desktop | Production Vite assets and a rebuilt debug Tauri executable with `tauri/custom-protocol` passed [native WebView2 acceptance](../tests/e2e/native-review.mjs). Two disposable repos and one linked detached checkout. Zero scan warnings, console errors or page errors. Selecting by keyboard and committing one working version excluded staged-only text and left the unrelated file untracked. History and Files showed the result. The fixture originally had a fresh initial commit, so it still qualified for To review. Dating the initial commits outside the 24-hour baseline isolated generated-only work. A note added by IPC in that other checkout appeared under Notes to share after reload and could be removed via the UI. |
| Resources | Welcome loaded 109,377 gzip-equivalent bytes, under the 150,000-byte target. The selected checkout with a rendered diff loaded 918,555 bytes. The previous values were 107,733 and 916,899 bytes. Vite still warns about large deferred chunks, including the 550.57 kB minified viewer. These figures cover the document resources observed by the [probe](../tests/e2e/frontend-assets.mjs). They do not measure startup time, resident memory, installer size or worker-internal requests. |

The [focused native procedure](../tests/e2e/README.md) uses local Git with AI disabled. The other modified native scripts passed syntax checks only. No live provider requests, external handoffs, remote publication, deletion feature, soak test, complete native smoke suite or installer run in this pass. [Participant tasks](design/RETURN-TO-REVIEW.md#what-still-needs-people), Windows scaling, Narrator and restored-checkout performance remain open.

## Workflow audit, December 12, 2026

The [design review and 14 captures](design/WORKFLOW-AUDIT.md) and [external research](research/13-ai-workflow-audit.md) document the second pass on top of `b54ce72`. Code and acceptance changes are in `e52040e`. Older measurements below describe earlier builds.

| Check | Result and scope |
| --- | --- |
| Svelte and UI | `npm run check` reported zero errors and warnings. The official Svelte checker reported no issues across 13 changed components. Impeccable detect reported no findings. These checks do not establish usability. |
| Frontend behavior | `npm test -- --maxWorkers=4` passed 63 tests. Regressions include eight worktrees, 521 streamed checkout IDs, cancellation and a 500-path oversized UTF-8 patch case. |
| Edge | All 55 Playwright scenarios passed in the full run with simulated transport. The width sweep covered 500, 690, 810, 901, 1024, 1200, 1339 and 1440 px. Captures cover both themes, small and large reviews, notes, guided reading, clone, settings, publication and the selected commit dialog. |
| Rust | Locked library tests passed for getcontext-core (115 passed, one ignored) and src-tauri (21 passed, one ignored). The first core run exceeded the Windows path fixture's length allowance because the temp root was long. The entire suite passed under a shorter owned temp root. Tauri tests cover a real merge resolution, reviewed edits returning and staged versus working patch privacy. Clippy with `--lib --tests -- -D warnings` on src-tauri and rustfmt checks on changed Rust files passed. |
| Windows desktop | Vite production build, debug Tauri build with embedded assets and the [focused WebView2 flow](../tests/e2e/native-review.mjs) passed. Two real temporary repositories and an external detached worktree yielded three folders with edits, including generated-only work. The detached view had no Commit action. A manual selected commit left HEAD unchanged before confirmation and then contained the chosen working version. The intermediate staged value stayed out of the preview and an unrelated file remained untracked. History and Files showed the result. Zero page or console errors. |
| Frontend size | Directly linked JavaScript was 94,914 bytes and CSS 12,223 bytes gzipped. The [native resource snapshot](../tests/e2e/frontend-assets.mjs) measured 107,733 bytes gzip-equivalent on welcome, including HTML and icon, under the 150,000-byte target. After loading a checkout and rendering a diff, the current document's resources totaled 916,899 bytes. Vite warns about large deferred chunks, including the 550.57 kB minified viewer. These measurements cover same-origin resources visible to the page at sampling time. They do not measure startup latency, worker-internal dependencies, RSS or installer size. |

The focused native command is `node tests/e2e/native.mjs --review --exe <debug-executable>` after building with `npm run build` and `cargo build --locked --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol`. The [test guide](../tests/e2e/README.md) describes isolation. The native test disables AI. Drafting and findings used simulated responses in Edge. No live providers, sign-ins, remote writes, external handoffs, cleanup deletion, full native smoke suite or installer tests ran in this pass. The 12-control target, restored-checkout performance, [participant tasks](design/WORKFLOW-AUDIT.md#what-still-needs-people) and assistive technology checks remain open.

## Parallel review update, December 12, 2026

The [review design and visual audit](design/PARALLEL-REVIEW.md) covers both work filters, navigation, the file overview, selected-file drafting, conflict handling and the control counts. [Research](research/12-parallel-review.md) records the evidence. Earlier measurements below refer to their respective builds.

- **Frontend** passed `npm run check`, 60 Vitest tests and a Vite production build. All 50 Playwright scenarios passed in headless Edge using simulated native, Git and AI responses. The layout check covered 500, 690, 810, 901, 1024, 1200, 1339 and 1440 px. Eight affected scenarios passed again after separating the renderer. The narrower test caught Enter folding the file it had just opened. It now checks focus, expansion and the note editor.
- **Build size** measured with Node `gzipSync` on each script and stylesheet linked directly from the production HTML. Before extracting the line key helper, JS was 249,232 bytes and CSS 11,658 bytes. Afterwards JS was 92,966 bytes and CSS 11,658 bytes, totaling 104,624 bytes. Vite still warns about the deferred 551 kB raw viewer chunk. A checkout that opens directly on a diff may need it immediately. This is a bundle split, with no measured claim about native startup, memory or installer size.
- **Open checks** include the [participant tasks](design/PARALLEL-REVIEW.md#participant-check), the 12-control target, the Windows caption and tray, the native initial resource measurement and a live selected-file draft on disposable data. The Windows acceptance script has updated UI assertions. No native, provider, credential or publication tests ran in this pass.

## Work-first redesign audit on main

All five steps were present at `f820ea9`. The audit passed the frontend type check, 59 Vitest tests, 37 fake-backend Playwright scenarios in headless Edge, the Windows core and app suites, and Clippy. The core ran 91 unit tests (90 passed, one ignored), plus its integration suites. The app ran 19 unit tests (18 passed, one ignored). The WebView2 pass is a prior result.

- **Clutter.** The Svelte app measured 15 persistent controls open and 14 collapsed in a 1440 × 900 browser fixture. An upstream and a second sidebar disclosure can add controls. The old native budget assertion omitted both Claude controls and treated the Commit split button as one. [Inventory and proposed trim](design/redesign/CLUTTER.md)
- **Claude Code 2.1.345.** The loopback drafting canary offered zero model tools. The loopback review canary returned file contents from inside the fixture and refused the tested outside-path Read and Grep. The review request advertised a deferred-tool placeholder alongside Read, Grep and Glob, while the CLI init event registered only those three tools. Live production CLI tests drafted a message in 2.3 s and found the planted review bug in 2.7 s. A separate 27-file disposable CLI spike used Read and Grep and found the defect in an omitted patch. It took 11.6 s with a CLI cost estimate of US$0.243, which does not establish subscription charges or real-project quality. [Spike results](spikes/ai-commit/README.md)
- **Publish and rewrite.** The first push now explains the local config change and requires confirmation before publishing. Commit and push uses the new receipt's commit ID. Pull request input truncates at a UTF-8 character boundary. The audit pushed a fixture commit directly to a disposable bare repository and confirmed that the remote branch held the commit while the local remote-tracking query returned nothing. The editor no longer claims changing the message is safe. [Remaining rewrite decision](CONCERNS.md#2-ai-commit-new-feature-see-features-15-concerns)
- **Re-review.** The changed-since marker works without prior file bytes. Comparing only the new delta requires a reviewed blob already in Git. The app does not persist a copy. The old 59.5 fps result measured a single large diff. See the follow-up below for the continuous Review measurement.
- **Native acceptance.** The manual commit setting and notes source checks are explicit in the script. See the follow-up below for live Claude and GitHub verification. Participant testing, API credential support and the Codex provider decision remain open.

## Modular AI routes (2026-12-11)

Branch `claude/modular-ai-routes`. Settings › AI chooses the writer and the reviewer, and each route shows who receives the text and who pays. The [decision record](spikes/ai-commit/MODULAR-AI.md) has the route table, isolation probes, live timings, the T3 Code trace and the options left out.

- **Live on disposable repositories:** commit and PR drafts through Claude Code (subscription), Codex (ChatGPT), OpenCode (`opencode-go/deepseek-v4.1-flash`) and the DeepSeek API. A Stop at 300 ms (during each CLI's version check) returned at once on all four. Invalid keys and unknown models fall back with no substitute. Review through Claude Code and OpenCode found a bug that needed an unchanged file, left the repository unchanged, and kept a canary outside it and a `.env` secret out of the answer.
- **Native app** (`tests/e2e/native-ai.mjs`, debug build): commit drafts through all four routes. PR drafts and review through Claude Code and OpenCode on a disposable repository. Failure paths: another route, Stop, a file changed while drafting, an invalid key and an unknown model all opened the manual form and committed nothing. The run found the new AI commands missing from the Tauri allowlist; a Rust test now guards it.
- **Independent review:** GPT-6.2 Sol, two rounds, then Sol (high), Claude Opus 5.5 (medium) and DeepSeek V4.1 Flash (low) together. Every verified finding is fixed or recorded ([list](spikes/ai-commit/MODULAR-AI.md#independent-review)). The biggest fix: OpenCode now runs with an app-owned config folder, so the user's global plugins, agents and provider settings never see or redirect the text.
- **Not verified:** Claude Code and Codex with a valid API key, and OpenAI direct; no key was available.
- **Footprint against base `7d1dcba`** (optimized builds, back to back): executable +354 KB (+4.1%), installer +129 KB (+2.6%), initial frontend +3.4 kB gzip, idle memory +0.8 MB. Startup and hot status changed by less than run-to-run noise. Both builds miss the same frontend, hot status and VS Code memory budgets as before ([table](spikes/ai-commit/MODULAR-AI.md#evidence-this-machine-2026-12-11)).

## Native Windows follow-up

- AI eligibility is tracked per capability, and Settings names the Claude subscription route and its CLI sign-in command. Claude Code remains the active provider. The [modular AI decision record](spikes/ai-commit/MODULAR-AI.md) records the T3 Code trace, live subscription and metered fixture runs, and the evidence needed to add a route.

- A packaged WebView2 run exposed missing Tauri permissions for AI review and Stop. Both are now declared for the main window. The live rerun found the planted bug in 3.3 s, committed only the fixture file using Claude's message in 8.2 s, and opened a private GitHub pull request using Claude's title and description in 10.3 s from the click. The UI displayed the PR number and GitHub confirmed the exact commit SHA. The first drafting attempt fell back to the manual form. The successful rerun used a prompt that specifies plain text and line wrapping. The fixture remains open with no checks configured. [Private fixture PR](https://github.com/Shilo/igc-native-verification-20261210-212538/pull/1)
- The manual pull request form now offers **Generate title and description** when Claude Code is available. A focused headless test checks that it fills both fields without publishing. The default click still drafts and publishes in one flow, with confirmation before saving a missing upstream.
- The native manual-path acceptance run passed with 22 fixture repositories, 12 linked worktrees, and a 328 ms watcher event. It covered manual commit, first-push confirmation, fake GitHub CLI, notes storage and clipboard, clone and the window controls. Both next-step menus also expose the manual forms with Claude available.
- The toast review shortened note confirmations and commit and PR receipts, and removed the success toasts that repeated Claude’s results in Review. Receipts keep their editing actions, and partial Git outcomes keep their recovery instructions.
- Native note hand-off copied the fixture note to the clipboard for both tools and dispatched the launch. T3 Code registered the exact disposable checkout in its local project state. Codex’s receiving window and trust prompt were not independently observed in this native run.
- A single diagnostic WebView2 run scrolled through 13 of 30 fixture files over 63,720 px at 60 fps, with a 16.8 ms 95th-percentile frame interval. The same debug executable measured 524 ms to the cached checkout picker, 151 ms median hot status latency, 98.5 MiB median idle private working set, and 255 kB initial gzip. The status, memory against the VS Code reference, and frontend size exceeded their budgets in this run. Re-measure those budgets on an optimized release build.
- Superseded on 2026-12-11: the provider route is chosen in Settings › AI, including key routes ([Modular AI routes](#modular-ai-routes-2026-12-11)). [T3 text generation](https://t3.codes/docs/text-generation) · [T3 Claude setup](https://t3.codes/docs/providers-claude) · [T3 Codex setup](https://t3.codes/docs/providers-codex)

## Windows integration and hardening

- The [handoff prototype](design/archive/2026-11-30-v0.2-cleanup-baseline/README.md) is archived. The [online research and two-round design debate](design/SIMPLICITY.md) settled on one combined checkout picker, a collapsed rail, visible Open in, and a unified diff. The [working prototype](design/mockup.html) and three [comparison layouts](design/simplicity/README.md) are available.
- Rust 1.100.1 MSVC, rustfmt and Clippy are installed for the current user. Visual Studio Community 2026 already has the C++ x64 toolchain and Windows SDK 10.0.26100.0. The Cargo bin directory is available at `%USERPROFILE%\.cargo\bin`.
- Tauri 2.13 is selected. Its blank Windows shell used 69.88 MiB idle private working set, reached readiness in 524 ms median on warm launches, and produced a 1.09 MiB unsigned installer. Pierre is the diff integration candidate. [Spike results](spikes/README.md)
- The native app connects streaming discovery, worktree switching, live Changes, History, Files, branch comparison, persisted review state, Recent work, manual commit, sync, checkout handoff, and cleanup inventory. WebView2 found 21 repositories and 12 linked worktrees in the test fixture and delivered a targeted external T3 worktree event in 337 ms. The same run verified the exact target in the app and opened the review tabs. [Windows acceptance](../tests/e2e/README.md)
- The Windows clone flow is available from the empty workspace and command palette. WebView2 cloned from a disposable remote inside and outside watched folders and selected both same-named checkouts after a reload. Edge exercised keyboard focus, retry, and switching during a clone at 640 × 480 in light and dark themes. [Clone design](design/CLONE.md) · [Windows acceptance](../tests/e2e/README.md)
- A [redesign proposal](design/REDESIGN.md) answers the [redesign handoff](design/REDESIGN-HANDOFF.md) with four prototypes, three rounds of simulated first-use tests and [new research](research/10-redesign-research.md). The owner approved it on 2026-12-10 and chose the UI: layout A, a [working prototype](design/redesign/ui/index.html) in dark and light ([REDESIGN §11](design/REDESIGN.md)). Two AI participants completed its 14 first-use tasks. [FEATURES](FEATURES.md), [PROPOSAL](PROPOSAL.md) and [CONCERNS](CONCERNS.md) describe the redesigned scope as of 2026-12-10. Every test used AI participants, so the participant gates below stay open.
- **Redesign step 1 of 5 is in the app: the Recent work sidebar and the `repo ▾ · branch ▾` header.** It replaces the rail of project tiles and the What’s new page.
  - **Recent work** lists every checkout with files to review that changed in the last 3 days (`RECENT_WORK_DAYS` in `src/recent-work.ts`), grouped by repository, 5 rows each and then "+N more with changes". A row shows the tool's letter (T, C, X, or a ring), the branch without the tool's prefix, when it last changed, and the files to review and uncommitted. A checkout with no branch is named by its work. The repository heading opens the main folder. "Older uncommitted work" and "Other repositories" are folded lines. Rows keep their place while the pointer is over the list.
  - **The sidebar is open on first run and then as it was left** (the `sidebar` setting in SQLite). Collapsed, and in windows under 900 px, it is a 64 px rail with Work, its count, and Settings.
  - **Header.** The repository name opens the same list as a menu, with the search of every checkout as its last line. The branch name opens a menu that names the folder a switch would change. Switching branches is not in the app, so the menu says so and adds no Git write.
  - **One background read, `recent_work`**, counts each checkout. Since step 2 it counts the same files as the Review page (below). Age comes from file times and the checkout's reflog, with no extra Git call.
  - **Verified at step 1:** frontend type check, 26 frontend unit tests, and 8 Playwright scenarios in Edge. The native run got Recent work, its counts, row and heading selection, the commit flow, and the saved sidebar state across a reload, but did not pass end to end. The header's Recent work menu, opened before the first read ended, stayed on "Checking your folders…"; step 2 fixes that and tests it.
  - **Not in this step:** "writing now" and letters for Cursor and Copilot. The read is not measured on the real machine's 344 checkouts yet.
- **Redesign step 2 of 5 is in the app on this branch: the one-page Review.** It replaces Changes · History · Files with a file list beside the diff, so the window has two columns: the sidebar and the page, at full width. The 328 px notes margin is not reserved.
  - **Tabs are Review · History · Files.** The scope switch is gone. The Review tab's count, the page's file menu and the Recent work row count the same files.
  - **One page against the base branch:** the merge-base diff with the base (origin/HEAD, else main, master, trunk or develop) plus untracked files. "Uncommitted" comes first, then each commit under its subject, newest first; each file sits under the newest commit that touched it, and files from merged or older commits go under "Earlier commits" (at most 100 commits are listed). On the base branch itself, the page lists its recent first-parent commits since the review baseline, at most 8. File headers are sticky. File bodies mount lazily as they near the screen.
  - **Page bar:** the tabs, a file menu chip ("File 2 of 5 · cart.ts") that jumps to a file, and **Commit at the top right** (the existing commit dialog, which step 3's next-step button replaces). J and K step between files.
  - **Marking is explicit.** "Mark reviewed" on each file folds it and moves to the next unread file. A commit whose files are all reviewed folds to one line. The auto-mark after about one second and its setting are removed. Marks stay in `seen_blobs`, keyed by the file's identity; schema 5 adds the blob a mark was made on and when, an object ID only.
  - **"Changed since you read it"** is amber. "Show only what is new" appears only when Git already has the reviewed blob as an object (`cat-file --batch-check`); it compares in the page, writes no objects and keeps no copies of file contents. Amber bars on the changed lines are not built.
  - **Generated files and lockfiles** fold under one line per group and are not counted; they are never hidden. The rules are in `is_generated` in `crates/getcontext-core/src/git/review.rs`: common lockfiles, `.gen.`, `.generated.`, `_generated.`, `.g.`, `.pb.`, `.min.js`, `.min.css`, `.snap`, and `generated` or `__generated__` folders.
  - **When everything is reviewed** the page says what is left: uncommitted files and the Commit button, or that the commits are ready to push or to open as a pull request on the base branch.
  - **Verified:** frontend type check; 35 frontend unit tests (9 new for grouping, marking, the folds, J and K, the counts and the done message); 16 Playwright scenarios in Edge (8 new: the page in dark and light, explicit marking and the commit fold, nothing marked by opening or scrolling, J and K and the file menu, the changed-since mark and "Show only what is new", the Recent work menu that opened early, and the commit's Undo after a trip to History); the core suite (78 unit tests and the integration tests, including the schema 5 migration) and the app crate (8, one ignored), including a fixture test that the page and Recent work count the same files, that a mark survives a commit, and that a re-edited file comes back. **The native WebView2 acceptance run (`node tests/e2e/native.mjs --ui`) passed end to end** on the fixture world: the counts agree between the row, the tab and the page, a click marks a file and takes it off the row, the mark survives a commit (the commit folds to "1 file reviewed"), and Undo brings the file back still marked. Undo worked in all three native runs that reached it. That check had found the commit receipt lost on a trip to History; it is now kept per checkout.
  - **Not in this step:** the next-step button, "writing now", the notes margin and AI review (steps 3 to 5). The scroll of a long page was not measured on the large fixture.
- **Redesign step 3 of 5 is in the app on branch `claude/redesign-next-step-d48931`: the next-step button.** One button at the top right of the page bar is always the next step, the only inverse button on screen. It replaces step 2's Commit button. The rules are `nextStep` in `src/next-step.ts`; the button is `src/components/NextStep.svelte`. [Screenshots](design/redesign/screenshots/step3/)
  - **States, in order:** an operation in progress or a conflict says so, with no button. Uncommitted files: **Commit N files**, menu Commit and push · Write the message myself · Choose which files. An open pull request: "PR #n · checks" and **Open on GitHub**. Commits on the folder's own branch with a remote: **Open pull request** ("N files not reviewed" beside it when some are), menu Push only · Write the title and description myself. A branch with an upstream and commits ahead: **Push N commits**, which takes the toolbar's Push.
  - **Commit** uses the existing AI commit path and its gate. **The gate is still off in the normal build**, so the button reads "Commit N files" without the sparkle and opens the manual form, and its menu says why. With the gate on, one click has the agent CLI write the message and commits; the first time, a dialog names the tool (`aiNotice` setting). After a commit, a message says what was committed and who wrote it, with **Edit message** (amend) and **Undo** while the commit is HEAD and unpushed.
  - **The rewrite rule changed:** Edit message and Undo are refused once any remote-tracking ref contains the commit (`for-each-ref --contains … refs/remotes`), not only when the repository has no remote at all, so a feature branch in a clone can amend before it is pushed. The revocation stays sticky.
  - **"Still writing":** a file event from the watcher (worktree content, not index or HEAD) marks the folder as written to for 45 s (`SETTLE_MS`). Meanwhile the button waits with "T3 Code is still writing" (or the folder's tool) and **Commit anyway**, which overrides once; the Recent work row and its menu say "writing now"; and the branch menu warns that a switch would move the work out from under the agent.
  - **Push and pull requests:** Push on a branch with no upstream publishes it (`publish` in `crates/getcontext-core/src/git/sync.rs`: the branch's push remote, else `remote.pushDefault`, the only remote or origin) and, on that click, records `branch.<name>.remote` and `.merge` in the repository's local config. **Open pull request** pushes the branch and runs `gh pr create`; the title and description come from the agent CLI when the gate is on, else from fields prefilled with a single commit's subject. A message shows the number and title, with **Edit title and description** (`gh pr edit`) and **Open on GitHub** (`gh pr view --web`). `gh` is read only when a checkout with a remote is opened or fetched, never polled. If `gh` is missing or signed out, the step after a commit is Push and its menu says how to enable pull requests. The app never merges. Every write runs on a click and refuses while a lock file or an operation is in progress.
  - **Two step 2 fixes:** a reviewed file stays folded when the page reads the folder again (a fold is now remembered with the state it was chosen on, so a new default no longer inverts it), and a file shows a horizontal scrollbar only when a line overflows.
  - **Verified:** frontend type check; 44 frontend unit tests (9 new for every button state and the settle gate); 22 Playwright scenarios in Edge (7 new: the reviewed fold after a refresh, the scrollbar only on a long line, the gate-off commit with Edit message and Undo, the one-click agent commit with its notice, commit → pull request → status, the settle gate and Commit anyway, and the path without `gh` ending at Push); the core suite (78 unit tests and the integration tests, with new tests for publishing a branch, publishing without a remote and the new rewrite rule) and the app crate (12, one ignored, with tests for reading `gh` JSON, summarizing checks and finding `gh` only in absolute PATH entries); Clippy and rustfmt clean on both crates. The fixture world gains `sync.feature`, a clone on `claude/feature` with an uncommitted file. **The native WebView2 acceptance run (`node tests/e2e/native.mjs --ui`) passed end to end** on the fixture world, with a fake `gh` first on the app's PATH and the fixture's disposable bare remote: a reviewed file stays folded after Undo; a file written in the T3 worktree holds the button at "T3 Code is still writing", shows "writing now" on its row and the warning in the branch menu, and Commit anyway brings Commit back; the ahead clone pushes from the page bar; and on `claude/feature` the button walks Commit 1 file (the manual form, gate off) → Push 1 commit with "gh auth login" in its menu while `gh` is signed out (the push publishes the branch to the bare remote) → Open pull request after signing in and fetching → "PR #7 · No checks" and Open on GitHub. The fake recorded the head, base, title and description, and no merge. The clutter check counts the split button (main action and its menu caret) as one control; counted as two, the dirty page has 13 against the budget of 12.
  - **Known nit (fixed in step 4):** a toast at the bottom right could sit partly under the centred commit or pull request message.
  - **Not verified:** a real `gh` against GitHub (every test uses a fake), the AI commit and pull request text with the gate on in the native app, and checks other than "No checks" natively.
- **Redesign step 4 of 5 is in the app on branch `claude/redesign-notes-handoff-9bda46` (built on step 3): notes on lines, handed to the agent's tool.** The Review page now has layout A's margin: 328 px to the right of the code (288 px below 1240 px wide, where the Commands shortcut hint also goes). The margin is `src/components/NotesMargin.svelte`; the rules are `src/notes.ts`.
  - **Writing a note:** click a line of code, or Tab into a file's diff, move with the arrow keys and press Enter. Type and press Enter (Shift Enter for a new line, Escape lets the line go). The line gets a tint and a "Your note" label at its end; the card sits in the margin beside its line and moves down when it would overlap the card above, as `placeNotes` does in the prototype. Lines come from Pierre's own line positions, so a card finds its line even where the diff has not rendered it yet; a file whose diff is not loaded anchors its cards to its header. A card can be removed. A removed line takes a note on the old file's numbering. Generated files take no notes.
  - **Notes belong to the checkout** and survive switching to other work and back, and a restart. They are in the app's SQLite store, schema 6 (`review_notes`): checkout, file, line, side and the note. No code is stored. Sending clears the notes that were sent.
  - **The button under the notes says what will really happen.** No tool has a proven route for a prefilled message, and **the app's Open in path cannot open T3 Code, Claude or Codex at a folder** (the T3 route returns "Exact checkout routing is unavailable"). So for those tools the button reads **"Copy 2 notes for T3 Code"**: it copies the notes as one prompt, and the line under it says to paste into that tool's chat for this folder. Only where Open in already opens the tool at the folder (Cursor today) does it read "Copy 2 notes, open Cursor" and open it. A folder with no known tool gets "Copy 2 notes" and "Notes for your agent". Plain Open in keeps the notes and says so.
  - **See the prompt** shows the exact text that is copied: a header with the repository, branch and folder, then one entry per note in page order, `path:line` (with "(removed line)" for the old side), the line of code read from the diff at send time and quoted with four spaces, and the note.
  - **Messages stack.** Notices, the last commit and the pull request message share one stack centred under the page, newest at the bottom, so they no longer overlap each other, the notes margin or the status at the bottom right. The commit and pull request dialogs also regain their centred, filled layout, which `.popover` (loaded later) had been overriding in the dev build.
  - **Verified:** 51 Vitest unit tests (7 new for the send label per tool, the quoted line, the prompt format and card placement), `svelte-check` with 0 errors and 0 warnings, 28 Playwright tests in one full run (6 new: adding notes on two files that survive switching, the exact prompt and clipboard text with store rows that hold no code, removing and Escape, plain Open in keeping notes, keyboard entry by Tab, arrows and Enter, the Cursor route at 1200 px, light mode with a pushed card, and stacked messages), 79 getcontext-core unit tests plus its integration suites (schema 6 and notes per checkout), 13 app crate tests, Clippy clean. The native WebView2 run (`node tests/e2e/native.mjs --ui`) passed with its new notes stage: a note on the first added line, the `review_notes` row and columns checked through SQLite, the prompt after a reload, Send, the rows cleared and the real clipboard equal to the prompt (the earlier clipboard text is restored afterwards). Its first attempt failed because the margin narrowed the page under the 620 px query that hid the file label in the section heading; that rule now applies at 480 px. Not verified: opening T3 Code, Claude or Codex, which Open in cannot do, so the button only copies for them.
  - **Not in this step:** findings from an AI review in the margin, and the reading order (step 5). Direct hand-off with a prefilled message to T3 Code, Claude or Codex stays a release gate.
- **The agent CLI path and the hand-off are verified on branch `claude/verify-ai-handoff-2f76b8` (built on step 4).** [AI commit spike](spikes/ai-commit/README.md) · [Hand-off](spikes/ai-commit/HANDOFF.md)
  - **Claude Code writes commit messages and pull request text by default.** The proof was a canary: a fake model on 127.0.0.1 forced write, delete, shell, fetch, outside-read and MCP calls. With the app's flags Claude 2.1.345 offered the model no tools and refused every call. The folder, the sentinel and the canary URL stayed untouched. Live drafts took 2.5 to 3.4 s for diffs of 343 bytes to 60 KB. The model ignored an instruction planted in the diff.
  - **How the gate works now.** It accepts Claude Code 2.1.332 and later within major 2, instead of one pinned binary. Every run reads Claude's init event and discards the draft unless it shows no tools, no MCP servers and `dontAsk`.
  - **The off switch.** Settings › AI › "AI writes commit messages and pull requests, and reviews when asked" turns it off (`aiDrafts`). Without Claude Code, or with it off, the button opens the manual form and says why. The one-time notice naming Claude Code still comes first.
  - **Two fixes that kept it from running here.** `TEMP` now points to a sibling scratch folder; Claude writes a file-watch probe there. Git detection now ignores an empty `.git` folder, which this machine has in the user's home folder, as Git itself does.
  - **Codex drafts since 2026-12-11.** With its shell and code mode disabled, tool attempts fail closed. Any tool item discards the draft ([decision record](spikes/ai-commit/MODULAR-AI.md)).
  - **A read-only Claude invocation for AI review is proven** (Read, Grep, Glob, inside the folder only). Codex's read-only sandbox blocks reads as well, so it has no review route.
  - **The notes button opens T3 Code and Codex at the folder.** It reads "Copy 2 notes, open T3 Code" through T3's bundled `t3 app <folder>`, or "…, open Codex" through `codex://threads/new?path=`. Owner-approved launch tests on a throwaway folder opened each at exactly that folder.
  - **Claude stays copy-only.** Its link opened a Claude worktree at the main checkout.
  - **No prefilled message is used.** Claude's `q=` and Codex's `prompt=` were not seen working on screen.
  - **Verified:**
    - `svelte-check` with 0 errors and 0 warnings.
    - 52 Vitest unit tests: the send routes per tool.
    - 32 Playwright tests in one full headless run in Edge. The new ones cover the notice before the first AI commit with Cancel, the Settings switch, the manual path without a proven tool, Codex opening and Claude copying.
    - getcontext-core: 82 unit tests plus its integration suites, with tests for the version range, the init check, Git detection and the separate `TEMP`.
    - The app crate: 15 tests, with the gate defaults and the Codex link that carries only the folder.
    - Clippy clean on both crates.
    - One live run of the production draft path (`GETCONTEXT_LIVE_ROUTES=claude-subscription cargo test --test ai live_drafts -- --ignored`).
  - **Not verified:**
    - The native WebView2 run (`node tests/e2e/native.mjs --ui`). It was skipped because it opens windows while the owner was using the computer.
    - The AI commit and the T3 and Codex routes clicked inside the native app. The routes were tested with the same commands from a shell; the app passes the Codex link through `explorer.exe` rather than `start`.
    - Codex's trust dialog, which was left unanswered.
- **Redesign step 5 of 5 is in the app on branch `claude/redesign-ai-review-4a8fab` (built on the verification branch): AI review and "Walk me through it".** [Spike notes](spikes/ai-commit/README.md#live-run-of-the-read-only-command-2026-12-10-step-5)
  - **Ask Claude to review** sits in the page bar beside the next step, as in the prototype, only when Claude Code is verified and Settings › AI is on, and only while files are unread. It sends the unread files' list and their patches (64 KB at most; files past that are listed for Claude to read in the folder) and runs Claude Code read-only in the checkout: Read, Grep and Glob, every other tool refused by name. While it reads, the bar shows "Claude is reading N files…" with Stop. The first run shows a one-time notice naming Claude Code and saying it may read other files in the folder and change nothing (`aiReviewNotice`).
  - **Findings show in the notes margin** beside their lines ("✦ Claude" on the line), each with **Add to notes** and **Dismiss**. A kept finding becomes an ordinary note labelled "From Claude" (store schema 7 adds a `source` column, still no code), and the existing hand-off sends it as "From Claude’s review: …". Dismissed findings go. The button becomes "Claude flagged N" and steps through them. Findings live on screen only, per checkout, and hide when their file changes after Claude read it.
  - **Walk me through it** (the menu beside the button) shows "Claude’s reading order": each file Claude placed, numbered with its sentence, then any file it did not place with no invented sentence, then reviewed and generated files. J and K and the file menu follow that order; "Back to commit order" restores the page.
  - **Every run is checked** (`crates/getcontext-core/src/ai/review.rs`): the commit path's version and sign-in preflight; an init event with only Read, Grep and Glob, no MCP server, `dontAsk` and this checkout as its folder; no call to any other tool; one result within 8 turns; JSON whose findings name only files that were sent, with bounded plain text, at most 8. Anything else is discarded with a message that nothing was used or changed. Three-minute limit, 4 MB output cap. Nothing commits, pushes or edits a file.
  - **Verified:** `svelte-check` 0 errors and 0 warnings; 59 Vitest unit tests (7 new: the input and its cap, which findings show, the reading order hiding nothing, labels, the kept finding in the prompt); 35 Playwright tests in one full headless run in Edge (3 new with a fake Claude: findings beside their lines with the exact input sent, keep and dismiss, the prompt, nothing committed; the reading order with J; Stop, and the Settings switch hiding the button); getcontext-core 90 unit tests plus its integration suites (new: the stream check, answer parsing, the read-only argv and environment, the mock CLI flow, schema 7); the app crate 18 tests (new: the gate and its Settings switch); Clippy clean on both crates. Live, against the owner's Claude Code 2.1.345: the command once on a trapped throwaway repository under `%TEMP%` (review 5.1 s, reading order 4.8 s, repository byte-for-byte unchanged), and once through the app's own `review_changes` (3.2 s, one correct finding).
  - **Native run after the merge (2026-12-10, on `claude/redesign-proposal`):** `node tests/e2e/native.mjs --ui` passed end to end in WebView2: 22 repositories and 12 linked worktrees, watcher event in 332 ms, the next step, notes, clone and the review tabs, with no console or page errors. The script now turns AI drafting off in Settings before its manual commit, so it never calls a real model, and expects the notes store's `source` column.
  - **Still to verify in the native window:** clicking AI review and AI commit with the real CLI. The audit above includes a live Read on a synthetic change. Large real changes remain unmeasured. Codex stays off pending a verified read-only route or an owner decision.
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
| Git processes at idle, 60 checkouts, debug build | 0 in 3 minutes (1,463 a minute before) |
| Git processes at startup, same fixture | 816 (816 before) |

The optimized benchmark build uses the temp-only `fixture-profile` feature. NSIS installed and uninstalled successfully in a temporary location with the feature disabled. A separate read-only scan of `C:\Programming_Files` saved 202 repositories and found 131 available linked worktrees in 6.2 seconds. It reported one discovery warning. The cleanup scan completed with 344 checkout entries after the time budget was raised. [Windows test and benchmark commands](../tests/e2e/README.md)

The 31-minute WebView2 soak passed on integration build `7e5be89`. It processed 465 fixture commits and 918 concurrent status reads across 155 bursts, and checked 20,803 frames for movement before refresh. Private working set rose by 58.0 MiB between the early and late sample windows, just below the 60 MiB growth limit. The final toolbar build passed the 20-second regression smoke and the expanded native acceptance test. The Windows core suite passed 125 tests with one manual benchmark skipped. Seven Tauri tests, 17 frontend unit tests, and three Playwright scenarios passed.

## Release gates

- The installer configuration carries the MIT license and both third-party notice files. Run `npm run notices` after the last dependency change before a release, and check that the installed app folder has all three files. The installer built on December 22, 2026 contains them.
- Closed: the app and the website demo leave out the six Shiki grammars (ada, ahk2, gnuplot, nginx, org, racket) and the aurora-x theme that are under the GPL. [Empty files](../scripts/gpl-grammars.ts) take their place, so those languages show as plain text, and either build fails if an original returns.
- The five-second comprehension test and pointer-only test still need participants, including the choice between Add folder and Clone repository. Automated keyboard and pointer walkthroughs check interactions in Edge and WebView2.
- The installed launch needs an isolated Windows profile to avoid migrating an existing app database. Post-reboot cold startup needs its own run.
- Notes go to agent tools through the clipboard, and the app now opens T3 Code and Codex at the checkout (verified with owner-approved launches on a throwaway folder, [HANDOFF](spikes/ai-commit/HANDOFF.md)). Still open: Claude at a Claude worktree (its link opens the main checkout), and a prefilled message for any tool.
- Automatic commit messages and pull request text are on with Claude Code, whose tool isolation was proven on 2026-12-10 and is rechecked on every run ([spike](spikes/ai-commit/README.md)). Since 2026-12-11, Codex, OpenCode and the DeepSeek and OpenAI APIs can draft too, chosen in Settings › AI ([Modular AI routes](#modular-ai-routes-2026-12-11)). Managed Claude deployments (policy files or registry keys) still fall back to manual commit.
- [Free up space](design/CLEANUP.md) uses confirmed NTFS file compression, verified ordinary checkout removal and guarded local branch transactions. Managed folders, whole repositories and uncertain data stay protected from removal. See [remaining limits](CONCERNS.md#4b-free-up-space).
- Git sync uses configured credentials. The default build leaves automatic SSH askpass disabled after the bundled helper corrupted a Unicode passphrase in a disposable fixture. WebView2 verified the integrated window controls, the narrow layout, and the system-frame option. Native Snap Layout hover remains a system-frame feature. [Window toolbar research](design/WINDOW-TOOLBAR.md)
- Clone uses configured Git credentials. Live HTTPS and SSH sign-in still need verification with a test account.
- The five approved redesign steps are merged on `main`: Recent work and the header, continuous Review, next step, notes, and AI review. The branch menu identifies the checkout. Branch switching and creation remain separate work. [PROPOSAL §7](PROPOSAL.md)
- AI review and the reading order run through the read-only Claude Code invocation proven on 2026-12-10 and run live in step 5. Codex has no read-only route. Pull requests need `gh` installed and signed in. [CONCERNS §2b](CONCERNS.md)
- v1.1 and v1.2 work is deferred while Windows release gates remain. This includes general branch creation, cross-repo file search, CLI/deep links, wider session awareness and pull requests from cloud agents.
