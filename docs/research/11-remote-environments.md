# 11 — Repositories on remote machines (SSH, T3 Code environments)

*2026-12-10. Research and a possible future plan. No app code. Written for the owner's question: "It is hard to tell whether the repository, or several repositories, on that machine have been updated." **Status: deferred indefinitely by the owner on 2026-12-10** ([CONCERNS §2c](../CONCERNS.md)). Nothing here is planned or scheduled, and FEATURES and PROPOSAL do not include it. [§9](#9-if-this-is-ever-revived) says what to re-check before reviving it.*

Two research agents read the primary sources for §2 and §3. A third agent argued against the recommendation and against doing this at all (§6). The local checks in §2.1 were read-only. Nothing connected to a remote machine, and no host, user name or path went into a web search.

## The plain answer

**Question:** can the app, running on this PC, show the status of a Git repository that lives on a different computer?

**Yes.** The way that works, and the way every product that does it works, is to **run `git` on the other computer over SSH and show the output here**. The app already runs the real `git` command for local repositories, so the remote version is the same commands sent through `ssh <host> git …`:

1. The user adds a remote repository by choosing an SSH host from their existing `~/.ssh/config` and typing a folder path on that computer.
2. The app runs read-only commands there (`git status`, `git log`, `git diff`) and shows the results like a local repository.
3. Nothing is installed on the other computer. It needs only `git`, and the user's existing SSH key signs in.

**Effort:** about 2 weeks to show status. Full diffs and history for remote repositories would take about 3–4 weeks more.

**What does not work:** mounting the remote folder as a drive (SSHFS or a network share). Every Git client that users tried this with reports it slow or broken.

**Why most Git clients don't have it:** see [§3.4](#34-why-other-git-clients-have-not-added-it). In short: little demand until AI agents began running on remote machines, and those clients read `.git` files from disk directly, so it would mean replacing their core. This app runs the `git` command instead, so that obstacle does not apply here.

## Summary

