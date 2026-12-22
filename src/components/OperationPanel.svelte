<script lang="ts">
  // What Git is in the middle of, at the top of the review: the files in
  // conflict, a way to settle each, and the way back.
  import { tick } from 'svelte';
  import { Check, Clipboard, Ellipsis, GitMerge } from '../icons';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { useActions } from '../actions.svelte';
  import { toolNames } from '../checkouts';
  import type { AgentTool, CheckoutStatus } from '../client';
  import { conflictPrompt } from '../conflict-prompt';
  import type { ConflictFile } from '../integrate-client';
  import type { PromptContext } from '../notes';
  import type { Notify } from '../notices.svelte';
  import { conflictText, isOpen, isUnfinished, keepLabel, needsChoice, openFiles, operationTitle, sideLabel } from '../operation';
  import type { Operations } from '../operations.svelte';
  import ActionMenu from './ActionMenu.svelte';
  import CoreMessage from './CoreMessage.svelte';
  import '../merge.css';

  let { checkoutId, status, operations, busy, agent, about, notify, onOpenInEditor }: {
    checkoutId: string;
    status: CheckoutStatus;
    operations: Operations;
    /** Something is being written in this checkout. */
    busy: boolean;
    /** The tool that made the work, named on the prompt button. */
    agent: AgentTool | null;
    /** The repository, branch and folder, for the prompt. */
    about: PromptContext;
    notify: Notify;
    /** Opens a file of this checkout in the editor. Without it, the choice is not offered. */
    onOpenInEditor?: (path: string) => void;
  } = $props();

  const unfinished = $derived(isUnfinished(status) ? operations.get(checkoutId) : undefined);
  const open = $derived(unfinished?.state);
  const left = $derived(open ? openFiles(open) : []);
  const tool = $derived(agent ? toolNames[agent] : null);
  /** The operations Abort is worded for. */
  const abortable = $derived(open?.canAbort && open.operation !== 'other' ? open.operation : undefined);

  let menu: ReturnType<typeof ActionMenu> | undefined = $state();
  let panel = $state<HTMLElement>();
  let menuPath = $state('');
  const menuFile = $derived(open?.files.find((file) => file.path === menuPath));
  let question = $state<HTMLDialogElement>();
  let refused = $state('');
  let aborting = $state(false);

  function choices(file: ConflictFile, at: HTMLElement) {
    menuPath = file.path;
    menu?.show(at);
  }

  async function settle(file: ConflictFile, side: 'this' | 'other' | 'file') {
    await operations.resolve(checkoutId, file, side);
    // The button that was used is gone or changed: go on with the next open file.
    await tick();
    if (!document.activeElement || document.activeElement === document.body) {
      (panel?.querySelector<HTMLElement>('.conflicts li[data-open="true"] button:enabled') ?? panel)?.focus();
    }
  }

  async function copyPrompt() {
    if (!open) return;
    try {
      await navigator.clipboard.writeText(conflictPrompt(about, open));
      notify(tool ? t('operation.promptCopied', { tool }) : t('operation.promptCopiedAgent'), { tone: 'success' });
    } catch {
      notify(t('operation.copyFailed'));
    }
  }

  function askAbort() {
    refused = '';
    question?.showModal();
  }

  async function abort() {
    aborting = true;
    refused = await operations.abort(checkoutId) ?? '';
    aborting = false;
    if (!refused) question?.close();
  }

  const copyLabel = $derived(tool ? t('operation.copyPromptFor', { tool }) : t('operation.copyPrompt'));
  useActions(() => [
    { id: 'git.copyConflicts', label: copyLabel, keywords: 'conflicts', enabled: left.length > 0, run: copyPrompt },
    { id: 'git.abort', label: abortable ? t(`operation.abort.${abortable}`) : '', enabled: Boolean(abortable) && !busy, run: askAbort },
  ]);
</script>

