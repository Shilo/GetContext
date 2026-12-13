# Local branch cleanup on Windows

Tested on 2026-12-12 with Git 2.56.0.windows.4 and synthetic repositories only. Branch cleanup is for tidiness. It leaves the working tree, index, remotes and Git settings alone.

## Pre-implementation spike

The fixture started with two empty commits on `main`, a branch `topic` at the first commit and a linked detached worktree at the second. All Git calls used the guarded local options, no protocols, no lazy fetching, and test-only identities. No real checkout was changed.

- [Git branch](https://git-scm.com/docs/git-branch) documents that `-d` tests an upstream or HEAD. Neither necessarily represents the chosen primary branch. The spike used [Git update-ref](https://git-scm.com/docs/git-update-ref) with explicit old OIDs, `--no-deref` and a transaction instead.
- A wrong expected tip failed at prepare with exit 128. The branch and log survived. With both correct OIDs the verify and delete succeeded together and **the branch reflog disappeared**. A create-only restore wrote a new log. Repeating create with a different OID failed with exit 128 and left the first result alone.
- Trying to verify both HEAD and its branch in the same transaction produced a duplicate update error. Git refused `worktrees/linked/HEAD` as an update-ref target. A no-dereference verify of a symbolic alias at the same OID still succeeded. These results require an independent checkout and direct-ref check. The later prepared-transaction probe observed locks on the topic, primary, HEAD and packed-refs. EOF released them and kept the branch.
- [Git config](https://git-scm.com/docs/git-config) includes named hooks. With only `core.hooksPath=/dev/null`, `git hook list reference-transaction` still showed a configured hook. Adding `hook.reference-transaction.enabled=false` disabled that event. Cleanup uses both per-command options and the Windows single-process job.

## What qualifies

[Worktree porcelain](https://git-scm.com/docs/git-worktree) and the on-disk registrations must agree. All checkouts must be available, unlocked and free of in-progress operation markers. Checked-out names, protected names including `archive/*` and `release/*`, symbolic refs, ambiguous names, branch settings, tracking relationships and unsupported ref layouts stay put. Only a restricted ASCII branch spelling is accepted for mutation. Inventory keeps protected rows visible.

Exactly one direct local `main`, `master` or `trunk` must exist. A conflicting visible remote HEAD disqualifies it. This is a local convention, with no network check of defaults, pull requests or agent sessions. [Git for-each-ref](https://git-scm.com/docs/git-for-each-ref) checks ancestry against the full primary OID. Replacement objects and the commit graph are disabled. Shallow boundaries and grafts block cleanup. Squash equivalence alone never qualifies.

The quiet period is 24 hours, measured from the latest recorded committer date, branch log event or checkout to or from the branch in any registered [HEAD reflog](https://git-scm.com/docs/git-reflog). An old commit with a newly created branch stays. Missing, malformed or oversized logs (over 4 MiB each) block proof. Expired entries, backdated Git timestamps and activity outside Git are not observable. Every recorded earlier tip must also be reachable from the primary branch. [Git rev-list](https://git-scm.com/docs/git-rev-list) checks earlier tips outside the merged tip set. This protects discarded commits after a reset or amend.

## Mutation and recovery boundary

Both operations acquire the app's common-directory write guard and check the common directory's filesystem identity. On Windows they hold the directory, config and existing HEAD files open and recheck registrations. Removal recomputes the approved item, including the original base OID and registration and reflog fingerprints. A prepared Git transaction verifies the primary and compares the topic OID or requires its absence. While locks are held, cleanup rechecks activity, operation markers, loose ref contents and the reflog. A rejected check closes stdin before commit. Git releases its own locks.

Restore takes the saved native item after deserialization. It requires the same checkout and repository, an unused name, no orphan log or conflicting settings, and the saved full commit still on the same primary branch. That branch may have advanced. Restore recreates the branch name at the saved tip. **It cannot restore old reflog messages.** No hidden refs, bundles, config edits, checks against a server, or forced operations are involved.

The transaction protects the two refs. Git has no transaction spanning all future worktree registrations, filesystem changes and external configuration. Checks assume a trusted local repository and cooperative Git writers. A new registration or external change after the final check remains possible. The Windows handle protections do not extend to other platforms. If Git cannot acknowledge the commit, rescan before trying another action.

## Verification

Run in a private disposable TEMP and TMP directory with at most four test threads.

```powershell
cargo test --locked --manifest-path crates/getcontext-core/Cargo.toml --lib git::cleanup_branches -- --test-threads=4
cargo clippy --locked --manifest-path crates/getcontext-core/Cargo.toml --lib --tests
```

Twenty-one focused tests passed. They cover serialization and restore collisions, moved base and tip, same-tip log changes, discarded commits, recent creation and checkout, protected names, configured branches and dependencies, conflicting defaults, linked checkouts and operations, foreign locks, hook suppression, malformed restore inputs, packed refs, identity mismatch, and abort while Git holds both locks. Clippy and the focused rustfmt check passed. The tests use empty commits and verify clean status including ignored paths, stashes and unreachable objects before teardown. A linked checkout is removed through Git.

A packed branch with its packed-refs file held open lost the original log during a failed transaction before we checked delete sharing on that file. The new fixture keeps both the log and topic intact. Additional fixtures cover a noncommit object in the branch history, a mixed-case Windows registration, and symbolic aliases in a shared namespace and the private namespace of a detached sibling. See the [integrated review](../../research/15-cleanup-review.md#integrated-review).

Two projects with an identical remote URL produced the same per-scan hint and distinct branch ownership proofs. Planning, execution and recovery compare the proof with the approved checkout identity. Windows checks reject named streams and extended attributes on refs and logs. Precondition failures stop without offering restoration. If a commit request might have reached Git before the acknowledgement failed, history keeps the outcome unconfirmed and permits create-only recovery.

## Follow-up Windows review

On the earlier build, Git acknowledged deletion with a locked reflog still present. It also pruned a nested branch's empty parent directory along with its NTFS alternate stream. Both fixtures returned success to the caller. The [independent review](../../research/15-cleanup-review.md) links to the corresponding Git for Windows code.

The revised tests protect streams on both ref and log parents, hard links, read-only files and an already locked log. A late lock after Git prepared the transaction still allowed removal of the name. The postcondition check identified the surviving log, which the test preserved. A partial result stops the batch and disables restore for that entry. A separate test interrupted the proof loop and verified that no partial set of branch proofs escaped.
