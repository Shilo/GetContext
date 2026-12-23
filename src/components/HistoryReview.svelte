<script lang="ts">
  import { Columns2, Search, Square, SquareCheckBig } from '../icons';
  import DiffViewer from './DiffViewer.svelte';
  import type { HistoryPatch } from './review-pane';
  import type { WholeVersions } from '../diff/patch';
  import { textOf, wholeVersions, type ReviewClient, type ViewedState } from '../review-client';
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';

  let { item, client, theme, colorblind, onMarked }: {
    item: HistoryPatch;
    onMarked: (id: string) => Promise<void>;
    client: ReviewClient;
    theme: 'system' | 'light' | 'dark';
    colorblind: boolean;
  } = $props();

  let updated = $state<ViewedState>();
  let saving = $state(false);
  let failed = $state<WhisperKey>();
  let split = $state(false);
  let viewer = $state<ReturnType<typeof DiffViewer>>();
  const metadata = $derived(item.patch.metadata);
  const viewed = $derived(updated ?? metadata.review_state);
  const patch = $derived(textOf(item.patch.bytes));
  const path = $derived(textOf(item.change.path));
  const name = $derived(path.replace(/^.*\//, ''));
  const patchState = $derived(metadata.too_large ? 'large' : metadata.binary ? 'binary' : !patch || metadata.line_endings_only ? 'empty' : 'text');

  const context: WholeVersions | undefined = $derived(client.blob && metadata.review_identity?.before && metadata.review_identity.after ? {
    read: () => wholeVersions(client, item.checkoutId, metadata.review_identity, true),
    failed: () => { failed = 'diff.restFailed'; },
  } : undefined);

  // Marking is explicit: opening or scrolling marks nothing.
  async function mark(value: boolean) {
    const identity = metadata.review_identity;
    if (!identity || !client.setViewed || saving) return;
    saving = true;
    failed = undefined;
    try {
      const id = item.checkoutId;
      const reconcile = onMarked;
      updated = await client.setViewed(id, identity, value);
      await reconcile(id);
    } catch {
      failed = 'review.markFailed';
    } finally {
      saving = false;
    }
  }
</script>

<div class="history-patch">
  <div class="patch-actions">
    <span class="path" title={path}><span class="dir">{path.slice(0, -name.length)}</span><b>{name}</b></span>
    {#if metadata.review_identity && client.setViewed}
      {@const seen = viewed === 'seen'}
      <button class={['button', 'mark', { pressed: seen }]} aria-pressed={seen} disabled={saving} onclick={() => mark(!seen)}
        aria-label={seen ? t('review.file.unmarkLabel', { name }) : t('review.file.markLabel', { name })}>
        {#if seen}<SquareCheckBig />{:else}<Square />{/if}{t('review.file.reviewed')}
      </button>
    {/if}
    {#if patchState === 'text'}
      <button class="button" aria-label={t('diff.find')} title={t('diff.find')} onclick={() => viewer?.openFind()}><Search /></button>
      <button class="button" aria-label={split ? t('diff.unified') : t('diff.split')} title={split ? t('diff.unified') : t('diff.split')} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
    {/if}
  </div>
  {#if failed}<p role="status">{t(failed)}</p>{/if}
  <DiffViewer {patch} {path} {theme} {colorblind} state={patchState} {split} {context} bind:this={viewer} />
</div>

<style>
  .history-patch { height: 100%; min-height: 180px; display: grid; grid-template-rows: auto minmax(0, 1fr); }
  .history-patch:has(p[role='status']) { grid-template-rows: auto auto minmax(0, 1fr); }
  .patch-actions { display: flex; align-items: center; gap: 4px; min-width: 0; min-height: 40px; padding: 4px 10px 4px 14px; border-block: 1px solid var(--rule); background: var(--panel); }
  .patch-actions .path { flex: 1; }
  .patch-actions .button { flex: none; }
  .patch-actions .button[aria-pressed="true"]:not(.mark) { background: var(--selected); color: var(--selected-label); }
  .patch-actions :global(svg) { width: 15px; height: 15px; }
  p { margin: 4px 12px; color: var(--muted); }
</style>
