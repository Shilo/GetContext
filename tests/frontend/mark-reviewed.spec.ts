import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { callsTo, edited, openFlow } from './flow-mock';

const side = (page: Page) => page.getByRole('complementary', { name: 'Recent work' });
const count = (page: Page, name: 'To review' | 'Uncommitted') => side(page).getByRole('button', { name: new RegExp(`^${name}`) });
const row = (page: Page, name: string) => side(page).locator('.work', { has: page.locator('.name', { hasText: name }) });
const box = (page: Page, name: string) => side(page).getByRole('button', { name: new RegExp(`^Mark ${name} reviewed`) });
const all = (page: Page) => side(page).getByRole('button', { name: 'Reviewed all' });
const notice = (page: Page) => page.locator('.notice:not(.clone-notice)');

test('a folder is marked reviewed on its row, and Undo brings it back', async ({ page }) => {
  await openFlow(page);
  await expect(count(page, 'To review')).toContainText('2');
  await expect(box(page, 'forms')).toHaveCSS('opacity', '0');
  await row(page, 'forms').hover();
  await expect(box(page, 'forms')).toHaveCSS('opacity', '1');
  await box(page, 'forms').click();
  await expect(row(page, 'forms')).toHaveCount(0);
  await expect(count(page, 'To review')).toContainText('1');
  expect(await callsTo(page, 'markReviewed')).toEqual([['markReviewed', ['forms']]]);
  // The open folder stays as it was.
  await expect(page.getByRole('tab', { name: /^Review/ })).toContainText('1 left');

  await expect(notice(page)).toContainText('web · forms marked reviewed.');
  await notice(page).getByRole('button', { name: 'Undo' }).click();
  await expect(row(page, 'forms')).toBeVisible();
  await expect(count(page, 'To review')).toContainText('2');
  expect(await callsTo(page, 'undoReviewed')).toEqual([['undoReviewed', 0]]);
});

test('Reviewed all clears the list and the open review, except for a conflict', async ({ page }) => {
  await openFlow(page, { hold: ['markReviewed'], agent: { files: [...edited('src/menu.ts'), { path: 'src/both.ts', index: 'U', worktree: 'U', kind: 'conflict' }] },
    work: { agent: { toReview: 3 } } });
  const review = page.getByRole('tab', { name: /^Review/ });
  await expect(review).toContainText('3 left');
  await all(page).click();
  // Another click while it runs asks for nothing.
  await side(page).getByRole('button', { name: 'Marking…' }).click({ force: true });
  await page.evaluate(() => window.flow.release('markReviewed'));
  await expect(notice(page)).toContainText('2 folders marked reviewed. 1 file is still to review');
  expect(await callsTo(page, 'markReviewed')).toHaveLength(1);
  await expect(row(page, 'forms')).toHaveCount(0);
  await expect(review).toContainText('1 left');

  await notice(page).getByRole('button', { name: 'Undo' }).click();
  await expect(row(page, 'forms')).toBeVisible();
  await expect(review).toContainText('3 left');
});

test('a tap where the checkbox would be opens the folder', async ({ page }) => {
  await openFlow(page);
  await box(page, 'forms').evaluate((button) => button.dispatchEvent(new PointerEvent('click', { bubbles: true, detail: 1, pointerType: 'touch' })));
  await expect(page.locator('.branch-trigger .branch')).toHaveText('claude/forms');
  expect(await callsTo(page, 'markReviewed')).toEqual([]);
});

test('an empty list and the uncommitted files have nothing to mark', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/menu.ts') } });
  await count(page, 'Uncommitted').click();
  await expect(row(page, 'nav')).toBeVisible();
  await expect(side(page).getByRole('button', { name: /^Mark/ })).toHaveCount(0);
  await count(page, 'To review').click();
  // Reading folders again behind it does not take the 0 back to "…".
  await page.evaluate(() => { window.flow.hold.recentWork = true; window.flow.change('forms', {}); });
  await all(page).click();
  await expect(count(page, 'To review')).toContainText('0');
  await expect.poll(async () => (await callsTo(page, 'recentWork')).length).toBeGreaterThan(1);
  await expect(count(page, 'To review')).toContainText('0');
  await page.evaluate(() => window.flow.release('recentWork'));
  await expect(side(page).getByRole('button', { name: /^Mark/ })).toHaveCount(0);
});

test('from the keyboard, the focus goes on with the next folder', async ({ page }) => {
  await openFlow(page);
  await row(page, 'forms').focus();
  await page.keyboard.press('Tab');
  await expect(box(page, 'forms')).toBeFocused();
  await expect(box(page, 'forms')).toHaveCSS('opacity', '1');
  await page.keyboard.press('Enter');
  await expect(row(page, 'forms')).toHaveCount(0);
  await expect(row(page, 'nav')).toBeFocused();
});

test('the command palette marks the open folder', async ({ page }) => {
  await openFlow(page);
  await expect(page.getByRole('tab', { name: /^Review/ })).toContainText('1 left');
  await page.keyboard.press('Control+k');
  await page.getByRole('searchbox', { name: 'Search commands' }).fill('mark this folder');
  await expect(page.getByRole('button', { name: 'Mark this folder reviewed' })).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(notice(page)).toContainText('web · nav marked reviewed.');
  await expect(page.getByRole('tab', { name: /^Review/ })).not.toContainText('left');
  expect(await callsTo(page, 'markReviewed')).toEqual([['markReviewed', ['agent']]]);
});
