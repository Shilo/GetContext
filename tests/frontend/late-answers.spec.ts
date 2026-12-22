import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { CloneResult } from '../../src/client';
import { callsTo, edited, openFlow } from './flow-mock';

// Answers that arrive after the user went on, and text nobody sent yet.

declare global { interface Window { later: { finish: (value?: unknown) => void } } }

const main = (page: Page) => page.getByRole('main');
const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const pullRequest = (page: Page) => page.getByRole('region', { name: 'Pull request', exact: true });
const lastCommit = (page: Page) => page.getByRole('region', { name: 'Last commit' });

async function command(page: Page, name: string) {
  await page.keyboard.press('Control+k');
  await page.keyboard.type(name);
  await page.keyboard.press('Enter');
}
async function go(page: Page, id: 'agent' | 'forms') {
  await page.keyboard.press('Control+p');
  await page.keyboard.type(id === 'agent' ? 't3/nav' : 'claude/forms');
  await page.keyboard.press('Enter');
  await expect(main(page).getByText(id === 'agent' ? 'Polish the navigation' : 'Validate the forms').first()).toBeVisible();
}
const commit = async (page: Page, summary: string) => {
  await command(page, 'Choose which files');
  await page.getByRole('dialog', { name: 'Commit changes' }).getByLabel('Summary').fill(summary);
  await page.keyboard.press('Control+Enter');
  await expect(lastCommit(page)).toContainText(summary);
};

test('a pull request that opens after a switch belongs to the checkout it was opened from', async ({ page }) => {
  await openFlow(page, { assist: 'Claude Code', hold: ['createPullRequest'] });
  await main(page).getByRole('button', { name: 'Open pull request' }).click();
  await expect.poll(() => callsTo(page, 'createPullRequest')).toHaveLength(1);
  await go(page, 'forms');
  await page.evaluate(() => window.flow.release('createPullRequest'));
  await expect.poll(() => callsTo(page, 'gh').then((calls) => calls.at(-1))).toEqual(['gh', 'agent', 't3/nav']);
  await expect(pullRequest(page)).toHaveCount(0);
  await go(page, 'agent');
  await expect(pullRequest(page)).toContainText('Calmer navigation');
});

test('an undone commit gives its message back to its own checkout', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') } });
  await commit(page, 'Calm the header');
  await page.evaluate(() => {
    window.__IGC_TEST_COMMIT__!.rewrite = () => new Promise((resolve) => { window.later = { finish: () => resolve(null) }; });
    window.flow.change('forms', { files: [{ path: 'src/forms.ts', index: '', worktree: 'M', kind: 'ordinary' }] });
  });
  await lastCommit(page).getByRole('button', { name: 'Undo' }).click();
  await go(page, 'forms');
  await page.evaluate(() => {
    window.flow.change('agent', { files: [{ path: 'src/nav.ts', index: 'M', worktree: '', kind: 'ordinary' }], head: 'a'.repeat(40) }, { commits: ['Polish the navigation'] });
    window.later.finish();
  });
  await expect(page.locator('.go-main')).toHaveText('Commit 1 file');
  await command(page, 'Choose which files');
  await expect(page.getByLabel('Summary')).toHaveValue('');
  await page.keyboard.press('Escape');
  await go(page, 'agent');
  await expect(lastCommit(page)).toHaveCount(0);
  await command(page, 'Choose which files');
  await expect(page.getByLabel('Summary')).toHaveValue('Calm the header');
});

test('undoing a commit says when its message did not fit into the form', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts', 'src/menu.ts') } });
  await command(page, 'Choose which files');
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  await form.getByRole('checkbox', { name: 'src/nav.ts' }).check();
  await form.getByLabel('Summary').fill('Calm the header');
  await form.getByRole('button', { name: 'Commit 1 file' }).click();
  await expect(lastCommit(page)).toContainText('Calm the header');
  await command(page, 'Choose which files');
  await form.getByLabel('Summary').fill('Another change');
  await page.keyboard.press('Escape');
  await lastCommit(page).getByRole('button', { name: 'Undo' }).click();
  await expect(notices(page)).toContainText('The commit form keeps the text you wrote there.');
});

