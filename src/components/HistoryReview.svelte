<script lang="ts">
  import { Check, Columns2, Search } from '@lucide/svelte';
  import DiffViewer from './DiffViewer.svelte';
  import type { HistoryPatch } from './review-pane';
  import { textOf, type ReviewClient, type ViewedState } from '../review-client';

  let { item, client, theme, colorblind, autoViewed }: {
    item: HistoryPatch;
    client: ReviewClient;
    theme: 'system' | 'light' | 'dark';
    colorblind: boolean;
    autoViewed: boolean;
  } = $props();

  let updated = $state<ViewedState>();
  let requested = $state(false);
  let saving = $state(false);
  let failed = $state(false);
  let split = $state(false);
  let viewer = $state<ReturnType<typeof DiffViewer>>();
  const metadata = $derived(item.patch.metadata);
  const viewed = $derived(updated ?? metadata.review_state);
  const patch = $derived(textOf(item.patch.bytes));
  const patchState = $derived(metadata.too_large ? 'large' : metadata.binary ? 'binary' : !patch || metadata.line_endings_only ? 'empty' : 'text');

  async function mark(value: boolean, manual: boolean) {
    const identity = metadata.review_identity;
    if (!identity || !client.setViewed || saving) return;
    if (manual) requested = true;
    saving = true;
    failed = false;
    try {
      updated = await client.setViewed(item.checkoutId, identity, value);
    } catch {
      failed = manual;
    } finally {
      saving = false;
    }
  }

  $effect(() => {
    if (!autoViewed || requested || viewed === 'seen' || patchState !== 'text' || !metadata.review_identity) return;
    const timer = window.setTimeout(() => {
      if (document.visibilityState === 'visible' && document.hasFocus()) void mark(true, false);
    }, 1000);
    return () => window.clearTimeout(timer);
  });
</script>

<div class="history-patch">
  <div class="patch-actions">
    {#if metadata.review_identity && client.setViewed}
      <button class="button" aria-pressed={viewed === 'seen'} disabled={saving} onclick={() => mark(viewed !== 'seen', true)}><Check /> Viewed</button>
    {/if}
    {#if patchState === 'text'}
      <button class="button" aria-label="Find in diff" title="Find in diff" onclick={() => viewer?.openFind()}><Search /></button>
      <button class="button" aria-label={split ? 'Unified diff' : 'Split diff'} title={split ? 'Unified diff' : 'Split diff'} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
    {/if}
  </div>
  {#if failed}<p role="status">Couldn’t save the viewed state.</p>{/if}
  <DiffViewer {patch} path={textOf(item.change.path)} {theme} {colorblind} state={patchState} {split} bind:this={viewer} />
</div>

<style>
  .history-patch { height: 100%; min-height: 180px; display: grid; grid-template-rows: auto minmax(0, 1fr); }
  .history-patch:has(p[role='status']) { grid-template-rows: auto auto minmax(0, 1fr); }
  .patch-actions { display: flex; justify-content: end; gap: 4px; padding-inline: 10px; }
  .patch-actions :global(svg) { width: 15px; height: 15px; }
  p { margin: 4px 12px; color: var(--muted); }
</style>
