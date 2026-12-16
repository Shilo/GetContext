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
  test: { include: ['src/**/*.test.ts', 'demo/**/*.test.ts', 'site/**/*.test.ts'] },
});
