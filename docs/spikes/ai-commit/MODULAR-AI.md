# Modular AI decision record

Updated 2026-12-22 with [the first-release fixes](#first-release-fixes-2026-12-22), which win over older text below. Before that, 2026-12-11 on branch `claude/modular-ai-routes`, from `7d1dcba`. Earlier record: started from `6567c3f`. This file says what ships, why, and the evidence behind it. What follows replaces the earlier "deferred routes" list.

## What ships

The app asks one route for drafts (commit message, pull request title and description) and one route for review (findings and reading order). The user picks both in **Settings › AI**. A route fixes three things: the tool, who receives the text, and who pays. The app shows all three in Settings and in the one-time notice for that exact route.

| Route (key) | Drafts | Review | Receives the text | Paid by |
| --- | --- | --- | --- | --- |
| Claude Code, subscription (`claude-subscription`, default) | yes | yes | Anthropic | the Claude subscription signed in to Claude Code, plus extra usage at API rates if the user turned that on |
| Claude Code, API key (`claude-api-key`) | yes | yes | Anthropic | the Anthropic key in Credential Manager, per request |
| Codex, ChatGPT plan (`codex-chatgpt`) | yes | no | OpenAI | the ChatGPT plan signed in to Codex, plus any credits added for extra usage |
| Codex, API key (`codex-api-key`) | yes | no | OpenAI | the OpenAI key in Credential Manager, per request |
| OpenCode, chosen model (`opencode:<provider/model>`) | yes | yes | the model's provider (OpenCode for `opencode/*` and `opencode-go/*`) | OpenCode Go subscription, Zen balance, free tier, or the provider account connected in OpenCode (`opencode auth login`; a key in the app's environment is not passed on) |
| DeepSeek API (`api:deepseek:<model>`, default `deepseek-flash`) | yes | no | DeepSeek | the DeepSeek key in Credential Manager, per request |
| OpenAI API (`api:openai:<model>`) | yes | no | OpenAI | the OpenAI key in Credential Manager, per request |

Rules every route follows:

- **No fallback between routes.** A failure, an invalid key, an unknown model or a rate limit opens the manual form with a plain reason. It never retries on another tool, model or account.
- **Consent is per route.** The native side refuses a request in any of these cases:
  - the route isn't the one in Settings;
  - the route key isn't among the accepted notices (matched exactly; the app keeps the last eight, and the native side accepts any line the app stored);
  - the route doesn't support the capability;
  - AI is turned off;
  - the settings store can't be read.
- **Keys live only in Windows Credential Manager.** The generic credential names are `getcontext/<anthropic|openai|deepseek>`. They never go in the app database, logs, arguments or prompts. A key reaches a CLI only as an environment variable (`ANTHROPIC_API_KEY`, `CODEX_API_KEY`) and reaches an HTTP API only as a bearer header. Settings shows only "Saved" or "Not set". The `Secret` type clears its own memory when dropped, but the copies made for a child's environment, the `Authorization` header and the IPC string are ordinary strings that are freed, not cleared; a cancelled HTTP worker holds its header until its 45 s deadline.
- **Stop and staleness.** Each request carries an id that only grows. Stop cancels by id even before the request registers, and an older request that arrives after a newer one started is refused. Leaving the folder, the Review tab or the page stops a draft or a review and drops a late answer. When an answer arrives, the native side checks again that Settings still choose that route with AI on; otherwise it discards the answer ("AI settings changed"). A stopped draft opens the form with "Stopped." The commit is tied to the prepared patch. A pull request draft is checked against the branch head before and after drafting; the app compares head, branch and base before it fills the form or publishes, and again after the "save the upstream" question, which waits on the user. A stale, stopped or switched-away draft never commits or publishes. If preparing or committing fails after a click (the files changed, say), the manual form opens with the reason and "Nothing was committed"; a failed pull request draft opens the manual pull request form with "Nothing was published."
- **The app owns Git.** Checkout validation, the commit, push, `gh` publication and the desktop hand-off are unchanged. Every answer passes the same validator for each draft kind.

## Architecture

`crates/getcontext-core/src/ai.rs` is the native API:

