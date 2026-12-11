# Modular AI decision record

Updated 2026-12-11 on branch `claude/modular-ai-routes`, from `7d1dcba`. Earlier record: started from `6567c3f`. This file says what ships, why, and the evidence behind it. What follows replaces the earlier "deferred routes" list.

## What ships

The app asks one route for drafts (commit message, pull request title and description) and one route for review (findings and reading order). The user picks both in **Settings › AI**. A route fixes three things: the tool, who receives the text, and who pays. The app shows all three in Settings and in the one-time notice for that exact route.

| Route (key) | Drafts | Review | Receives the text | Paid by |
| --- | --- | --- | --- | --- |
| Claude Code, subscription (`claude-subscription`, default) | yes | yes | Anthropic | the Claude subscription signed in to Claude Code |
| Claude Code, API key (`claude-api-key`) | yes | yes | Anthropic | the Anthropic key in Credential Manager, per request |
| Codex, ChatGPT plan (`codex-chatgpt`) | yes | no | OpenAI | the ChatGPT plan signed in to Codex |
| Codex, API key (`codex-api-key`) | yes | no | OpenAI | the OpenAI key in Credential Manager, per request |
| OpenCode, chosen model (`opencode:<provider/model>`) | yes | yes | the model's provider (OpenCode for `opencode/*` and `opencode-go/*`) | OpenCode Go subscription, Zen balance, free tier, or the provider account connected in OpenCode |
| DeepSeek API (`api:deepseek:<model>`, default `deepseek-flash`) | yes | no | DeepSeek | the DeepSeek key in Credential Manager, per request |
| OpenAI API (`api:openai:<model>`) | yes | no | OpenAI | the OpenAI key in Credential Manager, per request |

Rules every route follows:

- **No fallback between routes.** A failure, an invalid key, an unknown model or a rate limit opens the manual form with a plain reason. It never retries on another tool, model or account.
- **Consent is per route.** The native side refuses a request in any of these cases:
  - the route isn't the one in Settings;
  - the route key isn't among the accepted notices (the last eight routes, matched exactly);
  - the route doesn't support the capability;
  - AI is turned off;
  - the settings store can't be read.
- **Keys live only in Windows Credential Manager.** They're stored as generic credentials named `intuitive-git-client/<anthropic|openai|deepseek>`. They never go in the app database, logs, arguments or prompts. A key reaches a CLI only as an environment variable (`ANTHROPIC_API_KEY`, `CODEX_API_KEY`) and reaches an HTTP API only as a bearer header. Settings shows only "Saved" or "Not set".
- **Stop and staleness.** Each request carries an id that only grows. Stop cancels by id even before the request registers, and an older request that arrives after a newer one started is refused. Leaving the folder stops its request and drops a late answer. A stopped draft opens the form with "Stopped." The commit is tied to the prepared patch. A pull request draft is checked against the branch head before and after drafting; the app compares head, branch and base before it fills the form or publishes. A stale, stopped or switched-away draft never commits or publishes. If preparing or committing fails after a click (the files changed, say), the manual form opens with the reason and "Nothing was committed."
- **The app owns Git.** Checkout validation, the commit, push, `gh` publication and the desktop hand-off are unchanged. Every answer passes the same validator for each draft kind.

## Architecture

`crates/igc-core/src/ai.rs` is the native API:

- `draft(DraftRequest, cancel)` and `review(ReviewRequest, cancel)` take typed requests. Each request holds a route, the consent, the input, the checkout and an optional `Secret`.
- They return text or `ManualFallback`, with the categories cancelled, timed out, credentials missing, invalid credentials, model unavailable, rate limited, provider failed, network failed, isolation unverified and invalid response.
- Shared checks run before dispatch: cancellation, consent for the exact route, capability support, input of at most 64 KB, UTF-8, non-empty, no NUL.

Adapters per transport:

