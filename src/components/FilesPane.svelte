<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { ChevronDown, ChevronRight, Ellipsis, File, Folder, GitBranch, Link2 } from '../icons';
  import ActionMenu from './ActionMenu.svelte';
  import CodeFile from './CodeFile.svelte';
  import FileHistoryEntry from './FileHistoryEntry.svelte';
  import type { ViewerOptions } from '../diff/viewer';
  import { onDisk, onlyOnDisk } from './disk-tree';
  import { navigateRows, childPath, errorMessage, formatSize, imageMimeType, pathKey, refLabel } from './review-pane';
  import { bytesOf, textOf, type BinaryResponse, type FileMetadata, type ReviewClient, type ReviewRef, type TreeEntry } from '../review-client';
  import type { FileChange } from '../client';
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import './review-pane.css';

  let { checkoutId, client, revision, files, theme, site, onFileHistory, onOpenWeb }: {
    checkoutId: string;
    client: ReviewClient;
    /** Changes when a newer read of the checkout is shown. Open folders and the open file stay. */
    revision: number;
    /** The checkout's uncommitted changes, which make HEAD's tree the files on disk. */
    files: readonly FileChange[];
    theme: ViewerOptions['theme'];
    /** What the remote's website is called, when there is one to open a file on. */
    site?: string;
    onFileHistory?: (path: number[]) => void;
    onOpenWeb?: (path: string) => void;
  } = $props();

  interface Directory {
    /** Kept while the folder is read again, so nothing blinks. */
    entries?: TreeEntry[];
    commit: string | null;
    error?: string;
  }

  interface SelectedFile {
    path: number[];
    parents: { path: number[]; name: number[] }[];
    entry: TreeEntry;
  }

  const id = $props.id();
  const head = bytesOf('HEAD');
  const endings: Record<NonNullable<FileMetadata['line_endings']>, WhisperKey> = {
    none: 'files.endings.none', lf: 'files.endings.lf', crlf: 'files.endings.crlf', mixed: 'files.endings.mixed',
  };
  /** 'disk', 'head', a ref's path key, or 'custom' for a typed one. */
  let source = $state('disk');
  let chosen = $state.raw(head);
  let customText = $state('');
  let selected = $state.raw<SelectedFile>();
  let failedImage = $state.raw<BinaryResponse<FileMetadata>>();
  const refs = $derived(client.refs(checkoutId));
  /** Folders read so far, by path key. The root's is the empty string. */
  const directories = new SvelteMap<string, Directory>();
  const open = new SvelteSet<string>();
  const root = $derived(directories.get(''));
  const commit = $derived(root?.commit ?? null);
  const disk = $derived(source === 'disk');
  // A commit's file never changes. One on disk is read again with the page.
  const content = $derived.by(() => {
    if (!selected || selected.entry.kind === 'submodule') return undefined;
    if (disk) {
      void revision;
      return client.file(checkoutId, selected.path);
    }
    return commit ? client.file(checkoutId, selected.path, bytesOf(commit)) : undefined;
  });

  let menu: ReturnType<typeof ActionMenu>;
  /** The file the menu was opened for: the open one, or a right-clicked row. */
  let menuFile = $state.raw<{ path: number[]; name: string }>();
  /** A file that no commit has yet has no history and no page on the website. */
  const known = (entry: TreeEntry) => entry.kind !== 'submodule' && !onlyOnDisk(entry) && Boolean(onFileHistory);

  function showMenu(path: number[], entry: TreeEntry, at: HTMLElement | MouseEvent) {
    menuFile = { path, name: textOf(entry.name) };
    menu.show(at);
  }

  let request = 0;
  onDestroy(() => { request += 1; });

  $effect(() => {
    void revision;
    void chosen;
    untrack(() => void renew());
  });

  /** Reads the root again, then every folder that is open. */
  async function renew() {
    const mine = ++request;
    await read(mine, [], true);
  }

  async function read(mine: number, path: number[], committed: boolean) {
    const key = pathKey(path);
    const before = directories.get(key);
    if (!before) directories.set(key, { commit: null });
    try {
      // Below the root, the root's commit is read, so one tree never mixes two.
      const tree = committed
        ? await client.tree(checkoutId, path.length && commit ? bytesOf(commit) : chosen, path)
        : { commit, entries: [] };
      if (mine !== request) return;
      const entries = disk ? onDisk(tree.entries, path, files) : tree.entries;
      directories.set(key, { entries, commit: tree.commit });
      await Promise.all(entries.filter((entry) => entry.kind === 'directory').flatMap((entry) => {
        const child = childPath(path, entry.name);
        return open.has(pathKey(child)) ? [read(mine, child, !onlyOnDisk(entry))] : [];
      }));
    } catch (error) {
      if (mine === request) directories.set(key, { commit: before?.commit ?? null, entries: before?.entries, error: errorMessage(error, t(path.length ? 'files.folderFailed' : 'files.treeFailed')) });
    }
  }

  function show(from: string, next: number[]) {
    source = from;
    chosen = [...next];
    selected = undefined;
    directories.clear();
    open.clear();
  }

  function chooseRef(key: string, options: ReviewRef[]) {
    // "Other ref" shows nothing new until one is typed.
    if (key === 'custom') show(key, chosen);
    else show(key, options.find((option) => pathKey(option.name) === key)?.name ?? head);
  }

  function submitRevision(event: SubmitEvent) {
    event.preventDefault();
    if (!(event.currentTarget instanceof HTMLFormElement)) return;
    customText = String(new FormData(event.currentTarget).get('revision') ?? '').trim();
    if (customText) show('custom', bytesOf(customText));
  }

  function toggleDirectory(path: number[], entry: TreeEntry) {
    const key = pathKey(path);
    if (open.delete(key)) return;
    open.add(key);
    if (!directories.get(key)?.entries) void read(request, path, !onlyOnDisk(entry));
  }

  async function revealDirectory(parents: SelectedFile['parents']) {
    for (const parent of parents) open.add(pathKey(parent.path));
    await tick();
    const target = parents.at(-1);
    document.getElementById(target ? `${id}-${pathKey(target.path)}` : `${id}-tree`)?.focus();
  }

  function previewImage(image: HTMLImageElement, bytes: Uint8Array<ArrayBuffer>, type: string) {
    const url = URL.createObjectURL(new Blob([bytes], { type }));
    image.src = url;
    return () => URL.revokeObjectURL(url);
  }