- **The need is awareness first, then reading.** "Did anything change on that machine, and where?" comes first. "Show me what changed" comes second. Committing there, and sending notes back, are already covered by the agent that runs on that machine. ([§1](#1-the-need))
- **Nobody mirrors remote work to this PC.** T3 Code, Claude Desktop and Codex all run git on the remote and keep files and git state there. A local, lock-free `git` read cannot see it. ([§2](#2-how-the-users-tools-handle-remote-work))
- **No Git GUI supports this.** Users have asked GitKraken, Fork, Sublime Merge, SourceTree and GitButler since 2013. The products that do it (VS Code, JetBrains, Zed, Codex, Emdash, GitKraken Kepler) all **run git on the remote**. Mounting the files (SSHFS, SMB) is reported broken or slow everywhere. ([§3](#3-how-other-products-do-it))
- **Recommendation: build nothing yet; answer two questions and run a one-day spike, then "Remote folders, status only".** Today, Fetch on a local clone shows whatever the remote agents pushed. If the owner confirms that unpushed work on the remote is what they miss, the first build is a status-only stage: they name an SSH host alias and a folder, and remote checkouts appear in Recent work with what changed, read by plain `ssh` running read-only `git`. Nothing is installed on the remote and no secret is stored. A read-only Review of remote work comes later, and only if the status stage is used. Commit, push and pull requests stay with the agent on that machine. ([§7](#7-recommendation))
- **Effort and place, if revived:** a 1-day spike, then about 2 weeks for the status stage, no earlier than after the redesign's Recent work and Review pass their tests. A read-only remote Review would be another 3–4 weeks. ([§7](#7-recommendation))
- **Decision: deferred indefinitely** (owner, 2026-12-10). Nothing is scheduled. [§9](#9-if-this-is-ever-revived) lists what to re-check, because several findings here will go stale.

---

## 1. The need

Separated from any solution, here is what the owner needs to know or do about repositories on a remote machine, in priority order.

| # | Need | How often | Who serves it today |
|---|---|---|---|
| N1 | **Did anything change there since I last looked, and in which repositories or worktrees?** New commits, uncommitted files, new worktrees, an agent still writing | Every time they sit down; several times a day | Nobody, across repositories. T3 shows its own threads, one at a time |
| N2 | **Read what changed.** The diff of a worktree against its base, unread commits | When N1 says yes | T3 Code's diff view, per thread. VS Code Remote-SSH |
| N3 | **Send notes back** to the agent that did the work | After N2 | T3 Code itself: the thread is open there |
| N4 | **Decide its fate:** commit, push, open a pull request, or discard | After N2 | The agent on that machine (T3 asks it to commit or open a PR). Git and `gh` run there |
| N5 | **Free up space** on that machine | Rarely | Nobody. Out of scope here (§7) |

N1 is the reported pain, and only N1 is unserved. N2 is served one thread at a time. N3 and N4 already work through the agent tool, and moving them into this app would make it "a place where work happens" ([FEATURES §6](../FEATURES.md), question 3).

**The FEATURES §6 test:**

1. Does it help the human see, understand or accept what an agent did? **Yes**: N1 and N2 are exactly this.
2. Does it hand control back to the agent? **Yes**, if notes go back through the same "Copy notes, open T3 Code" path as local work.
3. Does it make the app a place where work happens? **Not if it stays read-only.** Remote commit or push would start to.
4. Does it need a model call, an API key, or AI without a click? **No.**
5. Would a GitHub Desktop user understand it without a tutorial? **The result, yes** (a row labelled with the machine). **The setup is technical** (an SSH alias), so it belongs in Settings and the palette, not the main screen.
6. Does it add an always-visible control? **No**, if remote rows join Recent work and nothing else changes on screen.

---

## 2. How the user's tools handle remote work

### 2.1 What this PC shows (local, read-only, 2026-12-10)

- **SSH config:** two host aliases. One is the developer machine (a non-default port, `ForwardAgent no`). The other is a Git server. No `ControlMaster` lines; they would not work on Windows anyway (§3.3).
- **SSH clients:** `C:\Windows\System32\OpenSSH\ssh.exe` is OpenSSH_for_Windows 9.5p2. Git for Windows bundles its own OpenSSH 10.6p1, and `core.sshCommand` is unset, so **git uses the bundled one** and its separate agent. The **Windows `ssh-agent` service is running and set to Automatic** here, although Microsoft ships it disabled.
- **T3 Code** (server 0.1.16-nightly.20261210):
  - The list of environments is **encrypted at rest** (`connection-catalog.json` holds one `encryptedCatalog` field). Nothing readable names the remote environment's projects.
  - The local state database lists 16 projects, **all on `C:`**. The remote environment's projects, worktrees and git state are held by the T3 server on that machine, not here.
  - Trace event names show how the link works: `ssh/tunnel.SshEnvironmentManager`, `ssh/command.runSshCommand`, `ssh/tunnel.resolveLoopbackSshHttpBaseUrl`, `bootstrapRemoteBearerSession`. In short: run `ssh` to start a server, forward a loopback port, then sign in with a bearer session. The local server also traces `VcsStatusBroadcaster.readRemoteStatus` and `GitVcsDriver.statusFetchSshEnv`, so T3 does compute git status for its environments, inside T3.
  - A `t3` CLI is installed at `~/.t3/bin/t3.cmd`. It runs the bundled server entry point.
- **Nothing else** (no SSHFS-Win, no WinFsp) is installed.

### 2.2 T3 Code environments

Source: the T3 Code repository's docs and code at `main`, release v0.1.16-nightly.20261210.6030 (2026-12-10).

- **Connection.** In Settings you add an SSH environment. T3 Code "downloads its runtime to `~/.t3/runtime` on the Linux or Apple Silicon macOS host, starts or reuses a server, and manages port forwarding automatically". Agent CLIs must be on the remote's non-interactive login-shell PATH. A server the launcher started is stopped when the client disconnects; one that was already running is left running. [docs/user/remote-access.md; docs/internals/05_remote.md]
- **One execution model.** Direct, LAN, Tailscale, SSH and the T3 Connect relay "change how the client reaches the server; they do not introduce a different execution model". Each is HTTP and WebSocket to that environment's own server. [05_remote.md]
- **WSL** is an environment of the same kind: T3 runs its own server inside the distro, with `~/.t3` inside it. [docs/user/install.md; apps/desktop/src/wsl/DesktopWslEnvironment.ts]
- **Where the work lives.** Worktrees are `~/.t3/worktrees` on whichever machine runs the server, overridable per machine. "A remote client must never substitute its own filesystem"; the server owns "Git, checkpoints, durable state, and project files". Clients keep only "cached projections". [apps/server/src/config.ts; docs/internals/01_architecture.md; 09_connection-runtime.md]
- **What another app could read:**
  - `t3` CLI: `t3 status --json` (how devices reach the host), `t3 project`, and `t3 thread list/show --json`, the last "on the server machine itself" only. `t3 app [path]` opens a directory in the running desktop app. [docs/user/cli.md]
  - An MCP endpoint at `https://<env>/mcp` with OAuth. Read-only scope covers projects, threads, providers and models. Its worktree tools return branch and path only, **no status or diff**. [docs/user/outside-agents.md; apps/server/src/mcp/toolkits/worktree/tools.ts]
  - The WebSocket RPC has `vcs.refreshStatus`, `vcs.listRefs` and a checkpoint diff behind scoped tokens. It is typed but versioned with the app, and **not documented for outside clients**. [packages/contracts/src/rpc.ts]
  - Deep links: `t3code://pair` and `t3code://app` are documented. **No deep link opens a project.**

### 2.3 Claude Code

Source: code.claude.com docs (undated pages; the desktop page names Desktop v18.33141.0).

- **Desktop SSH environments.** "Desktop installs Claude Code on the remote machine automatically the first time you connect", under `~/.claude/remote/`, and talks to a background helper over the SSH connection through a Unix socket. Tasks keep running while Desktop is disconnected. Worktrees default to `<project-root>/.claude/worktrees/` on the remote. `git` and `gh` run there. No local sync of files is described. [code.claude.com/docs/en/desktop]
- **Cloud sessions** clone from GitHub and push branches. `claude --teleport` fetches the session's pushed branch. [code.claude.com/docs/en/claude-code-on-the-web]
- **Remote Control** is the reverse: the session runs locally and the web is a window onto it. [code.claude.com/docs/en/remote-control]
- **No documented interface** lets another app read an SSH or cloud session's repository state.

### 2.4 Codex

- **Remote SSH.** "The app starts the remote Codex app server through SSH, using the remote user's login shell." Codex must be installed and signed in on the remote, and "remote project chats run commands, read files, and write changes on the remote host". [learn.chatgpt.com/docs/remote-connections, undated; pairings mentioned since 2026-06-08]
- **Cloud tasks** end in a commit or pull request on GitHub or GitLab. **`codex apply` and `codex cloud` were removed** in rust-v0.175.0 (2026-12-09) in favour of `codex exec --cloud`. [github.com/openai/codex releases]
- **The app server's JSON-RPC** has a `gitDiffToRemote` request and `turn/diff/updated` notifications, marked "[experimental]". [codex-rs/app-server-protocol]

### 2.5 What follows

- In all three tools, **remote work exists only on the remote.** There is nothing local to read.
- **Cloud work comes back as pushed branches or pull requests**, which a click on Fetch and `gh` already cover (PROPOSAL v1.2: cloud-agent pull requests).
- **No stable, documented, secret-free interface** gives another app a remote repository's status and diff. T3's MCP gives paths without status, and needs OAuth. T3's and Codex's RPCs are internal or experimental and token-gated. Building on them would mean storing a token, against the rules, and chasing a nightly.
- **The tool-independent route is the user's own SSH**, which every one of these tools already relies on, through the same `~/.ssh/config` aliases.

---

## 3. How other products do it

### 3.1 Editors and agent workspaces: run on the remote

| Product | How | Installed on the remote | Sources |
|---|---|---|---|
| **VS Code Remote-SSH** | Installs VS Code Server to `~/.vscode-server`, forwards a random localhost port through SSH (two connections). Workspace extensions run where the files are. Needs `AllowTcpForwarding` and glibc ≥ 2.28 | A full server | code.visualstudio.com/docs/remote/troubleshooting and /faq (2026-12-09) |
| **JetBrains Gateway** | Downloads a headless IDE backend to `~/.cache/JetBrains/RemoteDev/dist`; a thin client draws the UI | A full IDE | jetbrains.com/help/idea/remote-development-a.html (2026.3, 2026-10-22) |
| **Zed** | Uploads `zed-remote-server` to `~/.zed_server` over the local `ssh`; git, language servers and terminals run there. ControlMaster on macOS and Linux; Windows reportedly opens a connection per operation or an `ssh -N` master (unconfirmed) | A server, version-locked | zed.dev/docs/remote-development |
| **Codex app** | Starts the Codex app server over SSH | Codex, signed in | learn.chatgpt.com/docs/remote-connections |
| **Emdash** | UI local; repository, worktrees, git, terminals and agents on the remote. **The remote needs only git and an agent CLI.** Resolves aliases with `ssh -G` | Nothing of its own | emdash.com/docs/remote-development (2026-11-22) |
| **GitKraken Kepler** | "SSH into another machine … run agents, worktrees, diffs and Actions there". Mechanism not documented | Unknown | gitkraken.com/kepler |

### 3.2 Git clients: not supported, and SSHFS fails

- **Fork:** "Add non-local repository" (Tracker #929) has been open since 2020-03-05. The developer called the workflow "very rare" and later explained that Fork reads `.git` files directly, some memory-mapped, so a git wrapper cannot intercept everything. A comment on 2026-08-18 cites agent workflows. [github.com/fork-dev/Tracker/issues/929]
- **Sublime Merge:** a forum thread open since 2019-11-08, latest post 2026-07-09, no staff answer; users report SSHFS is too slow. [forum.sublimetext.com/t/47625]
- **GitButler:** discussion #2628 (2024-02-13). The maintainer called it "non-trivial" and not coming soon; in 2025 a collaborator said remote targets are not supported in Tauri out of the box. [github.com/gitbutlerapp/gitbutler/discussions/2628]
- **GitKraken:** requests #223779 and #675215 are open; #280386 reports repos on SSHFS do not work (seen in search snippets only; the pages returned 403).
- **SourceTree:** SRCTREEWIN-562 (2013) closed as "Answered"; SSHFS reports include slowness and staged deletions of every file. **SmartGit** fails to open repos on SSHFS.
- **GitHub Desktop and Tower:** no support (an unofficial GitHub Desktop fork adds experimental SSH "virtual repos").
- **lazygit, tig, gitui:** the de facto answer is to run a terminal UI on the remote. This app has no terminal, by rule.

**Pattern:** every product that works runs git on the remote. Nobody mounts the files. The demand is old, and agent workflows renewed it in 2026.

### 3.3 Windows plumbing

- **No connection sharing.** `ControlMaster` is not supported by Win32-OpenSSH (issue #405, open since 2016-11-13; a proposed implementation linked 2026-07-14). [github.com/PowerShell/Win32-OpenSSH/issues/405]
- **Cost of a connection.** A fresh SSH login running `echo 1` took 0.319 s against 0.013 s over a shared connection, on loopback (GNU parallel list, 2017-05-12). Over a real network, expect a few hundred milliseconds to seconds per new connection. **So the app must keep one session open per host and send commands through it**, not spawn `ssh` per command.
- **Prompts.** `BatchMode=yes` disables password and host-key questions; `StrictHostKeyChecking=accept-new` accepts a new key but refuses a changed one; `ConnectTimeout` covers the handshake. Win32-OpenSSH 8.9p1 hung on a passphrase unless `SSH_ASKPASS_REQUIRE=prefer` was set. [man.openbsd.org/ssh_config; TortoiseGit #3996]
- **Two ssh clients, two agents.** Git for Windows uses its bundled ssh unless `core.sshCommand` points at `System32\OpenSSH\ssh.exe`. Microsoft ships the `ssh-agent` service disabled (it is enabled on this PC). [gitforwindows.org/using-an-external-openssh-client; learn.microsoft.com openssh_keymanagement, 2026-04-21]
- **SSHFS-Win** has had no stable release since 2020-12-22. `git status` over SSHFS has been seen taking 10 s, and SMB shares trip git's dubious-ownership check even with `safe.directory '*'`. [github.com/winfsp/sshfs-win/releases]
- **Cheap reads exist.** `git --no-optional-locks status --porcelain=v2 --branch -z`, `for-each-ref`, `worktree list --porcelain -z`, `diff --name-status -z` and `log -z` all produce plain text that travels well over one channel. [git-scm.com]

### 3.4 Why other Git clients have not added it

**What their developers said:**

- **Fork** (request open since 2020-03-05): the developer called the workflow "very rare" and suggested cloning locally. In 2023 he explained that Fork reads `.git` files directly, some of them memory-mapped, so even a wrapper that sends git commands over SSH cannot intercept everything. [fork-dev/Tracker #929]
- **GitButler** (2024-02-13): the maintainer said it is "non-trivial" and not coming soon. In 2025 a collaborator said remote targets are not supported in Tauri out of the box. [gitbutler discussions #2628]
- **Sublime Merge** (since 2019) and **SourceTree** (since 2013): requests with no real staff answer. Sublime Merge reads repository state through its own Git library, which is why SSHFS is so slow for it.

**Why, in this doc's reading (inference, not quoted):**

1. **Little demand until recently.** Code lived on the developer's own computer. When it did not, they cloned it. A repository you look at but never clone was a niche.
2. **Their architecture reads the disk.** Most of these clients read `.git` directly or through a library (libgit2, their own code) for speed. Getting the same data from another machine means replacing the core, not adding a feature.
3. **VS Code already covered the niche.** People working on remote servers use VS Code Remote-SSH, or run a terminal UI such as lazygit on the server.
4. **SSH is expensive to support:** keys and passphrases, host-key prompts, slow or dropped connections, and remote machines with different shells and Git versions. A small team avoids that for a rare request.

**What changed in 2026:** AI agents increasingly run on remote developer machines, so "the code changed on another computer" is becoming normal. Fork's request got an agent-workflow comment in August 2026, and Codex, Claude Desktop, T3 Code, Emdash and GitKraken Kepler all added SSH hosts in 2026.

**Why the main obstacle does not apply to this app:** it runs the real `git` command for every read ([PROPOSAL §4](../PROPOSAL.md)), behind a `GitRead` seam. Running the same command through `ssh` is a second runner behind that seam, not a rewrite. Obstacles 1 and 4 still apply, which is part of why the owner deferred it.

---

## 4. Options, smallest to largest

"Rules" means the non-negotiables in [AGENTS.md](../../AGENTS.md): lock-free background reads, writes only on a click, no stored secrets, nothing installed remotely without opt-in, no agent launching.

| Option | What the owner would see | Build cost | Run cost and latency | Windows specifics | Rules | Failure handling | Clutter |
|---|---|---|---|---|---|---|---|
| **A. Nothing: rely on pushes and Fetch** *(today)* | Remote work appears only once an agent **pushes** a branch and the owner clicks Fetch on a local clone. Uncommitted and unpushed work is invisible. Needs a local clone of every remote repo | None (Fetch and remote branches are v1) | A fetch per repo | Already handled by Git for Windows and GCM | Hold | Already designed | None |
| **A2. A documented recipe** | A one-liner in the docs the owner runs in a terminal, e.g. a `for` loop of `git status -sb` over ssh | An hour | Manual | — | Hold (outside the app) | Manual | None |
| **B. Status over plain ssh** *(recommended, after the spike)* | Remote checkouts as rows in Recent work, labelled with the machine: branch, last change, files waiting, uncommitted count, "checked 2 min ago" | ~2 weeks | One `ssh` call per host per refresh (a few hundred ms to connect, plus the scan), on focus or Refresh only | Spawn `System32\OpenSSH\ssh.exe` with `BatchMode=yes`, `accept-new`, `ConnectTimeout`. Use the Windows agent. First connection and host-key questions handled in Settings | **Hold.** Same lock-free flags on the remote's git. Nothing installed, nothing written, no secret stored | "Not reachable", "Sign-in needed", "Host key changed" states; rows dim when stale and show their age | One row label. Setup in Settings and the palette |
| **C. B plus read-only Review, History and Files** *(later, only if B is used)* | The same Review page for remote work, read-only: diffs, unread commits, files at a ref, review marks, notes copied to T3 Code | +3–4 weeks | One session per host kept open while a remote Review is on screen (no `ControlMaster` on Windows). Diffs and blobs on demand; each costs a round trip | As B | **Hold.** Review marks stored locally, keyed by host and blob ID. The remote's `git hash-object` (no `-w`) writes nothing | As B, plus a "could not load" placeholder per file | The next-step button reads "Commit on <machine> through T3 Code" and copies a prompt, instead of committing |
| **D. A tiny remote helper** | As C, plus a real "still writing" signal from a remote file watcher | +2–4 weeks, and a binary per remote OS and CPU | Lower: one long-lived process, pushed events | Copy over SFTP | **Breaks "nothing installed remotely" unless opt-in.** Must be versioned, updated and removed | Version skew, a stale binary, a remote without the right libc | As C |
| **E. SSHFS or a network share** | The remote folder as a drive letter; the app treats it as local | Small in the app; the user installs WinFsp and SSHFS-Win | `git status` measured up to 10 s; a watcher does not work | Dormant since 2021; dubious-ownership trouble on shares | Reads hold, but they run Windows git over a network filesystem | Hangs and timeouts in the file layer, invisible to the app | None, but it would feel broken |
| **F. Read what T3 Code already holds** | T3's project list (MCP), or its status and diffs (internal RPC) | Unknown; tracks a nightly | Low | — | **Breaks "no stored secrets"** (OAuth or bearer token). Couples the app to one tool, against "agent-agnostic" | Breaks on any T3 release | — |
| **G. Full remote support like VS Code's server** | Everything, including commit and push on the remote | Months | Server install and port forwarding | Two connections, forwarding, glibc limits | Breaks the remote-install rule; makes the app an IDE-like platform | A second product to support | — |

**Rejected:** E (every client that tried it reports failure), F (secrets, coupling, instability), G (scope, and against the product's purpose). **D** stays a later option, opt-in only, if measurements show the script in B is too slow or "still writing" proves essential remotely.

**WSL comes almost free with B.** The same transport works with `wsl.exe -d <distro> sh` instead of `ssh <host> sh`. It is faster and more correct than running Windows git over `\\wsl$`, today's "slow repo" fallback. The rest of this doc treats SSH; WSL is noted for the owner (§8).

---

## 5. The recommended design, in enough detail to cost

**Setup (Settings › Remote folders, and the palette):**

1. Pick a host from `~/.ssh/config` (aliases listed, nothing else read from the file) and type one or more folders on it, e.g. `~/.t3/worktrees` and the folder holding the main checkouts.
2. The first connection runs in a visible step: it shows the host-key fingerprint the first time (accept-new semantics, but shown) and reports the remote's `git --version`. Authentication is **the user's key through ssh-agent**. The app stores no password, passphrase or token. If the key needs a passphrase and no agent holds it, the app says so and links to the `ssh-add` instructions; it does not prompt for it in v1.

**Transport, stage B:** **one `ssh` invocation per host per refresh**, `ssh -T -o BatchMode=yes -o ConnectTimeout=10 -o StrictHostKeyChecking=accept-new <alias> sh -s`, using `System32\OpenSSH\ssh.exe` and the Windows agent. The app writes a fixed script to its stdin and reads its output between nonce-tagged markers, so login banners and rc-file noise are ignored. The script is plain POSIX `sh` plus `git`, sent each time, so nothing is left on the remote. The configured folders travel as NUL-separated data after the script, never pasted into its text, so no path or branch name is ever run as code. Every git call carries the same lock-free environment as local reads (`GIT_OPTIONAL_LOCKS=0`, `-c gc.auto=0`, `-c maintenance.auto=false`, `-c core.fsmonitor=false`, `-c core.quotepath=off`, `GIT_TERMINAL_PROMPT=0`). The script refuses to run on git older than 2.30 or without a POSIX `sh`, and says so.

**Transport, stage C:** browsing a Review needs many small reads, and Windows has no `ControlMaster`, so stage C keeps one such session open per host while a remote Review is on screen and closes it after a few idle minutes. Cancelling a load closes its channel, which ends the remote `git` process.

**Scan:** repositories and worktrees under the configured folders, depth-limited, stopping at repo roots and never entering `node_modules` or other ignored bulk, with a hard time limit. Then per checkout one `status --porcelain=v2 --branch -z`, the HEAD and ref fingerprint, and the newest change time of the changed files. A per-checkout fingerprint lets later scans skip unchanged checkouts. The first scan's result is cached locally (paths, OIDs and counts, never file contents), so later refreshes start from the known list.

**Refresh:** when the window gains focus (at most once a minute per host) and on Refresh. Never while unfocused, never on a timer in the tray. No remote file watcher, so "still writing" is inferred from recent change times and labelled as a guess. A refresh that fails or times out never leaves old data looking current: the rows dim and show their age.

**Display, stage B:** remote rows join Recent work under their repository, with the machine's name as a quiet suffix and the age of the data ("checked 2 min ago"). A row says what changed (new commits, uncommitted files, a new worktree) and its next step is the hand-off: **Open T3 Code**, which lists that environment's threads. An unreachable host dims its rows and says why, with Retry. There is no other always-visible control.

**Stage C adds:** the Review, History and Files views, read-only. Diffs and blobs come on demand, with the same big-file guardrails as local, and are never cached to disk. Notes go back through "Copy notes, open T3 Code"; their `path:line` references are the remote paths the agent there understands. The next-step button does not commit on the remote; it reads "Ask the agent to commit" and copies that request with the notes.

**Review marks** stay blob IDs. The work they belong to is keyed by the host's key fingerprint plus the repository's root commit, then branch, then path, so a renamed alias, a second alias for the same machine, or a worktree T3 recreated at a new path keeps its marks.

**Not in either stage:** commit, push, pull, fetch, branch switch, discard or cleanup on the remote; AI actions run on the remote; password or passphrase entry; anything installed or written there.

**Supported remotes:** Linux or macOS with a POSIX `sh` and git ≥ 2.30, reached with a key held by the Windows `ssh-agent`. Anything else (a Windows remote, a restricted shell, older git, a key that only lives in Pageant or Git Bash's agent) is detected on the first connection and refused with a plain reason. This scopes away most of the shell variance raised in §6.

**Build order inside the app:** the `GitRead` trait in [PROPOSAL §4](../PROPOSAL.md) is already the seam. Stage B adds a second runner behind it (an ssh script run instead of `git.exe`), plus a `Location` on each repo (`local` or `host:path`). The parsers, the review-mark model and the views are shared.

### Effort (solo, AI-assisted, rough)

| Piece | Days |
|---|---|
| **Spike on the real machine**, run by the owner or with their consent: handshake time, scan time, git version, shell, login noise on stdout, the Windows agent from a Tauri-spawned `ssh` | 1 |
| Script runner: spawn, framing, timeouts, refusal states | 2 |
| Remote scan script and parsing (reusing local parsers) | 2 |
| Settings flow, first connection, host key, error states | 2 |
| Recent work integration, stale labels, tests against a throwaway sshd (a WSL distro or Windows OpenSSH Server with a Linux container) | 2 |
| **Stage B total** | **~2 weeks** |
| Stage C: persistent session, Review, History and Files over it, on-demand blobs, cancellation, marks keyed by host and root commit | **3–4 weeks** |

Past estimates on this project have run long; read these as "small" and "medium", not as dates.

**Roadmap position:** stage B in **v1.1**, after the redesign's first two build steps (Recent work and continuous Review) pass their first-use tests, because it adds rows to that list. Stage C only if stage B is used and the owner still opens T3's diff to read remote work. Neither is v1: the v1 exit criterion is local.

---

## 6. The challenge, and answers

A separate agent was given the evidence, the rules and the leading option, and asked to argue against both the option and doing this at all. Its points are condensed below, each with the answer. **The challenge changed the recommendation**: it added the evidence gates in §7, moved stage B from a persistent shell to one `ssh` call per refresh, pushed the read-only Review behind a second gate, and added the root-commit key for review marks.

### Against doing this at all

| # | Challenge | Answer |
|---|---|---|
| 1.1 | v1 is unfinished, and redesign phase 1b is ahead. Remote work would compete with the features that are the product's reason to exist | **Accepted.** Nothing is built before the redesign's Recent work and Review pass their first-use tests. The only near-term cost is a 1-day spike and two questions to the owner |
| 1.2 | The hand-off fails on a remote: "Open T3 Code" opens the local app, and the notes become clipboard text | **Partly.** The owner's T3 desktop app already shows the remote environment's threads in the same window, so opening T3 does reach them. Notes in `path:line` form name remote paths the agent there understands. What is lost is jumping to the right thread, which is equally missing for local T3 work today (no deep link opens a project, §2.2) |
| 1.3 | T3 already lists threads, branches and per-thread diffs. The complaint is a notification problem, not a review problem | **Largely accepted.** That is why the first build is status only. T3 does not show work across repositories in one place, nor work on that machine done outside T3 threads. Whether that matters is owner question Q2 |
| 1.4 | If agents push, click-to-fetch already shows every update with v1 code | **Accepted as the default today** (option A). It misses uncommitted and unpushed work, and needs a local clone of every remote repo. Q1 asks whether that gap is real |
| 1.5 | Remote rows add five new visible states and break the promise that every row ends in a next step | **Partly.** The states are one quiet suffix (machine and age), dimming, and a reason with Retry, the same pattern as the existing "missing" state. The next step on a remote row is the hand-off to T3, which is what the owner does today anyway |
| 1.6 | Shell variance: busybox, dash, fish, restricted shells, Windows remotes, PATH, MOTD noise | **Accepted, scoped.** Supported remotes are Linux or macOS with POSIX `sh` and git ≥ 2.30; others are refused with a reason. Output is framed with nonce markers. The script calls `git` by name with a PATH check, reported on first connection |
| 1.7 | A long-lived shell fed scripts is a remote-execution primitive; injection through a path or branch name gives code execution | **Accepted as a design rule.** The script is fixed and bundled; folders and refs travel as NUL-separated data, never spliced into code. Stage B holds no long-lived shell at all. The user's own SSH already grants this access; the app adds no new credential |
| 1.8 | The app's SSH askpass is already disabled after it corrupted a Unicode passphrase ([STATUS.md](../STATUS.md)) | **Confirmed, and avoided.** Remote reads use **only** the Windows `ssh-agent`, with `BatchMode=yes`. No askpass, no passphrase prompt |

### Against the leading option

| # | Challenge | Answer |
|---|---|---|
| 2.1 | It ships a degraded copy of the core feature: no watcher, no next step | **Accepted for Review.** Stage B claims only awareness; it does not pretend to be the Review. Stage C waits for evidence |
| 2.2 | The "fixed script" is a private protocol, and will grow into the helper anyway | **Partly.** It is a protocol: versioned, framed, with error codes. It stays a script because a binary would need installing (option D, against the rules without opt-in). If the spike shows the script too slow, D is the opt-in fallback |
| 2.3 | A smaller status-only line covers the stated need | **Adopted.** Stage B is that, shown as rows in Recent work rather than a separate line, so the owner sees it where local work is |
| 2.4 | Use T3's MCP | **Rejected for now.** It needs an OAuth token stored in the app (against "no stored secrets"), it ties the app to one tool, and it lists branch and path but no status, so it cannot answer "did it change?". Worth revisiting if T3 adds status to MCP and a no-secret local route |

### Failure modes the design must handle

| # | Failure | Handling |
|---|---|---|
| 3.1 | Unknown or changed host key | Unknown: shown with its fingerprint in the Settings flow, accept-new semantics. Changed: refused with a plain warning; the app never edits `known_hosts` |
| 3.2 | Key held only by Pageant or Git Bash's agent; "works in my terminal but not here" | The first connection names the client (`System32\OpenSSH\ssh.exe`) and the agent it uses, and links the `ssh-add` steps |
| 3.3 | Stale data shown as fresh | Every remote row carries its age; a failed refresh dims, never keeps old data looking current |
| 3.4 | Remote git writing despite flags (old git, fsmonitor hooks, LFS filters) | git ≥ 2.30 required; `core.fsmonitor=false` passed; status only, no `diff` of LFS content in stage B |
| 3.5 | Scan cost on a busy box | Depth limit, pruning of ignored bulk, a hard timeout, incremental scans by fingerprint, and the measured time from the spike |
| 3.6 | Many hosts, sleep and VPN drops | One call per host per refresh, at most once a minute, with backoff after failures and a cap on hosts refreshed at once |
| 3.7 | Review marks keyed by a path that moves | Keyed by host key fingerprint and root commit first (§5) |
| 3.8 | Privacy: remote content in local caches | Only paths, OIDs and counts are stored; diffs and blobs are never written to disk, matching "hashes, never copies" |
| 3.9 | Login noise in the output | Nonce-tagged framing |
| 3.10 | Windows remote or non-POSIX shell | Detected and refused |
| 3.11 | Large diffs; orphaned remote processes | Stage C only: size guard, and cancellation closes the channel |

**The challenger's verdict** was option A plus a status-only line after v1, deferring any remote Review until the redesign passes its tests, unless (a) remote agents often leave work unpushed for hours and the owner wants to see it, and (d) a spike shows the transport works with the owner's agent, scans in under 2 seconds, and finds git ≥ 2.30. **The recommendation below adopts that verdict nearly whole.**

---

## 7. Recommendation

> **Deferred indefinitely (owner, 2026-12-10).** This section is the plan to start from if the feature is revived, not a commitment. Revive it only through [§9](#9-if-this-is-ever-revived).

**Support remote machines, eventually, as "Remote folders, status only": read-only, over the user's own SSH, with nothing installed there. Build nothing until two gates pass.**

1. **Now (no code).** Keep option A: Fetch on a local clone shows what remote agents pushed. If the owner's agents do not push routinely, asking them to push their branch at the end of a task is a one-line instruction in the project's agent file, and makes A cover most of N1 today.
2. **Gate 1, the owner's answers** (§8, Q1 and Q2). Build only if remote agents often leave work **unpushed** that the owner wants to see, and T3's own thread list does not already tell them.
3. **Gate 2, a 1-day spike on the real machine**, run by the owner or with explicit consent, read-only: the Windows agent works from an app-spawned `ssh`; the remote has POSIX `sh` and git ≥ 2.30; one connection plus a scan of the configured folders takes under about 2 seconds; login output is framed away cleanly.
4. **Stage B (v1.1, ~2 weeks)**, after the redesign's Recent work and Review pass their first-use tests: remote checkouts as rows in Recent work, with the machine's name, the age of the data, what changed, and **Open T3 Code** as the next step. Setup lives in Settings and the palette. One `ssh` call per host per refresh, on focus or click.
5. **Stage C (later, 3–4 weeks)**, only if stage B is used and the owner still opens T3's diff to read remote work: the read-only Review, History and Files for remote checkouts, with notes handed back through T3.
6. **Not planned:** commit, push, pull requests or cleanup on the remote from this app; SSHFS; reading T3's internal API; a remote server or helper (an opt-in helper only if the spike shows the script too slow).

**Why this and not more:** it answers the reported pain (N1) at the smallest cost, keeps every rule intact (lock-free reads, no remote writes, nothing installed, no stored secret, no agent launched), adds no always-visible control, and generalizes to WSL with the same runner. Read-only remote Review would be a real gap in the market (§3.2), but it duplicates T3's diff for the owner's own work and should be earned by use of the status stage.

**Roadmap position:** v1.1, after phase 1b of [PROPOSAL §7](../PROPOSAL.md). Not v1.

---

## 8. Questions only the owner can answer

1. **Q1. Unpushed work.** Do the agents on that machine usually leave work uncommitted or unpushed for hours, and do you want to see it before it is pushed? Or would "my agents always push their branch" solve most of it? *(Gate 1)*
2. **Q2. What T3 misses.** When you look at that environment in T3 Code, what is it that you cannot tell? Which repositories changed, without opening each thread? Work done on that machine outside T3? Something else? *(Gate 1)*
3. **Q3. The machine.** Which OS and git version does it run, how many repositories and folders hold the work (only `~/.t3/worktrees`, or main checkouts too), and is it reachable whenever you work (VPN or office network)?
4. **Q4. Local clones.** Do you have local clones of the same repositories on this PC, so that Fetch (option A) can show the pushed branches?
5. **Q5. Sign-in.** Is your key for that machine held by the Windows `ssh-agent` today, and does it have a passphrase? The design relies on the agent and never prompts.
6. **Q6. The spike.** May a 1-day, read-only spike connect to that machine (git version, shell, timing of one scan), run by you or with your consent?
7. **Q7. Beyond status.** If the status stage works, do you want to read remote diffs in this app (stage C), or is Open T3 Code enough? Would you ever want to commit there from this app? (This recommendation says no.)
8. **Q8. WSL.** Do you use WSL environments in T3 Code? The same runner would cover them, faster than today's "slow repo" mode.
9. **Q9. Priority.** Against the redesign build, where does this rank: after phase 1b as proposed, or sooner?

These were asked on 2026-12-10. The owner answered by deferring the feature indefinitely, so they stay open for a revival.

---

## 9. If this is ever revived

**Signals that would justify reviving it:**

- The owner, or users, regularly work with agents on remote machines and keep switching to T3 Code or VS Code Remote-SSH only to see whether something changed.
- Remote agents often leave work uncommitted or unpushed that the owner wants to see before it is pushed (§8, Q1).
- A competing Git client ships remote repositories and people pick it for that.
- The redesign's v1 has shipped and its first-use tests pass, so there is room in the roadmap.

**Findings that will go stale; re-check them first:**

| Finding (2026-12-10) | Why it may change | Where to look |
|---|---|---|
| Windows OpenSSH has no `ControlMaster` | A proposed implementation was linked in July 2026. If it ships, one connection can carry many commands, and stage C gets simpler | Win32-OpenSSH issue #405 and its releases |
| T3 Code's MCP gives branch and path, but no git status | If T3 adds status or diffs to a documented, local, no-token interface, reading T3 might replace SSH for T3 environments | The T3 Code repo: docs/user/outside-agents.md, cli.md, the MCP worktree tools |
| No mainstream Git client supports remote repositories | If one ships it, copy what works and avoid its mistakes | Fork #929, GitButler #2628, GitKraken feedback, Sublime Merge forum |
| Codex's app server exposes diffs only experimentally | A stable version would be a second tool-specific source | The `codex-rs/app-server-protocol` README |
| The app's SSH askpass is disabled ([STATUS.md](../STATUS.md)) | If it is fixed, passphrase prompts could be supported instead of requiring ssh-agent | STATUS.md, the credential plumbing |
| The redesign's Recent work and Review are not built | Stage B adds rows to Recent work and stage C reuses Review | [PROPOSAL §7](../PROPOSAL.md) |

**Steps to revive:**

1. Ask the owner §8 Q1, Q2 and Q7 again.
2. Re-check the table above.
3. Run the 1-day read-only spike in §5 against a real remote machine, with the owner's consent.
4. If it passes, write the feature into FEATURES and PROPOSAL (scope, roadmap and decision log) and add its error states to the PROPOSAL §5 table, then build stage B as in §5 and §7.

**Already decided, not to be relitigated without new evidence:** no SSHFS or network shares; nothing installed on the remote without opt-in; no stored passwords, passphrases or tokens; read-only first; commit, push and pull requests stay with the agent on that machine.

---

## Sources

**Local, read-only (2026-12-10):** `~/.ssh/config` host aliases and options (no key files read); `ssh -V` for both clients; `git config --global core.sshCommand`; the `ssh-agent` service state; T3 Code's `connection-catalog.json` field names, `server-runtime.json`, the project table's workspace roots in `statev2.sqlite`, and trace event names in its logs (no messages, tokens or transcripts read).

**T3 Code** (github.com/pingdotgg/t3code, `main`, v0.1.16-nightly.20261210.6030): docs/user/remote-access.md · docs/user/install.md · docs/user/cli.md · docs/user/outside-agents.md · docs/user/project-settings.md · docs/user/custom-frontends.md · docs/internals/01_architecture.md · 05_remote.md · 09_connection-runtime.md · apps/server/src/config.ts · apps/server/src/mcp/toolkits/worktree/tools.ts · packages/contracts/src/rpc.ts · apps/desktop/src/wsl/DesktopWslEnvironment.ts

**Claude Code:** https://code.claude.com/docs/en/desktop · https://code.claude.com/docs/en/claude-code-on-the-web · https://code.claude.com/docs/en/remote-control

**Codex:** https://learn.chatgpt.com/docs/remote-connections · https://learn.chatgpt.com/docs/cloud · https://github.com/openai/codex/releases (rust-v0.175.0, 2026-12-09) · codex-rs/app-server-protocol/src/protocol/common.rs

**Editors and agent workspaces:** https://code.visualstudio.com/docs/remote/troubleshooting · https://code.visualstudio.com/docs/remote/faq · https://code.visualstudio.com/docs/remote/ssh · https://www.jetbrains.com/help/idea/remote-development-a.html · https://zed.dev/docs/remote-development · https://emdash.com/docs/remote-development/remote-projects · https://emdash.com/docs/remote-development/ssh-connections · https://www.gitkraken.com/kepler · https://help.gitkraken.com/gitkraken-desktop/agents

**Git clients:** https://github.com/fork-dev/Tracker/issues/929 · https://github.com/brechtm/forkgit · https://forum.sublimetext.com/t/47625 · https://github.com/gitbutlerapp/gitbutler/discussions/2628 · https://github.com/bradshjg/desktop · feedback.gitkraken.com #223779, #675215, #280386 (search snippets only) · jira.atlassian.com SRCTREEWIN-562 · https://groups.google.com/g/smartgit/c/w7J9MUPeQ8w

**Windows and git:** https://github.com/PowerShell/Win32-OpenSSH/issues/405 · https://learn.microsoft.com/en-us/windows-server/administration/openssh/openssh_keymanagement · https://learn.microsoft.com/en-us/windows-server/administration/openssh/openssh-overview · https://man.openbsd.org/ssh_config · https://gitlab.com/tortoisegit/tortoisegit/-/issues/3996 · https://gitforwindows.org/using-an-external-openssh-client · https://github.com/winfsp/sshfs-win/releases · https://lists.gnu.org/archive/html/parallel/2017-05/msg00005.html · https://git-scm.com/docs/git-status · https://git-scm.com/docs/git

**Unverified:** whether Claude Desktop shows SSH diffs live or cached; whether T3's WebSocket RPC is meant to be public; any T3 deep link that opens a project; Zed's exact Windows SSH strategy; how Kepler's remote mode works; whether Emdash uses system `ssh`; the GitKraken request texts (403); the round-trip and scan times on the owner's machine (the spike in §5 measures them).
