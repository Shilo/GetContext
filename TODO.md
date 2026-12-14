# To do next, and open concerns

Updated 2026-12-13. [STATUS](docs/STATUS.md) records verification, [CONCERNS](docs/CONCERNS.md) explains each concern and [MODULAR-AI](docs/spikes/ai-commit/MODULAR-AI.md) covers the AI routes. Tick items here when they're done, and add new ones here first.

## Needs the owner

- [ ] **Your OpenCode sessions.** About 100 of your OpenCode sessions were hidden during testing on 2026-12-11, before the "delete only the IDs I created" rule. A copy taken beforehand is at `C:\Users\shilo\opencode-recovery-2026-12-11`. Decide whether to restore them.
- [ ] **Verify the keyed AI routes.** Save an Anthropic key and an OpenAI key in Settings › AI and run one draft on each: Claude Code with a key, Codex with a key, and the OpenAI API. Only invalid keys have been tested so far.
- [ ] **OpenCode in the app ignores your global OpenCode settings**, apart from what they turn off. Since 2026-12-11 the app runs OpenCode with its own empty config folder, so your plugins (the GitKraken hook), agents, MCP servers, instructions and custom providers don't load. Your provider denies and disabled models are still honoured. A provider connected only through an environment variable or a custom provider entry won't work in the app until you connect it with `opencode auth login`. Say if you'd rather have it work differently.
- [ ] Decide whether a pull request gets a one-line preview before it is published ([CONCERNS §2b](docs/CONCERNS.md)).
- [ ] Decide light-mode word-diff contrast (the 1.25:1 separation is the weakest token; research 05 §5.3).
- [ ] **Publish the first release.** The [website](docs/WEBSITE.md#downloads) turns on its Windows download button when the newest GitHub release carries a `*-setup.exe`. Until then the button leads to "Installer coming soon" and the build instructions. Nothing was published for you.

## AI routes: follow-ups and residual risks

- [ ] **Direct API Stop:** if the TLS handshake finishes after Stop, the request line and headers (with the key, to that same provider) can still go, though the diff can't. Closing this needs a connector that checks cancellation before writing headers.
- [ ] **Key copies in memory:** the copies made for a child's environment, the `Authorization` header and the IPC string are freed but not wiped. A cancelled HTTP worker keeps its copy until its 45 s deadline.
- [ ] **Stopping a CLI mid-answer** is proven by the runner's unit test, not live: a Stop at 300 ms always lands during the version check. Add a live test that stops after the prompt is sent.
- [ ] **Review sees whole files in the checkout.** Claude and OpenCode refuse `.env` and `.env.*`, but other secrets in tracked or untracked files can reach the reviewer's provider. Consider a wider deny list (keys, `*.pem`, credentials files).
- [ ] **OpenCode review has no grep** (it could read `.env` lines). Reviews may be slower or shallower; revisit if OpenCode gains file-level grep rules.
- [ ] **Junctions and symlinks inside a checkout** pass the text-only path checks. Both tools refuse paths outside the folder, but the app's own record check doesn't resolve links.
- [ ] **Managed Claude deployments** (policy files or registry keys) still fall back to the manual form.
- [ ] **Codex review** isn't offered: Codex's read-only sandbox blocks reads inside the checkout on Windows.
- [ ] The native side accepts any stored notice line; only the app enforces "the last eight routes".
- [ ] **An OpenCode commit draft was once refused as malformed** in the native run (2026-12-11). It did not recur in two more native runs and four adapter attempts, and the safe path held (manual form, nothing committed). Commit drafts stay strict about the blank line after the subject. If it recurs, log the refused text in a debug build to see which rule it hit.

## Release gates (from STATUS)

- [x] Rebuild [Free up space](docs/design/CLEANUP.md) around a scoped scan, explained protections, source evidence, exact confirmation, per-item outcomes and disposable Windows tests.
- [x] [Challenge cleanup](docs/research/15-cleanup-review.md) on Windows, check branch outcomes and metadata, filter by target drive and review all eligible folders without selecting branches.
- [x] [Recheck the integrated cleanup flow](docs/research/15-cleanup-review.md#integrated-review), including single-result selection, pending feedback, active reads, private aliases, interrupted branches and the cold-start diff refresh.
- [x] Challenge the six first clicks with two independent model reviews. [Decisions, captures and tests](docs/design/REVIEW-ACTIONS.md) cover the resulting changes. No owner testing is needed for this iteration.
- [ ] Run the [expanded participant checks](docs/design/WORKFLOW-AUDIT.md#what-still-needs-people) for the two work filters, file overview, review marks, hand-off and selected draft. Include Add folder versus Clone repository. The [current wide fixture](docs/design/REVIEW-ACTIONS.md) has 12 persistent controls expanded and 10 collapsed. Run the [offline first-click comparison](docs/design/first-click.html) and [live tasks](docs/design/WORKTREE-READER.md#participant-check) with unfamiliar readers. Count immediate write targets separately from navigation misses. The original exercise remains at [previous comparison](docs/design/first-click.html?previous). Test compact rows, hidden timestamps, the two eight-item thresholds and the narrower reading area when notes open. Test discovery of Fetch and AI review, and returning to feedback on clean work. Check focus after a row disappears. Evaluate whether readers also need to restore a previous History selection, Files ref and expanded directories.
- [x] Verify Windows worktree discovery, a mixed staged and working selection, the resulting commit, History and Files on isolated real Git data. [Results](docs/STATUS.md#workflow-audit-december-12-2026)
- [ ] Verify Narrator and display scaling, keyboard focus when a row stops qualifying, and the eight-to-nine-file transition with new users.
- [ ] Recheck the 48 px toolbar, compact notes tray and selected-file draft with the native Windows app on disposable data.
- [ ] Installed launch in an isolated Windows profile, and a cold start after reboot.
- [ ] Notes hand-off: open Claude at a Claude worktree (its link opens the main checkout), and a prefilled message for any tool.
- [ ] Validate cleanup with first-time users, Narrator, large generated roots, simulated low disk space, abrupt interruption and additional concurrent writers. Keep custom agent sessions, NTFS metadata races and new Git registrations during ref transactions in the [safety review](docs/CONCERNS.md#4b-free-up-space). All destructive tests stay in disposable projects.
- [ ] Git sync credentials: SSH askpass stays off after the bundled helper corrupted a Unicode passphrase. Clone over HTTPS and SSH still needs a test account.
- [ ] Branch switching and branch creation.
- [ ] Code signing (Azure Artifact Signing price and eligibility are unconfirmed).

## Website

- [ ] Rerun `npm run site:shots` after a visible UI change, so the [page](docs/WEBSITE.md) shows what people will install.
- [ ] Remove the SmartScreen note from the page once the installer is code signed.
- [ ] After the first release, update the page's own HTML, which still describes the time before it. [Downloads](docs/WEBSITE.md#downloads) lists the places.
- [ ] Open the live demo in Firefox and Safari. It has been run in Edge only.
- [ ] Have a native speaker read each of the page's nine translations. They were written and cross-checked by AI. [Languages](docs/WEBSITE.md#languages) says how to change them.
- [ ] The website's link previews and search results are English only. Separate pages per language would fix that at the cost of ten copies of the page.
- [ ] A file heading shortens the file name while its three hover tools, invisible until hovered, still hold 88 px. The page's "Changed" capture shows it (`src/lib/mon…`).
- [ ] The live demo cannot follow a theme change without restarting, because the app reads its theme once at startup.
- [ ] The demo's first screen fetches about 930 kB compressed. It loads only after a click, but the diff viewer is the bulk of it.
- [ ] A web version of the whole app is not viable ([research 18](docs/research/18-web-version.md)). After the first release, decide whether to test demand for reviewing your own work in the browser with a vote link, before writing any code ([§8](docs/research/18-web-version.md#8-recommendation)). If it is built, use the snapshot route, where the user's own `git` writes one file and the page only displays it ([§12.3](docs/research/18-web-version.md#123-the-route-that-gets-closest-git-is-the-helper)). A [throwaway prototype](docs/spikes/web-snapshot/README.md) showed the route works end to end and what a real version must change.

## Performance budgets

- [ ] Measure restored-checkout startup and reduce the cost of a visible diff. The [WebView2 resource snapshots](docs/STATUS.md#workflow-audit-december-12-2026) measured 107,733 bytes on welcome and 916,899 bytes after opening code, gzip-equivalent. The latter exceeds 150 kB.
- [ ] Hot checkout status: about 150 ms p50 against 100 ms.
- [ ] Idle memory is just above the VS Code reference measured on this machine.
- [ ] The benchmark ends orphaned WebView2 processes after 25 s, because WebView2 158 kept the fixture's debug-port browser alive. Check whether a later runtime fixes it.

## Design

- [x] Bring the default screen within the persistent control budget. See [measurements and remaining human checks](docs/design/QUIET-REVIEW.md).
- [ ] Colorblind diff mode in the redesign's palette.
- [ ] Layout below about 1040 px wide, and the remaining keyboard paths.

## Verify

- [ ] T3 Code: whether `t3code://` or the exe can open a folder; what `T3-Head-Moved-At` means; T3's local session state.
- [ ] Claude Desktop's default branch prefix, Cursor's local worktree folder, and whether Codex `/undo` still exists.
- [ ] Four places where a code inventory found the docs ahead of the code: Discard to the Recycle Bin, permanent worktree removal, the persistent `cat-file --batch` process and agent detection from commit trailers ([research 18 §10](docs/research/18-web-version.md#10-side-findings-in-this-repository)). Confirm each and correct the doc or the code.
- [ ] Which of the remaining Phase 0 spikes in [CONCERNS §6](docs/CONCERNS.md) are now covered by STATUS: the watcher storm test, streaming discovery and blob hashing under `core.autocrlf=true`.
- [ ] `git::commit::tests::late_index_sharing_reports_published_commit_and_preserves_index` (unchanged since before the AI routes) waits at most 15 s for a Git hook. It passes alone in 13 s, but takes 60 to 65 s and fails under the full parallel suite on a busy machine. Make its wait robust to load, or run it serially.
- [ ] The first Playwright test in a run times out on `page.goto` while Vite compiles cold; it passes on a warm server. Warm the dev server before the first test.

## macOS and Linux

- [ ] Port worktree removal to macOS and Linux. The Windows code proves each entry through NTFS handles; the Unix version needs the same proof with `openat`, `fstatat` and `unlinkat` and device and inode checks. Until then removal shows as not available there. Build-file compression stays Windows-only.
- [ ] Allow system-owned symlinks above a root folder. Discovery, clone and cleanup refuse any folder with a symlink among its parents, which also refuses macOS' `/tmp` and `/var` (links to `/private`) and every home folder on Fedora Silverblue (`/home` links to `/var/home`). A link owned by root in a folder only root can write can't be swapped, so it could be followed; Git records the resolved path, so the checks would compare against that.
- [ ] Sign and notarize the macOS app with a Developer ID, so Gatekeeper opens it without **Open Anyway**; sign the Windows installer.
- [ ] On a real Mac: the traffic lights at other display scales (CI's screenshot shows them level with the wordmark), the Keychain prompt on the first saved key, and Open in for T3 Code and Codex (their macOS paths are researched, not tried).
- [ ] On real Linux desktops (GNOME, KDE): the integrated title bar option, the terminal Open in picks, and whether programs started from the AppImage inherit its GTK variables.
- [ ] The native acceptance runs (`native.mjs`) attach to WebView2 and run on Windows only. Port them to WebKitGTK's WebDriver (`webkit2gtk-driver`) for Linux.

## Later (deferred by the owner)

- [ ] v1.1 and v1.2: branch creation, expanded cleanup, cross-repo file search, CLI and deep links, session awareness, pull requests from cloud agents.
- [ ] Remote repositories over SSH or T3 environments: deferred indefinitely ([research 11 §9](docs/research/11-remote-environments.md) says how to revive it).
