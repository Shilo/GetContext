<script lang="ts">
  import { FileDiff, Files, History, RefreshCw } from '@lucide/svelte';
  import type { Snippet } from 'svelte';
  import type { Checkout, CheckoutStatus, FileChange } from '../client';
  import { fileChangeKey } from '../client';

  type ReviewTab = 'Changes' | 'History' | 'Files';

  let { checkout, available, status, pending, error, selectedPath, onFile, tab, onTab, onRefresh, detail, otherView, commitAction }: {
    checkout: Checkout;
    available: boolean;
    status: CheckoutStatus | undefined;
    pending: CheckoutStatus | undefined;
    error: string | undefined;
    selectedPath: string | undefined;
    onFile: (path: string) => void;
    tab: ReviewTab;
    onTab: (value: ReviewTab) => void;
    onRefresh: () => void;
    detail?: Snippet<[Checkout, FileChange, CheckoutStatus]>;
    otherView?: Snippet<[Exclude<ReviewTab, 'Changes'>, Checkout]>;
    commitAction?: Snippet<[Checkout, CheckoutStatus]>;
  } = $props();

  const tabs: ReviewTab[] = ['Changes', 'History', 'Files'];
  let tablist: HTMLElement;
  let fileList = $state<HTMLElement>();
  const files = $derived(status?.files ?? []);
  const selectedFile = $derived(files.find((file) => fileChangeKey(file) === selectedPath) ?? files[0]);
  const updatedCount = $derived.by(() => {
    if (!pending) return 0;
    const before = new Map(files.map((file) => [fileChangeKey(file), file]));
    let changed = 0;
    for (const file of pending.files) {
      const key = fileChangeKey(file);
      const prior = before.get(key);
      before.delete(key);
      if (!prior || prior.kind !== file.kind || prior.index !== file.index ||
          prior.worktree !== file.worktree || prior.previousPath !== file.previousPath) changed += 1;
    }
    return changed + before.size;
  });

  function tabKeys(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const index = tabs.indexOf(tab);
    const next = { ArrowLeft: (index + tabs.length - 1) % tabs.length,
      ArrowRight: (index + 1) % tabs.length, Home: 0, End: tabs.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    onTab(tabs[next]);
    tablist.querySelectorAll('button')[next]?.focus();
  }

  function fileKeys(event: KeyboardEvent) {
    const step = { ArrowDown: 1, j: 1, ArrowUp: -1, k: -1 }[event.key];
    if (!selectedFile || step === undefined || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    const index = files.indexOf(selectedFile);
    const next = Math.max(0, Math.min(files.length - 1, index + step));
    onFile(fileChangeKey(files[next]));
    fileList?.querySelectorAll('button')[next]?.focus();
  }

  function fileState(file: FileChange): { letter: string; description: string } {
    if (file.kind === 'conflict') return { letter: 'U', description: 'Conflicted' };
    if (file.kind === 'untracked') return { letter: 'A', description: 'Untracked' };
    if (file.kind === 'rename') return { letter: 'R', description: 'Renamed' };
    const states: Record<string, string> = {
      A: 'Added', D: 'Deleted', M: 'Modified', R: 'Renamed', C: 'Copied', T: 'Type changed',
    };
    const letter = [file.worktree, file.index].find((value) => value in states) ?? 'M';
    return { letter, description: states[letter] };
  }

  function splitPath(path: string) {
    const split = path.lastIndexOf('/');
    return { name: path.slice(split + 1), directory: path.slice(0, split + 1) };
  }
</script>

<div class="review-layout">
  <section class="review-list" aria-label="Review navigation">
    <div class="review-tabs" bind:this={tablist} role="tablist" aria-label="Review views">
      {#each tabs as item (item)}
        <button
          id={`review-tab-${item}`}
          role="tab"
          aria-selected={tab === item}
          aria-controls="review-panel"
          tabindex={item === tab ? 0 : -1}
          onclick={() => onTab(item)}
          onkeydown={tabKeys}
        >
          {item}
          {#if item === 'Changes' && status && available}<span class="tab-count">{files.length}</span>{/if}
        </button>
      {/each}
    </div>

    {#if tab === 'Changes' && available}
      {#if error}
        <div class="list-message">
          <p role="status">{error}</p>
          <button class="button bordered" onclick={onRefresh}>Retry changes</button>
        </div>
      {/if}
      {#if status && files.length}
        <ul class="file-list" bind:this={fileList}>
          {#each files as file (fileChangeKey(file))}
            {@const { letter, description } = fileState(file)}
            {@const { name, directory } = splitPath(file.path)}
            <li>
              <button class="file-row" aria-current={file === selectedFile ? 'true' : undefined}
                tabindex={file === selectedFile ? 0 : -1}
                title={file.path} onclick={() => onFile(fileChangeKey(file))} onkeydown={fileKeys}>
                <span class="file-state" data-kind={letter} title={description} aria-label={description}>{letter}</span>
                <span class="file-name">
                  <strong>{name}</strong>
                  {#if directory}<span class="file-directory">{directory}</span>{/if}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if pending}
        <div class="refresh-overlay">
          <button class="refresh-button" onclick={onRefresh} aria-keyshortcuts="R">
            <RefreshCw />
            {updatedCount ? `${updatedCount} ${updatedCount === 1 ? 'file' : 'files'} updated` : 'Changes updated'}
            <kbd>R</kbd>
          </button>
        </div>
      {/if}
    {/if}
    {#if status && commitAction && available}
      <div hidden={tab !== 'Changes'} class="commit-slot">
        {@render commitAction(checkout, status)}
      </div>
    {/if}
  </section>

  <div class="review-detail" id="review-panel" role="tabpanel" aria-labelledby={`review-tab-${tab}`} tabindex="0">
    {#if !available}
      <div class="review-placeholder">
        <h2>Checkout unavailable</h2>
        <p class="path">{checkout.path}</p>
        <p>Reconnect the folder or choose another checkout.</p>
      </div>
    {:else if tab === 'Changes'}
      {#if selectedFile && status}
        <header class="file-heading">
          <FileDiff />
          <span class="path" title={selectedFile.path}>{selectedFile.path}</span>
        </header>
        {#if detail}
          {@render detail(checkout, selectedFile, status)}
        {:else}
          <div class="review-placeholder">
            <FileDiff />
            <h2>Diff preview unavailable</h2>
          </div>
        {/if}
      {:else}
        <div class="review-placeholder">
          <FileDiff />
          {#if status}
            <h2>No local changes</h2>
            <p>This working tree is clean.</p>
          {:else if error}
            <h2>Couldn’t read changes</h2>
            <p>Retry from the changes pane.</p>
          {:else}
            <h2 role="status">Reading changes…</h2>
          {/if}
        </div>
      {/if}
    {:else if otherView}
      {@render otherView(tab, checkout)}
    {:else}
      <div class="review-placeholder">
        {#if tab === 'History'}<History />{:else}<Files />{/if}
        <h2>{tab === 'History' ? 'Commit history unavailable' : 'File browser unavailable'}</h2>
      </div>
    {/if}
  </div>
</div>
