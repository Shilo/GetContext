<script lang="ts">
  import { ArrowLeft, ChevronRight, FolderPlus, HardDrive, History, RefreshCw, Search, ShieldCheck, SlidersHorizontal } from '@lucide/svelte';
  import { onMount, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { RootFolder } from '../client';
  import {
    canSelect, createCleanupClient, formatBytes, measured, parts, reviewLabel, sameSelection, sections, slot, targetDrive,
    type ActionKind, type Drive, type Issue, type Item, type Progress, type Review, type ScanOutcome,
  } from '../cleanup-client';
  import CleanupDialog from './CleanupDialog.svelte';
  import CleanupList from './CleanupList.svelte';

  let { onBack, onReview, roots, onAdd, onRefresh, discoveryBusy, readsBusy, discoveryIssues, selectedCheckout, draftCheckouts }: {
    onBack: () => void;
    onReview: (checkout: string) => void;
    roots: RootFolder[];
    onAdd: () => Promise<void>;
    onRefresh: () => Promise<void>;
    discoveryBusy: boolean;
    readsBusy: boolean;
    discoveryIssues: Issue[];
    selectedCheckout?: string;
    draftCheckouts: string[];
  } = $props();

  const client = createCleanupClient();
  const selected = new SvelteSet<string>();
  let items = $state.raw<Item[]>([]);
  let drives = $state.raw<Drive[]>([]);
  let issues = $state.raw<Issue[]>([]);
  let progress = $state.raw<Progress>();
  let measuredSoFar = $state(0);
  let repositories = $state(0);
  let outcome = $state<ScanOutcome>();
  let matchSessions = $state(false);
  let error = $state('');
  let query = $state('');
  let drive = $state('');
  let selectedOnly = $state(false);
  let skipping = $state(false);
  let waiting = $state(true);
  let discovering = $state(false);
  let stopping = $state(false);
  let preparing = $state(false);
  let dialog = $state.raw<{ review?: Review }>();
  let scannedCheckout = $state<string>();
  let active: ReturnType<typeof client.scan> | undefined;
  let releaseScan: (() => Promise<void>) | undefined;
  let disposed = false;
  let revision = 0;
  let page: HTMLElement;
  let title: HTMLHeadingElement;
  let scopeOpen = $state(false);
  let search = $state<HTMLInputElement>();
  let opener: HTMLElement | undefined;

  const scanning = $derived(waiting || discovering || !!progress);
  const changed = $derived(!scanning && scannedCheckout !== selectedCheckout);
  const disabled = $derived(scanning || changed || preparing || outcome !== 'complete');
  const driveNames = $derived([...new Set([...drives.map((d) => d.drive), ...items.map(targetDrive)].filter(Boolean))].sort());
  const scoped = $derived(drive ? items.filter((row) => targetDrive(row) === drive) : items);
  const groups = $derived(sections(selectedOnly ? scoped.filter((row) => selected.has(row.id)) : scoped, query));
  const filtered = $derived(!!query.trim());
  const totals = $derived(measured(scoped));
  const folderBytes = $derived(groups.storage.reduce((sum, row) => sum + (row.bytes ?? 0), 0));
  const bothFolders = $derived(groups.groups.filter((g) => g.kind !== 'branch').length > 1);
  const hidden = $derived(selected.size - groups.eligible.filter((item) => selected.has(item.id)).length);
  const report: Record<ScanOutcome, WhisperKey> = {
    complete: 'cleanup.outcomes.complete',
    cancelled: 'cleanup.outcomes.cancelled',
    time_limit: 'cleanup.outcomes.timeLimit',
    entry_limit: 'cleanup.outcomes.entryLimit',
    protection_unverified: 'cleanup.outcomes.protectionUnverified',
  };
  const checking: Record<Exclude<Progress['phase'], 'folders'>, WhisperKey> = {
    repositories: 'cleanup.status.checkingRepositories', branches: 'cleanup.status.checkingBranches',
  };
  const kindButtons: Record<ActionKind, WhisperKey> = {
    build: 'cleanup.quick.builds', branch: 'cleanup.quick.branches', worktree: 'cleanup.quick.worktrees',
  };
  const plural = (count: number) => ({ count, n: formatNumber(count) });
  /** A message with markup around its {size} value: the sentence stays whole. */
  const sized = (key: WhisperKey, vars: Record<string, unknown> = {}) => parts(t(key, { ...vars, size: slot }));

  onMount(() => {
    title.focus();
    return () => {
      disposed = true;
      revision++;
      if (releaseScan) void releaseScan().catch(() => {});
    };
  });

  // The first discovery pass populates the native catalog. A later watcher
  // refresh must never replace a selection or the review in front of the user.
  $effect(() => {
    if (waiting && !discoveryBusy && !readsBusy) untrack(start);
  });

  function start() {
    if (active || disposed) return;
    const run = ++revision;
    const received: Item[] = [];
    const skipped: Issue[] = [...discoveryIssues];
    selected.clear();
    selectedOnly = false;
    skipping = false;
    items = [];
    drives = [];
    repositories = 0;
    measuredSoFar = 0;
    issues = [...skipped];
    outcome = undefined;
    waiting = false;
    stopping = false;
    query = '';
    error = '';
    scannedCheckout = selectedCheckout;
    progress = { phase: 'repositories', count: 0 };
    const operation = client.scan((update) => {
      if (run !== revision || disposed || !progress) return;
      switch (update.event) {
        case 'scope':
          drives = update.drives;
          repositories = update.repositories;
          break;
        case 'progress':
          progress = update;
          break;
        case 'issue':
          skipped.push(update);
          if (skipped.length <= 20 || skipped.length % 20 === 0) issues = [...skipped];
          break;
        case 'checkout':
          received.push(update.item, ...update.builds);
          measuredSoFar += update.item.bytes ?? 0;
          progress = { phase: 'folders', count: progress.count + 1 };
          break;
        case 'branches':
          received.push(...update.items);
          break;
        case 'finished':
          items = received;
          if (drive && !driveNames.includes(drive)) drive = '';
          issues = skipped;
          outcome = stopping ? 'cancelled' : update.outcome;
          progress = undefined;
          active = undefined;
          break;
      }
    }, selectedCheckout, matchSessions, draftCheckouts);
    releaseScan = operation.cancel;
    if (progress) active = operation;
    void operation.done.catch((cause) => {
      if (run !== revision || disposed) return;
      error = typeof cause === 'string' ? cause : t('cleanup.errors.scan');
      progress = undefined;
      active = undefined;
    });
  }

  async function refresh(action?: () => Promise<void>) {
    if (scanning || preparing) return;
    scopeOpen = false;
    selected.clear();
    page.scrollTop = 0;
    if (action) {
      discovering = true;
      outcome = undefined;
      items = [];
      drives = [];
      measuredSoFar = 0;
      issues = [];
      error = '';
      try { await action(); }
      catch {
        error = t('cleanup.errors.refresh');
        return;
      } finally { discovering = false; }
    }
    if (!disposed) start();
  }

  async function stop() {
    stopping = true;
    try { await active?.cancel(); }
    catch { error = t('cleanup.errors.stop'); stopping = false; }
  }

  async function skipBranches() {
    skipping = true;
    try { await active?.skipBranches(); }
    catch { error = t('cleanup.errors.skipBranches'); skipping = false; }
  }

  function showSelected(only: boolean) {
    query = '';
    selectedOnly = only;
    search?.focus();
    search?.scrollIntoView({ block: 'nearest' });
  }

  function toggle(rows: Item[], value: boolean) {
    if (disabled) return;
    for (const row of rows) {
      if (!canSelect(row)) continue;
      if (value) selected.add(row.id);
      else selected.delete(row.id);
    }
    if (!selected.size && selectedOnly) showSelected(false);
  }

  // A shortcut uses only the current matches. A manual selection can include
  // hidden items, so it owns the toolbar until it is cleared.
  async function prepare(source: HTMLElement, rows?: Item[]) {
    if (disabled || dialog || (rows && selected.size)) return;
    const ids = rows ? rows.map((item) => item.id) : [...selected];
    if (!ids.length) return;
    opener = source;
    preparing = true;
    error = '';
    try {
      const review = await client.prepare(ids);
      if (disposed) {
        void client.dismiss(review.token).catch(() => {});
        return;
      }
      if (changed || !sameSelection(ids, review.items)) {
        void client.dismiss(review.token).catch(() => {});
        throw new Error('Selection changed');
      }
      dialog = { review };
    } catch (cause) {
      error = typeof cause === 'string' ? cause : t('cleanup.errors.selectionChanged');
      page.scrollTop = 0;
    } finally { preparing = false; }
  }

  async function closeDialog(hasChanges: boolean, edit = false) {
    const rows = dialog?.review?.items;
    dialog = undefined;
    const previous = opener;
    opener = undefined;
    if (hasChanges) {
      title.focus();
      void refresh(onRefresh);
    } else if (edit && rows && !disabled) {
      toggle(rows, true);
      await tick();
      showSelected(true);
    } else {
      await tick();
      if (previous?.isConnected && !previous.matches(':disabled')) previous.focus();
      else if (previous) title.focus();
    }
  }
</script>

<section class="cleanup" aria-labelledby="cleanup-title" bind:this={page}>
  <div class="content">
    <div class="page-title">
      <div class="title-group">
        <button class="button" aria-label={t('cleanup.back')} title={t('cleanup.back')} onclick={onBack}><ArrowLeft /></button>
        <h1 id="cleanup-title" tabindex="-1" bind:this={title}>{t('cleanup.title')}</h1>
      </div>
      <button class="button" onclick={(event) => { opener = event.currentTarget; dialog = {}; }} disabled={scanning || preparing}><History /> {t('cleanup.historyButton')}</button>
      {#if scanning}
        <div class="progress-actions">
          {#if progress?.phase === 'branches'}
            <button class="button" disabled={stopping || skipping} onclick={skipBranches}>{skipping ? t('cleanup.finishing') : t('cleanup.skipBranches')}</button>
          {/if}
          <button class="button bordered" disabled={waiting || discovering || stopping} onclick={stop}>{stopping ? t('cleanup.stopping') : t('cleanup.stopScan')}</button>
        </div>
      {:else}
        <button class="button bordered" title={t('cleanup.scanAgain')} aria-label={t('cleanup.scanAgain')} disabled={preparing || discoveryBusy} onclick={() => refresh(onRefresh)}><RefreshCw /></button>
      {/if}
    </div>
    <div class="scope-row">
      <span role="status">
        {#if waiting && readsBusy}{t('cleanup.status.finishingChecks')}
        {:else if waiting || discovering}{t('cleanup.status.finding')}
        {:else if progress?.phase === 'folders'}{t('cleanup.status.checkedFolders', plural(progress.count))}
        {:else if progress}{t(checking[progress.phase], { ...plural(repositories), done: formatNumber(progress.count) })}
        {:else if outcome}{t('cleanup.status.outcome', { ...plural(repositories), status: outcome === 'complete' && issues.length ? t('cleanup.outcomes.gaps') : t(report[outcome]) })}
        {/if}
      </span>
      <button class="button" aria-expanded={scopeOpen} onclick={() => { scopeOpen = !scopeOpen; }}>
        <SlidersHorizontal /> {t('cleanup.scope.title')}
      </button>
    </div>
    <details class="scope" bind:open={scopeOpen}>
      <summary>{t('cleanup.scope.title')}</summary>
      <div class="scope-body">
        <h2>{t('cleanup.scope.folders')}</h2>
        {#each roots as root (root.id)}<p class="folder">{root.path}</p>
        {:else}<p>{t('cleanup.scope.noFolders')}</p>{/each}
        <button class="button bordered" disabled={scanning || preparing} onclick={() => refresh(onAdd)}><FolderPlus /> {t('cleanup.addFolder')}</button>
        <p>{t('cleanup.scope.locations')}</p>
        <label class="opt-in"><input type="checkbox" checked={matchSessions} disabled={scanning || preparing} onchange={(event) => {
          matchSessions = event.currentTarget.checked;
          void refresh();
        }} /> {t('cleanup.scope.matchSessions')}</label>
        <p>{t('cleanup.scope.matchSessionsNote')}</p>
      </div>
    </details>
    {#if error}<p class="warning" role="alert">{error}</p>{/if}
    {#if changed}<p class="warning" role="status">{t('cleanup.checkoutChanged')}</p>{/if}
    {#if issues.length}
      <details class="skipped">
        <summary><ChevronRight /> {t('cleanup.skippedChecks', plural(issues.length))}</summary>
        {#each issues as issue (issue)}<p><bdi>{issue.path}</bdi> · {issue.message}</p>{/each}
      </details>
    {/if}
    {#if drives.length || scanning || totals.count}
      <div class="storage">
        {#each drives.filter((disk) => scanning || !drive || disk.drive === drive) as disk (disk.drive)}
          {@const [before, after] = sized('cleanup.storage.free', { total: formatBytes(disk.total) })}
          <div class="drive">
            <HardDrive aria-hidden="true" />
            <strong>{disk.drive}</strong>
            <meter min="0" max={disk.total} value={disk.total - disk.available} aria-label={t('cleanup.storage.used', { drive: disk.drive })}></meter>
            <span>{before}<strong>{formatBytes(disk.available)}</strong>{after}</span>
          </div>
        {/each}
        {#if scanning}
          {@const [before, after] = sized('cleanup.storage.measuredSoFar')}
          <p>{#if measuredSoFar}{before}<strong>{formatBytes(measuredSoFar)}</strong>{after}{:else}{t('cleanup.storage.reading')}{/if} {t('cleanup.storage.noChanges')}</p>
        {:else if totals.count}
          {@const [before, after] = sized(totals.partial || outcome !== 'complete' ? 'cleanup.storage.measuredInSoFar' : 'cleanup.storage.measuredIn', plural(totals.count))}
          {@const [eligibleBefore, eligibleAfter] = sized(selectedOnly ? 'cleanup.storage.selected' : filtered ? 'cleanup.storage.eligibleMatches' : 'cleanup.storage.eligible')}
          <p>{before}<strong>{formatBytes(totals.bytes)}</strong>{after}
            {#if outcome === 'complete' && !changed && groups.storage.length}
              {eligibleBefore}<strong>{formatBytes(folderBytes)}</strong>{eligibleAfter}
            {/if}
          </p>
        {/if}
      </div>
    {/if}

    {#if !scanning && outcome}
      {#if items.length}
        <div class="filters">
          <label class="search">
            <Search aria-hidden="true" />
            <input type="search" placeholder={t('cleanup.search.placeholder')} aria-label={t('cleanup.search.label')} readonly={preparing}
              oninput={() => { selectedOnly = false; }} bind:value={query} bind:this={search} />
          </label>
          {#if driveNames.length > 1}
            <select aria-label={t('cleanup.drives.label')} title={t('cleanup.drives.title')} value={drive} disabled={preparing}
              onchange={(event) => { drive = event.currentTarget.value; selected.clear(); selectedOnly = false; }}>
              <option value="">{t('cleanup.drives.all')}</option>
              {#each driveNames as name (name)}<option value={name}>{t('cleanup.drives.drive', { name })}</option>{/each}
            </select>
          {/if}
        </div>
      {/if}

      <div class={['review-bar selection', { 'empty-selection': !selected.size }]}>
        <strong aria-live="polite" aria-atomic="true">{t('cleanup.selection.count', plural(selected.size))}</strong>
        {#if selected.size}
          <button class="button reveal" disabled={preparing} onclick={() => showSelected(!selectedOnly)}>
            {hidden > 0
              ? t(selectedOnly ? 'cleanup.selection.showAllHidden' : 'cleanup.selection.showSelectedHidden', plural(hidden))
              : t(selectedOnly ? 'cleanup.selection.showAll' : 'cleanup.selection.showSelected')}
          </button>
          <button class="button clear" disabled={preparing} onclick={() => { selected.clear(); selectedOnly = false; search?.focus(); }}>{t('cleanup.selection.clear')}</button>
          <button class="button primary" disabled={disabled} onclick={(event) => prepare(event.currentTarget)}>{t('cleanup.selection.review', plural(selected.size))}</button>
        {/if}
      </div>
      {#if !selected.size && outcome === 'complete' && !changed && groups.eligible.length}
        <div class="review-bar quick" role="group" aria-label={filtered ? t('cleanup.quick.labelMatches') : t('cleanup.quick.label')}>
          {#if groups.groups.length > 1}
            <span>{filtered ? t('cleanup.quick.byTypeMatches') : t('cleanup.quick.byType')}</span>
            {#each groups.groups as group (group.kind)}
              <button class="button bordered" disabled={disabled} aria-label={reviewLabel(group.kind, group.rows.length, filtered)}
                onclick={(event) => prepare(event.currentTarget, group.rows)}>
                {t(kindButtons[group.kind])} <span>{formatNumber(group.rows.length)}</span>
              </button>
            {/each}
            {#if bothFolders}
              <button class="button primary" disabled={disabled} onclick={(event) => prepare(event.currentTarget, groups.storage)}>
                {t(filtered ? 'cleanup.quick.foldersMatching' : 'cleanup.quick.folders', plural(groups.storage.length))}
              </button>
            {/if}
          {:else}
            <span>{t('cleanup.quick.confirmNote')}</span>
            <button class="button primary" disabled={disabled} onclick={(event) => prepare(event.currentTarget, groups.eligible)}>
              {reviewLabel(groups.groups[0].kind, groups.eligible.length, filtered)}
            </button>
          {/if}
        </div>
      {/if}

      {#if outcome === 'complete' && !groups.eligible.length}
        <div class="empty">
          <ShieldCheck aria-hidden="true" />
          <div>
            <h2>{filtered ? t('cleanup.empty.noMatches') : issues.length ? t('cleanup.empty.noEligible') : t('cleanup.empty.nothing')}</h2>
            <p>{filtered ? t('cleanup.empty.noMatchesNote') : issues.length ? t('cleanup.empty.noEligibleNote') : t('cleanup.empty.nothingNote')}</p>
            {#if !roots.length}<button class="button bordered" onclick={() => refresh(onAdd)} disabled={preparing}><FolderPlus /> {t('cleanup.addFolder')}</button>{/if}
          </div>
        </div>
      {/if}

      {#each groups.groups as group (group.kind)}
        {@const count = group.rows.filter((row) => selected.has(row.id)).length}
        {@const selectAll = group.rows.length === 1 ? t('cleanup.selectAll.single')
          : t(filtered ? 'cleanup.selectAll.matches' : 'cleanup.selectAll.many', plural(group.rows.length))}
        <section class="action" aria-label={group.title}>
          <div class="group-heading">
            <h2>{group.title}</h2>
            <span class="explanation">{group.note}</span>
            {#if outcome === 'complete' && !changed}
              <label>
                <input type="checkbox" disabled={disabled} checked={count === group.rows.length} indeterminate={count > 0 && count < group.rows.length}
                  aria-label={t('cleanup.selectAll.label', { action: selectAll, group: group.title })}
                  onchange={(event) => toggle(group.rows, event.currentTarget.checked)} />
                {selectAll}
              </label>
            {/if}
          </div>
          <CleanupList rows={group.rows} {selected} {toggle} {onReview} {disabled} {selectedOnly} />
        </section>
      {/each}

      {#if groups.kept.length}
        <div class="protected">
          <h2><ShieldCheck /> {t('cleanup.kept.title')}</h2>
          {#each groups.kept as group (group.title)}
            {@const size = measured(group.rows)}
            <details open={!!query.trim()}>
              <summary><ChevronRight /> {group.title} <span>{#if size.count}{size.partial ? t('cleanup.atLeast', { size: formatBytes(size.bytes) }) : formatBytes(size.bytes)} · {/if}{formatNumber(group.rows.length)}</span></summary>
              <CleanupList rows={group.rows} {selected} {toggle} {onReview} {disabled} />
            </details>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
</section>
{#if dialog}
  <CleanupDialog {client} review={dialog.review} onDone={closeDialog} selectionChanged={changed} {selectedCheckout} />
{/if}

<style>
  .cleanup { height: 100%; overflow-y: auto; container-type: inline-size; display: flex; flex-direction: column; background: var(--editor); scroll-padding-block-start: 96px; }
  .content { width: min(100%, 916px); margin-inline: auto; padding-inline: clamp(16px, 5cqi, 48px); }
  .content { flex: 1; padding-block: 15px 32px; }
  .title-group, .page-title, .scope-row, .group-heading, .review-bar, .drive, .group-heading label, .protected h2, summary, .opt-in, .search, .empty { display: flex; align-items: center; gap: 8px; }
  .page-title, .scope-row { justify-content: space-between; flex-wrap: wrap; }
  .title-group { margin: 0 auto 0 -10px; }
  .page-title > .button, .scope-row, .scope-row button, .storage, .group-heading label, .explanation, .scope-body, .empty p { font-size: 13px; color: var(--muted); }
  .scope-row { margin-right: -10px; }
  .scope-row button[aria-expanded=true], .reveal { color: var(--accent); }
  h1 { font-size: 26px; outline: none; }
  h2 { font-size: 16px; letter-spacing: -.015em; color: var(--label); }
  .scope summary { display: none; }
  .scope-body { padding: 16px 0; border-top: 1px solid var(--line); }
  .scope-body button, .empty button { margin-block: 10px; }
  .scope-body p { max-width: 74ch; overflow-wrap: anywhere; margin-top: 5px; }
  .opt-in { margin-top: 16px; font-weight: 600; color: var(--label); }
  .storage { padding: 13px 0; border-block: 1px solid var(--line); margin-block: 12px 18px; }
  .drive { font-variant-numeric: tabular-nums; gap: 10px; }
  .drive + .drive, .drive + p { margin-top: 9px; }
  .drive :global(svg), .protected h2 :global(svg), .search :global(svg) { width: 17px; height: 17px; flex: none; }
  .drive strong, .storage p strong { color: var(--label); font-weight: 600; }
  meter { flex: 1; min-width: 32px; height: 8px; border: none; background: none; }
  meter::-webkit-meter-bar { height: 8px; border: 0; background: var(--hover); border-radius: 3px; }
  meter::-webkit-meter-optimum-value { background: var(--muted); border-radius: 3px; }
  .filters, .progress-actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .filters select, .search { background: var(--surface); border: 1px solid var(--field); padding: 0 12px; border-radius: 6px; color: var(--muted); }
  .filters select { min-height: 36px; color: var(--label); cursor: pointer; }
  .search { flex: 1 1 240px; min-width: 0; }
  .search:focus-within { outline: 2px solid var(--accent); outline-offset: -1px; }
  .search input { border: none; width: 100%; min-width: 0; color: var(--label); background: transparent; padding: 8px 0; outline: none; caret-color: var(--accent); }
  .search input::placeholder { color: var(--muted); }
  .group-heading { flex-wrap: wrap; gap: 3px 12px; margin: 21px 0 8px; }
  .group-heading label { margin-left: auto; min-height: 30px; padding-right: 10px; }
  input[type=checkbox] { width: 16px; height: 16px; margin: 0; flex: none; }
  label, input[type=checkbox] { cursor: pointer; }
  .protected { margin-top: 28px; }
  .protected h2 { margin-bottom: 11px; }
  .protected h2 :global(svg) { color: var(--muted); }
  .protected details { border-top: 1px solid var(--line); }
  summary { list-style: none; padding: 11px 9px; cursor: pointer; }
  summary:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  summary:hover { background: var(--surface); }
  summary span { margin-left: auto; color: var(--muted); font-variant-numeric: tabular-nums; }
  summary :global(svg) { width: 15px; height: 15px; }
  details[open] > summary :global(svg) { transform: rotate(90deg); }
  .empty { align-items: flex-start; gap: 12px; margin-block: 24px; }
  .empty :global(svg) { flex: none; width: 22px; color: var(--muted); }
  .empty p { margin-top: 4px; }
  .warning, .skipped { color: var(--changed); font-size: 13px; margin-top: 8px; background: var(--changed-bg); border-radius: 6px; overflow-wrap: anywhere; }
  .warning, .skipped p { padding: 10px 12px; }
  .review-bar { padding-block: 12px; border-bottom: 1px solid var(--line); flex-wrap: wrap; }
  .quick span { font-size: 13px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .quick > span { margin-right: 4px; }
  .quick .primary, .clear { margin-left: auto; }
  .selection { position: sticky; top: 0; background: var(--editor); z-index: 1; }
  /* Keep the live count mounted so the first selection is announced. */
  .empty-selection { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); padding: 0; border: 0; }
  @container (width < 640px) {
    .explanation { flex-basis: 100%; order: 3; }
    .group-heading label { padding-right: 0; }
    .quick > span { flex-basis: 100%; }
    .review-bar { gap: 6px; }
    .review-bar .button { font-size: 13px; padding-inline: 7px; }
  }
  @container (width < 440px) {
    h1 { font-size: 21px; }
    .selection { gap: 4px; }
    .quick .primary, .filters select { width: 100%; justify-content: center; }
    .group-heading h2 { font-size: 15px; }
    .drive { flex-wrap: wrap; }
    .drive span { flex-basis: 100%; }
    .scope-row { gap: 0 6px; margin-top: 8px; }
    .scope-row button { margin-left: -10px; }
  }
</style>
