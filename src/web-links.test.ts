import { expect, it, vi } from 'vitest';
import type { WebLinks } from './history-client';
import { siteName, WebSites } from './web-links.svelte';

it('names a website, or gives the address of a company’s own server', () => {
  expect(siteName('https://github.com/a/b')).toBe('GitHub');
  expect(siteName('https://dev.azure.com/a/b')).toBe('Azure DevOps');
  expect(siteName('https://team.visualstudio.com/a')).toBe('Azure DevOps');
  expect(siteName('https://git.example.test/a/b')).toBe('git.example.test');
});

it('reads links once for each state, and keeps only the newest answer', async () => {
  const answers: ((links: WebLinks) => void)[] = [];
  const links = vi.fn(() => new Promise<WebLinks>((resolve) => answers.push(resolve)));
  const sites = new WebSites({ links });
  sites.ensure('a', 'one');
  sites.ensure('a', 'one');
  expect(links).toHaveBeenCalledTimes(1);
  sites.ensure('a', 'two');
  answers[1]({ repository: 'https://gitlab.com/a/b', branch: null });
  await vi.waitFor(() => expect(sites.site('a')).toBe('GitLab'));
  answers[0]({ repository: 'https://github.com/a/b', branch: null });
  await Promise.resolve();
  expect(sites.site('a')).toBe('GitLab');
  expect(sites.site(undefined)).toBeUndefined();
});

it('offers nothing when the links cannot be read', async () => {
  const links = vi.fn().mockResolvedValueOnce({ repository: 'https://github.com/a/b', branch: null }).mockRejectedValueOnce(new Error('No.'));
  const sites = new WebSites({ links });
  sites.ensure('a', 'one');
  await vi.waitFor(() => expect(sites.site('a')).toBe('GitHub'));
  sites.ensure('a', 'two');
  await vi.waitFor(() => expect(sites.site('a')).toBeUndefined());
});
