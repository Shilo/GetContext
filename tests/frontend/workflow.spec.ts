import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { GhState, PullRequest } from '../../src/next-step-client';
import { callsTo, edited, openFlow } from './flow-mock';

const step = (page: Page) => page.locator('.page-bar .next-step');
const header = (page: Page) => page.locator('.toolbar');
const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const block = (page: Page, path = 'src/nav.ts') => page.getByRole('region', { name: path, exact: true });
const margin = (page: Page) => page.getByRole('complementary', { name: /^Notes for / });
const line = (page: Page, at: number, path = 'src/nav.ts') =>
  page.locator(`[data-wrap$="${path}"] [data-line="${at}"][data-line-type="change-addition"]`);
const pr = (state: string, over: Partial<PullRequest> = {}): GhState => ({ gh: 'ready', pullRequest: {
  number: 7, title: 'Navigation', body: '', url: 'https://github.com/fixture/web/pull/7', state, draft: false, checkState: 'passing', ...over } });

async function openCheckout(page: Page, search: string) {
  await page.keyboard.press('Control+p');
  const field = page.getByRole('combobox', { name: 'Search all folders' });
  await field.fill(search);
  await field.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Switch folder' })).toBeHidden();
}

test.describe('the next step', () => {
  test('on no branch, says so instead of offering a commit', async ({ page }) => {
    await openFlow(page, { agent: { branch: null, upstream: null, files: edited('src/menu.ts') } });
    await expect(step(page)).toContainText('This folder is on no branch, so it can’t commit here');
    await expect(step(page).getByRole('button')).toHaveText(['Create branch…']);
    await page.evaluate(() => window.flow.change('agent', { files: [] }));
    await page.locator('.refresh-button').click();
    await expect(step(page)).toContainText('1 commit is on no branch');
    // gh reads pull requests by branch, and there is none.
    expect((await callsTo(page, 'gh')).filter(([, , branch]) => branch !== null)).toEqual([]);
  });

  test('when both sides changed, lists what a force push removes and asks before it', async ({ page }) => {
    await openFlow(page, { agent: { ahead: 2, behind: 3 } });
    await expect(step(page)).toContainText('2 to push, 3 to pull');
    // The step has it, so the header does not repeat it.
    await expect(header(page).getByRole('button', { name: /to pull|^Pull|^Push/ })).toHaveCount(0);
    await step(page).getByRole('button', { name: 'Choose how to sync…' }).click();
    const dialog = page.getByRole('dialog', { name: 'Your branch and the remote have both changed' });
    await expect(dialog).toContainText('Only here: 2. Only on origin/t3/nav: 3.');
    await dialog.getByRole('button', { name: 'Replace the remote…' }).click();
    await expect(dialog.getByRole('listitem')).toHaveText([/Fix the header on GitHub\s*Robin · 2 h/, /\(No subject\)/, 'There are more commits than listed here.']);
    const force = dialog.getByRole('button', { name: 'Force push' });
    await expect(force).toBeDisabled();
    expect(await callsTo(page, 'sync')).toEqual([]);

    // Refused: the dialog comes back with the reason, and the list has to be read and confirmed again.
    await page.evaluate(() => { window.flow.fail.sync = 'diverged: The remote moved again.'; });
    await dialog.getByRole('checkbox').check();
    await force.click();
    await expect(dialog.getByRole('alert')).toHaveText('The remote moved again.');
    await expect(force).toHaveCount(0);
    await dialog.getByRole('button', { name: 'Replace the remote…' }).click();
    await expect(force).toBeDisabled();
    await dialog.getByRole('checkbox').check();
    await force.click();
    await expect(dialog).toBeHidden();
    await expect(notices(page)).toHaveText(/Commits pushed\./);
    expect(await callsTo(page, 'sync')).toEqual([['sync', 'agent', 'force_push', 'agent:2:3'], ['sync', 'agent', 'force_push', 'agent:2:3']]);
  });

  test('a push refused because the remote moved opens the same choice', async ({ page }) => {
    await openFlow(page, { base: null, agent: { branch: 'main', upstream: 'origin/main', ahead: 1 } });
    await page.evaluate(() => { window.flow.fail.push = 'diverged: The remote has commits you don’t have.'; });
    await step(page).getByRole('button', { name: 'Push 1 commit' }).click();
    await expect(page.getByRole('dialog', { name: 'Your branch and the remote have both changed' }).getByRole('alert')).toHaveCount(0);
    await expect(page.getByRole('dialog', { name: 'Your branch and the remote have both changed' })).toBeVisible();
    await expect(notices(page)).toHaveCount(0);
  });

  for (const [name, agent, relink] of [
    ['no upstream', { upstream: null }, false],
    ['a deleted upstream', { upstream: 'origin/t3/nav', upstreamGone: true }, false],
    ['an upstream with another name', { upstream: 'origin/main' }, true],
  ] as const) test(`publishes a branch with ${name}`, async ({ page }) => {
    await openFlow(page, { agent: { ...agent, publish: true }, gh: { 't3/nav': { gh: 'signedOut' } } });
    await step(page).getByRole('button', { name: 'Publish branch' }).click();
    const dialog = page.getByRole('dialog', { name: 'Publish t3/nav?' });
    await expect(dialog.getByText('This branch is linked to origin/main now.', { exact: false })).toHaveCount(relink ? 1 : 0);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    expect(await callsTo(page, 'push')).toEqual([]);
    await step(page).getByRole('button', { name: 'Publish branch' }).click();
    await dialog.getByRole('button', { name: 'Publish branch' }).click();
    await expect(notices(page)).toHaveText(/Published t3\/nav\./);
    expect(await callsTo(page, 'push')).toEqual([['push', 'agent', 't3/nav', true]]);
  });

  test('the base branch can be published too', async ({ page }) => {
    await openFlow(page, { base: null, agent: { branch: 'main', upstream: null, publish: true } });
    await expect(step(page).getByRole('button', { name: 'Publish branch' })).toBeVisible();
  });

  test('names the operation to finish, and conflicts', async ({ page }) => {
    await openFlow(page, { agent: { operation: 'rebase', files: edited('src/menu.ts') } });
    await expect(step(page)).toHaveText('Finish the rebase in your agent or a terminal first');
    await page.evaluate(() => window.flow.change('agent', { operation: null, files: [{ path: 'src/menu.ts', index: 'U', worktree: 'U', kind: 'conflict' }] }));
    await page.locator('.refresh-button').click();
    await expect(step(page)).toHaveText('Resolve the conflicts first');
  });

  test('a merged pull request offers cleanup in a linked worktree only', async ({ page }) => {
    await openFlow(page, { gh: { 't3/nav': pr('MERGED', { head: 'a'.repeat(40) }) } });
    await expect(step(page)).toContainText('PR #7 merged');
    await expect(step(page).getByRole('button', { name: 'Clean up…' })).toBeVisible();
    // Work after the merge is not in it.
    await page.evaluate(() => window.flow.change('agent', { head: 'b'.repeat(40), ahead: 1 }));
    await page.locator('.refresh-button').click();
    await expect(step(page).getByRole('button', { name: 'Open pull request' })).toBeVisible();
  });

  test('offers nothing while gh is still answering', async ({ page }) => {
    await openFlow(page, { hold: ['gh'] });
    await expect(block(page)).toBeVisible();
    await expect.poll(() => callsTo(page, 'gh')).toHaveLength(1);
    await expect(step(page)).toHaveText('');
    await page.evaluate(() => window.flow.release('gh'));
    await expect(step(page).getByRole('button', { name: 'Open pull request' })).toBeVisible();
  });

  test('each branch has its own pull request state, and a late answer does not replace it', async ({ page }) => {
    await openFlow(page, { hold: ['gh'], gh: { 't3/nav': pr('OPEN'), 'claude/forms': pr('OPEN', { number: 9 }) } });
    await expect.poll(() => callsTo(page, 'gh')).toHaveLength(1);
    // The first answer is held for t3/nav; the other branch asks and gets its own.
    await page.evaluate(() => { delete window.flow.hold.gh; });
    await openCheckout(page, 'claude/forms');
    await expect(step(page)).toContainText('PR #9');
    await page.evaluate(() => window.flow.release('gh'));
    await expect(step(page)).toContainText('PR #9');
    await openCheckout(page, 't3/nav');
    await expect(step(page)).toContainText('PR #7');
  });

  test('a lock another Git process held is waited out without a refresh button', async ({ page }) => {
    await openFlow(page, { agent: { locked: true, files: edited('src/menu.ts') } });
    await expect(step(page).getByRole('button', { name: 'Commit 1 file' })).toBeVisible();
    const before = (await callsTo(page, 'status')).filter(([, id]) => id === 'agent').length;
    await page.evaluate(() => { window.flow.checkouts.agent.status = { ...window.flow.checkouts.agent.status, locked: false }; });
    await expect.poll(async () => (await callsTo(page, 'status')).filter(([, id]) => id === 'agent').length).toBeGreaterThan(before);
    await expect(page.locator('.refresh-button')).toHaveCount(0);
  });

  test('saves that are not on screen yet are shown before they can be committed', async ({ page }) => {
    await openFlow(page, { agent: { files: edited('src/menu.ts') } });
    await expect(step(page).getByRole('button', { name: 'Commit 1 file' })).toBeVisible();
    await page.evaluate((files) => window.flow.change('agent', { files }), edited('src/menu.ts', 'src/late.ts'));
    await step(page).getByRole('button', { name: 'Show new changes' }).click();
    await expect(block(page, 'src/late.ts')).toBeVisible();
    await expect(step(page).getByRole('button', { name: 'Commit all 2 files' })).toBeVisible();
  });
});

