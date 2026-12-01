<script lang="ts">
  import type { Snippet } from 'svelte';
  import { GitCommitHorizontal } from '@lucide/svelte';
  import { pathKey, errorMessage, type HistoryPatch } from './review-pane';
  import { textOf, type CommitRow, type HistoryPage, type RangeFiles, type ReviewChange, type ReviewClient } from '../review-client';
  import './review-pane.css';

  let { checkoutId, client, renderPatch, initialCommit }: {
    checkoutId: string;
    client: ReviewClient;
    renderPatch?: Snippet<[HistoryPatch]>;
    initialCommit?: string;
  } = $props();

  let historyPage = $derived(client.history(checkoutId));
  let selection = $state.raw<{ page: HistoryPage; commit: CommitRow }>();
  let fileSelection = $state.raw<{ result: RangeFiles; file: ReviewChange }>();
  let older = $state.raw<{
    page: HistoryPage;
    commits: CommitRow[];
    nextOffset: number | null;
    loading: boolean;
    error?: string;
  }>();

  const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const statuses: Record<ReviewChange['kind'], [string, string]> = {
    added: ['A', 'Added'],
    modified: ['M', 'Modified'],
    deleted: ['D', 'Deleted'],
    renamed: ['R', 'Renamed'],
    copied: ['C', 'Copied'],
    type_changed: ['T', 'Type changed'],
    unmerged: ['U', 'Unmerged'],
  };

  function formatDate(timestamp: number) {
    const date = new Date(timestamp * 1000);
    return Number.isNaN(date.getTime()) ? 'Unknown date' : dateFormat.format(date);
  }

  async function loadOlder(page: HistoryPage, offset: number) {
    if (!page.tip || (older?.page === page && older.loading)) return;
    const request = historyPage;
    const commits = older?.page === page ? older.commits : [];
    older = { page, commits, nextOffset: offset, loading: true };
    try {
      const next = await client.history(checkoutId, page.tip, offset);
      if (request !== historyPage) return;
      older = { page, commits: [...commits, ...next.commits], nextOffset: next.next_offset, loading: false };
    } catch (error) {
      if (request !== historyPage) return;
      older = { page, commits, nextOffset: offset, loading: false, error: errorMessage(error, 'Could not load older commits.') };
    }
  }
</script>

