<script lang="ts">
  // The toolbar: which checkout this is, its branch, its sync, and where to open it.
  import { ChevronDown, FolderGit2, Search, Settings2 } from '../icons';
  import type { Snippet } from 'svelte';
  import { t } from 'whisper-i18n/svelte';
  import { toolNames } from '../checkouts';
  import type { CheckoutChoice } from '../checkouts';
  import type { CheckoutStatus } from '../client';
  import type { HeaderSync } from '../next-step';
  import type { Notify } from '../notices.svelte';
  import type { ReviewClient } from '../review-client';
  import type { RunningWrite } from '../write-runner.svelte';
  import BranchMenu from './BranchMenu.svelte';
  import OpenIn from './OpenIn.svelte';
  import SyncControl from './SyncControl.svelte';
  import WindowControls from './WindowControls.svelte';

  let { target, qualifier, branch, name, where, status, sync, running, client, notify, theme, integrated, firstRun, appPage,
    web, branchList, onSwitch, onFetch, onCompare, onSync, onStop, onSettings, onCommands }: {
    /** The open checkout. Undefined on first run and in an empty workspace. */
    target: CheckoutChoice | undefined;
    /** The parent folder, when another repository has the same name. */
    qualifier: string | undefined;
    branch: string | null;
    /** The branch, or what the work is called on no branch. */
    name: string;
    where: string;
    status: CheckoutStatus | undefined;
    sync: HeaderSync | undefined;
    running: RunningWrite | undefined;
    client: Pick<ReviewClient, 'open'>;
    notify: Notify;
    theme: 'system' | 'dark' | 'light';
    /** The toolbar is also the window's title bar. */
    integrated: boolean;
    firstRun: boolean;
    /** Settings and Cleanup are about the whole app, so no checkout is named above them. */
    appPage: boolean;
    /** The website entry of "Open in" (see OpenIn). */
    web?: { label: string; url: string; open: () => void };
    /** The branch menu's list (see BranchMenu). */
    branchList?: Snippet<[{ status: CheckoutStatus; close: () => void }]>;
    onSwitch: () => void;
    onFetch: () => void;
    onCompare: () => void;
    onSync: (action: HeaderSync) => void;
    onStop: () => void;
    onSettings: () => void;
    onCommands: () => void;
  } = $props();

  let trigger: HTMLButtonElement | undefined = $state();
  let handoff: ReturnType<typeof OpenIn> | undefined = $state();
  let branchMenu: ReturnType<typeof BranchMenu> | undefined = $state();

  export function focus() {
    trigger?.focus();
  }

  export function branches() {
    branchMenu?.show();
  }

  export function openIn() {
    handoff?.show();
  }
</script>

<header class={['toolbar', { 'integrated-toolbar': integrated }]}>
  {#if target && !appPage}
    <div class="crumb">
      <button class="chip checkout-trigger" bind:this={trigger} aria-haspopup="dialog" aria-controls="checkout-picker"
        aria-keyshortcuts="Control+P" title={t('app.switchCheckoutTitle', { path: target.checkout.path })} onclick={onSwitch}>
        <FolderGit2 />
        <b class="repo-name">{target.repository.name}{#if qualifier}{' '}<span class="qual">{t('app.inQualifier', { qualifier })}</span>{/if}</b>
        <ChevronDown />
      </button>
      <BranchMenu bind:this={branchMenu} {branch} {name} {status} busy={Boolean(running)} branches={branchList} {onFetch} {onCompare} />
      {#if target.checkout.tool}<span class="where">{toolNames[target.checkout.tool]}</span>{/if}
      {#if where}<span class="where">{where}</span>{/if}
    </div>
  {:else}
    <picture class="app-name" data-tauri-drag-region={integrated ? '' : undefined}>
      {#if theme === 'system'}
        <source media="(prefers-color-scheme: dark)" srcset={`${import.meta.env.BASE_URL}brand/inline.svg`} />
      {/if}
      <img src={`${import.meta.env.BASE_URL}brand/${theme === 'dark' ? 'inline.svg' : 'inline-light.svg'}`}
        width="120" height="22" alt="GetContext" draggable="false" />
    </picture>
  {/if}
  {#if integrated}<div class="toolbar-drag" data-tauri-drag-region aria-hidden="true"></div>{/if}

  <div class="toolbar-actions">
    {#if target && !appPage}
      <SyncControl {status} {sync} {running} {onSync} {onStop} />
      <OpenIn bind:this={handoff} checkout={target.checkout} {client} {notify} {web} />
    {/if}
    {#if firstRun}<button class="button" onclick={onSettings}><Settings2 /> {t('app.settings')}</button>{/if}
    {#if !target}<button class="button commands-trigger" aria-label={t('commands.label')} aria-haspopup="dialog" title={t('commands.title')} onclick={onCommands}>
      <Search /> <span>{t('commands.label')}</span> <kbd>Ctrl+K</kbd>
    </button>{/if}
  </div>
  {#if integrated}<WindowControls onError={(value) => notify(value)} />{/if}
</header>
