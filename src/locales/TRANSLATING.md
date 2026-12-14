# Translating the GetContext app

`en.json` is the source and the only file edited by hand. After changing it: `npx whisper-i18n todo --dir src/locales`, translate what it lists, `npx whisper-i18n apply --dir src/locales <file>`. Every command needs `--dir src/locales`, because the `whisper-i18n` block in `package.json` points at the website's catalog in `site/locales`. The steps and rules are in `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md`.

The interface still changes often, so translations may fall behind during everyday work: `npm run check:locales` reports them without failing. Before a release, translate what `todo` lists until `npm run check:locales:release` passes.

## Audience and tone

Software developers who review what AI coding agents changed. The app is a calm desktop tool: short, plain labels, the way developers in that language talk to each other. Use the same form of address as the website (`site/locales/TRANSLATING.md`). No em dashes added, no exclamation marks.

Labels sit in buttons, menus, a narrow sidebar and tooltips. Keep each translation about as long as the English; choose the shorter correct wording.

## What stays unchanged

- Names: GetContext, Git, GitHub, GitHub CLI, `gh`, Claude, Claude Code, Codex, T3 Code, Cursor, Copilot, OpenCode, Visual Studio Code, Windows, Anthropic, OpenAI, DeepSeek.
- Git commands and words quoted as commands (`gh auth login`, `HEAD`), key names (Ctrl, Shift, Enter), units (KB, MB, GB, KiB), and everything in braces such as `{n}` or `{path}`.
- Placeholders fill in branch names, paths, commit subjects, tool names and error messages from Git or the app's core, which stay English. Write sentences that read well around an English insert; put such a value after a colon where the grammar would need an ending on it.

## Terms

Use the Git words developers in that language use day to day, as the website does. One row per concept, so every screen uses the same word:

| Concept | es | zh-Hans | pt-BR | ja | de | fr | ko | tr | id |
|---|---|---|---|---|---|---|---|---|---|
| commit | commit | 提交 | commit | コミット | Commit | commit | 커밋 | commit | commit |
| branch | rama | 分支 | branch | ブランチ | Branch | branche | 브랜치 | branch | branch |
| worktree | worktree | 工作树 | worktree | ワークツリー | Worktree | worktree | 워크트리 | worktree | worktree |
| checkout (a repository's working folder) | checkout | 检出 | checkout | チェックアウト | Checkout | checkout | 체크아웃 | checkout | checkout |
| repository | repositorio | 仓库 | repositório | リポジトリ | Repository | dépôt | 저장소 | repo | repositori |
| pull request | pull request | 拉取请求 | pull request | プルリクエスト | Pull Request | pull request | 풀 리퀘스트 | pull request | pull request |
| review (verb, noun) | revisar, revisión | 审查 | revisar, revisão | レビュー | prüfen, Review | relire, relecture | 리뷰 | incelemek, inceleme | meninjau, tinjauan |
| reviewed (a file) | revisado | 已审查 | revisado | レビュー済み | geprüft | relu | 리뷰 완료 | incelendi | sudah ditinjau |
| note (on a line) | nota | 笔记 | nota | メモ | Notiz | note | 메모 | not | catatan |
| prompt | prompt | 提示词 | prompt | プロンプト | Prompt | prompt | 프롬프트 | prompt | prompt |
| agent | agente | 智能体 | agente | エージェント | Agent | agent | 에이전트 | ajan | agen |
| diff | diff | diff | diff | 差分 | Diff | diff | diff | diff | diff |
| push, pull, fetch | push, pull, fetch | 推送, 拉取, 获取 | push, pull, fetch | プッシュ, プル, フェッチ | Push, Pull, Fetch | push, pull, fetch | 푸시, 풀, 페치 | push, pull, fetch | push, pull, fetch |

- "Free up space" is the cleanup page's name; translate it once and use the same words in the menu, the command palette and Settings.
- "Main folder" is a repository's own checkout, as opposed to a linked worktree.
- "Uncommitted" and "To review" are the names of the work list's tabs.
- "Route" (Settings › AI) is the way the app reaches an AI model: an agent's command line or an API key.

## Languages

| File | Language | Notes |
|---|---|---|
| `es.json` | Spanish | Neutral, international Spanish. |
| `zh-Hans.json` | Chinese, Simplified | |
| `pt-BR.json` | Portuguese, Brazil | |
| `ja.json` | Japanese | |
| `de.json` | German | "du", as on the website. |
| `fr.json` | French | |
| `ko.json` | Korean | |
| `tr.json` | Turkish | Informal "sen", as on the website. |
| `id.json` | Indonesian | "kamu", as on the website. |
