import { FileDiff } from '@pierre/diffs';
const fd = new FileDiff({ diffStyle: 'split' });
fd.render({ oldFile: { name: 'a.ts', contents: 'const a = 1' }, newFile: { name: 'a.ts', contents: 'const a = 2' }, containerWrapper: document.body });