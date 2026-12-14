// Opens the built website once and fails if the live demo does not reach its first review, if the
// page does not switch language, or if either logs an error.
//
//   npm run site:build   (the check runs against the built site in _site)
//   npm run site:smoke
//
// The website's publish runs this after the build, so a demo the app no longer fits, or a page
// whose languages no longer load, is never published.
// In CI it uses Playwright's bundled Chromium; a local run uses Microsoft Edge.

import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const TIMEOUT = 30_000;

/** A port nothing listens on right now, so the check never collides with a running preview. */
function freePort() {
  return new Promise((ready, failed) => {
    const probe = createServer();
    probe.once('error', failed);
    probe.listen(0, 'localhost', () => {
      const { port } = probe.address();
      probe.close(() => ready(port));
    });
  });
}

async function main() {
  const port = await freePort();
  const server = spawn(process.execPath, [join(root, 'scripts', 'site.mjs'), 'serve', '--built'], {
    cwd: root,
    env: { ...process.env, PORT: String(port) },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  let browser;
  try {
    await new Promise((ready, failed) => {
      server.stdout.once('data', ready);
      server.once('exit', (code) => failed(new Error(`The preview server stopped with code ${code}.`)));
    });
    browser = await chromium.launch({ channel: process.env.CI ? undefined : 'msedge' });
    const page = await browser.newPage();
    // The page asks GitHub for releases. The check answers for it, so a rate limit never fails a publish.
    await page.route('https://api.github.com/**', (route) => route.fulfill({ json: [] }));
    const problems = [];
    page.on('pageerror', (error) => problems.push(`Page error: ${error.stack ?? error}`));
    page.on('console', (message) => {
      if (message.type() === 'error') problems.push(`Console error: ${message.text()}`);
    });
    await page.goto(`http://localhost:${port}/GetContext/demo/`);
    // The first diff has painted and the commit action offers the sample's uncommitted files.
    await page.waitForFunction(() => document.querySelector('.viewport:not(.waiting)') !== null, null, { timeout: TIMEOUT });
    await page.getByRole('button', { name: /^Commit all/ }).first().waitFor({ timeout: TIMEOUT });
    if (problems.length) throw new Error(`The demo logged errors:\n${problems.join('\n')}`);
    console.log('The live demo opened its first review with no errors.');

    // The page in another language: the language module and that locale's file both load.
    await page.goto(`http://localhost:${port}/GetContext/?lang=de`);
    await page.waitForFunction(() => document.documentElement.lang === 'de', null, { timeout: TIMEOUT });
    const english = 'Git client for AI-assisted development.';
    await page.waitForFunction((text) => document.querySelector('h1').textContent !== text, english, { timeout: TIMEOUT });
    await page.goto(`http://localhost:${port}/GetContext/?lang=en`);
    await page.getByRole('heading', { level: 1, name: english }).waitFor({ timeout: TIMEOUT });
    if (problems.length) throw new Error(`The page logged errors:\n${problems.join('\n')}`);
    console.log('The page switched to German and back with no errors.');
  } finally {
    await browser?.close();
    server.kill();
  }
}

try {
  await main();
} catch (error) {
  console.error(`Website smoke check failed: ${error instanceof Error ? error.message : error}`);
  process.exitCode = 1;
}
