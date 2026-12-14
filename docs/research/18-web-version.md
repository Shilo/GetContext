# 18 — The whole app as a website (GitHub Pages, nothing to install)

*2026-12-13. Research spike. No app code. Written for the owner's question: "Could I host this application on GitHub Pages, without the user downloading anything on Windows, Linux or Mac? What is possible on the web, what is not, and is there actually a use for it, or is it impractical?" **Status: research only.** Nothing here is planned, and FEATURES and PROPOSAL are unchanged. [§9](#9-what-would-change-this-answer) says what to re-check before reopening the question.*

Four research agents (Claude Opus 5.5, high effort) each took one slice: local repositories in a browser tab, a hosted-services-only version, the hybrids just past "nothing to download", and a code inventory of what this app needs from the machine. Two more then challenged the result: one re-checked the load-bearing facts from primary sources and looked for errors in both directions, and one argued the best case for putting something real on the web. [§7](#7-the-challenge-round) records what they overturned.

Facts were read on 2026-12-13 from browser source code (Chromium, Firefox), specifications, vendor documentation and live `curl` requests. **In this first pass nothing was run in a real browser**, so behavior inferred from source is marked as such. No account, token or app was created, and no name, path or project detail went into a web search. This replaces the one-row rejection in [research 03 §2](03-app-shell-and-frontend.md) with the evidence behind it.

**Second pass, 2026-12-14.** The owner asked whether anyone had surveyed web-based Git clients for creative ways to do something similar. The first pass had checked feasibility, not looked for workarounds. Two more agents did that: one catalogued how about 35 browser Git tools reach a repository, and one invented and tested 31 unconventional mechanisms, with small experiments in real `git` and in Chromium, Firefox and WebKit. [§12](#12-second-pass-how-web-git-tools-do-it-and-creative-routes) has the results. They do not change the answer to the question as asked, but they found one route that delivers the review half of the app with nothing installed except Git. A throwaway prototype of that route then ran end to end.

## The plain answer

**Can the whole app be a website with nothing to install? No.**

The app's job is to run the real `git` program on folders on your disk, across every repository and agent worktree, and a web page cannot run a program. The browser's substitute, letting a page read a folder you pick, exists only in Chrome and Edge, and Chrome has been closing it to exactly this use:

1. **A page cannot open most agent worktrees.** Since Chrome 159 (stable 2026-11-24) a page cannot read any dot-folder directly under your home folder. On this PC that hides 29 worktrees in `~/.codex/worktrees` and 20 in `~/.t3/worktrees`.
2. **A page cannot commit in any linked worktree**, wherever it lives. Chrome blocks writes to `.git/worktrees/`, which is where a worktree keeps its index and HEAD.
3. **A page cannot sign in to GitHub** without a server, and it cannot fetch, push or clone without a proxy server. GitHub Pages has no server.
4. **AI help would cost more and be less safe.** The Claude Code, Codex and OpenCode routes that use your subscription cannot run from a page. Only pay-per-token API keys work, and they would sit in browser storage, not the OS credential store.

**Is there a use for the web? Yes, the one the site already has.** The landing page and [live demo](../WEBSITE.md#live-demo) show the real interface to someone who has not installed it, in any browser, on any device. That is what the web is good for here, and it is already built.

**Is there a creative way to get close? One, for reviewing only.** Stop asking the browser to be Git. The user's own `git` reads everything and writes one snapshot file, and the page only displays it. One pasted command, or a skill in the agent the user already runs, produces the snapshot. It covers every repository and worktree, including the ones Chrome hides, in every browser. Commit, push, pull requests and cleanup become commands to copy, not buttons ([§12.3](#123-the-route-that-gets-closest-git-is-the-helper)).

**What to do:** build nothing new for the web now. If a web edition is ever wanted, build the snapshot route. A [throwaway prototype](../spikes/web-snapshot/README.md) showed it works end to end, and it replaces the smaller "paste a diff" idea from the first pass ([§8](#8-recommendation)).

### Possible and not possible at a glance

For a static page on GitHub Pages, with nothing installed except Git.

| Possible | How |
|---|---|
| Show the app to someone who has not installed it | The landing page and live demo. Already built, any browser, any device |
| Review your own uncommitted and committed work, in every repository and worktree | The snapshot route: your own `git` writes one file and the page displays it. Prototyped in Chromium on Windows only |
| Keep review marks, and see a file again when it changes | Stored in the browser. Prototyped |
| Turn line notes into one prompt for the agent | Copied to the clipboard |
| AI drafts with your own pay-per-token API key | Called from the page, with the key kept in browser storage |
| Read pushed work on GitHub | With a token you paste |
| Open one main checkout straight from disk | Chrome and Edge only, and only outside the folders Chrome blocks |

| Not possible | Why |
|---|---|
| The whole app as a page | A page cannot run `git` or any other program |
| A live list that updates as agents work | A page cannot watch the disk. A snapshot shows one moment |
| Reading agent worktrees in `~/.codex`, `~/.t3` and other home dot-folders from the page | Chrome blocks them, and Firefox and Safari have no folder access at all |
| Commit, push, pull request and cleanup as buttons | Chrome blocks the writes a worktree commit needs, and Git hosts refuse requests from a page. They become commands to copy |
| Sign in to GitHub, or fetch, push and clone | Each needs a server, and GitHub Pages has none |
| AI through a Claude Code, Codex or OpenCode subscription | Those run as local programs |
| API keys in the OS credential store | A page can only use browser storage |
| A fast scan of a whole machine | The prototype took 99 seconds for 80 repositories |

## Summary

- **Everything in the app acts on local folders through the real `git`.** All 55 backend commands do. None can be served by a hosted Git API alone. ([§1](#1-what-the-app-needs-from-the-machine))
- **Reading local repositories from a page is Chromium-only and shrinking.** Firefox and Safari refuse the folder API on principle. Chrome blocks home, drive roots, home dot-folders and most writes inside `.git`, and tightened those rules twice in 2026, once naming coding agents as the reason. ([§2](#2-local-repositories-from-a-browser-tab))
- **The only maintained browser Git engine is not Git.** It cannot read linked worktrees, cannot detect renames, ignores the system and global config, and by default rewrites `.git/index` with no lock while agents work. ([§2.4](#24-git-engines-that-run-in-a-browser))
- **A hosted-only page sees pushed work only,** needs a pasted token to sign in, and competes with review screens every cloud agent now ships. ([§3](#3-a-version-that-never-touches-the-disk))
- **A page plus a local helper is a download anyway,** with more friction than today's 5 MB installer and no Safari support. ([§4](#4-just-past-nothing-to-download))
- **The closest precedent is a read-only viewer.** One project built this exact idea on GitHub Pages and stopped at read-only, Chromium-only, small repositories. ([§5](#5-precedents))
- **Feature by feature:** review of a main checkout is possible with limits; almost everything else is degraded or impossible. ([§6](#6-feature-by-feature))
- **The frontend is ready for another backend if one is ever wanted.** The demo already proves the interface runs unchanged against a different backend. The cost is the backend, not the interface. ([§1.2](#12-the-seam-that-already-exists))
- **Every popular tool in this space pairs a browser interface with a process on the user's machine.** Static pages that open local repositories have almost no following. ([§12.1](#121-how-existing-web-git-tools-reach-a-repository))
- **The closest creative route lets real `git` do the reading.** A read-only snapshot script run through Git's own shell hands the page everything it needs to show a review. It delivers 7 of the 16 feature rows fully and 8 partly. ([§12.3](#123-the-route-that-gets-closest-git-is-the-helper))

---

## 1. What the app needs from the machine

A code inventory read the 55 Tauri commands in `src-tauri/src/lib.rs`, the modules beside it and `crates/getcontext-core`.

### 1.1 Needs by feature

| Feature | What it needs | Class |
|---|---|---|
| Discovery, live updates, Recent work | Walk parent folders; `git worktree list`, `status`, `for-each-ref`, `log`; a recursive file watcher that keeps running | Read local files, start `git`, OS watcher |
| Review (uncommitted work and commits) | `status --porcelain=v2`, `diff` with `--find-renames=50% -l1000`, `cat-file`, `check-attr` plus `hash-object --path` so a working file's ID equals Git's after line-ending conversion | Read local files, start `git` |
| Review marks and notes | SQLite; marks keyed by a hash of path, kind and before/after blob IDs | Local storage (portable) |
| Notes to one prompt | Clipboard | Already the standard web clipboard API |
| Commit, undo | Writes `.git/index` through an `index.lock` it creates, then `git commit`, which runs hooks and signing | Write local files, start `git` |
| Fetch, pull, push, clone | `git` with the user's credential helper or SSH agent | Start `git`, network through `git` |
| Pull requests | `gh` | Start a program |
| AI drafts and review | `claude`, `codex` or `opencode` CLIs, or HTTPS to OpenAI or DeepSeek with a key from Windows Credential Manager | Start a program, or OS credential store plus HTTPS |
| Open in editor, terminal, Explorer | Start the program with an absolute path | Start a program |
| Cleanup | NTFS handle-based deletion that never follows junctions, job objects, registry, `git worktree`, `for-each-ref --merged` | Read, write, start `git`, OS services |

Roughly 36 distinct `git` subcommands are in use. The safety rules in [HANDOFF §7.1](../../HANDOFF.md) rest on *how* `git` is started, not on Git itself: background reads run with optional locks off inside a job object that allows one process, so hooks, filters and credential helpers cannot run; writes refuse to proceed while lock files or unfinished operations exist. A browser has no equivalent of any of this.

### 1.2 The seam that already exists

The interface talks to its backend through eight TypeScript client interfaces (about 56 to 59 methods), and `invoke` appears only in the seven client modules. The live demo is a complete second backend: `demo/backend.ts` (718 lines) answers every command from memory, and the interface runs unchanged. Five operations stream (clone, scan, Recent work, cleanup scan, cleanup apply), one event is pushed (`git-invalidated`), and four commands return binary payloads. A third backend would implement those same interfaces.

So the interface is not the obstacle. Whatever stands behind it has to produce what the real `git` produces, and that is the whole problem.

Sizes, for scale: about 24,300 lines of Rust in the core and 7,500 in `src-tauri` (267 tests), against 9,250 lines of TypeScript and Svelte.

## 2. Local repositories from a browser tab

### 2.1 Which browsers

| Browser | Read and write a picked folder (`showDirectoryPicker`) | Evidence |
|---|---|---|
| Chrome, Edge, Opera (desktop) | Yes, since Chrome 86 | MDN compatibility data; caniuse puts it at about 30% of all users |
| Firefox | **No.** Mozilla's position is "negative" | [mozilla/standards-positions#154](https://github.com/mozilla/standards-positions/issues/154) |
| Safari, including iPad | **No.** WebKit's position is "oppose": it sees no safe way to grant write access | [WebKit/standards-positions#28](https://github.com/WebKit/standards-positions/issues/28) |
| Brave | Behind a flag | Chrome's documentation |

In Chrome, access lasts until the last tab closes, unless the user chooses "Allow on every visit" (Chrome 122 and later), once per folder.

### 2.2 The folders Chrome refuses

Read from the Chromium source at the Chrome 160 stable commit ([`chrome_file_system_access_permission_context.cc`](https://chromium.googlesource.com/chromium/src/+/5a8465c2f0d8a642643ed08b19b7070c354b5cad/chrome/browser/file_system_access/chrome_file_system_access_permission_context.cc)) by a researcher and again by the fact-checker:

- **The home folder, Desktop, Documents and Downloads** cannot be picked. Their subfolders can.
- **Any folder that contains a blocked folder** is refused. That rules out `C:\`, `C:\Users` and any "pick everything once" choice. A data drive with nothing blocked on it is probably allowed (inferred from the source, not tested).
- **Every dot-folder directly under home, with everything inside it, is blocked for reading as well as writing.** This landed on 2026-11-04 and reached stable in Chrome 159 on 2026-11-24. Its commit message names coding-agent settings as a motivation. It covers `~/.codex`, `~/.t3`, `~/.ssh`, `~/.gnupg` and `~/.config`.
- **Program Files, Windows and AppData** are blocked, so the system Git config in `C:\Program Files\Git\etc\gitconfig` is unreadable.
- Junctions and symlinks are resolved before the check, so a link into a blocked folder is refused too.

What this means for agent worktrees:

| Tool | Where its worktrees live | A page can read them |
|---|---|---|
| Codex | `~/.codex/worktrees` (29 on this PC) | **No** |
| T3 Code | `~/.t3/worktrees` (20 on this PC) | **No** |
| Claude Code | `<repository>/.claude/worktrees` | Yes, as part of the repository's folder |
| Any tool, worktree in a normal project folder | For example under `C:\Programming_Files` | Yes |

A page also never learns an absolute path. A worktree's `.git` file holds an absolute pointer to the main repository, and the page can only use it by matching text against folders the user happened to pick.

Whether Edge applies the same list could not be verified, because that part of Edge is closed source.

### 2.3 Writing inside `.git`

Since the Chrome 156 branch, a page can write only an allowlist inside `.git`: `objects/`, `refs/`, `logs/`, `reftable/`, and the files `index`, `HEAD`, `packed-refs`, `ORIG_HEAD`, `FETCH_HEAD`, the merge files and `COMMIT_EDITMSG` (with their `.lock` forms). Everything else is refused, including `config`, `hooks/`, `info/` and `worktrees/`. The source comment says the allowlist exists so that web Git clients keep working.

Consequences:

| Action | From a page in Chrome |
|---|---|
| Commit on the main checkout's current branch | Possible |
| **Stage or commit in a linked worktree** | **Blocked.** Its index, HEAD and reflog are in `.git/worktrees/<name>/` (inferred from the source by the fact-checker, not tested in a browser) |
| Create, remove or prune a worktree | Blocked |
| Set an upstream, or delete a branch that has config entries | Blocked (`.git/config`) |
| Honor Git's lock files | Not possible. The web API has no exclusive create, so two writers race and the last one wins (recalled, not re-read in the specification) |
| Run hooks, sign with the user's key | Not possible. No processes, and `~/.ssh` and `~/.gnupg` are blocked |
| Read `user.name` and `user.email` from the global config | Not possible |

Most parallel agent work happens in linked worktrees, so the commit that can be made from a page is the one this app's users need least.

### 2.4 Git engines that run in a browser

| Engine | State | Fit |
|---|---|---|
| **isomorphic-git** (JavaScript) | Very active; a release on the day of this research | The only one that works on a picked folder today. Gaps confirmed in its source: does not follow `commondir`, so **linked worktrees cannot be read**; no rename detection; index versions 2 and 3 only; no multi-pack index, commit graph, SHA-256, LFS or filters; reads only `.git/config`; loads each whole packfile into memory; no text diff API |
| **wasm-git** (libgit2 compiled to WebAssembly) | Maintained | libgit2 itself has `commondir`, index v4, multi-pack index and rename detection. But wasm-git stores repositories only in memory or browser-private storage. Nobody has published the layer that would connect it to a user-picked folder |
| **gitoxide** | Very active | Upstream tests only its HTTP crate in a browser. One thesis project runs it on an in-memory copy of a picked folder's `.git` ([§12.2](#122-techniques-the-first-pass-missed)) |
| **Real `git` compiled to WebAssembly** | None maintained | — |
| Linux emulators in the tab (CheerpX, v86, container2wasm) | Exist | Run real `git` on a virtual disk, not on the user's folder |

Two findings matter beyond the feature gaps.

**Line endings.** This PC sets `core.autocrlf=true` in the system Git config, which a page cannot read. A page's idea of "changed" may therefore differ from `git status` for files with CRLF endings. This app's review marks depend on blob IDs matching Git's exactly ([§1.1](#11-needs-by-feature)). This is reasoned from the source, not tested.

**A "read-only" viewer writes.** isomorphic-git's status updates `.git/index` when it finds stale entries, and its lock is commented out in the source. The browser does not expose the timestamps and file IDs that Git's stale check compares, so every file is likely to look stale on every pass. A viewer built the obvious way is therefore a background writer racing the agents, with no lock. That breaks [HANDOFF §7.1](../../HANDOFF.md). It can be avoided with a read-only file adapter and a private cache. No researcher caught this; the fact-checker did. The second pass found two published answers: an in-memory copy for reads and a guarded commit routine for writes ([§12.2](#122-techniques-the-first-pass-missed)).

### 2.5 Scanning and watching

- **Scanning.** Finding repositories means listing every folder through an asynchronous call per entry. No measurement exists in any primary source. The one figure in circulation, "about 100 times slower than native", is a heading in a blog post with no measurement behind it. This repository alone has 36,282 files in 5,032 folders.
- **Watching.** `FileSystemObserver` shipped in Chrome 133. It is Chromium-only and not part of any standard, and it can report "unknown" changes that force a full rescan. It stops when the tab closes.
- **Background.** A page cannot keep watching after its tab closes. The work list would be current only while the tab is open, and only for folders the user picked.

### 2.6 Network Git

Checked with `curl` twice, with a GitHub Pages origin:

| Host | Smart HTTP (`info/refs`, `git-upload-pack`) |
|---|---|
| github.com | No CORS headers; preflight returns 405 |
| gitlab.com | No CORS headers |
| bitbucket.org | No CORS headers; preflight returns 405 |

A page therefore cannot fetch, push or clone. A CORS proxy fixes it, but a proxy is a server that someone runs and that sees the user's credentials and repository traffic. SSH remotes are impossible: pages have no raw sockets.

### 2.7 The other way in: the upload folder picker

The fact-checker found a route the researchers had dismissed. `<input type="file" webkitdirectory>` works in Firefox, Safari and iOS Safari 18.4 and later, and Firefox's source has no hidden-file filter, so `.git` is included. In Chrome this picker appears not to apply the blocklist at all (inferred from the source, not tested).

It is a much weaker tool: a read-only, one-time snapshot that lists every file up front, including `node_modules`, and cannot be saved between visits. It makes "look at this folder once" possible in every browser. It does not make an app.

## 3. A version that never touches the disk

### 3.1 Signing in to GitHub

| Route | Works from a static page | Why |
|---|---|---|
| OAuth web flow, with or without PKCE | **No** | GitHub's documentation lists the client secret as required even with PKCE; staff confirmed it in [discussion #15752](https://github.com/orgs/community/discussions/15752) |
| GitHub's planned single-page-app support | **No** | [Roadmap #1153](https://github.com/github/roadmap/issues/1153) was moved to **Paused** on 2026-08-13 |
| Device flow | **No** | The endpoints send no CORS headers; the documentation says preflight is not supported (curl, twice) |
| User pastes a fine-grained personal access token | Yes | One user or organization per token; organizations may require approval; cannot call the Checks API |
| A small auth proxy (for example a Cloudflare Worker) | Yes | It is a server we would run, and it would see every user's token |

GitLab is the exception: it supports sign-in from a page properly (PKCE without a secret, CORS on its token endpoint).

### 3.2 What the GitHub API allows

`api.github.com` accepts browser calls for both REST and GraphQL, reads and writes (curl, twice). The limits that matter:

- 5,000 requests per hour; conditional requests answered with 304 are free.
- Comparing two refs returns at most 300 files and 250 commits. A pull request's diff is capped at 20,000 lines or 1 MB.
- `createCommitOnBranch` can commit whole files without Git.
- "Recent work across all my repositories" takes about 3 to 10 GraphQL calls, **for pushed work only**.

### 3.3 Where the work actually is

Local agents (Claude Code, Codex, Cursor, T3 Code) leave uncommitted edits in local worktrees. No hosted service can see them. That is the case this app exists for ([PROPOSAL](../PROPOSAL.md)), and a disk-blind page loses it completely.

Cloud agents push branches and open pull requests, and each now has its own review screen:

- Claude Code on the web lets you comment on diff lines and send the comments to Claude. That is the notes-to-prompt loop already, for Claude only.
- GitHub's pull request view resets "Viewed" when a file changes, and GitHub's agent pages span Copilot, Claude and Codex.
- Copilot, Cursor, Jules and Devin each have their own diff and pull request views.

What remains unserved is one queue across all agents and repositories, with notes turned into one prompt. FEATURES already places that in the desktop app: [§1.9, pull requests from cloud agents (v1.2)](../FEATURES.md), through `gh`, where sign-in is already solved.

### 3.4 AI from a page

| Route | From a static page |
|---|---|
| Claude Code, Codex and OpenCode CLIs (the user's subscription) | **Impossible.** No processes |
| Anthropic API with the user's key | Works, only with the header `anthropic-dangerous-direct-browser-access` |
| OpenAI, DeepSeek, Gemini, OpenRouter with the user's key | Work |
| Chrome's built-in model (Prompt API) | Desktop Chrome only, with heavy hardware requirements; quality for commit messages unknown |

Users would pay per token on an API account instead of using a subscription they already have. Anthropic, OpenAI and Google all warn against keeping keys in browser code.

### 3.5 Secrets and saved data

- **No OS credential store.** A key or token kept by a page can be used by any script that runs on the page's origin, including a compromised dependency. Encryption keys that cannot be exported do not stop that script. This conflicts with the rule that API keys live only in the OS credential store ([AGENTS.md](../../AGENTS.md)).
- **Shared origin.** Every GitHub Pages project of one account is served from the same `<owner>.github.io` origin, so the owner's other Pages sites, including today's landing page and demo, could read this app's stored tokens. A version that holds any secret would need its own domain.
- **No response headers.** Pages cannot send a Content Security Policy header or the isolation headers some WebAssembly features need.
- **Review marks and notes are fragile.** SQLite runs in the browser, but browsers delete a site's storage all at once under disk pressure, Safari deletes it after seven days without a visit, and nothing syncs between browsers or machines.

## 4. Just past "nothing to download"

**A page plus a local helper.** The helper is a native download, so the premise is already gone. Compared with today's installer (5.0 MB) it adds a browser permission prompt for local network access (Chrome 142 and later, Firefox 153 and later), a pairing step, an attack surface to secure against other websites, and two release trains that can drift apart. It does not work in Safari at all: the WebKit bug is open, and a WebKit engineer wrote that they want fewer connections to localhost, not more. T3 Code, which has this exact shape, does not let its hosted page call localhost; it uses a relay. Verdict: worse than the installer for the same user.

**Real Git inside the tab.** WebContainers do not run native `git`, hold files only in memory, need headers GitHub Pages cannot send, and require a paid licence for commercial use. Linux emulators run real `git` on a virtual disk. None can work on the user's actual folder.

**Installing the page as an app (PWA).** Adds file handlers, badges and a window. It adds no processes, no file access beyond what the page had, and no credential store.

**Isolated Web Apps.** These get raw sockets, but they are limited to managed ChromeOS devices and selected partners. A hobby project cannot ship one to Windows or macOS users, and it is an install anyway.

## 5. Precedents

| Project | Shape | Works on a local repository |
|---|---|---|
| vscode.dev | Static page, folder picker | Opens the folder, but Source Control does not work: VS Code's Git extension has no browser build. Microsoft uses remote APIs instead |
| github.dev, Codespaces, code-server, gitkraken.dev | Server or cloud | Not local |
| ungit, Ingit, `git instaweb`, T3 Code | A local server with a browser interface | Yes, through real `git`. All need a local process |
| [Duff](https://github.com/chigichan24/duff) | Static page on GitHub Pages, folder picker plus isomorphic-git, built to review AI agent changes across repositories | Read-only status, diffs and history. Chromium only. Its author says large repositories are impractical |
| difit, tuicr, plannotator | Local commands that review a diff and copy notes as one prompt | Yes, locally. 3,000 to 17,000 stars each |

Two readings. First, nobody with resources has shipped a Git client for local repositories as a static page; Microsoft chose not to. Second, "review the agent's diff and send notes back as one prompt" is wanted, and people take it as a local tool next to the agent. The hosted, no-install versions of that idea have no visible following, though star counts for unpromoted projects are weak evidence.

## 6. Feature by feature

For a static page with no server and nothing installed. "Chromium" means Chrome and Edge only.

| Feature | On a static page | The limit |
|---|---|---|
| See the interface with sample data | **Yes, every browser** | This is the live demo, already built |
| Add a parent folder and discover repositories | Chromium, degraded | One pick per folder; not home or a drive with system folders; speed unmeasured |
| List agent worktrees | **Mostly no** | Codex and T3 worktrees are unreadable; no maintained engine reads linked worktrees |
| Live updates and Recent work | Chromium, while the tab is open | Nothing runs after the tab closes |
| Review a main checkout's changes | Chromium, with limits | Line-ending and rename differences from real Git; needs a read-only adapter to be safe |
| Review a linked worktree's changes | **No, today** | Needs an engine that follows `commondir` |
| Review marks, notes, one copied prompt | **Yes, every browser** | Stored in the browser; can be evicted; no sync |
| Commit in the main checkout | Chromium, unsafe | No lock, no hooks, no signing, no global identity |
| Commit in a linked worktree | **No** | Chrome blocks the write |
| Fetch, pull, push, clone | **No** | No CORS on Git hosts; no SSH |
| Pull requests | Only with a pasted token | No serverless sign-in to GitHub |
| AI drafts and review through the CLIs | **No** | No processes |
| AI drafts with an API key | Yes, weaker | Per-token billing; key in browser storage |
| Open in editor, terminal, Explorer | **No** | No processes and no absolute paths |
| Cleanup of worktrees and branches | **No** | Blocked writes, unreadable folders, no safe deletion |
| Firefox and Safari | Sample data, or a one-time read-only folder snapshot | No folder API |

## 7. The challenge round

### 7.1 Fact-check

The fact-checker re-read the sources and repeated the `curl` checks. The verdict held, and several limits turned out stronger than first reported. What it corrected:

| First report said | Corrected to |
|---|---|
| Worktrees under `~/.claude` are blocked | Wrong. Claude Code keeps worktrees inside the repository, where a page can read them. Codex and T3 are the blocked ones |
| Commit on the current branch works | Only in the main checkout. Linked worktrees are write-blocked |
| Firefox and Safari cannot read a folder at all | Overstated. The upload folder picker gives a read-only snapshot, `.git` included ([§2.7](#27-the-other-way-in-the-upload-folder-picker)) |
| Any drive root is refused | Overstated. Only roots that contain a blocked folder |
| No engine removes isomorphic-git's limits | Understated. libgit2 has the features; the missing piece is glue to a picked folder, which is engineering, not research |
| Cleanup on the web would lose the Recycle Bin | Not a difference. The desktop app removes worktrees permanently too ([§10](#10-side-findings-in-this-repository)) |
| File access is about 100 times slower | Unmeasured. A blog heading |
| A read-only subset is 4 to 8 weeks; a second backend costs 25 to 40% extra upkeep | One researcher's judgement, with nothing to compare against |
| A read-only viewer needs write permission | The real issue is safety: it writes the index with no lock ([§2.4](#24-git-engines-that-run-in-a-browser)) |

It also noted the direction of travel: Chrome tightened folder access around developer files twice in 2026, and WebKit opposes localhost access. A web edition would be a bet against where browsers are heading.

### 7.2 The best case for the web

The advocate was asked a better question than "can the whole app be a website?": what is the most useful thing this product could put on a static page, and is it worth a solo maintainer's time? Nine candidates, ranked:

| # | Candidate | Verdict |
|---|---|---|
| 1 | Use the existing demo for first-use tests with real people | Free. The open participant checks in [CONCERNS §1](../CONCERNS.md) could send people a link instead of an installer. Tests orientation and clutter, not native behavior |
| 2 | Keep the landing page and demo as they are | The default |
| 3 | **Paste or drop a diff into the demo**: review it in the real interface, write notes, copy one prompt | Worth a free demand test after the first release |
| 4 | Open a public pull request URL in the demo | Only if asked for, after 3 |
| 5 | A static page that shows a review exported from the desktop app | Only if asked for |
| 6 | A pushed-work review page with a pasted GitHub token | Not on the web. It is FEATURES §1.9 in the desktop app |
| 7 | "Try it on your own repository" with the folder picker | No |
| 8 | A phone companion | No. The repositories are not on the phone; this is [research 11](11-remote-environments.md), deferred |
| 9 | A page plus a local helper | No ([§4](#4-just-past-nothing-to-download)) |

**Candidate 3 in detail.** `git diff main > review.patch`, drop the file on the page, and the real Review opens on it. It needs no folder access, no token and no network, so it works in every browser and on a phone, and none of the blockers in §2 and §3 apply. Marks could still follow file versions, because a diff's `index` lines carry blob IDs. The advocate's estimate is one to two weeks (a judgement), as a third in-memory backend plus a "diff only" mode that hides History, Files, Commit and Open in.

Against it: `git diff` leaves out untracked files, and agents create many. It shows one diff at a time with no live updates, which is the least impressive version of the product and hides its actual pitch. It invites comparison with difit and tuicr, which do the same thing live and locally. And every later change to Review would need checking in three modes.

**Where the two challengers disagreed.** The fact-checker proposed candidate 7 as a cheap way into the installer. The advocate ranked it "no". The advocate's side is stronger: it is Chromium-only, cannot show Codex or T3 worktrees, needs a custom read-only adapter to be safe, and depends on an API that Chrome narrowed twice this year. Candidate 3 reaches the same visitor in every browser with none of those risks.

## 8. Recommendation

1. **Do not build a web version of the app.** It cannot do the app's job, and the parts it could do are the parts users need least.
2. **Keep the landing page and the live demo as the web presence.** They are the web's real use here: the actual interface, in any browser, with nothing installed.
3. **Do not build a page that holds a token or key** on the current `github.io` origin, for the shared-origin reason in [§3.5](#35-secrets-and-saved-data).
4. **Cloud-agent pull requests stay in the desktop app** (FEATURES §1.9), where `gh` already handles sign-in.
5. **After the first release, optionally test demand for reviewing your own work in the browser** before writing any code: one line under the demo button linking to a GitHub Discussion where visitors can vote. Build it only if people outside the owner's circle ask for it. Before the first release there is nothing to convert visitors to, so the test would measure curiosity only.
6. **If it is built, build the snapshot route, not paste-a-diff** ([§12.3](#123-the-route-that-gets-closest-git-is-the-helper)). It does everything the paste mode does and also covers untracked files, every worktree and exact blob IDs. A [throwaway prototype](../spikes/web-snapshot/README.md) has shown it works end to end on this PC's own repositories.
7. **Keep `npx` in mind as a way to distribute the real app** once the macOS and Linux port exists ([§12.4](#124-other-routes-judged)). It is a download, not a web version.

**The strongest argument against this recommendation.** The app launches on Windows only, and many developers who run several agents are on macOS (a guess, not measured). A paste mode would let them try the real Review on their own code now. The answer is that the same weeks spent on the macOS build serve those users fully, and a paste mode competes where the local tools are strongest. The argument wins if the macOS build turns out to be many months away, which is plausible: 26 files in the core use Windows-only APIs.

**The FEATURES §6 test, for a full web version:**

1. Does it help the human see, understand or accept what an agent did? **Less than the desktop app**, because it cannot see most agent worktrees.
2. Does it hand control back to the agent? Yes; copying a prompt works anywhere.
3. Does it make the app a place where work happens? No.
4. Does it need a model call, an API key, or AI without a click? **It forces API keys**, because the subscription routes cannot run.
5. Would a GitHub Desktop user understand it without a tutorial? **No.** Per-folder permission prompts, folders that silently cannot be picked, and a pasted token are all setup the desktop app does not have.
6. Does it add an always-visible control? Permission and reconnect prompts, yes.

## 9. What would change this answer

Re-check these before reopening the question. Several will go stale.

- **GitHub ships sign-in for single-page apps** (roadmap #1153 leaves Paused) and adds CORS to its token endpoint. That removes the pasted token, not the disk problem.
- **Chrome reverses direction** on home dot-folders and `.git/worktrees` writes, or Firefox or Safari ship folder access. Both are unlikely on current statements.
- **Someone publishes libgit2 or gitoxide in WebAssembly with a backend for user-picked folders.** That would close most of the correctness gaps in §2.4.
- **Agent tools stop keeping worktrees in home dot-folders.**
- **Strangers ask for it.** No request for a no-install web Git client for local repositories was found.
- **Remote repositories ([research 11](11-remote-environments.md)) are revived.** Then the shape that works is the interface served by a process on the machine that has the repositories, as T3 Code does. That is a server, not GitHub Pages.

One cheap measurement would replace the largest unknown: a one-day Chrome benchmark of status on this repository through the folder API with a read-only adapter, cold and warm.

## 10. Side findings in this repository

The code inventory noticed four places where the docs and the code differ. They are outside this spike and were not investigated further.

- [FEATURES §4](../FEATURES.md) lists Discard to the Recycle Bin as v1. No Discard command exists in the command list.
- Cleanup removes worktrees permanently, file by file, not to the Recycle Bin.
- HANDOFF §6 describes a persistent `cat-file --batch` process. The code starts `cat-file` once per request.
- FEATURES §1.6 describes detecting the agent from commit trailers. Agent labels come only from path and branch prefixes.

## 11. Not verified

- **Nothing was run in a browser.** The worktree commit block, the upload picker skipping Chrome's blocklist and the data-drive exception are read from source code, not observed.
- Speed of the folder API on a real repository. No measurement exists anywhere we looked.
- Whether Edge applies Chrome's folder blocklist.
- That the web API lacks exclusive file creation (recalled, not re-read).
- How real `git` treats an index written by isomorphic-git, and whether status differs under a system-level `core.autocrlf`.
- Every effort estimate in this document. They are judgements.
- How many of the app's likely users are on macOS, and whether anyone wants a paste-a-diff mode.

From the second pass:

- The snapshot route beyond its [prototype](../spikes/web-snapshot/README.md), which ran end to end in one Chromium browser on Windows. Firefox, Safari, a phone, macOS and Linux were not run.
- Whether a URL with a fragment enters browser history or history sync before the page clears it.
- Snapshot cost on macOS and Linux, and with Git LFS filters.
- The single-file build size, and whether the diff viewer's workers run from a local file.
- Whether a VS Code web extension can read `.git` in a locally opened folder, and whether a browser extension's device-flow sign-in and CORS-free Git requests work in practice.
- That npm-installed programs avoid the SmartScreen and Gatekeeper warnings.
- Whether the Rust core compiles to WebAssembly.

## 12. Second pass: how web Git tools do it, and creative routes

### 12.1 How existing web Git tools reach a repository

A survey of about 35 tools found 30 distinct mechanisms. Useful browser Git tools with no install exist in three narrow shapes, and none can review an agent's local worktrees:

| Shape | Examples | How they reach the repository |
|---|---|---|
| Editors that commit to a repository from a static page | Decap CMS (19.5k stars), Sveltia CMS (3.2k), TeXbrain (208) | The GitHub API with a pasted token or a sign-in server someone runs; GitLab needs no server. TeXbrain also works on a picked folder and pushes through the public `cors.isomorphic-git.org` proxy, which sees the token |
| Read-only browsers of hosted repositories | github1s (23.3k), github.dev, vscode.dev | The host's API |
| Learning tools and sandboxes | Learn Git Branching (34.3k), GIT Web Terminal, bolt.diy | A repository kept in browser storage, or a simulation |

Where the users are tells the rest of the story:

| Tool | Stars | Shape |
|---|---|---|
| T3 Code | 99.7k | A local server, with a hosted page reached through a relay or Tailscale |
| Vibe Kanban | 29k | `npx`, local server, browser interface |
| Happy | 25k | A local process with an end-to-end encrypted relay to phone and web |
| Plannotator | 17k | Opened by an agent plugin; local server |
| CloudCLI | 15k | `npx`, local server |
| Duff, WasmOcular | 0 and 2 | Static pages that open a local repository |

People want a browser interface for this job. They take it with a process on their own machine behind it. Star counts are weak evidence for small unpromoted projects, but the gap here is four orders of magnitude.

### 12.2 Techniques the first pass missed

| Technique | Who does it | What it changes |
|---|---|---|
| **A guarded commit from a page.** Create `index.lock` first; refuse linked worktrees, unknown repository formats, a missing identity, changes the user already staged and unfinished merges; check HEAD did not move before updating the branch | Sveltia CMS (added 2026-10-13) | Answers most of the lock worry in [§2.3](#23-writing-inside-git), for the main checkout only. The lock is checked and then created, so a small race remains |
| **Read an in-memory copy of `.git` with a real Git library** | WasmOcular (gitoxide compiled to WebAssembly) | Reads match real Git, and nothing writes to the user's `.git`. Costs copy time and memory, goes stale at once, and is still subject to Chrome's blocked folders |
| **Borrow vscode.dev's GitHub sign-in.** A VS Code web extension asks the built-in GitHub provider for a token; the code exchange goes through a proxy Microsoft runs | GitHub Pull Requests extension | Solves [§3.1](#31-signing-in-to-github) with no server of ours, for pushed work, at the price of becoming a VS Code extension. Read from VS Code's source; not run |
| **A browser extension.** Host permissions allow requests without CORS, so Git over HTTPS needs no proxy and GitHub's device flow needs only a client ID | Refined GitHub, Gitako (for API calls) | Removes both network blockers of [§2.6](#26-network-git) and §3.1. It is an install with store review, adds nothing on the disk side, and is untested for Git traffic |
| **Put the review in the link.** Small reviews are compressed into the URL fragment, which is never sent to a server; large ones are encrypted and uploaded | Plannotator | A local tool can hand a review to a static page that has access to nothing |
| **A user interface inside the agent** (MCP Apps, an official MCP extension since 2026-01-26) | Claude, ChatGPT and other hosts | A review could appear inside the agent's own window, backed by a local MCP server. Host support is uneven |

One "already installed" route does not exist: Git for Windows 2.56 ships no `git instaweb` and no gitweb.

### 12.3 The route that gets closest: Git is the helper

The first pass asked the browser to be Git, and every blocker in §2 follows from that. The inventor reversed it: **the real `git` on the user's machine does all the reading, and the page only displays.**

**Why nothing new needs installing.** A Git alias that starts with `!` runs through the shell that ships inside Git, on Windows too. That shell has `find`, `sed`, `gzip` and `base64`. So a short read-only script runs anywhere Git does, from PowerShell, cmd, bash or zsh. Two of the experiments were repeated for this document: with only Git's `cmd` folder on the path and no `sh` command available, an alias ran a pipeline through `gzip` and `base64`; and `git diff --no-index --full-index` reported the same blob ID as `git hash-object --path` for a file in this repository under the system `core.autocrlf=true`.

**How it works.**

1. A script of about 40 lines walks the parent folders, asks each repository for its worktrees (`git worktree list`), and for each one with changes writes its status, its diff against HEAD with full blob IDs, and a diff for each untracked file. It uses the same read-only flags as the app ([§1.1](#11-needs-by-feature)).
2. The snapshot goes to the hosted page through the URL fragment, a paste or a dropped file.
3. The page is today's interface over a third backend that reads the snapshot, the same way the demo reads sample data ([§1.2](#12-the-seam-that-already-exists)).

**What the experiments showed** (real `git` 2.56; Chromium 159, Firefox 159 and WebKit 27.2 driven by Playwright):

| Question | Result |
|---|---|
| Can it see the worktrees Chrome hides? | Yes. Of 253 worktrees registered by repositories under `C:\Programming_Files`, 92 were in `~/.codex` and `~/.t3`, and the script read them all |
| Do review marks still follow file versions? | Yes. Blob IDs come from real Git, for untracked files too, with nothing written. The line-ending worry of [§2.4](#24-git-engines-that-run-in-a-browser) disappears |
| How big is a snapshot? | This repository: 213 KB, 68 KB compressed, in 5.3 s. The median worktree is 190 bytes. One worktree with generated files produced 104 MB, so the script needs size limits |
| How long does a full scan take? | 4 min 45 s for all 253 worktrees with the unoptimized prototype |
| How much fits in a link? | Chromium 2 MB, Firefox 1 MB, WebKit at least 3 MB, which is roughly 2.5 to 5 MB of diff text after compression. Paste and drop have no practical limit |
| Does the hand-off work end to end? | Yes, in all three engines: compress, encode, open the page from a small local file, decompress in the page, then clear the fragment |

**What it delivers,** against the 16 rows of [§6](#6-feature-by-feature):

| | Rows |
|---|---|
| Fully (7) | The interface; discovery; agent worktrees, including Codex and T3; review of a main checkout; review of a linked worktree; marks, notes and the copied prompt; Firefox, Safari and phones |
| Partly (8) | Live updates (run it again, or let an agent hook rerun it); commit in main and linked worktrees, push, pull requests and cleanup as commands to copy; AI by asking the agent; open in editor through `vscode://` links, which work because the snapshot carries absolute paths |
| Not at all | Any one-click action that writes |

**Making it one command.** The script can ship as an Agent Skill or a Claude Code plugin, so the user types `/review` in the agent they already run. Claude Code and Codex both document hooks that fire when a turn ends, so a hook could regenerate the snapshot and give near-live updates. A hook is a lasting change to the user's agent settings and would need an explicit opt-in.

**Safer copied commits.** The snapshot records the blob ID the user reviewed for each file. A copied commit command can check each file still has that ID and refuse if not, so it commits exactly what was reviewed.

**What is wrong with it.**

- **It is the review half only.** Copy, switch window, paste replaces one click, and the picture is a snapshot, not live.
- **A third backend can drift.** Its parser would be TypeScript, not the Rust core, and every later change to Review must work in three modes.
- **The page sees the code.** It is served from GitHub Pages, so a compromised deploy could read a snapshot. A content security policy in the page can block network requests but not every leak. The desktop app has no such exposure.
- **Weaker isolation.** The script cannot use the job object the app uses, so filters such as Git LFS's can still run while Git hashes files.
- **It competes with difit, tuicr and Plannotator,** which are live and local. Its difference is every repository and worktree at once, in any browser, with nothing but Git.
- **It is not literally "nothing".** The user pastes a command or installs a skill.

The inventor's estimate is 4 to 6 weeks for a useful version. That is a judgement.

**Prototype (2026-12-14).** A [throwaway prototype](../spikes/web-snapshot/README.md) ran the route end to end on this PC, in the app's built-in Chromium pane only:

| Check | Result |
|---|---|
| One repository through the link | Script 2.9 s, link page under 100 kB, the real interface showing the real uncommitted work |
| A worktree in `~/.t3` | Shown and reviewable |
| Review marks across snapshots | A reviewed file stayed reviewed in a fresh snapshot, and came back as changed after it was edited |
| The whole projects folder (80 repositories, 166 worktrees) | 99 s to scan, 21.5 MB, parsed by the page in 3.6 s. Without size limits the same scan was 130 MB |

It needed no change to the interface. It also showed three things a real version must do differently: carry Git's own patches, not whole files; treat size and age limits as part of the design; and hide or replace the write buttons, which in the prototype are the demo's and change nothing on disk.

### 12.4 Other routes, judged

| Route | Verdict | Why |
|---|---|---|
| **`npx getcontext`**: the Rust core as per-platform npm packages serving the interface on localhost, the way Claude Code and Codex ship | Promising as distribution, not a web version | Nearly the whole app on three platforms with no installer. It is a download of this product, needs Node, and needs the macOS and Linux port first (the Windows-only files noted in [§8](#8-recommendation)) |
| A single `review.html` opened from disk that reloads a data file a hook rewrites | Niche | Near-live with no server; polling worked in all three engines. The user needs that file on disk, and the app must be built as one file |
| A hosted page watching a snapshot folder through the folder API | Niche | Chromium only, but it avoids every blocker in §2 because the page reads only files Git wrote. Not tested |
| A VS Code or Cursor extension hosting the interface | Niche | Works on three platforms at once, but it is an install and makes the product a VS Code extension, against its pitch |
| The interface inside the agent (MCP Apps) | Niche | Host support is uneven, and it still needs a local server |
| A share link carrying a review to a teammate or a phone | Niche | A different product; nobody has asked |
| The desktop app serving a phone over WebRTC or a relay | Not now | This is [research 11](11-remote-environments.md), deferred. The snapshot script run over `ssh` is a cheaper version of the same need, with nothing installed on either machine |
| `git bundle` loaded into an in-browser engine | No | Even the careful way to bundle uncommitted work rewrote a pack file's timestamp in the user's repository. Text diffs already carry exact IDs |
| Work-in-progress refs pushed to GitHub so the API can see uncommitted work | No | It pushes unreviewed agent work, possibly secrets, and that is effectively permanent |
| GitHub Actions or Gists as a backend | No | 30 to 60 seconds per action, and pushed work only |
| A browser extension reading local files | No | It gets around a block Chrome added on purpose |
| `git daemon` or `git http-backend` behind a page | No | No CORS, and a browser permission prompt |
| Review notes stored in Git notes for sync | No | It writes into the user's repositories |

### 12.5 What the second pass changes

- **The answer to the question as asked stays no.** No route found gives the whole app with nothing installed.
- **A web review edition is feasible in a way the first pass did not see,** and it removes the first pass's hardest blockers: hidden worktrees, linked worktrees, line endings, browser support and the index race.
- **It is still a judgement call whether to build it.** The evidence says people take this job with a local process behind it, and the desktop app already is one. The route matters most as a way to reach macOS and Linux users before native builds exist.
- **Three first-pass statements were too strong** and are corrected in place: that gitoxide runs only its HTTP crate in a browser, that no ready-made safe approach exists, and that paste-a-diff was the best small idea.

## Sources

Read on 2026-12-13 unless noted. The agents' full reports were working files and are not kept in the repository.

**Browser folder access**
- Chromium blocklist and `.git` allowlist at the Chrome 160 stable commit: [permission context](https://chromium.googlesource.com/chromium/src/+/5a8465c2f0d8a642643ed08b19b7070c354b5cad/chrome/browser/file_system_access/chrome_file_system_access_permission_context.cc), [feature flags](https://chromium.googlesource.com/chromium/src/+/5a8465c2f0d8a642643ed08b19b7070c354b5cad/chrome/browser/file_system_access/file_system_access_features.cc); the home dot-folder commit is `7cdaeeeed73b` (2026-11-04)
- [MDN `showDirectoryPicker`](https://developer.mozilla.org/en-US/docs/Web/API/Window/showDirectoryPicker) · [caniuse](https://caniuse.com/native-filesystem-api) · [WHATWG File System](https://fs.spec.whatwg.org/)
- [Mozilla position](https://github.com/mozilla/standards-positions/issues/154) · [WebKit position](https://github.com/WebKit/standards-positions/issues/28)
- [Chrome: persistent permissions](https://developer.chrome.com/blog/persistent-permissions-for-the-file-system-access-api) · [Chrome: FileSystemObserver](https://developer.chrome.com/blog/file-system-observer)
- Upload folder picker: MDN compatibility data for `webkitdirectory`; Firefox `dom/filesystem/GetFilesHelper.cpp`; Chromium `chrome/browser/file_select_helper.cc`

**Git engines**
- [isomorphic-git](https://github.com/isomorphic-git/isomorphic-git) at commit `50f0c7b`; [issue #2496](https://github.com/isomorphic-git/isomorphic-git/issues/2496) (Chrome blocking `.git` writes)
- [wasm-git](https://github.com/petersalomonsen/wasm-git) · [gitoxide's browser test job](https://github.com/GitoxideLabs/gitoxide/blob/main/.github/workflows/gix-reqwest.yml)
- [VS Code Git extension manifest](https://github.com/microsoft/vscode/blob/main/extensions/git/package.json) · [VS Code for the Web](https://code.visualstudio.com/docs/setup/vscode-web)

**GitHub, sign-in and hosting**
- [Authorizing OAuth apps](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps) · [community discussion #15752](https://github.com/orgs/community/discussions/15752) · [roadmap #1153](https://github.com/github/roadmap/issues/1153)
- [Personal access tokens](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens) · [REST rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) · [repository limits](https://docs.github.com/en/repositories/creating-and-managing-repositories/repository-limits)
- [GitHub Pages limits](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits) · [Pages and custom headers](https://github.com/orgs/community/discussions/13309)
- [GitLab OAuth](https://docs.gitlab.com/api/oauth2/)
- `curl` with `Origin: https://example.github.io` against `github.com/git/git.git/info/refs`, the GitHub login and API endpoints, gitlab.com, bitbucket.org and the AI vendors' API endpoints (no key sent)

**AI, storage and secrets**
- [Anthropic TypeScript SDK](https://github.com/anthropics/anthropic-sdk-typescript) · [OpenAI Node SDK](https://github.com/openai/openai-node) · [OpenRouter OAuth](https://openrouter.ai/docs/guides/overview/auth/oauth) · [Chrome Prompt API](https://developer.chrome.com/docs/ai/prompt-api)
- [Storage quotas and eviction](https://developer.mozilla.org/en-US/docs/Web/API/Storage_API/Storage_quotas_and_eviction_criteria) · [WebKit storage policy](https://webkit.org/blog/14403/updates-to-storage-policy/) · [SQLite WebAssembly persistence](https://sqlite.org/wasm/doc/trunk/persistence.md)
- [Claude Code on the web](https://code.claude.com/docs/en/claude-code-on-the-web) · [Copilot coding agent](https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-coding-agent)

**Helpers and precedents**
- Chrome Local Network Access blog and guide; Firefox 153 release notes; [WebKit bug 171934](https://bugs.webkit.org/show_bug.cgi?id=171934)
- [Direct Sockets](https://developer.chrome.com/docs/iwa/direct-sockets)
- [Duff](https://github.com/chigichan24/duff) and [its author's write-up](https://dev.to/chigichan24/i-built-a-browser-only-git-diff-viewer-using-file-system-access-api-no-server-needed-282g)
- Repository pages for T3 Code, ungit, Ingit, difit, tuicr and plannotator (star counts from the GitHub API)

**Second pass (2026-12-14)**
- [Sveltia CMS](https://github.com/sveltia/sveltia-cms), `src/lib/services/backends/fs/git/` · [Decap CMS](https://github.com/decaporg/decap-cms) · [TeXbrain](https://github.com/swimmingbrain/texbrain) · [WasmOcular](https://github.com/christoph-det/wasmocular) · [github1s](https://github.com/conwnet/github1s)
- [isomorphic-git on the File System Access API](https://isomorphic-git.org/docs/en/next/browser-file-system-access)
- VS Code: `extensions/github-authentication/src/flows.ts`; [web extensions](https://code.visualstudio.com/api/extension-guides/web-extensions); [Remote Tunnels](https://code.visualstudio.com/docs/remote/tunnels); [GitHub Pull Requests extension](https://github.com/microsoft/vscode-pull-request-github)
- Chrome extensions: [network requests](https://developer.chrome.com/docs/extensions/develop/concepts/network-requests) · [native messaging](https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging)
- [T3 Code](https://github.com/pingdotgg/t3code) remote access docs · [Vibe Kanban](https://github.com/BloopAI/vibe-kanban) · [Happy](https://github.com/slopus/happy) · [Plannotator](https://github.com/backnotprop/plannotator) · [Claude Code Remote Control](https://code.claude.com/docs/en/remote-control)
- Claude Code and Codex hook documentation; `npm view` for the per-platform packages of esbuild, Biome, Claude Code and Codex
- Experiments: Git for Windows 2.56.0 on this PC (alias shell, blob IDs, snapshot sizes, bundle side effects, absence of `git instaweb`); Playwright 1.65 with Chromium 159, Firefox 159 and WebKit 27.2 (fragment limits, local-file behavior, end-to-end hand-off). Firefox's local-file results may reflect Playwright's settings, not stock Firefox
