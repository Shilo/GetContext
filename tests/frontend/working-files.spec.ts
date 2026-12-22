import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import { callsTo, command, edited, openFlow, setAside } from './flow-mock';

const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
/** The uncommitted version, which stands above the committed one. */
const block = (page: Page, path = 'src/nav.ts') => page.getByRole('region', { name: path, exact: true }).first();
const items = (page: Page) => page.getByRole('dialog').filter({ hasText: 'Copy relative path' }).getByRole('button');
const added = (path: string) => ({ path, index: '', worktree: '', kind: 'untracked' as const });

const fileMenu = async (page: Page, path: string) => {
  await block(page, path).locator('.file').click({ button: 'right', position: { x: 200, y: 10 } });
  return items(page);
};

test('a changed file’s menu opens, shows and copies it', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') } });
  await expect(await fileMenu(page, 'src/nav.ts')).toHaveText([
    'Copy as prompt', 'Open in editor', 'Show in Explorer', 'Copy path', 'Copy relative path', 'File history', 'Discard changes']);
  await items(page).filter({ hasText: 'Open in editor' }).click();
  // The same file in a commit: there is nothing uncommitted to discard.
  await page.getByRole('region', { name: 'src/nav.ts', exact: true }).nth(1).locator('.file').click({ button: 'right', position: { x: 200, y: 10 } });
  await expect(items(page).last()).toHaveText('File history');
  await page.keyboard.press('Escape');
  await (await fileMenu(page, 'src/nav.ts')).filter({ hasText: 'Show in Explorer' }).click();
  await (await fileMenu(page, 'src/nav.ts')).filter({ hasText: /^Copy path$/ }).click();
  expect(await page.evaluate(() => window.flow.clipboard)).toBe('C:\\Agents\\agent\\src\\nav.ts');
  expect(await callsTo(page, 'editor', 'reveal')).toEqual([['editor', 'agent', 'src/nav.ts', null, null], ['reveal', 'agent', 'src/nav.ts']]);
});

test('only a new file can be ignored', async ({ page }) => {
  await openFlow(page, { agent: { files: [added('logs/run.log')] } });
  await expect(await fileMenu(page, 'logs/run.log')).toHaveText([
    'Copy as prompt', 'Open in editor', 'Show in Explorer', 'Copy path', 'Copy relative path',
    'Ignore this file', 'Ignore *.log', 'Ignore this folder', 'Discard changes']);
  await items(page).filter({ hasText: 'Ignore *.log' }).click();
  await expect(notices(page)).toContainText('Added to .gitignore.');
  expect(await callsTo(page, 'ignore')).toEqual([['ignore', 'agent', 'logs/run.log', 'extension']]);
});

test('discards one file without a question, and Undo brings back the file and its note', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openFlow(page, { agent: { files: edited('src/nav.ts', 'src/menu.ts') } });
  const note = page.getByRole('group', { name: 'Your note on nav.ts:2' });
  await page.locator('[data-wrap$="src/nav.ts"] [data-line="2"][data-line-type="change-addition"]').first().click();
  await page.getByRole('complementary', { name: /^Notes for / }).getByRole('textbox').fill('Name this better.');
  await page.keyboard.press('Enter');
  await expect(note).toBeVisible();
  await (await fileMenu(page, 'src/nav.ts')).filter({ hasText: 'Discard changes' }).click();
  await expect(notices(page)).toContainText('Discarded nav.ts. Your version is in the Recycle Bin. 1 note was removed too.');
  await expect(note).toHaveCount(0);
  await expect(page.getByRole('dialog').filter({ visible: true })).toHaveCount(0);
  expect(await callsTo(page, 'discard')).toEqual([['discard', 'agent', ['src/nav.ts']]]);
  await notices(page).getByRole('button', { name: 'Undo' }).click();
  await expect(notices(page)).toContainText('1 file is back.');
  await expect(block(page)).toBeVisible();
  await expect(note).toContainText('Name this better.');
});

test('discarding several files lists them and keeps what is not chosen', async ({ page }) => {
  await openFlow(page, { agent: { files: [...edited('src/nav.ts', 'src/menu.ts', 'src/keep.ts'), added('new.txt')] } });
  await command(page, 'Discard changes');
  const dialog = page.getByRole('dialog', { name: 'Discard changes' });
  await expect(dialog.getByRole('checkbox')).toHaveCount(5);
  await expect(dialog.getByRole('button', { name: 'Discard changes' })).toBeDisabled();
  await dialog.getByRole('checkbox', { name: 'All 4 files' }).check();
  await dialog.getByRole('checkbox', { name: 'src/keep.ts' }).uncheck();
  await dialog.getByRole('button', { name: 'Discard 3 files' }).click();
  await expect(notices(page)).toContainText('Discarded 3 files. Your versions are in the Recycle Bin.');
  expect(await callsTo(page, 'discard')).toEqual([['discard', 'agent', ['src/nav.ts', 'src/menu.ts', 'new.txt']]]);
  await expect(block(page, 'src/keep.ts')).toBeVisible();
});

