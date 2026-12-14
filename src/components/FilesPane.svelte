<script lang="ts">
  import { tick } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { ChevronDown, ChevronRight, File, Folder, GitBranch, Link2 } from '@lucide/svelte';
  import { navigateRows, childPath, errorMessage, formatSize, imageMimeType, pathKey, refLabel } from './review-pane';
  import { bytesOf, textOf, type BinaryResponse, type FileMetadata, type ReviewClient, type ReviewRef, type ReviewTree, type TreeEntry } from '../review-client';
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import './review-pane.css';

  let { checkoutId, client }: { checkoutId: string; client: ReviewClient } = $props();

  interface Directory {
    open: boolean;
    request: Promise<ReviewTree>;
  }

  interface SelectedFile {
    tree: ReviewTree;
    path: number[];
    parents: { path: number[]; name: number[] }[];
    entry: TreeEntry;
  }

  const id = $props.id();
  const head = bytesOf('HEAD');
  const directoryStates = new WeakMap<ReviewTree, SvelteMap<string, Directory>>();
  const endings: Record<NonNullable<FileMetadata['line_endings']>, WhisperKey> = {
    none: 'files.endings.none', lf: 'files.endings.lf', crlf: 'files.endings.crlf', mixed: 'files.endings.mixed',
  };
  let revisionChoice = $state.raw<{ checkoutId: string; key: string; revision: number[]; customText?: string }>();
  let selected = $state.raw<SelectedFile>();
  let failedImage = $state.raw<BinaryResponse<FileMetadata>>();
  let ref = $derived(revisionChoice?.checkoutId === checkoutId ? revisionChoice : undefined);
  let revision = $derived(ref?.revision ?? head);
  let refs = $derived(client.refs(checkoutId));
  let root = $derived(client.tree(checkoutId, revision, []));

  function chooseRef(key: string, options: ReviewRef[]) {
    const match = options.find((option) => pathKey(option.name) === key);
    revisionChoice = { checkoutId, key, revision: key === 'custom' ? revision : (match?.name ?? head) };
  }

  function submitRevision(event: SubmitEvent) {
    event.preventDefault();
    if (!(event.currentTarget instanceof HTMLFormElement)) return;
    const customText = String(new FormData(event.currentTarget).get('revision') ?? '').trim();
    if (customText) revisionChoice = { checkoutId, key: 'custom', revision: bytesOf(customText), customText };
  }

  function directories(tree: ReviewTree) {
    const state = directoryStates.get(tree) ?? new SvelteMap<string, Directory>();
    directoryStates.set(tree, state);
    return state;
  }

  function loadDirectory(state: SvelteMap<string, Directory>, commit: string, path: number[]) {
    state.set(pathKey(path), { open: true, request: client.tree(checkoutId, bytesOf(commit), path) });
  }

  function toggleDirectory(state: SvelteMap<string, Directory>, commit: string, path: number[]) {
    const key = pathKey(path);
    const current = state.get(key);
    if (current) state.set(key, { ...current, open: !current.open });
    else loadDirectory(state, commit, path);
  }

  async function revealDirectory(tree: ReviewTree, parents: SelectedFile['parents']) {
    const state = directories(tree);
    const request = root;
    for (const parent of parents) {
      const key = pathKey(parent.path);
      const directory = state.get(key);
      if (directory && !directory.open) state.set(key, { ...directory, open: true });
    }
    await tick();
    if (request !== root) return;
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
  <select class="review-pane-action ref-select" aria-label={t('files.revision')} value={ref?.key ?? ''} {disabled}
    onchange={(event) => chooseRef(event.currentTarget.value, options)}>
    <option value="">HEAD</option>
    {#each options as option (pathKey(option.name))}
      <option value={pathKey(option.name)} title={textOf(option.name)}>{refLabel(option.name)}</option>
    {/each}
    <option value="custom">{t('files.otherRef')}</option>
  </select>
  {#if ref?.key === 'custom'}
    <form class="ref-form" onsubmit={submitRevision}>
      <input class="review-pane-action revision-input" name="revision" aria-label={t('files.refInput')} value={ref.customText ?? ''} required />
      <button type="submit" class="review-pane-action">{t('files.go')}</button>
    </form>
  {:else if hasMore}
    <p class="review-pane-meta ref-note">{t('files.refNote')}</p>
  {/if}
{/snippet}

{#snippet treeRows(tree: ReviewTree, commit: string, entries: TreeEntry[], parents: SelectedFile['parents'], state: SvelteMap<string, Directory>)}
  {@const foldersFirst = entries.toSorted((left, right) => Number(right.kind === 'directory') - Number(left.kind === 'directory'))}
  <ul class={['review-pane-rows', { nested: parents.length > 0 }]}>
    {#each foldersFirst as entry (pathKey(entry.name))}
      {@const path = childPath(parents.at(-1)?.path ?? [], entry.name)}
      {@const key = pathKey(path)}
      {@const name = textOf(entry.name)}
      <li>
        {#if entry.kind === 'directory'}
          {@const directory = state.get(key)}
          <button id={`${id}-${key}`} type="button" class="review-pane-row tree-row" aria-expanded={directory?.open ?? false}
            title={name} onclick={() => toggleDirectory(state, commit, path)}>
            {#if directory?.open}<ChevronDown size={13} aria-hidden="true" />{:else}<ChevronRight size={13} aria-hidden="true" />{/if}
            <Folder size={15} aria-hidden="true" />
            <span class="review-pane-ellipsis">{name}</span>
          </button>
          {#if directory?.open}
            {#await directory.request}
              <p class="review-pane-message folder-message" role="status">{t('files.loadingFolder')}</p>
            {:then child}
              {#if child.entries.length}
                {@render treeRows(tree, commit, child.entries, [...parents, { path, name: entry.name }], state)}
              {:else}
                <p class="review-pane-message folder-message">{t('files.emptyFolder')}</p>
              {/if}
            {:catch error}
              <div class="folder-message">
                <p class="review-pane-meta" role="alert">{errorMessage(error, t('files.folderFailed'))}</p>
                <button type="button" class="review-pane-action" onclick={() => loadDirectory(state, commit, path)}>{t('files.retryFolder')}</button>
              </div>
            {/await}
          {/if}
        {:else}
          <button type="button" class="review-pane-row tree-row tree-file" title={name}
            aria-current={selected?.tree === tree && pathKey(selected.path) === key ? 'true' : undefined}
            onclick={() => { if (selected?.tree !== tree || selected.entry !== entry) selected = { tree, path, parents, entry }; }}>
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
      {#await root}
        <p class="review-pane-message" role="status">{t('files.loading')}</p>
      {:then tree}
        {#if !tree.commit}
          <p class="review-pane-message">{t('files.noCommits')}</p>
        {:else if tree.entries.length}
          {@render treeRows(tree, tree.commit, tree.entries, [], directories(tree))}
        {:else}
          <p class="review-pane-message">{t('files.noFiles')}</p>
        {/if}
      {:catch error}
        <p class="review-pane-message" role="alert">{errorMessage(error, t('files.treeFailed'))}</p>
      {/await}
    </div>
  </section>

  <section class="review-pane-detail" aria-label={t('files.preview')}>
    {#await root then tree}
      {#if tree.commit && selected?.tree === tree}
        {@const current = selected}
        {@const name = textOf(current.entry.name)}
        {@const content = current.entry.kind === 'submodule' ? null : client.file(checkoutId, current.path, bytesOf(tree.commit))}
        <header class="review-pane-header file-header">
          <nav aria-label={t('files.path')}>
            <ol class="breadcrumbs">
              <li><button type="button" onclick={() => revealDirectory(tree, [])}>{t('files.root')}</button></li>
              {#each current.parents as parent, index (pathKey(parent.path))}
                <li><button type="button" onclick={() => revealDirectory(tree, current.parents.slice(0, index + 1))}>{textOf(parent.name)}</button></li>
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
            <code title={tree.commit}>{tree.commit.slice(0, 8)}</code>
            {#if current.entry.kind === 'symlink'}<span>{t('files.symlink')}</span>{/if}
          </div>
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
                <pre class="review-pane-code">{textOf(file.bytes)}</pre>
              {/if}
            {:catch error}
              <p class="review-pane-message" role="alert">{errorMessage(error, t('files.failed'))}</p>
            {/await}
          {/if}
        </div>
      {:else if tree.entries.length}
        <p class="review-pane-message">{t('files.select')}</p>
      {/if}
    {:catch}
      <!-- The tree reports the same failed request. -->
    {/await}
  </section>
</div>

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
  .file-image {
    display: block;
    max-width: calc(100% - 28px);
    max-height: 100%;
    margin: 14px auto;
    object-fit: contain;
  }
</style>