test.describe('the header', () => {
  test('sync shows progress and Stop, in its own checkout only', async ({ page }) => {
    await openFlow(page, { agent: { behind: 2 }, hold: ['sync'] });
    await header(page).getByRole('button', { name: 'Pull 2' }).click();
    await expect(header(page).getByRole('status')).toHaveText('Pulling…');
    await page.evaluate(() => window.flow.progress(40));
    await expect(header(page).locator('.percent')).toHaveText('40%');
    // The token was read for the state on screen, before the click.
    expect(await callsTo(page, 'target', 'sync')).toEqual([['target', 'agent'], ['sync', 'agent', 'pull_fast_forward', 'agent:0:2']]);

    await openCheckout(page, 'claude/forms');
    await expect(header(page).getByRole('button', { name: 'Stop' })).toHaveCount(0);
    await page.evaluate(() => window.flow.release('sync'));
    // It ends in the checkout it began in, by name.
    await expect(notices(page)).toHaveText(/web · t3\/nav · C:\\Agents\\agent — Pulled the newest commits\./);
  });

  test('Stop ends a fetch without calling it a failure', async ({ page }) => {
    await openFlow(page, { hold: ['fetch'] });
    await header(page).getByRole('button', { name: /t3\/nav/ }).click();
    await page.getByRole('dialog', { name: 'Branch' }).getByRole('button', { name: 'Fetch' }).click();
    await expect(header(page).getByRole('status')).toHaveText('Fetching…');
    await header(page).getByRole('button', { name: 'Stop' }).click();
    await expect(notices(page)).toHaveText(/Stopped\./);
    await expect(notices(page)).toHaveAttribute('data-tone', 'success');
    await expect(header(page).getByRole('button', { name: 'Stop' })).toHaveCount(0);
  });

  test('the branch button has its own menu, by keyboard and in a narrow window', async ({ page }) => {
    await page.setViewportSize({ width: 700, height: 700 });
    await openFlow(page);
    const trigger = page.locator('.branch-trigger');
    await trigger.focus();
    await page.keyboard.press('Enter');
    const menu = page.getByRole('dialog', { name: 'Branch' });
    await expect(trigger).toHaveAttribute('aria-expanded', 'true');
    await expect(menu.getByRole('button').filter({ hasNotText: '2 h' })).toHaveText([...Array(3).fill(''), 'Create branch…', 'Update from main', 'Merge into main…', 'Compare branches…', 'Fetch']);
    const box = (await menu.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(700);
    await expect(menu.getByRole('textbox')).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(menu.getByRole('button', { name: 'Fetch' })).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(menu.getByRole('button', { name: 'Compare branches…' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(menu).toBeHidden();
    await expect(trigger).toBeFocused();
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(await callsTo(page, 'fetch')).toEqual([]);

    // Compare starts from the branch this work is measured against.
    await trigger.click();
    await menu.getByRole('button', { name: 'Compare branches…' }).click();
    await expect(page.getByRole('combobox', { name: 'Base' }).locator('option:checked')).toHaveText('main');
    await expect(page.getByText('src/menu.ts').first()).toBeVisible();
  });
});

test.describe('shortcuts', () => {
  test('J, K, M and N move through the review, also with Caps Lock on', async ({ page }) => {
    await openFlow(page, { commits: ['Newest', 'Older', 'Oldest'] });
    await expect(block(page)).toBeVisible();
    const current = page.locator('.filewrap.current');
    await page.keyboard.press('j');
    await expect(current).toHaveAttribute('data-wrap', /src\/nav\.ts$/);
    await page.keyboard.press('J');
    await expect(current).toHaveAttribute('data-wrap', /older-1\.ts$/);
    await page.keyboard.press('k');
    await expect(current).toHaveAttribute('data-wrap', /src\/nav\.ts$/);
    await page.keyboard.press('M');
    // Its commit has nothing left to read, so it folds to one line.
    await expect(page.getByRole('button', { name: /^Newest 1 file reviewed/ })).toBeVisible();
    await expect(current).toHaveAttribute('data-wrap', /older-1\.ts$/);
    await page.keyboard.press('n');
    await expect(current).toHaveAttribute('data-wrap', /older-/);
  });

  test('? lists every shortcut, and Ctrl keys do not reach the browser behind a dialog', async ({ page }) => {
    await openFlow(page);
    await expect(block(page)).toBeVisible();
    await page.keyboard.press('?');
    const sheet = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
    await expect(sheet.locator('div', { hasText: 'Next file to review' })).toContainText('N');
    await expect(sheet.locator('div', { hasText: 'Mark reviewed and go to the next file' })).toContainText('M');
    await expect(sheet.locator('div', { hasText: 'Switch folder' })).toContainText('Ctrl+P');
    await expect(sheet.locator('div', { hasText: 'Add note' })).toContainText('Enter');
    await expect(sheet.locator('dt').first()).toHaveText('Next file');
    // Ctrl+P would open the print dialog; with a dialog open it does nothing at all.
    const prevented = await page.evaluate(() => {
      const event = new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true });
      document.body.dispatchEvent(event);
      return event.defaultPrevented;
    });
    expect(prevented).toBe(true);
    await expect(page.getByRole('dialog', { name: 'Switch folder' })).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(sheet).toBeHidden();
  });

  test('the palette offers what can run now, and says when nothing matches', async ({ page }) => {
    await openFlow(page, { agent: { behind: 1 } });
    await expect(header(page).getByRole('button', { name: 'Pull 1' })).toBeVisible();
    await page.keyboard.press('Control+k');
    const palette = page.getByRole('dialog', { name: 'Commands' });
    await expect(palette.getByRole('button', { name: 'Pull', exact: true })).toBeVisible();
    await expect(palette.getByRole('button', { name: 'Commit all files' })).toHaveCount(0);
    await palette.getByRole('searchbox').fill('disk');
    await expect(palette.getByRole('button')).toHaveText(['Free up space']);
    await palette.getByRole('searchbox').fill('no such thing');
    await expect(palette).toContainText('No matching commands.');
    // One Escape closes it, also with text in the field.
    await page.keyboard.press('Escape');
    await expect(palette).toBeHidden();
    await page.keyboard.press('Control+k');
    // What people from other clients type.
    for (const [typed, first] of [['log', 'Show history'], ['blame', /^Actions for/], ['delete branch', 'Switch or create branch…'], ['preferences', 'Settings'], ['terminal', 'Open in…'], ['sync', 'Pull']] as const) {
      await palette.getByRole('searchbox').fill(typed);
      await expect(palette.getByRole('button').first()).toHaveText(first);
    }
    await palette.getByRole('searchbox').fill('show history');
    await page.keyboard.press('Enter');
    await expect(page.getByRole('tab', { name: 'History' })).toHaveAttribute('aria-selected', 'true');
  });

  test('Shift and the arrows select lines to copy', async ({ page }) => {
    await openFlow(page);
    const viewport = block(page).locator('.viewport:not(.waiting)');
    await viewport.focus();
    for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'Shift+ArrowDown']) await page.keyboard.press(key);
    const copy = block(page).getByRole('button', { name: /^Copy/ });
    await expect(copy.first()).toBeVisible();
    await copy.first().click();
    await expect.poll(() => page.evaluate(() => window.flow.clipboard)).toMatch(/const label = 'after';\r?\n\s*return label;/);
  });
});

