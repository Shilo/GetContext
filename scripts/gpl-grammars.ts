import type { Plugin } from 'vite';

/** Shiki files whose sources are under the GPL. GetContext is MIT licensed, so no build ships them. */
export const gplGrammars = ['ada', 'ahk2', 'gnuplot', 'nginx', 'org', 'racket'];
export const gplThemes = ['aurora-x'];

const langFile = new RegExp(`/@shikijs/langs/dist/(${gplGrammars.join('|')})\\.mjs$`);
const themeFile = new RegExp(`/@shikijs/themes/dist/(${gplThemes.join('|')})\\.mjs$`);
// Text only the originals contain: a grammar's own scope name, and colors of the aurora-x theme.
const original = new RegExp(`scopeName[\\\\"'\`]*:\\s*[\\\\"'\`]+source\\.(${gplGrammars.join('|')})\\b|#576dafc5`, 'i');

/**
 * Replaces those files with empty ones: the grammars color nothing, so such a file reads as plain text.
 * The build fails if an original gets in anyway, or if Shiki moves a file this expects to replace.
 */
export function withoutGplGrammars(): Plugin {
  const replaced = new Set<string>();
  return {
    name: 'without-gpl-grammars',
    apply: 'build',
    enforce: 'pre',
    load(id) {
      const path = id.replaceAll('\\', '/');
      const lang = langFile.exec(path)?.[1];
      const theme = themeFile.exec(path)?.[1];
      if (lang) {
        replaced.add(lang);
        return `export default [{ name: '${lang}', scopeName: 'text.${lang}', patterns: [], repository: {} }]`;
      }
      if (theme) {
        replaced.add(theme);
        return `export default { name: '${theme}', type: 'dark', colors: {}, settings: [] }`;
      }
    },
    generateBundle(_options, bundle) {
      const missed = [...gplGrammars, ...gplThemes].filter((name) => !replaced.has(name));
      if (missed.length) this.error(`Shiki files under the GPL were not found to replace: ${missed.join(', ')}. See scripts/gpl-grammars.ts`);
      for (const file of Object.values(bundle)) {
        const text = file.type === 'chunk' ? file.code : typeof file.source === 'string' ? file.source : new TextDecoder().decode(file.source);
        if (original.test(text)) this.error(`${file.fileName} contains a Shiki grammar or theme under the GPL. See scripts/gpl-grammars.ts`);
      }
    },
  };
}
