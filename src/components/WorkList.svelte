<script lang="ts">
  import { GitBranch } from '@lucide/svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { toolNames } from '../checkouts';
  import type { RecentWork, WorkRow } from '../recent-work';

  let { work, selectedId, writing = new Set(), onOpen }: {
    work: RecentWork;
    selectedId: string | undefined;
    /** Folders whose files changed in the last moments: an agent is still writing. */
    writing?: ReadonlySet<string>;
    onOpen: (id: string) => void;
  } = $props();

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
    <span class={['tool', row.letter ? row.letter.toLowerCase() : 'n']} aria-hidden="true">{row.letter}</span>
    <span class="name">{row.name}</span>
    {#if writing.has(row.id)}<span class="when now"><i class="writing-dot"></i>writing now</span>{:else}<span class="when">{row.when}</span>{/if}
    {#if row.detail}<span class="sub">{row.detail}</span>{/if}
  </button>
{/snippet}

<div class="work-list">
  {#each work.groups as group (group.id)}
    {@const main = group.main}
    <button
      class="group"
      aria-current={main && main.id === selectedId && !group.rows.some((row) => row.id === selectedId) ? 'true' : undefined}
      title={`Open the main folder · ${group.path}`}
      disabled={!main}
      onclick={() => { if (main) onOpen(main.id); }}
    >
      <span class="repo">{group.name}{#if group.qualifier}{' '}<span class="qual">in {group.qualifier}</span>{/if}</span>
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
