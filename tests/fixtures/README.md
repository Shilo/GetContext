# Windows Git acceptance fixtures

Run from the project root with Node.js 22+ and Git 2.37+. Git uses local file transport throughout. The fixture Git commands isolate identity, hooks, system and global configuration, and templates. Each run creates a new direct child of the OS temp directory. Existing worlds are safe to keep for comparison, and generating again restores the same starting scenarios in a new location.

```powershell
$fixture = node tests/fixtures/generate.mjs
node tests/fixtures/verify.mjs $fixture
$world = Get-Content -LiteralPath $fixture -Raw | ConvertFrom-Json
$world.roots
$world.fakeHome
```

Configure the product under test with the two discovery roots and point agent-layout discovery at the fake home. The top-level discovery expectation has 20 working checkouts. Two additional embedded repos exercise stop-at-repo discovery and ignored paths. The initialized submodule and linked worktrees have Git files, and the broken Git file, bare repo and directory junction exercise separate discovery cases.

## Manifest v1

The generator prints only the absolute path to `manifest.json` on success. The verifier checks the baseline before any scenario changes it. Paths are absolute native paths except for the relative file and directory names noted below. Commit dates and file payloads at generation time are fixed. Filesystem timestamps other than deliberately aged checkout directories are set by the OS.

| Key | Shape and use |
| --- | --- |
| `schemaVersion` | Integer, currently `1`. |
| `world`, `roots`, `fakeHome` | Temporary world path, array of discovery root paths, and simulated agent home path. |
| `repos` | Map from stable checkout ID to path. Includes the two nested repos. |
| `discovery` | Paths `bare`, `brokenGitfile`, `link`, `nestedVisible`, `nestedIgnored`, and `submodule`. `linkType` is `junction` on Windows and `dir` for a directory symlink elsewhere. `expectedTopLevel` lists the normal working checkouts a first-pass scan should find. |
| `sync` | Paths `remote`, `publisher`, `ahead`, `behind`, `diverged`, and `gone`, plus numeric `rejectedExit`. The publisher is up to date. The three main-branch clones are ahead, behind and diverged respectively. The `gone` clone's upstream has been deleted and pruned. |
| `worktrees` | Map from stable scenario ID to `{path, tool, branch, state}`. Detached worktrees use a null branch. Includes an orphan folder and a stale registration with a missing folder. |
| `cleanup` | `baseRef`, `ancestryHead` and `squashHead` for reachability checks. `rebuildableDirs` is relative to the rebuildable worktree and `rebuildableBytes` is the generated payload byte count. `ignoredSecret`, `openFile`, `junction` and `preciousFile` are absolute paths. Compare the junction target's sentinel to `preciousText`. |
| `content` | Checkout `path`, baseline commit `base`, integer `largeLinesPerSide`, relative file `paths` keyed by content type, and the normalized working-copy `crlfBlob` hash for the Unicode path. |
| `activity` | `path` for watcher and writer tests, `review: {path, file, blob}` with relative `file`, and `rebaseConflict` and `rebaseClean` entries with `{path, before, upstream}`. |

The sync setup performs a real push, fast-forward pull and rejected non-fast-forward push. For product-side tests, push from `ahead` and pull into `behind` independently on fresh fixtures, since pushing moves the shared remote. The junction target is outside both discovery roots and all checkouts. Its contents are still inside the fixture world. Ownership errors require a separate Windows ownership setup and are not in this fixture.

## Simulate agent activity

```powershell
node tests/fixtures/simulate.mjs $fixture storm 400 10
node tests/fixtures/simulate.mjs $fixture commit-loop 30 250
node tests/fixtures/simulate.mjs $fixture index-lock 7000
node tests/fixtures/simulate.mjs $fixture open-file 10000
node tests/fixtures/simulate.mjs $fixture commit-reviewed
node tests/fixtures/simulate.mjs $fixture amend
node tests/fixtures/simulate.mjs $fixture rebase-clean
node tests/fixtures/simulate.mjs $fixture rebase-conflict
```

- Run `storm` and `commit-loop` in separate processes while the app watches `activity.path`. The first argument is the number of dependency files or commits. The second is the pause in milliseconds between groups of ten files or individual commits. The storm also writes visible untracked files.
- `index-lock` and `open-file` hold their resource for the given milliseconds. Wait for their JSON `ready` line before testing Git write contention or a Windows sharing violation. Let the lock simulator exit normally so it releases its own lock.
- Open the review file in the app before running `commit-reviewed`, then use `amend` to reword that commit while retaining the reviewed blob. `rebase-clean` rewrites a separate commit while retaining its reviewed blob.
- `rebase-conflict` exits after emitting `ready` and deliberately leaves the repository in a conflicted rebase. Its JSON event includes the abort command as an argument array.
- Simulators emit newline-delimited JSON containing `event` and `scenario`. Successful finite runs emit `complete`, except for the deliberate conflicted rebase. The commit loop also emits `commit` events with the new head.

After stopping the app and all simulators, dispose of the temporary world with its manifest path.

```powershell
node tests/fixtures/dispose.mjs $fixture
```
