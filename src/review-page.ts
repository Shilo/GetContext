import type { PageFile, PageSection, PatchScope, ReviewIdentity, ReviewPage, ViewedState } from './review-client';
import { textOf } from './review-client';
import { distinctSuffix } from './checkouts';
import { formatNumber, t } from 'whisper-i18n/svelte';

export interface ReviewMenu {
  show: (anchor: HTMLButtonElement) => void;
  expanded: boolean;
  current: string;
  total: number;
  revised: number;
}

/** Lightweight session state. Never keep a diff, blob or viewer alive across checkouts. */
export interface ReadingPlace {
  revision: number;
  at?: string;
  compact?: boolean;
  folds: [string, { open: boolean; on: string }][];
}

/** One file where the page shows it. A path can appear once per page. */
export interface Entry {
  key: string;
  section: string;
  file: PageFile;
  path: string;
  name: string;
  directory: string;
}

export interface Section {
  key: string;
  title: string;
  sub: string;
  sha?: string;
  /** Files to read, in page order. */
  files: Entry[];
  /** Lockfiles and generated code: folded under one line, never counted. */
  generated: Entry[];
}

/** What the open review shows, for the list of its files in the sidebar. */
export interface PageOutline {
  groups: Pick<Section, 'key' | 'title' | 'files' | 'generated'>[];
  /** The file being read. */
  current: string | undefined;
  choose: (key: string) => void;
}

/** The folders that tell files of one name apart. A name of its own needs none. */
export function folderHints(files: readonly Entry[]): Map<string, string> {
  const named = new Map<string, Entry[]>();
  for (const file of files) named.set(file.name, [...named.get(file.name) ?? [], file]);
  const hints = new Map<string, string>();
  for (const twins of named.values()) {
    for (const file of twins.length > 1 ? twins : []) {
      const others = twins.filter((twin) => twin.directory !== file.directory).map((twin) => twin.directory);
      if (others.length) hints.set(file.key, distinctSuffix(file.directory, others, 1).replace(/\/$/, ''));
    }
  }
  return hints;
}

export const sectionKey = (section: PageSection): string =>
  section.kind === 'commit' ? section.commit.oid : section.kind;

export const fileKey = (section: string, path: string): string => `${section}\0${path}`;

/** A reviewed file is done. Generated files are never counted as files to read. */
export const toRead = (file: PageFile): boolean => !file.generated && file.state !== 'seen';

/** How many nested repositories the page names before it only counts them. */
const NAMED_REPOSITORIES = 3;

/** One line for folders with a Git of their own, whose files this page leaves out. */
export function nestedNote(page: ReviewPage): { text: string; all: string } | undefined {
  const names = (page.nestedRepositories ?? []).map((path) => textOf(path).replace(/\/$/, ''));
  if (!names.length) return undefined;
  const more = names.length - NAMED_REPOSITORIES;
  const listed = [...names.slice(0, NAMED_REPOSITORIES), ...more > 0 ? [t('review.nested.more', { count: more, n: formatNumber(more) })] : []];
  return { text: t('review.nested.text', { count: names.length, n: formatNumber(names.length), names: listed.join(', ') }), all: names.join('\n') };
}

/** A commit's line under its subject: "committed 2 h ago". */
export function committedAgo(seconds: number, now = Date.now()): string {
  const minutes = Math.max(0, Math.round((now / 1000 - seconds) / 60));
  const hours = Math.round(minutes / 60);
  const days = Math.round(minutes / (24 * 60));
  if (minutes < 3) return t('review.section.committedJustNow');
  if (minutes < 60) return t('review.section.committedMinutes', { count: minutes, n: formatNumber(minutes) });
  if (minutes < 24 * 60) return t('review.section.committedHours', { count: hours, n: formatNumber(hours) });
  if (minutes < 48 * 60) return t('review.section.committedYesterday');
  return t('review.section.committedDays', { count: days, n: formatNumber(days) });
}

function entry(section: string, file: PageFile): Entry {
  const path = textOf(file.path);
  const slash = path.lastIndexOf('/');
  return { key: fileKey(section, path), section, file, path, name: path.slice(slash + 1), directory: path.slice(0, slash + 1) };
}

/** The page top to bottom: Uncommitted, then each commit, newest first. */
export function sections(page: ReviewPage, now = Date.now()): Section[] {
  return page.sections.map((section) => {
    const key = sectionKey(section);
    const all = section.files.map((file) => entry(key, file));
    const files = all.filter((item) => !item.file.generated);
    const generated = all.filter((item) => item.file.generated);
    if (section.kind === 'uncommitted') {
      // Nothing can be finished before these are settled.
      files.sort((a, b) => Number(b.file.source === 'conflict') - Number(a.file.source === 'conflict'));
      const count = { count: all.length, n: formatNumber(all.length) };
      const sub = generated.length
        ? t('review.section.filesGenerated', { ...count, generated: formatNumber(generated.length) })
        : t('review.section.files', count);
      return { key, title: t('review.section.uncommitted'), sub, files, generated };
    }
    if (section.kind === 'earlier') {
      return { key, title: t('review.section.earlier'), sub: t('review.section.earlierSub'), files, generated };
    }
    return {
      key, title: section.commit.subject || t('review.section.noSubject'), sub: committedAgo(section.commit.authored_at, now),
      sha: section.commit.oid.slice(0, 7), files, generated,
    };
  });
}

