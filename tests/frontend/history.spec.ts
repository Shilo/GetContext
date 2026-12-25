import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { callsTo, openFlow } from './flow-mock';
import { command, mockHistory, oidOf } from './history-mock';

const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const rows = (page: Page) => page.getByRole('region', { name: 'Commits', exact: true }).locator('.commit-row');
const field = (page: Page) => page.getByRole('searchbox', { name: 'Search commits' });
const items = (page: Page) => page.getByRole('dialog').filter({ hasText: 'Copy commit ID' }).getByRole('button');
const openHistory = (page: Page) => page.getByRole('tab', { name: 'History' }).click();
const commits = ['Polish the navigation', 'Add the menu'];
const head = oidOf(commits[0]);
const files = (page: Page) => page.getByRole('list', { name: 'Changed files' });

test('searches the commits, marks the matches and goes on when time was up', async ({ page }) => {
  await mockHistory(page, { pages: { fix: [
    { subjects: ['Fix the prefix'], next_offset: 5000, cut: true, searched: 5000 },
    { subjects: ['An old fix'], searched: 7000 },
  ] } });
  await openFlow(page, { commits });
  await openHistory(page);
  await expect(rows(page)).toHaveCount(2);
  await page.keyboard.press('Control+f');
  await expect(field(page)).toBeFocused();
  await page.keyboard.type('fix');
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page).locator('mark')).toHaveText(['Fix', 'fix']);
  await expect(page.getByText('1 commit found so far')).toBeVisible();
  await expect(page.getByText('Searched the newest 5,000 commits.')).toBeVisible();
  await page.getByRole('button', { name: 'Keep searching' }).click();
  await expect(rows(page)).toHaveCount(2);
  await expect(page.getByText('2 commits found', { exact: true })).toBeVisible();
  expect(await callsTo(page, 'search')).toEqual([
    ['search', 'agent', 'fix', null, null, null], ['search', 'agent', 'fix', null, 'a'.repeat(40), 5000]]);

  // Enter opens the first match. Escape brings back every commit, also from a row.
  await field(page).focus();
  await page.keyboard.press('Enter');
  await expect(rows(page).first()).toBeFocused();
  await expect(page.getByRole('heading', { name: 'Fix the prefix' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(field(page)).toHaveValue('');
  await expect(rows(page)).toContainText(commits);
});

test('says when nothing matches or a search fails', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits, fail: { search: 'Git took too long to search.' } });
  await openHistory(page);
  await field(page).fill('zebra');
  await expect(page.getByRole('alert')).toHaveText('Git took too long to search.');
  await field(page).fill('zebras');
  await expect(page.getByText('No commits match.')).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test('Ctrl+F in the diff finds in the diff', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits });
  await openHistory(page);
  await page.locator('[data-line]').first().click();
  await page.keyboard.press('Control+f');
  await expect(field(page)).not.toBeFocused();
  await page.keyboard.type('label');
  await expect(field(page)).toHaveValue('');
  await expect(page.locator('input:focus')).toHaveValue('label');
});

test('the newest unpushed commit can be undone, and its message goes to the form', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits, agent: { head, ahead: 2, upstream: 'origin/t3/nav' } });
  await openHistory(page);
  await rows(page).nth(1).click({ button: 'right' });
  await expect(items(page)).toHaveText(['Copy commit ID', 'Copy message', /View on GitHub/, 'Create branch from here…', 'Revert this commit']);
  await expect(items(page).filter({ hasText: 'View on GitHub' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await rows(page).first().click({ button: 'right' });
  await items(page).filter({ hasText: 'Undo last commit' }).click();
  await expect(notices(page)).toContainText('Undid “Polish the navigation”. Its changes are uncommitted again, and its message is in the commit form.');
  await expect(page.getByRole('dialog').filter({ visible: true })).toHaveCount(0);
  await expect(rows(page)).toHaveCount(1);
  expect(await callsTo(page, 'undoLast')).toEqual([['undoLast', 'agent', head]]);
  await page.getByRole('tab', { name: 'Review' }).click();
  await page.getByRole('button', { name: /^Commit/ }).first().click();
  await expect(page.getByRole('textbox', { name: /message|summary|subject/i }).first()).toHaveValue(/Polish the navigation/);
});

test('a pushed commit says why it cannot be undone, and opens on GitHub', async ({ page }) => {
  await mockHistory(page, { published: commits });
  await openFlow(page, { commits, agent: { head } });
  await openHistory(page);
  await rows(page).first().click({ button: 'right' });
  const undo = items(page).filter({ hasText: 'Undo last commit' });
  await expect(undo).toBeDisabled();
  await expect(undo).toContainText('Already pushed');
  await items(page).filter({ hasText: 'Copy message' }).click();
  await expect(notices(page)).toContainText('Commit message copied.');
  expect(await page.evaluate(() => window.flow.clipboard)).toBe('Polish the navigation\n\nWhy it was made.');
  await rows(page).first().click({ button: 'right' });
  await items(page).filter({ hasText: 'View on GitHub' }).click();
  expect(await callsTo(page, 'openWeb')).toEqual([['openWeb', 'agent', { kind: 'commit', oid: head }]]);
});

test('reverts without a question, and Undo takes the revert back', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits, agent: { head, ahead: 2 } });
  await openHistory(page);
  await rows(page).nth(1).click({ button: 'right' });
  await items(page).filter({ hasText: 'Revert this commit' }).click();
  await expect(notices(page)).toContainText('Reverted “Add the menu” with a new commit.');
  await expect(rows(page)).toHaveCount(3);
  await notices(page).getByRole('button', { name: 'Undo' }).click();
  await expect(notices(page)).toContainText('The revert commit is gone.');
  await expect(rows(page)).toHaveCount(2);
  expect(await callsTo(page, 'revert', 'undoLast')).toEqual([
    ['revert', 'agent', { head, branch: 't3/nav' }, oidOf(commits[1]), false], ['undoLast', 'agent', oidOf('Revert')]]);
});

