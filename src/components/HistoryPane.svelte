<script lang="ts">
  import type { Snippet } from 'svelte';
  import { navigateRows, pathKey, errorMessage, type HistoryPatch } from './review-pane';
  import { textOf, type CommitRow, type HistoryPage, type RangeFiles, type ReviewChange, type ReviewClient } from '../review-client';
  import { formatDate, formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import './review-pane.css';

  let { checkoutId, client, renderPatch }: {
    checkoutId: string;
    client: ReviewClient;
    renderPatch?: Snippet<[HistoryPatch]>;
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

  // Git's status letters, and what each one is called.
  const statuses: Record<ReviewChange['kind'], [string, WhisperKey]> = {
    added: ['A', 'history.status.added'],
    modified: ['M', 'history.status.modified'],
    deleted: ['D', 'history.status.deleted'],
    renamed: ['R', 'history.status.renamed'],
    copied: ['C', 'history.status.copied'],
    type_changed: ['T', 'history.status.typeChanged'],
    unmerged: ['U', 'history.status.unmerged'],
  };

  function when(timestamp: number) {
    const date = new Date(timestamp * 1000);
    return Number.isNaN(date.getTime()) ? t('history.unknownDate') : formatDate(date, { dateStyle: 'medium', timeStyle: 'short' });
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
      older = { page, commits, nextOffset: offset, loading: false, error: errorMessage(error, t('history.olderFailed')) };
    }
  }
</script>

<div class="review-pane-workspace">
  {#await historyPage}
    <section class="review-pane-list" aria-label={t('history.commits')}>
      <p class="review-pane-message" role="status">{t('history.loading')}</p>
    </section>
  {:then page}
    {@const commit = selection?.page === page ? selection.commit : page.commits[0]}
    {@const pagination = older?.page === page ? older : undefined}
    {@const commits = pagination ? [...page.commits, ...pagination.commits] : page.commits}
    {@const next = pagination ? pagination.nextOffset : page.next_offset}
    <section class="review-pane-list" aria-label={t('history.commits')}>
      <div class="review-pane-scroll">
        {#if commits.length}
          <ul class="review-pane-rows" {@attach navigateRows}>
            {#each commits as row (row.oid)}
              <li>
                <button type="button" class="review-pane-row commit-row" aria-current={row.oid === commit?.oid ? 'true' : undefined}
                  title={`${row.subject || t('history.noSubject')} · ${when(row.authored_at)} · ${row.oid}`} onclick={() => { if (row !== commit) selection = { page, commit: row }; }}>
                  <span class="commit-text">
                    <span class="review-pane-ellipsis">{row.subject || t('history.noSubject')}</span>
                    <span class="review-pane-meta review-pane-ellipsis">{row.author_name} · <code>{row.oid.slice(0, 8)}</code></span>
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="review-pane-message">{t('history.empty')}</p>
        {/if}

        {#if next !== null}
          <div class="pagination">
            {#if pagination?.error}<p class="review-pane-meta" role="alert">{pagination.error}</p>{/if}
            <button type="button" class="review-pane-action" disabled={pagination?.loading} onclick={() => loadOlder(page, next)}>
              {pagination?.loading ? t('history.loadingOlder') : t('history.loadOlder')}
            </button>
          </div>
        {/if}
      </div>
    </section>

    {#if commit}
      <section class="review-pane-detail" aria-label={t('history.details')}>
        <header class="review-pane-header">
          <h2>{commit.subject || t('history.noSubject')}</h2>
          <div class="review-pane-meta commit-meta">
            <span title={commit.author_email}>{commit.author_name}</span>
            <span>{when(commit.authored_at)}</span>
            <code title={commit.oid}>{commit.oid.slice(0, 8)}</code>
          </div>
        </header>
        {#await client.rangeFiles(checkoutId, commit.oid)}
          <p class="review-pane-message" role="status">{t('history.loadingFiles')}</p>
        {:then result}
          {@const file = fileSelection?.result === result ? fileSelection.file : result.files[0]}
          <div class="changed-files">
            <div class="review-pane-meta files-meta">
              <span>{t('history.changedFiles', { count: result.files.length, n: formatNumber(result.files.length) })}</span>
              {#if result.range.before}
                {@const [before, after] = t('history.base', { commit: '\0' }).split('\0')}
                <span>{before}<code title={result.range.before}>{result.range.before.slice(0, 8)}</code>{after}</span>
              {:else}
                <span>{t('history.baseEmpty')}</span>
              {/if}
            </div>
            {#if result.files.length}
              <ul class="review-pane-rows change-rows" aria-label={t('history.changedFilesLabel')} {@attach navigateRows}>
                {#each result.files as row (pathKey(row.path))}
                  {@const name = textOf(row.path)}
                  {@const previous = row.old_path ? textOf(row.old_path) : undefined}
                  <li>
                    <button type="button" class="review-pane-row" aria-current={row === file ? 'true' : undefined}
                      title={previous ? `${previous} → ${name}` : name} onclick={() => { if (row !== file) fileSelection = { result, file: row }; }}>
                      <span class="change-status" aria-hidden="true">{statuses[row.kind][0]}</span>
                      <span class="visually-hidden">{t(statuses[row.kind][1])}</span>
                      <span class="review-pane-ellipsis">{name}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
          {#if file}
            <div class="review-pane-scroll" aria-label={t('history.patch')}>
              {#await client.patch(checkoutId, { kind: 'range', range: result.range }, file.path, file.old_path ?? undefined)}
                <p class="review-pane-message" role="status">{t('history.loadingPatch')}</p>
              {:then patch}
                {#if renderPatch}
                  {@render renderPatch({ checkoutId, range: result.range, change: file, patch })}
                {:else if patch.metadata.too_large}
                  <p class="review-pane-message">{t('history.tooLarge')}</p>
                {:else if patch.metadata.binary}
                  <p class="review-pane-message">{t('history.binary')}</p>
                {:else if patch.metadata.line_endings_only}
                  <p class="review-pane-message">{t('history.lineEndings')}</p>
                {:else if patch.bytes.length}
                  <pre class="review-pane-code">{textOf(patch.bytes)}</pre>
                {:else}
                  <p class="review-pane-message">{t('history.noText')}</p>
                {/if}
              {:catch error}
                <p class="review-pane-message" role="alert">{errorMessage(error, t('history.patchFailed'))}</p>
              {/await}
            </div>
          {/if}
        {:catch error}
          <p class="review-pane-message" role="alert">{errorMessage(error, t('history.filesFailed'))}</p>
        {/await}
      </section>
    {/if}
  {:catch error}
    <section class="review-pane-list" aria-label={t('history.commits')}>
      <p class="review-pane-message" role="alert">{errorMessage(error, t('history.failed'))}</p>
    </section>
  {/await}
</div>

<style>
  .commit-row {
    min-height: 46px;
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
    padding: 5px 14px 0;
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
