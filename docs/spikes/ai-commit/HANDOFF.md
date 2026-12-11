# Agent hand-off verification (2026-12-10)

Can the app open T3 Code, Claude or Codex at a checkout, and can it prefill a message there without sending it? The routes below come from the installed builds (bundle code, registry, MSIX manifest, `--help`) and the vendors' documentation. The owner approved four launch tests on a throwaway folder, `%TEMP%\igc-handoff-probe\repo` (a Git repository with one commit and a worktree at `.claude\worktrees\probe`). No message was sent to any agent, and no app dialog was answered by the test.

## Installed builds

| Tool | Build | Registered entry points |
|---|---|---|
| T3 Code (Nightly) | `%LOCALAPPDATA%\Programs\t3code\T3 Code (Nightly).exe` | `t3code://` → `"T3 Code (Nightly).exe" "%1"`; CLI shim `%USERPROFILE%\.t3\bin\t3.cmd` (written by T3, not on PATH) |
| Claude Desktop | `%LOCALAPPDATA%\AnthropicClaude\app-19.9903.0\claude.exe` (Claude Code 2.1.341 inside) | `claude://` → `claude.exe -- "%1"` |
| Claude Code CLI | `%USERPROFILE%\.local\bin\claude.exe` 2.1.345 | `claude-cli://` → `claude.exe --handle-uri "%1"` |
| Codex desktop | MSIX `OpenAI.Codex` 26.1201.5006.0 (`app\ChatGPT.exe`) | `codex://` (`--single-argument %1`), alias `chatgpt-desktop.exe`, Explorer verb "Open project in Codex" |
| Codex CLI | 0.176.0 | `codex app [PATH]` |

## Routes found in the builds

| Tool | Folder | Prefilled, not sent | Source |
|---|---|---|---|
| T3 Code | `t3.cmd app <dir>`: the bundled CLI sends `open-workspace` over T3's named pipe. The running app reuses or creates the project at that root and opens a new thread. Fails when T3 is not running | `t3code://new?prompt=…` drafts a prompt ("Nothing runs until you press Send"), but targets only a GitHub `repo=owner/name`, never a local folder. A folder passed as argv is ignored | `server.asar` bin CLI `app` command and renderer handler; `app.asar` `promptLinkAppPath` |
| Claude Desktop | `claude://code/new?folder=<abs>` | `&q=<text>` (14 336 characters) | `app.asar` link handler; [Open Claude Desktop with a link](https://support.claude.com/en/articles/14729294-open-claude-desktop-with-a-link) |
| Claude Code CLI | `claude-cli://open?cwd=<abs>` opens a terminal | `&q=<text>`, "populated but not sent" | [Claude Code deep links](https://code.claude.com/docs/en/deep-links) |
| Codex desktop | `codex://threads/new?path=<abs>`, or `chatgpt-desktop.exe --open-project <dir>` | `&prompt=<text>` "Sets the initial composer text… doesn't send" | `app.asar` link parser and new-thread handler; Codex command reference |

The Claude Desktop handler rewrites a folder inside `\.claude\worktrees\<name>` to the repository root above `.claude` before opening (`checkoutOfLocalWorktreeContaining` fallback in `app.asar`). For a Claude worktree that is the wrong folder.

## Launch tests

| # | Command | Result |
|---|---|---|
| 1 | `%USERPROFILE%\.t3\bin\t3.cmd app %TEMP%\igc-handoff-probe\repo` | Exit 0 in 0.8 s: "Opened …\igc-handoff-probe\repo in T3 Code." T3's server trace shows Git status reads with `git.cwd` = the probe folder from that moment on, so the project was opened at exactly that folder. T3's visible window stayed on the thread the owner was using. **Folder route: proven.** |
| 2 | `start "" "claude://code/new?folder=<probe repo>&q=Probe"` | Claude Desktop came forward (`second-instance` in its log). It asked to trust the folder; the owner confirmed it, and the log shows `LocalSessions.saveTrust: cwd=…\igc-handoff-probe\repo`. No session was created and nothing was sent. **Folder route for an ordinary checkout: proven.** Prefill: not observed on screen. |
| 3 | `start "" "claude://code/new?folder=<probe repo>\.claude\worktrees\probe&q=Probe"` | The link opened (exit 0, `second-instance`). Claude asked to trust a folder and the owner confirmed it; the log then shows `LocalSessions.saveTrust: cwd=…\igc-handoff-probe\repo` at 16:32:43, the **main checkout**, not the worktree in the link. **A Claude worktree opens at the wrong folder**, as the code's rewrite predicted. |
| 4 | `start "" "codex://threads/new?path=<probe repo>&prompt=Probe"` | Codex started and showed "Trust this folder? C:\Users\shilo\AppData\Local\Temp\igc-handoff-probe\repo". The dialog was left unanswered, and the composer behind it showed only its placeholder. The test closed the Codex processes it started. **Folder route: proven.** Prefill: not observed. |

## What the app does with this

- **T3 Code**: the notes button reads "Copy N notes, open T3 Code". The app runs T3's bundled CLI the way `t3.cmd` does, as an argument vector with no shell: `"T3 Code (Nightly).exe" <install>\resources\server.asar\apps\server\dist\bin.mjs app <folder>` with `ELECTRON_RUN_AS_NODE=1`. If T3 is not running, the message says so and the notes are still on the clipboard.
- **Codex**: "Copy N notes, open Codex". The app passes `codex://threads/new?path=<folder>` to `explorer.exe`, with every byte of the folder outside the unreserved set percent-encoded, so no folder name can add a prompt or another parameter. Codex may ask to trust the folder the first time.
- **Claude**: copy only ("Copy N notes for Claude"). A checkout the app labels Claude is a Claude worktree, and the link would open its main checkout instead.
- **No prefill anywhere.** It was never seen on screen, so the notes go through the clipboard. Claude's and Codex's documented prompt parameters are the next thing to verify, with the window in view.

## Left behind by the tests

- T3 Code: a project for `%TEMP%\igc-handoff-probe\repo`, and the new thread `t3 app` opens.
- Claude Desktop: workspace trust for `%TEMP%\igc-handoff-probe\repo` (confirmed by the owner in tests 2 and 3), and possibly unsent "Probe" drafts from tests 2 and 3.
- Codex: possibly a recent or sidebar entry for the probe folder; the trust dialog was not answered.
- On disk: `%TEMP%\igc-handoff-probe\` (the throwaway repository and its worktree).
