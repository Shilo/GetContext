import { build } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import fs from 'node:fs'; import path from 'node:path'; import zlib from 'node:zlib';

fs.mkdirSync('src', { recursive: true }); fs.mkdirSync('entries', { recursive: true });
fs.writeFileSync('src/App.svelte', `<script>
  let count = $state(0);
  let doubled = $derived(count * 2);
</script>
<button onclick={() => count++}>clicks {count} / {doubled}</button>
`);

const SHIKI_LANGS = `[import('shiki/langs/typescript.mjs'), import('shiki/langs/rust.mjs'), import('shiki/langs/python.mjs')]`;
const SHIKI_THEMES = `[import('shiki/themes/github-dark.mjs'), import('shiki/themes/github-light.mjs')]`;
const E = {
  'svelte-baseline': `import { mount } from 'svelte'; import App from '../src/App.svelte';
mount(App, { target: document.body });`,
  'cm6-viewer-only': `import { EditorView, lineNumbers } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { syntaxHighlighting, defaultHighlightStyle } from '@codemirror/language';
import { javascript } from '@codemirror/lang-javascript';
new EditorView({ doc: 'x', extensions: [lineNumbers(), syntaxHighlighting(defaultHighlightStyle), EditorState.readOnly.of(true), javascript({typescript:true})], parent: document.body });`,
  'cm6-merge-3langs': `import { EditorView, lineNumbers, highlightSpecialChars } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { syntaxHighlighting, defaultHighlightStyle, foldGutter } from '@codemirror/language';
import { MergeView, unifiedMergeView } from '@codemirror/merge';
import { javascript } from '@codemirror/lang-javascript';
import { rust } from '@codemirror/lang-rust';
import { python } from '@codemirror/lang-python';
import { search, highlightSelectionMatches } from '@codemirror/search';
const ext = [lineNumbers(), highlightSpecialChars(), foldGutter(), syntaxHighlighting(defaultHighlightStyle), search(), highlightSelectionMatches(), EditorState.readOnly.of(true), javascript({typescript:true}), rust(), python()];
new MergeView({ a: { doc: 'a', extensions: ext }, b: { doc: 'b', extensions: ext }, parent: document.body });
new EditorView({ doc: 'b', extensions: [...ext, unifiedMergeView({ original: 'a' })], parent: document.body });`,
  'shiki-core-jsengine-3langs': `import { createHighlighterCore } from 'shiki/core';
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript';
const h = await createHighlighterCore({ themes: ${SHIKI_THEMES}, langs: ${SHIKI_LANGS}, engine: createJavaScriptRegexEngine() });
document.body.innerHTML = h.codeToHtml('const a = 1', { lang: 'typescript', themes: { light: 'github-light', dark: 'github-dark' } });`,
  'shiki-core-wasm-3langs': `import { createHighlighterCore } from 'shiki/core';
import { createOnigurumaEngine } from 'shiki/engine/oniguruma';
const h = await createHighlighterCore({ themes: ${SHIKI_THEMES}, langs: ${SHIKI_LANGS}, engine: createOnigurumaEngine(import('shiki/wasm')) });
document.body.innerHTML = h.codeToHtml('const a = 1', { lang: 'typescript', themes: { light: 'github-light', dark: 'github-dark' } });`,
  'shiki-bundle-full': `import { codeToHtml } from 'shiki';
document.body.innerHTML = await codeToHtml('const a = 1', { lang: 'typescript', theme: 'github-dark' });`,
  'hljs-core-3langs': `import hljs from 'highlight.js/lib/core';
import typescript from 'highlight.js/lib/languages/typescript';
import rust from 'highlight.js/lib/languages/rust';
import python from 'highlight.js/lib/languages/python';
hljs.registerLanguage('typescript', typescript); hljs.registerLanguage('rust', rust); hljs.registerLanguage('python', python);
document.body.innerHTML = hljs.highlight('const a = 1', { language: 'typescript' }).value;`,
  'hljs-full': `import hljs from 'highlight.js';
document.body.innerHTML = hljs.highlightAuto('const a = 1').value;`,
  'monaco-editor-api-diff': `import * as monaco from 'monaco-editor/editor/editor.api.js';
import EditorWorker from 'monaco-editor/editor/editor.worker.js?worker';
self.MonacoEnvironment = { getWorker: () => new EditorWorker() };
const d = monaco.editor.createDiffEditor(document.body, { readOnly: true });
d.setModel({ original: monaco.editor.createModel('a', 'typescript'), modified: monaco.editor.createModel('b', 'typescript') });`,
  'monaco-full': `import * as monaco from 'monaco-editor';
monaco.editor.createDiffEditor(document.body, { readOnly: true });`,
  'diff2html-core': `import { html } from 'diff2html';
import 'diff2html/bundles/css/diff2html.min.css';
document.body.innerHTML = html('diff --git a/x b/x\\n--- a/x\\n+++ b/x\\n@@ -1 +1 @@\\n-a\\n+b\\n', { outputFormat: 'side-by-side', matching: 'words' });`,
  'pierre-diffs': `import { FileDiff } from '@pierre/diffs';
const fd = new FileDiff({ diffStyle: 'split' });
fd.render({ oldFile: { name: 'a.ts', contents: 'const a = 1' }, newFile: { name: 'a.ts', contents: 'const a = 2' }, containerWrapper: document.body });`,
  'jsdiff': `import { structuredPatch, diffWordsWithSpace } from 'diff';
console.log(structuredPatch('a','b','x\\n','y\\n'), diffWordsWithSpace('a b','a c'));`,
  'tanstack-svelte-virtual': `import { createVirtualizer } from '@tanstack/svelte-virtual';
console.log(createVirtualizer);`,
};
for (const [k, v] of Object.entries(E)) fs.writeFileSync(`entries/${k}.js`, v);

