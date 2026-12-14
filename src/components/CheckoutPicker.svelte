<script lang="ts">
  import { tick } from 'svelte';
  import { t, getLocale } from 'whisper-i18n/svelte';
  import { intl } from 'whisper-i18n';
  import { ArrowLeft, Check, ChevronRight, FolderGit2, Search } from '@lucide/svelte';
  import { checkoutLabel, choicesFor, searchCheckouts, toolNames } from '../checkouts';
  import type { RecentWork, WorkSummary } from '../recent-work';
  import type { Repository } from '../client';

  let { repositories, summaries, work, writing, selectedId, onSelect, onCommands }: {
    repositories: readonly Repository[];
    selectedId: string | undefined;
    work: RecentWork;
    summaries: ReadonlyMap<string, WorkSummary>;
    writing: ReadonlySet<string>;
    onCommands: () => void;
    onSelect: (id: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let searchInput = $state<HTMLInputElement>();
  let browseButton = $state<HTMLButtonElement>();
  let results = $state<HTMLElement>();
  let snapshot = $state.raw<Repository[]>([]);
  let repositoryId = $state<string>();
  let browsing = $state(false);
  let query = $state('');
  let highlightedId = $state<string>();
  let open = $state(false);
  let pressedBackdrop = false;

  const catalog = $derived(snapshot.map((saved) => {
    const current = repositories.find((repo) => repo.id === saved.id && !repo.hidden);
    const currentCheckouts = new Map(current?.checkouts.map((checkout) => [checkout.id, checkout]));
    return {
      ...saved,
      available: current?.available ?? false,
      checkouts: saved.checkouts.map((checkout) => ({
        ...checkout, available: currentCheckouts.get(checkout.id)?.available ?? false,
      })),
    };
  }));
  const currentRepository = $derived(catalog.find((repo) => repo.id === repositoryId));
  const choices = $derived(choicesFor(query.trim() ? catalog : currentRepository ? [currentRepository] : []));
  const matches = $derived(searchCheckouts(choices, query.replaceAll('·', ' ')));
  const highlightedIndex = $derived(matches.findIndex(({ checkout }) => checkout.id === highlightedId));

  export function show(initialRepositoryId?: string) {
    pressedBackdrop = false;
    const byName = intl('Collator', undefined, getLocale()).compare;
    snapshot = repositories.filter((repo) => !repo.hidden)
      .map(repo => ({
        ...repo,
        checkouts: repo.checkouts.map(checkout => {
          const last = summaries.get(checkout.id);
          return last ? { ...checkout, branch: last.branch, head: last.head } : checkout;
        }),
      }))
      .sort((a, b) => byName(a.name, b.name) || byName(a.path, b.path));
    repositoryId = initialRepositoryId ?? snapshot[0]?.id;
    highlightedId = selectedId;
    browsing = !repositoryId;
    query = '';
    open = true;
    dialog.showModal();
    void tick().then(() => browsing ? browseButton?.focus() : searchInput?.focus());
  }

  function close() {
    if (dialog.open) return;
    open = false;
    snapshot = [];
  }

  async function browse() {
    browsing = !browsing;
    query = '';
    await tick();
    if (browsing) browseButton?.focus({ preventScroll: true });
    else searchInput?.focus({ preventScroll: true });
  }

  async function enterRepository(id: string) {
    repositoryId = id;
    highlightedId = catalog.find(repo => repo.id === id)?.checkouts[0]?.id;
    await browse();
  }

  function choose(id: string) {
    onSelect(id);
    dialog.close();
  }

  function searchKey(event: KeyboardEvent) {
    if (event.isComposing || !matches.length) return;
    if (event.key === 'Enter' && highlightedIndex >= 0) {
      event.preventDefault();
      choose(matches[highlightedIndex].checkout.id);
    }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const direction = event.key === 'ArrowDown' ? 1 : -1;
      const next = highlightedIndex < 0
        ? direction > 0 ? 0 : matches.length - 1
        : (highlightedIndex + direction + matches.length) % matches.length;
      highlightedId = matches[next].checkout.id;
      results?.children[next]?.scrollIntoView({ block: 'nearest' });
    }
  }

  function searchChanged(event: Event & { currentTarget: HTMLInputElement }) {
    query = event.currentTarget.value;
    highlightedId = matches[0]?.checkout.id;
  }

  function repositoryKeys(event: KeyboardEvent) {
    if (!browsing || !results || !['ArrowUp', 'ArrowDown'].includes(event.key)) return;
    const buttons = [...results.querySelectorAll('button')];
    if (!buttons.length) return;
    event.preventDefault();
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.key === 'ArrowDown' ? index + 1 : index < 0 ? buttons.length - 1 : index - 1;
    buttons[(next + buttons.length) % buttons.length].focus();
  }

  function isBackdrop(event: MouseEvent) {
    if (event.target !== dialog) return false;
    const bounds = dialog.getBoundingClientRect();
    return event.clientX < bounds.left || event.clientX > bounds.right ||
      event.clientY < bounds.top || event.clientY > bounds.bottom;
  }

  function clickBackdrop(event: MouseEvent) {
    if (pressedBackdrop && isBackdrop(event)) dialog.close();
    pressedBackdrop = false;
  }
</script>

<dialog
  bind:this={dialog}
  id="checkout-picker"
  class="popover checkout-picker"
  aria-label={t('picker.title')}
  aria-describedby={open && !browsing ? 'checkout-help' : undefined}
  onclose={close}
  onkeydown={repositoryKeys}
  onpointerdown={(event) => { pressedBackdrop = isBackdrop(event); }}
  onclick={clickBackdrop}
>
  {#if open}
    <div class="popover-content picker-content">
      <div class="picker-tools">
        <button class="button" bind:this={browseButton} onclick={browse}>
          {#if browsing}<ArrowLeft /> {t('picker.back')}{:else}<FolderGit2 /> {t('picker.browse')}{/if}
        </button>
        <button class="button" onclick={() => { dialog.close(); onCommands(); }}>{t('picker.commands')} <kbd>Ctrl K</kbd></button>
      </div>

      {#if !browsing}
        <div class="search-field">
          <Search />
          <input
            bind:this={searchInput}
            value={query}
            oninput={searchChanged}
            onkeydown={searchKey}
            role="combobox"
            aria-label={t('picker.search')}
            aria-autocomplete="list"
            aria-expanded="true"
            aria-controls="checkout-results"
            aria-activedescendant={highlightedIndex < 0 ? undefined : `checkout-option-${highlightedIndex}`}
            placeholder={t('picker.search')}
            title={t('picker.searchHint')}
            spellcheck="false"
            autocomplete="off"
          />
        </div>
      {/if}

      <h2 class="picker-heading" id="picker-heading">
        {browsing ? t('picker.repositories') : query.trim() ? t('picker.matching') : currentRepository?.name ?? t('picker.checkouts')}
      </h2>

      {#if browsing}
        <div class="picker-results" bind:this={results}>
          {#each catalog as repo (repo.id)}
            <button class="picker-row" onclick={() => enterRepository(repo.id)}>
              <FolderGit2 />
              <span class="picker-label">
                <strong>{repo.name}</strong>
                <span class="path" title={repo.path}>{repo.path}</span>
              </span>
              {#if !repo.available}<span class="muted">{t('picker.unavailable')}</span>{/if}
              <ChevronRight />
            </button>
          {:else}
            <p class="picker-empty">{t('picker.noRepositories')}</p>
          {/each}
        </div>
      {:else}
        <div class="picker-results" id="checkout-results" role="listbox" aria-labelledby="picker-heading" bind:this={results}>
          {#each matches as { repository, checkout }, index (checkout.id)}
            {@const row = work.all.get(checkout.id)}
            <button
              type="button"
              role="option"
              tabindex="-1"
              id={`checkout-option-${index}`}
              aria-selected={highlightedId === checkout.id}
              aria-current={checkout.id === selectedId ? 'true' : undefined}
              class={['picker-row', { highlighted: highlightedId === checkout.id }]}
              onclick={() => choose(checkout.id)}
            >
              <span class="current-mark" aria-hidden="true">{#if checkout.id === selectedId}<Check />{/if}</span>
              <span class="picker-label">
                <strong>{#if query.trim()}{repository.name} · {/if}{checkoutLabel(checkout)}</strong>
                <span class="path" title={checkout.path}>{checkout.path}</span>
              </span>
              <span class="picker-meta">
                {[
                  !repository.available || !checkout.available ? t('picker.unavailable') : '',
                  writing.has(checkout.id) ? t('picker.filesChanged') : '',
                  row?.draft ? t('work.draftNote') : '',
                  row?.noteCount ? t('work.notes', { count: row.noteCount }) : '',
                  row?.toReview ? t('work.toReviewCount', { count: row.toReview }) : '',
                  row?.uncommitted ? t('work.uncommittedCount', { count: row.uncommitted }) : '',
                ].filter(Boolean).join(' · ')}
                {#if checkout.tool || checkout.main}
                  <span>{checkout.tool ? toolNames[checkout.tool] : t('picker.mainCheckout')}</span>
                {/if}
              </span>
            </button>
          {/each}
        </div>
        <p id="checkout-help" hidden>{t('picker.help')}</p>
        {#if !matches.length}<p class="picker-empty" role="status">{t('picker.noMatches')}</p>{/if}
      {/if}
    </div>
  {/if}
</dialog>
