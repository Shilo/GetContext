# Native Windows acceptance smoke

Run from the project root after `npm ci`. The test needs an interactive Windows session, Git on PATH, and an installed WebView2 Runtime. Playwright attaches to the app's WebView2 over loopback CDP, so a Playwright Chromium download is unnecessary.

The app runs on a desktop of its own that nobody sees, so the test never takes the focus from the person at the computer. `--visible` puts it on the normal desktop, to watch it. `--ui` and `--live-handoff` open the app on the normal desktop, because they check real windows. To run `--ui` without a window on your screen, run the whole test on its own desktop, where its window checks find the app too:

```powershell
./tests/e2e/hidden-desktop.ps1 -Program $env:ComSpec -Folder $PWD -Arguments '/c node tests/e2e/native.mjs --exe <exe> --ui > ui.log 2>&1'
```

`--ui` copies a note to the clipboard and puts back the text that was there, but not an image or files. Set `GETCONTEXT_TEST_FAILURE_SHOT` to a PNG path to get a picture of the page when a check fails.

The app protects folders of agent tools from cleanup. For `--cleanup`, keep TEMP out of any folder named like one, such as `claude` or `.codex`, or it refuses to remove the fixture and the check fails.

For the larger review fixture, set `GETCONTEXT_REVIEW_FLEET=1` for the `--review` process only. Use the same dedicated temporary root and isolated profile as below. It adds four local repositories with nine linked worktrees each. Branch names simulate three coding tools. It times eight first visits from Enter to the second animation frame after the expected viewer leaves its waiting state, then simulates eight file saves. Check the active diff stays in place until refresh. No provider, network or user project is required. See the [protocol and limitations](../../docs/design/WORKTREE-READER.md).

The focused `--review` mode uses two generated repositories, a detached linked checkout, a local Git identity and a fresh app database and WebView2 profile. It checks the first screen's embedded assets, finds all three folders with edits, selects the working version of a partially staged file and confirms one local commit. It checks HEAD, the excluded file, History and Files. The initial commits predate the first-run baseline. A note saved through IPC in the generated-only folder must reappear under Notes to share after reload. Remove it through the UI and verify that the shortcut disappears. Last it marks one folder reviewed and then all of them, checks that Git's status and HEAD stayed the same, that a later edit brings its folder back, and that Undo returns the rest. It uses no remote or agent. Use a dedicated temporary root for TMP and TEMP. Fixture cleanup checks generated files, stashes and unique commits and removes the linked checkout through Git.

The focused `--everyday` mode covers everyday Git on one generated repository with a local bare remote: create a branch, ignore, discard and Undo, set aside and restore, undo the last commit, merge into the base, a predicted conflict that is aborted and then finished, revert, delete a branch and Undo, and push. It checks every step with Git itself and ends with `git fsck`. Discard leaves its copy of one small generated file in the Recycle Bin.

The focused `--cleanup` mode uses an isolated app profile, a generated main repository, two linked checkouts, a second repository with a split index, an unmatched agent folder and a synthetic Codex ownership record. It starts from the workspace Cleanup shortcut, then checks history through Settings after reload. It exercises the actual local cleanup commands, including the worktree review shortcut, cancellation, a late ignored file, a new note during confirmation, stable shared-index timestamps, mixed branch and worktree removal and restoring a recorded name after reload. Set both TEMP and TMP to a private, empty test folder on local NTFS. No network, user repository, installed agent session or external handoff is needed.

```powershell
# Run just the disposable cleanup scenario.
node tests/e2e/native.mjs --cleanup

# Run only everyday Git: branches, discard, set aside, merging, undo and revert.
node tests/e2e/native.mjs --everyday

# Run only the isolated parallel review and selected commit scenario.
node tests/e2e/native.mjs --review

# Build an unpackaged debug app and run the smoke.
node tests/e2e/native.mjs

# Reuse an unpackaged debug build from this version of the app.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\getcontext.exe

# Also switch to the external T3 checkout in the UI and drive the review tabs.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\getcontext.exe --ui

# Check discovery, one checkout's status and cleanup inventory against a real root.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\getcontext.exe --read-only-root C:\Programming_Files

# Run the 31-minute concurrent-edit and memory soak on generated repos.
node tests/e2e/soak.mjs --exe .\src-tauri\target\debug\getcontext.exe
```

