import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { CommitStep } from './commit-client';
import { clearText, commitWork, dropDraft, dropSuggestion, messageOf, offerMessage, runCommit, STEP_DELAY_MS, suggestMessage, updateWork } from './commit-drafts';

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => {
  vi.useRealTimers();
  clearText('a');
  clearText('b');
});

it('keeps each folder’s text apart, and puts a message back only into an empty form', () => {
  offerMessage('a', 'Undone commit\n\nWhy it changed.\n');
  expect(commitWork('a')).toMatchObject({ subject: 'Undone commit', body: 'Why it changed.' });
  expect(messageOf(commitWork('a'))).toBe('Undone commit\n\nWhy it changed.');
  expect(commitWork('b').subject).toBe('');
  offerMessage('a', 'Another');
  expect(commitWork('a').subject).toBe('Undone commit');
});

it('drops an untouched draft with another selection, and keeps an edited one', () => {
  offerMessage('a', 'Drafted', { tool: 'Claude Code', about: 'one' });
  expect(dropDraft('a', 'one')).toBe(false);
  expect(commitWork('a').subject).toBe('Drafted');
  expect(dropDraft('a', 'two')).toBe(false);
  expect(commitWork('a').subject).toBe('');

  offerMessage('a', 'Drafted', { tool: 'Claude Code', about: 'one' });
  updateWork('a', { subject: 'Drafted and edited' });
  expect(dropDraft('a', 'two')).toBe(true);
  expect(commitWork('a')).toMatchObject({ subject: 'Drafted and edited', drafted: undefined });
});

it('forgets an unedited squash message, but not an edited one', () => {
  suggestMessage('a', 'Squashed commit of the following:\n\ncommit 1');
  dropSuggestion('a');
  expect(commitWork('a').subject).toBe('');
  suggestMessage('a', 'Squashed commit of the following:');
  updateWork('a', { subject: 'Add search' });
  dropSuggestion('a');
  expect(commitWork('a').subject).toBe('Add search');
});

it('names a step only when it takes a while, and always ends', async () => {
  let step!: (step: CommitStep) => void;
  let fail!: (reason: Error) => void;
  const run = runCommit('a', (onStep) => new Promise((_, reject) => { step = onStep; fail = reject; }));
  step({ step: 'hook', hook: 'pre-commit' });
  expect(commitWork('a').running).toEqual({});
  vi.advanceTimersByTime(STEP_DELAY_MS);
  expect(commitWork('a').running).toEqual({ step: { step: 'hook', hook: 'pre-commit' } });
  step({ step: 'signing' });
  expect(commitWork('a').running?.step).toEqual({ step: 'signing' });
  fail(new Error('refused'));
  await expect(run).rejects.toThrow('refused');
  expect(commitWork('a').running).toBeUndefined();
});
