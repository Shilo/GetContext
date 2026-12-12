<script lang="ts">
  import { GitBranch, GitFork } from '@lucide/svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { toolNames } from '../checkouts';
  import { RECENT_WORK_DAYS } from '../recent-work';
  import type { RecentWork, WorkRow } from '../recent-work';

  let { work, selectedId, checking, incomplete, onRetry, writing = new Set(), onSearch, onOpen }: {
    work: RecentWork;
    checking: boolean;
    incomplete: number;
    onRetry: () => void;
    selectedId: string | undefined;
    /** Folders whose files changed in the last moments: an agent is still writing. */
    writing?: ReadonlySet<string>;
    onOpen: (id: string) => void;
    onSearch?: () => void;
  } = $props();

  let dirty = $state(false);
  const groups = $derived(dirty ? work.uncommitted : work.groups);

  // Repositories whose rows past the limit are showing.
  const expanded = new SvelteSet<string>();
</script>

{#snippet workRow(row: WorkRow)}
  <button
    class={['work', { unread: row.toReview > 0 }]}
    aria-current={row.id === selectedId ? 'true' : undefined}
    title={[row.tool ? toolNames[row.tool] : '', writing.has(row.id) ? 'writing here now' : '', row.path].filter(Boolean).join(' · ')}
    onclick={() => onOpen(row.id)}
  >
    <span class={['tool', row.letter ? row.letter.toLowerCase() : 'n']} aria-hidden="true">{#if row.letter}{row.letter}{:else}<GitBranch />{/if}</span>
    <span class="name">{row.name}{#if row.branchless}<span class="qual">{' · no branch'}</span>{/if}</span>
    {#if writing.has(row.id)}<span class="when now"><i class="writing-dot"></i>writing now</span>{:else}<span class="when">{row.when}</span>{/if}
    {#if row.detail}<span class="sub">{row.detail}</span>{/if}
    {#if row.tool}<span class="tool-name">{toolNames[row.tool]}</span>{/if}
    {#if row.revised}<span class="revised">{row.revised} changed since review</span>{/if}
    {#if row.folder}<span class="sub folder">{row.folder}</span>{/if}
  </button>
{/snippet}

<div class="work-filters" role="group" aria-label="Filter folders">
  <button class="count" aria-pressed={!dirty} onclick={() => { dirty = false; }}
    title={`Folders with unread changes in the last ${RECENT_WORK_DAYS} days`}>To review <span>{work.count}</span></button>
  <button aria-pressed={dirty} onclick={() => { dirty = true; }}
    title="All folders with uncommitted changes, even after review">Uncommitted <span>{work.dirtyCount}</span></button>
</div>
<div class="work-list">
  {#if groups.length}
    <p class="filter-scope">{dirty ? 'All folders with local edits' : `Folders active in the last ${RECENT_WORK_DAYS} days`}</p>
  {/if}
  {#if incomplete}
    <p class="side-note partial" role="status">
      {checking ? 'Checking folders…' : `Partial results · ${incomplete} ${incomplete === 1 ? 'folder' : 'folders'} unavailable`}
      {#if !checking}<button class="link" onclick={onRetry}>Retry</button>{/if}
    </p>
  {:else if !groups.length}
    <p class="side-note" role="status">
      {checking ? 'Checking your folders…' : dirty ? 'No uncommitted changes found.'
        : `Nothing to review from the last ${RECENT_WORK_DAYS} days.`}
      {#if !checking && !dirty && work.dirtyCount}
        <button class="link" onclick={() => { dirty = true; }}>See uncommitted files</button>
      {/if}
      {#if !checking && onSearch}
        <button class="link" onclick={onSearch}>Search all repositories…</button>
      {/if}
    </p>
  {/if}
  {#each groups as group (group.id)}
    {@const main = group.main}
    <button
      class="group"
      aria-current={main && main.id === selectedId && !group.rows.some((row) => row.id === selectedId) ? 'true' : undefined}
      title={`Open the main folder · ${group.path}`}
      disabled={!main}
      onclick={() => { if (main) onOpen(main.id); }}
    >
      <GitFork /><span class="repo">{group.name}{#if group.qualifier}{' '}<span class="qual">in {group.qualifier}</span>{/if}</span>
      {#if main}<span class="main"><GitBranch /><span>{main.label}</span></span>{/if}
    </button>
    {#each group.rows as row (row.id)}{@render workRow(row)}{/each}
    {#if group.more.length}
      <button class="more" aria-expanded={expanded.has(group.id)} onclick={() => {
        if (!expanded.delete(group.id)) expanded.add(group.id);
      }}>
        {expanded.has(group.id) ? 'Show fewer' : `+${group.more.length} more with changes`}
      </button>
      {#if expanded.has(group.id)}
        {#each group.more as row (row.id)}{@render workRow(row)}{/each}
      {/if}
    {/if}
  {/each}
</div>
