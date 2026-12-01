import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  build: { target: 'chrome130' },
  test: { include: ['src/**/*.test.ts'] },
});
