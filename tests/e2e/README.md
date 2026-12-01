# Native Windows acceptance smoke

Run from the project root after `npm ci`. The test needs an interactive Windows session, Git on PATH, and an installed WebView2 Runtime. Playwright attaches to the app's WebView2 over loopback CDP, so a Playwright Chromium download is unnecessary.

```powershell
# Build an unpackaged debug app and run the smoke.
node tests/e2e/native.mjs

# Reuse an unpackaged debug build from this version of the app.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\intuitive-git-client.exe

# Also switch to the external T3 checkout in the UI and drive the review tabs.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\intuitive-git-client.exe --ui

# Check discovery, one checkout's status and cleanup inventory against a real root.
node tests/e2e/native.mjs --exe .\src-tauri\target\debug\intuitive-git-client.exe --read-only-root C:\Programming_Files

# Run the 31-minute concurrent-edit and memory soak on generated repos.
node tests/e2e/soak.mjs --exe .\src-tauri\target\debug\intuitive-git-client.exe
```

The build mode needs the Windows Rust/MSVC toolchain and `cargo` on PATH. Both modes require the debug executable to honor `IGC_TEST_APP_DATA`. Before invoking any commands, the test requires both the fresh SQLite database and the isolated WebView2 profile under the test's `igc-native-*` temp directory. [WebView2 environment overrides](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2environment.createasync?view=webview2-dotnet-1.0.3405.78)

The IPC smoke adds the two generated Git fixture roots and checks the exact streamed and saved repository sets, including the initialized submodule. It compares the studio checkout paths against Git's fixture registrations and checks the Claude, Codex and T3 labels, detached branch, lock and unavailable state. It reads ahead/behind and staged/unstaged status, decodes binary patch responses, reads detached history, and checks a Unicode tree entry and committed binary bytes. It writes one untracked file to a generated external T3 checkout and requires a targeted watcher event followed by updated status.

The test reports counts and watcher latency. The desktop process, generated fixture and WebView2 profile are cleaned up after the run. The fixture scripts also work independently. [Fixture commands](../fixtures/README.md)

The `--read-only-root` mode switches off the fixture write scenarios and uses isolated app state. It prints aggregate counts without repository names. Its cleanup scan includes registered worktrees and the generated tool home.