test.describe('messages', () => {
  test('a success leaves by itself, not while it is read; an error stays', async ({ page }) => {
    await page.clock.install();
    await openFlow(page, { agent: { behind: 1 } });
    await page.evaluate(() => { window.flow.fail.fetch = 'No network. Check the connection and try again.'; });
    const fetch = async () => {
      await page.locator('.branch-trigger').click();
      await page.getByRole('dialog', { name: 'Branch' }).getByRole('button', { name: 'Fetch' }).click();
    };
    await fetch();
    await expect(notices(page)).toHaveText(/No network/);
    await fetch();
    const done = notices(page).filter({ hasText: 'Fetched the newest branches.' });
    await expect(done).toBeVisible();
    await expect(page.locator('.notices')).toHaveAttribute('aria-live', 'polite');
    await done.hover();
    await page.clock.runFor(20_000);
    await expect(done).toBeVisible();
    await page.mouse.move(1, 1);
    await page.clock.runFor(7_000);
    await expect(done).toHaveCount(0);
    await expect(notices(page)).toHaveText(/No network/);
    await notices(page).getByRole('button', { name: 'Dismiss message' }).click();
    await expect(notices(page)).toHaveCount(0);
  });

  test('a commit that fails after its folder was left is reported by name', async ({ page }) => {
    await openFlow(page, { agent: { files: edited('src/menu.ts') }, assist: 'Claude Code', hold: ['commit'] });
    await page.evaluate(() => { window.flow.fail.commit = 'The commit hook failed.'; });
    await step(page).getByRole('button', { name: 'Commit 1 file' }).click();
    await expect.poll(() => callsTo(page, 'commit')).toHaveLength(1);
    await openCheckout(page, 'claude/forms');
    await page.evaluate(() => window.flow.release('commit'));
    await expect(notices(page)).toHaveText(/t3\/nav · C:\\Agents\\agent — The commit didn’t go through\. Open that folder to see why\./);
  });

  test('a failed read keeps the page and offers to try again', async ({ page }) => {
    await openFlow(page);
    await expect(block(page)).toBeVisible();
    await page.evaluate(() => { window.flow.fail.status = 'The drive is not connected.'; window.flow.change('agent', {}); });
    const banner = page.locator('.page-banner');
    await expect(banner).toContainText('may be out of date. The drive is not connected.');
    await expect(block(page)).toBeVisible();
    await banner.getByRole('button', { name: 'Try again' }).click();
    await expect(banner).toHaveCount(0);
  });

  test('a commit that reached the remote no longer offers Undo', async ({ page }) => {
    await openFlow(page, { agent: { files: edited('src/menu.ts') }, assist: 'Claude Code' });
    await step(page).getByRole('button', { name: 'Commit 1 file' }).click();
    const last = page.getByRole('region', { name: 'Last commit' });
    await expect(last.getByRole('button', { name: 'Undo' })).toBeVisible();
    // Pushed from a terminal: the app learns it from the next read.
    await page.evaluate(() => window.flow.change('agent', { ahead: 0 }));
    await expect(last.getByRole('button', { name: 'Undo' })).toHaveCount(0);
  });
});

