import hljs from 'highlight.js/lib/core';
import typescript from 'highlight.js/lib/languages/typescript';
import rust from 'highlight.js/lib/languages/rust';
import python from 'highlight.js/lib/languages/python';
hljs.registerLanguage('typescript', typescript); hljs.registerLanguage('rust', rust); hljs.registerLanguage('python', python);
document.body.innerHTML = hljs.highlight('const a = 1', { language: 'typescript' }).value;