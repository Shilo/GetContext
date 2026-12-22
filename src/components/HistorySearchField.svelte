<script lang="ts">
  // The row above the commit list: a search field, the file the list is
  // limited to, and what the search found.
  import { Search, X } from '../icons';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { textOf } from '../review-client';
  import type { HistorySearch } from './history-search.svelte';

  let { search, onClearFile, onList }: {
    search: HistorySearch;
    onClearFile: () => void;
    /** Moves the keyboard into the list below; `open` also shows the first commit. */
    onList: (open: boolean) => void;
  } = $props();

  let field: HTMLInputElement;
  const file = $derived(search.file && textOf(search.file));
  const count = $derived(search.found?.commits.length ?? 0);

  export function focus() {
    field.focus();
    field.select();
  }

  function keys(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Escape' && search.active) {
      event.preventDefault();
      event.stopPropagation();
      if (search.text) search.type('');
      else onClearFile();
    } else if ((event.key === 'ArrowDown' || event.key === 'Enter') && !search.busy) {
      event.preventDefault();
      onList(event.key === 'Enter');
    }
  }
</script>

<div class="history-search">
  <label class="search-field"><Search />
    <input bind:this={field} type="search" aria-label={t('history.search')} placeholder={t('history.search')} spellcheck="false" autocomplete="off"
      title={t('history.searchHint')} value={search.text} oninput={(event) => search.type(event.currentTarget.value)} onkeydown={keys} />
  </label>
  {#if search.file && file}
    <span class="file-filter" title={file}>
      <span>{t('history.file.chip', { name: file.slice(file.lastIndexOf('/') + 1) })}</span>
      <button class="icon-button" aria-label={t('history.file.clear')} title={t('history.file.clear')} onclick={onClearFile}><X /></button>
    </span>
  {/if}
  {#if search.active}
    <p class="review-pane-meta" role="status">
      {#if search.busy}{t('history.searching')}
      {:else if search.found}{t(search.found.next === null ? 'history.matches' : 'history.matchesSoFar', { count, n: formatNumber(count) })}{/if}
    </p>
  {/if}
</div>

<style>
  .history-search { flex: none; display: grid; gap: 6px; padding: 8px; border-bottom: 1px solid var(--line); }
  .search-field { min-width: 0; }
  /* The border of the row says where the keyboard is. */
  .history-search .search-field input:focus-visible { outline: 0; }
  p { margin: 0 4px; min-height: 18px; }
  .file-filter { display: inline-flex; align-items: center; justify-self: start; max-width: 100%; min-width: 0; padding-inline-start: 9px; border-radius: 6px; background: var(--selected); color: var(--selected-label); font-size: 13px; }
  .file-filter span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file-filter .icon-button { flex: none; color: inherit; }
</style>
