import { describe, expect, it } from 'vitest';
import { blockedBy, unmergedIn } from './branch-client';
import type { BranchList, LocalBranch } from './branch-client';
import { branchRows, nameFrom, ROW_LIMIT, suggestName } from './branches';

const local = (name: string): LocalBranch => ({
  name, oid: name, subject: '', committedAt: 0, upstream: null, upstreamGone: false, ahead: 0, behind: 0, checkoutId: null, checkoutPath: null, main: false,
});
const list = (names: string[], remotes: string[] = []): BranchList => ({
  current: names[0], base: null, truncated: false, local: names.map(local),
  remote: remotes.map((name) => ({ name, remote: 'origin', oid: name, subject: '', committedAt: 0 })),
});
const names = (rows: { name: string }[]) => rows.map(({ name }) => name);

describe('the branch menu’s rows', () => {
  const some = list(['fix/nav-bar', 'feat/nav', 'nav', 'main'], ['sam/nav', 'sam/cart']);

  it('keeps Git’s order and folds the remote branches until they are asked for', () => {
    const rows = branchRows(some, '', false);
    expect(names(rows.local)).toEqual(['fix/nav-bar', 'feat/nav', 'nav', 'main']);
    expect(rows).toMatchObject({ remote: [], folded: 2, create: undefined });
    expect(names(branchRows(some, '', true).remote)).toEqual(['sam/nav', 'sam/cart']);
  });

  it('puts an exact name first and finds remote branches without asking', () => {
    const rows = branchRows(some, ' NAV ', false);
    expect(names(rows.local)).toEqual(['nav', 'fix/nav-bar', 'feat/nav']);
    expect(names(rows.remote)).toEqual(['sam/nav']);
    expect(rows).toMatchObject({ folded: 0, create: undefined });
    expect(names(branchRows(some, 'origin/sam', false).remote)).toEqual(['sam/nav', 'sam/cart']);
    expect(names(branchRows(some, 'bar fix', false).local)).toEqual(['fix/nav-bar']);
  });

  it('offers a new branch for any name that is free, also when others contain it', () => {
    expect(branchRows(some, 'fix the menu', false)).toMatchObject({ local: [], remote: [], create: 'fix-the-menu' });
    expect(branchRows(some, 'nav-b', false).create).toBe('nav-b');
    expect(branchRows(some, 'sam/CART', false).create).toBeUndefined();
  });

  it('draws a limited number of rows and counts the rest', () => {
    const many = list(Array.from({ length: ROW_LIMIT + 7 }, (_, index) => `work/${index}`));
    expect(branchRows(many, '', false)).toMatchObject({ hidden: 7 });
    expect(branchRows(many, '', false).local).toHaveLength(ROW_LIMIT);
  });
});

describe('branch names', () => {
  it('turns spaces into dashes', () => {
    expect(nameFrom('  fix  the menu ')).toBe('fix-the-menu');
  });

  it('suggests one from the newest commit, or else the folder', () => {
    expect(suggestName('feat(cart)!: Add “gift cards” & coupons', 'C:\\x')).toBe('add-gift-cards-coupons');
    expect(suggestName('Größe prüfen', 'C:\\x')).toBe('größe-prüfen');
    expect(suggestName(undefined, 'C:\\Users\\dev\\.codex\\worktrees\\7f3a\\Web App\\')).toBe('web-app');
    expect(suggestName('→', '/home/dev/api')).toBe('api');
    const long = suggestName('Make every single notification in the whole application go away by itself', '');
    expect(long).toBe('make-every-single-notification-in-the-whole');
  });
});

it('reads the two refusals that have a way on, and leaves the others alone', () => {
  expect(blockedBy('blocked:{"message":"No.","files":["a"]}')).toEqual({ message: 'No.', files: ['a'] });
  expect(unmergedIn('unmerged:{"message":"No.","commits":[{"oid":"1","subject":"x"}],"more":false}')?.commits).toHaveLength(1);
  expect(blockedBy('Something else: blocked:')).toBeUndefined();
});
