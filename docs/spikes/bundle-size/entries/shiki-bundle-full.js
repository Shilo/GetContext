import { codeToHtml } from 'shiki';
document.body.innerHTML = await codeToHtml('const a = 1', { lang: 'typescript', theme: 'github-dark' });