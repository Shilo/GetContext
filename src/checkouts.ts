import { t } from 'whisper-i18n/svelte';
import type { AgentTool, Checkout, Repository } from './client';

export interface CheckoutChoice {
  repository: Repository;
  checkout: Checkout;
}

export const toolNames: Record<AgentTool, string> = {
  claude: 'Claude',
  codex: 'Codex',
  t3: 'T3 Code',
  cursor: 'Cursor',
  copilot: 'Copilot',
};

export function checkoutLabel(checkout: Checkout): string {
  return checkout.branch ?? (checkout.head ? t('checkouts.detached', { head: checkout.head.slice(0, 8) }) : t('checkouts.noCommits'));
}

export function choicesFor(repositories: readonly Repository[]): CheckoutChoice[] {
  return repositories.filter((repository) => !repository.hidden).flatMap((repository) =>
    repository.checkouts.map((checkout) => ({ repository, checkout })),
  );
}

export function searchCheckouts(choices: readonly CheckoutChoice[], query: string): CheckoutChoice[] {
  const text = query.trim().toLowerCase();
  if (!text) return [...choices];
  const terms = text.split(/\s+/);
  const exact: CheckoutChoice[] = [];
  const partial: CheckoutChoice[] = [];
  for (const choice of choices) {
    const { repository, checkout } = choice;
    const fields = [
      repository.name,
      repository.path,
      checkoutLabel(checkout),
      checkout.path,
      checkout.head ?? '',
      checkout.tool ? toolNames[checkout.tool] : '',
    ].map((part) => part.toLowerCase());
    const label = `${repository.name} · ${checkoutLabel(checkout)}`.toLowerCase();
    if (fields.includes(text) || label === text) exact.push(choice);
    else if (terms.every((term) => fields.some((field) => field.includes(term)))) partial.push(choice);
  }
  return [...exact, ...partial];
}

export function repoPathQualifier(repository: Repository, repositories: readonly Repository[]): string | undefined {
  const sameName = repositories.filter((other) => other.name.toLowerCase() === repository.name.toLowerCase());
  if (sameName.length < 2) return undefined;
  const suffix = distinctSuffix(repository.path, sameName.filter((other) => other.id !== repository.id)
    .map((other) => other.path), 2);
  return suffix === repository.path ? repository.path : suffix.split('/').slice(0, -1).join('/');
}

export function checkoutPathQualifier(checkout: Checkout, checkouts: readonly Checkout[]): string | undefined {
  const peers = checkouts.filter((peer) => peer.id !== checkout.id && checkoutLabel(peer) === checkoutLabel(checkout));
  return peers.length ? distinctSuffix(checkout.path, peers.map((peer) => peer.path), 1) : undefined;
}

export function distinctSuffix(path: string, alternatives: string[], minimum: number): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  const alternativeParts = alternatives.map((other) => other.split(/[\\/]/).filter(Boolean));
  for (let depth = minimum; depth < parts.length; depth += 1) {
    const suffix = parts.slice(-depth).join('/');
    if (!alternativeParts.some((other) => other.slice(-depth).join('/').toLowerCase() === suffix.toLowerCase())) {
      return suffix;
    }
  }
  return path;
}
