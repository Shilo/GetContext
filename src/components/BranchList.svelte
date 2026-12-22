<script lang="ts">
  // The branch menu's list: one field that finds or creates, and the branches
  // under it. It is created each time the menu opens, and reads then.
  import { Check, Ellipsis, FolderOpen, Plus, Search } from '../icons';
  import { onMount } from 'svelte';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { LocalBranch } from '../branch-client';
  import { branchRows, folderName } from '../branches';
  import type { Branches } from '../branches.svelte';
  import type { CheckoutStatus } from '../client';
  import type { Notify } from '../notices.svelte';
  import { ago } from '../recent-work';
  import { errorText } from '../write-runner.svelte';
  import ActionMenu from './ActionMenu.svelte';
  import MergeBranchEntry from './MergeBranchEntry.svelte';

  let { checkoutId, status, branches, busy, canOpen, onOpen, onMerge, onCreate, notify, close }: {
    checkoutId: string;
    status: CheckoutStatus;
    branches: Branches;
    /** A write runs in this checkout, so nothing here may start another. */
    busy: boolean;
    /** Whether the app can show the checkout that has a branch. */
    canOpen: (checkoutId: string) => boolean;
    onOpen: (checkoutId: string) => void;
    /** Asks about merging a branch into the one on screen. */
    onMerge: (name: string) => void;
    /** Asks for the name of a new branch. */
    onCreate: () => void;
    notify: Notify;
    close: () => void;
  } = $props();

  let field: HTMLInputElement;
  let rowsElement: HTMLElement;
  let query = $state('');
  let showRemote = $state(false);
  let error = $state('');
  let rowMenu: ReturnType<typeof ActionMenu>;
  let chosen = $state.raw<LocalBranch>();
  /** What was typed when Enter came before the list. */
  let entered = '';
  const list = $derived(branches.list(checkoutId));
  const rows = $derived(list && branchRows(list, query, showRemote));
  const found = $derived(rows ? rows.local.length + rows.remote.length : 0);
  const now = Date.now() / 1000;
  const age = (committedAt: number) => ago((now - committedAt) / 60);
  const wait = $derived(busy ? t('app.writeBusy') : undefined);

  async function read() {
    error = '';
    try {
      await branches.read(checkoutId);
    } catch (failure) {
      entered = '';
      error = errorText(failure);
    }
  }
  onMount(() => void read());
  const best = () => rowsElement.querySelector<HTMLButtonElement>('button')?.click();
  $effect(() => {
    if (!rows || !entered) return;
    if (entered === query) best();
    entered = '';
  });

  const isCurrent = (branch: LocalBranch) => branch.name === status.branch;
  /** The branch is checked out in another folder, where the app opens it instead. */
  const elsewhere = (branch: LocalBranch) => Boolean(branch.checkoutPath) && !isCurrent(branch) && branch.checkoutId !== checkoutId;
  const opens = (branch: LocalBranch) => branch.checkoutId !== null && canOpen(branch.checkoutId);
  function hint(branch: LocalBranch): string {
    if (!elsewhere(branch)) return wait && !isCurrent(branch) ? wait : `${branch.name}\n${branch.subject}`;
    const path = branch.checkoutPath ?? '';
    return opens(branch) ? t('branch.opensFolder', { path }) : t('branch.unlistedFolder', { path });
  }

  function choose(branch: LocalBranch) {
    close();
    if (elsewhere(branch)) onOpen(branch.checkoutId!);
    else if (!isCurrent(branch)) void branches.switchTo(checkoutId, branch.name);
  }

  function showRowMenu(branch: LocalBranch, at: HTMLElement | MouseEvent) {
    chosen = branch;
    rowMenu.show(at);
  }

  async function copyName(name: string) {
    try {
      await navigator.clipboard.writeText(name);
      notify(t('branch.nameCopied'), { tone: 'success' });
    } catch {
      notify(t('review.file.clipboardFailed'));
    }
  }

  function keys(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.target === field) {
      // What Enter does is the marked row: the best match, or the new branch.
      if (event.key === 'Enter' && query.trim()) {
        event.preventDefault();
        if (rows || error) best();
        else entered = query;
      }
      return;
    }
    if (!(event.target instanceof HTMLButtonElement)) return;
    const row = event.target.closest<HTMLElement>('[data-branch]');
    if (row && event.target.dataset.aside !== undefined && event.key.startsWith('Arrow')) {
      // The row takes the focus, and Up and Down go on from there.
      row.querySelector('button')?.focus();
      if (event.key === 'ArrowLeft') event.preventDefault();
    } else if (row && event.key === 'ArrowRight') {
      event.preventDefault();
      row.querySelector<HTMLElement>('[data-aside]')?.focus();
    } else if ((event.key.length === 1 && event.key !== ' ' || event.key === 'Backspace') && !event.ctrlKey && !event.altKey && !event.metaKey) {
      // The key press itself still arrives, now in the field.
      field.focus();
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions: only passes keys on between the field and the rows -->
<div class="branches" onkeydown={keys}>
  <label class="search-field"><Search />
    <input bind:this={field} type="text" data-first-focus aria-label={t('branch.find')} placeholder={t('branch.find')} aria-controls="branch-rows"
      spellcheck="false" autocomplete="off" bind:value={query} oninput={() => { rowsElement.scrollTop = 0; }} />
  </label>
  <p class="visually-hidden" role="status">{query.trim() && rows ? t('branch.found', { count: found, n: formatNumber(found) }) : ''}</p>
  <div class={['scroll rows', { finding: query.trim() }]} id="branch-rows" bind:this={rowsElement} aria-busy={!list && !error}>
    {#if error}
      <p class="hint" role="alert">{error}</p>
      <button class="menu-item" onclick={read}><span>{t('app.tryAgain')}</span></button>
    {:else if !rows}
      <p class="hint" role="status">{t('branch.reading')}</p>
    {:else}
      {#each rows.local as branch (branch.name)}
        <!-- svelte-ignore a11y_no_static_element_interactions: a right-click is a second way to the ⋯ button beside it -->
        <div class="row" data-branch={branch.name} oncontextmenu={(event) => showRowMenu(branch, event)}>
          <button class="menu-item" aria-current={isCurrent(branch) ? 'true' : undefined} title={hint(branch)}
            disabled={elsewhere(branch) ? !opens(branch) : busy && !isCurrent(branch)} onclick={() => choose(branch)}>
            <span class="mark">{#if isCurrent(branch)}<Check aria-hidden="true" />{:else if elsewhere(branch)}<FolderOpen aria-hidden="true" />{/if}</span>
            <span class="label">
              <span class="name">{branch.name}</span>
              {#if elsewhere(branch)}<small>{branch.main ? t('branch.openInMain') : t('branch.openIn', { folder: folderName(branch.checkoutPath ?? '') })}</small>{/if}
            </span>
            {#if branch.ahead}<span class="sync" title={t('work.unpushedCount', { count: branch.ahead, n: formatNumber(branch.ahead) })}>↑{formatNumber(branch.ahead)}</span>{/if}
            {#if branch.behind}<span class="sync" title={t('branch.toPull', { count: branch.behind, n: formatNumber(branch.behind) })}>↓{formatNumber(branch.behind)}</span>{/if}
            <span class="age">{age(branch.committedAt)}</span>
          </button>
          <button class="icon-button" data-aside aria-label={t('branch.actionsFor', { branch: branch.name })} title={t('branch.actions')}
            aria-haspopup="dialog" onclick={(event) => showRowMenu(branch, event.currentTarget)}><Ellipsis /></button>
        </div>
      {/each}
      {#if rows.remote.length}<h2>{t('branch.remoteTitle')}</h2>{/if}
      {#each rows.remote as branch (`${branch.remote}/${branch.name}`)}
        <button class="menu-item" disabled={busy} title={wait ?? t('branch.checkOutHint', { branch: branch.name, remote: branch.remote })}
          onclick={() => { close(); void branches.checkOutRemote(checkoutId, branch); }}>
          <span class="mark"></span>
          <span class="label"><span class="name"><span class="remote">{branch.remote}/</span>{branch.name}</span></span>
          <span class="age">{age(branch.committedAt)}</span>
        </button>
      {/each}
      {#if rows.create}
        {@const name = rows.create}
        <button class="menu-item create" disabled={busy} title={wait ?? t('branch.createHint')}
          onclick={() => { close(); void branches.create(checkoutId, name); }}>
          <span class="mark"><Plus aria-hidden="true" /></span><span class="label">{t('branch.createNamed', { branch: name })}</span>
        </button>
      {/if}
      {#if rows.folded}
        <button class="menu-item more" onclick={() => { showRemote = true; field.focus(); }}>
          <span class="mark"></span><span>{t('branch.showRemote', { count: rows.folded, n: formatNumber(rows.folded) })}</span>
        </button>
      {/if}
      {#if rows.hidden}<p class="hint">{t('branch.moreHidden', { count: rows.hidden, n: formatNumber(rows.hidden) })}</p>
      {:else if list?.truncated}<p class="hint">{t('branch.truncated')}</p>{/if}
    {/if}
  </div>
</div>
<hr class="menu-rule" />
<!-- With something typed, the list itself offers the branch by that name. -->
{#if !query.trim()}
  <button class="menu-item" disabled={busy} title={wait ?? t('branch.createHint')} onclick={() => { close(); onCreate(); }}><span>{t('commands.createBranch')}</span></button>
{/if}

<!-- Its keys are its own: the menu around it would move twice. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="row-menu" onkeydown={(event) => event.stopPropagation()}>
  <ActionMenu bind:this={rowMenu} width={260} label={t('branch.actionsFor', { branch: chosen?.name ?? '' })}>
    {#snippet children(closeRow)}
      {#if chosen}
        {@const branch = chosen}
        {@const leave = (action: () => void) => { closeRow(); close(); action(); }}
        <button class="menu-item" onclick={() => leave(() => branches.askCreate(checkoutId, { start: branch }))}><span>{t('branch.newFrom')}</span></button>
        <MergeBranchEntry name={branch.name} current={status.branch} disabled={busy || status.operation !== null}
          close={() => { closeRow(); close(); }} {onMerge} />
        <button class="menu-item" onclick={() => leave(() => void copyName(branch.name))}><span>{t('branch.copyName')}</span></button>
        <button class="menu-item" disabled={busy || elsewhere(branch)}
          title={wait ?? (elsewhere(branch) ? t('branch.inUse', { path: branch.checkoutPath ?? '' }) : undefined)}
          onclick={() => leave(() => branches.askRename(checkoutId, branch))}><span>{t('branch.rename')}</span></button>
        <button class="menu-item" disabled={busy || isCurrent(branch) || elsewhere(branch)}
          title={wait ?? (isCurrent(branch) ? t('branch.deleteCurrent') : elsewhere(branch) ? t('branch.inUse', { path: branch.checkoutPath ?? '' }) : undefined)}
          onclick={() => leave(() => void branches.remove(checkoutId, branch))}><span>{t('branch.delete')}</span></button>
      {/if}
    {/snippet}
  </ActionMenu>
</div>

<style>
  .branches { display: flex; flex-direction: column; gap: 6px; min-height: 0; }
  /* The field's frame shows the focus. */
  .search-field input:focus-visible { outline: 0; }
  .search-field:focus-within { box-shadow: inset 0 0 0 1px var(--focus); border-color: var(--focus); }
  .rows { max-height: min(440px, 60vh); }
  .row { position: relative; content-visibility: auto; contain-intrinsic-size: auto 34px; }
  .row .menu-item { padding-inline-end: 40px; }
  .menu-item[aria-current] { background: var(--row-selected); color: var(--selected-label); }
  .branches:has(input:focus) .finding > .row:first-child .menu-item, .branches:has(input:focus) .finding > .menu-item:first-child { box-shadow: inset 0 0 0 1px var(--selected-line); }
  .mark { display: grid; flex: 0 0 16px; color: var(--accent); }
  .label { flex: 1; display: grid; }
  .name { font: 13px/18px var(--code); }
  .remote, .age, .sync, small { color: var(--ink2); }
  .age, .sync, small { font-size: 12px; line-height: 16px; }
  .age, .sync { flex: none; font-variant-numeric: tabular-nums; }
  small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  [aria-current] .age, [aria-current] .sync { color: inherit; }
  .more { color: var(--ink2); }
  .row .icon-button { position: absolute; inset-block: 0; right: 4px; margin: auto 0; height: 28px; opacity: 0; }
  .row:hover .icon-button, .row:focus-within .icon-button { opacity: 1; }
  @media (hover: none) { .row .icon-button { opacity: 1; } }
</style>
