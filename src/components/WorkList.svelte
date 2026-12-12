<script lang="ts">
  import { GitBranch, Folder, MessageSquareText, Search } from '@lucide/svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { toolNames } from '../checkouts';
  import { RECENT_WORK_DAYS } from '../recent-work';
  import type { RecentWork, WorkRow } from '../recent-work';

  let { work, dirty = $bindable(false), selectedId, checking, incomplete, onRetry, writing = new Set(), onSearch, onOpen }: {
    work: RecentWork;
    dirty?: boolean;
    checking: boolean | 'paused';
    incomplete: number;
    onRetry: () => void;
    selectedId: string | undefined;
    /** Folders with a recent filesystem event, regardless of the source. */
    writing?: ReadonlySet<string>;
    onOpen: (id: string) => void;
    onSearch?: () => void;
  } = $props();

  let query = $state('');
  const terms = $derived(query.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const dense = $derived(Math.max(work.count, work.dirtyCount) > 8 || Boolean(query));
  const source = $derived(dirty ? work.uncommitted : work.groups);
  function matchesRow(row: WorkRow) {
    const text = [row.repository, row.name, row.path, row.tool && toolNames[row.tool]].join(' ').toLowerCase();
    return terms.every(term => text.includes(term));
  }
  const groups = $derived(!terms.length ? source : source.flatMap(group => {
    const rows = group.matches.filter(matchesRow);
    return rows.length ? [{ ...group, rows, matches: rows, more: [] }] : [];
  }));

  let results: HTMLDivElement;
  const matches = $derived(groups.reduce((sum, group) => sum + group.matches.length, 0));

  // Repositories whose rows past the limit are showing.
  const expanded = new SvelteSet<string>();
  const pending = $derived.by(() => {
    const visible = new Set(groups.flatMap(group =>
      (expanded.has(group.id) ? group.matches : group.rows).map(row => row.id)));
    return [...work.all.values()].filter(row => (row.noteCount || row.draft) && !visible.has(row.id) && (!terms.length || matchesRow(row)));
  });
</script>

{#snippet feedback(row: WorkRow)}
  {#if row.noteCount}
    {row.noteCount} {row.noteCount === 1 ? 'note' : 'notes'}{row.draft ? ' · ' : ''}
  {/if}
  {#if row.draft}Draft note{/if}
{/snippet}

{#snippet workRow(row: WorkRow)}
  <button
    class={['work', { unread: row.toReview > 0 }]}
    aria-current={row.id === selectedId ? 'true' : undefined}
    title={[row.tool ? toolNames[row.tool] : '', writing.has(row.id) ? 'files changed recently' : '', row.when, row.detail, row.path].filter(Boolean).join(' · ')}
    onclick={() => onOpen(row.id)}
  >
    <span class={['tool', row.letter ? row.letter.toLowerCase() : 'n']} aria-hidden="true">{#if row.letter}{row.letter}{:else}<GitBranch />{/if}</span>
    <span class="name"><span>{row.name}</span>{#if row.branchless}<span class="qual">&nbsp;· no branch</span>{/if}</span>
    {#if writing.has(row.id)}<span class="when now"><i class="writing-dot"></i>just changed</span>{:else}<span class="when">{row.when}</span>{/if}
    <span class="file-count" aria-hidden="true">{dirty ? row.uncommitted : row.toReview}</span>
    {#if row.detail}<span class="sub">{row.detail}</span>{/if}
    {#if row.tool}<span class="tool-name">{toolNames[row.tool]}</span>{/if}
    {#if row.noteCount || row.draft}
      <span class="pending"><MessageSquareText />{@render feedback(row)}</span>
    {/if}
    {#if row.revised}<span class="revised">{row.revised} changed since review</span>{/if}
    {#if row.folder}<span class="sub folder">{row.folder}</span>{/if}
  </button>
{/snippet}

<div class="work-controls">
<div class="work-filters" role="group" aria-label="Filter folders">
  <button class="count" aria-pressed={!dirty} onclick={() => { dirty = false; }}
    title={`Folders with unread changes in the last ${RECENT_WORK_DAYS} days`}>To review <span>{checking && !work.count ? '…' : work.count}</span></button>
  <button aria-pressed={dirty} onclick={() => { dirty = true; }}
    title="All folders with uncommitted changes, even after review">Uncommitted <span>{checking && !work.dirtyCount ? '…' : work.dirtyCount}</span></button>
</div>
{#if dense}
  <label class="folder-filter"><Search />
    <input type="search" aria-label="Filter recent folders" placeholder="Filter by project, folder or tool"
      spellcheck="false" bind:value={query} onkeydown={(event) => {
        if (event.isComposing) return;
        if (event.key === 'Escape' && query) {
          event.preventDefault();
          event.stopPropagation();
          query = '';
        } else if (event.key === 'Enter' && terms.length) {
          // Cancel Enter before moving focus so it cannot also activate the row.
          event.preventDefault();
          const first = pending[0] ?? groups[0]?.rows[0];
          if (matches + pending.length > 1) {
            results.querySelector<HTMLButtonElement>('.pending-list button, button.work')?.focus();
          } else if (first) onOpen(first.id);
        }
      }} />
  </label>
{/if}
</div>
<div bind:this={results} class={['work-list', { dense }]}>
  {#if groups.length}
    <p class="filter-scope">
      {terms.length ? `${matches} matching ${matches === 1 ? 'folder' : 'folders'}` : dirty ? 'Folders · all dates' : `Folders · last ${RECENT_WORK_DAYS} days`}
      <span>{dirty ? 'Local files' : 'Unread files'}</span>
    </p>
  {/if}
  {#if checking === 'paused' && (incomplete || (!groups.length && !terms.length))}
    <p class="side-note" role="status">Recent work resumes when you leave cleanup.</p>
  {:else if incomplete}
    <p class="side-note partial" role="status">
      {checking ? 'Checking folders…' : `Partial results · ${incomplete} ${incomplete === 1 ? 'folder' : 'folders'} unavailable`}
      {#if !checking}<button class="link" onclick={onRetry}>Retry</button>{/if}
    </p>
  {:else if terms.length && !groups.length && !pending.length}
    <p class="side-note" role="status">No matching folders in this list.</p>
  {:else if !groups.length && !terms.length}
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
  {#if pending.length}
    <section class="pending-list" aria-label="Notes to share">
      <h3><MessageSquareText /> Notes to share</h3>
      {#each pending as row (row.id)}
        <button aria-current={row.id === selectedId ? 'true' : undefined} title={row.path} onclick={() => onOpen(row.id)}>
          <span>{row.repository} · {row.name}{row.folder ? ' · ' + row.folder : ''}</span>
          <span>{@render feedback(row)}</span>
        </button>
      {/each}
    </section>
  {/if}
  {#each groups as group (group.id)}
    {@const main = group.main}
    <div class="work-group">
      <Folder /><span class="repo">{group.name}{#if group.qualifier}&nbsp;<span class="qual">in {group.qualifier}</span>{/if}</span>
      {#if main && !terms.length && !(expanded.has(group.id) ? group.matches : group.rows).some(row => row.id === main.id)}
        <button class="group" aria-current={main.id === selectedId ? 'true' : undefined}
          aria-label={`${group.name}${group.qualifier ? ' in ' + group.qualifier : ''} · Open main folder · ${main.label}`}
          title={`Open the main folder · ${group.path}`} onclick={() => onOpen(main.id)}>
          <GitBranch /><span>{main.label}</span>
        </button>
      {/if}
    </div>
    {#each group.rows as row (row.id)}{@render workRow(row)}{/each}
    {#if group.more.length}
      {@const revised = group.more.filter(row => row.revised).length}
      <button class="more" aria-expanded={expanded.has(group.id)} onclick={() => {
        if (!expanded.delete(group.id)) expanded.add(group.id);
      }}>
        {#if expanded.has(group.id)}Show fewer
        {:else if revised}+{group.more.length} more · <span class="revised">{revised} changed since review</span>
        {:else}+{group.more.length} more{/if}
      </button>
      {#if expanded.has(group.id)}
        {#each group.more as row (row.id)}{@render workRow(row)}{/each}
      {/if}
    {/if}
  {/each}
</div>
