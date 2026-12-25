import { expect, test, type Page } from '@playwright/test';
import type { CommitClient, CommitOutcome, CommitPreview, CommitStep } from '../../src/commit-client';

// The commit form over the live demo's in-memory repositories. Each test
// replaces the client methods whose answers it is about.

interface Probe {
  prepares: { path: string; staged: boolean }[][];
  messages: string[];
  stops: number;
  /** The running commit's hook, while `holdConfirm` waits. */
  step: (step: CommitStep) => void;
  settle: (outcome: CommitOutcome) => void;
  refuse: (reason: string) => void;
}
declare global { interface Window { probe: Probe; __GETCONTEXT_TEST_COMMIT__?: CommitClient } }

const encoded = (path: string) => [...new TextEncoder().encode(path)];
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Commit changes' });
const summary = (page: Page) => dialog(page).getByLabel('Summary');
const attempt = (page: Page) => page.getByRole('region', { name: 'Commit attempt' });
const commitButton = (page: Page) => dialog(page).getByRole('button', { name: /^Commit (\d+ files?|the formatted version)$/ });

async function open(page: Page) {
  await page.goto('/demo/index.html');
  await expect(page.locator('.go-main')).toHaveText('Commit all 5 files');
  await page.evaluate(() => {
    const client = window.__GETCONTEXT_TEST_COMMIT__!;
    const { prepare, confirm } = client;
    window.probe = { prepares: [], messages: [], stops: 0, step: () => {}, settle: () => {}, refuse: () => {} };
    client.prepare = (id, files, status) => {
      window.probe.prepares.push(files.map((item) => ({ path: item.file.path, staged: item.staged })));
      return prepare(id, files, status);
    };
    client.confirm = (id, confirmation, message, onStep) => {
      window.probe.messages.push(message);
      return confirm(id, confirmation, message, onStep);
    };
    client.stop = async () => { window.probe.stops += 1; };
  });
}

/** The next commits wait for the test, as they do while a hook runs. */
const holdConfirm = (page: Page) => page.evaluate(() => {
  window.__GETCONTEXT_TEST_COMMIT__!.confirm = (_id, _confirmation, message, onStep) => new Promise((resolve, reject) => {
    window.probe.messages.push(message);
    window.probe.step = onStep!;
    window.probe.settle = resolve;
    window.probe.refuse = (reason) => reject(new Error(reason));
    onStep!({ step: 'hook', hook: 'pre-commit' });
  });
});

/** Adds to each preview what `extra` gives for its files. */
const previewWith = (page: Page, extra: Partial<CommitPreview>, once = false) => page.evaluate(([extra, once]) => {
  const client = window.__GETCONTEXT_TEST_COMMIT__!;
  const { prepare } = client;
  client.prepare = async (id, files, status) => {
    const preview = { ...await prepare(id, files, status), ...extra };
    if (once) client.prepare = prepare;
    return preview;
  };
}, [extra, once] as const);

async function writeMyself(page: Page) {
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Write the message myself…' }).click();
  await expect(dialog(page)).toBeVisible();
}

test('the form starts in Summary, says what is missing, and Ctrl+Enter commits', async ({ page }, info) => {
  await open(page);
  await writeMyself(page);
  await expect(summary(page)).toBeFocused();
  await expect(commitButton(page)).toBeDisabled();
  await expect(dialog(page)).toContainText('Write a summary to commit.');
  await expect(commitButton(page)).toHaveAccessibleDescription(/Write a summary to commit\./);

  const patch = dialog(page).locator('pre').first();
  await expect(patch).not.toContainText('diff --git');
  await expect(patch.locator('.add').first()).toBeVisible();
  const colors = await patch.evaluate((node) => ['.add', '.context'].map((kind) => getComputedStyle(node.querySelector(kind)!).color));
  expect(colors[0]).not.toBe(colors[1]);
  await page.screenshot({ path: info.outputPath('commit-form.png') });

  await page.keyboard.type('Apply promo codes');
  await expect(commitButton(page)).toBeEnabled();
  await page.keyboard.press('Control+Enter');
  await expect(dialog(page)).toBeHidden();
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Committed 5 files: “Apply promo codes”.');
});