{#if open}
  <section class="operation" aria-labelledby="operation-heading" tabindex="-1" bind:this={panel}>
    <header>
      <GitMerge aria-hidden="true" />
      <div>
        <h2 id="operation-heading">{operationTitle(open)}</h2>
        {#if left.length}
          <p class="muted">{t('operation.left', { count: left.length, n: formatNumber(left.length) })} · {t('operation.help')}</p>
        {:else if open.canContinue}
          <p class="muted">{open.files.length ? t('operation.readyHelp') : t('operation.noneLeft')}</p>
        {/if}
      </div>
      <span class="operation-actions">
        {#if left.length}<button class="button bordered" onclick={copyPrompt}><Clipboard /> {copyLabel}</button>{/if}
        {#if abortable}<button class="button" disabled={busy} onclick={askAbort}>{t(`operation.abort.${abortable}`)}</button>{/if}
      </span>
    </header>
    {#if open.note}<p class="operation-note">{open.note}</p>{/if}
    {#if unfinished?.said}
      <div class="operation-said" role="alert"><CoreMessage message={unfinished.said} /></div>
    {/if}
    {#if open.files.length}
      <ul class="conflicts" aria-label={t('operation.files')}>
        {#each open.files as file (file.path)}
          {@const slash = file.path.lastIndexOf('/') + 1}
          {@const name = file.path.slice(slash)}
          <li data-open={isOpen(file)}>
            <span class="conflict-file" title={file.path}>
              <span class="conflict-path"><span class="dir">{file.path.slice(0, slash)}</span><b>{name}</b></span>
              <small>{conflictText(file, open)}</small>
            </span>
            <span class={['conflict-state', { done: !isOpen(file) }]}>
              {#if file.markers}{t('operation.markers')}{:else if file.resolved}<Check aria-hidden="true" /> {t('operation.resolved')}
              {:else if needsChoice(file)}{t('operation.choose')}{:else}{t('operation.noMarkers')}{/if}
            </span>
            <span class="conflict-tools">
              {#if needsChoice(file)}
                <button class="button bordered small" disabled={busy} aria-haspopup="dialog" aria-label={t('operation.actionsFor', { name: file.path })}
                  onclick={(event) => choices(file, event.currentTarget)}>{t('operation.chooseVersion')}</button>
              {:else}
                {#if file.markers && onOpenInEditor}
                  <button class="button bordered small" onclick={() => onOpenInEditor(file.path)}>{t('operation.openInEditor')}</button>
                {:else if !file.markers && !file.resolved}
                  <button class="button bordered small" disabled={busy} onclick={() => void settle(file, 'file')}>{t('operation.markResolved')}</button>
                {/if}
                <button class="button small icon" disabled={busy} title={t('operation.actions')} aria-haspopup="dialog"
                  aria-label={t('operation.actionsFor', { name: file.path })} onclick={(event) => choices(file, event.currentTarget)}><Ellipsis /></button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <ActionMenu bind:this={menu} label={t('operation.actionsFor', { name: menuPath })} width={340}>
    {#snippet children(close)}
      {#if menuFile}
        {@const file = menuFile}
        {#each ['this', 'other'] as const as side (side)}
          <button class="menu-item" onclick={() => { close(); void settle(file, side); }}><span class="wrap">{sideLabel(file, side, open)}</span></button>
        {/each}
        {#if needsChoice(file)}
          <button class="menu-item" onclick={() => { close(); void settle(file, 'file'); }}><span>{keepLabel(file)}</span></button>
        {/if}
        {#if onOpenInEditor && !file.markers && file.identity !== null}
          <button class="menu-item" onclick={() => { close(); onOpenInEditor(file.path); }}><span>{t('operation.openInEditor')}</span></button>
        {/if}
        <p class="hint">{t('operation.replaces')}</p>
      {/if}
    {/snippet}
  </ActionMenu>

  <dialog bind:this={question} class="popover step-dialog" aria-labelledby="abort-heading" oncancel={(event) => { if (aborting) event.preventDefault(); }}>
    {#if abortable}
      {@const branch = (abortable === 'rebase' || abortable === 'bisect' ? open.sourceName : open.targetName) ?? ''}
      <div class="step-form">
        <h2 id="abort-heading">{t(`operation.abortHeading.${abortable}`)}</h2>
        <p>{abortable === 'bisect' ? t('operation.abortBisect', { branch: branch || t('operation.abortStart') })
          : branch ? t('operation.abortBody', { branch }) : t('operation.abortBodyHere')}</p>
        {#if refused}<CoreMessage message={refused} alert />{/if}
        <footer>
          <button class="button" disabled={aborting} onclick={() => question?.close()}>{t('operation.keepGoing')}</button>
          <button class="button primary" disabled={busy} onclick={abort}>{abortable === 'bisect' ? t('operation.endNow') : t('operation.abortNow')}</button>
        </footer>
      </div>
    {/if}
  </dialog>
{:else if unfinished?.error}
  <div class="page-banner" role="alert">
    <span>{t('operation.readFailed')} {unfinished.error}</span>
    <button class="button bordered" onclick={() => void operations.read(checkoutId)}>{t('operation.tryAgain')}</button>
  </div>
{/if}