test.describe('drafts', () => {
  test('pull request text survives Cancel, a failure and a switch', async ({ page }) => {
    await openFlow(page);
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
    await expect(form.getByLabel('Title')).toHaveValue('Polish the navigation');
    await form.getByLabel('Description').fill('Why the menu changed.');
    await form.getByRole('button', { name: 'Cancel' }).click();
    await openCheckout(page, 'claude/forms');
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    await expect(form.getByLabel('Description')).toHaveValue('');
    await page.keyboard.press('Escape');
    await openCheckout(page, 't3/nav');
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    await expect(form.getByLabel('Description')).toHaveValue('Why the menu changed.');

    await page.evaluate(() => { window.flow.fail.createPullRequest = 'GitHub did not answer. Try again.'; });
    await form.getByRole('button', { name: 'Open pull request' }).click();
    await expect(form.getByRole('alert')).toHaveText('GitHub did not answer. Try again.');
    await expect(form.getByLabel('Description')).toHaveValue('Why the menu changed.');
    await form.getByRole('button', { name: 'Open pull request' }).click();
    await expect(form).toBeHidden();
    await expect(step(page)).toContainText('PR #42');
  });

  test('Escape keeps a typed note, and a saved note can be changed', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openFlow(page);
    await line(page, 2).click();
    const field = margin(page).getByRole('textbox');
    await field.fill('Name this better.');
    await field.press('Escape');
    await line(page, 2).click();
    await expect(field).toHaveValue('Name this better.');
    await field.press('Enter');
    const card = margin(page).getByRole('group', { name: 'Your note on nav.ts:2' });
    await card.getByRole('button', { name: /Change this note/ }).click();
    await expect(field).toHaveValue('Name this better.');
    await field.fill('Call it title.');
    await margin(page).getByRole('button', { name: 'Save note' }).click();
    await expect(card).toContainText('Call it title.');
    await expect(margin(page).getByRole('group', { name: /^Your note/ })).toHaveCount(1);
    expect(await page.evaluate(() => window.flow.stored.map(({ text }) => text))).toEqual(['Call it title.']);
  });

  test('copied notes can be brought back', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openFlow(page);
    await line(page, 2).click();
    await margin(page).getByRole('textbox').fill('Name this better.');
    await margin(page).getByRole('textbox').press('Enter');
    await margin(page).getByRole('button', { name: /^Copy 1 note/ }).click();
    await expect(margin(page)).toHaveCount(0);
    await notices(page).getByRole('button', { name: 'Restore notes' }).click();
    await expect(margin(page).getByRole('group', { name: 'Your note on nav.ts:2' })).toContainText('Name this better.');
  });
});

