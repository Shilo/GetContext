<script lang="ts">
  // Accepting this branch's work locally: into the base branch, in whichever
  // folder has it. Says what arrives, where, and what stays behind.
  import { tick, untrack } from 'svelte';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { ArrowRight } from '../icons';
  import type { MergeMode } from '../integrate-client';
  import { intoProblem, updateHelps } from '../merging.svelte';
  import type { Merging } from '../merging.svelte';
  import CoreMessage from './CoreMessage.svelte';
  import MergeCommits from './MergeCommits.svelte';
  import '../merge.css';

  let { merging, busy, onOpen }: {
    merging: Merging;
    busy: boolean;
    /** Opens the checkout with the target branch, to see to what is in the way there. */
    onOpen: (checkoutId: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let heading = $state<HTMLHeadingElement>();
  let mode = $state<MergeMode>('merge');
  const ask = $derived(merging.into);
  const preview = $derived(ask?.preview);
  const target = $derived(ask?.target ?? '');
  const open = $derived(Boolean(ask));
  const inTheWay = $derived(preview && !preview.blocked ? preview.dirty : []);
  const possible = $derived(Boolean(preview && !preview.blocked && !preview.upToDate && !inTheWay.length && !intoProblem(preview, target, mode)));

  $effect(() => {
    if (!open) {
      if (dialog.open) dialog.close();
      return;
    }
    if (dialog.open) return;
    dialog.showModal();
    void tick().then(() => heading?.focus());
  });
  $effect(() => {
    if (preview) untrack(() => { mode = intoProblem(preview, target, 'merge') && !intoProblem(preview, target, 'squash') ? 'squash' : 'merge'; });
  });

  function updateFirst() {
    if (!ask) return;
    // Closing clears the question, so its answer is taken first.
    const { checkoutId, target: name } = ask;
    merging.close();
    void merging.start(checkoutId, { kind: 'branch', name });
  }

  function openTarget(id: string) {
    merging.close();
    onOpen(id);
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog merge-dialog" aria-labelledby="merge-into-heading" onclose={() => { if (!dialog.open && merging.into) merging.close(); }}>
  {#if ask}
    <div class="step-form">
      <h2 id="merge-into-heading" tabindex="-1" bind:this={heading}>{t('merge.heading', { source: ask.branch, target })}</h2>
      {#if ask.error}<CoreMessage message={ask.error} alert />{/if}
      {#if !preview}
        {#if !ask.error}<p class="muted" role="status">{t('merge.reading')}</p>{/if}
      {:else}
        <div class="merge-way">
          <p><code>{ask.branch}</code><ArrowRight aria-hidden="true" /><code>{target}</code></p>
          {#if !preview.upToDate && !preview.blocked}
            <small>{preview.targetPath ? t('merge.folder', { path: preview.targetPath }) : t('merge.noFolder', { target })}</small>
            <small>{t('merge.staysLocal')}</small>
          {/if}
        </div>
        {#if preview.upToDate}
          <p>{t('merge.intoUpToDate', { source: ask.branch, target })}</p>
        {:else if preview.blocked}
          <CoreMessage message={preview.blocked} />
          {#if preview.conflicts.length}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex: a long list scrolls, which needs the keyboard too -->
            <ul class="merge-files" tabindex="0" aria-label={t('operation.files')}>{#each preview.conflicts as path (path)}<li>{path}</li>{/each}</ul>
          {/if}
        {:else if inTheWay.length}
          <div>
            <p>{t('merge.dirtyThere', { count: inTheWay.length, n: formatNumber(inTheWay.length), target })}</p>
            <!-- svelte-ignore a11y_no_noninteractive_tabindex: a long list scrolls, which needs the keyboard too -->
            <ul class="merge-files" tabindex="0">{#each inTheWay as path (path)}<li>{path}</li>{/each}</ul>
            <p class="muted">{t('merge.dirtyThereHelp')}</p>
          </div>
        {:else}
          <MergeCommits {preview} />
          <fieldset class="merge-how">
            <legend class="visually-hidden">{t('merge.how')}</legend>
            {#each [['merge', t('merge.keep'), t('merge.keepHelp', { target })], ['squash', t('merge.one'), t('merge.oneHelp', { target })]] as const as [value, label, help] (value)}
              {@const why = intoProblem(preview, target, value)}
              <label><input type="radio" name="merge-into-mode" {value} bind:group={mode} disabled={Boolean(why)} />
                <span><b>{label}</b><small>{why ?? help}</small></span></label>
            {/each}
          </fieldset>
        {/if}
        {#if preview.uncommitted && !preview.upToDate}
          <p class="muted">{t('merge.leftOut', { count: preview.uncommitted, n: formatNumber(preview.uncommitted) })}</p>
        {/if}
      {/if}
      <footer>
        <button class="button" onclick={() => dialog.close()}>{possible || (!preview && !ask.error) ? t('merge.cancel') : t('merge.close')}</button>
        {#if !preview && ask.error}
          <button class="button bordered" onclick={() => void merging.openInto(ask.checkoutId, target)}>{t('merge.tryAgain')}</button>
        {/if}
        {#if preview && updateHelps(preview)}
          <button class="button primary" disabled={busy} onclick={updateFirst}>{t('merge.updateFirst', { target })}</button>
        {:else if inTheWay.length && preview?.targetCheckoutId}
          {@const id = preview.targetCheckoutId}
          <button class="button bordered" onclick={() => openTarget(id)}>{t('merge.openFolder')}</button>
        {/if}
        {#if possible}
          <button class="button primary" disabled={busy} onclick={() => void merging.confirmInto(mode)}>
            {busy ? t('sync.merging') : mode === 'squash' ? t('merge.prepareOne') : t('merge.merge')}
          </button>
        {/if}
      </footer>
    </div>
  {/if}
</dialog>