/** Every file a person reads, in the order the page shows them. */
export const readingOrder = (list: Section[]): Entry[] => list.flatMap((section) => section.files);

/** A section folds to one line once every file in it is reviewed. */
export const sectionDone = (section: Section): boolean =>
  section.files.length > 0 && section.files.every((item) => item.file.state === 'seen');

/** The next file to read after `key`, wrapping to the top. */
export function nextUnread(order: Entry[], key: string | undefined): Entry | undefined {
  const index = order.findIndex((item) => item.key === key);
  const after = [...order.slice(index + 1), ...order.slice(0, Math.max(index, 0))];
  return after.find((item) => toRead(item.file));
}


/** The page bar's file menu: "Overview · cart.ts". */
export function chipText(order: Entry[], at: string | undefined): string {
  const todo = order.filter((item) => toRead(item.file));
  const current = order.find((item) => item.key === at) ?? todo[0] ?? order[0];
  if (!current) return '';
  if (!todo.length) return t('review.chip.overview');
  if (!toRead(current.file)) return t('review.chip.reviewed', { name: current.name });
  return t('review.chip.current', { name: current.name });
}

/** The count the Review tab, the file menu and Recent work all show. */
export const unreadCount = (page: ReviewPage): number =>
  page.sections.reduce((total, section) => total + section.files.filter(toRead).length, 0);

/** The diff each file shows: its whole change against the base. */
export function scopeOf(page: ReviewPage, file: PageFile): PatchScope | undefined {
  if (file.source === 'untracked') return { kind: 'local', source: 'untracked' };
  if (file.source === 'base') return { kind: 'base', before: page.before };
  if (file.source === 'committed' && page.head) return { kind: 'range', range: { before: page.before, after: page.head } };
  return undefined;
}

/** The page with one file's state changed in place of a fresh read. */
export function withState(page: ReviewPage, section: string, path: number[], state: ViewedState,
  identity?: ReviewIdentity | null): ReviewPage {
  const same = (file: PageFile) => file.path.length === path.length && file.path.every((byte, index) => byte === path[index]);
  const next = {
    ...page,
    sections: page.sections.map((item) => sectionKey(item) !== section ? item : {
      ...item,
      files: item.files.map((file) => same(file)
        ? { ...file, state, identity: identity ?? file.identity, reviewedBlob: state === 'seen' ? null : file.reviewedBlob }
        : file),
    } as PageSection),
  };
  return { ...next, toReview: unreadCount(next) };
}

/** How many files differ between the page on screen and a newer read. */
export function changedFiles(shown: ReviewPage, next: ReviewPage): number {
  const describe = (page: ReviewPage) => new Map(page.sections.flatMap((section) => section.files.map((file) =>
    [textOf(file.path), `${sectionKey(section)}|${file.status}|${file.source}|${file.state}|${file.identity?.after?.oid ?? ''}|${file.stamp ?? ''}`] as const)));
  const before = describe(shown);
  let changed = 0;
  for (const [path, value] of describe(next)) {
    if (before.get(path) !== value) changed += 1;
    before.delete(path);
  }
  return changed + before.size;
}

/** Whether a newer read certainly shows the same thing. A second edit to a changed file shows only in its stamp. */
export function samePage(shown: ReviewPage, next: ReviewPage): boolean {
  return shown.head === next.head && shown.base === next.base && shown.before === next.before
    && shown.truncated === next.truncated && !changedFiles(shown, next)
    && JSON.stringify(shown.nestedRepositories ?? []) === JSON.stringify(next.nestedRepositories ?? [])
    && next.sections.every((section) => section.kind !== 'uncommitted' || section.files.every((file) => file.stamp));
}

/** What the page says once every file is reviewed: what is left to do here. */
export function doneMessage(page: ReviewPage, order: Entry[]): { title: string; text: string } | undefined {
  if (!order.length || order.some((item) => toRead(item.file))) return undefined;
  const all = order.length;
  const title = all === 1 ? t('review.done.one') : all === 2 ? t('review.done.both')
    : t('review.done.all', { count: all, n: formatNumber(all) });
  const loose = page.sections.find((section) => section.kind === 'uncommitted')?.files.length ?? 0;
  if (loose) return { title, text: t('review.done.uncommitted', { count: loose, n: formatNumber(loose) }) };
  return { title, text: page.base ? t('review.done.comparedWith', { base: page.base }) : t('review.done.clean') };
}