test.describe('what the reader had stays', () => {
  test('a finding stays when its file is marked, and a refresh stops a running AI review and says so', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openFlow(page, { assist: 'Claude Code', commits: ['Newest', 'Older'] });
    const ask = async () => {
      await page.getByRole('button', { name: /^(Ask Claude|More ways Claude)/ }).click();
      await page.locator('.ai-menu .menu-item').first().click();
    };
    await ask();
    const finding = margin(page).getByRole('group', { name: 'Claude flagged nav.ts:3' });
    await expect(finding).toBeVisible();
    await page.getByRole('button', { name: 'Mark nav.ts reviewed' }).click();
    await expect(margin(page)).toContainText('This drops the old fallback.');

    await page.evaluate(() => { window.flow.hold.review = true; });
    await ask();
    await expect.poll(() => callsTo(page, 'review')).toHaveLength(2);
    await page.evaluate((files) => window.flow.change('agent', { files }), edited('src/menu.ts'));
    await page.locator('.refresh-button').click();
    await expect(notices(page)).toHaveText(/The AI review stopped because the changes were refreshed\./);
    expect(await callsTo(page, 'cancelReview')).toHaveLength(1);
  });

  test('History and Files keep what was open through a refresh', async ({ page }) => {
    await openFlow(page, { commits: ['Newest', 'Older'] });
    await page.getByRole('tab', { name: 'History' }).click();
    await page.getByRole('button', { name: /^Older/ }).click();
    const details = page.getByRole('region', { name: 'Commit details' });
    await expect(details.getByRole('heading', { name: 'Older' })).toBeVisible();
    await page.evaluate(() => window.flow.change('agent', { head: 'b'.repeat(40) }, { commits: ['Brand new', 'Newest', 'Older'] }));
    await page.keyboard.press('r');
    await expect(page.getByRole('button', { name: /^Brand new/ })).toBeVisible();
    await expect(details.getByRole('heading', { name: 'Older' })).toBeVisible();

    await page.getByRole('tab', { name: 'Browse repo' }).click();
    await page.getByRole('button', { name: 'src', exact: true }).click();
    await page.getByRole('button', { name: /nav\.ts/ }).click();
    const preview = page.getByRole('region', { name: 'File preview' });
    await expect(preview).toContainText('nav.ts');
    await page.evaluate((files) => window.flow.change('agent', { files }), edited('src/nav.ts'));
    await page.keyboard.press('r');
    await expect(page.locator('.refresh-button')).toHaveCount(0);
    await expect(preview).toContainText('nav.ts');
    await expect(page.getByRole('button', { name: /menu\.ts/ })).toBeVisible();
  });
});

