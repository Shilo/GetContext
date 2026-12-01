# Project status

## Challenge, Phase 0 and scaffold

- The [handoff prototype](design/archive/2026-11-30-v0.2-cleanup-baseline/README.md) is archived. The [online research and two-round design debate](design/SIMPLICITY.md) settled on one combined checkout picker, a collapsed rail, visible Open in, and a unified diff. Three [comparison layouts](design/simplicity/README.md) are available. The working prototype refresh is underway.
- Rust 1.100.1 MSVC, rustfmt and Clippy are installed for the current user. Visual Studio Community 2026 already has the C++ x64 toolchain and Windows SDK 10.0.26100.0. The Cargo bin directory is available at `%USERPROFILE%\.cargo\bin`.
- Tauri 2.13 is selected. Its blank Windows shell used 69.88 MiB idle private working set, reached readiness in 524 ms median on warm launches, and produced a 1.09 MiB unsigned installer. Pierre is the diff integration candidate. [Spike results](spikes/README.md)
- The Rust core has versioned SQLite state and streaming filesystem discovery. The Windows fixture verifier passed with 20 checkouts and 13 worktree scenarios. Git metadata, file watchers, the native shell and the review UI are being integrated in separate slices. [Fixture instructions](../tests/fixtures/README.md)
- Delivery uses the defaults in [HANDOFF §9](../HANDOFF.md) and the [decision log](PROPOSAL.md#10-decision-log-v01--v02-from-the-challenge-review).

## Run and verify

Open [the working mockup](design/mockup.html) or the comparison layouts locally. Run `cargo test --locked --manifest-path crates/igc-core/Cargo.toml` for the core. Product launch and package commands will be recorded with the running scaffold.

## Pending evidence

- A participant five-second and pointer-browsing test is pending. Automated and expert walkthroughs cover implementation and design behavior.
- Production WebView2 highlighting, mixed-side clipboard selection, native watcher storm recovery, installed app resource budgets and post-reboot cold startup remain unverified.
- Before shipping direct folder hand-off, verify the installed Windows tool actually reaches the chosen checkout. T3 Nightly has a matching activation service, and no compatible CLI was found on PATH.
- Cleanup removal needs a Windows mutation boundary that survives path replacement and proves data is recoverable. Whole worktree removal also needs isolated agent lifecycle checks. Claude and Codex generated synthetic commit messages, with tool isolation still to verify before transmitting real diffs.