test('a revert that would conflict asks first', async ({ page }) => {
  await mockHistory(page, { conflicts: ['src/nav.ts'] });
  await openFlow(page, { commits, agent: { head, ahead: 2 } });
  await openHistory(page);
  const revert = async () => {
    await rows(page).nth(1).click({ button: 'right' });
    await items(page).filter({ hasText: 'Revert this commit' }).click();
  };
  const dialog = page.getByRole('dialog', { name: 'Revert “Add the menu”?' });
  await revert();
  await expect(dialog.getByRole('listitem')).toHaveText('src/nav.ts');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(notices(page)).toHaveCount(0);
  await revert();
  await dialog.getByRole('button', { name: 'Revert and resolve conflicts' }).click();
  await expect(notices(page)).toContainText('stopped at conflicts');
  await expect(page.getByRole('tab', { name: 'Review' })).toHaveAttribute('aria-selected', 'true');
  expect((await callsTo(page, 'revert')).map((call) => call.at(-1))).toEqual([false, false, true]);
});

test('starts a branch at a commit', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits, agent: { head } });
  await openHistory(page);
  await rows(page).nth(1).click({ button: 'right' });
  await items(page).filter({ hasText: 'Create branch from here…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Create a branch' });
  await expect(dialog).toContainText('Starts at the commit “Add the menu”.');
  await dialog.getByRole('textbox').fill('menu-again');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  expect(await callsTo(page, 'create')).toEqual([['create', 'agent', { head, branch: 't3/nav' }, 'menu-again', oidOf(commits[1]), true]]);
});

test('lists one file’s commits from Review, Files and History', async ({ page }) => {
  await mockHistory(page, { pages: {
    'src/nav.ts': [{ subjects: ['Rename the bar'], path: 'src/menu.ts' }],
    'src/menu.ts': [{ subjects: ['Add the menu', 'Start the menu'] }],
  } });
  await openFlow(page, { commits, agent: { head } });
  const chip = page.locator('.file-filter');
  await page.getByRole('region', { name: 'src/nav.ts', exact: true }).first().locator('.file').click({ button: 'right', position: { x: 200, y: 10 } });
  await page.getByRole('button', { name: 'File history' }).click();
  await expect(chip).toContainText('History of nav.ts');
  await expect(rows(page)).toHaveText(/Rename the bar/);
  // The commit opens on the name the file had then.
  await expect(files(page).locator('[aria-current="true"]')).toContainText('src/menu.ts');

  await files(page).getByRole('button', { name: 'Actions for src/menu.ts' }).click();
  await page.getByRole('button', { name: 'File history' }).click();
  await expect(chip).toContainText('History of menu.ts');
  await expect(rows(page)).toHaveCount(2);
  await page.getByRole('button', { name: 'Show all commits' }).click();
  await expect(chip).toHaveCount(0);
  await expect(rows(page)).toContainText(commits);

  await page.getByRole('tab', { name: 'Browse repo' }).click();
  await page.getByRole('button', { name: 'src', exact: true }).click();
  await page.getByRole('button', { name: 'nav.ts', exact: true }).click({ button: 'right' });
  await expect(page.getByRole('button', { name: 'View on GitHub' }).last()).toBeVisible();
  await page.getByRole('button', { name: 'File history' }).click();
  await expect(chip).toContainText('History of nav.ts');
  await page.keyboard.press('Control+f');
  await page.keyboard.press('Escape');
  await expect(chip).toHaveCount(0);
});

test('opens the repository’s website from the header and the palette', async ({ page }) => {
  await mockHistory(page, { site: 'https://gitlab.com/fixture/web' });
  await openFlow(page, { commits, agent: { head, upstream: 'origin/t3/nav' } });
  await page.getByRole('button', { name: /^Open/ }).first().click();
  await page.getByRole('button', { name: 'View on GitLab' }).click();
  await command(page, 'View the repository on GitLab');
  await expect.poll(() => callsTo(page, 'openWeb')).toEqual([
    ['openWeb', 'agent', { kind: 'branch' }], ['openWeb', 'agent', { kind: 'repository' }]]);
});

test('offers no website where there is none', async ({ page }) => {
  await mockHistory(page, { site: null });
  await openFlow(page, { commits, agent: { head } });
  await openHistory(page);
  await rows(page).first().click({ button: 'right' });
  await expect(items(page).filter({ hasText: 'View on' })).toHaveCount(0);
});

test('finished work stays in the list until it is pushed', async ({ page }) => {
  await mockHistory(page);
  await openFlow(page, { commits, work: { agent: { unpushed: 3 }, forms: { toReview: 0, unpushed: 2 } } });
  const work = page.getByRole('complementary', { name: 'Recent work' });
  await expect(work.getByRole('button', { name: /^nav/ }).locator('.unpushed')).toHaveText('↑3');
  // It is reviewed, so it waits below the folders that still have something to read.
  await expect(work.getByRole('button', { name: /^To review/ })).toContainText('1');
  await expect(work.getByRole('button', { name: /forms/ })).toHaveCount(0);
  await work.getByRole('button', { name: '1 folder to push' }).click();
  const forms = work.getByRole('button', { name: /^web · forms/ });
  await expect(forms).toContainText('↑2');
  await forms.click();
  await expect(page.locator('.branch-trigger .branch')).toHaveText('claude/forms');
});