test('text for a pull request survives a clone that finishes meanwhile, and stays on screen', async ({ page }) => {
  await openFlow(page);
  await page.evaluate(() => {
    window.__IGC_TEST_TRANSPORT__!.cloneRepository = () => new Promise<CloneResult>((resolve) => { window.later = { finish: (value) => resolve(value as CloneResult) }; });
  });
  await command(page, 'Clone');
  const clone = page.getByRole('dialog', { name: /Clone/ });
  await clone.getByRole('textbox').nth(0).fill('https://example.com/shop.git');
  await clone.getByRole('textbox').nth(1).fill('C:\\Projects');
  await page.keyboard.press('Enter');
  await expect(clone).toBeHidden();
  await main(page).getByRole('button', { name: 'Open pull request' }).click();
  const form = page.getByRole('dialog', { name: /pull request/i });
  await form.getByLabel('Description').fill('Typed while cloning');
  await page.evaluate(() => {
    const checkout = { id: 'shop', path: 'C:\\Projects\\shop', branch: 'main', head: 'a'.repeat(40), main: true, locked: false, available: true, tool: null };
    window.flow.checkouts.shop = { ...window.flow.checkouts.main, status: { ...window.flow.checkouts.main.status } };
    window.later.finish({ kind: 'complete', root: { id: 1, path: 'C:\\Projects' },
      repository: { id: 'shop', name: 'shop', path: checkout.path, rootIds: [1], available: true, hidden: false, checkouts: [checkout] } });
  });
  await expect(page.locator('.clone-notice')).toContainText('shop');
  await expect(form.getByLabel('Description')).toHaveValue('Typed while cloning');
});

test('an edited pull request description survives Escape', async ({ page }) => {
  await openFlow(page, { assist: 'Claude Code' });
  await main(page).getByRole('button', { name: 'Open pull request' }).click();
  await pullRequest(page).getByRole('button', { name: 'Edit' }).click();
  const form = page.getByRole('dialog', { name: /pull request/i });
  await form.getByLabel('Description').fill('Much better words');
  await page.keyboard.press('Escape');
  await expect(form).toBeHidden();
  await pullRequest(page).getByRole('button', { name: 'Edit' }).click();
  await expect(form.getByLabel('Description')).toHaveValue('Much better words');
});

test('an edited commit message survives Escape', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') } });
  await commit(page, 'Calm the header');
  await lastCommit(page).getByRole('button', { name: 'Edit message' }).click();
  const form = page.getByRole('dialog', { name: 'Edit commit message' });
  await form.getByRole('textbox').fill('Calm the header everywhere');
  await page.keyboard.press('Escape');
  await expect(form).toBeHidden();
  await lastCommit(page).getByRole('button', { name: 'Edit message' }).click();
  await expect(form.getByRole('textbox')).toHaveValue('Calm the header everywhere');
});

test('files that changed under the AI notice are not committed unseen', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') }, assist: 'Claude Code', preferences: { aiNotice: '' } });
  await page.locator('.commit-button').click();
  const notice = page.getByRole('dialog', { name: /writes/ });
  await expect(notice).toBeVisible();
  await page.evaluate(() => window.flow.change('agent', { files: [
    { path: 'src/nav.ts', index: '', worktree: 'M', kind: 'ordinary' }, { path: 'src/new.ts', index: '', worktree: 'M', kind: 'ordinary' }] }));
  await expect(main(page).getByText('Show changes first').or(main(page).locator('.go-main'))).toBeVisible();
  await page.waitForTimeout(300);
  await notice.getByRole('button', { name: 'Continue' }).click();
  await expect(notices(page)).toBeVisible();
  expect(await callsTo(page, 'prepare', 'draftCommit', 'commit')).toEqual([]);
});

test('a worktree that is removed while it is open says so and opens its main folder', async ({ page }) => {
  await openFlow(page, { folder: 'C:\\Other' });
  await expect(main(page).getByText('Polish the navigation').first()).toBeVisible();
  // Another repository comes first in the list.
  const list = async (worktrees: string[]) => {
    await page.evaluate((worktrees) => {
      const [web] = window.flow.repositories;
      const known = window.flow.repositories.flatMap(({ checkouts }) => checkouts);
      window.flow.checkouts.shop = { ...window.flow.checkouts.main, commits: ['Open the shop'] };
      window.flow.repositories = [{ ...web, checkouts: web.checkouts.filter(({ id }) => id !== 'forms') }, { ...web, id: 'shop', name: 'shop', path: 'C:\\Projects\\shop',
        checkouts: [{ ...web.checkouts[0], id: 'shop', path: 'C:\\Projects\\shop' }, ...known.filter(({ id }) => worktrees.includes(id))] }];
    }, worktrees);
    await command(page, 'Add folder');
  };
  await list(['forms']);
  await go(page, 'forms');
  await expect(page.getByRole('banner')).toContainText('shop');
  await list([]);
  await expect(main(page).getByText('Open the shop').first()).toBeVisible();
  await expect(notices(page).filter({ hasText: 'C:\\Agents\\forms is no longer in your list' })).toBeVisible();
});
