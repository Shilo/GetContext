<script lang="ts">
  // The open review's files, under its row in the sidebar: what changed, what
  // is left to review, and where the page is. A click goes there.
  import { Check } from '../icons';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import { folderHints, toRead } from '../review-page';
  import type { Entry, PageOutline } from '../review-page';
  import type { PageStatus } from '../review-client';

  let { outline }: { outline: PageOutline } = $props();

  const kinds: Partial<Record<PageStatus, WhisperKey>> = {
    added: 'review.outline.new', deleted: 'review.file.kind.deleted',
    renamed: 'review.file.kind.renamed', copied: 'review.file.kind.copied', conflict: 'review.file.kind.conflict',
  };

  const files = $derived(outline.groups.flatMap((group) => group.files));
  const reviewed = $derived(files.filter((item) => !toRead(item.file)).length);
  const hints = $derived(folderHints(files));
  let list = $state<HTMLElement>();
  // One Tab stop for the whole list: the file being read. The arrows move inside it.
  const stop = $derived(files.some((item) => item.key === outline.current) ? outline.current : files[0]?.key);

  function moveFocus(event: KeyboardEvent) {
    if (!list || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    const rows = [...list.querySelectorAll('button')];
    const at = rows.indexOf(event.currentTarget as HTMLButtonElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: rows.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    rows[to]?.focus();
  }

  // The page scrolls, and the list follows, without moving the rest of the sidebar.
  $effect(() => {
    const row = outline.current && list?.querySelector<HTMLElement>('[aria-current]');
    if (!list || !row) return;
    const above = row.offsetTop - list.scrollTop - 28;
    const below = above + 56 + row.offsetHeight - list.clientHeight;
    if (above < 0) list.scrollTop += above;
    else if (below > 0) list.scrollTop += below;
  });
</script>

{#snippet row(item: Entry)}
  {@const changed = item.file.state === 'changedSinceSeen'}
  {@const seen = !toRead(item.file)}
  {@const kind = kinds[item.file.status]}
  {@const hint = hints.get(item.key)}
  <button class={['changed-file', { seen }]} aria-current={item.key === outline.current ? 'true' : undefined} title={item.path}
    tabindex={item.key === stop ? 0 : -1} onkeydown={moveFocus} onclick={() => outline.choose(item.key)}>
    <span class="state">{#if seen}<Check aria-label={t('review.outline.reviewedMark')} />{:else if changed}<i></i>{/if}</span>
    <span class="name">{item.name}</span>{#if hint}<small>{hint}</small>{/if}
    <span class="gap"></span>
    {#if changed}<span class="kind changed">{t('review.outline.changed')}</span>
    {:else if kind && !seen}<span class="kind" data-kind={item.file.status}>{t(kind)}</span>{/if}
  </button>
{/snippet}

<nav class="changed-files" aria-label={t('review.outline.title')}>
  {#if files.length}
    <div class="progress">
      <progress max={files.length} value={reviewed} aria-label={t('review.outline.progress')}></progress>
      <span>{t('review.outline.reviewed', { reviewed: formatNumber(reviewed), total: formatNumber(files.length) })}</span>
    </div>
  {/if}
  <div class="list" bind:this={list}>
    {#each outline.groups as group (group.key)}
      {#if outline.groups.length > 1}<h3 title={group.title}>{group.title}</h3>{/if}
      {#each group.files as item (item.key)}{@render row(item)}{/each}
      {#if group.generated.length}
        {@const here = group.generated.some(({ key }) => key === outline.current)}
        <button class="changed-file seen" aria-current={here ? 'true' : undefined} tabindex={files.length || group !== outline.groups[0] ? -1 : 0} onkeydown={moveFocus}
          onclick={() => outline.choose(group.generated[0].key)}>
          <span class="state"></span>
          <span class="name">{t('review.generated.count', { count: group.generated.length, n: formatNumber(group.generated.length) })}</span>
        </button>
      {/if}
    {/each}
  </div>
</nav>

<style>
  .changed-files { padding: 0 6px 6px; }
  .progress { display: flex; align-items: center; gap: 10px; padding: 0 4px 6px 32px; font-size: 12px; line-height: 18px; color: var(--ink2); }
  progress { flex: 1; min-width: 24px; height: 4px; border: 0; }
  progress::-webkit-progress-bar { background: var(--rule); border-radius: 2px; }
  progress::-webkit-progress-value { background: var(--accent); border-radius: 2px; }
  /* A long review scrolls in its own space, so the other folders stay in sight. */
  .list { position: relative; max-height: 46vh; overflow-y: auto; scrollbar-width: thin; }
  h3 { margin: 0; padding: 8px 4px 2px 10px; font-size: 13px; font-weight: 600; line-height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .changed-file { display: flex; align-items: center; gap: 6px; width: 100%; min-height: 26px; padding: 3px 8px 3px 6px; font-size: 13px; line-height: 20px; }
  .changed-file:hover { background: var(--row-hover); }
  .changed-file[aria-current] { background: var(--selected); box-shadow: inset 3px 0 var(--accent); color: var(--selected-label); }
  .state { flex: none; display: grid; place-items: center; width: 16px; }
  .state :global(svg) { width: 14px; height: 14px; color: var(--ink2); }
  .state i { width: 7px; height: 7px; border-radius: 50%; background: var(--amber); }
  /* A long name gives way before the folder that tells two of them apart. */
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .seen:not([aria-current]) .name { color: var(--ink2); }
  small { flex: 0 1 auto; max-width: 50%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--ink2); }
  .gap { flex: 1; }
  .kind { flex: none; font-size: 12px; color: var(--ink2); }
  .kind[data-kind="added"] { color: var(--add-text); }
  .kind[data-kind="deleted"] { color: var(--remove-text); }
  .kind[data-kind="conflict"], .kind.changed { color: var(--amber-text); }
</style>
