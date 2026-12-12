<script lang="ts">
  import { Check, FileDiff, MessageSquareText, Search } from '@lucide/svelte';
  import { plural, toRead } from '../review-page';
  import type { Section } from '../review-page';

  let { list, current, base, tool, onChoose, popup = false }: {
    list: Section[];
    current: string | undefined;
    base: string | null;
    tool: string;
    onChoose: (key: string) => void;
    popup?: boolean;
  } = $props();

  let query = $state('');
  const files = $derived(list.flatMap(section => section.files));
  const generated = $derived(list.reduce((sum, section) => sum + section.generated.length, 0));
  const reviewed = $derived(files.filter(item => !toRead(item.file)).length);
  const needle = $derived(query.trim().toLowerCase());
  const matches = $derived(list.map(section => ({
    ...section,
    entries: [...section.files, ...section.generated].filter(item => item.path.toLowerCase().includes(needle)),
  })).filter(section => section.entries.length));
</script>

<div class="outline">
  <div class="summary">
    <div class="total"><FileDiff /> Changes <span>{plural(files.length + generated, 'file')}</span></div>
    <div class="scope" title={base ?? undefined}>{base ? `Compared with ${base}` : 'Local edits and recent commits'}</div>
    {#if files.length}
      <progress max={files.length} value={reviewed} aria-label="Review progress"></progress>
      <p>{reviewed} of {files.length} reviewed{generated ? ` · ${generated} generated` : ''}</p>
    {:else}
      <p>Generated files only</p>
    {/if}
  </div>
  {#if popup || files.length + generated > 8}
    <label><Search /><input type="search" placeholder="Find a changed file" aria-label="Find a changed file" bind:value={query}
      onkeydown={(event) => {
        if (event.key !== 'Enter' || event.isComposing || !matches.length) return;
        // Focus moves to the file's fold button. Do not activate it with the same Enter.
        event.preventDefault();
        onChoose(matches[0].entries[0].key);
      }} /></label>
  {/if}
  <div class="entries">
    {#each matches as section (section.key)}
      <h2 title={section.title}>{section.title}</h2>
      {#each section.entries as item (item.key)}
        {@const changed = item.file.state === 'changedSinceSeen' && !item.file.generated}
        <button class={{ changed }} aria-current={item.key === current ? 'true' : undefined} title={item.path}
          onclick={() => onChoose(item.key)}>
          <span class="name"><b>{item.name}</b>{#if item.directory}<small>{item.directory}</small>{/if}</span>
          {#if item.file.generated}<span>Generated</span>
          {:else if !toRead(item.file)}<Check aria-label="Reviewed" />
          {:else if changed}<span>{popup ? 'Changed since you read it' : 'Revised'}</span>
          {:else}<span class="kind" data-kind={item.file.status}>{item.file.status === 'added' ? 'New' : item.file.status}</span>{/if}
        </button>
      {/each}
    {:else}
      <p role="status">No matching files</p>
    {/each}
  </div>
  <div class="hint">{#if popup}<kbd>J</kbd> <kbd>K</kbd> next and previous file{:else}<MessageSquareText /> Click a line to leave a note for {tool}.{/if}</div>
</div>

<style>
  .outline { display: flex; flex-direction: column; min-height: 0; max-height: inherit; font: 13px/1.45 var(--ui); color: var(--ink2); }
  .summary { padding: 18px 18px 8px; }
  .total { display: flex; align-items: center; gap: 7px; font-size: 15px; font-weight: 600; color: var(--ink); }
  .total span { margin-left: auto; color: var(--ink2); font-size: 13px; font-weight: 400; }
  .outline :global(svg) { width: 16px; height: 16px; flex: none; }
  .scope, h2, .name b, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .scope { margin: 5px 0 12px; }
  progress { display: block; width: 100%; height: 4px; border: none; margin-bottom: 6px; }
  progress::-webkit-progress-bar { background: var(--rule); border-radius: 2px; }
  progress::-webkit-progress-value { background: var(--focus); border-radius: 2px; }
  label { display: flex; align-items: center; gap: 7px; margin: 6px 14px; padding-inline: 8px; border: 1px solid var(--rule); border-radius: 6px; background: var(--editor); }
  input { min-width: 0; flex: 1; height: 32px; background: transparent; border: none; color: var(--ink); }
  input::placeholder { color: var(--ink2); }
  .entries { min-height: 0; overflow-y: auto; padding: 0 8px 12px; scrollbar-width: thin; }
  h2 { margin: 14px 10px 5px; font-size: 13px; color: var(--ink); }
  button { width: 100%; display: flex; align-items: center; gap: 12px; padding: 7px 10px; text-align: left; background: transparent; border: none; border-radius: 6px; font-size: 12px; }
  button:hover { background: var(--row-hover); }
  button[aria-current] { background: var(--selected); }
  .name { display: flex; align-items: baseline; gap: 8px; min-width: 0; flex: 1; }
  .name b { color: var(--ink); font-size: 13px; font-weight: 500; flex-shrink: 0; max-width: 80%; }
  small { font-size: 12px; }
  .kind { text-transform: capitalize; }
  .changed, .kind[data-kind="conflict"] { color: var(--amber-text); }
  .kind[data-kind="added"] { color: var(--add-text); }
  .kind[data-kind="deleted"] { color: var(--remove-text); }
  .hint { display: flex; gap: 7px; align-items: flex-start; border-top: 1px solid var(--rule); margin: 0 16px; padding: 14px 2px; }
  .hint :global(svg) { margin-top: 2px; }
</style>
