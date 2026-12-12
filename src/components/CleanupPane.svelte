<script lang="ts">
  import { ArrowLeft, ChevronRight } from '@lucide/svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import {
    emptyInventory, formatBranch, formatBytes, issueLabels, reasonLabels, recordUpdate, scanCleanup,
    type CleanupCheckout, type CleanupSize, type ScanOutcome,
  } from '../cleanup-client';

  let { onBack }: { onBack: () => void } = $props();
  const native = isTauri();
  let inventory = $state(emptyInventory());
  let phase = $state<'registrations' | 'folders' | 'idle'>('idle');
  let outcome = $state<ScanOutcome | null>(null);
  let error = $state('');
  let active: ReturnType<typeof scanCleanup> | null = null;
  let mounted = false;

  const groups = $derived([
    { title: 'Finished worktrees', rows: inventory.finished, empty: 'No worktrees met the Finished checks.' },
    { title: 'Leftover folders', rows: inventory.leftovers, empty: 'No unmatched tool folders were found.' },
    { title: 'Needs review', rows: inventory.review, empty: 'No other worktrees need review.' },
    { title: 'Kept', rows: inventory.kept, empty: 'No kept checkouts were found.' },
  ]);

  const outcomeLabels: Record<ScanOutcome, string> = {
    complete: 'Scan complete.',
    cancelled: 'Scan stopped. Showing results received so far.',
    entry_limit: 'The scan reached its file limit. Showing partial results.',
    time_limit: 'The scan reached its time limit. Showing partial results.',
    protection_unverified: 'Protected paths could not be verified. Showing partial results.',
  };

  const toolNames = { claude: 'Claude', codex: 'Codex', t3: 'T3 Code' };
  const artifactNames = { npm: 'npm', cargo: 'Cargo', svelte_kit: 'SvelteKit', vite: 'Vite' };

  function focusHeading(heading: HTMLHeadingElement) {
    heading.focus();
  }

  onMount(() => {
    mounted = true;
    if (native) void start();
    return () => {
      mounted = false;
      if (active) void active.cancel().catch(() => {});
    };
  });

  async function start() {
    if (active) return;
    inventory = emptyInventory();
    error = '';
    outcome = null;
    phase = 'registrations';
    const session = scanCleanup((update) => {
      if (!mounted) return;
      switch (update.event) {
        case 'checking_folders':
          phase = 'folders';
          break;
        case 'finished':
          outcome = update.outcome;
          phase = 'idle';
          active = null;
          break;
        default:
          recordUpdate(inventory, update);
      }
    });
    active = session;
    try {
      await session.done;
    } catch (cause) {
      if (!mounted) return;
      error = typeof cause === 'string' ? cause : 'The disk scan could not finish.';
      phase = 'idle';
      active = null;
    }
  }

  function sized(checkout: CleanupCheckout): boolean {
    return checkout.size.complete || checkout.size.files > 0 || checkout.size.logical_bytes > 0;
  }
</script>

