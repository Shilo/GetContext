// Notes on lines, handed to the agent's tool (redesign step 4). Pure rules:
// what the send button says, the prompt it copies, and where cards sit.
import type { AgentTool } from './client';
import { toolNames } from './checkouts';
import type { HandoffTool } from './review-client';
import { formatNumber, t } from 'whisper-i18n/svelte';

export type NoteSide = 'additions' | 'deletions';

/** A line of one file in the diff. Deletions count on the old file. */
export interface NoteTarget {
  path: string;
  side: NoteSide;
  line: number;
}

/** What the store keeps: the file, line, side and note, and a hash of the line. Never the code. */
export interface Note extends NoteTarget {
  id: number;
  text: string;
  /**
   * Set when the note is a finding from an AI review that the reader kept. The
   * stored value is still "claude" for every reviewer, so labels stay generic.
   */
  from?: 'claude' | null;
  /** A hash of the line's text, to find it again after edits. Older notes have none. */
  hash?: string | null;
}

/** A note where its line is now. `line` may differ from the stored one. */
export interface PlacedNote extends Note {
  /** The noted line is no longer in the file. */
  changed?: boolean;
  /** The file's name before a rename, which a removed line counts on. */
  oldPath?: string;
}

/** Whether a note was kept from an AI review, for its card, its line and the prompt. */
export const fromClaude = (note: Note): boolean => note.from === 'claude';

export const targetKey = (target: NoteTarget) => `${target.path}\0${target.side}\0${target.line}`;
export const sameTarget = (a: NoteTarget | undefined, b: NoteTarget) => Boolean(a) && targetKey(a!) === targetKey(b);
export const baseName = (path: string) => path.slice(path.lastIndexOf('/') + 1);

/**
 * What the send button can really do for the tool that made the work. The
 * notes always go to the clipboard: no prefilled-message route was seen
 * working, so none is used. `open` is set only where the app opens that tool
 * at exactly the folder, as verified on 2026-12-10
 * (docs/spikes/ai-commit/HANDOFF.md): Cursor, T3 Code and Codex. Claude stays
 * copy-only: its link opened a `.claude/worktrees` folder at the main
 * checkout, the wrong folder for a Claude worktree.
 */
export interface Route {
  /** The tool's name, or null when the folder's tool is unknown ("your agent"). */
  tool: string | null;
  open: HandoffTool | null;
}

const opensAtFolder: Partial<Record<AgentTool, HandoffTool>> = { cursor: 'cursor', t3: 't3_code', codex: 'codex' };

export function routeFor(tool: AgentTool | null | undefined): Route {
  return { tool: tool ? toolNames[tool] : null, open: tool ? opensAtFolder[tool] ?? null : null };
}

export function sendLabel(route: Route, count: number): string {
  const n = formatNumber(count);
  if (route.tool === null) return t('notes.send.copy', { count, n });
  if (route.open) return t('notes.send.copyAndOpen', { count, n, tool: route.tool });
  return t('notes.send.copyFor', { count, n, tool: route.tool });
}

export function sendHint(route: Route): string {
  return route.tool === null ? t('notes.hint.agent') : t('notes.hint.tool', { tool: route.tool });
}

/** What the app says once the notes are on the clipboard; `openError` is the tool's error, as the core sent it. */
export function sentMessage(route: Route, count: number, openError?: string): string {
  const n = formatNumber(count);
  if (openError) return t('notes.sent.error', { count, n, error: openError });
  if (route.tool === null) return t('notes.sent.agent', { count, n });
  return t('notes.sent.tool', { count, n, tool: route.tool });
}

/** The text of one line of a unified patch, on its side, or undefined when the patch does not show it. */
export function lineText(patch: string, side: NoteSide, line: number): string | undefined {
  return patchLines(patch, side).get(line);
}

/** Every line of one side that a unified patch shows, by its number. */
export function patchLines(patch: string, side: NoteSide): Map<number, string> {
  const lines = new Map<number, string>();
  let oldLine = 0;
  let newLine = 0;
  let inHunk = false;
  for (const raw of patch.split('\n')) {
    const text = raw.endsWith('\r') ? raw.slice(0, -1) : raw;
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(text);
    if (hunk) {
      oldLine = Number(hunk[1]);
      newLine = Number(hunk[2]);
      inHunk = true;
      continue;
    }
    if (!inHunk) continue;
    const sign = text[0];
    if (sign === ' ' || (sign === undefined && text === '')) {
      lines.set(side === 'additions' ? newLine : oldLine, text.slice(1));
      oldLine += 1;
      newLine += 1;
    } else if (sign === '-') {
      if (side === 'deletions') lines.set(oldLine, text.slice(1));
      oldLine += 1;
    } else if (sign === '+') {
      if (side === 'additions') lines.set(newLine, text.slice(1));
      newLine += 1;
    } else if (sign !== '\\') {
      inHunk = false;
    }
  }
  return lines;
}