The build mode needs the Windows Rust/MSVC toolchain and `cargo` on PATH. Both modes require the debug executable to honor `GETCONTEXT_TEST_APP_DATA`. Before invoking any commands, the test requires both the fresh SQLite database and the isolated WebView2 profile under the test's `getcontext-native-*` temp directory. [WebView2 environment overrides](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2environment.createasync?view=webview2-dotnet-1.0.3405.78)

The IPC smoke adds the two generated Git fixture roots and checks the exact streamed and saved repository sets, including the initialized submodule. It compares the studio checkout paths against Git's fixture registrations and checks the Claude, Codex and T3 labels, detached branch, lock and unavailable state. It reads ahead/behind and staged/unstaged status, decodes binary patch responses, reads detached history, and checks a Unicode tree entry and committed binary bytes. It writes one untracked file to a generated external T3 checkout and requires a targeted watcher event followed by updated status. The `--ui` run clones the fixture remote into two same-named checkouts, inside and outside the watched folders, and verifies persistence and exact selection after reload.

The test reports counts and watcher latency. The desktop process, generated fixture and WebView2 profile are cleaned up after the run. The fixture scripts also work independently. [Fixture commands](../fixtures/README.md)

The `--read-only-root` mode switches off the fixture write scenarios and uses isolated app state. It prints aggregate counts without repository names. Its cleanup scan includes registered worktrees and the generated tool home.

- `--live-repo owner/getcontext-native-verification-ID` requires approval, a private fixture repository with an initialized default branch, an existing Claude Code subscription login, and a signed-in GitHub CLI. The app reviews the generated defect, commits it with Claude's message, publishes the branch and opens one pull request. Local fixture data is removed after the run. The private repository and pull request remain for inspection.
- `--live-handoff` requires approval and the installed T3 Code and Codex desktop apps. It creates and copies one synthetic note for each, then invokes the native hand-off. The receiving tools may retain a project or open an unsent draft.

## AI routes in the native app

For an authorized run with only the two installed subscriptions, use `node tests/e2e/native-ai.mjs --subscriptions-only --exe <debug.exe>` in the dedicated temporary environment. The app submits synthetic checkout changes and branch context to the configured Claude Code and Codex subscription routes. Claude also reviews the synthetic checkout. Both routes can consume plan usage. The remote is local. No PR is published. This mode skips key writes, invalid-key checks, OpenCode and model-error checks. The mismatched-route refusal is local. Cleanup checks the fixture for links, unexpected Git state, worktrees and unrecognized edits before removal.

The broader suite below exercises keyed routes as well.

```powershell
node tests/e2e/native-ai.mjs --exe .\src-tauri\target\debug\getcontext.exe
# Fewer routes: --routes claude-subscription,api:deepseek:deepseek-flash --reviewers claude-subscription
```

This test sends disposable fixture text to real services, and needs approval for that. It uses a temporary repository and app state. It drives these checks:

- a commit draft and a pull request draft for each route;
- a request naming a route other than the chosen one;
- Stop;
- a checkout change while drafting;
- an invalid DeepSeek key;
- an unknown model;
- a review whose bug is only visible against an unchanged file.

It needs signed-in Claude Code, Codex and OpenCode. It also needs `DEEPSEEK_API_KEY`, which it saves to Windows Credential Manager for the run and removes afterwards, unless a key was already saved. Malformed answers are covered by the adapters' unit tests, because real services can't be made to send them.

## Full-app performance budgets on Windows

Use the same interactive Windows session and `npm ci` prerequisites as the native acceptance smoke. Build the NSIS distribution normally. Build the benchmark executable separately with the `fixture-profile` Cargo feature, which enables the same temp-only state guard as the debug app. Keep the two build outputs separate.

