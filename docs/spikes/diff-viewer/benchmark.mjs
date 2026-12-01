import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { once } from 'node:events';
import os from 'node:os';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { chromium } from 'playwright-core';
import { build } from 'vite';
import { createFixture } from './fixture.mjs';

const fixture = createFixture();
const sampleCount = Number(process.env.DIFF_RUNS ?? 3);
assert(Number.isSafeInteger(sampleCount) && sampleCount > 0);
const engines = ['pierre', 'codemirror', 'codemirror-git'];
const sizes = [1440, 540];
const waitOptions = { timeout: 12_000 };
const round = n => Math.round(n * 10) / 10;

await build({
  configFile: false,
  logLevel: 'error',
  build: { manifest: true },
  worker: {
    format: 'es',
    rolldownOptions: { output: { chunkFileNames: 'assets/worker-chunk-[name]-[hash].js' } },
  },
});

const manifest = JSON.parse(readFileSync('dist/.vite/manifest.json'));
function bundleSize(files) {
  return [...new Set(files)].reduce((sum, file) => {
    const body = readFileSync(join('dist', file));
    return { rawBytes: sum.rawBytes + body.length, gzipBytes: sum.gzipBytes + gzipSync(body).length };
  }, { rawBytes: 0, gzipBytes: 0 });
}
function staticFiles(key, visited = new Set()) {
  if (visited.has(key)) return [];
  visited.add(key);
  const { file, css, imports } = manifest[key];
  return [file, ...(css ?? []), ...(imports ?? []).flatMap(name => staticFiles(name, visited))];
}
const viewerFiles = Object.fromEntries(engines.slice(0, 2).map(name => [name, staticFiles(`${name}.js`)]));
const sharedFiles = staticFiles('index.html');
const assets = readdirSync('dist/assets').map(name => `assets/${name}`);
const bundle = {
  shared: bundleSize([...sharedFiles, 'index.html']),
  pierre: bundleSize(viewerFiles.pierre),
  codemirror: bundleSize(viewerFiles.codemirror),
  worker: bundleSize(assets.filter(name => name.startsWith('assets/worker-'))),
  pierreAllAssets: bundleSize(assets.filter(name => ![...sharedFiles, ...viewerFiles.codemirror].includes(name))),
};

async function probe(page, width) {
  await page.setViewportSize({ width, height: 800 });
  await page.waitForFunction(() => window.viewer?.layout() === 'unified', null, waitOptions);
  return page.evaluate(() => ({
    layout: window.viewer.layout(),
    rowCount: window.viewer.rows().length,
  }));
}

async function scroll(page) {
  await page.mouse.move(300, 400);
  await page.mouse.wheel(0, 360);
  await page.waitForFunction(() => window.viewer.scroller.scrollTop > 0, null, waitOptions);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  return page.evaluate(async () => {
    const { scroller } = window.viewer;
    const nextFrame = () => new Promise(resolve => requestAnimationFrame(resolve));
    const durations = [];
    let emptySamples = 0;
    let previous = await nextFrame();
    const start = previous;
    const startTop = scroller.scrollTop;
    while (previous - start < 2500) {
      scroller.scrollTop += 180;
      const now = await nextFrame();
      durations.push(now - previous);
      previous = now;
      // Sample viewport center, including a collapsed-unchanged placeholder.
      // Shadow roots require a second hit test for Pierre's row.
      let hit = document.elementFromPoint(140, 400);
      if (hit?.shadowRoot) hit = hit.shadowRoot.elementFromPoint(140, 400);
      if (!hit?.closest('[data-line], [data-separator], .cm-line, .cm-deletedLine, .cm-collapsedLine')) {
        emptySamples++;
      }
    }
    return { durations, emptySamples, pixels: scroller.scrollTop - startTop };
  }).then(({ durations, emptySamples, pixels }) => {
    const total = durations.reduce((sum, delta) => sum + delta, 0);
    const sorted = durations.toSorted((a, b) => a - b);
    return {
      fps: round(durations.length * 1000 / total),
      frames: durations.length,
      p95FrameMs: round(sorted[Math.ceil(sorted.length * 0.95) - 1]),
      framesOver20Ms: durations.filter(ms => ms > 20).length,
      emptyCenterSamples: emptySamples,
      pixels,
    };
  });
}

async function jump(page) {
  const locations = [];
  for (const fraction of [0.25, 0.5, 0.75, 0.95]) {
    const position = await page.evaluate(fraction => {
      const { scroller } = window.viewer;
      scroller.scrollTop = (scroller.scrollHeight - scroller.clientHeight) * fraction;
      return scroller.scrollTop;
    }, fraction);
    await page.waitForFunction(() => {
      let hit = document.elementFromPoint(140, 400);
      if (hit?.shadowRoot) hit = hit.shadowRoot.elementFromPoint(140, 400);
      return !!hit?.closest('[data-line], [data-separator], .cm-line, .cm-deletedLine, .cm-collapsedLine');
    }, null, waitOptions);
    locations.push({ fraction, position, mountedRows: await page.evaluate(() => window.viewer.rows().length) });
  }
  return locations;
}

