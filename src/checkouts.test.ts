import { describe, expect, test } from 'vitest';
import { checkoutLabel, checkoutPathQualifier, choicesFor, repoPathQualifier, searchCheckouts } from './checkouts';
import type { Checkout, Repository } from './client';

function checkout(path: string, branch: string | null): Checkout {
  return { id: path, path, branch, head: 'd5e2b935c7e7d8cd', main: false, locked: false, available: true, tool: 't3' };
}

function repository(path: string, checkouts: Checkout[]): Repository {
  return { id: path, name: 'api', path, checkouts, rootIds: [1], available: true, hidden: false };
}

describe('checkout picker identity', () => {
  const one = checkout('C:/agents/blue/worktree', null);
  const two = checkout('C:/agents/amber/worktree', null);
  const north = repository('C:/north/api', [one, two]);
  const south = repository('C:/south/api', [checkout('C:/south/api', 'main')]);

  test('distinguishes repositories and detached worktrees with matching labels', () => {
    expect(repoPathQualifier(north, [north, south])).toBe('north');
    expect(checkoutLabel(one)).toBe('Detached · d5e2b935');
    expect(checkoutPathQualifier(one, north.checkouts)).toBe('blue/worktree');
    expect(checkoutPathQualifier(two, north.checkouts)).toBe('amber/worktree');
  });

  test('finds the exact checkout across repo, tool, path and commit', () => {
    const choices = choicesFor([north, south]);
    expect(searchCheckouts(choices, 'api Amber d5e2b935 T3').map((choice) => choice.checkout)).toEqual([two]);
    expect(searchCheckouts(choices, 'd5e2b935c7e7d8cd').map(({ checkout: result }) => result)).toEqual([one, two, south.checkouts[0]]);
    expect(searchCheckouts(choices, ' C:/agents/blue/worktree ')[0]?.checkout).toBe(one);
    expect(searchCheckouts(choicesFor([{ ...north, hidden: true }, south]), 'amber')).toEqual([]);
  });
});
