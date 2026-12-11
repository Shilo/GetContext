// Notes on lines, handed to the agent's tool (redesign step 4). Pure rules:
// what the send button says, the prompt it copies, and where cards sit.
import type { AgentTool } from './client';
import { toolNames } from './checkouts';
import type { HandoffTool } from './review-client';
import { plural } from './review-page';

export type NoteSide = 'additions' | 'deletions';

/** A line of one file in the diff. Deletions count on the old file. */
export interface NoteTarget {
  path: string;
  side: NoteSide;
  line: number;
}

/** What the store keeps: the file, line, side and note. Never the code. */
export interface Note extends NoteTarget {
  id: number;
  text: string;
  /** Set when the note is a finding from Claude's review that the reader kept. */
  from?: 'claude' | null;
}

/** Whether a note was kept from Claude's review, for its card, its line and the prompt. */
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
  /** The tool's name, or "your agent" when the folder's tool is unknown. */
  tool: string;
  open: HandoffTool | null;
}

const opensAtFolder: Partial<Record<AgentTool, HandoffTool>> = { cursor: 'cursor', t3: 't3_code', codex: 'codex' };

export function routeFor(tool: AgentTool | null | undefined): Route {
  return { tool: tool ? toolNames[tool] : 'your agent', open: tool ? opensAtFolder[tool] ?? null : null };
}

const notesWord = (count: number) => plural(count, 'note');
const possessive = (tool: string) => `${tool}’s`;

export function sendLabel(route: Route, count: number): string {
  if (route.open) return `Copy ${notesWord(count)}, open ${route.tool}`;
  return route.tool === 'your agent' ? `Copy ${notesWord(count)}` : `Copy ${notesWord(count)} for ${route.tool}`;
}

export function sendHint(route: Route, count: number): string {
  const them = count === 1 ? 'the note' : 'the notes';
  if (route.open) return `Copies ${them} with file and line, then opens ${route.tool} in this folder. Paste into its chat.`;
  return `Copies ${them} with file and line. Paste into ${possessive(route.tool)} chat for this folder.`;
}

export function sentMessage(route: Route, count: number, folder: string, openError?: string): string {
  const copied = `${notesWord(count)} copied with file and line.`;
  if (route.open && !openError) return `${copied} ${route.tool} is opening in ${folder}: paste into its chat with Ctrl V.`;
  if (route.open) return `${copied} ${route.tool} didn’t open (${openError}). Paste into its chat for ${folder} with Ctrl V.`;
  return `${copied} Paste into ${possessive(route.tool)} chat for ${folder} with Ctrl V.`;
}

/** The text of one line of a unified patch, on its side, or undefined when the patch does not show it. */
export function lineText(patch: string, side: NoteSide, line: number): string | undefined {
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
      if ((side === 'additions' ? newLine : oldLine) === line) return text.slice(1);
      oldLine += 1;
      newLine += 1;
    } else if (sign === '-') {
      if (side === 'deletions' && oldLine === line) return text.slice(1);
      oldLine += 1;
    } else if (sign === '+') {
      if (side === 'additions' && newLine === line) return text.slice(1);
      newLine += 1;
    } else if (sign !== '\\') {
      inHunk = false;
    }
  }
  return undefined;
}

export interface PromptContext {
  repository: string;
  /** The branch, or the folder's label when it has none. */
  branch: string;
  folder: string;
}

/**
 * The one prompt that is copied: a header, then one entry per note in page
 * order, each `path:line`, the quoted line of code, and the note.
 */
export function promptText(context: PromptContext, notes: readonly Note[], quotes: ReadonlyMap<string, string | undefined>,
  order: readonly string[] = []): string {
  const rank = (path: string) => { const index = order.indexOf(path); return index < 0 ? order.length : index; };
  const sorted = [...notes].sort((a, b) => rank(a.path) - rank(b.path) || a.path.localeCompare(b.path)
    || a.line - b.line || (a.side === b.side ? 0 : a.side === 'deletions' ? -1 : 1) || a.id - b.id);
  const entries = sorted.map((note) => {
    const code = quotes.get(targetKey(note))?.trim();
    return [
      `${note.path}:${note.line}${note.side === 'deletions' ? ' (removed line)' : ''}`,
      ...code ? [`    ${code}`] : [],
      fromClaude(note) ? `From Claude’s review: ${note.text}` : note.text,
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
