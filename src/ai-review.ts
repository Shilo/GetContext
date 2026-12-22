// AI review and "Walk me through it" (redesign step 5). Pure rules: what is
// sent to the user's agent CLI, which findings show, how a kept finding
// becomes a note, and the order the page reads in while Claude guides it.
import { formatNumber, t } from 'whisper-i18n/svelte';
import type { Note, NoteSide } from './notes';

/** A line Claude flagged. `line` counts on the new version of the file. */
export interface Finding {
  path: string;
  line: number;
  text: string;
}

/** One file in Claude's reading order, with its sentence. */
export interface Step {
  path: string;
  why: string;
}

export type Outcome =
  | { kind: 'findings'; findings: Finding[] }
  | { kind: 'readingOrder'; order: Step[] };

/** Claude's answer, or why there is none. Nothing changed either way. */
export interface Help {
  outcome: Outcome | null;
  fallback: string | null;
}

export type Ask = 'review' | 'walk';

/** What the app keeps on screen per checkout: never written anywhere. */
export interface AiState {
  /** Findings from the last review, until dismissed or kept. */
  reviewer?: string;
  findings?: Finding[];
  /** The page the findings were made on, by file: a later read hides a finding on a file that changed. */
  readOn?: Record<string, FileVersion>;
  dismissed?: string[];
  /** Claude's reading order while the page follows it. */
  walk?: Step[];
  /** What Claude is doing now, if anything. */
  busy?: Ask;
  request?: number;
}

/** The same cap as a commit message's input (getcontext_core::ai::MAX_DIFF_BYTES). */
export const MAX_INPUT_BYTES = 64 * 1024;

export interface FileForReview {
  path: string;
  /** "new file", "deleted", "renamed from …", or nothing. */
  note?: string;
  /** Null when the contents are withheld: the file usually holds secrets. */
  patch: () => Promise<string | null>;
}

const WITHHELD = 'Contents withheld, because this file usually holds secrets. Do not read it: ';

/**
 * The text on the CLI's stdin: the list of unread files, then as many whole
 * patches as fit under the cap. A file whose patch does not fit is still
 * listed, so Claude can read it in the folder.
 */
export async function reviewInput(files: readonly FileForReview[], cap = MAX_INPUT_BYTES, stopped = () => false) {
  const encoder = new TextEncoder();
  const size = (text: string) => encoder.encode(text).length;
  const paths = files.map(file => file.path);
  const head = [`Files to review (${files.length}):`, ...files.map(file => `- ${file.path}${file.note ? ` (${file.note})` : ''}`)].join('\n') + '\n';
  const omitted = '\n\nNot included for size; read these in the folder if you need them:\n';
  const names = paths.map(path => `- ${path}\n`);
  let remaining = size(names.join(''));
  let room = cap - size(head);
  if (room < 1) throw new Error(t('ai.tooManyFiles'));

  // Keep Git work proportional to the prompt, even for thousands of files.
  // Preserve reading order and never split a patch or a UTF-8 character.
  let body = '';
  let next = 0;
  while (next < files.length && !stopped()) {
    const batch = await Promise.all(files.slice(next, next + 4).map(async (file) => await file.patch() ?? `${WITHHELD}${file.path}\n`));
    for (const text of batch) {
      const patch = '\n' + text + (text.endsWith('\n') ? '' : '\n');
      const length = size(patch);
      const rest = remaining - size(names[next]);
      if (length + (rest ? size(omitted) + rest : 1) > room) {
        const tail = omitted + names.slice(next).join('');
        // A long manifest already names every path once in the header.
        const summary = '\nPatches omitted for size. Read the listed files in the folder.\n';
        if (size(tail) > room && size(summary) > room) throw new Error(t('ai.tooManyFiles'));
        return { input: head + body + (size(tail) > room ? summary : tail), paths, left: paths.slice(next) };
      }
      remaining = rest;
      room -= length;
      body += patch;
      next++;
    }
  }
  return { input: head + body + '\n', paths, left: paths.slice(next) };
}

const findingKey = (finding: Finding) => `${finding.path}\0${finding.line}\0${finding.text}`;

/** The side a finding's line counts on: removed files only have old lines. */
export const findingSide = (deleted: boolean): NoteSide => deleted ? 'deletions' : 'additions';

/** A file's version on the page. An uncommitted file has no blob until it is marked. */
export interface FileVersion { source: string; status: string; blob: string | null }

/** Marking an uncommitted file only gives its version a name. That is not a change. */
function sameVersion(read: FileVersion, now: FileVersion): boolean {
  return read.source === now.source && read.status === now.status
    && (read.blob === null || now.blob === null || read.blob === now.blob);
}

/**
 * The findings still to decide on: not dismissed, not already kept as a
 * note, and on a file that is on the page in the version Claude read.
 */
export function openFindings(state: AiState | undefined, notes: readonly Note[], onPage: ReadonlyMap<string, FileVersion>): Finding[] {
  if (!state?.findings) return [];
  const dismissed = new Set(state.dismissed ?? []);
  const kept = new Set(notes.filter((note) => note.from === 'claude').map((note) => `${note.path}\0${note.line}\0${note.text}`));
  return state.findings.filter((finding) => {
    const key = findingKey(finding);
    const version = onPage.get(finding.path);
    return !dismissed.has(key) && !kept.has(key) && version !== undefined && sameVersion(state.readOn?.[finding.path] ?? version, version);
  });
}

export function dismiss(state: AiState, finding: Finding): AiState {
  return { ...state, dismissed: [...state.dismissed ?? [], findingKey(finding)] };
}

/** A finding's line, as a note target. */
export const findingTarget = (finding: Finding, deleted = false) => ({ path: finding.path, side: findingSide(deleted), line: finding.line });

/** The page bar's button once Claude has answered. */
export function flaggedLabel(open: number, total: number, who = 'Claude'): string {
  if (open) return t('ai.flagged', { count: open, n: formatNumber(open), who });
  return total ? t('ai.flaggedNothingElse', { who }) : t('ai.flaggedNothing', { who });
}

/**
 * The page in Claude's order: every file Claude named that is still on the
 * page, with its sentence, then every other file to read, without one. No
 * file is left out, so the guide cannot hide code.
 */
export function walkOrder<T extends { path: string }>(entries: readonly T[], steps: readonly Step[]):
  { guided: { entry: T; why: string; index: number }[]; rest: T[] } {
  const byPath = new Map(entries.map((entry) => [entry.path, entry]));
  const guided: { entry: T; why: string; index: number }[] = [];
  const named = new Set<string>();
  for (const step of steps) {
    const entry = byPath.get(step.path);
    if (!entry || named.has(step.path)) continue;
    named.add(step.path);
    guided.push({ entry, why: step.why, index: guided.length + 1 });
  }
  return { guided, rest: entries.filter((entry) => !named.has(entry.path)) };
}

