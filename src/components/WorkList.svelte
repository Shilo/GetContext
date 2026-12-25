<script lang="ts">
  import { ChevronDown, ChevronRight, GitBranch, Folder, MessageSquareText, Search, Square, SquareCheckBig } from '../icons';
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { t, formatNumber } from 'whisper-i18n/svelte';
  import { toolNames } from '../checkouts';
  import { RECENT_WORK_DAYS } from '../recent-work';
  import type { RecentWork, WorkRow } from '../recent-work';

  let { work, dirty = $bindable(false), selectedId, checking, incomplete, onRetry, writing = new Set(), marking = new Set(), onMark, onSearch, onOpen, files }: {
    work: RecentWork;
    dirty?: boolean;
    checking: boolean | 'paused';
    incomplete: number;
    onRetry: () => void;
    selectedId: string | undefined;
    /** Folders with a recent filesystem event, regardless of the source. */
    writing?: ReadonlySet<string>;
    /** Folders being marked reviewed now. */
    marking?: ReadonlySet<string>;
    /** Marks every file to review in these folders. */
    onMark?: (ids: string[]) => Promise<void>;
    onOpen: (id: string) => void;
    onSearch?: () => void;
    /** The open checkout's changed files, under its row. */
    files?: Snippet;
  } = $props();

  /** The first read is not done. Later ones leave the counts standing, also a 0. */
  const loading = $derived(checking && (work.unknown > 0 || !work.all.size));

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

  // Repositories whose rows past the limit are showing.
  const expanded = new SvelteSet<string>();

  /** What "Reviewed all" takes: every folder this list has, also behind "+N more". */
  const unread = $derived(dirty || !onMark ? [] : groups.flatMap(group => group.matches).filter(row => row.toReview > 0));
  const toPush = $derived(dirty ? [] : work.toPush.filter(row => !terms.length || matchesRow(row)));
  let pushOpen = $state(false);

  async function mark(event: MouseEvent & { currentTarget: HTMLElement }, ids: string[]) {
    // The folder below moves up under the pointer, so a double click would mark that one too.
    if (event.detail > 1 || !onMark || ids.some(id => marking.has(id))) return;
    const rows = () => [...results.querySelectorAll<HTMLElement>('button.work')];
    const at = rows().findIndex(row => row.parentElement?.contains(event.currentTarget));
    await onMark(ids);
    await tick();
    // From the keyboard, the focus goes on with the folder that took its place.
    if (event.detail || !document.activeElement?.matches('body, dialog')) return;
    const left = rows();
    (left[Math.min(Math.max(at, 0), left.length - 1)] ?? results.parentElement?.querySelector<HTMLElement>('.work-filters button'))?.focus();
  }

  function markRow(event: MouseEvent & { currentTarget: HTMLElement }, id: string) {
    // A finger points at nothing before it taps, so the checkbox was not showing: this was a tap on the row.
    if (event instanceof PointerEvent && event.pointerType === 'touch') onOpen(id);
    else void mark(event, [id]);
  }

  // The open folder can have no row: it has commits only and the filter wants local edits, or it
  // is reviewed or old and was opened from the picker. Its files still need a place.
  const rowless = $derived.by(() => {
    if (!files || terms.length) return undefined;
    const shown = groups.some((group) => group.main?.id === selectedId
      || (expanded.has(group.id) ? group.matches : group.rows).some((row) => row.id === selectedId));
    return shown || !selectedId ? undefined : work.all.get(selectedId);
  });

  let results: HTMLDivElement;
  const matches = $derived(groups.reduce((sum, group) => sum + group.matches.length, 0));

  const pending = $derived.by(() => {
    const visible = new Set(groups.flatMap(group =>
      (expanded.has(group.id) ? group.matches : group.rows).map(row => row.id)));
    return [...work.all.values()].filter(row => (row.noteCount || row.draft) && !visible.has(row.id) && (!terms.length || matchesRow(row)));
  });
</script>

