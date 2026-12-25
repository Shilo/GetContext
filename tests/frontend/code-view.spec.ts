import { expect, test } from '@playwright/test';
import { openFlow } from './flow-mock';

// How code looks, over the live demo's repositories.

test('Svelte changes are colored, and a file in Browse repo has line numbers and colors', async ({ page }) => {
  await page.goto('/demo/index.html');
  const token = '[data-line] span[style*="--diffs-token"]';
  const first = page.locator('.filewrap', { hasText: 'CartLine.svelte' }).first();
  await expect(first.locator(token).first()).toBeVisible({ timeout: 15_000 });
  await page.getByRole('tab', { name: 'Browse repo' }).click();
  await page.locator('.tree-file', { hasText: 'package.json' }).click();
  const code = page.locator('.code-file');
  await expect(code.locator(token).first()).toBeVisible({ timeout: 15_000 });
  await expect(code.locator('[data-column-number="1"]')).toBeVisible();
  await expect(code).toHaveCSS('font-variant-ligatures', 'none');
});

test('typing in a diff\'s search never runs the page\'s one-key shortcuts', async ({ page }) => {
  await page.goto('/demo/index.html');
  const first = page.locator('.filewrap', { hasText: 'CartLine.svelte' }).first();
  await first.hover();
  await first.getByRole('button', { name: 'Find in CartLine.svelte' }).click();
  const find = page.getByRole('textbox', { name: 'Search', exact: true });
  await expect(find).toBeFocused();
  // J, K, N and M move between files and mark them.
  await page.keyboard.type('jknm');
  await expect(find).toHaveValue('jknm');
  await expect(find).toBeFocused();
  await expect(first.getByRole('button', { name: 'Mark CartLine.svelte reviewed' })).toBeVisible();
});

for (const language of ['en', 'es', 'fr']) {
  test(`a changed file's header fits the smallest window in ${language}`, async ({ page }) => {
    await page.setViewportSize({ width: 500, height: 640 });
    await page.addInitScript((id) => localStorage.setItem('getcontext-language', id), language);
    await page.goto('/demo/index.html');
    await expect(page.locator('html')).toHaveAttribute('lang', language);
    const file = page.locator('[data-wrap$="src/lib/money.ts"]');
    await file.evaluate((element) => element.scrollIntoView({ block: 'start' }));
    await expect(file.locator('.changed')).toBeVisible();
    // Pointing at it brings up its menu button too.
    await file.locator('.file').hover();
    const right = (selector: string) => file.locator(selector).evaluate((element) => element.getBoundingClientRect().right);
    expect(await right('.mark')).toBeLessThanOrEqual(await right('.file'));
    await file.locator('.mark').click();
    await expect(file.locator('.mark')).toHaveAttribute('aria-pressed', 'true');
  });
}

test('a file stays where it was reached while it is drawn, and is read from its top when it gets shorter', async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 560 });
  // Until the files above are drawn, every file is near the view, and a slow start reads this one too.
  // The page hears that it is near only once the test has gone there.
  await page.addInitScript(() => {
    const Observer = window.IntersectionObserver;
    let reached = false;
    addEventListener('reached', () => { reached = true; });
    window.IntersectionObserver = class extends Observer {
      constructor(callback: IntersectionObserverCallback, options?: IntersectionObserverInit) {
        super((entries, observer) => {
          const early = (entry: IntersectionObserverEntry) => !reached && entry.target.matches('[data-wrap$="src/lib/money.ts"]');
          const held = entries.filter(early);
          const rest = entries.filter((entry) => !early(entry));
          if (rest.length) callback(rest, observer);
          if (held.length) addEventListener('reached', () => callback(held, observer), { once: true });
        }, options);
      }
    };
  });
  await page.goto('/demo/index.html');
  await expect(page.locator('.viewport:not(.waiting)').first()).toBeAttached({ timeout: 15_000 });
  const file = page.locator('[data-wrap$="src/lib/money.ts"]');
  const scroller = page.locator('.page-scroll');
  const top = () => file.evaluate((element) => Math.round(element.getBoundingClientRect().top - document.querySelector('.page-scroll')!.getBoundingClientRect().top));
  await expect(file.locator('.viewport:not(.waiting)')).toHaveCount(0);
  await file.evaluate((element) => element.scrollIntoView({ block: 'start' }));
  await page.evaluate(() => { dispatchEvent(new Event('reached')); });
  await expect(file.locator('.viewport:not(.waiting)')).toBeAttached();
  expect(Math.abs(await top())).toBeLessThanOrEqual(2);
  await scroller.evaluate((element) => { element.scrollTop += 400; });
  await expect.poll(top).toBeLessThan(-300);
  await file.getByRole('button', { name: /only/i }).click();
  await expect(file.getByText('Only what changed since you reviewed this file.')).toBeInViewport();
  await expect(file.locator('.viewport:not(.waiting)')).toBeAttached();
  expect(Math.abs(await top())).toBeLessThanOrEqual(2);
});