</script>

{#snippet refPicker(options: ReviewRef[], disabled: boolean, hasMore = false)}
  <select class="review-pane-action ref-select" aria-label={t('files.revision')} value={source} {disabled}
    onchange={(event) => chooseRef(event.currentTarget.value, options)}>
    <option value="disk">{t('files.onDisk')}</option>
    <option value="head">HEAD</option>
    {#each options as option (pathKey(option.name))}
      <option value={pathKey(option.name)} title={textOf(option.name)}>{refLabel(option.name)}</option>
    {/each}
    <option value="custom">{t('files.otherRef')}</option>
  </select>
  {#if source === 'custom'}
    <form class="ref-form" onsubmit={submitRevision}>
      <input class="review-pane-action revision-input" name="revision" aria-label={t('files.refInput')} value={customText} required />
      <button type="submit" class="review-pane-action">{t('files.go')}</button>
    </form>
  {:else if hasMore}
    <p class="review-pane-meta ref-note">{t('files.refNote')}</p>
  {/if}
{/snippet}

{#snippet treeRows(entries: TreeEntry[], parents: SelectedFile['parents'])}
  {@const foldersFirst = entries.toSorted((left, right) => Number(right.kind === 'directory') - Number(left.kind === 'directory'))}
  <ul class={['review-pane-rows', { nested: parents.length > 0 }]}>
    {#each foldersFirst as entry (pathKey(entry.name))}
      {@const path = childPath(parents.at(-1)?.path ?? [], entry.name)}
      {@const key = pathKey(path)}
      {@const name = textOf(entry.name)}
      <li>
        {#if entry.kind === 'directory'}
          {@const directory = directories.get(key)}
          <button id={`${id}-${key}`} type="button" class="review-pane-row tree-row" aria-expanded={open.has(key)}
            title={name} onclick={() => toggleDirectory(path, entry)}>
            {#if open.has(key)}<ChevronDown size={13} aria-hidden="true" />{:else}<ChevronRight size={13} aria-hidden="true" />{/if}
            <Folder size={15} aria-hidden="true" />
            <span class="review-pane-ellipsis">{name}</span>
          </button>
          {#if open.has(key)}
            {#if directory?.error}
              <div class="folder-message">
                <p class="review-pane-meta" role="alert">{directory.error}</p>
                <button type="button" class="review-pane-action" onclick={() => read(request, path, !onlyOnDisk(entry))}>{t('files.retryFolder')}</button>
              </div>
            {:else if !directory?.entries}
              <p class="review-pane-message folder-message" role="status">{t('files.loadingFolder')}</p>
            {:else if directory.entries.length}
              {@render treeRows(directory.entries, [...parents, { path, name: entry.name }])}
            {:else}
              <p class="review-pane-message folder-message">{t('files.emptyFolder')}</p>
            {/if}
          {/if}
        {:else}
          <button type="button" class="review-pane-row tree-row tree-file" title={name}
            aria-current={selected && pathKey(selected.path) === key ? 'true' : undefined}
            oncontextmenu={known(entry) ? (event) => showMenu(path, entry, event) : undefined}
            onclick={() => { if (!selected || pathKey(selected.path) !== key) selected = { path, parents, entry }; }}>
            {#if entry.kind === 'symlink'}<Link2 size={15} aria-hidden="true" />
            {:else if entry.kind === 'submodule'}<GitBranch size={15} aria-hidden="true" />
            {:else}<File size={15} aria-hidden="true" />{/if}
            <span class="review-pane-ellipsis">{name}</span>
          </button>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<div class="review-pane-workspace">
  <section class="review-pane-list" aria-label={t('files.tree')}>
    <div class="review-pane-header ref-header">
      {#await refs}
        {@render refPicker([], true)}
      {:then data}
        {@render refPicker(data.refs, false, data.has_more)}
      {:catch error}
        {@render refPicker([], false)}
        <p class="review-pane-meta ref-note" role="alert">{errorMessage(error, t('files.refsFailed'))}</p>
      {/await}
    </div>
    <div class="review-pane-scroll" id={`${id}-tree`} tabindex="-1" {@attach navigateRows}>
      {#if root?.error}<p class="review-pane-message" role="alert">{root.error}</p>{/if}
      {#if !root?.entries}
        {#if !root?.error}<p class="review-pane-message" role="status">{t('files.loading')}</p>{/if}
      {:else if root.entries.length}
        {@render treeRows(root.entries, [])}
      {:else}
        <p class="review-pane-message">{disk ? t('files.noFilesOnDisk') : commit ? t('files.noFiles') : t('files.noCommits')}</p>
      {/if}
    </div>
  </section>

  <section class="review-pane-detail" aria-label={t('files.preview')}>
    {#if selected}
        {@const current = selected}
        {@const name = textOf(current.entry.name)}
        <header class="review-pane-header file-header">
          <nav aria-label={t('files.path')}>
            <ol class="breadcrumbs">
              <li><button type="button" onclick={() => revealDirectory([])}>{t('files.root')}</button></li>
              {#each current.parents as parent, index (pathKey(parent.path))}
                <li><button type="button" onclick={() => revealDirectory(current.parents.slice(0, index + 1))}>{textOf(parent.name)}</button></li>
              {/each}
              <li aria-current="page">{name}</li>
            </ol>
          </nav>
          <div class="review-pane-meta file-meta">
            {#if content}
              {#await content then file}
                {#if !file.metadata.too_large && !file.metadata.binary && !file.metadata.lfs && file.bytes.length}
                  <span>{formatSize(file.metadata.size)}{file.metadata.line_endings ? ` · ${t(endings[file.metadata.line_endings])}` : ''}</span>
                {/if}
              {:catch}
                <!-- The preview reports the read error. -->
              {/await}
            {/if}
            {#if !disk && commit}<code title={commit}>{commit.slice(0, 8)}</code>{/if}
            {#if current.entry.kind === 'symlink'}<span>{t('files.symlink')}</span>{/if}
          </div>
          {#if known(current.entry)}
            <button type="button" class="button file-actions" aria-haspopup="dialog" title={t('review.file.actions')}
              aria-label={t('review.file.actionsFor', { name })} onclick={(event) => showMenu(current.path, current.entry, event.currentTarget)}><Ellipsis /></button>
          {/if}
        </header>
        <div class="review-pane-scroll">
          {#if !content}
            {@const [before, after] = t('files.submodule', { oid: '\0' }).split('\0')}
            <p class="review-pane-message">{before}<code>{current.entry.oid}</code>{after}</p>
          {:else}
            {#await content}
              <p class="review-pane-message" role="status">{t('files.loadingFile')}</p>
            {:then file}
              {@const metadata = file.metadata}
              {@const mime = current.entry.kind === 'file' && imageMimeType(file.bytes)}
              {#if metadata.too_large}
                <p class="review-pane-message">{t('files.tooLarge', { size: formatSize(metadata.size) })}</p>
              {:else if metadata.lfs}
                <p class="review-pane-message">{t('files.lfs', { size: formatSize(metadata.lfs.size) })}</p>
              {:else if mime && failedImage !== file}
                <img class="file-image" alt={name} {@attach (element) => previewImage(element, file.bytes, mime)} onerror={() => failedImage = file} />
              {:else if mime}
                <p class="review-pane-message">{t('files.imageUnavailable', { size: formatSize(metadata.size) })}</p>
              {:else if metadata.binary}
                <p class="review-pane-message">{t('files.binary', { size: formatSize(metadata.size) })}</p>
              {:else if !file.bytes.length}
                <p class="review-pane-message">{t('files.empty')}</p>
              {:else}
                <CodeFile path={textOf(current.path)} text={textOf(file.bytes)} {theme} />
              {/if}
            {:catch error}
              <p class="review-pane-message" role="alert">{errorMessage(error, t('files.failed'))}</p>
            {/await}
          {/if}
        </div>
    {:else if root?.entries?.length}
      <p class="review-pane-message">{t('files.select')}</p>
    {/if}
  </section>
</div>

<ActionMenu bind:this={menu} label={menuFile ? t('review.file.actionsFor', { name: menuFile.name }) : t('review.file.actions')} width={240}>
  {#snippet children(close)}
    {#if menuFile}
      {@const file = menuFile}
      {#if onFileHistory}<FileHistoryEntry path={file.path} {close} {onFileHistory} />{/if}
      {#if site && onOpenWeb}
        <button class="menu-item" onclick={() => { close(); onOpenWeb(textOf(file.path)); }}><span>{t('history.viewOn', { site })}</span></button>
      {/if}
    {/if}
  {/snippet}
</ActionMenu>

<style>
  .ref-header {
    padding-block: 8px;
  }
  .ref-select {
    width: 100%;
  }
  .ref-form {
    display: flex;
    gap: 4px;
    margin-top: 6px;
  }
  .revision-input {
    flex: 1;
    min-width: 0;
    cursor: text;
  }
  .ref-note {
    margin: 6px 0 0;
  }
  .tree-row :global(svg) {
    flex: none;
    color: var(--muted);
  }
  .tree-file {
    padding-inline-start: 33px;
  }
  .nested {
    padding: 0 0 0 13px;
  }
  .folder-message {
    margin-inline-start: 20px;
    padding: 4px 8px;
  }
  .file-header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 16px;
    padding-block: 8px;
  }
  .breadcrumbs, .file-meta {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 8px;
    overflow-wrap: anywhere;
  }
  .breadcrumbs {
    list-style: none;
    margin: 0;
    padding: 0;
    font: var(--fs-sm, 12px)/1.5 var(--font-mono, monospace);
  }
  .breadcrumbs li + li::before {
    content: '/';
    margin-inline-end: 8px;
    color: var(--muted);
  }
  .breadcrumbs button {
    padding: 2px;
    border: 0;
    border-radius: var(--r-sm, 4px);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .breadcrumbs button:hover {
    background: var(--hover);
    color: var(--label);
  }
  .file-meta {
    margin-inline-start: auto;
  }
  .file-actions {
    align-self: center;
    min-height: 24px;
    padding: 2px 6px;
    margin-block: -2px;
  }
  .file-image {
    display: block;
    max-width: calc(100% - 28px);
    max-height: 100%;
    margin: 14px auto;
    object-fit: contain;
  }
</style>