{#snippet sizeText(size: CleanupSize)}
  <span class="size" title="Logical file size">
    {formatBytes(size.logical_bytes)}{size.complete ? '' : ' measured'}
  </span>
{/snippet}

{#snippet checkoutRow(checkout: CleanupCheckout)}
  <li class="result">
    <div class="row">
      <code>{checkout.path}</code>
      {#if sized(checkout)}{@render sizeText(checkout.size)}{/if}
    </div>
    {#if checkout.tool || checkout.registration}
      <p>
        {checkout.tool ? toolNames[checkout.tool] : 'Git'}
        {#if checkout.registration?.branch}
          · {formatBranch(checkout.registration.branch)}
        {:else if checkout.registration?.head}
          · Detached HEAD
        {/if}
      </p>
    {/if}
    {#if checkout.registration?.head}<p class="commit">Commit <code>{checkout.registration.head}</code></p>{/if}
    {#if checkout.ancestry.state !== 'unknown'}
      <p>{checkout.ancestry.state === 'merged' ? 'Ancestor of' : 'Outside the history of'}
        <code>{checkout.ancestry.base_ref}</code> at <code>{checkout.ancestry.base_oid}</code>
      </p>
    {/if}
    {#each checkout.reasons.filter((reason) => reason !== 'filesystem_unverified' || !checkout.size.issues.length) as reason (reason)}
      <p>{reasonLabels[reason]}</p>
    {/each}
    {#each checkout.size.issues as issue (issue)}
      <p>{issueLabels[issue]}</p>
    {/each}
  </li>
{/snippet}

<section class="cleanup" aria-labelledby="cleanup-title">
  <header>
    <button type="button" class="icon-button back" onclick={onBack} aria-label="Back" title="Back">
      <ArrowLeft aria-hidden="true" />
    </button>
    <h1 id="cleanup-title" tabindex="-1" {@attach focusHeading}>Free up space</h1>
  </header>

  <div class="content">
    <div class="overview">
      {#if error || (outcome && (outcome !== 'complete' || inventory.issues.length > 0 || inventory.incompleteSizes))}
        <h2>Disk usage is incomplete</h2>
        <p>{inventory.checked} folders checked · {formatBytes(inventory.candidateBytes)} measured in build folders</p>
      {:else if inventory.candidates.length}
        <h2>{formatBytes(inventory.candidateBytes)} {inventory.incompleteSizes ? 'measured in' : 'in'} build-folder candidates</h2>
      {:else if phase !== 'idle'}
        <h2>Checking disk usage…</h2>
      {:else if outcome}
        <h2>No build-folder candidates found</h2>
      {:else}
        <h2>Worktree disk usage</h2>
      {/if}
      <p>Sizes show logical file lengths. Reclaimable space is unknown.</p>
      <p>This view only measures folders. It can’t remove files or worktrees.</p>
      <div class="scan-status">
        <p role="status">
          {#if error}
            {error}
          {:else if !native}
            Open the desktop app to scan local worktrees.
          {:else if phase === 'registrations'}
            Checking Git registrations…
          {:else if phase === 'folders'}
            {inventory.checked} checkout folders checked so far.
          {:else if outcome}
            {outcome === 'complete' && inventory.issues.length > 0
              ? 'Scan completed with skipped paths.'
              : outcomeLabels[outcome]}
          {/if}
        </p>
        {#if native && phase === 'idle'}
          <button type="button" class="text-button" onclick={start}>Check again</button>
        {/if}
      </div>
    </div>

    {#if inventory.checked > 0 || outcome}
      <details>
        <summary><ChevronRight aria-hidden="true" /> Build-folder candidates <span>{inventory.candidates.length}</span></summary>
        {#if inventory.candidates.length}
          <ul>
            {#each inventory.candidates as { path, artifact } (path)}
              <li class="result">
                <div class="row"><code>{path}</code>{@render sizeText(artifact.size)}</div>
                <p>{artifactNames[artifact.kind]} folder name matched.</p>
                {#each artifact.reasons.filter((reason) => reason !== 'filesystem_unverified' || !artifact.size.issues.length) as reason (reason)}
                  <p>{reasonLabels[reason]}</p>
                {/each}
                {#each artifact.size.issues as issue (issue)}
                  <p>{issueLabels[issue]}</p>
                {/each}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="empty">No candidate folders in the results so far.</p>
        {/if}
      </details>

      {#each groups as group (group.title)}
        <details>
          <summary><ChevronRight aria-hidden="true" /> {group.title} <span>{group.rows.length}</span></summary>
          {#if group.rows.length}
            <ul>
              {#each group.rows as checkout (checkout)}
                {@render checkoutRow(checkout)}
              {/each}
            </ul>
          {:else}
            <p class="empty">{phase === 'idle' ? group.empty : 'No results yet.'}</p>
          {/if}
        </details>
      {/each}
    {/if}

    {#if inventory.issues.length}
      <details>
        <summary><ChevronRight aria-hidden="true" /> Skipped paths <span>{inventory.issues.length}</span></summary>
        <ul>
          {#each inventory.issues as issue (issue)}
            <li class="result">
              <code>{issue.path}</code>
              <p>{issue.event === 'root_issue' ? issueLabels[issue.issue] : issue.message}</p>
            </li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if outcome || inventory.checked > 0}
      <p class="requirements">
        Removing build folders requires verified manifests and Windows checks for alternate data streams
        and extended attributes that remain valid through removal. Removing a whole worktree also
        requires verifying how the agent handles the missing folder.
      </p>
    {/if}
  </div>
</section>

<style>
  .cleanup { min-height: 100%; background: var(--editor); }
  header {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 12px clamp(12px, 3vw, 28px);
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .back { display: grid; place-items: center; width: 32px; height: 32px; }
  h1 { font-size: 16px; }
  .content { max-width: 760px; margin-inline: auto; padding: clamp(16px, 4vw, 38px); }
  .overview {
    padding: clamp(14px, 3vw, 24px);
    margin-block-end: 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--surface);
  }
  h2 { font-size: clamp(19px, 3vw, 27px); letter-spacing: -.025em; line-height: 1.2; margin-block-end: 8px; }
  p { color: var(--muted); }
  .scan-status {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin-block-start: 14px;
  }
  .scan-status button { color: var(--accent); padding: 3px 6px; }
  .scan-status button:hover { background: var(--hover); }
  details { border-bottom: 1px solid var(--line); }
  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 11px 8px;
    border-radius: 5px;
    list-style: none;
    cursor: pointer;
    font-weight: 600;
  }
  summary::-webkit-details-marker { display: none; }
  summary:hover { background: var(--hover); }
  summary:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  summary > :global(svg) { width: 14px; height: 14px; }
  details[open] summary > :global(svg) { transform: rotate(90deg); }
  summary > span { margin-inline-start: auto; color: var(--muted); font-variant-numeric: tabular-nums; }
  ul { list-style: none; margin: 0; padding: 0 8px 8px 30px; }
  .result { padding-block: 10px; }
  .result + .result { border-top: 1px solid var(--line); }
  .result > p { margin-block-start: 3px; overflow-wrap: anywhere; }
  .row { display: flex; justify-content: space-between; align-items: baseline; gap: 5px 16px; flex-wrap: wrap; }
  code { font-size: 12px; overflow-wrap: anywhere; unicode-bidi: plaintext; }
  .size { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .empty { padding: 0 8px 10px 30px; }
  .requirements { margin: 18px 0 0; font-size: 12px; }
</style>
