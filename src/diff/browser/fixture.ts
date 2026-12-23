import '../../i18n';
import { mount } from 'svelte';
import DiffViewer from '../../components/DiffViewer.svelte';

const params = new URLSearchParams(location.search);
const fixture = params.get('fixture');
const path = fixture === 'highlight' ? 'src/example.ts' : 'src/example.txt';
const large = fixture === 'limited';
const start = fixture === 'offset' ? 5 : 1;
const added = Array.from({ length: large ? 2_100 : 240 }, (_, i) =>
  i === 229 ? 'const addedMarker = true;' : `const line${i + 1} = ${i + 1};`);
const deleted = [
  `diff --git a/${path} b/${path}`, 'deleted file mode 100644', `--- a/${path}`, '+++ /dev/null', '@@ -1,2 +0,0 @@', '-first line', '-second line', '',
].join('\n');
const patch = fixture === 'deleted' ? deleted : [
  `diff --git a/${path} b/${path}`,
  `--- a/${path}`,
  `+++ b/${path}`,
  `@@ -${start} +${start},${added.length} @@`,
  '-const removedMarker = false;',
  ...added.map((line) => `+${line}`),
  '',
].join('\n');

mount(DiffViewer, {
  target: document.querySelector('#app')!,
  props: {
    path: large ? 'src/large.ts' : path,
    patch: fixture === 'invalid' ? patch.replace('@@ -1 ', '@@ -2,3 ') : patch,
    split: params.has('split'),
    theme: params.has('light') ? 'light' : 'dark',
    colorblind: params.has('colorblind'),
    state: fixture === 'binary' ? 'binary' : 'text',
  },
});
