import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { withoutGplGrammars } from './scripts/gpl-grammars.ts';

// The live demo for the website: the real frontend with an in-memory backend,
// served from a sub-path (relative base) at /demo/.
export default defineConfig({
  root: 'demo',
  base: './',
  publicDir: '../public',
  plugins: [svelte({ configFile: fileURLToPath(new URL('./svelte.config.js', import.meta.url)) }), withoutGplGrammars()],
  // The app's clients use the window.__GETCONTEXT_TEST_*__ backends only when
  // import.meta.env.DEV is true, so desktop builds never contain that path.
  // The demo installs its backend through those same hooks, so its production
  // build keeps the check true without changing the client files.
  define: { 'import.meta.env.DEV': 'true' },
  clearScreen: false,
  optimizeDeps: { include: ['@pierre/diffs', '@pierre/diffs/worker'] },
  // Visitors arrive in any current browser, so the demo keeps Vite's default targets, not the desktop WebView's.
  build: { outDir: '../_site/demo', emptyOutDir: true },
  server: { port: 1421, strictPort: true, fs: { allow: ['..'] } },
});
