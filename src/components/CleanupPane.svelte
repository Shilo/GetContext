<script lang="ts">
  import { ArrowLeft, ChevronRight, FolderPlus, HardDrive, History, RefreshCw, Search, ShieldCheck, SlidersHorizontal } from '@lucide/svelte';
  import { onMount, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import type { RootFolder } from '../client';
  import {
    canSelect, createCleanupClient, formatBytes, measured, sections,
    type Drive, type Issue, type Item, type Progress, type Review, type ScanOutcome,
  } from '../cleanup-client';
  import CleanupDialog from './CleanupDialog.svelte';
  import CleanupList from './CleanupList.svelte';

  let { onBack, onReview, roots, onAdd, onRefresh, discoveryBusy, selectedCheckout }: {
    onBack: () => void;
    onReview: (checkout: string) => void;
    roots: RootFolder[];
    onAdd: () => Promise<void>;
    onRefresh: () => Promise<void>;
    discoveryBusy: boolean;
    selectedCheckout?: string;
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
  let waiting = $state(true);
  let discovering = $state(false);
  let stopping = $state(false);
  let preparing = $state(false);
  let dialog = $state.raw<{ review?: Review }>();
  let scannedCheckout = $state<string>();
  let active: ReturnType<typeof client.scan> | undefined;
  let disposed = false;
  let revision = 0;
  let page: HTMLElement;
  let title: HTMLHeadingElement;
  let scopeOpen = $state(false);
  let search = $state<HTMLInputElement>();

  const scanning = $derived(waiting || discovering || !!progress);
  const changed = $derived(!scanning && scannedCheckout !== selectedCheckout);
  const disabled = $derived(scanning || changed || preparing || outcome !== 'complete');
  const groups = $derived(sections(items, query));
  const totals = $derived(measured(items));
  const hidden = $derived(selected.size - groups.eligible.filter((item) => selected.has(item.id)).length);
  const report: Record<ScanOutcome, string> = {
    complete: 'Scan complete',
    cancelled: 'Scan stopped. Scan again to enable cleanup.',
    time_limit: 'Time limit reached. These results are incomplete.',
    entry_limit: 'File limit reached. These results are incomplete.',
    protection_unverified: 'Some protections could not be checked. Cleanup is unavailable.',
  };

  onMount(() => {
    title.focus();
    return () => {
      disposed = true;
      revision++;
      if (active) void active.cancel().catch(() => {});
    };
  });

  // The first discovery pass populates the native catalog. A later watcher
  // refresh must never replace a selection or the review in front of the user.
  $effect(() => {
    if (waiting && !discoveryBusy) untrack(start);
  });

  function start() {
    if (active || disposed) return;
    const run = ++revision;
    const received: Item[] = [];
    const skipped: Issue[] = [];
    selected.clear();
    items = [];
    measuredSoFar = 0;
    issues = [];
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
          issues = skipped;
          outcome = update.outcome;
          progress = undefined;
          active = undefined;
          break;
      }
    }, selectedCheckout, matchSessions);
    if (progress) active = operation;
    void operation.done.catch((cause) => {
      if (run !== revision || disposed) return;
      error = typeof cause === 'string' ? cause : 'Couldn’t scan local projects. Try again.';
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
      measuredSoFar = 0;
      issues = [];
      error = '';
      try { await action(); }
      catch {
        error = 'Couldn’t refresh the project folders. Try again.';
        return;
      } finally { discovering = false; }
    }
    if (!disposed) start();
  }

  async function stop() {
    stopping = true;
    try { await active?.cancel(); }
    catch { error = 'Couldn’t stop the scan. You can still go back.'; stopping = false; }
  }

  function toggle(rows: Item[], value: boolean) {
    if (disabled) return;
    for (const row of rows) {
      if (!canSelect(row)) continue;
      if (value) selected.add(row.id);
      else selected.delete(row.id);
    }
  }

  async function prepare() {
    if (disabled || !selected.size) return;
    preparing = true;
    error = '';
    try {
      const review = await client.prepare([...selected]);
      if (disposed) {
        void client.dismiss(review.token).catch(() => {});
        return;
      }
      if (changed || review.items.length !== selected.size || review.items.some((item) => !selected.has(item.id))) {
        void client.dismiss(review.token).catch(() => {});
        throw new Error('Selection changed');
      }
      dialog = { review };
    } catch (cause) {
      error = typeof cause === 'string' ? cause : 'The selection changed. Scan again.';
      page.scrollTop = 0;
    } finally { preparing = false; }
  }

  function closeDialog(hasChanges: boolean) {
    dialog = undefined;
    if (hasChanges) void refresh(onRefresh);
  }
</script>

