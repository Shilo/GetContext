import { expect, test } from '@playwright/test';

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
