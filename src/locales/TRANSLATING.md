# Translating the GetContext app

`en.json` is the source. After changing it: `npx whisper-i18n todo`, translate what it lists, `npx whisper-i18n apply <file>`. The commands cover this folder and the website's `site/locales` together. The steps and rules are in `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md`.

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
| folder (a repository or worktree folder the app opens) | carpeta | 文件夹 | pasta | フォルダー | Ordner | dossier | 폴더 | klasör | folder |
| repository | repositorio | 仓库 | repositório | リポジトリ | Repository | dépôt | 저장소 | repo | repositori |
| pull request | pull request | 拉取请求 | pull request | プルリクエスト | Pull Request | pull request | 풀 리퀘스트 | pull request | pull request |
| review (verb, noun) | revisar, revisión | 审查 | revisar, revisão | レビュー | prüfen, Review | relire, relecture | 리뷰 | incelemek, inceleme | meninjau, tinjauan |
| reviewed (a file) | revisado | 已审查 | revisado | レビュー済み | geprüft | relu | 리뷰 완료 | incelendi | sudah ditinjau |
| note (on a line) | nota | 笔记 | nota | メモ | Notiz | note | 메모 | not | catatan |
| prompt | prompt | 提示词 | prompt | プロンプト | Prompt | prompt | 프롬프트 | prompt | prompt |
| agent | agente | 智能体 | agente | エージェント | Agent | agent | 에이전트 | ajan | agen |
| diff | diff | diff | diff | 差分 | Diff | diff | diff | diff | diff |
| push, pull, fetch | push, pull, fetch | 推送, 拉取, 获取 | push, pull, fetch | プッシュ, プル, フェッチ | Push, Pull, Fetch | push, pull, fetch | 푸시, 풀, 페치 | push, pull, fetch | push, pull, fetch |
| publish (a branch for the first time) | publicar | 发布 | publicar | 公開 | veröffentlichen | publier | 게시 | yayınlamak | memublikasikan |
| merge (verb) | fusionar | 合并 | mesclar | マージ | mergen | fusionner | 병합 | merge etmek | merge |
| conflict | conflicto | 冲突 | conflito | 競合 | Konflikt | conflit | 충돌 | çakışma | konflik |
| set aside (Git's stash) | apartar | 搁置 | deixar de lado | 退避 | beiseitelegen | mettre de côté | 따로 보관 | kenara koymak | menyisihkan |
| restore (what was set aside) | restaurar | 恢复 | restaurar | 復元 | wiederherstellen | restaurer | 복원 | geri yüklemek | memulihkan |
| discard (changes) | descartar | 放弃 | descartar | 破棄 | verwerfen | abandonner | 버리기 | atmak | membuang |
| undo (the last step) | deshacer | 撤销 | desfazer | 取り消す | rückgängig machen | annuler | 되돌리기 | geri almak | membatalkan |
| revert (a new commit that takes an earlier one back) | revertir | 还原 | reverter | リバート | zurücknehmen | faire un revert | 리버트 | revert etmek | revert |
| ignore (a file) | ignorar | 忽略 | ignorar | 無視 | ignorieren | ignorer | 무시 | yok saymak | mengabaikan |
| history | historial | 历史 | histórico | 履歴 | Verlauf | historique | 기록 | geçmiş | riwayat |

- "Free up space" is the cleanup page's name; translate it once and use the same words in the menu, the command palette and Settings.
- "Main folder" is a repository's own folder, as opposed to a linked worktree. The app never says "checkout" to a reader; key names still do.
- "Undo", "revert", "discard" and "set aside" are four different actions with different risks. Never use one word for two of them.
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
