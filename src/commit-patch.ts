export interface PatchLine { kind: 'add' | 'remove' | 'context' | 'hunk' | 'note'; text: string }

/** Lines of one file the form shows. The page beside it has the whole diff. */
export const MAX_PATCH_LINES = 500;

const MODE = /^(old|new) mode /;
const NOTE = /^(old mode|new mode|new file mode|deleted file mode|rename from|rename to|copy from|copy to) /;

function classify(text: string): PatchLine {
  const kind = text.startsWith('@@') ? 'hunk' : text.startsWith('+') ? 'add' : text.startsWith('-') ? 'remove'
    : text.startsWith('\\') ? 'note' : 'context';
  return { kind, text };
}

/** A patch as a reader needs it: without Git's file headers, except what they alone say. */
export function patchLines(patch: string, limit = MAX_PATCH_LINES): { lines: PatchLine[]; hidden: number } {
  const all = patch.replace(/\n$/, '').split('\n');
  const first = patch.startsWith('diff --git ') ? all.findIndex((line) => line.startsWith('@@')) : 0;
  const headers = first < 0 ? all : all.slice(0, first);
  // With no lines to show, the header is the change: a rename, a mode or an empty file.
  const notes = headers.filter((line) => (first < 0 ? NOTE : MODE).test(line)).map((text): PatchLine => ({ kind: 'note', text }));
  const body = first < 0 ? [] : all.slice(first);
  return {
    lines: [...notes, ...body.slice(0, limit).map(classify)],
    hidden: Math.max(0, body.length - limit),
  };
}
