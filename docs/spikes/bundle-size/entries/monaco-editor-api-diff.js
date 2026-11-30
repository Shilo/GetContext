import * as monaco from 'monaco-editor/editor/editor.api.js';
import EditorWorker from 'monaco-editor/editor/editor.worker.js?worker';
self.MonacoEnvironment = { getWorker: () => new EditorWorker() };
const d = monaco.editor.createDiffEditor(document.body, { readOnly: true });
d.setModel({ original: monaco.editor.createModel('a', 'typescript'), modified: monaco.editor.createModel('b', 'typescript') });