<section class="cleanup" aria-labelledby="cleanup-title" bind:this={page}>
  <div class="content">
    <div class="toolbar-row">
      <button class="button" onclick={onBack}><ArrowLeft /> Back</button>
      <button class="button" onclick={() => { dialog = {}; }} disabled={scanning || preparing}><History /> Cleanup history</button>
    </div>
    <div class="page-title">
      <h1 id="cleanup-title" tabindex="-1" bind:this={title}>Free up space</h1>
      {#if scanning}
        <button class="button bordered" disabled={waiting || discovering || stopping} onclick={stop}>{stopping ? 'Stopping…' : 'Stop scan'}</button>
      {:else}
        <button class="button bordered" disabled={preparing || discoveryBusy} onclick={() => refresh(onRefresh)}><RefreshCw /> Scan again</button>
      {/if}
    </div>
    <div class="scope-row">
      <span role="status">
        {#if waiting || discovering}Finding repositories…
        {:else if progress?.phase === 'folders'}Checked {progress.count} folders…
        {:else if progress}Checking {progress.phase} · {progress.count} of {repositories} repositories…
        {:else if outcome}{outcome === 'complete' && issues.length ? 'Scan finished with gaps' : report[outcome]} · {repositories} {repositories === 1 ? 'repository' : 'repositories'}
        {/if}
      </span>
      <button class="button" aria-expanded={scopeOpen} onclick={() => { scopeOpen = !scopeOpen; }}>
        <SlidersHorizontal /> Scan locations
      </button>
    </div>
    <details class="scope" bind:open={scopeOpen}>
      <summary>Scan locations</summary>
      <div class="scope-body">
        <h2>Repository folders</h2>
        {#each roots as root (root.id)}<p class="folder">{root.path}</p>
        {:else}<p>Add a folder to include all the Git projects inside it.</p>{/each}
        <button class="button bordered" disabled={scanning || preparing} onclick={() => refresh(onAdd)}><FolderPlus /> Add folder</button>
        <p>Added folders stay in Settings. This scan includes registered worktrees and standard locations for Claude, Codex, T3 Code, Cursor, Grok and OpenCode. It skips unrelated folders on your drives.</p>
        <label class="opt-in"><input type="checkbox" checked={matchSessions} disabled={scanning || preparing} onchange={(event) => {
          matchSessions = event.currentTarget.checked;
          void refresh();
        }} /> Look for Codex thread IDs during this visit</label>
        <p>Reads a local ownership record for registered Codex worktrees. Chat text stays private. Thread IDs are never saved here.</p>
      </div>
    </details>
    {#if error}<p class="warning" role="alert">{error}</p>{/if}
    {#if changed}<p class="warning" role="status">The open checkout changed. Scan again before selecting anything.</p>{/if}
    {#if issues.length}
      <details class="skipped">
        <summary><ChevronRight /> {issues.length} {issues.length === 1 ? 'check' : 'checks'} skipped</summary>
        {#each issues as issue (issue)}<p><bdi>{issue.path}</bdi> · {issue.message}</p>{/each}
      </details>
    {/if}
    {#if drives.length || scanning || totals.count}
      <div class="storage">
        {#each drives as disk (disk.drive)}
          <div class="drive">
            <HardDrive aria-hidden="true" />
            <strong>{disk.drive}</strong>
            <meter min="0" max={disk.total} value={disk.total - disk.available} aria-label={`Used space on ${disk.drive}`}></meter>
            <span><strong>{formatBytes(disk.available)}</strong> free of {formatBytes(disk.total)}</span>
          </div>
        {/each}
        {#if scanning}
          <p>{#if measuredSoFar}<strong>{formatBytes(measuredSoFar)}</strong> measured so far.{:else}Reading local Git and file information.{/if} Nothing changes during a scan.</p>
        {:else if totals.count}
          <p><strong>{formatBytes(totals.bytes)}</strong> measured in {totals.count} {totals.count === 1 ? 'folder' : 'folders'}{totals.partial || outcome !== 'complete' ? ' so far' : ''}. Actual savings may be smaller.</p>
        {/if}
      </div>
    {/if}

    {#if !scanning && outcome}
      {#if items.length}
        <label class="search">
          <Search aria-hidden="true" />
          <input type="search" placeholder="Find a project, branch, path or tool" aria-label="Search cleanup results" bind:value={query} bind:this={search} />
        </label>
      {/if}

      {#if outcome === 'complete' && !groups.eligible.length}
        <div class="empty">
          <ShieldCheck aria-hidden="true" />
          <div>
            <h2>{query ? 'No matching cleanup actions' : 'Nothing ready to clean up'}</h2>
            <p>{query ? 'Try another search or check the protected results below.' : 'Only verified items can be selected. Projects and uncertain files stay in place.'}</p>
            {#if !roots.length}<button class="button bordered" onclick={() => refresh(onAdd)} disabled={preparing}><FolderPlus /> Add folder</button>{/if}
          </div>
        </div>
      {/if}

      {#each groups.groups as group (group.kind)}
        {@const count = group.rows.filter((row) => selected.has(row.id)).length}
        <section class="action" aria-label={group.title}>
          <div class="group-heading">
            <h2>{group.title} <span>{group.rows.length}</span></h2>
            <span class="explanation">{group.note}</span>
            <label>
              <input type="checkbox" disabled={disabled} checked={count === group.rows.length} indeterminate={count > 0 && count < group.rows.length}
                aria-label={`Select all ${group.rows.length} matching ${group.kind} items`}
                onchange={(event) => toggle(group.rows, event.currentTarget.checked)} />
              {query ? 'Select matches' : 'Select all'}
            </label>
          </div>
          <CleanupList rows={group.rows} {selected} {toggle} {onReview} {disabled} />
        </section>
      {/each}

      {#if groups.kept.length}
        <div class="protected">
          <h2><ShieldCheck /> Kept out of cleanup</h2>
          {#each groups.kept as group (group.title)}
            {@const size = measured(group.rows)}
            <details open={!!query.trim()}>
              <summary><ChevronRight /> {group.title} <span>{#if size.count}{size.partial ? '≥ ' : ''}{formatBytes(size.bytes)} · {/if}{group.rows.length}</span></summary>
              <CleanupList rows={group.rows} {selected} {toggle} {onReview} {disabled} />
            </details>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
  {#if selected.size}
    <div class="selection">
      <div>
        <strong aria-live="polite">{selected.size} selected</strong>
        {#if hidden > 0}<button class="button" onclick={() => { query = ''; search?.focus(); }}>{hidden} hidden by search</button>{/if}
        <span class="grow"></span>
        <button class="button" disabled={preparing} onclick={() => selected.clear()}>Clear</button>
        <button class="button primary" disabled={disabled} onclick={prepare}>Review {selected.size} selected</button>
      </div>
    </div>
  {/if}
</section>
{#if dialog}
  <CleanupDialog {client} review={dialog.review} onDone={closeDialog} selectionChanged={changed} {selectedCheckout} />
{/if}

<style>
  .cleanup { height: 100%; overflow-y: auto; container-type: inline-size; display: flex; flex-direction: column; background: var(--editor); }
  .content, .selection > div { width: min(100%, 916px); margin-inline: auto; padding-inline: clamp(16px, 5cqi, 48px); }
  .content { flex: 1; padding-block: 15px 32px; }
  .toolbar-row, .page-title, .scope-row, .group-heading, .selection > div, .drive, .group-heading label, .protected h2, summary, .opt-in, .search, .empty { display: flex; align-items: center; gap: 8px; }
  .toolbar-row, .page-title, .scope-row { justify-content: space-between; flex-wrap: wrap; }
  .toolbar-row { margin: 0 -10px 16px; }
  .toolbar-row button, .scope-row, .scope-row button, .storage, .group-heading label, .explanation, .scope-body, .empty p { font-size: 13px; color: var(--muted); }
  .scope-row { margin-right: -10px; }
  .scope-row button[aria-expanded=true], .selection .button:not(.primary):first-of-type { color: var(--accent); }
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
  .search { background: var(--surface); border: 1px solid var(--line); padding: 0 12px; border-radius: 6px; color: var(--muted); }
  .search:focus-within { outline: 2px solid var(--accent); outline-offset: -1px; }
  .search input { border: none; width: 100%; min-width: 0; color: var(--label); background: transparent; padding: 8px 0; outline: none; caret-color: var(--accent); }
  .search input::placeholder { color: var(--muted); }
  .group-heading { flex-wrap: wrap; gap: 3px 12px; margin: 21px 0 8px; }
  h2 span { color: var(--muted); font-size: 14px; font-weight: 500; margin-left: 4px; }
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
  .selection { position: sticky; bottom: 0; background: var(--surface); border-top: 1px solid var(--line); }
  .selection > div { min-height: 64px; padding-block: 10px; flex-wrap: wrap; }
  .grow { flex: 1; }
  @container (width < 640px) {
    .explanation { flex-basis: 100%; order: 3; }
    .group-heading label { padding-right: 0; }
  }
  @container (width < 440px) {
    h1 { font-size: 21px; }
    .selection > div { gap: 4px; }
    .group-heading h2 { font-size: 15px; }
    .drive { flex-wrap: wrap; }
    .drive span { flex-basis: 100%; }
    .scope-row { gap: 0 6px; margin-top: 8px; }
    .scope-row button { margin-left: -10px; }
  }
</style>
