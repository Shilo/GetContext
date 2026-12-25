// Styles that go inside the viewer's shadow root, in its last cascade layer. The colors come from
// diff.css and the shell's custom properties, which cross into it, and so do the labels, in the
// language of the interface: DiffViewer sets the --getcontext-* strings.

/** Rows between hunks are this tall. The viewer is told, so it places what is below without measuring. */
export const GAP_HEIGHT = 28;

/** How much of a row's own color a selected one keeps, in percent. The rest is the accent. */
export const SELECTED = 88;

/** Whole files in Browse repo, and the base of every diff. */
export const fileCSS = `
[data-column-number], [data-gutter-buffer] { color: var(--line-number); }
/* Long lines wrap, four characters in from where their code starts. */
[data-overflow=wrap] [data-line] { --getcontext-hang: calc(var(--getcontext-indent, 0ch) + 4ch); padding-inline: calc(var(--getcontext-line-start, 1ch) + var(--getcontext-hang)) 24px; text-indent: calc(-1 * var(--getcontext-hang)); }
[data-overflow=wrap] [data-line]::before, [data-overflow=wrap] [data-line]::after { text-indent: 0; }
`;

const changeCSS = `
/* A very long diff does not wrap. A scrollbar only under code that needs one, not an empty strip under every file. */
[data-overflow=scroll] [data-code] { overflow-x: auto; }
[data-indicators=classic] [data-line] { --getcontext-line-start: 2ch; }
[data-background] :is([data-line], [data-no-newline]) {
  &[data-line-type=change-addition] { --diffs-computed-diff-line-bg: var(--add-bg); }
  &[data-line-type=change-deletion] { --diffs-computed-diff-line-bg: var(--remove-bg); }
}
[data-column-number], [data-gutter-buffer] {
  &[data-line-type=change-addition] { --diffs-computed-diff-line-bg: var(--add-gutter); color: var(--line-number-changed); }
  &[data-line-type=change-deletion] { --diffs-computed-diff-line-bg: var(--remove-gutter); color: var(--line-number-changed); }
}
/* Not by color alone, for anyone to whom green and red look alike: added is a solid bar and
   removed a broken one, three dashes to a line, and the signs are bold. */
[data-column-number]:is([data-line-type=change-addition], [data-line-type=change-deletion])::before { content: ""; position: absolute; inset: 0 auto 0 0; width: 4px; }
[data-column-number][data-line-type=change-addition]::before { background: color-mix(in srgb, var(--add-text) 65%, var(--add-gutter)); }
[data-column-number][data-line-type=change-deletion]::before { background: repeating-linear-gradient(var(--remove-text) 0 4px, transparent 4px 7px); }
[data-indicators=classic] [data-line]::before { font-weight: 700; }
[data-indicators=classic] [data-line][data-line-type=change-deletion]::before { content: "\u2212"; }
[data-line-type=change-deletion] span { color: var(--remove-ink); }
/* In a mark the text has one plain ink, so the mark can be strong. */
[data-line]:not([data-getcontext-rewritten]) :is([data-diff-span], [data-diff-span] span, span:has(> [data-diff-span])) { color: var(--word-ink); }
[data-line] [data-diff-span] { border-radius: 2px; }
[data-getcontext-rewritten] [data-diff-span] { background: none; }
/* What is not shown between two changes: a quiet row in the interface's font. */
[data-separator=line-info-basic] { height: ${GAP_HEIGHT}px; background: var(--editor); }
[data-separator-wrapper], [data-separator-content], [data-expand-button] { background: var(--editor); color: var(--line-number); font: 12px/${GAP_HEIGHT}px var(--ui, system-ui); }
[data-separator-content] { padding-inline: 2ch; }
[data-getcontext-section]::after { content: attr(data-getcontext-section); margin-inline-start: 2ch; font: 12px var(--code, monospace); }
[data-expand-button] { border-right: 0; }
[data-expand-button] svg { width: 12px; height: 12px; }
[data-expand-index] :is([data-separator-content], [data-expand-button]):hover { color: var(--ink); }
[data-unmodified-lines]:focus-visible { outline: 2px solid var(--viewer-focus); outline-offset: 1px; border-radius: 3px; }
/* The line the keyboard is on is being read: a lighter tint than the viewer's own, and a strong gutter. */
[data-line][data-selected-line] { --mix-selection-light: ${SELECTED}%; --mix-selection-dark: ${SELECTED}%; }
[data-column-number][data-selected-line] { color: var(--word-ink); }
`;

const noteCSS = `
[data-line][data-getcontext-note], [data-column-number][data-getcontext-note] { box-shadow: inset 0 0 0 999px var(--mark); }
[data-line][data-getcontext-note="picked"], [data-column-number][data-getcontext-note="picked"] { box-shadow: inset 0 0 0 999px var(--pick); }
[data-line][data-getcontext-note="lit"], [data-column-number][data-getcontext-note="lit"] { box-shadow: inset 0 0 0 999px var(--pick); }
[data-line] { position: relative; cursor: pointer; }
/* Over the end of the line's last row, which is mostly empty, so pointing at a line never moves the code. */
[data-line]::after { position: absolute; bottom: 1px; right: 8px; padding: 0 9px; border-radius: 9px; font: 12px/18px var(--ui, system-ui); color: var(--ink); }
[data-line]:hover:not([data-getcontext-note])::after { content: var(--getcontext-add-note); background: var(--floating); box-shadow: inset 0 0 0 1px var(--rule); }
/* A label that stays gets room of its own. */
[data-line]:is([data-getcontext-note="note"], [data-getcontext-note="lit"], [data-getcontext-note="kept"], [data-getcontext-note="flag"]) { padding-inline-end: 14ch; }
[data-line][data-getcontext-note="note"]::after, [data-line][data-getcontext-note="lit"]::after { content: var(--getcontext-your-note); background: var(--note); box-shadow: inset 0 0 0 1px var(--note-rule); }
[data-line][data-getcontext-note="kept"]::after { content: var(--getcontext-kept-note); background: var(--note); box-shadow: inset 0 0 0 1px var(--note-rule); }
[data-line][data-getcontext-note="flag"], [data-column-number][data-getcontext-note="flag"] { box-shadow: inset 0 0 0 999px var(--flag); }
[data-line][data-getcontext-note="flag"]::after { content: "✦ " var(--getcontext-ai-finding); background: var(--ground); box-shadow: inset 0 0 0 1px var(--rule); }
[data-column-number][data-getcontext-note] { color: var(--word-ink); }
/* One tint at a time: two on one row hide its code. */
:is([data-line], [data-column-number])[data-selected-line][data-getcontext-note] { box-shadow: none; }
`;

export interface DiffStyle {
  /** 'new' and 'deleted' files say so once, in the gutter: a tint on every row would mark nothing. */
  whole: 'new' | 'deleted' | undefined;
  notes: boolean;
  /** The last change ends at the end of the file, so nothing more can be shown below it. */
  endsFile: boolean;
}

export const diffCSS = ({ whole, notes, endsFile }: DiffStyle) => [
  fileCSS,
  changeCSS,
  whole ? `
[data-column-number] { background: var(${whole === 'new' ? '--add-gutter' : '--remove-gutter'}); color: var(--line-number-changed); }
` : '',
  // The viewer keeps room for the row, so it goes blank and not away.
  endsFile ? '[data-separator-last] { visibility: hidden; }' : '',
  notes ? noteCSS : '',
].join('');
