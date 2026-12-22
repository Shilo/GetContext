import { expect, test } from '@playwright/test';
import type { Locator, Page } from '@playwright/test';
import { branch, callsTo, edited, openFlow } from './flow-mock';
import type { FlowOptions } from './flow-mock';

const menu = (page: Page) => page.getByRole('dialog', { name: 'Branch', exact: true });
const field = (page: Page) => menu(page).getByRole('textbox', { name: 'Find or create a branch' });
const row = (page: Page, name: string) => page.locator(`[data-branch="${name}"]`);
const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const names = (page: Page) => menu(page).locator('[data-branch] .name');

async function openMenu(page: Page, options: FlowOptions = {}) {
  await openFlow(page, options);
  await page.locator('.branch-trigger').click();
  await expect(field(page)).toBeFocused();
}
const rowMenu = async (page: Page, name: string): Promise<Locator> => {
  await row(page, name).click({ button: 'right' });
  return page.getByRole('dialog', { name: `Actions for ${name}`, exact: true });
};
const blocked = `blocked:${JSON.stringify({ message: 'src/menu.ts would be overwritten.', files: ['src/menu.ts'] })}`;
const unmerged = `unmerged:${JSON.stringify({ message: 'Not merged.', commits: [{ oid: 'c'.repeat(40), subject: 'Try a drawer' }], more: false })}`;

test('reads branches only when the menu opens, and switches with the changes along', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/menu.ts', 'src/nav.ts') }, branches: [branch('fix/menu', { ahead: 2 })] });
  expect(await callsTo(page, 'branches')).toEqual([]);
  await page.locator('.branch-trigger').click();
  await expect(names(page)).toHaveText(['main', 't3/nav', 'claude/forms', 'fix/menu']);
  await expect(row(page, 't3/nav').getByRole('button').first()).toHaveAttribute('aria-current', 'true');
  await expect(row(page, 'fix/menu')).toContainText('↑2');
  await expect(row(page, 'fix/menu')).not.toContainText('↓');
  await row(page, 'fix/menu').getByRole('button').first().click();
  await expect(menu(page)).toBeHidden();
  await expect(notices(page)).toContainText('Switched to fix/menu. 2 changed files came along.');
  await expect(page.locator('.branch-trigger')).toContainText('fix/menu');
  expect(await callsTo(page, 'switch')).toEqual([['switch', 'agent', { head: expect.any(String), branch: 't3/nav' }, 'fix/menu']]);
  expect(await callsTo(page, 'branches')).toHaveLength(1);
});

test('works from the keyboard alone', async ({ page }) => {
  await openMenu(page, { branches: [branch('fix/menu'), branch('fix/menu-icons')] });
  await field(page).pressSequentially('fix');
  await expect(names(page)).toHaveText(['fix/menu', 'fix/menu-icons']);
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'fix/menu').getByRole('button').first()).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'fix/menu-icons').getByRole('button').first()).toBeFocused();
  // Typing goes on in the field.
  await page.keyboard.press('/');
  await expect(field(page)).toHaveValue('fix/');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await expect(row(page, 'fix/menu').getByRole('button', { name: 'Actions for fix/menu' })).toBeFocused();
  await page.keyboard.press('Enter');
  const actions = page.getByRole('dialog', { name: 'Actions for fix/menu', exact: true });
  await expect(actions.getByRole('button')).toHaveText(['Create branch from here…', 'Merge into t3/nav…', 'Copy name', 'Rename…', 'Delete…']);
  await page.keyboard.press('Escape');
  await expect(actions).toBeHidden();
  await expect(menu(page)).toBeVisible();
  // Enter in the field takes the best match.
  await field(page).fill('icons');
  await page.keyboard.press('Enter');
  await expect(notices(page)).toContainText('Switched to fix/menu-icons.');
  await page.locator('.branch-trigger').click();
  await page.keyboard.press('Escape');
  await expect(menu(page)).toBeHidden();
});

test('the entry under the list asks for a name, and goes once one is typed', async ({ page }) => {
  await openMenu(page);
  const entry = menu(page).getByRole('button', { name: 'Create branch…', exact: true });
  await field(page).fill('cart');
  await expect(entry).toHaveCount(0);
  await field(page).fill('');
  await entry.click();
  const form = page.getByRole('dialog').filter({ has: page.getByRole('button', { name: 'Create branch', exact: true }) });
  await form.getByRole('textbox').fill('fix/cart');
  await page.keyboard.press('Enter');
  await expect(page.locator('.branch-trigger')).toContainText('fix/cart');
});

