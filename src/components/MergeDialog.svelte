<script lang="ts">
  // Merging something into the open branch, when that needs a decision:
  // which branch, what is in the way, or whether to start with conflicts.
  import { tick, untrack } from 'svelte';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { GitBranch, Search } from '../icons';
  import type { MergeMode } from '../integrate-client';
  import { modeProblem } from '../merging.svelte';
  import type { Merging } from '../merging.svelte';
  import CoreMessage from './CoreMessage.svelte';
  import MergeCommits from './MergeCommits.svelte';
  import '../merge.css';

  let { merging, busy, onSetAside }: {
    merging: Merging;
    /** Something is being written in this checkout. */
    busy: boolean;
    /** Sets the checkout's local changes aside. Resolves to whether it did. Without it, the choice is not offered. */
    onSetAside?: (checkoutId: string) => Promise<boolean>;
  } = $props();

  let dialog: HTMLDialogElement;
  let heading = $state<HTMLHeadingElement>();
  let query = $state('');
  let mode = $state<MergeMode>('merge');
  const ask = $derived(merging.ask);
  const preview = $derived(ask?.preview);
  /** Where the dialog is. The focus goes to its heading when that changes. */
  const stage = $derived(!ask ? 'closed' : !ask.source ? 'choose' : preview ? 'decide' : ask.error ? 'failed' : 'reading');
  const updating = $derived(!ask?.chosen && ask?.source?.kind !== 'upstream');
  /** One commit makes sense for another branch's work, not for catching up. */
  const offersSquash = $derived(Boolean(ask?.chosen));
  const found = $derived((ask?.branches ?? []).filter((name) => name.toLowerCase().includes(query.trim().toLowerCase())));
  const problem = $derived(preview && !preview.blocked ? modeProblem(preview, mode) : undefined);
  const possible = $derived(Boolean(preview && !preview.blocked && !preview.upToDate && !preview.dirty.length && !problem));
  const title = $derived.by(() => {
    if (!ask) return '';
    if (!ask.source) return t('merge.chooseHeading', { current: ask.branch });
    const source = preview?.sourceName ?? (ask.source.kind === 'branch' ? ask.source.name : ask.status.upstream ?? '');
    return updating ? t('merge.updateHeading', { source, branch: ask.branch }) : t('merge.heading', { source, target: ask.branch });
  });

  $effect(() => {
    if (stage === 'closed') {
      if (dialog.open) dialog.close();
      return;
    }
    const opened = !dialog.open;
    if (opened) dialog.showModal();
    untrack(() => {
      if (stage === 'choose') query = '';
      if (stage === 'decide') mode = offersSquash && preview?.mergeBlocked ? 'squash' : 'merge';
    });
    void tick().then(() => { (stage === 'choose' ? dialog.querySelector('input') : heading)?.focus(); });
  });

  async function setAside() {
    if (ask && await onSetAside?.(ask.checkoutId)) await merging.retry();
  }

  /** Down from the search field reaches the list, as in the other pickers. */
  function keys(event: KeyboardEvent) {
    if (event.isComposing || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return;
    const stops = [...dialog.querySelectorAll<HTMLElement>('.merge-search input, .merge-branches button')];
    const next = stops[stops.indexOf(document.activeElement as HTMLElement) + (event.key === 'ArrowDown' ? 1 : -1)];
    if (!next) return;
    event.preventDefault();
    next.focus();
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog merge-dialog" aria-labelledby="merge-heading" onclose={() => { if (!dialog.open && merging.ask) merging.close(); }}>
  {#if ask}
    <div class="step-form">
      <h2 id="merge-heading" tabindex="-1" bind:this={heading}>{title}</h2>
      {#if ask.error}<CoreMessage message={ask.error} alert />{/if}
      {#if stage === 'choose'}
        {#if ask.branches === undefined}<p class="muted" role="status">{t('merge.readingBranches')}</p>{/if}
        <!-- svelte-ignore a11y_no_static_element_interactions: the arrow keys move between the field and the buttons inside -->
        <div class="merge-choose" onkeydown={keys}>
          <div class="search-field merge-search"><Search /><input type="search" bind:value={query} aria-label={t('merge.searchBranches')} placeholder={t('merge.searchBranches')} /></div>
          <div class="merge-branches">
            {#each found as name (name)}
              <button class="menu-item" onclick={() => void merging.start(ask.checkoutId, { kind: 'branch', name }, { confirm: true })}><GitBranch /><span>{name}</span></button>
            {:else}
              {#if ask.branches && !ask.error}<p class="muted">{ask.branches.length ? t('merge.noMatch') : t('merge.noBranches')}</p>{/if}
            {/each}
          </div>
        </div>
      {:else if stage === 'reading'}
        <p class="muted" role="status">{t('merge.reading')}</p>
      {:else if preview}
        {#if preview.blocked}
          <CoreMessage message={preview.blocked} />
        {:else if preview.upToDate}
          <p>{t('merge.upToDate', { source: preview.sourceName })}</p>
        {:else}
          {#if preview.dirty.length}
            <div>
              <p>{t('merge.dirty', { count: preview.dirty.length, n: formatNumber(preview.dirty.length) })}</p>
              {@render files(preview.dirty)}
              <p class="muted">{t('merge.dirtyHelp')}</p>
            </div>
          {/if}
          {#if preview.conflicts.length}
            <div>
              <p>{t('merge.conflicts', { count: preview.conflicts.length, n: formatNumber(preview.conflicts.length) })}</p>
              {@render files(preview.conflicts)}
              {#if !preview.dirty.length}<p class="muted">{t('merge.conflictsHelp')}</p>{/if}
            </div>
          {:else if !preview.dirty.length}
            <MergeCommits {preview} />
          {/if}
          {#if offersSquash && !preview.dirty.length}
            <fieldset class="merge-how">
              <legend class="visually-hidden">{t('merge.how')}</legend>
              {#each [['merge', t('merge.keep'), t('merge.keepHelp', { target: ask.branch })], ['squash', t('merge.one'), t('merge.oneHelpHere')]] as const as [value, label, help] (value)}
                {@const why = modeProblem(preview, value)}
                <label><input type="radio" name="merge-mode" {value} bind:group={mode} disabled={Boolean(why)} />
                  <span><b>{label}</b><small>{why ?? help}</small></span></label>
              {/each}
            </fieldset>
          {:else if problem}
            <CoreMessage message={problem} />
          {/if}
        {/if}
      {/if}
      <footer>
        <button class="button" onclick={() => dialog.close()}>{stage === 'failed' || (stage === 'decide' && !possible) ? t('merge.close') : t('merge.cancel')}</button>
        {#if stage === 'failed' || (preview?.dirty.length && !preview.blocked)}
          <button class="button bordered" disabled={busy} onclick={() => void merging.retry()}>{t('merge.tryAgain')}</button>
        {/if}
        {#if preview?.dirty.length && !preview.blocked && onSetAside}
          <button class="button primary" disabled={busy} onclick={setAside}>{t('merge.setAside')}</button>
        {/if}
        {#if possible}
          <button class="button primary" disabled={busy} onclick={() => void merging.confirm(mode)}>
            {busy ? t('sync.merging') : preview?.conflicts.length ? t('merge.startAnyway') : mode === 'squash' ? t('merge.prepareOne') : t('merge.merge')}
          </button>
        {/if}
      </footer>
    </div>
  {/if}
</dialog>

{#snippet files(paths: string[])}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex: a long list scrolls, which needs the keyboard too -->
  <ul class="merge-files" tabindex="0" aria-label={t('operation.files')}>{#each paths as path (path)}<li>{path}</li>{/each}</ul>
{/snippet}
