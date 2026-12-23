import { describe, expect, it } from 'vitest';
import type { PageFile, PageSection, ReviewPage, ViewedState } from './review-client';
import {
  chipText, changedFiles, doneMessage, folderHints, nestedNote, nextUnread, readingOrder, scopeOf, sectionDone, sections, unreadCount, withState,
} from './review-page';

const bytes = (text: string) => [...new TextEncoder().encode(text)];

function file(path: string, options: Partial<PageFile> & { state?: ViewedState } = {}): PageFile {
  return {
    path: bytes(path), oldPath: null, status: 'modified', source: 'base', identity: null, state: 'unseen',
    generated: false, beforeBaseline: false, reviewedBlob: null, ...options,
  };
}

const NOW = 1_800_000_000_000;
const commit = (oid: string, subject: string, files: PageFile[], ago = 7200): PageSection => ({
  kind: 'commit', files,
  commit: { oid, parents: [], author_name: 'A', author_email: 'a@example.test', authored_at: NOW / 1000 - ago, subject },
});

function page(sectionList: PageSection[], base: string | null = 'main'): ReviewPage {
  const draft = { head: 'h'.repeat(40), base, before: 'b'.repeat(40), sections: sectionList, toReview: 0, truncated: false };
  return { ...draft, toReview: unreadCount(draft) };
}

const sample = () => page([
  { kind: 'uncommitted', files: [file('src/base.ts'), file('notes.md', { source: 'untracked', status: 'added' })] },
  commit('c'.repeat(40), 'Add a cart', [file('src/cart.ts', { source: 'committed' })]),
  commit('d'.repeat(40), 'Add coupons', [
    file('src/coupon.ts', { source: 'committed', state: 'seen' }),
    file('package-lock.json', { source: 'committed', generated: true }),
  ], 3 * 86400),
]);

