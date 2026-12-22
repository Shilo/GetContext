// The orders API: a small TypeScript service on Node's http module.
import { addCheckout, branchLine, daysAgo, hoursAgo, mainLine, minutesAgo, newRepository } from '../model';
import type { CommitInput, DemoRepository, Excerpt } from '../model';

const sam = { name: 'Sam Ortiz', email: 'sam@example.com' };
const priya = { name: 'Priya Raman', email: 'priya@example.com' };
const maya = { name: 'Maya Chen', email: 'maya@example.com' };

const files: Record<string, string> = {
  'README.md': `# api

Orders and products for the storefront. Node 22, no framework.

## Run

\`\`\`sh
npm install
npm run dev
\`\`\`

The server listens on \`PORT\` (default 8787).
`,
  'package.json': `{
  "name": "api",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "node --watch --experimental-strip-types src/server.ts",
    "test": "node --test --experimental-strip-types tests/"
  },
  "dependencies": {
    "postgres": "^3.4.5"
  },
  "devDependencies": {
    "@types/node": "^22.13.1",
    "typescript": "^5.7.3"
  }
}
`,
  'package-lock.json': `{
  "name": "api",
  "lockfileVersion": 3,
  "requires": true,
  "packages": {
    "node_modules/postgres": {
      "version": "3.4.5",
      "license": "Unlicense"
    }
  }
}
`,
  'tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2023",
    "module": "NodeNext",
    "strict": true,
    "noEmit": true,
    "allowImportingTsExtensions": true
  },
  "include": ["src", "tests"]
}
`,
  'src/config.ts': `export const config = {
  port: Number(process.env.PORT ?? 8787),
  databaseUrl: process.env.DATABASE_URL ?? 'postgres://localhost/shop',
  corsOrigin: process.env.CORS_ORIGIN ?? 'http://localhost:5173',
};
`,
  'src/db.ts': `import postgres from 'postgres';
import { config } from './config.ts';

export const sql = postgres(config.databaseUrl, { max: 10 });
`,
  'src/server.ts': `import { createServer } from 'node:http';
import { config } from './config.ts';
import { authenticate } from './middleware/auth.ts';
import { handleOrders } from './routes/orders.ts';
import { handleProducts } from './routes/products.ts';

const server = createServer(async (request, response) => {
  response.setHeader('Access-Control-Allow-Origin', config.corsOrigin);
  const url = new URL(request.url ?? '/', 'http://localhost');
  try {
    if (url.pathname.startsWith('/api/products')) return await handleProducts(request, response, url);
    const key = await authenticate(request);
    if (url.pathname.startsWith('/api/orders')) return await handleOrders(request, response, key);
    response.writeHead(404).end();
  } catch (error) {
    console.error(error);
    response.writeHead(500).end();
  }
});