```powershell
npm run tauri build -- --bundles nsis
$installer = (Get-ChildItem .\src-tauri\target\release\bundle\nsis\*-setup.exe | Select-Object -First 1).FullName
$previousTarget = $env:CARGO_TARGET_DIR
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'getcontext-benchmark-target'
try {
    npm run tauri build -- --no-bundle --features fixture-profile
    node tests/e2e/performance.mjs --exe (Join-Path $env:CARGO_TARGET_DIR 'release/getcontext.exe') --installer $installer
} finally {
    $env:CARGO_TARGET_DIR = $previousTarget
}
```

To measure without a window on your screen, run the whole benchmark on its own desktop. Its programs start there too:

```powershell
./tests/e2e/hidden-desktop.ps1 -Program $env:ComSpec -Folder $PWD -Arguments '/c node tests/e2e/performance.mjs --exe <exe> > results.json 2> errors.log'
```

The benchmark writes JSON to stdout with artifact SHA-256s, host information, individual samples and budget verdicts. It exits nonzero on a failed measured budget. Use `--diagnostic` for a debug executable or an exploratory run, and `--runs 1` for a quick smoke. Missing installer input leaves its verdict null. The benchmark reads the installer as a file only.

Add `--scroll` to measure the continuous Review on 30 generated fixture files. The report includes the number of files visited, scroll distance, FPS and the 95th percentile frame time. The older single-diff FPS result used a different workload.

| Measurement | Workload and threshold |
| --- | --- |
| Installer | File bytes, at most 10,000,000. |
| Initial frontend | Sum of individually gzipped HTML and same-origin resources observed by the WebView on the empty first-run screen, at most 150,000 bytes. The report also gives the initial JS subtotal. |
| Warm launch | Median of five process launches to the cached checkout picker. Each relaunch uses the populated fixture database and the same WebView2 profile after the prior browser processes exit. The wall clock includes loopback CDP attachment and observation. At most 1,000 ms. |
| Hot status refresh | Eleven production `checkout_status` IPC round trips on the dirty fixture diff corpus after one priming call, at most 100 ms p50. Watcher debounce and diff rendering are outside this timing. |
| Idle memory | Median of three samples targeted at 10, 15 and 20 seconds after the final cached startup. Counts the app and its WebView2 children using Windows private working set, at most blank-shell median plus 60 MiB and at most 25% of the VS Code reference. Total working set is reported for context and can count shared pages in multiple processes. |

The harness also records time to the first-run screen with a new profile and discovery time for each fixture root. The fixture includes a deliberately broken gitfile, so discovery can report an incomplete root even with all expected repos cached. For an observed post-reboot startup, make the artifacts before reboot and run the harness after sign-in. Its first launch still includes filesystem work from boot and fixture generation. Use `--scroll` to capture frame cadence while scrolling the fixture's 50,000-line-per-side diff in the real WebView. Scroll cadence depends on the display and is reported without a separate pass threshold.

The default memory reference is the Windows baseline checked into the repo. For a different machine or VS Code workload, pass `--baseline <results.json>` from a new blank-shell measurement in that environment with VS Code running under a comparable workload. [Blank-shell measurement](../../docs/spikes/tauri/README.md)

## Install and launch the distribution package

```powershell
./tests/e2e/install.ps1 -Installer $installer
# To exercise install and uninstall while preserving an existing app profile
./tests/e2e/install.ps1 -Installer $installer -InstallOnly
```

Use the actual distribution installer and preinstalled WebView2 Runtime. The test checks both registry views for this product in HKCU and HKLM and refuses to install over an existing registration or installer location. The installer uses `/S /NS /D=<fresh temp destination>`. Its flags suppress installer UI and shortcut creation while NSIS still creates a per-user uninstall entry and stores its install location under the publisher key. The script verifies the registered location, installed executable and uninstall cleanup. [Tauri NSIS installer template](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)

Full smoke requires a clean Windows profile for this product. It launches the installed executable, waits for a native window, fresh SQLite state and the WebView2 profile, then uninstalls with app-data removal while the app is still open. No file, folder or registration may remain. Install-only mode leaves app data alone and separately clears the installer location created by that run. The report identifies both installer and installed binary by SHA-256.
