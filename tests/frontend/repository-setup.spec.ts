import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { callsTo, edited, openFlow } from './flow-mock';
import { command, mockHistory } from './history-mock';

const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const form = (page: Page) => page.getByRole('dialog', { name: 'Create a repository' });
const publish = (page: Page) => page.getByRole('dialog', { name: 'Publish this repository to GitHub' });
const local = { hasRemote: false, upstream: null, publish: false };

test('a folder without a repository offers to create one there', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { empty: true, folder: 'C:\\Code\\site' });
  await page.getByRole('button', { name: /Add folder|Add a folder/ }).first().click();
  await expect(page.getByText('There is no repository in C:\\Code\\site.')).toBeVisible();
  await page.getByRole('button', { name: 'Create a repository here' }).click();
  await expect(form(page).getByLabel('Folder', { exact: true })).toHaveValue('C:\\Code\\site');
  await expect(form(page)).toContainText('The files in this folder stay as they are');
  await form(page).getByRole('button', { name: 'Create repository' }).click();
  await expect(form(page)).toBeHidden();
  await expect(page.getByRole('region', { name: 'index.html', exact: true })).toBeVisible();
  expect(await callsTo(page, 'createRepository')).toEqual([['createRepository', 'C:\\Code\\site', null]]);
});

test('creates a repository in a new folder from the palette, with errors in place', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { folder: 'C:\\', fail: { createRepository: 'C:\\blog already exists. Choose that folder itself, or another name.' } });
  await command(page, 'Create repository');
  await form(page).getByRole('button', { name: 'Create repository' }).click();
  await expect(form(page).getByRole('alert')).toHaveText('Choose a folder first.');
  await form(page).getByRole('button', { name: 'Browse' }).click();
  await expect(form(page).getByRole('alert')).toContainText('This is a whole drive.');
  await expect(form(page).getByRole('button', { name: 'Create repository' })).toBeDisabled();
  await form(page).getByLabel(/New folder/).fill('blog');
  await expect(form(page)).toContainText('C:\\blog');
  await page.keyboard.press('Enter');
  await expect(form(page).getByRole('alert')).toContainText('already exists');
  await page.keyboard.press('Enter');
  await expect(form(page)).toBeHidden();
  await expect(page.getByRole('region', { name: 'index.html', exact: true })).toBeVisible();
});

test('names the repositories inside this one in one line', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { agent: { files: edited('src/nav.ts') }, nested: ['tools/cli/', 'vendor/theme/'] });
  await expect(page.getByText('2 nested repositories are not part of this one: tools/cli, vendor/theme')).toBeVisible();
});

test('publishing is the next step once everything is committed', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { agent: { ...local, files: edited('src/nav.ts') } });
  await expect(page.getByRole('button', { name: 'Publish to GitHub…' })).toHaveCount(0);
  await page.evaluate(() => window.flow.change('agent', { files: [] }));
  await page.getByRole('button', { name: 'Show new changes' }).click();
  await page.getByRole('button', { name: 'Publish to GitHub…' }).click();
  await expect(publish(page)).toContainText('For the account fixture on GitHub.');
  await expect(publish(page).getByLabel(/Private/)).toBeChecked();
  await expect(publish(page)).toContainText('so t3/nav will be it');
  await publish(page).getByLabel('Repository name').fill('my site');
  await expect(publish(page)).toContainText('Use only letters without accents');
  await publish(page).getByRole('button', { name: 'Publish as private' }).click();
  expect(await callsTo(page, 'publishRepository')).toEqual([]);
  await publish(page).getByLabel('Repository name').fill('my-site');
  await publish(page).getByLabel(/Public/).check();
  await publish(page).getByLabel(/Description/).fill('A small site');
  await publish(page).getByRole('button', { name: 'Publish as public' }).click();
  await expect(publish(page)).toBeHidden();
  await expect(notices(page)).toContainText('Published to github.com/fixture/my-site.');
  await expect(page.getByRole('button', { name: 'Publish to GitHub…' })).toHaveCount(0);
  expect(await callsTo(page, 'publishRepository')).toEqual([['publishRepository', 'agent', 't3/nav', 'my-site', 'public', 'A small site']]);
  await notices(page).getByRole('button', { name: 'View on GitHub' }).click();
  expect(await callsTo(page, 'openWeb')).toEqual([['openWeb', 'agent', { kind: 'repository' }]]);
});

test('says what to do without a GitHub account, and checks again', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { agent: local, fail: { publishTarget: 'GitHub CLI is not signed in. Run "gh auth login" in a terminal, then try again.' } });
  await command(page, 'Publish to GitHub');
  await expect(publish(page).getByRole('alert')).toContainText('gh auth login');
  await publish(page).getByRole('button', { name: 'Check again' }).click();
  await expect(publish(page).getByLabel('Repository name')).toHaveValue('web');
  await expect(publish(page).getByRole('alert')).toHaveCount(0);
});

test('a push that failed after the repository was created is tried again alone', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { agent: { ...local, branch: 'main' },
    fail: { publishRepository: 'https://github.com/fixture/web was created, but the branch was not pushed. Try again to push it.\n\nThe connection was lost.' } });
  await command(page, 'Publish to GitHub');
  await expect(publish(page)).not.toContainText('default one');
  await publish(page).getByRole('button', { name: 'Publish as private' }).click();
  await expect(publish(page).getByRole('alert')).toContainText('was created, but the branch was not pushed');
  await expect(publish(page).getByLabel('Repository name')).toBeDisabled();
  await publish(page).getByRole('button', { name: 'Push again' }).click();
  await expect(publish(page)).toBeHidden();
  await expect(notices(page)).toContainText('Published to github.com/fixture/web.');
});
