import { expect, test } from '@playwright/test';
import { pathToFileURL } from 'node:url';

for (const variant of ['', '?previous', '?labels']) test('offline first-click study keeps results local ' + (variant || 'current'), async ({ page }) => {
  const external: string[] = [];
  page.on('request', request => {
    if (!request.url().startsWith('file:')) external.push(request.url());
  });
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto(pathToFileURL('docs/design/first-click.html').href + variant);
  await page.getByRole('button', { name: 'Start' }).click();
  const shot = page.locator('img');
  for (let phase = 0; phase < 2; phase++) {
    const source = (await shot.getAttribute('src'))!;
    const earlier = source.includes('worktree-reader');
    const labelled = source.includes('review-actions');
    for (const [i, [x, y]] of [[labelled ? 470 : 345, earlier ? 112 : 66], [100, earlier ? 248 : 225], [labelled ? 1340 : 1405, 69]].entries()) {
      await expect(page.locator('#question')).toContainText(`${phase * 3 + i + 1} / 6`);
      const bounds = (await shot.boundingBox())!;
      await shot.click({ position: { x: bounds.width * x / 1440, y: bounds.height * y / 900 } });
    }
  }
  await expect(page.locator('#results')).toContainText(variant === '?previous' ? 'worktree-reader' : 'review-actions');
  await expect(page.locator('#results')).toContainText(variant ? 'quiet-review' : 'compact-menus');
  expect((await page.locator('#results').innerText()).match(/· hit /g)).toHaveLength(6);
  expect(external).toEqual([]);
});

test('a click on Commit all is recorded separately from navigation misses', async ({ page }) => {
  await page.goto(pathToFileURL('docs/design/first-click.html').href);
  await page.getByRole('button', { name: 'Start' }).click();
  const shot = page.locator('img');
  for (let phase = 0; phase < 2; phase++) {
    await page.getByRole('button', { name: 'Unsure' }).click();
    const bounds = (await shot.boundingBox())!;
    await shot.click({ position: { x: 20, y: 20 } });
    await shot.click({ position: { x: bounds.width * 1290 / 1440, y: bounds.height * 69 / 900 } });
  }
  const result = await page.locator('#results').innerText();
  for (const kind of ['unsure', 'elsewhere', 'commit-all target']) expect(result.split(kind)).toHaveLength(3);
});
