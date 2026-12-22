<script lang="ts">
  // "Open in": hands the checkout's folder to another tool.
  import { ChevronDown, Clipboard, ExternalLink, FolderOpen, SquareTerminal } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import { toolNames } from '../checkouts';
  import type { Checkout } from '../client';
  import type { Notify } from '../notices.svelte';
  import type { HandoffTool, ReviewClient } from '../review-client';
  import { errorText } from '../write-runner.svelte';
  import { menuKeys, openMenu } from './menu';

  let { checkout, client, notify, web }: {
    checkout: Checkout;
    client: Pick<ReviewClient, 'open'>;
    notify: Notify;
    /** The repository's website, when the app knows one. */
    web?: { label: string; url: string; open: () => void };
  } = $props();

  let dialog: HTMLDialogElement;
  /** The checkout the menu was opened for. */
  let shown = $state.raw<Checkout>();
  const tool = $derived(shown?.tool ? toolNames[shown.tool] : '');

  export function show() {
    shown = checkout;
    openMenu(dialog);
  }

  async function copyPath() {
    try {
      await navigator.clipboard.writeText(shown?.path ?? '');
      dialog.close();
      notify(t('app.pathCopied'), { tone: 'success' });
    } catch {
      const field = dialog.querySelector('input');
      field?.focus();
      field?.select();
    }
  }

  async function open(tool: HandoffTool) {
    if (!shown) return;
    dialog.close();
    try {
      await client.open(shown.id, tool);
    } catch (error) {
      notify(errorText(error));
    }
  }
</script>

<button class="button outlined" aria-haspopup="dialog" aria-controls="handoff-dialog" onclick={show}>
  {t('app.openIn')} <ChevronDown class="disclosure-icon" />
</button>

<dialog class="popover handoff-popover" id="handoff-dialog" aria-label={t('app.openIn')} bind:this={dialog}
  onkeydown={(event) => menuKeys(event, dialog)} onclick={(event) => { if (event.target === dialog) dialog.close(); }}>
  <div class="popover-content handoff-content">
    {#if tool === 'T3 Code' || tool === 'Codex'}
      <button class="picker-row" onclick={() => open(tool === 'Codex' ? 'codex' : 't3_code')}><FolderOpen /> {tool}</button>
    {/if}
    <button class="picker-row" onclick={copyPath}><Clipboard /> {tool ? t('handoff.copyPathFor', { tool }) : t('handoff.copyPath')}</button>
    <button class="picker-row" onclick={() => open('vs_code')}><FolderOpen /> Visual Studio Code</button>
    <button class="picker-row" onclick={() => open('cursor')}><FolderOpen /> Cursor</button>
    <button class="picker-row" onclick={() => open('explorer')}><FolderOpen /> {t('handoff.explorer')}</button>
    <button class="picker-row" onclick={() => open('terminal')}><SquareTerminal /> {t('handoff.terminal')}</button>
    {#if web}<button class="picker-row" title={web.url} onclick={() => { dialog.close(); web.open(); }}><ExternalLink /> {web.label}</button>{/if}
    <input class="handoff-path path" aria-label={t('handoff.pathLabel')} readonly value={shown?.path ?? ''} />
  </div>
</dialog>
