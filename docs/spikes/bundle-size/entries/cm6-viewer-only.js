import { EditorView, lineNumbers } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { syntaxHighlighting, defaultHighlightStyle } from '@codemirror/language';
import { javascript } from '@codemirror/lang-javascript';
new EditorView({ doc: 'x', extensions: [lineNumbers(), syntaxHighlighting(defaultHighlightStyle), EditorState.readOnly.of(true), javascript({typescript:true})], parent: document.body });