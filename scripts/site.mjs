// Builds and previews the GetContext website (https://shilo.github.io/GetContext/).
//
//   node scripts/site.mjs build   Assemble _site/: the page, brand files and the live demo.
//   node scripts/site.mjs serve   Preview at http://localhost:4173/GetContext/ (page edits show on reload).
//
// GitHub Pages serves the site under /GetContext/, so the preview uses the same sub-path.

import { spawnSync } from 'node:child_process';
import { cpSync, createReadStream, existsSync, mkdirSync, rmSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { basename, extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const out = join(root, '_site');
const BASE = '/GetContext/';

function build() {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  // Provenance notes beside the captures (*.webp.json) are tooling files, not part of the site.
  cpSync(join(root, 'site'), out, { recursive: true, filter: (path) => !path.endsWith('.webp.json') });
  cpSync(join(root, 'public', 'brand'), join(out, 'brand'), { recursive: true });
  cpSync(join(root, 'public', 'og.png'), join(out, 'og.png'));
  // The demo is the real interface with sample data. Vite writes it to _site/demo.
  const vite = join(root, 'node_modules', 'vite', 'bin', 'vite.js');
  const result = spawnSync(process.execPath, [vite, 'build', '--config', 'vite.demo.config.ts'], { cwd: root, stdio: 'inherit' });
  if (result.status !== 0) process.exit(result.status ?? 1);
  console.log(`Built ${out}`);
}

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.wasm': 'application/wasm',
  '.txt': 'text/plain; charset=utf-8',
};

function findFile(folders, path) {
  for (const folder of folders) {
    const candidate = normalize(join(folder, path));
    if (candidate !== folder && !candidate.startsWith(folder + sep)) continue;
    if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
    const index = join(candidate, 'index.html');
    if (existsSync(index)) return index;
  }
  return null;
}

function serve() {
  const built = process.argv.includes('--built');
  // Source folders come first so page edits need no rebuild. The demo always comes from _site.
  const folders = built ? [out] : [join(root, 'site'), join(root, 'public'), out];
  const port = Number(process.env.PORT ?? 4173);
  createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://localhost');
    if (!url.pathname.startsWith(BASE)) {
      const home = url.pathname === '/' || `${url.pathname}/` === BASE;
      response.writeHead(home ? 302 : 404, home ? { Location: BASE + url.search } : {}).end();
      return;
    }
    let path;
    try {
      path = decodeURIComponent(url.pathname.slice(BASE.length));
    } catch {
      response.writeHead(400).end('Bad request'); // A stray % in the address.
      return;
    }
    const file = findFile(folders, path);
    // Like GitHub Pages, a folder without its trailing slash redirects, so its relative links resolve.
    if (file && path && !path.endsWith('/') && basename(file) === 'index.html' && basename(path) !== 'index.html') {
      response.writeHead(301, { Location: `${url.pathname}/${url.search}` }).end();
      return;
    }
    if (!file) {
      const missing = findFile(folders, '404.html');
      response.writeHead(404, { 'Content-Type': TYPES['.html'] });
      if (missing) createReadStream(missing).pipe(response);
      else response.end('Not found');
      return;
    }
    response.writeHead(200, { 'Content-Type': TYPES[extname(file)] ?? 'application/octet-stream', 'Cache-Control': 'no-store' });
    createReadStream(file).pipe(response);
  }).listen(port, 'localhost', () => console.log(`http://localhost:${port}${BASE}`));
}

const command = process.argv[2];
if (command === 'build') build();
else if (command === 'serve') serve();
else {
  console.error('Usage: node scripts/site.mjs build | serve [--built]');
  process.exit(1);
}