{#snippet feedback(row: WorkRow)}
  {#if row.noteCount}
    {t('work.notes', { count: row.noteCount })}{row.draft ? ' · ' : ''}
  {/if}
  {#if row.draft}{t('work.draftNote')}{/if}
{/snippet}

{#snippet workRow(row: WorkRow)}
  {@const finished = Boolean(row.unpushed && !row.toReview && !row.uncommitted)}
  {@const listed = row.id === selectedId && Boolean(files)}
  <!-- Always wrapped, so opening a folder keeps the focus on its row. -->
  <div class={['work-item', { listed }]}>
  <button
    class={['work', { unread: row.toReview > 0 }]}
    aria-current={row.id === selectedId ? 'true' : undefined}
    title={[row.tool ? toolNames[row.tool] : '', writing.has(row.id) ? t('work.filesChangedRecently') : '', row.when, row.detail, row.path].filter(Boolean).join(' · ')}
    onclick={() => onOpen(row.id)}
  >
    <span class={['tool', row.letter ? row.letter.toLowerCase() : 'n']} aria-hidden="true">{#if row.letter}{row.letter}{:else}<GitBranch />{/if}</span>
    <!-- The arrow wraps out of sight when the name needs the whole line. -->
    <span class="name-line">
      <span class="name"><span>{row.name}</span>{#if row.branchless}<span class="qual">&nbsp;· {t('work.noBranch')}</span>{/if}</span>
      {#if row.unpushed && !finished}<span class="unpushed" aria-hidden="true">↑{formatNumber(row.unpushed)}</span>{/if}
    </span>
    {#if writing.has(row.id)}<span class="when now"><i class="writing-dot"></i>{t('work.justChanged')}</span>{:else}<span class="when">{row.when}</span>{/if}
    <span class={['file-count', { finished }]} aria-hidden="true">{finished ? t('work.toPush') : formatNumber(dirty ? row.uncommitted : row.toReview)}</span>
    {#if row.detail}<span class="sub">{row.detail}</span>{/if}
    {#if row.tool}<span class="tool-name">{toolNames[row.tool]}</span>{/if}
    {#if row.noteCount || row.draft}
      <span class="pending"><MessageSquareText />{@render feedback(row)}</span>
    {/if}
    {#if row.revised}<span class="revised">{t('work.changedSinceReview', { count: row.revised })}</span>{/if}
    {#if row.folder}<span class="sub folder">{row.folder}</span>{/if}
  </button>
  {#if onMark && !dirty && row.toReview}
    {@const busy = marking.has(row.id)}
    {@const label = t('work.markFolder', { name: row.name, count: row.toReview, n: formatNumber(row.toReview) })}
    <button class={['row-mark', { busy }]} aria-label={label} title={label} aria-disabled={busy} onclick={(event) => markRow(event, row.id)}>
      <Square class="off" /><SquareCheckBig class="on" />
    </button>
  {/if}
  {#if listed}{@render files?.()}{/if}
  </div>
{/snippet}

<div class="work-controls">
<div class="work-filters" role="group" aria-label={t('work.filterFolders')}>
  <button class="count" aria-pressed={!dirty} onclick={() => { dirty = false; }}
    title={t('work.toReviewHint', { count: RECENT_WORK_DAYS })}>{t('work.toReview')} <span>{loading && !work.count ? '…' : formatNumber(work.count)}</span></button>
  <button aria-pressed={dirty} onclick={() => { dirty = true; }}
    title={t('work.uncommittedHint')}>{t('work.uncommitted')} <span>{loading && !work.dirtyCount ? '…' : formatNumber(work.dirtyCount)}</span></button>
</div>
{#if dense}
  <label class="folder-filter"><Search />
    <input type="search" aria-label={t('work.filterLabel')} placeholder={t('work.filterPlaceholder')}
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
  {#if rowless}
    <div class="work-item listed">
      <p class="open-folder" title={rowless.path}>{rowless.repository} · {rowless.name}</p>
      {@render files?.()}
    </div>
  {/if}
  {#if groups.length}
    <div class="filter-scope">
      {#if unread.length}
        {@const busy = unread.some(row => marking.has(row.id))}
        <button class={['mark-all', { busy }]} aria-disabled={busy} title={t('work.markAllHint', { count: unread.length, n: formatNumber(unread.length) })}
          onclick={(event) => mark(event, unread.map(row => row.id))}>
          <Square class="off" /><SquareCheckBig class="on" />
          <span>{busy ? t('work.marking') : terms.length ? t('work.markMatching', { count: unread.length, n: formatNumber(unread.length) }) : t('work.markAll')}</span>
        </button>
      {:else if terms.length}
        <span>{t('work.matchingFolders', { count: matches, n: formatNumber(matches) })}</span>
      {/if}
      <span class="range">{dirty ? t('work.allDates') : t('work.lastDays', { count: RECENT_WORK_DAYS })}</span>
    </div>
  {/if}
  {#if checking === 'paused' && (incomplete || (!groups.length && !terms.length))}
    <p class="side-note" role="status">{t('work.paused')}</p>
  {:else if incomplete}
    <p class="side-note partial" role="status">
      {checking ? t('work.checkingFolders') : t('work.partial', { count: incomplete, n: formatNumber(incomplete) })}
      {#if !checking}<button class="link" onclick={onRetry}>{t('work.retry')}</button>{/if}
    </p>
  {:else if terms.length && !groups.length && !pending.length && !toPush.length}
    <p class="side-note" role="status">{t('work.noMatches')}</p>
  {:else if !groups.length && !terms.length}
    <p class="side-note" role="status">
      {loading ? t('work.checkingYourFolders') : dirty ? t('work.noUncommitted')
        : t('work.nothingRecent', { count: RECENT_WORK_DAYS })}
      {#if !loading && !dirty && work.dirtyCount}
        <button class="link" onclick={() => { dirty = true; }}>{t('work.seeUncommitted')}</button>
      {/if}
      {#if !loading && onSearch}
        <button class="link" onclick={onSearch}>{t('work.searchAll')}</button>
      {/if}
    </p>
  {/if}
  {#if pending.length}
    <section class="pending-list" aria-label={t('work.notesToShare')}>
      <h3><MessageSquareText /> {t('work.notesToShare')}</h3>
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
      <Folder /><span class="repo">{group.name}{#if group.qualifier}&nbsp;<span class="qual">{t('work.inFolder', { folder: group.qualifier })}</span>{/if}</span>
      {#if main && !terms.length && !(expanded.has(group.id) ? group.matches : group.rows).some(row => row.id === main.id)}
        <button class="group" aria-current={main.id === selectedId ? 'true' : undefined}
          aria-label={group.qualifier
            ? t('work.openMainLabelIn', { name: group.name, folder: group.qualifier, branch: main.label })
            : t('work.openMainLabel', { name: group.name, branch: main.label })}
          title={t('work.openMainTitle', { path: group.path })} onclick={() => onOpen(main.id)}>
          <GitBranch /><span>{main.label}</span>
        </button>
      {/if}
    </div>
    {#if main && main.id === selectedId && files && !terms.length && !(expanded.has(group.id) ? group.matches : group.rows).some(row => row.id === main.id)}
      <div class="work-item listed">{@render files()}</div>
    {/if}
    {#each group.rows as row (row.id)}{@render workRow(row)}{/each}
    {#if group.more.length}
      {@const revised = group.more.filter(row => row.revised).length}
      <button class="more" aria-expanded={expanded.has(group.id)} onclick={() => {
        if (!expanded.delete(group.id)) expanded.add(group.id);
      }}>
        {#if expanded.has(group.id)}{t('work.showFewer')}
        {:else if revised}{t('work.more', { count: group.more.length, n: formatNumber(group.more.length) })} · <span class="revised">{t('work.changedSinceReview', { count: revised })}</span>
        {:else}{t('work.more', { count: group.more.length, n: formatNumber(group.more.length) })}{/if}
      </button>
      {#if expanded.has(group.id)}
        {#each group.more as row (row.id)}{@render workRow(row)}{/each}
      {/if}
    {/if}
  {/each}
  {#if toPush.length}
    {@const open = pushOpen || terms.length > 0}
    <section class="to-push" aria-label={t('work.toPush')}>
      <button class="more" aria-expanded={open} title={t('work.toPushHint')} onclick={() => { pushOpen = !open; }}>
        {#if open}<ChevronDown />{:else}<ChevronRight />{/if}{t('work.foldersToPush', { count: toPush.length, n: formatNumber(toPush.length) })}
      </button>
      {#if open}
        {#each toPush as row (row.id)}
          <button class="push-row" aria-current={row.id === selectedId ? 'true' : undefined} title={[row.when, row.detail, row.path].filter(Boolean).join(' · ')} onclick={() => onOpen(row.id)}>
            <span>{row.repository} · {row.name}{row.folder ? ' · ' + row.folder : ''}</span>
            <span aria-label={t('work.unpushedCount', { count: row.unpushed, n: formatNumber(row.unpushed) })}>↑{formatNumber(row.unpushed)}</span>
          </button>
        {/each}
      {/if}
    </section>
  {/if}
</div>