test('takes an Enter that comes before the branches are read', async ({ page }) => {
  await openMenu(page, { hold: ['branches'] });
  await field(page).fill('fix the cart');
  await page.keyboard.press('Enter');
  await expect(menu(page)).toContainText('Reading branches');
  await page.evaluate(() => window.flow.release('branches'));
  await expect(page.locator('.branch-trigger')).toContainText('fix-the-cart');
});

test('opens the folder that has a branch instead of switching', async ({ page }) => {
  await openMenu(page);
  await expect(row(page, 'claude/forms')).toContainText('Open in forms');
  await row(page, 'claude/forms').getByRole('button').first().click();
  await expect(page.locator('.branch-trigger')).toContainText('claude/forms');
  expect(await callsTo(page, 'switch')).toEqual([]);
});

test('creates a branch from what was typed, and explains a name Git refuses', async ({ page }) => {
  await openMenu(page, { agent: { files: edited('src/menu.ts') } });
  await field(page).fill('fix the menu');
  await expect(menu(page).getByRole('button', { name: 'Create branch “fix-the-menu”' })).toBeVisible();
  await page.evaluate(() => { window.flow.fail.create = 'A branch named fix-the-menu already exists.'; });
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Create a branch' });
  await expect(dialog.getByRole('alert')).toHaveText('A branch named fix-the-menu already exists.');
  await dialog.getByRole('textbox').fill('bad~name');
  await expect(dialog.getByRole('alert')).toContainText('Git does not allow the name "bad~name"');
  await expect(dialog.getByRole('button', { name: 'Create branch' })).toBeDisabled();
  await dialog.getByRole('textbox').fill('menu two');
  await expect(dialog).toContainText('menu-two');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(notices(page)).toContainText('1 changed file came along.');
  await expect(page.locator('.branch-trigger')).toContainText('menu-two');
});

test('keeps remote branches folded until they are asked for or found', async ({ page }) => {
  await openMenu(page, { remotes: [{ name: 'sam/cards', remote: 'origin', oid: 'a'.repeat(40), subject: 'Cards', committedAt: 0 }] });
  await expect(menu(page)).not.toContainText('sam/cards');
  await field(page).fill('cards');
  await expect(menu(page)).toContainText('origin/sam/cards');
  await field(page).fill('');
  await menu(page).getByRole('button', { name: 'Show 1 remote branch' }).click();
  await menu(page).getByRole('button', { name: /origin\/sam\/cards/ }).click();
  await expect(notices(page)).toContainText('Switched to sam/cards.');
  expect(await callsTo(page, 'checkOutRemote')).toMatchObject([['checkOutRemote', 'agent', {}, 'origin', 'sam/cards']]);
});

test('names the files in the way and offers to set them aside', async ({ page }) => {
  await openMenu(page, { agent: { files: edited('src/menu.ts', 'src/nav.ts') }, branches: [branch('fix/menu')], fail: { switch: blocked } });
  await row(page, 'fix/menu').getByRole('button').first().click();
  const dialog = page.getByRole('dialog').filter({ hasText: 'Set aside and switch' });
  await expect(dialog.getByRole('listitem')).toHaveText(['src/menu.ts']);
  await expect(notices(page)).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Set aside and switch' }).click();
  await expect(notices(page)).toContainText('Switched to fix/menu.');
  await expect(page.locator('.branch-trigger')).toContainText('fix/menu');
  expect((await callsTo(page, 'stash', 'switch')).map(([name]) => name)).toEqual(['switch', 'stash', 'switch']);
});

test('reads the checkout again after a switch that only half worked', async ({ page }) => {
  await openMenu(page, { branches: [branch('fix/menu')], fail: { switch: 'Switched, but a hook failed.' } });
  const before = (await callsTo(page, 'status')).length;
  await row(page, 'fix/menu').getByRole('button').first().click();
  await expect(notices(page)).toContainText('Switched, but a hook failed.');
  await expect.poll(async () => (await callsTo(page, 'status')).length).toBeGreaterThan(before);
});

