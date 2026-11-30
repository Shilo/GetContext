import { createHighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';
const h = await createHighlighterCore({ themes: [import('shiki/themes/github-dark.mjs'), import('shiki/themes/github-light.mjs')], langs: [import('shiki/langs/typescript.mjs'), import('shiki/langs/rust.mjs'), import('shiki/langs/python.mjs')], engine: createOnigurumaEngine(import('shiki/wasm')) });
document.body.innerHTML = h.codeToHtml('const a = 1', { lang: 'typescript', themes: { light: 'github-light', dark: 'github-dark' } });