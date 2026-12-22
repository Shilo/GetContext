<script lang="ts">
  // The branch name in the header, as a button with a menu under it.
  import { ChevronDown, GitBranch } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import { t } from 'whisper-i18n/svelte';
  import type { CheckoutStatus } from '../client';
  import ActionMenu from './ActionMenu.svelte';

  let { branch, name, status, busy, branches, onFetch, onCompare }: {
    /** Null on no branch; `name` then says what the work is called. */
    branch: string | null;
    name: string;
    /** Undefined until the checkout was read. */
    status: CheckoutStatus | undefined;
    /** A write runs in this checkout, so nothing here may start another. */
    busy: boolean;
    /**
     * The list of branches, above the entries below: a search field, rows as
     * `button.menu-item`, "New branch…". It is created each time the menu
     * opens, so it can read when it mounts. The menu puts the focus on its
     * first button; a search field takes it with an attachment. Call `close`
     * before switching. `status` is the one on screen: send its head and
     * branch along with every write.
     */
    branches?: Snippet<[{ status: CheckoutStatus; close: () => void }]>;
    onFetch: () => void;
    onCompare: () => void;
  } = $props();

  let menu: ReturnType<typeof ActionMenu>;
  let trigger: HTMLButtonElement;
  let expanded = $state(false);
  // Keep the full branch name, with a quieter prefix.
  const slash = $derived(branch ? branch.indexOf('/') + 1 : 0);

  export function show() {
    expanded = true;
    menu.show(trigger);
  }
</script>

<button class="chip branch-trigger" bind:this={trigger} aria-haspopup="dialog" aria-controls="branch-menu" aria-expanded={expanded}
  title={t('branch.menuTitle', { branch: name })} onclick={show}>
  <GitBranch />
  <span class="branch">{#if slash}<span class="prefix">{name.slice(0, slash)}</span>{/if}{name.slice(slash)}</span>
  {#if !branch}<span class="detached">{t('app.noBranch')}</span>{/if}
  <ChevronDown />
</button>

<ActionMenu bind:this={menu} id="branch-menu" label={t('branch.menu')} width={340} onClose={() => { expanded = false; }}>
  {#snippet children(close)}
    {#if status}{@render branches?.({ status, close })}{/if}
    <button class="menu-item" disabled={!status?.head} onclick={() => { close(); onCompare(); }}><span>{t('branch.compare')}</span></button>
    <button class="menu-item" disabled={!status?.hasRemote || busy} onclick={() => { close(); onFetch(); }}><span>{t('commands.fetch')}</span></button>
    {#if status && !status.hasRemote}<p class="hint">{t('branch.noRemote')}</p>{/if}
  {/snippet}
</ActionMenu>
