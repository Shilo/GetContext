// The live demo: the real app over an in-memory backend with sample repositories.
import { installDemo } from './backend';

installDemo(new URLSearchParams(location.search));
// Imported only now, so the app's clients find the demo backend when they are created.
await import('../src/main');

// When the website embeds the demo, tell it once the first diff has painted so it can reveal the frame.
if (window.parent !== window) {
  const painted = () => document.querySelector('.viewport:not(.waiting)') !== null;
  // The page numbers each start, so it can ignore a late message from a demo it has since restarted.
  const run = new URLSearchParams(location.search).get('run');
  const announce = () => window.parent.postMessage({ type: 'getcontext-demo:ready', run }, location.origin);
  if (painted()) announce();
  else {
    const observer = new MutationObserver(() => {
      if (!painted()) return;
      observer.disconnect();
      announce();
    });
    observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['class'] });
  }
}
