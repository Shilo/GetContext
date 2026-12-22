import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin } from 'vite';

const here = fileURLToPath(new URL('.', import.meta.url));
const repo = fileURLToPath(new URL('../../../', import.meta.url));

// The prototype reuses the live demo's backend without editing it: these four
// lines are where the demo names its sample data, and the build points them at
// the snapshot. A real version would give the backend a parameter instead.
const swaps: [string, string][] = [
  ['const repositories: DemoRepository[] = [storefront(), api(), designTokens()];',
    'const repositories: DemoRepository[] = (globalThis as any).__SNAPSHOT__.repositories;'],
  ["const codeRoot: RootFolder = { id: 1, path: 'C:\\\\Code' };",
    'const codeRoot: RootFolder = { id: 1, path: (globalThis as any).__SNAPSHOT__.root };'],
  ["const DEFAULT_CHECKOUT = 'storefront-checkout-redesign';",
    'const DEFAULT_CHECKOUT: string = (globalThis as any).__SNAPSHOT__.selected;'],
  ['storefrontNotes.map((seed) => ({', '([] as typeof storefrontNotes).map((seed) => ({'],
];

function snapshotBackend(): Plugin {
  return {
    name: 'snapshot-backend',
    enforce: 'pre',
    transform(code, id) {
      if (!id.replaceAll('\\', '/').split('?')[0].endsWith('/demo/backend.ts')) return null;
      for (const [from, to] of swaps) {
        if (!code.includes(from)) this.error(`The demo backend changed; the prototype no longer finds: ${from}`);
        code = code.replace(from, to);
      }
      return { code, map: null };
    },
  };
}

export default defineConfig({
  root: here,
  base: './',
  publicDir: `${repo}public`,
  cacheDir: `${repo}node_modules/.vite-web-snapshot`,
  plugins: [snapshotBackend(), svelte({ configFile: `${repo}svelte.config.js` })],
  // The app's clients use the window.__GETCONTEXT_TEST_*__ backends only when this is true, as in the live demo.
  define: { 'import.meta.env.DEV': 'true' },
  clearScreen: false,
  optimizeDeps: { include: ['@pierre/diffs', '@pierre/diffs/worker'] },
  server: { port: 1422, strictPort: true, fs: { allow: [repo] } },
});
