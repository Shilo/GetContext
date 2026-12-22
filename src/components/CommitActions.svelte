<script lang="ts">
  // The entries of a commit's menu after "Copy commit ID". It is created each
  // time the menu opens, and reads then what is only known about one commit.
  import { t } from 'whisper-i18n/svelte';
  import type { CheckoutStatus } from '../client';
  import type { CommitDetails, HistoryClient } from '../history-client';
  import type { Notify } from '../notices.svelte';
  import type { CommitRow } from '../review-client';
  import { errorText } from '../write-runner.svelte';

  let { checkoutId, commit, isHead, status, site, busy, client, notify, close, onUndo, onRevert, onCreateBranchFrom }: {
    checkoutId: string;
    commit: CommitRow;
    /** The newest commit of the branch. */
    isHead: boolean;
    status: CheckoutStatus | undefined;
    /** What the remote's website is called. Undefined when there is none. */
    site: string | undefined;
    /** Another write runs in this checkout. */
    busy: boolean;
    client: Pick<HistoryClient, 'details' | 'openWeb'>;
    notify: Notify;
    close: () => void;
    onUndo: () => void;
    onRevert: () => void;
    /** Opens "Create branch…" with this commit as the start. Without it, the entry is left out. */
    onCreateBranchFrom?: (oid: string) => void;
  } = $props();

  let details = $state.raw<CommitDetails>();
  let failed = $state(false);
  $effect(() => {
    let gone = false;
    client.details(checkoutId, commit.oid).then((value) => { if (!gone) details = value; }, () => { if (!gone) failed = true; });
    return () => { gone = true; };
  });

  /** Why nothing here can change the branch now. */
  const held = $derived(busy ? t('history.why.busy') : !status?.branch ? t('history.why.noBranch')
    : status.operation ? t('history.why.operation') : '');
  const noUndo = $derived(held || (commit.parents.length > 1 ? t('history.why.merge') : !commit.parents.length ? t('history.why.first')
    : details?.published ? t('history.why.pushed') : ''));
  const noRevert = $derived(held || (commit.parents.length > 1 ? t('history.why.merge') : ''));

  async function copyMessage() {
    close();
    try {
      // The list cuts very long messages; the details have all of it.
      const { body } = details ?? await client.details(checkoutId, commit.oid);
      await navigator.clipboard.writeText([commit.subject, body].filter(Boolean).join('\n\n'));
      notify(t('history.messageCopied'), { tone: 'success' });
    } catch {
      notify(t('history.messageCopyFailed'));
    }
  }

  async function openWeb() {
    close();
    try {
      await client.openWeb(checkoutId, { kind: 'commit', oid: commit.oid });
    } catch (error) {
      notify(errorText(error));
    }
  }

  function choose(action: () => void) {
    close();
    action();
  }
</script>

{#snippet entry(label: string, run: () => void, why = '', waiting = false)}
  <button class="menu-item" disabled={Boolean(why) || waiting} onclick={run}>
    <span>{label}</span>{#if why}<small>{why}</small>{/if}
  </button>
{/snippet}

{@render entry(t('history.copyMessage'), copyMessage)}
{#if site}{@render entry(t('history.viewOn', { site }), openWeb, details && !details.webUrl ? t('history.why.notThere') : '', !details && !failed)}{/if}
{#if onCreateBranchFrom}{@render entry(t('history.createBranch'), () => choose(() => onCreateBranchFrom(commit.oid)))}{/if}
{#if isHead}{@render entry(t('history.undoLast'), () => choose(onUndo), noUndo, !details && !failed)}{/if}
{@render entry(t('history.revert'), () => choose(onRevert), noRevert)}

<style>
  small { margin-inline-start: auto; font-size: 12px; text-align: end; }
</style>
