<script lang="ts">
  // The header's one sync button, or what is running in its place. The
  // button is never dead: when a sync cannot run, clicking says why.
  import { ArrowDown, ArrowUp, ArrowUpDown } from '../icons';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { CheckoutStatus } from '../client';
  import type { HeaderSync } from '../next-step';
  import type { RunningWrite, WriteKind } from '../write-runner.svelte';

  let { status, sync, running, onSync, onStop }: {
    status: CheckoutStatus | undefined;
    /** What the button does, or undefined for none (see headerSync). */
    sync: HeaderSync | undefined;
    /** What is being written in this checkout now. */
    running: RunningWrite | undefined;
    onSync: (action: HeaderSync) => void;
    onStop: () => void;
  } = $props();

  // A new pull request shows its own progress beside the files.
  const words: Partial<Record<WriteKind, WhisperKey>> = {
    push: 'sync.pushing', pull: 'sync.pulling', fetch: 'sync.fetching', forcePush: 'sync.pushing',
    switch: 'sync.switching', files: 'sync.updatingFiles', stash: 'sync.updatingFiles',
    revert: 'sync.reverting', undoCommit: 'sync.undoing',
    merge: 'sync.merging', mergeCheck: 'sync.checking', operation: 'sync.working',
  };
  /** Work on this PC ends soon and is never cut short. It is only named when it takes a while. */
  const local = $derived(['switch', 'files', 'stash', 'revert', 'undoCommit', 'merge', 'mergeCheck', 'operation'].includes(running?.kind ?? ''));
  const word = $derived(running && words[running.kind]);
</script>

{#if running && word}
  <span class={['sync-status', { local }]}>
    <i class="pulse"></i><span role="status">{running.stopping ? t('sync.stopping') : t(word)}</span>
    {#if running.percent !== undefined && !running.stopping}<span class="percent" aria-hidden="true">{formatNumber(running.percent / 100, { style: 'percent' })}</span>{/if}
  </span>
  {#if !local}<button class="button" disabled={running.stopping} onclick={onStop}>{t('sync.stop')}</button>{/if}
{:else if sync && status && !running}
  <button class="button" title={status.upstream ?? undefined} onclick={() => onSync(sync)}>
    {#if sync === 'pull'}<ArrowDown /> {t('app.pull', { n: formatNumber(status.behind) })}
    {:else if sync === 'push'}<ArrowUp /> {t('app.push', { n: formatNumber(status.ahead) })}
    {:else if sync === 'publish'}<ArrowUp /> {t('next.publishBranch')}
    {:else}<ArrowUpDown /> {t('next.diverged', { ahead: formatNumber(status.ahead), behind: formatNumber(status.behind) })}{/if}
  </button>
{/if}
