<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { Check, CircleAlert, Undo2 } from '@lucide/svelte';
  import { trash } from '../platform';
  import {
    actions, formatBytes, label, name, nouns, type ActionKind,
    type Receipt, type Review, type ResultRow, type createCleanupClient,
  } from '../cleanup-client';

  let { client, review, onDone, selectionChanged, selectedCheckout }: {
    client: ReturnType<typeof createCleanupClient>;
    review?: Review;
    selectionChanged: boolean;
    selectedCheckout?: string;
    onDone: (changed: boolean, edit?: boolean) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let cancelButton = $state<HTMLButtonElement>();
  let heading: HTMLHeadingElement;
  let active: ReturnType<typeof client.apply> | undefined;
  let phase = $state<'review' | 'running' | 'receipt' | 'history' | 'restore'>('review');
  let busy = $state(false);
  let stopping = $state(false);
  let changed = $state(false);
  let error = $state('');
  let results = $state.raw<ResultRow[]>([]);
  let records = $state.raw<Receipt[]>([]);
  let target = $state.raw<Receipt>();
  let more = $state(false);

  const groups = $derived((['build', 'branch', 'worktree'] as ActionKind[]).map((kind) => ({
    ...actions[kind], kind, rows: review?.items.filter((row) => row.kind === kind) ?? [],
  })).filter((g) => g.rows.length));
  const deletesBranches = $derived(groups.some((g) => g.kind === 'branch'));
  const removesTrees = $derived(groups.some((g) => g.kind === 'worktree'));
  const removing = $derived(deletesBranches || removesTrees);
  const success = $derived(results.filter((r) => r.ok).length);
  const resultById = $derived(new Map(results.map((row) => [row.id, row])));
  const total = $derived(review?.items.length ?? 0);
  const confirmLabel = $derived(groups.length === 3 ? 'Compress files, delete branches and remove worktrees'
    : groups.length === 2 ? deletesBranches && removesTrees ? 'Delete branches and remove worktrees'
      : deletesBranches ? 'Compress files and delete branches' : 'Compress files and remove worktrees'
    : groups[0]?.kind === 'branch' ? `Delete ${total} local ${total === 1 ? 'branch' : 'branches'}`
    : groups[0]?.kind === 'worktree' ? `Remove ${total} ${total === 1 ? 'worktree' : 'worktrees'}`
    : 'Compress files');
  const states = { completed: 'Completed', restored: 'Branch restored', partial: 'Partly completed · check the project', stopped: 'Stopped · check the project', unconfirmed: 'Outcome unknown · check the project' };

  onMount(() => {
    if (!review) {
      phase = 'history';
      void loadHistory();
    }
    dialog.showModal();
    cancelButton?.focus();
    return () => {
      if (active) void active.cancel().catch(() => {});
      if (review && phase === 'review') void client.dismiss(review.token).catch(() => {});
    };
  });

  $effect(() => {
    if (selectionChanged && phase === 'running') void untrack(stop);
  });

  function message(cause: unknown) {
    return typeof cause === 'string' ? cause : 'Couldn’t confirm the outcome. Check the project and scan again.';
  }

  async function loadHistory() {
    busy = true;
    error = '';
    try {
      const page = await client.history(records.length);
      more = page.length === 50;
      records = [...records, ...page];
    } catch (cause) { error = message(cause); }
    finally { busy = false; }
  }

  async function apply() {
    if (!review || phase !== 'review' || selectionChanged) return;
    phase = 'running';
    changed = true;
    await tick();
    heading.focus();
    try {
      if (selectionChanged) throw 'The active checkout changed. Scan again.';
      const operation = client.apply(review.token, (row) => {
        if (phase === 'running') results = [...results, row];
      }, selectedCheckout);
      active = operation;
      results = await operation.done;
    } catch (cause) { error = message(cause); }
    finally {
      active = undefined;
      phase = 'receipt';
      await tick();
      heading.focus();
    }
  }

  async function stop() {
    if (!active) return;
    stopping = true;
    try { await active.cancel(); }
    catch { error = 'Couldn’t stop the batch. Wait for the current action to finish.'; stopping = false; }
  }

  async function restore() {
    if (!target || busy) return;
    busy = true;
    changed = true;
    try {
      await client.restore(target.id);
      records = records.map((item) => item.id === target?.id ? { ...item, state: 'restored' } : item);
      phase = 'history';
      await tick();
      heading.focus();
    } catch (cause) { error = message(cause); }
    finally { busy = false; }
  }

  function close(edit = false) {
    if (phase === 'running' || (phase === 'restore' && busy)) return;
    if (phase === 'restore') {
      phase = 'history';
      error = '';
      void tick().then(() => heading.focus());
      return;
    }
    dialog.close();
    onDone(changed, edit);
  }
</script>

<dialog bind:this={dialog} aria-labelledby="cleanup-action-title" aria-describedby={phase === 'review' ? 'review-summary' : undefined}
  oncancel={(event) => { event.preventDefault(); close(); }}>
  <div class="layout">
    <div class="title">
      <h2 id="cleanup-action-title" tabindex="-1" bind:this={heading}>
        {#if phase === 'history'}Cleanup history
        {:else if phase === 'restore'}Recreate this local branch?
        {:else if phase === 'review'}Review cleanup
        {:else if phase === 'running'}Checking and applying changes
        {:else if success === total}Cleanup complete
        {:else}Cleanup stopped{/if}
      </h2>
      {#if phase === 'review'}
        <div id="review-summary">
          {#if groups.length > 1}
            <p class="overview">{groups.map((group) => `${group.title} (${group.rows.length})`).join(' · ')}</p>
          {/if}
          {#if removing}
            <p class="risk">
              {#if removesTrees}Worktree folders bypass the {trash}. Their branches stay.{/if}
              {#if deletesBranches}Deleting a branch erases the record of where it pointed (its reflog).{/if}
            </p>
          {/if}
          <p>Each item is checked again. If one fails, completed changes stay and later items are skipped.</p>
        </div>
      {:else if phase === 'history'}<p>Saved locally. Restore recreates the branch name at its saved commit.</p>
      {:else if phase === 'running' || phase === 'receipt'}
        <p role="status">{success} of {total} completed{phase === 'receipt' && total > results.length && !error ? ` · ${total - results.length} skipped` : ''}</p>
      {/if}
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll the full list of affected paths.) -->
    <div class="scroll" role="region" aria-label="Cleanup details" tabindex="0">
      {#if phase === 'history'}
        {#each records as record (record.id)}
          <div class="record">
            <strong>{nouns[record.kind]} · <bdi>{label(record)}</bdi></strong>
            <p>{new Date(record.at * 1000).toLocaleString()} · {states[record.state]}</p>
            <bdi class="location">{record.path}</bdi>
            {#if record.oid}<code>{record.oid}</code>{/if}
            {#if record.detail}<p>{record.detail}</p>
            {:else if record.kind === 'worktree' && record.state === 'unconfirmed'}
              <p>Check the working folder and its Git registration before retrying. Keep any remaining files. The branch was left in place.</p>
            {/if}
            {#if record.kind === 'branch' && ['completed', 'unconfirmed'].includes(record.state)}
              <button class="button bordered" onclick={async () => {
                target = record; phase = 'restore'; error = ''; await tick(); cancelButton?.focus();
              }}><Undo2 /> Restore branch</button>
            {/if}
          </div>
        {:else}
          {#if !error}<p>{busy ? 'Loading history…' : 'No cleanup actions yet.'}</p>{/if}
        {/each}
        {#if more}<button class="button" disabled={busy} onclick={loadHistory}>Show older actions</button>{/if}
      {:else if phase === 'restore' && target}
        <strong>{target.branch}</strong>
        <bdi class="location">{target.path}</bdi>
        <code>{target.oid}</code>
        <p>The name must still be available and the commit must remain on the primary branch. The old reflog won’t return.</p>
      {:else if phase === 'review'}
        {#each groups as group (group.kind)}
          <section>
            <h3>{group.title} · {group.rows.length}</h3>
            <p>{group.consequence}</p>
            {#each group.rows as row (row.id)}
              <div class="record">
                <strong>{name(row.repository)} / <bdi>{label(row)}</bdi></strong>
                <bdi class="location">{row.path}</bdi>
                <p>
                  {#if row.bytes !== null}{formatBytes(row.bytes)} · {row.files.toLocaleString()} {row.files === 1 ? 'file' : 'files'}{/if}
                  {#if row.kind !== 'build' && row.oid}
                    {row.bytes !== null ? ' · ' : ''}Commit <code>{row.oid.slice(0, 12)}</code>{#if row.base}{' · '}Merged into {row.base}{/if}
                  {/if}
                </p>
              </div>
            {/each}
          </section>
        {/each}
      {:else}
        {#each review?.items ?? [] as row (row.id)}
          {@const result = resultById.get(row.id)}
          <div class="record">
            <strong>{name(row.repository)} / <bdi>{label(row)}</bdi></strong>
            <bdi class="location">{row.path}</bdi>
            {#if result}
              <p class={result.ok ? 'ok' : 'problem'}>
                {#if result.ok}<Check />{:else}<CircleAlert />{/if}{result.message}
              </p>
            {:else if phase === 'receipt'}<p>{error ? 'Outcome unknown' : 'Skipped'}</p>{/if}
          </div>
        {/each}
      {/if}
    </div>
    {#if error}<p class="problem error" role="alert">{error}</p>
    {:else if selectionChanged && phase === 'review'}<p class="problem error" role="alert">The open checkout changed. Cancel and scan again.</p>{/if}
    <footer>
      {#if phase === 'running'}
        <button class="button bordered" onclick={stop} disabled={stopping}>{stopping ? 'Stopping…' : 'Stop after current item'}</button>
      {:else}
        {#if phase === 'review' && total > 1}
          <button class="button edit" disabled={selectionChanged} onclick={() => close(true)}>Edit selection</button>
        {/if}
        <button class="button bordered" onclick={() => close()} bind:this={cancelButton} disabled={phase === 'restore' && busy}>
          {phase === 'review' || phase === 'restore' ? 'Cancel' : changed ? 'Done and rescan' : 'Close'}
        </button>
        {#if phase === 'review'}
          <button class={['button primary', { danger: removing }]} disabled={selectionChanged} onclick={apply}>{confirmLabel}</button>
        {:else if phase === 'restore'}
          <button class="button primary" disabled={busy} onclick={restore}>{busy ? 'Restoring…' : 'Recreate branch'}</button>
        {/if}
      {/if}
    </footer>
  </div>
</dialog>

<style>
  dialog { width: min(620px, 94vw); max-width: none; max-height: none; color: var(--label); padding: 0; border: 0; background: var(--floating); border-radius: 10px; box-shadow: var(--shadow); }
  dialog::backdrop { background: rgb(5 10 17 / 47%); }
  .layout { display: flex; flex-direction: column; max-height: 88vh; }
  .title { padding: 20px 24px 14px; }
  .title, .scroll, .error { overflow-wrap: anywhere; }
  h2 { font-size: 20px; outline: none; }
  h3 { font-size: 15px; margin: 0; }
  p { color: var(--muted); margin-top: 4px; }
  .overview { color: var(--label); font-weight: 600; }
  .risk { color: var(--remove-text); font-weight: 600; }
  .scroll { overflow-y: auto; padding: 14px 24px; border-block: 1px solid var(--line); }
  section + section { margin-top: 18px; }
  section > p { margin-bottom: 7px; }
  .record { padding-block: 10px; }
  .record + .record, section .record { border-top: 1px solid var(--line); }
  .record p { font-size: 13px; }
  .record button { display: flex; margin-top: 9px; }
  .location { display: block; margin-top: 3px; }
  .location, code { font: 13px/1.5 Consolas, monospace; }
  .ok { color: var(--add-text); }
  .problem { color: var(--remove-text); }
  .error { padding: 10px 24px 0; }
  .record :global(svg) { width: 16px; height: 16px; vertical-align: middle; margin-right: 4px; }
  footer { display: flex; flex-wrap: wrap; justify-content: end; gap: 8px; padding: 14px 24px; }
  .edit { margin-right: auto; color: var(--accent); }
  footer .primary { white-space: normal; justify-content: center; min-width: 0; padding-block: 6px; }
  @media (max-width: 540px), (max-height: 600px) {
    .title, .scroll, footer { padding: 10px 14px; }
    .title p, footer .button { font-size: 13px; }
    footer { gap: 6px; }
  }
  @media (max-height: 470px) {
    .layout { overflow-y: auto; }
    .scroll { flex-shrink: 0; }
  }
  .button.primary.danger { background: light-dark(oklch(48% .17 25), oklch(51% .17 25)); }
  .button.primary.danger:hover { background: oklch(43% .16 25); }
</style>
