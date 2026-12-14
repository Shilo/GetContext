<script lang="ts">
  import { Check, Columns2, Search } from '@lucide/svelte';
  import DiffViewer from './DiffViewer.svelte';
  import type { HistoryPatch } from './review-pane';
  import { textOf, type ReviewClient, type ViewedState } from '../review-client';
  import { t } from 'whisper-i18n/svelte';

  let { item, client, theme, colorblind, onMarked }: {
    item: HistoryPatch;
    onMarked: (id: string) => Promise<void>;
    client: ReviewClient;
    theme: 'system' | 'light' | 'dark';
    colorblind: boolean;
  } = $props();

  let updated = $state<ViewedState>();
  let saving = $state(false);
  let failed = $state(false);
  let split = $state(false);
  let viewer = $state<ReturnType<typeof DiffViewer>>();
  const metadata = $derived(item.patch.metadata);
  const viewed = $derived(updated ?? metadata.review_state);
  const patch = $derived(textOf(item.patch.bytes));
  const patchState = $derived(metadata.too_large ? 'large' : metadata.binary ? 'binary' : !patch || metadata.line_endings_only ? 'empty' : 'text');

  // Marking is explicit: opening or scrolling marks nothing.
  async function mark(value: boolean) {
    const identity = metadata.review_identity;
    if (!identity || !client.setViewed || saving) return;
    saving = true;
    failed = false;
    try {
      const id = item.checkoutId;
      const reconcile = onMarked;
      updated = await client.setViewed(id, identity, value);
      await reconcile(id);
    } catch {
      failed = true;
    } finally {
      saving = false;
    }
  }
</script>

<div class="history-patch">
  <div class="patch-actions">
    {#if metadata.review_identity && client.setViewed}
      <button class="button" aria-pressed={viewed === 'seen'} disabled={saving} onclick={() => mark(viewed !== 'seen')}><Check /> {t('history.viewed')}</button>
    {/if}
    {#if patchState === 'text'}
      <button class="button" aria-label={t('diff.find')} title={t('diff.find')} onclick={() => viewer?.openFind()}><Search /></button>
      <button class="button" aria-label={split ? t('diff.unified') : t('diff.split')} title={split ? t('diff.unified') : t('diff.split')} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
    {/if}
  </div>
  {#if failed}<p role="status">{t('history.viewedFailed')}</p>{/if}
  <DiffViewer {patch} path={textOf(item.change.path)} {theme} {colorblind} state={patchState} {split} bind:this={viewer} />
</div>

<style>
  .history-patch { height: 100%; min-height: 180px; display: grid; grid-template-rows: auto minmax(0, 1fr); }
  .history-patch:has(p[role='status']) { grid-template-rows: auto auto minmax(0, 1fr); }
  .patch-actions { display: flex; justify-content: end; gap: 4px; padding-inline: 10px; }
  .patch-actions :global(svg) { width: 15px; height: 15px; }
  p { margin: 4px 12px; color: var(--muted); }
</style>