test('sets changes aside from the commit menu and offers them on this branch', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts', 'src/menu.ts') } });
  expect(await callsTo(page, 'stashes')).toEqual([]);
  await command(page, 'Set changes aside');
  const dialog = page.getByRole('dialog', { name: 'Set changes aside' });
  await expect(dialog).toContainText('Git calls this a stash');
  await dialog.getByRole('textbox').fill('Half a menu');
  await page.keyboard.press('Enter');
  const line = page.locator('.set-aside');
  await expect(line).toContainText('Set aside just now: Half a menu, 2 files');
  await line.getByRole('button', { name: 'Restore' }).focus();
  await page.keyboard.press('Enter');
  await expect(notices(page).last()).toContainText('Restored 2 files.');
  await expect(line).toHaveCount(0);
  // The button that had the keyboard is gone.
  await expect(page.locator('#review-panel')).toBeFocused();
});

test('a commit form opened before the restored files show takes those too', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') }, stashes: [setAside({ files: 3 })] });
  await page.evaluate(() => { window.flow.hold.status = true; });
  await page.locator('.set-aside').getByRole('button', { name: 'Restore' }).click();
  await expect(notices(page).last()).toContainText('Restored');
  await page.getByRole('button', { name: 'Commit 1 file' }).click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  await expect(form.getByRole('button', { name: 'Commit 1 file' })).toBeVisible();
  await form.getByLabel('Summary').fill('Finish the menu');
  await page.evaluate(() => window.flow.release('status'));
  await form.getByRole('button', { name: 'Commit 3 files' }).click();
  await expect(form).toBeHidden();
  await expect(page.locator('#review-panel')).toBeFocused();
  expect(await callsTo(page, 'commit')).toEqual([['commit', 'agent', 'Finish the menu']]);
  // Its message goes once an agent commits on top.
  const last = page.getByRole('region', { name: 'Last commit' });
  await expect(last).toContainText('Finish the menu');
  await page.evaluate(() => window.flow.change('agent', { head: 'f'.repeat(40) }));
  await page.locator('.refresh-button').click();
  await expect(last).toHaveCount(0);
});

test('a refused commit keeps its reason and its files when an agent adds one meanwhile', async ({ page }) => {
  await openFlow(page, { agent: { files: edited('src/nav.ts') } });
  await page.evaluate(() => {
    window.flow.hold.commit = true;
    window.flow.answers.commit = { state: 'hookRefused', reason: 'The pre-commit hook refused the commit.\nlint: 1 error', hook: 'pre-commit', output: 'lint: 1 error', code: 1 };
  });
  await page.getByRole('button', { name: 'Commit 1 file' }).click();
  const form = page.getByRole('dialog', { name: 'Commit changes' });
  await form.getByLabel('Summary').fill('Finish the menu');
  await form.getByRole('button', { name: 'Commit 1 file' }).click();
  await page.evaluate(() => {
    const { files } = window.flow.checkouts.agent.status;
    window.flow.change('agent', { files: [...files, { ...files[0], path: 'src/agent.ts' }] });
    window.flow.release('commit');
  });
  await expect(form).toContainText('lint: 1 error');
  await expect(block(page, 'src/agent.ts')).toBeVisible();
  await expect(form).toContainText('lint: 1 error');
  await expect(form.getByRole('button', { name: 'Commit 1 file' })).toBeEnabled();
});

test('one quiet line for this branch, the rest in a list, read once', async ({ page }) => {
  await openFlow(page, { stashes: [setAside(), setAside({ oid: '7'.repeat(40), branch: 'main', message: 'From main', files: 1 })] });
  const line = page.locator('.set-aside');
  await expect(line).toContainText(/Set aside 10 min.* ago: 4 files/);
  expect(await callsTo(page, 'stashes')).toHaveLength(1);
  await line.getByRole('button', { name: 'Delete' }).click();
  await expect(line).toHaveCount(0);
  await notices(page).getByRole('button', { name: 'Undo' }).click();
  await expect(line).toBeVisible();

  await command(page, 'Set-aside changes');
  const dialog = page.getByRole('dialog', { name: 'Set-aside changes' });
  await expect(dialog.getByRole('listitem')).toHaveCount(2);
  await page.evaluate(() => { window.flow.fail.applyStash = 'These files are in the way:\n\nsrc/nav.ts'; });
  await dialog.getByRole('listitem').filter({ hasText: 'From main' }).getByRole('button', { name: 'Restore' }).click();
  await expect(notices(page).last()).toContainText('src/nav.ts');
  await expect(line).toBeVisible();
});

test('the Files tab offers the same for any file', async ({ page }) => {
  await openFlow(page);
  await page.getByRole('tab', { name: 'Browse repo' }).click();
  await page.getByRole('button', { name: 'src', exact: true }).click();
  await page.getByRole('button', { name: /nav\.ts/ }).click({ button: 'right' });
  await expect(items(page)).toHaveText(['Open in editor', 'Show in Explorer', 'Copy path', 'Copy relative path', 'File history']);
});
