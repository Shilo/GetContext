# Translating the GetContext website

`en.json` is the source and the only file edited by hand. After changing it: `npx whisper-i18n todo`, translate what it lists, `npx whisper-i18n apply <file>`, then `npm test` and `npm run check`. The steps and rules are in `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md`.

## Audience and tone

- Readers are software developers who work with AI coding agents. Write the way developers in that language talk to each other: direct, plain, no marketing voice.
- Keep it short. The page has very little text on purpose. A heading should fit on one or two lines, about as long as the English one.
- Address the reader informally where that is usual on a product page (du, tú, sen). The table below names the exceptions.
- No em dashes. No exclamation marks.

## What stays unchanged

- Names: GetContext, Git, GitHub, Claude, Claude Code, Codex, OpenCode, T3 Code, Windows, SmartScreen, Windows Credential Manager, MIT, Shilo.
- Placeholders in braces, such as `{platform}`.
- Labels the screenshots show in English, where an image description quotes them: To review, Uncommitted, Changed. The app has no translations yet, so the label on screen is the English one.

## Terms

- Use the Git words developers in that language use day to day. Where they keep the English word (commit, branch, worktree, pull request, prompt, repo), keep it too. Where Git's or GitHub's own translation is the common word, use that.
- "More info" and "Run anyway" in `download.help.body` are buttons in a Windows dialog. Use the exact wording Windows shows in that language.
- "agent" means an AI coding agent such as Claude Code.

## Languages

| File | Language | Notes |
|---|---|---|
| `es.json` | Spanish | Neutral, international Spanish. |
| `zh-Hans.json` | Chinese, Simplified | Full-width punctuation. A space between Chinese and Latin words is not needed around names. |
| `pt-BR.json` | Portuguese, Brazil | |
| `ja.json` | Japanese | Polite plain style (です/ます) for sentences, noun phrases for headings. |
| `de.json` | German | "du". Watch length: prefer the shorter wording. |
| `fr.json` | French | "tu" is unusual on product pages; use "vous". A non-breaking space before ? and : as usual. |
| `ko.json` | Korean | Polite style (합니다/해요), noun phrases for headings. |
| `tr.json` | Turkish | |
| `id.json` | Indonesian | |
