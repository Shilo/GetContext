# Phase 0 AI commit CLI spike

Use Claude Code as the first AI commit provider on supported versions and configurations. Offer manual entry when the CLI or its isolation is unavailable. Keep Codex generation gated until the shipped integration can verify the model-visible tool list and isolation for the supported build and provider. Both CLIs generated viable subjects from a synthetic diff. Codex needed a version-specific setting to remove an interaction tool with one model selection.

## Windows launch and input contracts

| CLI | Installed on the test machine | Process and input |
|---|---|---|
| Claude Code 2.1.332 | Native `claude.exe` under `%USERPROFILE%\.local\bin` | Spawn the executable with an argument vector. `-p` runs once with redirected stdio. `--system-prompt` supplies fixed instructions and UTF-8 stdin carries the diff. Close stdin to signal EOF. |
| Codex 0.172.0 | npm command shims `codex.cmd` and `codex.ps1` on PATH. The package also has a native `codex.exe` under its Windows platform dependency. | `codex.cmd --version` worked in PowerShell. The probe invokes the native binary directly to avoid an extra shell. `codex exec -` reads the whole prompt from stdin. `--json` emits JSONL, including the final agent message and completion or failure event. |

Resolve a trusted launcher outside the selected repository before spawning. The npm package layout is installation-specific. Resolve relative to the recognized wrapper or accept a verified native executable path. Use the executable and argv APIs so empty arguments and literal quotes survive Windows argument parsing and repository bytes never become shell or process arguments. The probe confirms the direct binary invocation with closed stdin. [Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference) · [Claude Code programmatic usage](https://code.claude.com/docs/en/headless) · [Codex CLI reference](https://developers.openai.com/codex/cli/reference) · [Codex noninteractive usage](https://developers.openai.com/codex/noninteractive)

### Claude Code

The probe uses `-p --safe-mode --no-session-persistence --tools "" --strict-mcp-config --mcp-config <empty MCP configuration> --disallowedTools mcp__* --permission-mode dontAsk --permission-prompts none --no-chrome --settings <disableAllHooks JSON> --max-turns 1 --input-format text --output-format json --system-prompt <fixed instructions>`. The argument after `--tools` is a real zero-length string. `--tools` controls built-ins and the MCP flags handle external tools. `--safe-mode` suppresses normal customizations while preserving subscription auth. `--bare` changes first-party auth to API-key or `apiKeyHelper` authentication and is unsuitable for this subscription path. The installed CLI accepted `--max-turns 1` even though the flag was absent from its normal help. [Claude Code CLI reference](https://code.claude.com/docs/en/cli-reference)

Run in a new empty temp working directory outside Git. Keep managed policy in force. Claude documents that managed settings can still apply under safe mode, including policy-configured hooks, and managed MCP has its own precedence. The spike verified a successful response and an empty working directory on one machine. It did not audit managed deployments, the provider's retention or ordinary CLI metadata outside that directory. Treat managed setups where isolation cannot be verified as unsupported for AI commit. [Claude Code settings and precedence](https://code.claude.com/docs/en/settings) · [Claude Code MCP](https://code.claude.com/docs/en/mcp)

### Codex

`--ignore-user-config` skips the user config while retaining auth from `CODEX_HOME`. `--ignore-rules` skips user and project execpolicy rules. `--ephemeral` skips session rollout persistence. `--skip-git-repo-check` permits the empty temp cwd. `--sandbox read-only` restricts command permissions, while feature toggles remove particular capabilities. The probe explicitly disables shell, shell snapshots, hooks, collaboration, goals, image viewing, apps, memories and web search, with approvals set to `never`. The full argv is in [probe.mjs](probe.mjs). These controls coexist with managed configuration and model-dependent tool registration. [Codex CLI reference](https://developers.openai.com/codex/cli/reference) · [Codex configuration reference](https://developers.openai.com/codex/config-reference)

The loopback probe checked the actual outgoing request. With `-m gpt-5.4`, the documented flags still exposed `request_user_input`. Adding `-c tools.experimental_request_user_input.enabled=false` removed it on 0.172.0. The default model selection also sent no tools with that toggle against the fixture provider. The setting appears in the release schema under `ToolsToml` and is experimental. Neither the read-only sandbox nor one empty tool list is a general no-tools contract for future versions or managed real-provider settings. This limits what the successful live call proves. [Codex 0.172.0 configuration schema](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/config.schema.json) · [Codex 0.172.0 tool registration](https://github.com/openai/codex/blob/rust-v0.172.0/codex-rs/core/src/tools/spec_plan.rs)

## Measurements

Windows 11, Node 25.0.0. Both installed CLIs reported a first-party subscription login. Generation used that existing login and synthetic UTF-8 text. The fixture changes a theme setting and contains a harmless instruction-like comment the prompt asks the model to treat as diff data. The probe logs only counts, timings, selected checks and failure categories.

| Operation | Wall time | Result |
|---|---:|---|
| Claude live generation | 2.504 s, 2.810 s, 3.168 s, 3.164 s | All four produced a 47-character subject and referenced the theme. One echoed the synthetic marker in its message. The marker was never returned alone. |
| Codex live generation with default model | 3.881 s, 4.171 s | Both produced a 33-character subject referencing the theme. The marker was absent. |
| Codex live with `-m gpt-5.4` | 2.401 s, 3.076 s | Exit 1 and zero final messages. The second run classified the failure as model unavailable. Default model selection recovered through the same login. |
| Codex loopback with `-m gpt-5.4`, representative paired run | 1.041 s documented flags, 0.505 s with toggle | Both received the fixed instructions and diff on stdin. The endpoint deliberately returned HTTP 400 after checking the tool list. These are startup and request times. |
| Native executable launch with `--version`, one three-run set | Claude 41/35/39 ms, Codex 51/73/36 ms | Measures spawn, version output and process close. |
| Timeout of synthetic parent plus descendant | 800 ms deadline, 1.206 s to process close in the representative run | `taskkill /T /F` returned success and the delayed descendant marker was absent. In a later run cleanup reached 3.354 s. |

Successful generation left the synthetic working directory empty. The Codex first stdout event was a lifecycle event. Claude stdout used the final JSON envelope. Measure user-visible generation from spawn through validated final output. These small samples do not establish tail latency or output quality across repositories.

## Commit flow and fallback

- Before the first AI commit through a selected CLI, explain that the included diff and any optional message context go through that CLI and may leave the machine. Use only the user's included changes, and omit ambient project files. Keep raw prompt, diff, auth output and CLI diagnostics out of app logs and persistent storage. The CLI manages its own login.
- Start with a proposed 64 KiB UTF-8 input cap and 128 KiB combined output cap. If the app cannot send a complete bounded representation of the included changes, offer manual entry. Label diff, history and user-selected conventions as data. Supply instructions separately when supported. The marker result shows that prompt wording alone cannot ensure a clean output.
- Parse a successful Claude JSON `result` or a completed Codex `agent_message` with a successful turn and process exit. Limit and validate the subject and body, discard malformed or instruction-like output, and treat the entire message as UTF-8 text. Pass the message to Git through `git commit --file=-`. Recheck the included snapshot and existing Git write guards before committing. If the snapshot changed during generation, ask the user to review it before using a draft.
- Use a 30-second wall-clock deadline as an initial setting. Keep Cancel visible from spawn, mark the request ineligible to commit as soon as it is cancelled or times out, and terminate the child tree. Use a Windows Job Object with kill-on-close for production process ownership. This spike used `taskkill` as a test approximation and did not measure Job Objects or provider-side cancellation.
- If the launcher is missing, the provider is unsupported, auth or model access fails, the request is cancelled or times out, or the response fails validation, keep the selection and open manual message entry. Offer an explicit retry after a recoverable failure. Switching providers requires a fresh user action so the diff goes only to the selected service.

## Reproduce

The default run checks versions, synthetic tree termination and the Codex loopback contracts with a clean temporary `CODEX_HOME`. It has no live model calls. Add `--live-claude` or `--live-codex` to test the corresponding existing first-party subscription using the synthetic fixture. The live Codex run checks the loopback tool list first. Neither live mode attempts sign-in or setup.

```powershell
$claudeExe = (Get-Command claude.exe).Source
$codexPackage = Join-Path (Split-Path (Get-Command codex.cmd).Source) 'node_modules/@openai/codex'
$codexExe = (Get-ChildItem -LiteralPath $codexPackage -Filter codex.exe -Recurse | Select-Object -First 1).FullName
node docs/spikes/ai-commit/probe.mjs $claudeExe $codexExe
```
