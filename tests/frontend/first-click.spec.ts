import { expect, test } from '@playwright/test';
import { pathToFileURL } from 'node:url';

test('the offline first-click study loads both image sets and keeps results local', async ({ page }) => {
  const external: string[] = [];
  page.on('request', request => {
    if (!request.url().startsWith('file:')) external.push(request.url());
  });
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.goto(pathToFileURL('docs/design/first-click.html').href);
  await page.getByRole('button', { name: 'Start' }).click();
  const shot = page.locator('img');
  for (let phase = 0; phase < 2; phase++) {
    const current = (await shot.getAttribute('src'))!.includes('quiet-review');
    for (const [i, [x, y]] of [[345, current ? 66 : 112], [100, current ? 225 : 248], [1405, 69]].entries()) {
      await expect(page.locator('#question')).toContainText(`${phase * 3 + i + 1} / 6`);
      const bounds = (await shot.boundingBox())!;
      await shot.click({ position: { x: bounds.width * x / 1440, y: bounds.height * y / 900 } });
    }
  }
  await expect(page.locator('#results')).toContainText('worktree-reader');
  await expect(page.locator('#results')).toContainText('quiet-review');
  expect((await page.locator('#results').innerText()).match(/· hit /g)).toHaveLength(6);
  expect(external).toEqual([]);
});