test('deletes merged branches at once and asks about commits that would be lost', async ({ page }) => {
  await openMenu(page, { branches: [branch('fix/menu'), branch('try/drawer')] });
  await expect((await rowMenu(page, 't3/nav')).getByRole('button', { name: 'Delete…' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await (await rowMenu(page, 'fix/menu')).getByRole('button', { name: 'Delete…' }).click();
  await expect(notices(page)).toContainText('Deleted fix/menu.');
  await notices(page).getByRole('button', { name: 'Undo' }).click();
  await expect.poll(() => callsTo(page, 'restoreBranch')).toEqual([['restoreBranch', 'agent', 'fix/menu', 'e'.repeat(40)]]);

  await page.evaluate((error) => { window.flow.fail.deleteBranch = error; }, unmerged);
  await page.locator('.branch-trigger').click();
  await (await rowMenu(page, 'try/drawer')).getByRole('button', { name: 'Delete…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Delete try/drawer?' });
  await expect(dialog.getByRole('listitem')).toHaveText([/Try a drawer/]);
  await dialog.getByRole('button', { name: 'Delete branch' }).click();
  await expect(dialog).toBeHidden();
  await expect(notices(page).filter({ hasText: 'Deleted try/drawer.' }).getByRole('button', { name: 'Undo' })).toBeVisible();
  expect((await callsTo(page, 'deleteBranch')).map(([, , name, even]) => [name, even]))
    .toEqual([['fix/menu', false], ['try/drawer', false], ['try/drawer', true]]);
});

test('renames, copies and starts a branch from another', async ({ page }) => {
  await openMenu(page, { branches: [branch('fix/menu')] });
  await (await rowMenu(page, 'fix/menu')).getByRole('button', { name: 'Copy name' }).click();
  expect(await page.evaluate(() => window.flow.clipboard)).toBe('fix/menu');
  await page.locator('.branch-trigger').click();
  await (await rowMenu(page, 'fix/menu')).getByRole('button', { name: 'Rename…' }).click();
  await expect(page.getByRole('dialog').getByRole('textbox')).toHaveValue('fix/menu');
  await page.keyboard.type('fix/menus');
  await page.keyboard.press('Enter');
  await expect(notices(page).last()).toContainText('fix/menus');
  await page.locator('.branch-trigger').click();
  await (await rowMenu(page, 'fix/menus')).getByRole('button', { name: 'Create branch from here…' }).click();
  await expect(page.getByRole('dialog', { name: 'Create a branch' })).toContainText('fix/menus');
  await page.keyboard.type('next');
  await page.keyboard.press('Enter');
  await expect(notices(page).last()).toContainText('next');
  expect(await callsTo(page, 'create')).toMatchObject([['create', 'agent', {}, 'next', 'e'.repeat(40), true]]);
});

test('suggests a name for work on no branch', async ({ page }) => {
  await openFlow(page, { agent: { branch: null, upstream: null, files: edited('src/menu.ts') }, commits: ['feat(nav): Polish the navigation'] });
  await page.locator('.page-bar').getByRole('button', { name: 'Create branch…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Create a branch' });
  await expect(dialog.getByRole('textbox')).toHaveValue('polish-the-navigation');
  await page.keyboard.press('Enter');
  await expect(page.locator('.branch-trigger')).toContainText('polish-the-navigation');
});

test('stays quick with 300 branches', async ({ page }) => {
  await openMenu(page, { branches: Array.from({ length: 300 }, (_, index) => branch(`work/item-${index}`)) });
  await expect(names(page).first()).toBeVisible();
  const slowest = await page.evaluate(async () => {
    const input = document.querySelector<HTMLInputElement>('.branches input')!;
    let worst = 0;
    for (const text of ['w', 'wo', 'work', 'work/item-29', '']) {
      const start = performance.now();
      input.value = text;
      input.dispatchEvent(new InputEvent('input', { bubbles: true }));
      await new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));
      worst = Math.max(worst, performance.now() - start);
    }
    return worst;
  });
  expect(slowest).toBeLessThan(400);
  await field(page).fill('item-299');
  await expect(names(page)).toHaveText(['work/item-299']);
});

test('every action is a command too', async ({ page }) => {
  await openFlow(page);
  await page.keyboard.press('Control+k');
  await page.keyboard.type('Switch or create');
  await page.keyboard.press('Enter');
  await expect(field(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+k');
  await page.keyboard.type('Rename branch');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog').getByRole('textbox')).toHaveValue('t3/nav');
});
