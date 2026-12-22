import { expect, test } from 'vitest';
import { highlightLanguage } from './language';

test('common project files are colored by name or extension', () => {
  const language = (path: string) => highlightLanguage(path, 10, 100);
  expect(['src/App.tsx', 'a.jsx', 'style.css', 'index.html', 'App.svelte', 'README.md', 'ci.yml', 'main.go', 'Program.cs', 'deploy/Dockerfile', 'player.gd']
    .map(language)).toEqual(['tsx', 'jsx', 'css', 'html', 'svelte', 'markdown', 'yml', 'go', 'csharp', 'dockerfile', 'gdscript']);
  expect(language('App.csproj')).toBe('xml');
  expect(language('src/ICON.SVG')).toBe('xml');
  expect(language('src/App.TSX')).toBe('tsx');
});

test('unknown and very large files stay plain', () => {
  expect(highlightLanguage('LICENSE', 10, 100)).toBe('text');
  expect(highlightLanguage('dir.ts/notes', 10, 100)).toBe('text');
  expect(highlightLanguage('a.ts', 2_001, 100)).toBe('text');
  expect(highlightLanguage('a.ts', 10, 160_001)).toBe('text');
});