<div class="review-pane-workspace">
  {#await historyPage}
    <section class="review-pane-list" aria-label="Commits">
      <p class="review-pane-message" role="status">Loading commits…</p>
    </section>
  {:then page}
    {@const commit = selection?.page === page ? selection.commit : page.commits.find((item) => item.oid === initialCommit) ?? page.commits[0]}
    {@const pagination = older?.page === page ? older : undefined}
    {@const commits = pagination ? [...page.commits, ...pagination.commits] : page.commits}
    {@const next = pagination ? pagination.nextOffset : page.next_offset}
    <section class="review-pane-list" aria-label="Commits">
      <div class="review-pane-scroll">
        {#if commits.length}
          <ul class="review-pane-rows">
            {#each commits as row (row.oid)}
              <li>
                <button type="button" class="review-pane-row commit-row" aria-current={row.oid === commit?.oid ? 'true' : undefined}
                  title={row.subject || '(No subject)'} onclick={() => { if (row !== commit) selection = { page, commit: row }; }}>
                  <GitCommitHorizontal size={15} aria-hidden="true" />
                  <span class="commit-text">
                    <span class="review-pane-ellipsis">{row.subject || '(No subject)'}</span>
                    <span class="review-pane-meta review-pane-ellipsis">{row.author_name} · <code>{row.oid.slice(0, 8)}</code></span>
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="review-pane-message">No commits yet.</p>
        {/if}

        {#if next !== null}
          <div class="pagination">
            {#if pagination?.error}<p class="review-pane-meta" role="alert">{pagination.error}</p>{/if}
            <button type="button" class="review-pane-action" disabled={pagination?.loading} onclick={() => loadOlder(page, next)}>
              {pagination?.loading ? 'Loading older commits…' : 'Load older commits'}
            </button>
          </div>
        {/if}
      </div>
    </section>

    {#if commit}
      <section class="review-pane-detail" aria-label="Commit details">
        <header class="review-pane-header">
          <h2>{commit.subject || '(No subject)'}</h2>
          <div class="review-pane-meta commit-meta">
            <span title={commit.author_email}>{commit.author_name}</span>
            <span>{formatDate(commit.authored_at)}</span>
            <code title={commit.oid}>{commit.oid.slice(0, 8)}</code>
          </div>
        </header>
        {#await client.rangeFiles(checkoutId, commit.oid)}
          <p class="review-pane-message" role="status">Loading changed files…</p>
        {:then result}
          {@const file = fileSelection?.result === result ? fileSelection.file : result.files[0]}
          <div class="changed-files">
            <div class="review-pane-meta files-meta">
              <span>{result.files.length} changed {result.files.length === 1 ? 'file' : 'files'}</span>
              <span>Base {#if result.range.before}<code title={result.range.before}>{result.range.before.slice(0, 8)}</code>{:else}· empty tree{/if}</span>
            </div>
            {#if result.files.length}
              <ul class="review-pane-rows change-rows" aria-label="Changed files">
                {#each result.files as row (pathKey(row.path))}
                  {@const name = textOf(row.path)}
                  {@const previous = row.old_path ? textOf(row.old_path) : undefined}
                  <li>
                    <button type="button" class="review-pane-row" aria-current={row === file ? 'true' : undefined}
                      title={previous ? `${previous} → ${name}` : name} onclick={() => { if (row !== file) fileSelection = { result, file: row }; }}>
                      <span class="change-status" aria-hidden="true">{statuses[row.kind][0]}</span>
                      <span class="visually-hidden">{statuses[row.kind][1]}</span>
                      <span class="review-pane-ellipsis">{name}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
          {#if file}
            <div class="review-pane-scroll" aria-label="Commit patch">
              {#await client.patch(checkoutId, { kind: 'range', range: result.range }, file.path, file.old_path ?? undefined)}
                <p class="review-pane-message" role="status">Loading patch…</p>
              {:then patch}
                {#if renderPatch}
                  {@render renderPatch({ checkoutId, range: result.range, change: file, patch })}
                {:else if patch.metadata.too_large}
                  <p class="review-pane-message">This patch is too large to preview.</p>
                {:else if patch.metadata.binary}
                  <p class="review-pane-message">Binary file changed.</p>
                {:else if patch.metadata.line_endings_only}
                  <p class="review-pane-message">Only line endings changed.</p>
                {:else if patch.bytes.length}
                  <pre class="review-pane-code">{textOf(patch.bytes)}</pre>
                {:else}
                  <p class="review-pane-message">No textual changes.</p>
                {/if}
              {:catch error}
                <p class="review-pane-message" role="alert">{errorMessage(error, 'Could not load the patch.')}</p>
              {/await}
            </div>
          {/if}
        {:catch error}
          <p class="review-pane-message" role="alert">{errorMessage(error, 'Could not load changed files.')}</p>
        {/await}
      </section>
    {/if}
  {:catch error}
    <section class="review-pane-list" aria-label="Commits">
      <p class="review-pane-message" role="alert">{errorMessage(error, 'Could not load commit history.')}</p>
    </section>
  {/await}
</div>

<style>
  .commit-row {
    min-height: 46px;
  }
  .commit-row :global(svg) {
    flex: none;
    color: var(--muted);
  }
  .commit-text {
    display: grid;
    gap: 3px;
  }
  .commit-meta, .files-meta {
    display: flex;
    gap: 4px 14px;
    flex-wrap: wrap;
    overflow-wrap: anywhere;
  }
  .commit-meta {
    margin-top: 6px;
  }
  .changed-files {
    flex: none;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .files-meta {
    padding: 8px 14px 4px;
  }
  .change-rows {
    max-height: min(9rem, 24vh);
    overflow: auto;
  }
  .change-status {
    width: 1.1rem;
    flex: none;
    text-align: center;
    font: 600 var(--fs-sm, 12px) var(--font-mono, monospace);
    color: var(--muted);
  }
  .pagination {
    padding: 8px 12px 12px;
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
    overflow: hidden;
    white-space: nowrap;
  }
</style>
