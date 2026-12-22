<script lang="ts">
  // The next step while a merge or rebase is not finished: finish it, or how much is left.
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { useActions } from '../actions.svelte';
  import type { GitOperation } from '../client';
  import { openFiles } from '../operation';
  import type { Unfinished } from '../operations.svelte';

  let { operation, unfinished, busy, updated, onRefresh, onFinish }: {
    /** From the status: null for conflicts alone. */
    operation: GitOperation | null;
    unfinished: Unfinished | undefined;
    busy: boolean;
    /** Files changed that the page does not show yet: nothing is finished before they are seen. */
    updated: number | undefined;
    onRefresh: () => void;
    onFinish: (how: 'continue' | 'skip') => void;
  } = $props();

  const state = $derived(unfinished?.state);
  const left = $derived(state ? openFiles(state).length : 0);
  const label = $derived.by(() => {
    switch (state?.operation) {
      case 'merge': case 'rebase': case 'cherryPick': case 'revert': case 'patch': return t(`operation.finish.${state.operation}`);
      default: return undefined;
    }
  });
  const how = $derived(!label ? undefined : state?.canSkip ? 'skip' : state?.canContinue ? 'continue' : undefined);
  const name = $derived(how === 'skip' ? t('operation.skip') : label ?? '');
  useActions(() => [{ id: 'git.finish', label: name, enabled: Boolean(how) && !busy && updated === undefined, run: () => { if (how) onFinish(how); } }]);
</script>

{#if how}
  <span class="go">
    {#if updated !== undefined}<button class="go-main" onclick={onRefresh} title={t('next.showFirstHint')}>{t('next.showFirst')}</button>
    {:else}<button class="go-main" disabled={busy} onclick={() => onFinish(how)}>{name}</button>{/if}
  </span>
{:else if left}
  <span class="status">{t('operation.left', { count: left, n: formatNumber(left) })}</span>
{:else if state === undefined && unfinished?.reading}
  <span class="status" role="status">{t('operation.reading')}</span>
{:else}
  <span class="status">{operation ? t(`next.finish.${operation}`) : t('next.resolveConflicts')}</span>
{/if}
