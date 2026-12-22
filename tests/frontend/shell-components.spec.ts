import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { Scene } from './shell-harness';

async function show(page: Page, scene: Scene) {
  await page.route('**/shell-scene', (route) => route.fulfill({
    contentType: 'text/html',
    body: `<!doctype html><html lang="en"><meta charset="utf-8"><title>Scene</title><div class="shell"><main class="main-content settings-page" id="app"></main></div>
      <script type="application/json" id="scene">${JSON.stringify(scene)}</script>
      <script type="module" src="/tests/frontend/shell-harness.ts"></script></html>`,
  }));
  await page.goto('/shell-scene');
}

const git = { version: null, path: null, problem: null, detail: null, minimum: '2.47' };

test('a missing Git names the command and continues once it is installed', async ({ page }) => {
  await show(page, { component: 'git', reports: [
    { ...git, problem: 'missing' }, { ...git, problem: 'missing' }, { ...git, version: '2.52', path: 'C:\\Git\\git.exe' },
  ] });
  await expect(page.getByRole('heading', { name: 'GetContext needs Git' })).toBeVisible();
  await page.getByRole('button', { name: 'Copy command' }).click();
  expect(await page.evaluate(() => window.copied)).toEqual(['winget install --id Git.Git -e']);
  await page.getByRole('button', { name: 'Check again' }).click();
  await expect(page.getByText('Git still isn’t ready.')).toBeVisible();
  // Coming back from the installer checks without a click.
  await page.evaluate(() => { window.dispatchEvent(new Event('focus')); });
  await expect.poll(() => page.evaluate(() => window.calls)).toEqual([['report', 'missing'], ['report', null]]);
});

test('an old Git shows both versions and where it is', async ({ page }) => {
  await show(page, { component: 'git', reports: [{ ...git, problem: 'tooOld', version: '2.39', path: 'C:\\Old\\git.exe' }] });
  await expect(page.getByText('This PC has Git 2.39. GetContext needs 2.47 or later.')).toBeVisible();
  await expect(page.getByText('C:\\Old\\git.exe')).toBeVisible();
});

test('a folder is trusted only after a confirm that names the global setting', async ({ page }) => {
  await show(page, { component: 'trust', failure: 'Git could not save the setting.', folders: [
    { path: 'D:\\My Code\\app', directory: 'D:/My Code/app' }, { path: 'D:\\other', directory: 'D:/other' },
  ] });
  await expect(page.getByRole('listitem')).toHaveCount(2);
  await page.getByRole('button', { name: 'Trust D:\\My Code\\app…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Trust this folder?' });
  await expect(dialog).toContainText('global Git settings');
  await expect(dialog).toContainText('git config --global --add safe.directory "D:/My Code/app"');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.calls)).toEqual([]);

  await page.getByRole('button', { name: 'Trust D:\\My Code\\app…' }).click();
  await dialog.getByRole('button', { name: 'Trust folder' }).click();
  await expect(dialog.getByRole('alert')).toHaveText('Git could not save the setting.');
  await dialog.getByRole('button', { name: 'Trust folder' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('listitem')).toHaveCount(1);
  expect(await page.evaluate(() => window.calls)).toEqual([['trust', 'D:/My Code/app'], ['trust', 'D:/My Code/app'], ['scan']]);
});

test('only a missing repository can be forgotten, after a confirm', async ({ page }) => {
  const repository = { id: 'gone', name: 'gone', path: 'C:\\gone', rootIds: [7], available: false, hidden: false, checkouts: [] };
  await show(page, { component: 'missing', repositories: [repository, { ...repository, id: 'here', path: 'C:\\here', available: true }] });
  await expect(page.getByRole('button')).toHaveCount(1);
  await page.getByRole('button', { name: 'Forget C:\\gone…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Forget gone?' });
  await expect(dialog).toContainText('Nothing on disk is deleted');
  await dialog.getByRole('button', { name: 'Forget repository' }).click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.calls)).toEqual([['forget', 'gone'], ['forgotten', 'gone', [7]]]);
});

test('About shows the build, copies diagnostics and opens only named links', async ({ page }) => {
  await show(page, { component: 'about' });
  await expect(page.getByText('GetContext 0.1.0 0123456789')).toBeVisible();
  await page.getByRole('button', { name: 'Copy diagnostics' }).click();
  await expect(page.getByText('Copied')).toBeVisible();
  expect(await page.evaluate(() => window.copied)).toEqual(['GetContext 0.1.0\nGit: 2.52']);
  for (const name of ['Check for updates', 'Source code', 'License', 'Third-party notices', 'Rust notices', 'Open log folder']) {
    await page.getByRole('button', { name, exact: true }).click();
  }
  expect(await page.evaluate(() => window.calls.map(([, link]) => link)))
    .toEqual(['releases', 'repository', 'license', 'notices', 'rustNotices', 'logs']);
});
