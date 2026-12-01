const repos = {
  'api-server': [
    { id: 'auth', branch: 'claude/fix-auth-a3f2', tool: 'Claude', changing: true, ahead: 2, files: ['src/auth/session.ts', 'src/auth/refresh.ts', 'src/auth/index.ts', 'tests/auth.test.ts', 'package.json'] },
    { id: 'detached', branch: 'Detached HEAD', tool: 'Codex', files: ['src/db/pool.ts', 'README.md'] },
    { id: 'api-main', branch: 'main', files: [] },
  ],
  'billing-service': [
    { id: 'retry', branch: 'codex/retry-queue-7c1e', tool: 'Codex', changing: true, files: ['src/queue/retry.ts', 'src/queue/retry.test.ts'] },
    { id: 'billing-main', branch: 'main', files: [] },
  ],
  'web-app': [
    { id: 'nav', branch: 't3/nav-polish', tool: 'T3 Code', ahead: 1, files: ['src/routes/+layout.svelte'] },
    { id: 'web-main', branch: 'main', files: ['src/lib/stores/theme.ts'] },
  ],
};

const diffs = {
  'src/auth/session.ts': [38,
    ' import { verify } from "./jwt";',
    ' import type { Request, Response, NextFunction } from "express";',
    ' ',
    ' export async function requireSession(',
    '   req: Request,',
    '   res: Response,',
    '   next: NextFunction,',
    ' ) {',
    '-  const token = req.headers.authorization?.split(" ")[1];',
    '+  const [scheme, token] = req.headers.authorization?.split(" ") ?? [];',
    '+  if (scheme?.toLowerCase() !== "bearer" || !token) {',
    '+    return res.status(401).json({ error: "Missing bearer token" });',
    '+  }',
    ' ',
    '   try {',
    '-    req.session = verify(token ?? "");',
    '+    req.session = verify(token);',
    '     return next();',
    '   } catch {',
    '     return res.status(401).json({ error: "Invalid session" });',
    '   }',
    ' }',
  ],
  'src/auth/refresh.ts': [1, '+import { rotate } from "./keys";', '+', '+export async function refreshSession(token: string) {', '+  return rotate(token);', '+}'],
  'src/auth/index.ts': [1, ' export { requireSession } from "./session";', '+export { refreshSession } from "./refresh";'],
  'tests/auth.test.ts': [22, ' describe("requireSession", () => {', '+  it("rejects non-bearer credentials", async () => {', '+    const response = await request(app).get("/account").set("Authorization", "Basic x");', '+    expect(response.status).toBe(401);', '+  });', ' });'],
  'package.json': [8, '   "scripts": {', '-    "test": "vitest"', '+    "test": "vitest run"', '   }'],
  'src/db/pool.ts': [10, '-const maxConnections = 4;', '+const maxConnections = 8;'],
  'README.md': [1, ' # API server', '+Run `npm test` before pushing.'],
  'src/queue/retry.ts': [4, '-  return 500;', '+  return Math.min(500 * 2 ** attempt, 30_000);'],
  'src/queue/retry.test.ts': [15, '+expect(delayFor(10)).toBe(30_000);'],
  'src/routes/+layout.svelte': [6, '-<nav class="top">', '+<nav class="top" aria-label="Primary">'],
  'src/lib/stores/theme.ts': [2, '-const defaultTheme = "dark";', '+const defaultTheme = "system";'],
};

const history = {
  'api-server': ['Add refresh-token rotation', 'Cache user lookups in session middleware'],
  'billing-service': ['Add exponential backoff to retry queue'],
  'web-app': ['Fix header overflow on narrow viewports'],
};

const cleanup = [
  { name: 'Rebuildable files', size: '2.4 GB', detail: 'Dependencies and build output', items: ['api-server · node_modules', 'web-app · .svelte-kit'], proof: 'The app will permanently remove the items listed below. Reinstall dependencies or run a build to recreate them.' },
  { name: 'Finished worktrees', size: '1.4 GB', detail: 'Clean and merged', items: ['web-app · t3/fix-login-redirect'], proof: 'The checkout has no local changes and its commits are in main. The app will recheck this before removing the checkout.' },
  { name: 'Needs review', size: '900 MB', detail: 'May contain unique work', items: ['api-server · codex/session-metrics — untracked files', 'billing-service · orphaned checkout — Git registration missing'] },
  { name: 'Kept', size: '800 MB', detail: 'Active or protected', items: ['billing-service · codex/retry-queue-7c1e — active worktree'] },
];