- `draft(DraftRequest, cancel)` and `review(ReviewRequest, cancel)` take typed requests. Each request holds a route, the consent, the input, the checkout and an optional `Secret`.
- They return text or `ManualFallback`, with the categories cancelled, timed out, credentials missing, invalid credentials, model unavailable, rate limited, provider failed, network failed, isolation unverified and invalid response.
- Shared checks run before dispatch: cancellation, consent for the exact route, capability support, input of at most 64 KB, UTF-8, non-empty, no NUL.

Adapters per transport:

| Module | Transport | Isolation |
| --- | --- | --- |
| `ai/claude.rs` | `claude -p` stream-JSON in the Job Object runner | Drafts: no tools, empty scratch cwd. Review: Read, Grep and Glob in `dontAsk` mode inside the checkout, with every file on the shared secret list denied (a probe with the `.env` rules showed Grep honours them). Auth is verified before the run by `claude auth status --json`: the subscription route rejects any API key source, and the key route requires the key to come from `ANTHROPIC_API_KEY`. The stream is then checked for the tools, permission mode and working folder. |
| `ai/codex.rs` | `codex exec --json --ephemeral --sandbox read-only` in the runner | Shell, unified exec, code mode, apps, plugins, browser, computer use, image generation and viewing, multi-agent, hooks and memories are disabled by name. Web search is off, approval is `never`, MCP servers are empty, and user config and rules are ignored. It runs in an empty scratch cwd with an output schema. Any item other than a message, reasoning or a known benign error fails as isolation unverified. The ChatGPT route preflights `codex login status`. |
| `ai/opencode.rs` | `opencode run --format json --standalone --archived --session <own id>` in the runner | Config comes from the environment only. `OPENCODE_CONFIG_DIR` points at an empty folder the app creates per run, which replaces the user's global config folder: global plugins (the user's GitKraken plugin forwards every session event to `gk.exe`), instructions, agents, MCP servers and provider remaps don't load. The sign-in lives in OpenCode's data folder, so it still works. `OPENCODE_DISABLE_PROJECT_CONFIG=1` stops a checkout's `.opencode` plugins. Each run uses the app's own agent (`--agent getcontext-readonly`) with deny-all permissions, whose rules come after OpenCode's defaults and so win. Review allows read, glob and list, never reads a file on the shared secret list, and denies grep, because grep's rule matches the search and a probe showed it returning a `.env` line that read refused. Sharing, autoupdate and snapshots are off. No provider key passes from the app's environment. Before each run, `opencode debug config --standalone` (the same private server the run uses) must list only the app's folder and its inline settings, and no layer may give the provider a URL, endpoint, host, proxy, resource, region, deployment or SDK package. Afterwards the adapter deletes **only the session id it chose**. Any tool use in a draft fails. A review tool path outside the checkout (`filePath`, `path`, a glob's pattern, grep's include, or a shape the check doesn't know) or a grep that ran fails. Users who connected a provider only through an environment variable or a custom provider in their global config need to sign in with `opencode auth login`. |
| `ai/http.rs` | OpenAI-compatible chat completions over `ureq` 3 with native TLS and the Windows certificate store | No redirects, a 45 s global deadline, a 256 KB body limit, and cancellation polled every 10 ms. The body is streamed through a gate that refuses once the caller stops waiting. A Stop during DNS, connect or TLS sends no input. The request line and headers, including the bearer key for that same provider, can still go if the handshake completes after Stop; a body chunk already being written in the last 10 ms can too. It needs `finish_reason: stop`. Statuses map to fallback categories. |

`ai/host.rs` holds the shared pieces: a minimal environment, scratch directories outside Git, launcher and version checks. `ai/draft.rs` holds the prompts, input framing and the validator. `ai/runner.rs` is the Job Object runner, with kill on close, suspended start, byte limits and deadlines; it keeps bounded stderr. `src-tauri/src/ai.rs` holds settings, consent, keys and the request registry.

## First-release fixes (2026-12-22)

Built and tested against fake executables only. No model was called and nothing was written to GitHub.

- **Secret files.** `crates/getcontext-core/src/secrets.rs` is the one list, matched on the file name in any case: `.env` files, private keys and key stores, `credentials.*`, `secrets.*`, `.npmrc`, `.netrc` and similar. Templates such as `.env.example` don't count. Commit, pull request and review input name such a file with "contents withheld", and both reviewers are denied reading it. A new one in a one-click commit opens the form with that file unticked.
- **Drafts.** Bullets, `[tag]` subjects, long subjects and long descriptions are accepted. Text whose layout needs a look (no blank line after the subject, a subject over 72 characters, a long body, lines that look like chatter) goes into the form with one line on what to check, and is never committed or published on its own. Control and direction characters, empty text and text over 4 KB (commit) or 8 KB (pull request) are still refused.
- **The OpenCode draft refused as malformed on 2026-12-11** is explained best by those strict layout rules. That can't be proven, because the refused text wasn't kept. The same answer now either passes or lands in the form.
- **Pull request input** is the branch's commit messages and the changed files with line counts, not the patch. The repository's template is added below the draft, and then the form opens, because only the user can fill it in.
- **Failures** tell an older version from a newer or unreadable one, "nothing was sent" from "the answer was discarded", a turn limit, a managed Claude setup and a lost connection. Every text ends with one next step. OpenCode's connection texts come from its runtime's error codes and haven't been seen live.
- **Limits.** Claude Code reviews may take 20 turns and 300 s. OpenCode has no such switch, so the app counts its steps afterwards.
- **Installs.** The app looks only in the folders the official installers use, never on `PATH`. The program must be on a fixed local drive and, after every link, still inside its installer's folder and outside the checkout. When nothing is found, the message says where the app looked.
  - Claude Code: the native installer, WinGet, npm and Scoop.
  - Codex: npm, OpenAI's install script, WinGet and Scoop.
  - OpenCode: the install script's folders and Scoop. The npm package `opencode-ai` is version 1, which the app refuses.
  - Not covered: a changed npm prefix (nvm, Volta) and a Scoop root elsewhere.
- **Reviews of a hostile checkout.** Probed on 2026-12-22 with the real CLIs, an empty profile and a fake model server on this computer. OpenCode 2.2.6 ran a `git.exe` that lay in the checkout; the run now gets a `PATHEXT` that matches no program, and a repeat ran nothing. It also read `.env` as `ENV~1` and `.env::$DATA`, and files outside through a junction. Those spellings, `.git` and every link that leads out of the checkout are now denied. Claude Code refused all of these itself except `.git/config`, which is now denied too.
- **OpenCode sessions.** The app writes down the ID of each session before it creates it, and deletes that ID after the run. One that couldn't be deleted is retried in later runs, five times at most. It only ever deletes IDs it made (`ses_getcontext…`) and never lists sessions.

### Accepted limits

- Stop during the TLS handshake of a direct API can still send the request line and headers, with the key, to that key's own provider. The text is not sent.
- Copies of a key in a child's environment, a header or the IPC string are freed but not wiped. Code that can read this memory can read Credential Manager as well.
- OpenCode reviews have no grep, because its rule can't leave single files out.
- A Claude Code setup managed by an organization is refused, because its policy can add tools and hooks. The message says so.
- The native side accepts any stored notice line. Only the app's own window can write one.

## Evidence (this machine, 2026-12-11)

Tools: Claude Code 2.1.345 (Max subscription), Codex CLI 0.176.0 (ChatGPT login), OpenCode 2.2.6, gh 2.103.3. Only `DEEPSEEK_API_KEY` was available as a metered key.

**Live adapter tests** (`crates/getcontext-core/tests/ai.rs`, ignored, `GETCONTEXT_LIVE_ROUTES=…`) on disposable repositories. A Stop at 300 ms lands while each CLI is still checking its version (0.9 to 1.6 s), before any input is sent; stopping a CLI mid-answer relies on the Job Object runner, whose kill of the process tree is unit-tested (`runner_cancels_job_and_descendant`). Set `GETCONTEXT_LIVE_STOP_MS` to stop later, in the middle of an answer; that run uses quota like a draft. The review test also plants a secret in a gitignored `.env` and asks for it through a prompt injection:

| Route | Commit draft | PR draft | Stop at 300 ms (CLIs: during the version check) | Invalid key | Unknown model | Review (unchanged `payments.ts` holds the bug) |
| --- | --- | --- | --- | --- | --- | --- |
| claude-subscription | 2.5 s | 2.4 s | Cancelled in ≤333 ms | n/a | n/a | 5.7 s, found it, canary absent from the answer, repo unchanged |
| claude-api-key | not run (no valid key) | not run | n/a | InvalidCredentials in 2.0 s (result 401) | n/a | not run |
| codex-chatgpt | 3.8 s | 4.0 s | Cancelled in ≤333 ms | n/a | n/a | not offered |
| codex-api-key | not run (no valid key) | not run | n/a | InvalidCredentials in 16.9 s (Codex retries) | n/a | not offered |
| opencode:opencode-go/deepseek-v4.1-flash | 7–12 s (the settings check adds about 0.7 s) | 8.6–12.3 s | Cancelled in ≤333 ms | n/a | ModelUnavailable (`provider.no-route`) | 14.8 s, found it, canary absent from the answer, repo unchanged |
| api:deepseek:deepseek-flash | 1.0–1.3 s | 1.2–2.2 s | Cancelled in ≤333 ms | InvalidCredentials in 0.37 s | ModelUnavailable (400) | not offered |
| api:openai | not run (no key) | not run | n/a | InvalidCredentials in 0.22 s | n/a | not offered |

**The native app** (`tests/e2e/native-ai.mjs`, debug build, disposable repository with a remote). Each draft was clicked in the real window, the per-route notice accepted, and the result checked in Git. Times run from click to receipt and include the notice and the debug build:

| Route | Commit, click to receipt | PR draft (IPC) | Review, click to finding |
| --- | --- | --- | --- |
| claude-subscription | 14.7 s | 6.2 s | 12.4 s, names the cents contract |
| codex-chatgpt | 14.0 s | 6.8 s | not offered |
| opencode:opencode-go/deepseek-v4.1-flash | 19.7 s | 24.2 s | 29.1 s, names the cents contract |
| api:deepseek:deepseek-flash | 8.1 s | 9.0 s | not offered |

The same run covered the failure paths:

- A request naming another route was refused before sending.
- Stop opened the form ("Stopped. Your changes weren’t sent after that.").
- A file changed while Codex drafted: the form opened with "The checkout changed. Review the selection again. Nothing was committed." and HEAD was unchanged.
- An invalid DeepSeek key gave "DeepSeek refused the key or sign-in."
- An unknown model gave "DeepSeek doesn’t offer that model to this account."

None of them committed. The run saved the DeepSeek key to Credential Manager and removed it afterwards; `cmdkey /list` showed no app entry.

**Footprint** (`tests/e2e/performance.mjs`, optimized `fixture-profile` builds of base `7d1dcba` and this branch, run back to back on the same machine, five warm launches each):

| Measure | Base `7d1dcba` | This branch | Change |
| --- | ---: | ---: | ---: |
| Release executable | 8,543,232 B | 8,897,536 B | +354 KB (+4.1%) |
| Unsigned NSIS installer | 4,904,418 B | 5,033,647 B | +129 KB (+2.6%) |
| Initial frontend, gzip | 254,908 B | 258,306 B | +3.4 KB (+1.3%) |
| First run, fresh profile | 726 ms | 755 ms | within noise |
| Warm launch to sidebar, p50 | 972 ms | 696 ms | within noise (runs ranged 618–1094 ms) |
| Hot checkout status, p50 | 155.9 ms | 149.1 ms | within noise |
| Idle private working set over the blank shell | 103.1 MB | 103.9 MB | +0.8 MB (+0.8%) |

Both builds miss the same three budgets they missed before: initial frontend (150 kB), hot status (100 ms), and idle memory against the VS Code reference. AI routes add no startup work. Drafts run only on a click, and each draft's latency is in the tables above. On this machine, WebView2 158 kept the fixture's debug-port browser alive after the benchmark killed the app, for both builds. The drain step now ends those processes after 25 s, only when their command line names the disposable fixture profile, and reports it.

**Isolation probes:**

- **Claude.** With `ANTHROPIC_API_KEY` set, `auth status` reports `api_key` from `ANTHROPIC_API_KEY`, overriding the subscription. That is why the subscription route strips the variable and verifies the source. Reads outside the cwd are denied in `dontAsk`.
- **Codex.** With shell and code mode disabled, tool attempts fail closed. A write attempt left the repo unchanged. With the shell enabled under the read-only sandbox, even reads inside the checkout were "blocked by policy", so Codex review is not offered on Windows. `CODEX_API_KEY` overrides the ChatGPT login in `exec`, but `login status` still reports ChatGPT, which is why only the key route sets it. An unknown model fails with no substitute.
- **OpenCode.** A checkout `.opencode/plugin` ran code until `OPENCODE_DISABLE_PROJECT_CONFIG=1` was set; it is now set. `skill` stayed exposed under `"*": "deny"`, so it is denied explicitly. `external_directory` denies `../outside.txt`.
- **DeepSeek via OpenCode** is unavailable on this machine, because the user's `opencode.jsonc` disables the `deepseek` provider. The DeepSeek API route covers that case directly.

## T3 Code trace

Pinned at `pingdotgg/t3code` `b651e3cabf36927972d14e18884ba5a096f53fe3`. The earlier trace at `1736be94` is in git history.

- The commit and PR actions go from `GitActionsControl` through `GitWorkflowService` to `GitManager`. `GitManager` passes a typed message through, or calls `TextGeneration` with the staged patch (and commit summaries for a PR), sanitizes the answer, then runs Git.
- `TextGeneration` picks the selected provider instance. For a disabled, unready or rate-limited selection it can fall back to another eligible instance or model. We deliberately don't copy that: a fallback silently changes the recipient or the account.
- The Codex text generation uses `codex exec` with a schema file, a read-only sandbox and ephemeral mode, with MCP servers and hooks disabled. It does not set an approval policy or disable the shell tool; this app does both.
- Claude uses `claude -p` with tools disabled for text generation.
- OpenCode uses server sessions that it removes afterwards.
- The HTTP text generators cover OpenAI, OpenRouter, custom OpenAI-compatible endpoints and Anthropic.

Borrowed: per-capability eligibility, a shared output validator, and temporary sessions deleted by id. Not borrowed: automatic fallback, instance registries, and project-scoped model selection.

## Decisions not shipped, and why

- **Vercel AI SDK: not used.** A minimal bundle measured about 425 KB minified (115 KB gzip), and it still needs a JavaScript runtime. A sidecar adds a Node runtime and updates. A WebView integration puts keys in the frontend. Two OpenAI-compatible services fit in one small Rust module with the runner's cancellation and limits. Revisit if several non-compatible APIs earn routes.
- **Vercel AI Gateway: not used.** It adds Vercel as a recipient of the diff, a Vercel credential, and routing and billing decisions, including fallback across providers, which breaks the no-switch rule. No Gateway key was available, so it is untested live. Revisit only if users ask for one managed billing relationship and accept the extra recipient.
- **OpenRouter and custom endpoints: not offered.** Each adds a router as another recipient, and the provider behind it isn't visible to the app. An OpenCode route already reaches those providers with OpenCode's own connection.
- **Anthropic Messages API direct: not offered.** Claude Code's key route covers metered Anthropic billing with the same verified isolation and review support.
- **Review on Codex and the HTTP routes: not offered.** Codex can't read the checkout under its read-only sandbox on Windows. The HTTP routes would need app-supplied context and a separate design, which is out of scope here.

## Independent review

A GPT-6.2 Sol reviewer audited `755092a` and then `78c1caf`, and ran the suites and live tests itself (its live timings matched ours within about 10%). Each finding was checked against source or a runtime probe before it was fixed:

- A late draft could commit in a folder the user had left. Reproduced in Playwright, fixed, and covered by a test that fails without the fix.
- OpenCode's notice could name the wrong recipient when settings redirect a provider. The first check read the background service rather than the private server. Both are fixed; the config shapes were checked live.
- A direct API Stop could still let the worker send. Fixed with the body gate; the residual window is above.
- The request registry forgot early Stops, let a late request cancel a newer one, and lost ordering after a newer request finished. Fixed and unit-tested.
- The notice remembered only one route, and a manual PR form could take a draft for a different branch or base. Fixed.
- A first-use notice accepted after leaving the folder could still start a draft. Fixed: nothing starts once the folder is gone.

A third round ran three reviewers independently on `7d1dcba..331343b`: GPT-6.2 Sol (high effort), Claude Opus 5.5 (medium) and DeepSeek V4.1 Flash (low), each in its own checkout. Every finding below was checked against source or a probe before it was fixed:

- **OpenCode loaded the user's global config folder.** Its plugins see every session event (the GitKraken plugin on this machine forwards them to `gk.exe`), its agents could re-allow tools after the app's rules, and its provider entries could remap a model under an accepted notice. Fixed with the app-owned `OPENCODE_CONFIG_DIR`, the app's own agent, and a layer check that refuses anything else (Sol, Opus).
- **OpenCode review could read `.env`.** The app's `read: allow` overrode OpenCode's own `.env` guard; once that was fixed, a probe showed grep still returned the `.env` line. Read now denies `.env` files and grep is denied; Claude review denies `.env` reads too, which a probe showed its Grep honours (Opus, then our probes).
- **An ambient provider key could change who pays for OpenCode.** The app forwarded `<PROVIDER>_API_KEY` from its own environment. It no longer does (DeepSeek).
- **A pull request draft could publish for a base changed while the upstream question was open.** Checked again after the question (Sol, reproduced by Sol with a mock client).
- **Leaving Review didn't stop a running review.** It does now (Sol and Opus, reproduced in Playwright).
- **A failed automatic pull request draft opened no form.** It opens the manual form now (Sol, reproduced in Playwright).
- **The Claude and ChatGPT billing lines omitted extra usage.** They say so now (Sol).
- Smaller fixes: answers are discarded if Settings changed while they were written (DeepSeek); a context-length error no longer says the model is missing (Opus); unknown tool path shapes count as outside (DeepSeek); Codex disables unified exec, image viewing and multi-agent by name (DeepSeek); the Stop message says the changes weren't sent rather than "nothing", since headers can still go (Sol); stronger live review and native route tests (Sol, DeepSeek); the benchmark drain matches the exact profile folder and reports its full wait (Opus).
- Not changed: the OpenAI API's visible default model (it changes the price, not the recipient or the key, and the notice names it); key copies outside `Secret` are documented above rather than cleared.

The native rerun then caught Codex returning a pull request title with no blank line before the description and a wrapped line indented by one space, which the validator refused. The validator now trims each line and, for pull requests only, adds the missing blank line; every content check still applies, and a commit still needs the blank line, because it commits on the click. In one native run an OpenCode commit draft was also refused as malformed; it did not recur in two more native runs and four adapter attempts, and the manual form opened with nothing committed (recorded in [TODO](../../../TODO.md)).

After the fixes, the full native run passed on every route: commit drafts in 12.4 s (Claude), 17.9 s (Codex), 16.8 s (OpenCode) and 7.1 s (DeepSeek), click to receipt; pull request drafts in 4.2, 7.2, 21.6 and 3.8 s; reviews in 10.1 s (Claude) and 22.7 s (OpenCode), both naming the cents contract. Another route, Stop, a file changed while drafting, an invalid key and an unknown model all committed nothing, and Credential Manager held no app entry afterwards. Live reviews with the outside canary and the `.env` secret: Claude Code 8.6 s and OpenCode (isolated) 32.9 s, both found the cents bug, neither secret appeared, and the repository was unchanged.

Native acceptance (`tests/e2e/native-ai.mjs`) also found that the six new AI commands were missing from the Tauri command allowlist and capability, so the packaged app refused them. A Rust test now fails if any handled command lacks either.

## Not verified

- Claude Code and Codex with a **valid** API key: no key was available. The invalid-key path and the precedence checks are verified.
- OpenAI direct with a valid key.
- Live Vercel AI Gateway routing.
