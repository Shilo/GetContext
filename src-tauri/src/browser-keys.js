// The page is the whole app, so browser commands that reload, leave, print or
// save it are switched off. Find, zoom and text editing keep working.
(() => {
  const browserKey = ({ key, code, ctrlKey, altKey }) =>
    key === 'F5' || key === 'F7' || key.startsWith('Browser') ||
    (altKey && !ctrlKey && (key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home')) ||
    (ctrlKey && !altKey && ['KeyR', 'KeyP', 'KeyS', 'KeyU', 'KeyO'].includes(code));

  addEventListener('keydown', (event) => {
    if (!browserKey(event)) return;
    // Added now, so it runs after the app's own handlers, which skip a key
    // that was already prevented.
    const prevent = (late) => late.preventDefault();
    addEventListener('keydown', prevent, { once: true });
    setTimeout(() => removeEventListener('keydown', prevent));
  }, true);

  // The browser's menu offers Refresh and Print. Keep it where it helps with
  // text: in fields and on a selection.
  addEventListener('contextmenu', (event) => {
    const target = event.composedPath()[0];
    const editable = target instanceof Element && target.closest('input, textarea, [contenteditable]');
    if (!editable && !String(getSelection())) event.preventDefault();
  });
})();
