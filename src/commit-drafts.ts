import { SvelteMap } from 'svelte/reactivity';
import type { CommitMemory, CommitStep, HookRefusal } from './commit-client';

/** A message the writer drafted, and the selection it describes. */
export interface DraftedText { title: string; body: string; tool: string; about: string }

/** What a folder's commit form holds. It outlives the form, a tab switch and another folder. */
export interface CommitWork {
  subject: string;
  body: string;
  drafted?: DraftedText;
  /** Text the app filled in, from a squash merge. */
  suggested?: string;
  /** A new message for the last commit that was typed and not saved. */
  rewrite?: { oid: string; text: string };
  /** A commit is running. The step appears once it takes noticeably long. */
  running?: { step?: CommitStep; stopping?: boolean };
  /** Why the last attempt failed, until the form shows it. */
  failure?: string;
  /** The last attempt when a hook refused it, for the text an agent can fix it with. */
  refused?: HookRefusal & { files: string[]; branch: string | null };
  /** A commit that finished while its folder was not on screen. */
  finished?: CommitMemory;
}

const EMPTY: CommitWork = { subject: '', body: '' };
const works = new SvelteMap<string, CommitWork>();

export function commitWork(checkoutId: string): CommitWork {
  return works.get(checkoutId) ?? EMPTY;
}

export function updateWork(checkoutId: string, change: Partial<CommitWork>): void {
  works.set(checkoutId, { ...commitWork(checkoutId), ...change });
}

export function clearText(checkoutId: string): void {
  updateWork(checkoutId, { subject: '', body: '', drafted: undefined, suggested: undefined });
}

export function hasText(work: CommitWork): boolean {
  return Boolean(work.subject.trim() || work.body.trim());
}

/** Whether the user wrote some of the text, so losing it would lose work. */
function isTyped(work: CommitWork): boolean {
  const { subject, body, drafted, suggested } = work;
  return hasText(work) && !(drafted && subject === drafted.title && body === drafted.body) && messageOf(work) !== suggested;
}

/** Checkouts whose commit form holds text the user wrote. */
export function typedCheckouts(): string[] {
  return [...works].filter(([, work]) => isTyped(work)).map(([id]) => id);
}

/** The message as Git stores it. */
export function messageOf({ subject, body }: Pick<CommitWork, 'subject' | 'body'>): string {
  return body.trim() ? `${subject.trim()}\n\n${body}` : subject.trim();
}

function split(message: string): { subject: string; body: string } {
  const [subject, ...rest] = message.replace(/\r\n/g, '\n').trim().split('\n');
  return { subject: subject.trim(), body: rest.join('\n').replace(/^\n+/, '') };
}

/** Puts a message into the form, unless something is already written there. */
export function offerMessage(checkoutId: string, message: string, drafted?: Omit<DraftedText, 'title' | 'body'>): void {
  if (hasText(commitWork(checkoutId))) return;
  const text = split(message);
  updateWork(checkoutId, { ...text, drafted: drafted && { title: text.subject, body: text.body, ...drafted } });
}

/** Offers Git's own message for a squash merge. */
export function suggestMessage(checkoutId: string, message: string): void {
  if (hasText(commitWork(checkoutId))) return;
  offerMessage(checkoutId, message);
  updateWork(checkoutId, { suggested: messageOf(commitWork(checkoutId)) });
}

/** Drops text the app filled in that nobody edited, so it never describes a later commit. */
export function dropSuggestion(checkoutId: string): void {
  const work = commitWork(checkoutId);
  if (work.suggested !== undefined && messageOf(work) === work.suggested) clearText(checkoutId);
}

/**
 * Drops an unedited draft when it describes another selection.
 * Returns true when it was edited, so the user should check it.
 */
export function dropDraft(checkoutId: string, about: string): boolean {
  const { subject, body, drafted } = commitWork(checkoutId);
  if (!drafted || drafted.about === about) return false;
  if (subject === drafted.title && body === drafted.body) {
    clearText(checkoutId);
    return false;
  }
  updateWork(checkoutId, { drafted: undefined });
  return Boolean(subject || body);
}

/** Most hooks finish at once: their name would only flash. */
export const STEP_DELAY_MS = 400;

/** Runs one commit and keeps its progress with the folder. */
export async function runCommit<T>(checkoutId: string, act: (onStep: (step: CommitStep) => void) => Promise<T>): Promise<T> {
  let step: CommitStep | undefined;
  let visible = false;
  const show = () => {
    const { running } = commitWork(checkoutId);
    if (visible && running) updateWork(checkoutId, { running: { ...running, step } });
  };
  updateWork(checkoutId, { running: {}, failure: undefined, refused: undefined });
  const timer = setTimeout(() => { visible = true; show(); }, STEP_DELAY_MS);
  try {
    return await act((next) => { step = next; show(); });
  } finally {
    clearTimeout(timer);
    updateWork(checkoutId, { running: undefined });
  }
}
