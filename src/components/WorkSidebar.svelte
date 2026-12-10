<script lang="ts">
  import { ChevronDown, ChevronRight, Folder, PanelLeft, Settings2 } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import WorkList from './WorkList.svelte';
  import { toolNames } from '../checkouts';
  import { RECENT_WORK_DAYS, holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, selectedId, selectedRepositoryId, checking, settingsOpen, writing, onOpen, onHide, onSettings }: {
    work: RecentWork;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    selectedRepositoryId: string | undefined;
    checking: boolean;
    settingsOpen: boolean;
    onOpen: (id: string) => void;
    onHide: () => void;
    onSettings: () => void;
  } = $props();

  // While the pointer is over the list, rows stay where they are. What they
  // say still updates, and new work joins when the pointer leaves.
  let held = $state.raw<RecentWork>();
  let olderOpen = $state(false);
  let quietOpen = $state(false);
  const shown = $derived(held?.groups.length ? holdOrder(held, work) : work);
</script>

<aside class="side" aria-label="Recent work">
  <div class="side-head">
    <h2>Recent work</h2>
    <span class="count">{shown.count} to review</span>
    <span class="grow"></span>
    <button class="icon" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+\)" onclick={onHide}><PanelLeft /></button>
  </div>
  <div
    class="side-scroll"
    role="presentation"
    onpointerenter={() => { held = untrack(() => shown); }}
    onpointerleave={() => { held = undefined; }}
  >
    {#if shown.groups.length}
      <WorkList work={shown} {selectedId} {writing} {onOpen} />
    {:else}
      <p class="side-note" role="status">
        {checking ? 'Checking your folders…' : `Nothing to review from the last ${RECENT_WORK_DAYS} days.`}
      </p>
    {/if}
    {#if shown.older.length || shown.quiet.length}
      <div class="folds">
        {#if shown.older.length}
          <button class="fold-row" aria-expanded={olderOpen} onclick={() => { olderOpen = !olderOpen; }}>
            {#if olderOpen}<ChevronDown />{:else}<ChevronRight />{/if}
            <span>Older uncommitted work</span><span class="n">{shown.older.length}</span>
          </button>
          {#if olderOpen}
            {#each shown.older as row (row.id)}
              <button
                class={['work', { unread: row.toReview > 0 }]}
                aria-current={row.id === selectedId ? 'true' : undefined}
                title={[row.tool ? toolNames[row.tool] : '', row.path].filter(Boolean).join(' · ')}
                onclick={() => onOpen(row.id)}
              >
                <span class={['tool', row.letter ? row.letter.toLowerCase() : 'n']} aria-hidden="true">{row.letter}</span>
                <span class="name">{row.repository} · {row.name}</span>
                <span class="when">{row.when}</span>
                {#if row.detail}<span class="sub">{row.detail}</span>{/if}
              </button>
            {/each}
          {/if}
        {/if}
        {#if shown.quiet.length}
          <button class="fold-row" aria-expanded={quietOpen} onclick={() => { quietOpen = !quietOpen; }}>
            {#if quietOpen}<ChevronDown />{:else}<ChevronRight />{/if}
            <span>Other repositories</span><span class="n">{shown.quiet.length}</span>
          </button>
          {#if quietOpen}
            {#each shown.quiet as repository (repository.id)}
              {@const checkoutId = repository.checkoutId}
              <button
                class="work plain"
                aria-current={repository.id === selectedRepositoryId ? 'true' : undefined}
                title={repository.path}
                disabled={!checkoutId}
                onclick={() => { if (checkoutId) onOpen(checkoutId); }}
              >
                <Folder />
                <span class="name">{repository.qualifier ? `${repository.name} (in ${repository.qualifier})` : repository.name}</span>
                <span class="when">{repository.available ? repository.when : 'unavailable'}</span>
              </button>
            {/each}
          {/if}
        {/if}
      </div>
    {/if}
  </div>
  <div class="side-foot">
    <button class="button" aria-current={settingsOpen ? 'page' : undefined} onclick={onSettings}><Settings2 /> Settings</button>
  </div>
</aside>
