# To do next, and open concerns

Updated 2026-12-25. [STATUS](docs/STATUS.md) records verification, [CONCERNS](docs/CONCERNS.md) explains each concern and [MODULAR-AI](docs/spikes/ai-commit/MODULAR-AI.md) covers the AI routes. Tick items here when they're done, and add new ones here first.

## Needs the owner

- [ ] **Your OpenCode sessions.** About 100 of your OpenCode sessions were hidden during testing on 2026-12-11, before the "delete only the IDs I created" rule. A copy taken beforehand is at `C:\Users\shilo\opencode-recovery-2026-12-11`. Decide whether to restore them.
- [ ] **Verify the keyed AI routes.** Save an Anthropic key and an OpenAI key in Settings › AI and run one draft on each: Claude Code with a key, Codex with a key, and the OpenAI API. Only invalid keys have been tested so far.
- [ ] **OpenCode in the app ignores your global OpenCode settings**, apart from what they turn off. Since 2026-12-11 the app runs OpenCode with its own empty config folder, so your plugins (the GitKraken hook), agents, MCP servers, instructions and custom providers don't load. Your provider denies and disabled models are still honoured. A provider connected only through an environment variable or a custom provider entry won't work in the app until you connect it with `opencode auth login`. Say if you'd rather have it work differently.
- [ ] Decide whether a pull request gets a one-line preview before it is published ([CONCERNS §2b](docs/CONCERNS.md)).
- [x] Light-mode word-diff contrast: the changed words are now the loudest marks in both themes. [Measurements](docs/design/READABLE-REVIEW.md#what-was-built)
- [x] **Publish the first release.** [GetContext 0.1.0](https://github.com/Shilo/GetContext/releases/tag/v0.1.0), December 22, 2026. [RELEASING](docs/RELEASING.md) describes the next one.

## AI routes: follow-ups and residual risks

- [x] Stop a CLI mid-answer, one live draft per CLI and one live review per reviewer. [Results](docs/STATUS.md#safety-signing-and-live-tests-later-the-same-day)
- [x] Run the native pull request walk (`tests/e2e/native.mjs --ui`). [Results](docs/STATUS.md#safety-signing-and-live-tests-later-the-same-day)
- [ ] **A Team or Enterprise sign-in** of Claude Code is accepted by its documented plan name, but hasn't been seen live.

Later:

- [ ] **Junctions and symlinks inside a checkout** pass the text-only path checks. The tools refuse paths outside the folder. Resolve links in the app's own check too.
- [ ] **Codex review** isn't offered: Codex's read-only sandbox blocks reads inside the checkout on Windows.

Accepted limits (not to do) are in the [decision record](docs/spikes/ai-commit/MODULAR-AI.md#accepted-limits).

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
- [x] Branches, discard, set aside, merging, conflicts, revert, publishing and repository setup. [Decision](docs/PROPOSAL.md#everyday-git-2026-12-22)
- [x] Leave the Shiki grammars and theme under the GPL out of the app and the demo. [Details](docs/STATUS.md#release-gates)
- [x] Everyday Git on real services and tools: publishing, a pull request, GPG and SSH signing, Husky and lint-staged. [Results](docs/STATUS.md#safety-signing-and-live-tests-later-the-same-day)
- [ ] Open a real pull request from an organization fork, and sign in through Git Credential Manager's own window.
- [ ] Give merge and revert a Stop while a signing prompt waits.
- [x] Third-party notices: the [release workflow](docs/RELEASING.md) stops when they are out of date.
- [ ] Installed copies cannot update themselves or say that a new version exists. Decide on an updater ([PROPOSAL](docs/PROPOSAL.md) names tauri-plugin-updater).
- [ ] Code signing (Azure Artifact Signing price and eligibility are unconfirmed).
- [x] Installer identity: the publisher is always "Shilo" and the identifier is `dev.shilogic.getcontext`: the domain `shilogic.dev` reversed, then the app name. The owner chose `dev.shilogic` as the prefix for all their apps. It names the app-data folder, so a change after the first release needs a tested move of that folder.
- [ ] Register `shilogic.dev`, because the identifier claims it. The owner does this later and released without it.
- [x] Native pass for startup and shell. [Results](docs/STATUS.md#safety-signing-and-live-tests-later-the-same-day)
- [ ] Startup on a real second monitor and a network share on another PC.

## Website

- [ ] Rerun `npm run site:shots` after a visible UI change, so the [page](docs/WEBSITE.md) shows what people will install.
- [ ] Remove the SmartScreen note from the page once the installer is code signed.
- [x] After the first release, update the page's own HTML, which described the time before it.
- [ ] Open the live demo in Firefox and Safari. It has been run in Edge only.
- [ ] Have a native speaker read each of the page's nine translations. They were written and cross-checked by AI. [Languages](docs/WEBSITE.md#languages) says how to change them.
- [ ] Have a native speaker read each of the app's nine translations (`src/locales`). They were written by AI in one pass; [TRANSLATING](src/locales/TRANSLATING.md) has the terms.
- [ ] Errors and other text from the Rust core reach the screen in English in every language. Localizing them needs codes and variables from the core instead of finished sentences.
- [ ] The website's link previews and search results are English only. Separate pages per language would fix that at the cost of ten copies of the page.
- [ ] The live demo cannot follow a theme change without restarting, because the app reads its theme once at startup.
- [ ] The demo's first screen fetches about 930 kB compressed. It loads only after a click, but the diff viewer is the bulk of it.
- [ ] A web version of the whole app is not viable ([research 18](docs/research/18-web-version.md)). After the first release, decide whether to test demand for reviewing your own work in the browser with a vote link, before writing any code ([§8](docs/research/18-web-version.md#8-recommendation)). If it is built, use the snapshot route, where the user's own `git` writes one file and the page only displays it ([§12.3](docs/research/18-web-version.md#123-the-route-that-gets-closest-git-is-the-helper)). A [throwaway prototype](docs/spikes/web-snapshot/README.md) showed the route works end to end and what a real version must change.

## Performance budgets

- [ ] Measure restored-checkout startup and reduce the cost of a visible diff. The [WebView2 resource snapshots](docs/STATUS.md#workflow-audit-december-12-2026) measured 107,733 bytes on welcome and 916,899 bytes after opening code, gzip-equivalent. The latter exceeds 150 kB.
- [ ] Hot checkout status misses its 100 ms: 134 ms p50, and 115 ms on `main` before everyday Git. Find what everyday Git added, there and to the warm start (402 ms against 331 ms).
- [ ] Scrolling 30 open files very fast gives 56 to 58 fps, against 59 to 60 in 0.1.1. Find the few late frames the [readable review](docs/STATUS.md) added.
- [ ] Idle memory: 102 MiB against the 95 MiB reference. `main` before everyday Git was at 96 MiB.
- [ ] The benchmark ends orphaned WebView2 processes after 25 s, because WebView2 158 kept the fixture's debug-port browser alive. Check whether a later runtime fixes it.

## Design

- [x] A way to empty To review: [Review all](docs/PROPOSAL.md#review-all-2026-12-25), per folder or for the whole list, with Undo.
- [ ] Watch whether people find the checkbox on a folder's row, which shows only under the pointer, and whether they expect "Reviewed all" to change their files.
- [ ] Small things from the December 22 review: long commit subjects are cut in History at 900 px, and search words in the command palette are English in every language.
- [x] Bring the default screen within the persistent control budget. See [measurements and remaining human checks](docs/design/QUIET-REVIEW.md).
- [x] Colorblind diff mode in the redesign's palette, held to the same contrast by a test.
- [ ] **Test the [readable review](docs/design/READABLE-REVIEW.md) with people.** Show the middle of a new file and ask what changed: every other tool tints it green. Ask what "changed again" means. See whether they notice work in other folders with a long file list open. Include colorblind people: the colors were checked by simulation only.
- [ ] Layout below about 1040 px wide, and the remaining keyboard paths.
- [ ] A row such as "12 unchanged lines" loses the keyboard focus when the diff is drawn again, which happens once in the first moment, when the syntax colors arrive. Give the focus to the row that replaces it.

## Verify

- [ ] T3 Code: whether `t3code://` or the exe can open a folder; what `T3-Head-Moved-At` means; T3's local session state.
- [ ] Claude Desktop's default branch prefix, Cursor's local worktree folder, and whether Codex `/undo` still exists.
- [x] Four places where a code inventory found the docs ahead of the code. Discard to the Recycle Bin and permanent worktree removal are built. The persistent `cat-file --batch` process and agent detection from commit trailers are not, and the docs now say so.
- [ ] Which of the remaining Phase 0 spikes in [CONCERNS §6](docs/CONCERNS.md) are now covered by STATUS: the watcher storm test, streaming discovery and blob hashing under `core.autocrlf=true`.
- [x] `git::commit::tests::late_index_sharing_reports_published_commit_and_preserves_index` waits for the hook as long as the commit runs, so a busy machine no longer fails it.

## Later (deferred by the owner)

- [ ] v1.1 and v1.2: expanded cleanup, cross-repo file search, CLI and deep links, session awareness, pull requests from cloud agents.
- [ ] macOS and Linux. [Pull request 1](https://github.com/Shilo/GetContext/pull/1) has a start; it predates everyday Git and needs a rebase.
- [ ] Remote repositories over SSH or T3 environments: deferred indefinitely ([research 11 §9](docs/research/11-remote-environments.md) says how to revive it).