test('typed text survives Cancel and another tab, and Undo puts the message back', async ({ page }) => {
  await open(page);
  await writeMyself(page);
  await summary(page).fill('Half a thought');
  await dialog(page).getByLabel('Description').fill('And why.');
  await dialog(page).getByRole('button', { name: 'Cancel' }).click();
  await page.getByRole('tab', { name: 'History' }).click();
  await page.getByRole('tab', { name: 'Review' }).click();
  await writeMyself(page);
  await expect(summary(page)).toHaveValue('Half a thought');
  await expect(dialog(page).getByLabel('Description')).toHaveValue('And why.');

  await commitButton(page).click();
  const last = page.getByRole('region', { name: 'Last commit' });
  await last.getByRole('button', { name: 'Edit message' }).click();
  await expect(page.getByLabel('Commit message', { exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await last.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(page.locator('.go-main')).toHaveText('Commit all 5 files');
  await writeMyself(page);
  await expect(summary(page)).toHaveValue('Half a thought');
  await expect(dialog(page).getByLabel('Description')).toHaveValue('And why.');
});

test('quick clicks read the selection once, and Select reviewed takes only reviewed files', async ({ page }) => {
  await open(page);
  // Mark one uncommitted file reviewed on the page.
  await page.locator('.file', { hasText: 'coupons.ts' }).first().getByRole('button', { name: /reviewed/i }).first().click();
  await page.getByRole('button', { name: 'Commit options', exact: true }).click();
  await page.getByRole('button', { name: 'Choose which files to commit…' }).click();
  await expect(dialog(page)).toContainText('Select at least one file.');
  await expect(dialog(page).getByRole('checkbox').first()).toBeFocused();
  await page.evaluate(() => { window.probe.prepares = []; });
  const boxes = dialog(page).getByRole('checkbox');
  // In one go: on a busy PC, clicks from here come too slowly to count as quick.
  await boxes.evaluateAll((all) => all.slice(0, 4).forEach((box) => (box as HTMLInputElement).click()));
  await expect(dialog(page).locator('.review-files details')).toHaveCount(4);
  const prepares = await page.evaluate(() => window.probe.prepares);
  expect(prepares).toHaveLength(1);
  expect(prepares[0]).toHaveLength(4);

  await dialog(page).getByRole('button', { name: 'Select reviewed' }).click();
  await expect(dialog(page).locator('.review-files details')).toHaveCount(1);
  await expect(dialog(page).locator('.review-files summary')).toContainText('src/lib/checkout/coupons.ts');
});

test('files that can’t be committed are listed together and left out with one click', async ({ page }) => {
  await open(page);
  await previewWith(page, {
    id: null, files: [], problems: [
      { path: encoded('src/lib/money.ts'), reason: 'It is a submodule. Commit inside it first.' },
      { path: encoded('src/routes/Checkout.svelte'), reason: 'Another program has it open.' },
    ],
  }, true);
  await writeMyself(page);
  await summary(page).fill('The other three');
  const problems = dialog(page).getByRole('region', { name: 'Files that can’t be committed' });
  await expect(problems).toContainText('2 files can’t be committed here:');
  await expect(problems.getByRole('listitem')).toHaveCount(2);
  await expect(commitButton(page)).toBeDisabled();
  await problems.getByRole('button', { name: 'Leave these out' }).click();
  await expect(problems).toBeHidden();
  await expect(commitButton(page)).toHaveText('Commit 3 files');
  await expect(commitButton(page)).toBeEnabled();
});

test('files without text are named with their size and still commit', async ({ page }) => {
  await open(page);
  const file = (path: string, content: 'binary' | 'tooLarge' | 'notUtf8', size: number) => ({ path: encoded(path), staged: false, content, size, patches: [] });
  await previewWith(page, {
    files: [file('logo.png', 'binary', 2048), file('data.json', 'tooLarge', 3 << 20), file('old.txt', 'notUtf8', 12)],
    unchanged: [encoded('crlf.txt')],
  });
  await writeMyself(page);
  const rows = dialog(page).locator('.review-files summary');
  await expect(rows.nth(0)).toContainText(/Binary · 2/);
  await expect(rows.nth(1)).toContainText(/Too large to show · 3/);
  await expect(rows.nth(2)).toContainText(/Not UTF-8 text · 12/);
  await expect(dialog(page)).toContainText('crlf.txt has no change Git would store');
  await summary(page).fill('Add assets');
  await expect(commitButton(page)).toBeEnabled();
});

test('a missing name and email are asked for in the form', async ({ page }) => {
  await open(page);
  await previewWith(page, { identity: { name: 'Ada', email: '' } }, true);
  await page.evaluate(() => {
    window.__GETCONTEXT_TEST_COMMIT__!.setIdentity = async (_id, name, email) => { window.probe.messages.push(`${name} <${email}>`); };
  });
  // One click would draft with AI: the author is needed before anything is sent.
  await page.evaluate(() => { window.__GETCONTEXT_TEST_NEXT__!.draftCommit = async () => { throw new Error('sent too early'); }; });
  await previewWith(page, { identity: { name: 'Ada', email: '' } }, true);
  await page.locator('.go-main').click();
  await expect(dialog(page)).toContainText('Set your name and email first.');
  await expect(dialog(page)).not.toContainText('sent too early');
  await expect(dialog(page).getByLabel('Name', { exact: true })).toHaveValue('Ada');
  await dialog(page).getByLabel('Email').fill('ada@example.invalid');
  await dialog(page).getByRole('button', { name: 'Save for this repository' }).click();
  await expect(dialog(page)).toContainText('Write a summary to commit.');
  expect(await page.evaluate(() => window.probe.messages)).toEqual(['Ada <ada@example.invalid>']);
});

test('a long hook names itself, can be hidden, and stops only after a warning', async ({ page }, info) => {
  await open(page);
  await holdConfirm(page);
  await writeMyself(page);
  await summary(page).fill('Slow hook');
  await commitButton(page).click();
  await expect(dialog(page)).toContainText('Running the pre-commit hook…');
  await dialog(page).getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(dialog(page)).toContainText('Stopping a hook can leave files half-changed.');
  expect(await page.evaluate(() => window.probe.stops)).toBe(0);
  await page.screenshot({ path: info.outputPath('hook-running.png') });
  await dialog(page).getByRole('button', { name: 'Keep waiting' }).click();

  await dialog(page).getByRole('button', { name: 'Hide' }).click();
  await expect(dialog(page)).toBeHidden();
  await expect(attempt(page)).toContainText('Running the pre-commit hook…');
  await attempt(page).getByRole('button', { name: 'Stop', exact: true }).click();
  await attempt(page).getByRole('button', { name: 'Stop anyway' }).click();
  await expect(attempt(page)).toContainText('Stopping…');
  expect(await page.evaluate(() => window.probe.stops)).toBe(1);

  await page.evaluate(() => window.probe.refuse('The pre-commit hook stopped this commit:\n\nlint: 2 errors'));
  await expect(attempt(page)).toContainText('lint: 2 errors');
  await attempt(page).getByRole('button', { name: 'Open commit form' }).click();
  await expect(dialog(page)).toContainText('lint: 2 errors');
  await expect(summary(page)).toHaveValue('Slow hook');
  // The files were read again, so the next try is one click.
  await expect(commitButton(page)).toBeEnabled();
});

test('a formatting hook’s version is reviewed and committed with one more click', async ({ page }) => {
  await open(page);
  await holdConfirm(page);
  await writeMyself(page);
  await summary(page).fill('Format me');
  await commitButton(page).click();
  await page.evaluate((path) => window.probe.settle({
    state: 'hookChanged', reason: 'The pre-commit hook ran, and src/lib/money.ts changed.', output: 'prettier', paths: [path],
    preview: { id: 99, files: [{ path, staged: false, content: 'text', size: 9, patches: [{ source: 'unstaged', text: '+formatted\n' }] }] },
  }), encoded('src/lib/money.ts'));
  await expect(dialog(page)).toContainText('src/lib/money.ts changed.');
  await expect(dialog(page).locator('pre')).toContainText('+formatted');
  await expect(commitButton(page)).toHaveText('Commit the formatted version');
  await commitButton(page).click();
  await page.evaluate(() => window.probe.settle({ state: 'complete', receipt: { oid: 'f'.repeat(40), subject: 'Format me', message: 'Format me', hookWarnings: [] } }));
  await expect(page.getByRole('region', { name: 'Last commit' })).toContainText('Format me');
  expect(await page.evaluate(() => window.probe.messages)).toEqual(['Format me', 'Format me']);
});

test('one click with AI: a hook that changes files keeps the drafted message', async ({ page }) => {
  await open(page);
  await holdConfirm(page);
  await page.locator('.go-main').click();
  await expect(attempt(page)).toContainText('Running the pre-commit hook…');
  await page.evaluate((path) => window.probe.settle({
    state: 'hookChanged', reason: 'The pre-commit hook ran, and src/lib/money.ts changed.', output: '', paths: [path], preview: null,
  }), encoded('src/lib/money.ts'));
  await expect(dialog(page)).toContainText('src/lib/money.ts changed.');
  await expect(summary(page)).toHaveValue('feat(checkout): apply promo codes in the order summary');
  await expect(commitButton(page)).toBeEnabled();
});

test('a commit that fails after switching folders says so, and waits in its folder', async ({ page }) => {
  await open(page);
  await holdConfirm(page);
  await writeMyself(page);
  await summary(page).fill('Left behind');
  await commitButton(page).click();
  await dialog(page).getByRole('button', { name: 'Hide' }).click();
  await page.locator('.work', { hasText: 'search-filters' }).first().click();
  await expect(page.locator('.branch-trigger')).toContainText('t3/search-filters');
  await expect(attempt(page)).toHaveCount(0);
  await page.evaluate(() => window.probe.refuse('The pre-commit hook stopped this commit:\n\nlint'));
  await expect(page.locator('.notice:not(.clone-notice)')).toContainText(/storefront.* — The commit didn’t go through\./);
  await page.locator('.work', { hasText: 'checkout-redesign' }).first().click();
  await expect(attempt(page)).toContainText('lint');
  await attempt(page).getByRole('button', { name: 'Open commit form' }).click();
  await expect(summary(page)).toHaveValue('Left behind');
});

test('a squash merge offers its message, and an untouched one is not kept', async ({ page }) => {
  await open(page);
  await previewWith(page, { message: 'Squashed commit of the following:\n\ncommit 1' }, true);
  await writeMyself(page);
  await expect(summary(page)).toHaveValue('Squashed commit of the following:');
  await dialog(page).getByRole('button', { name: 'Cancel' }).click();
  await writeMyself(page);
  await expect(summary(page)).toHaveValue('');
});