| Module | Transport | Isolation |
| --- | --- | --- |
| `ai/claude.rs` | `claude -p` stream-JSON in the Job Object runner | Drafts: no tools, empty scratch cwd. Review: Read, Grep and Glob in `dontAsk` mode inside the checkout. Auth is verified from the stream: the subscription route rejects any API key source, and the key route requires `apiKeySource: ANTHROPIC_API_KEY`. |
| `ai/codex.rs` | `codex exec --json --ephemeral --sandbox read-only` in the runner | Shell, code mode, apps, plugins, browser, computer use, image generation, hooks and memories are disabled. Web search is off, approval is `never`, MCP servers are empty, and user config and rules are ignored. It runs in an empty scratch cwd with an output schema. Any item other than a message, reasoning or a known benign error fails as isolation unverified. The ChatGPT route preflights `codex login status`. |
| `ai/opencode.rs` | `opencode run --format json --standalone --archived --session <own id>` in the runner | Config comes from the environment: deny-all permissions, with read, grep, glob and list allowed only for review; sharing, autoupdate and snapshots are off. `OPENCODE_DISABLE_PROJECT_CONFIG=1` stops a checkout's `.opencode` plugins from running. Only the selected provider's key variable passes through. The user's global OpenCode settings still load, because they hold the sign-in: moving `USERPROFILE` also moves the sign-in database, and `XDG_CONFIG_HOME` is ignored on Windows. Before each run, `opencode debug config --standalone` (the same private server the run uses) is read, and the run is refused when any layer gives the chosen provider a URL, endpoint, host, proxy, resource, region, deployment or SDK package ("recipient unverified"). Global plugins and MCP servers still load. Drafts can't call their tools, but a plugin sees session events; the notice says the text goes through OpenCode. Afterwards the adapter deletes **only the session id it chose**. Any tool use in a draft fails. A review tool path outside the checkout fails. |
| `ai/http.rs` | OpenAI-compatible chat completions over `ureq` 3 with native TLS and the Windows certificate store | No redirects, a 45 s global deadline, a 256 KB body limit, and cancellation polled every 10 ms. The body is streamed through a gate that refuses once the caller stops waiting. A Stop during DNS, connect or TLS sends no input; a chunk already being written in the last 10 ms can still go. It needs `finish_reason: stop`. Statuses map to fallback categories. |

`ai/host.rs` holds the shared pieces: a minimal environment, scratch directories outside Git, launcher and version checks. `ai/draft.rs` holds the prompts, input framing and the validator. `ai/runner.rs` is the Job Object runner, with kill on close, suspended start, byte limits and deadlines; it keeps bounded stderr. `src-tauri/src/ai.rs` holds settings, consent, keys and the request registry.

## Evidence (this machine, 2026-12-11)

Tools: Claude Code 2.1.345 (Max subscription), Codex CLI 0.176.0 (ChatGPT login), OpenCode 2.2.6, gh 2.103.3. Only `DEEPSEEK_API_KEY` was available as a metered key.

**Live adapter tests** (`crates/igc-core/tests/ai.rs`, ignored, `IGC_LIVE_ROUTES=…`) on disposable repositories:

| Route | Commit draft | PR draft | Cancel at 300 ms | Invalid key | Unknown model | Review (unchanged `payments.ts` holds the bug) |
| --- | --- | --- | --- | --- | --- | --- |
| claude-subscription | 2.5 s | 2.4 s | Cancelled in ≤333 ms | n/a | n/a | 5.7 s, found it, canary not read, repo unchanged |
| claude-api-key | not run (no valid key) | not run | n/a | InvalidCredentials in 2.0 s (result 401) | n/a | not run |
| codex-chatgpt | 3.8 s | 4.0 s | Cancelled in ≤333 ms | n/a | n/a | not offered |
| codex-api-key | not run (no valid key) | not run | n/a | InvalidCredentials in 16.9 s (Codex retries) | n/a | not offered |
| opencode:opencode-go/deepseek-v4.1-flash | 7–12 s (the settings check adds about 0.7 s) | 8.6–12.3 s | Cancelled in ≤333 ms | n/a | ModelUnavailable (`provider.no-route`) | 14.8 s, found it, canary not read, repo unchanged |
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
- Stop opened the form ("Stopped. Nothing was sent after that.").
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

Native acceptance (`tests/e2e/native-ai.mjs`) also found that the six new AI commands were missing from the Tauri command allowlist and capability, so the packaged app refused them. A Rust test now fails if any handled command lacks either.

## Not verified

- Claude Code and Codex with a **valid** API key: no key was available. The invalid-key path and the precedence checks are verified.
- OpenAI direct with a valid key.
- Live Vercel AI Gateway routing.
