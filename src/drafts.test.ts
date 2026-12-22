import { describe, expect, it } from 'vitest';
import { clearText, offerMessage, suggestMessage, updateWork } from './commit-drafts';
import { Drafts, isTyped } from './drafts.svelte';

const target = { path: 'a.ts', side: 'additions' as const, line: 3 };

describe('drafts', () => {
  it('keeps a pull request draft for its own checkout and branch', () => {
    const drafts = new Drafts();
    drafts.setPullRequest('one', 'feat', { title: 'Cart', body: 'Why', error: 'gh failed' });
    expect(drafts.pullRequest('one', 'feat')).toEqual({ title: 'Cart', body: 'Why', error: 'gh failed' });
    expect(drafts.pullRequest('one', 'feat2')).toBeUndefined();
    expect(drafts.pullRequest('two', 'feat')).toBeUndefined();
    drafts.setPullRequest('one', 'feat', { title: ' ', body: '' });
    expect(drafts.pullRequest('one', 'feat')).toBeUndefined();
  });

  it('takes a pull request draft along when its branch is renamed', () => {
    const drafts = new Drafts();
    drafts.setPullRequest('one', 'feat', { title: 'Cart', body: 'Why' });
    drafts.renameBranch('one', 'feat', 'cart');
    expect(drafts.pullRequest('one', 'feat')).toBeUndefined();
    expect(drafts.pullRequest('one', 'cart')).toEqual({ title: 'Cart', body: 'Why' });
    drafts.renameBranch('one', 'other', 'cart');
    expect(drafts.pullRequest('one', 'cart')).toBeDefined();
  });

  it('counts a commit message the user wrote, and not one the app filled in', () => {
    const drafts = new Drafts();
    updateWork('typed', { subject: 'Fix cart' });
    offerMessage('drafted', 'Fix cart', { tool: 'Claude', about: '' });
    suggestMessage('squashed', 'Squash');
    expect(drafts.checkouts).toEqual(['typed']);
    updateWork('drafted', { body: 'Because' });
    expect(drafts.checkouts).toEqual(['typed', 'drafted']);
    ['typed', 'drafted', 'squashed'].forEach(clearText);
  });

  it('names each checkout with unsent text once', () => {
    const drafts = new Drafts();
    drafts.notes.set('one', { target, text: 'Look here', revision: 1 });
    drafts.notes.set('two', { target, text: '  ', revision: 1 });
    drafts.setPullRequest('one', 'feat', { title: 'Cart', body: '' });
    drafts.setPullRequest('three', 'fix', { title: '', body: 'Body' });
    expect(drafts.checkouts).toEqual(['one', 'three']);
  });

  it('does not count a saved note opened but not changed', () => {
    const saved = { target, revision: 1, replaces: { id: 4, text: 'Old' } };
    expect(isTyped({ ...saved, text: 'Old' })).toBe(false);
    expect(isTyped({ ...saved, text: 'New' })).toBe(true);
    expect(isTyped(undefined)).toBe(false);
  });
});
