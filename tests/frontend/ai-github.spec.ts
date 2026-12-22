import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import type { GhState, PullRequest } from '../../src/next-step-client';
import { callsTo, edited, openFlow } from './flow-mock';

const step = (page: Page) => page.locator('.page-bar .next-step');
const notices = (page: Page) => page.locator('.notice:not(.clone-notice)');
const commitForm = (page: Page) => page.getByRole('dialog', { name: 'Commit changes' });
const more = (page: Page) => step(page).getByRole('button', { name: 'Other ways to do this' });
const created = (page: Page, tick: string) => commitForm(page).getByRole('checkbox', { name: tick });
const pull: PullRequest = {
  number: 7, title: 'Navigation', body: 'Calmer.', url: 'https://github.com/fixture/web/pull/7', state: 'OPEN', draft: false, checkState: 'failing',
};
const opened: GhState = { gh: 'ready', pullRequest: pull };
const tool = 'Claude Code';

test.describe('commits', () => {
  test('a new secret file opens the form unticked, and the user can still tick it', async ({ page }) => {
    await openFlow(page, { assist: tool, agent: { files: edited('.env', 'src/menu.ts') }, answers: { prepare: ['.env'] } });
    await step(page).getByRole('button', { name: 'Commit all 2 files' }).click();
    const form = commitForm(page);
    await expect(form).toContainText('.env is new and usually holds secrets, so it isn’t selected. Tick it to commit it anyway.');
    await expect(created(page, '.env')).not.toBeChecked();
    await expect(created(page, 'src/menu.ts')).toBeChecked();
    // Nothing went to the writer and nothing was committed.
    expect(await callsTo(page, 'draftCommit', 'commit')).toEqual([]);

    await created(page, '.env').check();
    await form.getByLabel('Summary').fill('Add the settings');
    await form.getByRole('button', { name: 'Commit 2 files' }).click();
    await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Add the settings');
    expect(await callsTo(page, 'commit')).toHaveLength(1);
  });

  test('a folder with only a secret file commits nothing until it is ticked', async ({ page }) => {
    await openFlow(page, { agent: { files: edited('.env') }, answers: { prepare: ['.env'] } });
    await step(page).getByRole('button', { name: 'Commit 1 file' }).click();
    await expect(created(page, '.env')).not.toBeChecked();
    await expect(commitForm(page).getByRole('button', { name: 'Select files' })).toBeDisabled();
  });

  test('a message with an unusual layout goes into the form, not into a commit', async ({ page }) => {
    await openFlow(page, { assist: tool, agent: { files: edited('src/menu.ts') },
      answers: { draftCommit: { text: '[nav] Improve the menu\n\n* Less noise', fallback: null, check: 'longBody' } } });
    await step(page).getByRole('button', { name: 'Commit 1 file' }).click();
    const form = commitForm(page);
    await expect(form).toContainText('Claude Code wrote a long description. Check it, then commit.');
    await expect(form.getByLabel('Summary')).toHaveValue('[nav] Improve the menu');
    await expect(form.getByLabel('Description')).toHaveValue('* Less noise');
    expect(await callsTo(page, 'commit')).toEqual([]);
    await form.getByRole('button', { name: 'Commit 1 file' }).click();
    await expect.poll(() => callsTo(page, 'commit')).toHaveLength(1);
  });

  test('a refused commit can be handed to an agent', async ({ page }) => {
    const refused = { state: 'hookRefused', reason: 'The pre-commit hook refused the commit. Nothing was committed.\nlint: 1 error', hook: 'pre-commit', output: 'lint: 1 error', code: 1 };
    await openFlow(page, { assist: tool, agent: { files: edited('src/menu.ts') }, answers: { commit: refused } });
    await step(page).getByRole('button', { name: 'Commit 1 file' }).click();
    const form = commitForm(page);
    await expect(form.getByRole('alert')).toContainText('lint: 1 error');
    await form.getByRole('button', { name: 'Copy for your agent' }).click();
    await expect(form).toContainText('Copied. Paste into your agent’s chat.');
    const text = await page.evaluate(() => window.flow.clipboard);
    expect(text).toContain('The pre-commit hook stopped my commit in C:\\Agents\\agent (repository web, branch t3/nav). Nothing was committed.');
    expect(text).toContain('- src/menu.ts');
    expect(text).toContain('(exit code 1):\n    lint: 1 error');
    // Another selection or attempt drops the offer with the error.
    await page.evaluate(() => { delete window.flow.answers.commit; });
    await form.getByRole('button', { name: 'Commit 1 file' }).click();
    await expect(page.getByRole('region', { name: 'Last commit' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Copy for your agent' })).toHaveCount(0);
  });
});

test.describe('pull requests', () => {
  test('without a GitHub remote, only the push is offered', async ({ page }) => {
    await openFlow(page, { agent: { ahead: 1 }, gh: { 't3/nav': { gh: 'noGitHub' } } });
    await expect(step(page).getByRole('button', { name: 'Push 1 commit' })).toBeVisible();
    // The arrow beside it holds the merges with the base branch, and nothing about pull requests.
    await expect(step(page).getByRole('button')).toHaveCount(2);
    await step(page).getByRole('button', { name: 'Other ways to do this' }).click();
    await expect(page.getByRole('dialog', { name: 'Other ways to do this' }).getByRole('button')).toHaveText(['Update from main', 'Merge into main…']);
  });

  test('when gh fails, says why, tries again, and still pushes', async ({ page }) => {
    await openFlow(page, { agent: { ahead: 1 }, gh: { 't3/nav': { gh: 'unavailable', reason: 'GitHub can’t be reached.' } } });
    await expect(step(page)).toContainText('GitHub can’t be reached.');
    await expect(page.locator('.toolbar').getByRole('button', { name: /^Push/ })).toBeVisible();
    await page.evaluate(() => { delete window.flow.gh['t3/nav']; });
    await step(page).getByRole('button', { name: 'Try again' }).click();
    await expect(step(page).getByRole('button', { name: 'Open pull request' })).toBeVisible();
  });

  test('Try again can be pressed again when gh fails the same way', async ({ page }) => {
    await openFlow(page, { gh: { 't3/nav': { gh: 'unavailable', reason: 'GitHub can’t be reached.' } } });
    const again = step(page).getByRole('button', { name: 'Try again' });
    await again.click();
    await expect(again).toBeEnabled();
  });

  test('opens a draft from the arrow menu', async ({ page }) => {
    await openFlow(page, { assist: tool });
    await more(page).click();
    await page.getByRole('button', { name: 'Open as draft' }).click();
    await expect.poll(() => callsTo(page, 'createPullRequest')).toEqual([
      ['createPullRequest', 'agent', 't3/nav', 'main', 'Calmer navigation', 'Less noise.', false, true],
    ]);
    await expect(step(page).locator('.pr-status')).toHaveText('PR #42 (draft) · Checks running');
  });

  test('a template opens the form with the drafted text above it', async ({ page }) => {
    await openFlow(page, { assist: tool, answers: { template: '## Testing\n- [ ] Tried it' } });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
    await expect(form.getByRole('alert')).toHaveText('This repository has a pull request template. Fill it in, then open the pull request.');
    await expect(form.getByLabel('Description')).toHaveValue('Less noise.\n\n## Testing\n- [ ] Tried it');
    expect(await callsTo(page, 'createPullRequest')).toEqual([]);
  });

  test('without AI, the template fills the empty form and is not kept as typed text', async ({ page }) => {
    await openFlow(page, { answers: { template: '## Testing' } });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
    await expect(form.getByLabel('Description')).toHaveValue('## Testing');
    await form.getByRole('button', { name: 'Cancel' }).click();
    await page.evaluate(() => { window.flow.answers.template = '## Changed'; });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    await expect(form.getByLabel('Description')).toHaveValue('## Changed');
  });

  test('an organization’s fork continues on GitHub’s page', async ({ page }) => {
    await openFlow(page, { assist: tool, answers: { createPullRequest: { complete: true } } });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    await expect(notices(page)).toContainText('Pushed. Finish the pull request on GitHub’s page');
    await expect(page.getByRole('region', { name: 'Pull request' })).toHaveCount(0);
  });

  test('a description too long for the link stays in the form to copy', async ({ page }) => {
    await openFlow(page, { assist: tool, answers: { createPullRequest: { complete: false } } });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    const form = page.getByRole('dialog', { name: 'Open a pull request on main' });
    await expect(form.getByRole('alert')).toContainText('copy it from here');
    await expect(form.getByLabel('Description')).toHaveValue('Less noise.');
  });

  test('editing starts from the text on GitHub and never silently replaces newer text', async ({ page }) => {
    await openFlow(page, { assist: tool });
    await step(page).getByRole('button', { name: 'Open pull request' }).click();
    const message = page.getByRole('region', { name: 'Pull request' });
    await page.evaluate((now) => { window.flow.answers.readPullRequest = now; }, { ...pull, number: 42, title: 'Changed on GitHub' });
    await message.getByRole('button', { name: 'Edit title and description' }).click();
    const form = page.getByRole('dialog', { name: 'Edit the pull request' });
    await expect(form.getByLabel('Title')).toHaveValue('Changed on GitHub');
    await expect(form.getByRole('alert')).toContainText('changed on GitHub since');
    await form.getByLabel('Title').fill('Mine');
    await page.evaluate((now) => { window.flow.answers.readPullRequest = now; }, { ...pull, number: 42, title: 'Changed again' });
    await form.getByRole('button', { name: 'Save' }).click();
    await expect(form.getByRole('alert')).toContainText('while you were editing');
    expect(await callsTo(page, 'editPullRequest')).toEqual([]);
    await form.getByRole('button', { name: 'Save' }).click();
    await expect.poll(() => callsTo(page, 'editPullRequest')).toEqual([['editPullRequest', 42, 'Mine', 'Calmer.']]);
  });

  test('shows the checks by their code', async ({ page }) => {
    await openFlow(page, { gh: { 't3/nav': opened } });
    await expect(step(page).locator('.pr-status')).toHaveText('PR #7 · Checks failing');
  });
});

test('a note follows its line, and says when the line is gone', async ({ page }) => {
  await openFlow(page);
  const line = (at: number) => page.locator(`[data-wrap$="src/nav.ts"] [data-line="${at}"][data-line-type="change-addition"]`);
  const margin = page.getByRole('complementary', { name: /^Notes for / });
  const addNote = async (at: number) => {
    await line(at).click();
    await margin.getByRole('textbox').fill('Is this used?');
    await margin.getByRole('textbox').press('Control+Enter');
  };
  await addNote(3);
  await expect(margin.locator('.note')).toContainText('nav.ts:3');

  const edit = async (patch: string) => {
    await page.evaluate((text) => {
      window.flow.answers.patch = text;
      const { files } = window.flow.checkouts.agent.status;
      window.flow.change('agent', { files: [...files, { path: `src/other-${files.length}.ts`, index: '', worktree: 'M', kind: 'ordinary' }] });
    }, patch);
    await page.locator('.refresh-button').click();
  };
  const send = page.getByRole('button', { name: /^Copy 1 note/ });
  await edit("@@ -1,3 +1,6 @@\n export function go() {\n-  return 'before';\n+  const a = 1;\n+  const b = 2;\n+  const label = 'after';\n+  return label;\n }\n");
  await expect(margin.locator('.note')).toContainText('nav.ts:5');
  await send.click();
  await expect.poll(() => page.evaluate(() => window.flow.clipboard)).toContain('src/nav.ts:5\n    return label;\nIs this used?');

  // Sending cleared it. The next one loses its line.
  await addNote(5);
  await expect(margin.locator('.note')).toContainText('nav.ts:5');
  await edit("@@ -1,3 +1,3 @@\n export function go() {\n-  return 'before';\n+  return title;\n }\n");
  await expect(margin.locator('.note')).toContainText('This line has changed since the note.');
  await send.click();
  await expect.poll(() => page.evaluate(() => window.flow.clipboard)).toContain('(this line has changed since the note)\nIs this used?');
});