/** Every line of a whole file, by its number. */
export const fileLines = (content: string): Map<number, string> =>
  new Map(content.split('\n').map((text, index) => [index + 1, text]));

/**
 * A short hash of a line, without its indentation: moving code into a block
 * keeps the note. Not for security, only to tell lines apart. A blank line
 * has none, because it would be found everywhere.
 */
export function lineHash(text: string | undefined): string | undefined {
  const code = text?.trim();
  if (!code) return undefined;
  let high = 0xdeadbeef;
  let low = 0x41c6ce57;
  for (let index = 0; index < code.length; index += 1) {
    const unit = code.charCodeAt(index);
    high = Math.imul(high ^ unit, 2654435761);
    low = Math.imul(low ^ unit, 1597334677);
  }
  high = Math.imul(high ^ (high >>> 16), 2246822507) ^ Math.imul(low ^ (low >>> 13), 3266489909);
  low = Math.imul(low ^ (low >>> 16), 2246822507) ^ Math.imul(high ^ (high >>> 13), 3266489909);
  return [high, low].map((part) => (part >>> 0).toString(16).padStart(8, '0')).join('');
}

/** Where a note's line is among `lines`: at its number, else the nearest one with the same text. */
export function findLine(note: Note, lines: ReadonlyMap<number, string>): number | undefined {
  if (!note.hash) return undefined;
  if (lineHash(lines.get(note.line)) === note.hash) return note.line;
  let nearest: number | undefined;
  for (const [line, text] of lines) {
    if ((nearest === undefined || Math.abs(line - note.line) < Math.abs(nearest - note.line)) && lineHash(text) === note.hash) nearest = line;
  }
  return nearest;
}

export interface PromptContext {
  repository: string;
  /** The branch, or the folder's label when it has none. */
  branch: string;
  folder: string;
}

/** Characters of a quoted line. A minified file has one line of thousands. */
const MAX_QUOTE = 200;

function quoted(code: string): string {
  const letters = [...code];
  return letters.length > MAX_QUOTE ? `${letters.slice(0, MAX_QUOTE).join('')}…` : code;
}

/**
 * The one prompt that is copied: a header, then one entry per note in page
 * order, each `path:line`, the quoted line of code, and the note. A note
 * whose line is gone says so instead of quoting other code.
 */
export function promptText(context: PromptContext, notes: readonly PlacedNote[], quotes: ReadonlyMap<string, string | undefined>,
  order: readonly string[] = []): string {
  const rank = (path: string) => { const index = order.indexOf(path); return index < 0 ? order.length : index; };
  const sorted = [...notes].sort((a, b) => rank(a.path) - rank(b.path) || a.path.localeCompare(b.path)
    || a.line - b.line || (a.side === b.side ? 0 : a.side === 'deletions' ? -1 : 1) || a.id - b.id);
  const entries = sorted.map((note) => {
    const code = note.changed ? undefined : quotes.get(targetKey(note))?.trim();
    const removed = note.side === 'deletions';
    return [
      `${removed && note.oldPath || note.path}:${note.line}${removed ? ' (removed line)' : ''}${note.changed ? ' (this line has changed since the note)' : ''}`,
      ...code ? [`    ${quoted(code)}`] : [],
      fromClaude(note) ? `From an AI review: ${note.text}` : note.text,
    ].join('\n');
  });
  return [`Review notes for ${context.repository}, ${context.branch}, in ${context.folder}:`, ...entries].join('\n\n');
}

/**
 * Margin cards sit beside the line they are about. When two would overlap,
 * the later one moves down. `y` is undefined when the line has no place on
 * the page yet; such a card goes after the others.
 */
export function placeCards<K>(cards: readonly { key: K; y: number | undefined; height: number }[], start = 8, gap = 8):
  { places: Map<K, { top: number; moved: boolean }>; bottom: number } {
  const places = new Map<K, { top: number; moved: boolean }>();
  let floor = start;
  const sorted = [...cards].sort((a, b) => (a.y ?? Infinity) - (b.y ?? Infinity));
  for (const card of sorted) {
    const top = Math.max(card.y === undefined ? floor : card.y - 6, floor);
    places.set(card.key, { top, moved: card.y === undefined || top > card.y + 8 });
    floor = top + card.height + gap;
  }
  return { places, bottom: floor };
}