test('added and removed lines differ by shape and sign, not only by color', async ({ page }) => {
  await page.goto('/demo/index.html');
  const first = page.locator('.filewrap', { hasText: 'CartLine.svelte' }).first();
  await expect(first.locator('[data-line-type="change-deletion"]').first()).toBeVisible({ timeout: 15_000 });
  const before = (cell: string, kind: 'addition' | 'deletion') =>
    first.locator(`[${cell}][data-line-type="change-${kind}"]`).first().evaluate((element) => {
      const { content, width, backgroundImage: image, backgroundColor: color } = getComputedStyle(element, '::before');
      return { content, width, image, painted: Boolean(color) && !/transparent|, 0\)|\/ 0\)/.test(color) };
    });
  // The lines are drawn again when their syntax colors arrive, and a line that was replaced has no style.
  await expect.poll(() => before('data-column-number', 'addition')).toMatchObject({ content: '""', width: '4px', image: 'none', painted: true });
  await expect.poll(() => before('data-column-number', 'deletion')).toMatchObject({ content: '""', width: '4px', image: expect.stringContaining('repeating-linear-gradient') });
  await expect.poll(() => before('data-line', 'addition')).toMatchObject({ content: '"+"' });
  await expect.poll(() => before('data-line', 'deletion')).toMatchObject({ content: '"\u2212"' });
});

test('the lines around a change unfold in place', async ({ page }) => {
  await page.goto('/demo/index.html');
  const first = page.locator('.filewrap', { hasText: 'CartLine.svelte' }).first();
  await expect(first.locator('[data-line="13"]')).toBeVisible({ timeout: 15_000 });
  await expect(first.locator('[data-line="1"]')).toHaveCount(0);
  await first.getByRole('button', { name: /^12 unchanged lines/ }).click();
  await expect(first.locator('[data-line="1"]')).toContainText('<script lang="ts">');
  // The end of the file is a number once the file was read.
  await expect(first.getByText('Rest of the file')).toHaveCount(0);
});

test('the keyboard unfolds lines too, and a note on one names the line as it is now', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (text: string) => { document.documentElement.dataset.copied = text; } } });
  });
  await page.goto('/demo/index.html');
  const first = page.locator('.filewrap', { hasText: 'CartLine.svelte' }).first();
  await first.hover();
  await first.getByRole('button', { name: 'Split diff' }).click();
  // Drawing the other layout and then the syntax colors replaces the row, and its focus goes with it.
  await expect(first.locator('[data-deletions] [data-line] span[style*="--diffs-token"]').first()).toBeAttached({ timeout: 15_000 });
  await first.getByRole('button', { name: /^12 unchanged lines/ }).focus();
  await page.keyboard.press('Enter');
  const before = first.locator('[data-deletions] [data-line="1"]');
  await expect(before).toContainText('<script lang="ts">');
  await expect(first.locator('.viewport')).toBeFocused();
  // Picked in the old file's column, but it is the same line in both.
  await before.click();
  const margin = page.getByRole('complementary', { name: /^Notes for / });
  await margin.getByRole('textbox').fill('Say why this is here.');
  await margin.getByRole('textbox').press('Control+Enter');
  await expect(margin.locator('.note')).toContainText('CartLine.svelte:1');
  await page.getByRole('button', { name: /^Copy 1 note/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-copied', /CartLine\.svelte:1\n    <script lang="ts">\nSay why this is here\./);
});

test('a folded gap names the function below it, and says so when the file is another one by now', async ({ page }) => {
  await openFlow(page);
  await page.evaluate(() => {
    window.flow.answers.patch = '@@ -5,7 +5,7 @@ export function go() {\n   one();\n   two();\n   three();\n-  four();\n+  five();\n   six();\n   seven();\n   eight();\n';
    window.flow.change('agent', { files: [{ path: 'src/nav.ts', index: '', worktree: 'M', kind: 'ordinary' }, { path: 'src/new.ts', index: '', worktree: 'M', kind: 'ordinary' }] });
  });
  await page.locator('.refresh-button').click();
  const gap = page.locator('[data-wrap$="src/nav.ts"]').first().getByRole('button', { name: /^4 unchanged lines/ });
  await expect(gap).toHaveAttribute('data-getcontext-section', 'export function go()');
  // The mock's file has two lines, so it is not the one this patch was made from.
  await gap.click();
  await expect(page.getByText('Couldn’t read the lines around this change')).toBeVisible();
  await expect(gap).toBeVisible();
});
