// Characters that turn the reading direction around can make code read
// differently from how it runs ("Trojan Source"). They are legitimate in
// text, so the review only says where they are.
import { patchLines } from './notes';

const TURNS = /[\u202a-\u202e\u2066-\u2069]/;

export const turnsDirection = (text: string): boolean => TURNS.test(text);

/** The new version's lines with such a character, among those the patch shows. */
export function turnedLines(patch: string): number[] {
  if (!turnsDirection(patch)) return [];
  return [...patchLines(patch, 'additions')].flatMap(([line, text]) => turnsDirection(text) ? [line] : []);
}
