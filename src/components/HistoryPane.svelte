<script lang="ts">
  import { Ellipsis } from '../icons';
  import { onDestroy, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import ActionMenu from './ActionMenu.svelte';
  import FileHistoryEntry from './FileHistoryEntry.svelte';
  import HistorySearchField from './HistorySearchField.svelte';
  import { HistorySearch, marked } from './history-search.svelte';
  import { useActions } from '../actions.svelte';
  import type { FoundCommit, HistoryClient } from '../history-client';
  import { keepSelected, olderHistory, renewHistory } from './history-list';
  import type { HistoryList } from './history-list';
  import { navigateRows, pathKey, errorMessage, type HistoryPatch } from './review-pane';
  import { ago } from '../recent-work';
  import { textOf, type CommitRow, type RangeFiles, type ReviewChange, type ReviewClient } from '../review-client';
  import type { Notify } from '../notices.svelte';
  import { formatDate, formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import './review-pane.css';

  let { checkoutId, head, client, search, file: followed, onFile, notify, renderPatch, commitActions }: {
    checkoutId: string;
    /** The branch's newest commit. When it moves, the list catches up in place. */
    head: string | null;
    client: ReviewClient;
    /** Finds commits by text or file. Without it there is no search field. */
    search?: HistoryClient['search'];
    /** Only this file's commits are listed. The app keeps it, so other pages can open it. */
    file?: number[];
    onFile?: (path: number[] | undefined) => void;
    notify: Notify;
    renderPatch?: Snippet<[HistoryPatch]>;
    /**
     * More entries for a commit's menu (the ⋯ in its header, or a right-click
     * on its row), as `button.menu-item`. `close` closes the menu: call it
     * first. `isHead` is true for the newest commit of the branch.
     */
    commitActions?: Snippet<[{ commit: CommitRow; isHead: boolean; close: () => void }]>;
  } = $props();

  let list = $state.raw<HistoryList>();
  let failed = $state('');
  let loadingOlder = $state(false);
  let olderFailed = $state('');
  let commit = $state.raw<CommitRow>();
  let fileSelection = $state.raw<{ result: RangeFiles; file: ReviewChange }>();
  let menu: ReturnType<typeof ActionMenu>;
  let menuCommit = $state.raw<CommitRow>();
  /** The commit whose whole message is showing. */
  let expanded = $state<string>();
  let request = 0;
  let field = $state<ReturnType<typeof HistorySearchField>>();
  let scroller = $state<HTMLElement>();
  let fileMenu: ReturnType<typeof ActionMenu>;
  let menuFile = $state.raw<ReviewChange>();
  const finder = new HistorySearch((...query) => search!(checkoutId, ...query));
  /** What the list shows: the matches, once there are any to show. */
  const found = $derived(finder.active ? finder.found : undefined);
  const rows = $derived<readonly (CommitRow | FoundCommit)[]>(found?.commits ?? list?.commits ?? []);
  onDestroy(() => {
    request += 1;
    finder.dispose();
  });

  // The first commit of a file's history opens by itself: the click asked for it.
  $effect(() => {
    const path = followed;
    untrack(() => {
      if (!path && !finder.file) return;
      void finder.follow(path).then(() => {
        if (finder.file !== path) return;
        commit = path ? finder.found?.commits[0] : commit ?? list?.commits[0];
      });
    });
  });
  // A new search starts at its top. More of the same one does not move the list.
  const query = $derived(found?.query);
  $effect(() => {
    void query;
    if (scroller) scroller.scrollTop = 0;
  });

  useActions(() => search ? [
    { id: 'history.search', label: t('history.search'), shortcuts: ['Ctrl+F'], whileTyping: true, enabled: true, run: () => field?.focus() },
  ] : []);

  function toList(open: boolean) {
    if (open && rows[0]) commit = rows[0];
    scroller?.querySelector<HTMLElement>('.commit-row')?.focus();
  }

  function clearSearch() {
    finder.type('');
    if (finder.file) onFile?.(undefined);
    field?.focus();
  }

  /** The file a commit opens on: the one whose history is listed, else its first. */
  function firstFile(row: CommitRow | FoundCommit, result: RangeFiles): ReviewChange | undefined {
    const path = 'path' in row && row.path ? pathKey(row.path) : undefined;
    return result.files.find((entry) => pathKey(entry.path) === path) ?? result.files[0];
  }

  function showFileMenu(row: ReviewChange, at: HTMLElement | MouseEvent) {
    menuFile = row;
    fileMenu.show(at);
  }

  $effect(() => {
    void head;
    untrack(() => {
      void load();
      void finder.start();
    });
  });

  // The commit is the same object while it stays selected, so its files are read once.
  const files = $derived(commit ? client.rangeFiles(checkoutId, commit.oid) : undefined);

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
  const age = (timestamp: number) => ago((Date.now() / 1000 - timestamp) / 60);

  async function load() {
    const mine = ++request;
    loadingOlder = false;
    try {
      const page = await client.history(checkoutId);
      if (mine !== request) return;
      const next = renewHistory(list, page);
      // A file's history picks its own first commit.
      if (commit || !finder.file) commit = keepSelected(commit, list, next);
      list = next;
      failed = '';
    } catch (error) {
      if (mine === request) failed = errorMessage(error, t('history.failed'));
    }
  }

  async function loadOlder() {
    const from = list;
    if (!from?.tip || from.next === null || loadingOlder) return;
    const mine = request;
    loadingOlder = true;
    olderFailed = '';
    try {
      const page = await client.history(checkoutId, from.tip, from.next);
      if (mine === request) list = olderHistory(from, page);
    } catch (error) {
      if (mine === request) olderFailed = errorMessage(error, t('history.olderFailed'));
    } finally {
      if (mine === request) loadingOlder = false;
    }
  }

  function showMenu(row: CommitRow, at: HTMLElement | MouseEvent) {
    menuCommit = row;
    menu.show(at);
  }

  async function copyId(oid: string) {
    try {
      await navigator.clipboard.writeText(oid);
      notify(t('history.idCopied'), { tone: 'success' });
    } catch {
      notify(t('history.idCopyFailed'));
    }
  }
</script>

{#snippet matched(text: string)}
  {#each marked(text, found?.query.text ?? null) as part, index (index)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
{/snippet}

<div class="review-pane-workspace">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions: Escape clears the search from any row -->
  <section class="review-pane-list" aria-label={t('history.commits')} onkeydown={(event) => {
    if (event.key !== 'Escape' || event.defaultPrevented || !finder.active) return;
    event.preventDefault();
    clearSearch();
  }}>
    {#if search}
      <HistorySearchField bind:this={field} search={finder} onClearFile={() => { onFile?.(undefined); field?.focus(); }} onList={toList} />
    {/if}
    {#if finder.error}<p class="review-pane-message" role="alert">{finder.error}</p>{/if}
    {#if failed}<p class="review-pane-message" role="alert">{failed}</p>{/if}
    {#if !list}
      {#if !failed}<p class="review-pane-message" role="status">{t('history.loading')}</p>{/if}
    {:else}
      <div class="review-pane-scroll" bind:this={scroller}>
        {#if rows.length}
          <ul class="review-pane-rows" {@attach navigateRows}>
            {#each rows as row (row.oid)}
              <li>
                <button type="button" class="review-pane-row commit-row" aria-current={row.oid === commit?.oid ? 'true' : undefined}
                  title={`${row.subject || t('history.noSubject')} · ${when(row.authored_at)} · ${row.oid}`}
                  onclick={() => { if (row.oid !== commit?.oid) commit = row; }} oncontextmenu={(event) => showMenu(row, event)}>
                  <span class="commit-text">
                    <span class="review-pane-ellipsis">{@render matched(row.subject || t('history.noSubject'))}</span>
                    <span class="review-pane-meta review-pane-ellipsis">{age(row.authored_at)} · {@render matched(row.author_name)} · <code>{row.oid.slice(0, 8)}</code></span>
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {:else if found}
          {#if found.next === null}<p class="review-pane-message">{t(found.query.text ? 'history.noMatches' : 'history.file.none')}</p>{/if}
        {:else}
          <p class="review-pane-message">{t('history.empty')}</p>
        {/if}

        {#if found}
          {#if found.next !== null}
            <div class="pagination">
              {#if found.cut}<p class="review-pane-meta">{t('history.searched', { count: found.searched, n: formatNumber(found.searched) })}</p>{/if}
              <button type="button" class="review-pane-action" disabled={finder.busy} onclick={() => finder.more()}>
                {finder.busy ? t('history.searching') : found.cut ? t('history.keepSearching') : t('history.moreMatches')}
              </button>
            </div>
          {/if}
        {:else if list.next !== null}
          <div class="pagination">
            {#if olderFailed}<p class="review-pane-meta" role="alert">{olderFailed}</p>{/if}
            <button type="button" class="review-pane-action" disabled={loadingOlder} onclick={loadOlder}>
              {loadingOlder ? t('history.loadingOlder') : t('history.loadOlder')}
            </button>
          </div>
        {/if}
      </div>
    {/if}
  </section>

  {#if commit}
    {@const shown = commit}
    {@const long = (shown.body ?? '').split('\n').length > 3 || (shown.body ?? '').length > 240}
    <section class="review-pane-detail" aria-label={t('history.details')}>
      <header class="review-pane-header commit-header">
        <div>
          <h2>{shown.subject || t('history.noSubject')}</h2>
          {#if shown.body}
            <p class={['commit-body', { short: long && expanded !== shown.oid }]}>{shown.body}</p>
            {#if long}
              <button type="button" class="text-button" aria-expanded={expanded === shown.oid}
                onclick={() => { expanded = expanded === shown.oid ? undefined : shown.oid; }}>
                {expanded === shown.oid ? t('history.showLess') : t('history.showMore')}
              </button>
            {/if}
          {/if}
          <div class="review-pane-meta commit-meta">
            <span title={shown.author_email}>{shown.author_name}</span>
            <span>{when(shown.authored_at)}</span>
            <code title={shown.oid}>{shown.oid.slice(0, 8)}</code>
          </div>
        </div>
        <button type="button" class="button" aria-haspopup="dialog" aria-label={t('history.actions')} title={t('history.actions')}
          onclick={(event) => showMenu(shown, event.currentTarget)}><Ellipsis /></button>
      </header>
      {#await files}
        <p class="review-pane-message" role="status">{t('history.loadingFiles')}</p>
      {:then result}
        {#if result}
          {@const file = fileSelection?.result === result ? fileSelection.file : firstFile(shown, result)}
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
                  <li class="file-line">
                    <button type="button" class="review-pane-row" oncontextmenu={onFile && search ? (event) => showFileMenu(row, event) : undefined} aria-current={row === file ? 'true' : undefined}
                      title={previous ? `${previous} → ${name}` : name} onclick={() => { if (row !== file) fileSelection = { result, file: row }; }}>
                      <span class="change-status" aria-hidden="true">{statuses[row.kind][0]}</span>
                      <span class="visually-hidden">{t(statuses[row.kind][1])}</span>
                      <span class="review-pane-ellipsis">{name}</span>
                    </button>
                    {#if onFile && search}
                      <button type="button" class="icon-button file-more" aria-haspopup="dialog" title={t('review.file.actions')}
                        aria-label={t('review.file.actionsFor', { name })} onclick={(event) => showFileMenu(row, event.currentTarget)}><Ellipsis /></button>
                    {/if}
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
        {/if}
      {:catch error}
        <p class="review-pane-message" role="alert">{errorMessage(error, t('history.filesFailed'))}</p>
      {/await}
    </section>
  {/if}
</div>

<ActionMenu bind:this={menu} label={t('history.actions')}>
  {#snippet children(close)}
    {#if menuCommit}
      {@const target = menuCommit}
      <button class="menu-item" onclick={() => { close(); void copyId(target.oid); }}><span>{t('history.copyId')}</span></button>
      {@render commitActions?.({ commit: target, isHead: target.oid === head, close })}
    {/if}
  {/snippet}
</ActionMenu>

<ActionMenu bind:this={fileMenu} label={menuFile ? t('review.file.actionsFor', { name: textOf(menuFile.path) }) : t('review.file.actions')} width={220}>
  {#snippet children(close)}
    {#if menuFile && onFile}<FileHistoryEntry path={menuFile.path} {close} onFileHistory={onFile} />{/if}
  {/snippet}
</ActionMenu>

<style>
  /* Rows off screen are skipped until they come near: thousands of commits stay light. */
  li:has(> .commit-row) {
    content-visibility: auto;
    contain-intrinsic-size: auto 50px;
  }
  .commit-row {
    min-height: 46px;
  }
  mark {
    border-radius: 2px;
    background: color-mix(in srgb, var(--amber) 32%, transparent);
    color: inherit;
  }
  .file-line {
    position: relative;
  }
  /* Beside the row it belongs to, while that row has the pointer or the keyboard. */
  .file-more {
    position: absolute;
    inset-block: 3px;
    inset-inline-end: 8px;
    background: var(--surface);
    opacity: 0;
  }
  .file-line:is(:hover, :focus-within) .file-more {
    opacity: 1;
  }
  .file-more :global(svg) {
    width: 15px;
    height: 15px;
  }
  .commit-header {
    display: flex;
    align-items: start;
    justify-content: space-between;
    gap: 8px;
  }
  .commit-body {
    margin-block: 6px 2px;
    max-width: 80ch;
    max-height: 30vh;
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .commit-body.short {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    overflow: hidden;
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
