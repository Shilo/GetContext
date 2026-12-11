// AI review and "Walk me through it" (redesign step 5). Pure rules: what is
// sent to the user's agent CLI, which findings show, how a kept finding
// becomes a note, and the order the page reads in while Claude guides it.
import type { Note, NoteSide } from './notes';
import { plural } from './review-page';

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
  findings?: Finding[];
  /** The page the findings were made on, by file: a later read hides a finding on a file that changed. */
  readOn?: Record<string, string>;
  dismissed?: string[];
  /** Claude's reading order while the page follows it. */
  walk?: Step[];
  /** What Claude is doing now, if anything. */
  busy?: Ask;
}

/** The same cap as a commit message's input (igc_core::ai_commit::MAX_DIFF_BYTES). */
export const MAX_INPUT_BYTES = 64 * 1024;

export interface FileForReview {
  path: string;
  /** "new file", "deleted", "renamed from …", or nothing. */
  note?: string;
  patch: string;
}

/**
 * The text on the CLI's stdin: the list of unread files, then as many whole
 * patches as fit under the cap. A file whose patch does not fit is still
 * listed, so Claude can read it in the folder.
 */
export function reviewInput(files: readonly FileForReview[], cap = MAX_INPUT_BYTES):
  { input: string; paths: string[]; left: string[] } {
  const encoder = new TextEncoder();
  const head = [`Files to review (${files.length}):`, ...files.map((file) => `- ${file.path}${file.note ? ` (${file.note})` : ''}`)].join('\n');
  const tail = (left: string[]) => left.length
    ? `\n\nNot included for size; read these in the folder if you need them:\n${left.map((path) => `- ${path}`).join('\n')}\n` : '\n';
  const size = (text: string) => encoder.encode(text).length;
  let body = '';
  const left: string[] = [];
  for (const file of files) {
    const patch = file.patch.endsWith('\n') ? file.patch : `${file.patch}\n`;
    const room = cap - size(head) - size(body) - size(tail([...left, ...files.slice(files.indexOf(file) + 1).map((rest) => rest.path)])) - 2;
    if (!left.length && size(patch) <= room) body += `\n${patch}`;
    else left.push(file.path);
  }
  const input = `${head}\n${body}${tail(left)}`;
  return { input, paths: files.map((file) => file.path), left };
}

const findingKey = (finding: Finding) => `${finding.path}\0${finding.line}\0${finding.text}`;

/** The side a finding's line counts on: removed files only have old lines. */
export const findingSide = (deleted: boolean): NoteSide => deleted ? 'deletions' : 'additions';

/**
 * The findings still to decide on: not dismissed, not already kept as a
 * note, and on a file that is on the page in the version Claude read.
 */
export function openFindings(state: AiState | undefined, notes: readonly Note[], onPage: ReadonlyMap<string, string>): Finding[] {
  if (!state?.findings) return [];
  const dismissed = new Set(state.dismissed ?? []);
  const kept = new Set(notes.filter((note) => note.from === 'claude').map((note) => `${note.path}\0${note.line}\0${note.text}`));
  return state.findings.filter((finding) => {
    const key = findingKey(finding);
    const version = onPage.get(finding.path);
    return !dismissed.has(key) && !kept.has(key) && version !== undefined && (state.readOn?.[finding.path] ?? version) === version;
  });
}

export function dismiss(state: AiState, finding: Finding): AiState {
  return { ...state, dismissed: [...state.dismissed ?? [], findingKey(finding)] };
}

/** A finding's line, as a note target. */
export const findingTarget = (finding: Finding, deleted = false) => ({ path: finding.path, side: findingSide(deleted), line: finding.line });

/** The page bar's button once Claude has answered. */
export function flaggedLabel(open: number, total: number): string {
  if (open) return `Claude flagged ${open}`;
  return total ? 'Claude flagged nothing else' : 'Claude flagged nothing';
}

export function reviewedMessage(files: number, found: number, left: number): string {
  const read = `Claude read ${plural(files, 'file')}`;
  const skipped = left ? ` (${plural(left, 'file')} too large to send, listed for it to read in the folder)` : '';
  return found
    ? `${read}${skipped} and flagged ${plural(found, 'line')}. They are in the margin beside the code: add each to your notes or dismiss it.`
    : `${read}${skipped} and flagged nothing. That is a suggestion, not a check: read the changes as usual.`;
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

