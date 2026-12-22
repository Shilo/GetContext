import { SvelteMap } from 'svelte/reactivity';
import type { HistoryClient, WebLinks } from './history-client';

const names: Record<string, string> = {
  'github.com': 'GitHub', 'gitlab.com': 'GitLab', 'bitbucket.org': 'Bitbucket', 'dev.azure.com': 'Azure DevOps',
};

/** What a menu calls the website behind a link: its name, or the address of a company's own server. */
export function siteName(url: string): string {
  const { hostname } = new URL(url);
  if (hostname.endsWith('.visualstudio.com')) return 'Azure DevOps';
  return names[hostname] ?? hostname;
}

/** Each checkout's links, read when it opens and again when its branch or remote changes. */
export class WebSites {
  readonly #links = new SvelteMap<string, WebLinks>();
  readonly #read = new Map<string, string>();

  constructor(private readonly client: Pick<HistoryClient, 'links'>) {}

  get(checkoutId: string | undefined): WebLinks | undefined {
    return checkoutId === undefined ? undefined : this.#links.get(checkoutId);
  }

  /** The website's name, or undefined when the repository has none the app knows. */
  site(checkoutId: string | undefined): string | undefined {
    const repository = this.get(checkoutId)?.repository;
    return repository ? siteName(repository) : undefined;
  }

  /** `state` names what the links depend on. The same state is read once. */
  ensure(checkoutId: string, state: string) {
    if (this.#read.get(checkoutId) === state) return;
    this.#read.set(checkoutId, state);
    this.client.links(checkoutId).then((links) => {
      if (this.#read.get(checkoutId) === state) this.#links.set(checkoutId, links);
    }, () => {
      // Without links there are no entries to click. The next change reads them again.
      if (this.#read.get(checkoutId) === state) this.#links.delete(checkoutId);
    });
  }
}