async function copy(page, origin) {
  const expected = fixture.newText.split('\n').slice(0, 200).join('\n');
  const point = async (line, end) => {
    await page.evaluate(line => window.viewer.scrollToLine(line), line);
    const handle = await page.waitForFunction(({ line, end }) => {
      const point = window.viewer.point(line, end);
      return point && point.y >= 0 && point.y < innerHeight ? point : null;
    }, { line, end }, waitOptions);
    return handle.jsonValue();
  };
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin });
  await page.evaluate(() => navigator.clipboard.writeText('benchmark sentinel'));
  const first = await point(1, false);
  await page.mouse.click(first.x, first.y);
  const last = await point(200, true);
  await page.keyboard.down('Shift');
  await page.mouse.click(last.x, last.y);
  await page.keyboard.up('Shift');
  await page.keyboard.press('Control+c');
  const text = await page.evaluate(() => navigator.clipboard.readText());
  return {
    exact: text.replace(/\r\n/g, '\n') === expected,
    copiedLines: text ? text.split(/\r?\n/).length : 0,
    selection: await page.evaluate(() => window.viewer.selection()),
  };
}

async function find(page, query) {
  const start = performance.now();
  await page.evaluate(query => window.viewer.find(query), query);
  await page.waitForFunction(() => window.viewer.search()?.searching === false, null, waitOptions);
  const { matchCount } = await page.evaluate(() => window.viewer.search());
  if (matchCount === 0) return { matchCount, navigated: false, elapsedMs: round(performance.now() - start) };
  await page.evaluate(() => window.viewer.next());
  await page.waitForFunction(query => Array.from(window.viewer.rows()).some(row => {
    const rect = row.getBoundingClientRect();
    return rect.top >= 0 && rect.bottom <= innerHeight && row.textContent.includes(query);
  }), query, waitOptions);
  return { matchCount, navigated: true, elapsedMs: round(performance.now() - start) };
}

const result = {
  environment: {
    date: new Date().toISOString(),
    platform: os.platform(), release: os.release(),
    cpu: os.cpus()[0].model.trim(), logicalCpus: os.cpus().length,
    node: process.version,
    git: execFileSync('git', ['--version'], { encoding: 'utf8' }).trim(),
  },
  fixture: { oldLines: 50_000, newLines: 50_000, additions: 25_200, deletions: 25_200, hunks: 25 },
  bundle,
  runs: [],
};

let requestedAssets = new Set();
const fixtureBody = JSON.stringify(fixture);
const server = createServer((request, response) => {
  const path = new URL(request.url, 'http://localhost').pathname.slice(1);
  if (path === 'fixture.json') {
    response.writeHead(200, { 'Content-Type': 'application/json' }).end(fixtureBody);
  } else if (path === '' || assets.includes(path)) {
    const contentType = path === '' ? 'text/html' : path.endsWith('.css') ? 'text/css' : 'text/javascript';
    if (path) requestedAssets.add(path);
    response.writeHead(200, { 'Content-Type': contentType }).end(readFileSync(join('dist', path || 'index.html')));
  } else {
    response.writeHead(404).end();
  }
});
server.listen(0, '127.0.0.1');
await once(server, 'listening');
try {
  const { port } = server.address();
  const origin = `http://127.0.0.1:${port}`;
  const browser = await chromium.launch(process.env.DIFF_BROWSER_PATH
    ? { executablePath: process.env.DIFF_BROWSER_PATH } : { channel: 'msedge' });
  try {
    result.environment.browser = browser.version();
    for (let run = 0; run < sampleCount; run++) {
      for (const engine of run % 2 === 0 ? engines : engines.toReversed()) {
        const page = await browser.newPage({ viewport: { width: sizes[0], height: 800 } });
        const errors = [];
        page.on('pageerror', error => errors.push(String(error)));
        page.on('console', msg => { if (msg.type() === 'error') errors.push(msg.text()); });
        const entry = { engine, run: run + 1, errors };
        try {
          requestedAssets = new Set();
          const start = performance.now();
          await page.goto(`${origin}/?viewer=${engine}`);
          await page.waitForFunction(() => typeof window.mountMs === 'number', null, waitOptions);
          entry.mountMs = round(await page.evaluate(() => window.mountMs));
          await page.waitForFunction(() => window.viewer.highlighted(), null, waitOptions);
          entry.readyWithHighlightingMs = round(performance.now() - start);
          entry.requestedThroughHighlighting = bundleSize([...requestedAssets, 'index.html']);
          entry.layout = {};
          for (const width of sizes) entry.layout[width] = await probe(page, width);
          entry.fidelity = await page.evaluate(() => window.viewer.fidelity());
          await page.setViewportSize({ width: sizes[0], height: 800 });
          entry.scroll = await scroll(page);
          entry.jump = await jump(page);
          entry.copy = await copy(page, origin);
          entry.findAdded = await find(page, '_added_needle');
          entry.findRemoved = await find(page, '_removed_needle');
        } catch (error) {
          entry.failure = String(error);
        } finally {
          result.runs.push(entry);
          console.log(JSON.stringify(entry));
          await page.close();
        }
      }
    }
  } finally {
    await browser.close();
  }
} finally {
  server.close();
  server.closeAllConnections();
}
writeFileSync('results.json', JSON.stringify(result, null, 2) + '\n');
if (result.runs.some(entry => entry.failure || entry.errors.length)) process.exitCode = 1;
