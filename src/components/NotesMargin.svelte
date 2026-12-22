<script lang="ts">
  // The margin beside the Review (layout A): notes on lines, each card beside
  // its line, and one button under them that hands them to the agent's tool.
  import { Sparkles, Trash2 } from '../icons';
  import { tick } from 'svelte';
  import { useActions } from '../actions.svelte';
  import { baseName, fromClaude, placeCards, sendHint, sendLabel, targetKey } from '../notes';
  import type { Note, NoteTarget, PlacedNote, Route } from '../notes';
  import type { Finding } from '../ai-review';
  import { formatNumber, t } from 'whisper-i18n/svelte';

  let { notes, findings = [], compose, replaces, draft, stale, onDraft, route, layout, anchor, sending, onAdd, onCancel, onLeave, onEdit, onRemove, onSend, prompt, onLit,
    onKeep, onDismiss, reviewer = "Claude" }: {
    notes: readonly PlacedNote[];
    /** The reviewer's findings still to decide on, each with the line it sits on. */
    findings?: readonly { finding: Finding; target: NoteTarget }[];
    /** The line a note is being written for. */
    compose: NoteTarget | undefined;
    /** The saved note being changed; its card gives way to the field. */
    replaces?: { id: number; text: string };
    draft: string;
    stale: boolean;
    onDraft: (value: string) => void;
    route: Route;
    /** Changes whenever the page's layout may have moved a line. */
    layout: number;
    /** Where a line is on screen now, in client pixels. */
    anchor: (target: NoteTarget) => number | undefined;
    sending: boolean;
    onAdd: (text: string) => Promise<boolean>;
    onCancel: () => void;
    /** Escape: back to the page. What was typed stays. */
    onLeave: () => void;
    onEdit: (note: Note) => void;
    onRemove: (note: Note) => void;
    onSend: (preview?: { text: string; notes: readonly Note[] }) => Promise<void>;
    /** The exact text that will be copied. */
    prompt: (sent: readonly Note[]) => Promise<string>;
    onLit: (target: NoteTarget | undefined) => void;
    /** Keeps a finding as an ordinary note, which the button below sends. */
    onKeep?: (finding: Finding) => void;
    onDismiss?: (finding: Finding) => void;
    /** The reviewer's short name for live findings: "Claude", "OpenCode". */
    reviewer?: string;
  } = $props();

  let box: HTMLElement;
  let dialog: HTMLDialogElement;
  let field: HTMLTextAreaElement | undefined = $state();
  let saving = $state(false);
  let empty = $state(false);
  let preview = $state.raw<{ text: string; notes: readonly Note[] }>();
  let places = $state.raw(new Map<string, { top: number; moved: boolean }>());
  let bottom = $state(0);
  let frame = 0;

  const unsaved = $derived(Boolean(compose && draft.trim() && draft !== replaces?.text));
  const label = $derived(sendLabel(route, notes.length));
  const composeKey = $derived(compose ? `${targetKey(compose)}\0${replaces?.id ?? ''}` : undefined);
  const lineLabel = (target: NoteTarget) => `${baseName(target.path)}:${target.line}`;
  /** The line as a card's heading shows it, marked when it is a removed line. */
  const shownLine = (target: NoteTarget) => target.side === 'deletions'
    ? t('notes.lineRemoved', { line: lineLabel(target) }) : lineLabel(target);
  const title = $derived(route.tool === null ? t('notes.titleAgent') : t('notes.title', { tool: route.tool }));
  const counts = $derived([
    notes.length ? t('notes.count', { count: notes.length, n: formatNumber(notes.length) }) : '',
    findings.length ? t('notes.flagged', { count: findings.length, n: formatNumber(findings.length), reviewer }) : '',
  ].filter(Boolean).join(' · '));

  // A new line to write about starts an empty note, with the cursor in it.
  $effect(() => {
    if (!composeKey) return;
    empty = false;
    // Returning to a draft should not pull focus away from the switcher.
    void tick().then(() => {
      if (field && !field.value) focusField();
    });
  });

  /** Puts the cursor in the note being written. */
  export function focusField() {
    const margin = field?.closest('.margin');
    field?.focus({ preventScroll: Boolean(margin && getComputedStyle(margin).position !== 'sticky') });
  }

  // Cards sit beside their lines, and move when the lines do.
  $effect(() => {
    void notes;
    void findings;
    void composeKey;
    void layout;
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(place);
    return () => cancelAnimationFrame(frame);
  });

  function place() {
    if (!box) return;
    const top = box.getBoundingClientRect().top;
    const cards = [...box.querySelectorAll<HTMLElement>('[data-card]')].map((element) => {
      const card = element.dataset.card ?? '';
      const target = card === 'compose' ? compose
        : card.startsWith('f') ? findings[Number(card.slice(1))]?.target
        : notes.find((note) => String(note.id) === card);
      const y = target ? anchor(target) : undefined;
      return { key: element.dataset.card ?? '', y: y === undefined ? undefined : y - top, height: element.offsetHeight };
    });
    const placed = placeCards(cards);
    places = placed.places;
    bottom = placed.bottom;
  }

  const style = (key: string) => {
    const at = places.get(key);
    return at ? `top: ${at.top}px` : 'opacity: 0';
  };

  async function add() {
    if (!draft.trim()) {
      empty = true;
      field?.focus();
      return;
    }
    if (saving) return;
    if (replaces && !unsaved) {
      onCancel();
      return;
    }
    saving = true;
    try { await onAdd(draft); } finally { saving = false; }
  }

  function keys(event: KeyboardEvent) {
    if (event.isComposing || saving) return;
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void add();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if (unsaved) onLeave();
      else onCancel();
    }
  }

  async function showPrompt() {
    const snapshot = [...notes];
    const text = await prompt(snapshot);
    if (!dialog?.isConnected) return;
    preview = { text, notes: snapshot };
    dialog.showModal();
    dialog.querySelector<HTMLButtonElement>('.primary')?.focus();
  }

  useActions(() => [{ id: 'review.copyNotes', label, keywords: 'prompt feedback agent', enabled: notes.length > 0 && !sending && !saving, run: () => onSend() }]);

  async function sendFromPrompt() {
    dialog.close();
    await onSend(preview);
    preview = undefined;
  }
