# Windows Tauri 2 baseline

The sample is a single 800×600 window with static HTML and a readiness marker. Its release build uses locked dependencies, size optimization, LTO, and symbol stripping. It isolates the shell cost from Git, Svelte, SQLite, file watching, and diff rendering.

## Reproduce

Use an interactive Windows 11 desktop with PowerShell 7, Node and npm, Rust with the x64 MSVC toolchain, Visual Studio C++ build tools, a Windows SDK, and WebView2 Evergreen. The first build needs network access for dependencies and the NSIS toolchain.

```powershell
./docs/spikes/tauri/build.ps1
./docs/spikes/tauri/measure.ps1 -Executable '<release exe path>' -Installer '<NSIS exe path>' -OutputFile "$env:TEMP/tauri-baseline-results.json"
```

The build prints both artifact paths and byte counts. It copies the sample to a unique temporary directory. The benchmark creates its WebView2 profiles and readiness markers in a second temporary directory. Keep the visible sample window unobstructed while timing runs. Both directories can be removed after recording results.

## Method

- **Startup.** Measure wall time from before process creation until the runner observes a marker written via Tauri IPC after two animation frames. Poll for the marker every 5 ms. This measures a renderer-ready proxy and includes IPC, marker I/O, and polling delay.
- **Fresh profile and warm relaunch.** Run five pairs. Each pair starts with a new WebView2 data directory, closes the app, waits for that profile's WebView2 processes to exit, then relaunches with the same data directory. The Windows file cache and shared runtime pages may already be warm in either run. For a separate post-reboot observation, build before rebooting, then run the benchmark after sign-in with `-Pairs 1` and use the first startup value. Record what else started at login. [WebView2 process lifecycle](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/process-related-events)
- **Idle RAM.** At 10, 15, and 20 seconds after readiness on the last warm run, sum Windows' `WorkingSetPrivate` for the app and its WebView2 processes. Attribute WebView2 by transitive parent PID or by the disposable profile path in its command line. The report records each PID, parent PID, role, and memory reading. It also captures an opportunistic VS Code private working-set snapshot for comparison. [Microsoft memory performance counters](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information)
- **Packaging.** Count bytes of the release executable and the unsigned current-user x64 NSIS setup. WebView2 uses the Evergreen download-bootstrapper mode, so the setup can fetch the runtime on demand. The setup's size excludes that download. [Tauri Windows installer](https://v2.tauri.app/distribute/windows-installer/)

## Results

Measured 2026-11-30 on Windows 11 Home build 26200 with an Intel Core i7-13700K and 31.7 GiB of system RAM. The toolchain was Rust 1.100.1 (x64 MSVC), Visual Studio 2026 18.11, Windows SDK 10.0.26100.0, Node 25.0.0, Tauri 2.13.0 (CLI and crate), NSIS 3.13, and WebView2 158.0.4370.45.

| Metric | Result |
| --- | ---: |
| Idle private working set, app and six WebView2 processes | 69.88 MiB median, 69.87–69.92 MiB range |
| Startup with a fresh WebView2 profile, five runs | 737.6 ms median, 442.7–1,513.7 ms range |
| Warm relaunch with the same profile, five runs | 523.8 ms median, 396.7–571.8 ms range |
| Release executable | 3,234,816 bytes (3.08 MiB) |
| NSIS setup | 1,140,685 bytes (1.09 MiB) |

At 15 seconds the private working set consisted of 3.90 MiB for the Rust app, 24.69 MiB for the browser process, 19.17 MiB for GPU, 10.77 MiB for the renderer, 6.88 MiB for network, 2.79 MiB for storage, and 1.68 MiB for crash reporting. [Raw readings and artifact hashes](results.json)

The same-counter VS Code snapshot was 380.13 MiB across 14 processes. The sample used 18.4% of that snapshot, with about 25 MiB of headroom before the proposal's 25% relative target for this particular VS Code session. The comparison depends on the running VS Code workload. The sample leaves about 476 ms of the one-second warm start budget at its median. The full app still needs to account for loading its frontend and cached repo list.

The first trial showed that WebView2 processes can survive the host's normal exit for more than 15 seconds. The final harness waited up to 75 seconds, with observed drain times of 0.2–32.6 seconds. Windows had booted the previous evening, so the five fresh-profile launches leave post-reboot cold startup unmeasured. The NSIS setup was built and sized. Installation remains untested.
