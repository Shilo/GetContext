import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Note, NoteTarget } from './notes';

/** A line to write about, with its hash when its text is known. */
export type NewNote = NoteTarget & Pick<Note, 'hash'>;

/** Notes on lines, kept in the app's store per checkout until they are sent. */
export interface NotesClient {
  list(checkoutId: string): Promise<Note[]>;
  /** `from` marks a finding kept from Claude's review. */
  add(checkoutId: string, target: NewNote, text: string, from?: 'claude'): Promise<Note>;
  remove(checkoutId: string, id: number): Promise<void>;
  /** Removes the notes that were sent. */
  clear(checkoutId: string, ids: number[]): Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_NOTES__?: NotesClient; }
}

export function createNotesClient(): NotesClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_NOTES__) return window.__GETCONTEXT_TEST_NOTES__;
  if (!isTauri()) return memoryNotes();
  return {
    list: (checkoutId) => invoke('review_notes', { checkoutId }),
    add: (checkoutId, target, text, from) => invoke('add_review_note', {
      checkoutId, path: target.path, side: target.side, line: target.line, text, from: from ?? null, hash: target.hash ?? null,
    }),
    remove: (checkoutId, id) => invoke('remove_review_note', { checkoutId, id }),
    clear: (checkoutId, ids) => invoke('clear_review_notes', { checkoutId, ids }),
  };
}

/** Outside the desktop app, notes last as long as the page. */
export function memoryNotes(): NotesClient {
  const notes = new Map<string, Note[]>();
  let next = 1;
  return {
    list: async (checkoutId) => [...notes.get(checkoutId) ?? []],
    add: async (checkoutId, target, text, from) => {
      const note = { id: next++, path: target.path, side: target.side, line: target.line, text: text.trim(), from: from ?? null, hash: target.hash ?? null };
      notes.set(checkoutId, [...notes.get(checkoutId) ?? [], note]);
      return note;
    },
    remove: async (checkoutId, id) => { notes.set(checkoutId, (notes.get(checkoutId) ?? []).filter((note) => note.id !== id)); },
    clear: async (checkoutId, ids) => { notes.set(checkoutId, (notes.get(checkoutId) ?? []).filter((note) => !ids.includes(note.id))); },
  };
}