</script>

<aside class="margin" aria-label={title}>
  <div class="margin-head">
    <h2>{title}</h2>
    {#if notes.length || findings.length}
      <span class="count">{counts}</span>
    {/if}
  </div>
  <div class="notes" bind:this={box} style={`min-height: ${bottom}px`}>
    {#each notes.filter((note) => note.id !== replaces?.id) as note (note.id)}
      {@const at = places.get(String(note.id))}
      <div class={['note', { moved: at?.moved }]} data-card={note.id} style={style(String(note.id))} role="group"
        aria-label={fromClaude(note) ? t('notes.card.fromAi', { line: lineLabel(note) }) : t('notes.card.yours', { line: lineLabel(note) })}
        onpointerenter={() => onLit(note)} onpointerleave={() => onLit(undefined)}>
        <div class="note-heading">
          <h3>{#if fromClaude(note)}<Sparkles aria-hidden="true" />{t('notes.fromAi')}{/if} <span title={note.path}>{shownLine(note)}</span></h3>
          <button class="button remove-note" title={t('notes.remove')} aria-label={t('notes.removeOn', { line: lineLabel(note) })} onclick={() => onRemove(note)}><Trash2 aria-hidden="true" /></button>
        </div>
        <button class="note-text" title={t('notes.edit')} aria-label={t('notes.editLabel', { text: note.text })} onclick={() => onEdit(note)}>{note.text}</button>
        {#if note.changed}<p class="line-changed">{t('notes.lineChanged')}</p>{/if}
      </div>
    {/each}
    {#each findings as { finding, target }, index (`${finding.path}\0${finding.line}\0${finding.text}`)}
      {@const at = places.get(`f${index}`)}
      <div class={['note', 'ai', { moved: at?.moved }]} data-card={`f${index}`} style={style(`f${index}`)} role="group"
        aria-label={t('notes.finding.label', { reviewer, line: lineLabel(target) })}
        onpointerenter={() => onLit(target)} onpointerleave={() => onLit(undefined)}>
        <h3><Sparkles aria-hidden="true" />{reviewer} <span title={finding.path}>{lineLabel(target)}</span></h3>
        <p>{finding.text}</p>
        <div class="row">
          <button class="button small" aria-label={t('notes.finding.keepLabel', { reviewer, line: lineLabel(target) })} onclick={() => onKeep?.(finding)}>{t('notes.finding.keep')}</button>
          <button class="button small plain" aria-label={t('notes.finding.dismissLabel', { reviewer, line: lineLabel(target) })} onclick={() => onDismiss?.(finding)}>{t('notes.finding.dismiss')}</button>
        </div>
      </div>
    {/each}
    {#if compose}
      {@const at = places.get('compose')}
      <div class={['note', 'compose', { moved: at?.moved }]} data-card="compose" style={style('compose')}>
        <h3><span title={compose.path}>{shownLine(compose)}</span></h3>
        {#if stale}<p class="warning-text">{t('notes.stale')}</p>{/if}
        <textarea bind:this={field} value={draft} readonly={saving} rows="3" placeholder={t('notes.placeholder')}
          aria-label={route.tool === null ? t('notes.composeAgent', { line: lineLabel(compose) }) : t('notes.compose', { tool: route.tool, line: lineLabel(compose) })} aria-invalid={empty || undefined} onkeydown={keys}
          oninput={(event) => { empty = false; onDraft(event.currentTarget.value); }}></textarea>
        {#if empty}<p class="warning-text" role="status">{t('notes.empty')}</p>{/if}
        <div class="row">
          <button class="button small strong" disabled={saving} onclick={add}>{replaces ? t('notes.save') : t('notes.add')} <kbd aria-hidden="true">Enter</kbd></button>
          <button class="button small plain" disabled={saving} onclick={onCancel}>{t('notes.cancel')}</button>
        </div>
      </div>
    {/if}
  </div>
  {#if notes.length}
    <div class="send">
      <button class="button wide send-notes" disabled={sending || saving} aria-describedby={unsaved ? 'draft-excluded' : undefined} onclick={() => onSend()}>
        {label}
      </button>
      {#if unsaved}<p id="draft-excluded" role="status">{t('notes.draftExcluded')}</p>{/if}
      <p>{sendHint(route)} <button class="link" disabled={saving || sending} onclick={showPrompt}>{t('notes.preview')}</button></p>
    </div>
  {/if}
</aside>

<dialog bind:this={dialog} class="popover step-dialog prompt-dialog" aria-labelledby="prompt-heading"
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}>
  <div class="step-form">
    <h2 id="prompt-heading">{route.tool === null ? t('notes.promptTitleAgent') : t('notes.promptTitle', { tool: route.tool })}</h2>
    <p>{t('notes.promptText')}</p>
    <pre class="prompt" tabindex="-1">{preview?.text}</pre>
    <footer>
      <button class="button" onclick={() => dialog.close()}>{t('notes.close')}</button>
      <button class="button primary" disabled={sending} onclick={sendFromPrompt}>{sendLabel(route, preview?.notes.length ?? 0)}</button>
    </footer>
  </div>
</dialog>
