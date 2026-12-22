<script lang="ts">
  // One quiet line above the files: work on this branch that was set aside here.
  import { formatNumber, getLocale, t } from 'whisper-i18n/svelte';
  import { intl } from 'whisper-i18n';
  import type { WorkingFiles } from '../working-files.svelte';

  let { checkoutId, branch, files, busy }: {
    checkoutId: string;
    branch: string | null;
    files: WorkingFiles;
    busy: boolean;
  } = $props();

  const entries = $derived(files.offered(checkoutId, branch));
  const newest = $derived(entries.at(0));
  const wait = $derived(busy ? t('app.writeBusy') : undefined);

  function when(createdAt: number): string {
    const minutes = Math.max(0, Math.round((Date.now() / 1000 - createdAt) / 60));
    // "Set aside now" would read as something to do.
    if (minutes < 1) return t('aside.justNow');
    const [amount, unit] = minutes < 60 ? [minutes, 'minute'] as const
      : minutes < 1440 ? [Math.round(minutes / 60), 'hour'] as const : [Math.round(minutes / 1440), 'day'] as const;
    return intl('RelativeTimeFormat', { numeric: 'auto' }, getLocale()).format(-amount, unit);
  }
</script>

{#if newest}
  {@const said = { count: newest.files, n: formatNumber(newest.files), when: when(newest.createdAt) }}
  <p class="set-aside">
    <!-- "Set aside" is the name the core gives an entry without one. -->
    <span class="what">{newest.message && newest.message !== 'Set aside' ? t('aside.lineNamed', { ...said, name: newest.message }) : t('aside.line', said)}</span>
    <button class="text-action" disabled={busy} title={wait} onclick={() => void files.restore(checkoutId, newest)}>{t('aside.restore')}</button>
    <button class="text-action" disabled={busy} title={wait} onclick={() => void files.drop(checkoutId, newest)}>{t('aside.delete')}</button>
    {#if entries.length > 1}<button class="text-action" onclick={() => files.showList(checkoutId)}>{t('aside.more', { count: entries.length - 1, n: formatNumber(entries.length - 1) })}</button>{/if}
  </p>
{/if}

<style>
  .set-aside { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 14px; padding: 12px 6px 0; color: var(--ink2); font: 13px/20px var(--ui); }
  .what { min-width: 0; overflow-wrap: anywhere; }
  .text-action { font-size: 13px; font-weight: 500; }
</style>
