// Shared design tokens, and the small repository a demo clone creates.
import { addCheckout, daysAgo, hoursAgo, mainLine, minutesAgo, newRepository, NOW, USER } from '../model';
import type { CommitInput, DemoRepository } from '../model';

const leo = { name: 'Leo Park', email: 'leo@example.com' };
const priya = { name: 'Priya Raman', email: 'priya@example.com' };

const color = `{
  "color": {
    "ink": { "value": "#1f2421" },
    "muted": { "value": "#66706a" },
    "line": { "value": "#dfe3dd" },
    "page": { "value": "#f6f5f1" },
    "surface": { "value": "#ffffff" },
    "accent": { "value": "#2f6b4f" },
    "accent-strong": { "value": "#24563f" },
    "danger": { "value": "#b3261e" }
  }
}
`;

const files: Record<string, string> = {
  'README.md': `# design-tokens

Colors, type and spacing shared by the storefront and the emails.
\`npm run build\` writes CSS custom properties to \`dist/tokens.css\`.
`,
  'package.json': `{
  "name": "@shop/design-tokens",
  "version": "2.3.0",
  "type": "module",
  "scripts": {
    "build": "node build.js"
  }
}
`,
  'build.js': `import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';

const groups = ['color', 'space', 'type'];
const lines = [':root {'];
for (const group of groups) {
  const tokens = JSON.parse(readFileSync(\`tokens/\${group}.json\`, 'utf8'))[group];
  for (const [name, { value }] of Object.entries(tokens)) lines.push(\`  --\${group}-\${name}: \${value};\`);
}
lines.push('}');
mkdirSync('dist', { recursive: true });
writeFileSync('dist/tokens.css', lines.join('\\n') + '\\n');
`,
  'tokens/color.json': color,
  'tokens/space.json': `{
  "space": {
    "1": { "value": "4px" },
    "2": { "value": "8px" },
    "3": { "value": "12px" },
    "4": { "value": "16px" },
    "6": { "value": "24px" },
    "8": { "value": "32px" }
  }
}
`,
  'tokens/type.json': `{
  "type": {
    "family": { "value": "system-ui, sans-serif" },
    "size-body": { "value": "15px" },
    "size-title": { "value": "28px" },
    "weight-strong": { "value": "600" }
  }
}
`,
};

const history: CommitInput[] = [
  { subject: 'feat(color): add danger and accent-strong (#14)', author: leo, at: daysAgo(2),
    excerpts: [{ path: 'tokens/color.json', at: 7, before: `    "accent": { "value": "#2f6b4f" }
  }`, after: `    "accent": { "value": "#2f6b4f" },
    "accent-strong": { "value": "#24563f" },
    "danger": { "value": "#b3261e" }
  }` }] },
  { subject: 'feat(type): body size 15px (#12)', author: priya, at: daysAgo(9),
    excerpts: [{ path: 'tokens/type.json', at: 4, before: '    "size-body": { "value": "16px" },', after: '    "size-body": { "value": "15px" },' }] },
  { subject: 'feat: build CSS custom properties from JSON', author: leo, at: daysAgo(21),
    excerpts: [{ path: 'build.js', at: 1, before: '', after: files['build.js'], kind: 'added' }] },
];

export function designTokens(): DemoRepository {
  const repository = newRepository('design-tokens', 'design-tokens', 'C:\\Code\\design-tokens', 'https://github.com/example/design-tokens.git');
  const main = mainLine(repository, files, history);
  addCheckout(repository, {
    id: 'design-tokens-main', path: 'C:\\Code\\design-tokens', branch: 'main', tool: null, main: true,
    head: main, fork: main, base: null, lastChanged: hoursAgo(1.2),
    working: { 'tokens/color.json': color.replace('"accent": { "value": "#2f6b4f" }', '"accent": { "value": "#2b6a4c" }')
      .replace('"line": { "value": "#dfe3dd" }', '"line": { "value": "#d9ded6" }') },
    ai: {
      findings: [],
      walk: [{ path: 'tokens/color.json', why: 'Two colors nudged: the accent and the hairline.' }],
      commit: `fix(color): darken accent and line for contrast

The accent reaches 4.5:1 on the page color, and hairlines show on
low-contrast screens.`,
      pullRequest: 'Darken accent and line colors\n\nThe accent now passes 4.5:1 on the page color.',
    },
  });
  return repository;
}

/** What "Clone repository" adds in the demo: a fresh main folder with one commit. */
export function clonedRepository(id: string, name: string, path: string, rootId: number, remote: string): DemoRepository {
  const repository = newRepository(id, name, path, remote);
  repository.rootIds = [rootId];
  const readme = `# ${name}\n\nCloned from ${remote}.\n`;
  const main = mainLine(repository, { 'README.md': readme }, [
    { subject: 'Initial commit', author: USER, at: NOW - 3600 * 24 * 40, excerpts: [{ path: 'README.md', at: 1, before: '', after: readme, kind: 'added' }] },
  ]);
  addCheckout(repository, {
    id: `${id}-main`, path, branch: 'main', tool: null, main: true, head: main, fork: main, base: null, lastChanged: minutesAgo(0),
  });
  return repository;
}
