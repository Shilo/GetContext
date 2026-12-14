# Web snapshot prototype

*2026-12-14. A throwaway prototype for [research 18 §12.3](../../research/18-web-version.md#123-the-route-that-gets-closest-git-is-the-helper). It tests one question: can the real interface show a real review in a browser when the user's own `git` does all the reading and the page only displays? **Yes, end to end.** It is not a product and nothing ships from here.*

## What it is

| File | What it does |
|---|---|
| `snap.sh` | Read-only script. Finds every repository and worktree under the parent folders it is given and writes one text snapshot: branch, commits since the base branch, and Git's own diffs for committed, uncommitted and untracked files. Runs through the shell inside Git, so it needs nothing but Git |
| `stub.sh` | Wraps a snapshot in a small local page that opens the review with the snapshot compressed into the link, after the `#` |
| `snapshot.ts` | Parses a snapshot into the in-memory repositories the [live demo's backend](../../WEBSITE.md#live-demo) already serves |
| `main.ts`, `index.html` | Take a snapshot from the link, a dropped or chosen file, or a paste, then start the real interface from `src/` |
| `vite.config.ts` | Builds it. A small plugin points four lines of `demo/backend.ts` at the snapshot, so no product file is edited |

`out/` holds snapshots and is ignored by Git, because a snapshot contains source code and author addresses from every scanned repository.

## Run it

```powershell
New-Item -ItemType Directory -Force docs/spikes/web-snapshot/out
```

```powershell
git -c "alias.snap=!sh docs/spikes/web-snapshot/snap.sh" snap C:/your/code > docs/spikes/web-snapshot/out/snapshot.txt
```

```powershell
node node_modules/vite/bin/vite.js --config docs/spikes/web-snapshot/vite.config.ts
```

Open `http://localhost:1422/` and drop `out/snapshot.txt` on the page. To test the link route, run `sh stub.sh ../index.html < out/snapshot.txt > out/open.html` in this folder and open `http://localhost:1422/out/open.html`.

## Results

Windows 11, Git for Windows 2.56, the app's built-in Chromium pane. Nothing else was tested.

| Check | Result |
|---|---|
| Script runs through a Git alias from PowerShell | Yes |
| This repository, 2 worktrees | 2.9 s; snapshot 215 to 239 kB; the link page is 87 to 96 kB |
| Link route: local page, snapshot in the link, decompressed in the page, link cleared | Works. Parsed in 62 ms |
| The real interface shows the real work | Yes: Recent work, the uncommitted files and their diffs, with no console errors |
| A worktree in `~/.t3`, which Chrome hides from pages | Shown and reviewable, labelled T3 Code |
| Review marks survive a new snapshot | Yes. A file marked reviewed was still reviewed after loading a fresh snapshot |
| A reviewed file that then changes comes back | Yes. After `TODO.md` was edited, a new snapshot showed it as changed since it was reviewed |
| Whole projects folder: 80 repositories, 166 worktrees, 76 of them in `~/.t3` or `~/.codex` | 99 s; 21.5 MB, 5.7 MB compressed; pasted into the page and parsed in 3.6 s; 1,243 files listed; the interface stayed usable |
| The same scan before size limits | 172 s and 130 MB. Unusable |

## What it showed

1. **The route works.** One command and one page gave a real review of every worktree, including the ones a page can never read itself.
2. **Whole files are the wrong thing to carry.** The prototype sends each changed file in full, because the demo backend builds its own diffs from file contents. On the whole folder nearly every diff hit the 400 kB cut. A real version should carry Git's own patches and serve them as they are, which also makes renames, binary files and line endings exactly Git's.
3. **Budgets are part of the design.** Without limits one scan was 130 MB. The prototype cuts each diff at 400 kB, skips lock files and files over 200 kB, reads 30 commits and 200 untracked files per worktree, and lists a worktree untouched for 14 days without its content. 53 worktrees fell under that last rule.
4. **The link carries one repository, not a whole machine.** Browsers accept 1 to 2 MB in a link. The whole-folder snapshot needs the file route.
5. **A full scan is slow.** 99 seconds is far from the desktop app's live list. A real version would scan recent work first, or one repository at a time from the agent.
6. **Reusing the demo backend was nearly free.** The interface needed no change. That is the seam described in [research 18 §1.2](../../research/18-web-version.md#12-the-seam-that-already-exists).

## What it does not do

- **The write buttons are the demo's.** Commit, push, pull request, AI drafts and cleanup act on the in-memory copy and change nothing on disk. A real version must hide them or turn them into commands to copy.
- **Marks use a content hash,** not the Git blob IDs the snapshot carries. Notes are not kept between snapshots.
- **Renames show as a delete and an add,** and a single commit's own view is approximate, because each commit carries its files as they are at HEAD.
- **Not tested:** a person dropping a real file, Firefox, Safari, a phone, macOS or Linux (the scripts use GNU `stat -c` and `base64 -w0`), Git LFS, and repositories with unusual file names.
- **No isolation.** The script uses the app's read-only flags but has no job object, so a configured clean filter can run while Git reads files.
