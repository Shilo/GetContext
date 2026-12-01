import './style.css';

const loadViewer = {
  pierre: () => import('./pierre.js'),
  codemirror: () => import('./codemirror.js'),
  'codemirror-git': () => import('./codemirror.js'),
};
const data = await (await fetch('/fixture.json')).json();
const target = document.querySelector('#viewer');
const engine = new URL(location.href).searchParams.get('viewer');
const { mount } = await loadViewer[engine]();
const start = performance.now();
const viewer = mount(target, data, engine === 'codemirror-git');
window.viewer = viewer;
await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
window.mountMs = performance.now() - start;