const only = process.argv[2];
const rows = [];
for (const name of Object.keys(E)) {
  if (only && name !== only) continue;
  const out = path.resolve('dist', name);
  try {
    await build({ logLevel: 'error', configFile: false, plugins: [svelte()], build: { outDir: out, emptyOutDir: true, manifest: true, target: 'es2022', rollupOptions: { input: path.resolve('entries', name + '.js') } }, worker: { format: 'es' } });
  } catch (err) { rows.push({ name, error: String(err).slice(0, 300) }); continue; }
  const man = JSON.parse(fs.readFileSync(path.join(out, '.vite/manifest.json'), 'utf8'));
  const entryKey = Object.keys(man).find(k => man[k].isEntry);
  const initial = new Set();
  const walk = k => { const c = man[k]; if (!c || initial.has(c.file)) return; initial.add(c.file); (c.css || []).forEach(f => initial.add(f)); (c.imports || []).forEach(walk); };
  walk(entryKey);
  const files = [];
  const rec = d => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) { if (f.name !== '.vite') rec(p); } else if (/\.(js|css|wasm)$/.test(f.name)) files.push(p); } };
  rec(out);
  const sum = list => list.reduce((a, p) => { const b = fs.readFileSync(p); a.raw += b.length; a.gz += zlib.gzipSync(b, { level: 9 }).length; return a; }, { raw: 0, gz: 0 });
  const init = sum([...initial].map(f => path.join(out, f)));
  const all = sum(files);
  const wasm = sum(files.filter(f => f.endsWith('.wasm')));
  const kb = n => +(n / 1024).toFixed(1);
  rows.push({ name, files: files.length, initRawKB: kb(init.raw), initGzKB: kb(init.gz), totalRawKB: kb(all.raw), totalGzKB: kb(all.gz), wasmRawKB: kb(wasm.raw) });
}
console.table(rows);
fs.writeFileSync('results.json', JSON.stringify(rows, null, 1));
