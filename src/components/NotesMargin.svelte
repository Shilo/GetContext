<script lang="ts">
  // The margin beside the Review (layout A): notes on lines, each card beside
  // its line, and one button under them that hands them to the agent's tool.
  import { tick } from 'svelte';
  import { baseName, placeCards, sendHint, sendLabel, targetKey } from '../notes';
  import type { Note, NoteTarget, Route } from '../notes';
  import { plural } from '../review-page';

  let { notes, compose, route, letter, layout, anchor, sending, onAdd, onCancel, onRemove, onSend, prompt, onLit }: {
    notes: readonly Note[];
    /** The line a note is being written for. */
    compose: NoteTarget | undefined;
    route: Route;
    /** The tool's letter, as the header shows it. */
    letter: string;
    /** Changes whenever the page's layout may have moved a line. */
    layout: number;
    /** Where a line is on screen now, in client pixels. */
    anchor: (target: NoteTarget) => number | undefined;
    sending: boolean;
    onAdd: (text: string) => Promise<boolean>;
    onCancel: () => void;
    onRemove: (note: Note) => void;
    onSend: () => Promise<void>;
    /** The exact text that will be copied. */
    prompt: () => Promise<string>;
    onLit: (target: NoteTarget | undefined) => void;
  } = $props();

  let box: HTMLElement;
  let dialog: HTMLDialogElement;
  let field: HTMLTextAreaElement | undefined = $state();
  let draft = $state('');
  let empty = $state(false);
  let preview = $state<string>();
  let places = $state.raw(new Map<string, { top: number; moved: boolean }>());
  let bottom = $state(0);
  let frame = 0;

  const label = $derived(sendLabel(route, notes.length));
  const composeKey = $derived(compose ? targetKey(compose) : undefined);
  const lineLabel = (target: NoteTarget) => `${baseName(target.path)}:${target.line}`;

  // A new line to write about starts an empty note, with the cursor in it.
  $effect(() => {
    if (!composeKey) return;
    draft = '';
    empty = false;
    void tick().then(() => field?.focus({ preventScroll: true }));
  });

  // Cards sit beside their lines, and move when the lines do.
  $effect(() => {
    void notes;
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
      const target = element.dataset.card === 'compose' ? compose : notes.find((note) => String(note.id) === element.dataset.card);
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
    if (await onAdd(draft)) draft = '';
  }

  function keys(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void add();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  }

  async function showPrompt() {
    preview = await prompt();
    dialog.showModal();
    dialog.querySelector<HTMLButtonElement>('.primary')?.focus();
  }

  async function sendFromPrompt() {
    dialog.close();
    await onSend();
  }
</script>

<aside class="margin" aria-label={`Notes for ${route.tool}`}>
  <div class="margin-head">
    <h2>Notes for {route.tool}</h2>
    {#if notes.length}<span class="count">{plural(notes.length, 'note')}</span>{/if}
    {#if !notes.length && !compose}
      <p>Click a line of code to leave a note for {route.tool}. Notes collect here, each with its file and line, and go to {route.tool} together.</p>
    {/if}
  </div>
  <div class="notes" bind:this={box} style={`min-height: ${bottom}px`}>
    {#each notes as note (note.id)}
      {@const at = places.get(String(note.id))}
      <div class={['note', { moved: at?.moved }]} data-card={note.id} style={style(String(note.id))} role="group"
        aria-label={`Your note on ${lineLabel(note)}`}
        onpointerenter={() => onLit(note)} onpointerleave={() => onLit(undefined)}>
        <h3>Your note <span title={note.path}>{lineLabel(note)}{note.side === 'deletions' ? ' (removed)' : ''}</span></h3>
        <p>{note.text}</p>
        <div class="row">
          <button class="button small plain" aria-label={`Remove the note on ${lineLabel(note)}`} onclick={() => onRemove(note)}>Remove</button>
        </div>
      </div>
    {/each}
    {#if compose}
      {@const at = places.get('compose')}
      <div class={['note', 'compose', { moved: at?.moved }]} data-card="compose" style={style('compose')}>
        <h3>Note for {route.tool} <span title={compose.path}>{lineLabel(compose)}{compose.side === 'deletions' ? ' (removed)' : ''}</span></h3>
        <textarea bind:this={field} bind:value={draft} rows="3" placeholder={`What should ${route.tool} change here?`}
          aria-label={`Note for ${route.tool} on ${lineLabel(compose)}`} aria-invalid={empty || undefined} onkeydown={keys}
          oninput={() => { empty = false; }}></textarea>
        {#if empty}<p class="warning-text" role="status">Type the note first.</p>{/if}
        <div class="row">
          <button class="button small strong" onclick={add}>Add note</button>
          <button class="button small plain" onclick={onCancel}>Cancel</button>
          <span class="keys"><kbd>Enter</kbd> adds</span>
        </div>
      </div>
    {/if}
  </div>
  {#if notes.length}
    <div class="send">
      <button class="button wide send-notes" disabled={sending} onclick={onSend}>
        {#if letter}<span class={['tool', letter.toLowerCase()]} aria-hidden="true">{letter}</span>{/if}
        {label}
      </button>
      <p>{sendHint(route, notes.length)} <button class="link" onclick={showPrompt}>See the prompt</button></p>
    </div>
  {/if}
</aside>

<dialog bind:this={dialog} class="popover step-dialog prompt-dialog" aria-labelledby="prompt-heading"
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}>
  <div class="step-form">
    <h2 id="prompt-heading">What {route.tool} will get</h2>
    <pre class="prompt" tabindex="-1">{preview}</pre>
    <footer>
      <button class="button" onclick={() => dialog.close()}>Close</button>
      <button class="button primary" disabled={sending} onclick={sendFromPrompt}>{label}</button>
    </footer>
  </div>
</dialog>
