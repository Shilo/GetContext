import { mount } from 'svelte';
import App from './App.svelte';
import './shell.css';
import './work.css';

// WebKit (macOS and Linux) neither focuses a control on click nor returns focus when a modal dialog closes, both of
// which WebView2 does. Without them, closing a dialog a click opened would leave keyboard focus on the page itself.
let returnFocus: HTMLElement | undefined;
document.addEventListener('mousedown', (event) => {
  const control = event.target instanceof Element ? event.target.closest('button, summary, select, input, [role="button"]') : null;
  if (!event.defaultPrevented && event.button === 0 && control instanceof HTMLElement && !control.matches(':disabled')) {
    control.focus({ preventScroll: true });
  }
});
document.addEventListener('focusin', (event) => {
  if (event.target instanceof HTMLElement && !event.target.closest('dialog[open]')) returnFocus = event.target;
});
// `close` does not bubble, so listen while it travels down to the dialog.
document.addEventListener('close', () => {
  queueMicrotask(() => {
    const lost = !document.activeElement || document.activeElement === document.body;
    if (lost && returnFocus?.isConnected && !document.querySelector('dialog[open]')) returnFocus.focus({ preventScroll: true });
  });
}, true);

mount(App, { target: document.getElementById('app')! });
