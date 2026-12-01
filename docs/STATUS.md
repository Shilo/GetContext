# Project status

## Challenge, simplicity review and Phase 0

- The working mockup is archived with its review and cleanup screens. Its successor is under review.
- Rust 1.100.1 MSVC, rustfmt and Clippy are installed for the current user. Visual Studio Community 2026 already has the C++ x64 toolchain and Windows SDK 10.0.26100.0. The Cargo bin directory is available at `%USERPROFILE%\.cargo\bin`.
- Independent work covers product and tool conventions, layout and control critique, prototype comparison, Windows shell metrics, Git read and watcher behavior, diff rendering, AI CLI behavior, cleanup safety, and reusable test fixtures.
- Delivery uses the defaults in [HANDOFF §9](../HANDOFF.md) and the [decision log](PROPOSAL.md#10-decision-log-v01--v02-from-the-challenge-review).

## Run and verify

Open [the working mockup](design/mockup.html) locally. [Spike instructions](spikes/README.md) cover the available measurements. The application launch, build and test commands will be recorded here with the scaffold.

## Pending evidence

The Windows resource budgets, diff viewer choice, Git watcher limits and cleanup strategy need measured results. The five-second review criterion needs evidence from a first-time user in addition to prototype inspection.