describe('the one-page review', () => {
  it('groups files: Uncommitted first, then each commit, with generated files apart and not counted', () => {
    const list = sections(sample(), NOW);
    expect(list.map((section) => section.title)).toEqual(['Uncommitted', 'Add a cart', 'Add coupons']);
    expect(list[0].sub).toBe('2 files');
    expect(list[1].sub).toBe('committed 2 h ago');
    expect(list[1].sha).toBe('ccccccc');
    expect(list[2].files.map((item) => item.path)).toEqual(['src/coupon.ts']);
    expect(list[2].generated.map((item) => item.path)).toEqual(['package-lock.json']);
    expect(readingOrder(list).map((item) => item.name)).toEqual(['base.ts', 'notes.md', 'cart.ts', 'coupon.ts']);
    expect(sample().toReview).toBe(3);
  });

  it('adds the folder to a file name only where two files share it', () => {
    const files = readingOrder(sections(page([{ kind: 'uncommitted', files: [
      file('src/routes/cart/+page.svelte'), file('src/routes/account/+page.svelte'), file('src/cart.ts'), file('index.ts'), file('src/index.ts'),
    ] }]), NOW));
    const hints = folderHints(files);
    expect(files.map((item) => hints.get(item.key))).toEqual(['cart', 'account', undefined, '', 'src']);
  });

  it('names the repositories inside this one, the first few in the line', () => {
    expect(nestedNote(sample())).toBeUndefined();
    const nested = (...paths: string[]) => nestedNote({ ...sample(), nestedRepositories: paths.map(bytes) });
    expect(nested('tools/cli/')).toEqual({ text: '1 nested repository is not part of this one: tools/cli', all: 'tools/cli' });
    const many = nested('a/', 'b/', 'c/', 'd/', 'e/')!;
    expect(many.text).toMatch(/^5 nested repositories are not part of this one: a, b.* and \d more$/);
    expect(many.all).toBe('a\nb\nc\nd\ne');
  });

  it('says how many generated files an Uncommitted section folds', () => {
    const list = sections(page([{ kind: 'uncommitted', files: [file('a.ts'), file('yarn.lock', { generated: true })] }]), NOW);
    expect(list[0].sub).toBe('2 files · 1 generated');
  });

  it('lists files in conflict first, since nothing can be finished before them', () => {
    const list = sections(page([{ kind: 'uncommitted', files: [file('a.ts'), file('z.ts', { source: 'conflict' }), file('b.ts')] }]), NOW);
    expect(list[0].files.map((item) => item.path)).toEqual(['z.ts', 'a.ts', 'b.ts']);
  });

  it('folds a commit once every file in it is reviewed', () => {
    const list = sections(sample(), NOW);
    expect(sectionDone(list[1])).toBe(false);
    expect(sectionDone(list[2])).toBe(true);
    expect(sectionDone({ ...list[2], files: [] })).toBe(false);
  });

  it('marking a file moves to the next unread file and keeps every count in step', () => {
    const before = sample();
    const after = withState(before, 'uncommitted', bytes('src/base.ts'), 'seen');
    expect(after.toReview).toBe(2);
    expect(unreadCount(after)).toBe(after.toReview);
    const order = readingOrder(sections(after, NOW));
    expect(nextUnread(order, 'uncommitted\0src/base.ts')?.path).toBe('notes.md');
    expect(nextUnread(order, `${'c'.repeat(40)}\0src/cart.ts`)?.path).toBe('notes.md');
    expect(chipText(order, `${'c'.repeat(40)}\0src/cart.ts`)).toBe('Overview · cart.ts');
    expect(chipText(order, 'uncommitted\0src/base.ts')).toBe('base.ts · reviewed');
    expect(withState(after, 'uncommitted', bytes('src/base.ts'), 'unseen').toReview).toBe(3);
  });

  it('a file that changed since it was reviewed counts again, and marking it clears the reviewed version', () => {
    const changed = page([{ kind: 'uncommitted', files: [file('a.ts', { state: 'changedSinceSeen', reviewedBlob: 'e'.repeat(40) })] }]);
    expect(changed.toReview).toBe(1);
    const marked = withState(changed, 'uncommitted', bytes('a.ts'), 'seen');
    expect(marked.sections[0].files[0].reviewedBlob).toBeNull();
    expect(marked.toReview).toBe(0);
  });


  it('says what is left once everything is reviewed', () => {
    const allSeen = (target: ReviewPage) => ({
      ...target,
      sections: target.sections.map((section) => ({ ...section, files: section.files.map((item) => ({ ...item, state: 'seen' as const })) })),
    });
    const done = allSeen(sample());
    const order = readingOrder(sections(done, NOW));
    expect(chipText(order, undefined)).toBe('Overview');
    expect(doneMessage(done, order)).toEqual({
      title: 'All 4 files are reviewed',
      text: '2 files are still uncommitted.',
    });
    const committed = allSeen(page([commit('c'.repeat(40), 'One', [file('a.ts', { source: 'committed' })])]));
    expect(doneMessage(committed, readingOrder(sections(committed, NOW)))).toEqual({
      title: 'The file is reviewed',
      text: 'No uncommitted files. Compared with main.',
    });
    const onBase = { ...committed, base: null };
    expect(doneMessage(onBase, readingOrder(sections(onBase, NOW)))?.text).toBe('No uncommitted files.');
    expect(doneMessage(sample(), readingOrder(sections(sample(), NOW)))).toBeUndefined();
  });

  it('each file diffs against the base branch', () => {
    const current = sample();
    expect(scopeOf(current, file('a', { source: 'untracked' }))).toEqual({ kind: 'local', source: 'untracked' });
    expect(scopeOf(current, file('a', { source: 'base' }))).toEqual({ kind: 'base', before: current.before });
    expect(scopeOf(current, file('a', { source: 'committed' }))).toEqual({ kind: 'range', range: { before: current.before, after: current.head } });
    expect(scopeOf(current, file('a', { source: 'conflict' }))).toBeUndefined();
  });

  it('counts the files a newer read changed', () => {
    const current = sample();
    expect(changedFiles(current, current)).toBe(0);
    const marked = withState(current, 'uncommitted', bytes('src/base.ts'), 'seen');
    expect(changedFiles(current, marked)).toBe(1);
    const fewer = page([current.sections[0]]);
    expect(changedFiles(current, fewer)).toBe(3);
  });
});
