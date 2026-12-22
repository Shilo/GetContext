# Releasing

A release is started by hand on GitHub and builds the Windows installer from `main`. Nothing is released by a push.

1. **Raise the version** in `package.json` (with its lock file), `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` (with its lock file). Use a new version for every release: a published one is never replaced.
   ```powershell
   npm version 0.2.0 --no-git-tag-version
   # Then set the same version in the two src-tauri files and run:
   cargo update --offline --package getcontext --manifest-path src-tauri/Cargo.toml
   ```
2. **Write the notes** for users in `docs/releases/<version>.md`. They become the text of the release.
3. **Update what the release checks:** `npm run notices` after a dependency change, and the languages until `npm run check:locales:release` passes.
4. **Push to `main`.**
5. **Start it:** GitHub › Actions › [Release](https://github.com/Shilo/GetContext/actions/workflows/release.yml) › Run workflow, or `gh workflow run release.yml`. Tick **draft** (`-f draft=true`) to try the installer before anyone else can see it, then publish the draft on GitHub.

The [workflow](../.github/workflows/release.yml) stops before publishing if the versions differ, the notes are missing, the version was already released, a test fails, the license notices are out of date, or the installer does not install, start and uninstall. It then creates the tag, the release, and `SHA256SUMS.txt`. The [website](WEBSITE.md#downloads) offers the new installer by itself.

Installed copies do not update themselves, and the installer is not code signed.

To take a bad version back, turn its release into a draft on GitHub, so the website offers the one before it. Then release a higher version with the fix.