test('a diff of many thousand lines is drawn only when asked for', async ({ page }) => {
  const patch = `@@ -0,0 +1,20001 @@\n${'+one\n'.repeat(20_001)}`;
  await openFlow(page, { agent: { files: edited('src/menu.ts') }, commits: [], answers: { patch } });
  await expect(block(page, 'src/menu.ts')).toContainText('20,001 lines changed. Drawing them all takes a few seconds.');
  await block(page, 'src/menu.ts').getByRole('button', { name: 'Show the diff' }).click();
  await expect(block(page, 'src/menu.ts')).not.toContainText('Drawing them all');
  await expect(block(page, 'src/menu.ts').locator('diffs-container')).toBeVisible();
  // Wrapping measures every line, which would double the wait.
  await expect(block(page, 'src/menu.ts').locator('[data-overflow]').first()).toHaveAttribute('data-overflow', 'scroll');
});

test.describe('menus', () => {
  test('a file has one menu, from its button and a right-click', async ({ page }) => {
    await openFlow(page);
    const menu = page.getByRole('dialog', { name: 'Actions for nav.ts' });
    await block(page).hover();
    await block(page).getByRole('button', { name: 'Actions for nav.ts' }).click();
    await expect(menu.getByRole('button')).toHaveText(['Copy as prompt', 'Open in editor', 'Show in Explorer', 'Copy path', 'Copy relative path', 'File history']);
    await page.keyboard.press('Escape');
    await expect(menu).toBeHidden();
    await block(page).locator('.file').click({ button: 'right', position: { x: 200, y: 10 } });
    await menu.getByRole('button', { name: 'Copy as prompt' }).click();
    await expect(notices(page)).toHaveText(/Review context copied\./);
    expect(await page.evaluate(() => window.flow.clipboard)).toContain('src/nav.ts');
  });

  test('a commit has one menu, from its header and a right-click on its row', async ({ page }) => {
    await openFlow(page, { commits: ['Newest', 'Older'] });
    await page.getByRole('tab', { name: 'History' }).click();
    const menu = page.getByRole('dialog', { name: 'Commit actions' });
    await page.getByRole('button', { name: 'Commit actions' }).click();
    await menu.getByRole('button', { name: 'Copy commit ID' }).click();
    const newest = await page.evaluate(() => window.flow.clipboard);
    await page.getByRole('button', { name: /^Older/ }).click({ button: 'right' });
    await menu.getByRole('button', { name: 'Copy commit ID' }).click();
    await expect.poll(() => page.evaluate(() => window.flow.clipboard)).not.toBe(newest);
    await expect(notices(page)).toHaveText(/Commit ID copied\./);
  });
});