server.listen(config.port, () => console.log(\`api on :\${config.port}\`));
`,
  'src/middleware/auth.ts': `import type { IncomingMessage } from 'node:http';
import { sql } from '../db.ts';

export class Unauthorized extends Error {}

/** The API key's ID, from the Authorization header. */
export async function authenticate(request: IncomingMessage): Promise<string> {
  const token = request.headers.authorization?.replace(/^Bearer /, '');
  if (!token) throw new Unauthorized();
  const [row] = await sql\`select id from api_keys where token = \${token} and revoked_at is null\`;
  if (!row) throw new Unauthorized();
  return row.id;
}
`,
  'src/routes/products.ts': `import type { IncomingMessage, ServerResponse } from 'node:http';
import { sql } from '../db.ts';

export async function handleProducts(_request: IncomingMessage, response: ServerResponse, url: URL) {
  const slug = url.pathname.split('/')[3];
  const rows = slug
    ? await sql\`select * from products where slug = \${slug}\`
    : await sql\`select * from products where listed order by position\`;
  if (slug && !rows.length) return response.writeHead(404).end();
  response.writeHead(200, { 'Content-Type': 'application/json' }).end(JSON.stringify(slug ? rows[0] : rows));
}
`,
  'src/routes/orders.ts': `import type { IncomingMessage, ServerResponse } from 'node:http';
import { sql } from '../db.ts';

async function body(request: IncomingMessage): Promise<unknown> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export async function handleOrders(request: IncomingMessage, response: ServerResponse, apiKey: string) {
  if (request.method !== 'POST') return response.writeHead(405).end();
  const order = await body(request) as { lines: { id: string; quantity: number }[] };
  if (!order.lines?.length) return response.writeHead(400).end('An order needs at least one line.');
  const [created] = await sql\`insert into orders (api_key, lines) values (\${apiKey}, \${sql.json(order.lines)}) returning id\`;
  response.writeHead(201, { 'Content-Type': 'application/json' }).end(JSON.stringify(created));
}
`,
  'tests/orders.test.ts': `import { test } from 'node:test';
import assert from 'node:assert/strict';

test('rejects an empty order', async () => {
  const response = await fetch('http://localhost:8787/api/orders', {
    method: 'POST', headers: { Authorization: 'Bearer test-key' }, body: JSON.stringify({ lines: [] }),
  });
  assert.equal(response.status, 400);
});
`,
};

const x = (path: string, at: number, before: string, after: string, kind?: Excerpt['kind']): Excerpt => ({ path, at, before, after, kind });

const history: CommitInput[] = [
  { subject: 'fix(orders): reject orders without lines (#58)', author: sam, at: hoursAgo(20),
    excerpts: [x('src/routes/orders.ts', 12, `  const order = await body(request) as { lines: { id: string; quantity: number }[] };
  const [created] = await sql\`insert into orders (api_key, lines) values (\${apiKey}, \${sql.json(order.lines)}) returning id\`;`,
    `  const order = await body(request) as { lines: { id: string; quantity: number }[] };
  if (!order.lines?.length) return response.writeHead(400).end('An order needs at least one line.');
  const [created] = await sql\`insert into orders (api_key, lines) values (\${apiKey}, \${sql.json(order.lines)}) returning id\`;`),
    x('tests/orders.test.ts', 1, '', files['tests/orders.test.ts'], 'added')] },
  { subject: 'feat(products): only list products marked as listed (#56)', author: priya, at: daysAgo(2),
    excerpts: [x('src/routes/products.ts', 6, `    : await sql\`select * from products order by position\`;`, `    : await sql\`select * from products where listed order by position\`;`)] },
  { subject: 'feat(auth): ignore revoked API keys (#55)', author: maya, at: daysAgo(4),
    excerpts: [x('src/middleware/auth.ts', 10, `  const [row] = await sql\`select id from api_keys where token = \${token}\`;`,
      `  const [row] = await sql\`select id from api_keys where token = \${token} and revoked_at is null\`;`)] },
  { subject: 'chore: run TypeScript directly with --experimental-strip-types (#53)', author: sam, at: daysAgo(7),
    excerpts: [x('package.json', 5, `    "dev": "tsx watch src/server.ts",
    "test": "tsx --test tests/"`, `    "dev": "node --watch --experimental-strip-types src/server.ts",
    "test": "node --test --experimental-strip-types tests/"`)] },
  { subject: 'feat(server): CORS origin from the environment (#51)', author: priya, at: daysAgo(10),
    excerpts: [x('src/config.ts', 1, `export const config = {
  port: Number(process.env.PORT ?? 8787),
  databaseUrl: process.env.DATABASE_URL ?? 'postgres://localhost/shop',
};`, `export const config = {
  port: Number(process.env.PORT ?? 8787),
  databaseUrl: process.env.DATABASE_URL ?? 'postgres://localhost/shop',
  corsOrigin: process.env.CORS_ORIGIN ?? 'http://localhost:5173',
};`)] },
  { subject: 'feat: orders and products endpoints', author: maya, at: daysAgo(16),
    excerpts: [x('src/server.ts', 1, '', files['src/server.ts'], 'added')] },
  { subject: 'chore: initial commit', author: maya, at: daysAgo(18),
    excerpts: [x('README.md', 1, '', '# api\n\nOrders and products for the storefront.\n', 'added')] },
];

const rateLimit = `import type { IncomingMessage, ServerResponse } from 'node:http';

export interface Limit {
  /** Requests allowed per window. */
  max: number;
  windowMs: number;
}

const hits = new Map<string, { count: number; resetAt: number }>();

/**
 * A fixed window per API key. Returns false and answers 429 when the key is
 * over its limit, with Retry-After in seconds.
 */
export function allow(key: string, limit: Limit, response: ServerResponse, now = Date.now()): boolean {
  const entry = hits.get(key);
  if (!entry || entry.resetAt <= now) {
    hits.set(key, { count: 1, resetAt: now + limit.windowMs });
    return true;
  }
  entry.count += 1;
  if (entry.count <= limit.max) return true;
  const retryAfter = Math.ceil((entry.resetAt - now) / 1000);
  response.writeHead(429, { 'Retry-After': String(retryAfter) }).end('Too many orders. Try again shortly.');
  return false;
}

export function clientKey(request: IncomingMessage, apiKey: string): string {
  return \`\${apiKey}:\${request.socket.remoteAddress ?? 'unknown'}\`;
}
`;

const ordersLimited = files['src/routes/orders.ts']
  .replace(`import { sql } from '../db.ts';`, `import { sql } from '../db.ts';
import { allow, clientKey } from '../middleware/rate-limit.ts';

const ORDER_LIMIT = { max: 20, windowMs: 60_000 };`)
  .replace(`  if (request.method !== 'POST') return response.writeHead(405).end();`, `  if (request.method !== 'POST') return response.writeHead(405).end();
  if (!allow(clientKey(request, apiKey), ORDER_LIMIT, response)) return;`);

// Main changed the same lines after the rate limit branch started, so updating that branch shows a conflict.
const ordersCapped = files['src/routes/orders.ts']
  .replace(`import { sql } from '../db.ts';`, `import { sql } from '../db.ts';

const MAX_BODY = 64 * 1024;`)
  .replace(`  if (request.method !== 'POST') return response.writeHead(405).end();`, `  if (request.method !== 'POST') return response.writeHead(405).end();
  if (Number(request.headers['content-length']) > MAX_BODY) return response.writeHead(413).end('This order is too large.');`);

const rateLimitTest = `import { test } from 'node:test';
import assert from 'node:assert/strict';
import { allow } from '../src/middleware/rate-limit.ts';

function fakeResponse() {
  const sent: { status?: number; headers?: Record<string, string> } = {};
  return {
    sent,
    writeHead(status: number, headers: Record<string, string>) {
      Object.assign(sent, { status, headers });
      return { end() {} };
    },
  };
}

test('allows up to the limit, then answers 429', () => {
  const limit = { max: 2, windowMs: 60_000 };
  const response = fakeResponse();
  assert.equal(allow('key-a', limit, response as never, 0), true);
  assert.equal(allow('key-a', limit, response as never, 10), true);
  assert.equal(allow('key-a', limit, response as never, 20), false);
  assert.equal(response.sent.status, 429);
  assert.equal(response.sent.headers?.['Retry-After'], '60');
});

test('starts a new window after it ends', () => {
  const limit = { max: 1, windowMs: 1000 };
  const response = fakeResponse();
  assert.equal(allow('key-b', limit, response as never, 0), true);
  assert.equal(allow('key-b', limit, response as never, 1500), true);
});
`;

const rateLimitDocs = `# Rate limits

Order creation is limited per API key and client address:

| Endpoint | Limit |
| --- | --- |
| \`POST /api/orders\` | 20 requests per minute |

Over the limit, the API answers \`429 Too Many Requests\` with a
\`Retry-After\` header in seconds. Clients should wait that long and retry
once; the storefront shows "Too many orders. Try again shortly."

Counts live in memory, so each API instance limits on its own.
`;

const healthRoute = `import type { ServerResponse } from 'node:http';
import { sql } from '../db.ts';

/** Answers 200 while the database does, and 503 when it does not. */
export async function health(response: ServerResponse) {
  try {
    await sql\`select 1\`;
    response.writeHead(200, { 'Content-Type': 'application/json' }).end('{"status":"ok"}');
  } catch {
    response.writeHead(503, { 'Content-Type': 'application/json' }).end('{"status":"down"}');
  }
}
`;

const configWithLogs = files['src/config.ts'].replace(`  corsOrigin: process.env.CORS_ORIGIN ?? 'http://localhost:5173',`,
  `  corsOrigin: process.env.CORS_ORIGIN ?? 'http://localhost:5173',
  logLevel: (process.env.LOG_LEVEL ?? 'info') as 'debug' | 'info' | 'warn' | 'error',`);

const readmeWithEnv = files['README.md'].replace('The server listens on `PORT` (default 8787).\n', `## Environment

| Variable | Default |
| --- | --- |
| \`PORT\` | 8787 |
| \`DATABASE_URL\` | postgres://localhost/shop |
| \`CORS_ORIGIN\` | http://localhost:5173 |
| \`LOG_LEVEL\` | info |
`);

export function api(): DemoRepository {
  const repository = newRepository('api', 'api', 'C:\\Code\\api', 'https://github.com/example/api.git');
  const main = mainLine(repository, files, history);
  const newest = branchLine(repository, main, [{
    subject: 'fix(orders): refuse orders over 64 KB (#60)', author: priya, at: minutesAgo(50), files: { 'src/routes/orders.ts': ordersCapped },
  }]);

  addCheckout(repository, {
    id: 'api-main', path: 'C:\\Code\\api', branch: 'main', tool: null, main: true,
    head: newest, fork: newest, base: null, lastChanged: minutesAgo(38),
    working: { 'src/config.ts': configWithLogs, 'README.md': readmeWithEnv },
    ai: {
      findings: [{ path: 'src/config.ts', find: 'logLevel:',
        text: 'LOG_LEVEL is cast, not checked: LOG_LEVEL=verbose passes through as a level nothing understands. Validate it against the four names.' }],
      walk: [
        { path: 'src/config.ts', why: 'The new setting and its default.' },
        { path: 'README.md', why: 'Documents every environment variable, including the new one.' },
      ],
      commit: `feat(config): add LOG_LEVEL and document the environment

Read LOG_LEVEL with an info default, and list every variable the
server reads in the README.`,
      pullRequest: 'Add LOG_LEVEL\n\nAdds a LOG_LEVEL setting and documents the environment.',
    },
  });
  const limited = branchLine(repository, main, [{
    subject: 'feat(orders): rate limit order creation per API key', at: hoursAgo(1.4),
    body: 'A fixed one-minute window per key and client address. Over the limit the API answers 429 with Retry-After.',
    files: { 'src/middleware/rate-limit.ts': rateLimit, 'src/routes/orders.ts': ordersLimited, 'tests/rate-limit.test.ts': rateLimitTest },
  }]);
  addCheckout(repository, {
    id: 'api-rate-limits', path: 'C:\\Code\\api\\.claude\\worktrees\\rate-limits', branch: 'claude/rate-limits',
    tool: 'claude', head: limited, fork: main, base: 'main', upstream: null,
    working: { 'docs/rate-limits.md': rateLimitDocs }, untracked: ['docs/rate-limits.md'], lastChanged: minutesAgo(15),
    ai: {
      findings: [
        { path: 'src/middleware/rate-limit.ts', find: 'const hits = new Map',
          text: 'Entries are never removed, so every key and address that ever ordered stays in memory. Drop expired windows, or sweep the map on a timer.' },
        { path: 'src/middleware/rate-limit.ts', find: 'request.socket.remoteAddress',
          text: 'Behind the load balancer every request has the balancer’s address, so all clients of one key share a single window. Use X-Forwarded-For from the trusted proxy.' },
      ],
      walk: [
        { path: 'src/middleware/rate-limit.ts', why: 'Start here: the fixed window and the 429 answer.' },
        { path: 'src/routes/orders.ts', why: 'Where order creation calls allow() before touching the database.' },
        { path: 'tests/rate-limit.test.ts', why: 'The limit, the 429 and a new window.' },
        { path: 'docs/rate-limits.md', why: 'What clients are told about the limit.' },
      ],
      commit: 'docs: explain the order rate limit and Retry-After',
      pullRequest: `Rate limit order creation

## What changed
- 20 orders per minute per API key and client address
- Over the limit: \`429\` with \`Retry-After\`
- Docs for API clients in \`docs/rate-limits.md\`

## Testing
- \`npm test\` covers the limit and a new window`,
    },
  });

  addCheckout(repository, {
    id: 'api-healthcheck', path: 'C:\\Users\\dev\\.t3\\worktrees\\api\\healthcheck', branch: 't3/healthcheck', tool: 't3',
    head: main, fork: main, base: 'main', lastChanged: daysAgo(3.5),
    // Older than the To review list reaches, so this one shows only under Uncommitted.
    working: { 'src/routes/health.ts': healthRoute }, untracked: ['src/routes/health.ts'],
    ai: {
      findings: [],
      walk: [{ path: 'src/routes/health.ts', why: 'One route: 200 while the database answers, 503 when it does not.' }],
      commit: 'feat(health): add a health check route',
      pullRequest: 'Add a health check\n\nAnswers 200 while the database does, and 503 when it does not.',
    },
  });
  addCheckout(repository, {
    id: 'api-retry-queue', path: 'D:\\worktrees\\api\\retry-queue', branch: 'fix/retry-queue', tool: null,
    head: main, fork: main, base: 'main', lastChanged: daysAgo(12),
  });
  return repository;
}
