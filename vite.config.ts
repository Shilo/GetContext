import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';
import { withoutGplGrammars } from './scripts/gpl-grammars.ts';

export default defineConfig({
  plugins: [svelte(), withoutGplGrammars()],
  clearScreen: false,
  // The diff and its worker load after the first paint. Discover both up
  // front so a cold dev server never reloads an in-progress review for them.
  optimizeDeps: { include: ['@pierre/diffs', '@pierre/diffs/worker'] },
  build: { target: 'chrome130' },
  // English is registered before any test, so modules that translate return the source text.
  // CSS stays readable, so contrast.test.ts can measure the color tokens.
  test: { css: true, include: ['src/**/*.test.ts', 'demo/**/*.test.ts', 'site/**/*.test.ts'], setupFiles: ['src/i18n.ts'] },
});
