<script lang="ts">
  import { Check, Columns2, Copy, Search } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import DiffViewer from './DiffViewer.svelte';
  import type { CheckoutStatus, FileChange } from '../client';
  import { bytesOf, localScopes, textOf } from '../review-client';
  import type { BinaryResponse, LocalDiff, PatchMetadata, ReviewClient, ViewedState } from '../review-client';

  let { checkoutId, context, file, status, client, theme, colorblind, autoViewed, notify }: {
    checkoutId: string;
    context: string;
    file: FileChange;
    status: CheckoutStatus;
    client: ReviewClient;
    theme: 'light' | 'dark' | 'system';
    colorblind: boolean;
    autoViewed: boolean;
    notify: (message: string) => void;
  } = $props();

  let sourceOverride = $state<LocalDiff>();
  let result = $state.raw<BinaryResponse<PatchMetadata>>();
  let loading = $state(true);
  let error = $state('');
  let retry = $state(0);
  let split = $state(false);
  let image = $state<string>();
  let viewed = $state<ViewedState>();
  let suppressAuto = $state(false);
  let viewer: ReturnType<typeof DiffViewer> | undefined = $state();
  const sources = $derived(localScopes(file));
  const source = $derived(sourceOverride && sources.includes(sourceOverride) ? sourceOverride : sources.at(-1));
  const patch = $derived(result ? textOf(result.bytes) : '');
  const viewState = $derived(loading ? 'loading' : error ? 'error' : result?.metadata.too_large ? 'large'
    : result?.metadata.binary || result?.metadata.after?.lfs || result?.metadata.before?.lfs ? 'binary'
    : result?.metadata.line_endings_only || !patch ? 'empty' : 'text');

  // Discovery can replace the checkout object while the selected ID stays the same.
  const requestCheckoutId = $derived(checkoutId);
  const activeRequest = $derived.by(() => ({ checkoutId: requestCheckoutId, path: file.path, previousPath: file.previousPath, source, client, status, retry }));

  $effect(() => {
    const target = activeRequest;
    let stale = false;
    let preview: string | undefined;
    // Keep the current text mounted while a new request is in flight. An
    // identical patch keeps the same renderer and its scroll position.
    error = '';
    loading = Boolean(target.source) && !untrack(() => result);
    suppressAuto = false;
    if (!target.source) {
      result = undefined;
      image = undefined;
      viewed = undefined;
    }
    if (target.source) {
      const oldPath = target.source === 'staged' && target.previousPath ? bytesOf(target.previousPath) : undefined;
      const path = bytesOf(target.path);
      void target.client.patch(target.checkoutId, { kind: 'local', source: target.source }, path, oldPath)
        .then(async (response) => {
          if (stale) return;
          result = response;
          image = undefined;
          viewed = response.metadata.review_state ?? undefined;
          loading = false;
          if (target.source === 'staged' || !response.metadata.binary || !/\.(?:png|gif|jpe?g|webp)$/i.test(target.path)) return;
          try {
            const content = await target.client.file(target.checkoutId, path);
            if (stale) return;
            const type = imageType(content.bytes);
            if (type) {
              preview = URL.createObjectURL(new Blob([content.bytes], { type }));
              image = preview;
            }
          } catch {
            // Binary metadata remains available if the working file changed or disappeared.
          }
        })
        .catch((failure: unknown) => {
          if (stale) return;
          result = undefined;
          image = undefined;
          viewed = undefined;
          error = failure instanceof Error ? failure.message : String(failure);
          loading = false;
        });
    }
    return () => {
      stale = true;
      if (preview) URL.revokeObjectURL(preview);
    };
  });

  $effect(() => {
    if (!autoViewed || suppressAuto || viewed === 'seen' || viewState !== 'text' || !result?.metadata.review_identity) return;
    const timer = window.setTimeout(() => {
      if (document.visibilityState === 'visible' && document.hasFocus()) void markViewed(true, false);
    }, 1000);
    return () => window.clearTimeout(timer);
  });

  async function markViewed(value: boolean, manual: boolean) {
    const snapshot = result;
    const identity = snapshot?.metadata.review_identity;
    if (!identity || !client.setViewed) return;
    if (manual) suppressAuto = true;
    try {
      const next = await client.setViewed(checkoutId, identity, value);
      if (snapshot === result) viewed = next;
    } catch {
      if (manual) notify('Couldn’t save the viewed state.');
    }
  }

  function imageType(bytes: Uint8Array): string | undefined {
    if ([137, 80, 78, 71, 13, 10, 26, 10].every((byte, index) => bytes[index] === byte)) return 'image/png';
    if (bytes[0] === 255 && bytes[1] === 216 && bytes[2] === 255) return 'image/jpeg';
    if (/^GIF8[79]a/.test(textOf(bytes.subarray(0, 6)))) return 'image/gif';
    if (textOf(bytes.subarray(0, 4)) === 'RIFF' && textOf(bytes.subarray(8, 12)) === 'WEBP') return 'image/webp';
  }

  async function copyPrompt() {
    const range = viewer?.getSelectedRange();
    const content = viewer?.getSelectedText();
    const onOld = range?.side === 'deletions';
    const path = onOld ? file.previousPath ?? file.path : file.path;
    const line = range ? `:${range.start}${range.start === range.end ? '' : `-${range.end}`}` : '';
    const ref = `${onOld ? 'Before change · ' : ''}@${path}${line}`;
    const prompt = [context, ref, content].filter(Boolean).join('\n\n');
    try {
      await navigator.clipboard.writeText(prompt);
      notify('Review context copied.');
    } catch {
      notify('Couldn’t access the clipboard.');
    }
  }
</script>

<div class="local-review" aria-label="File review">
  <div class="file-tools">
    {#if sources.length > 1}
      <div class="scope-actions" aria-label="Local diff source">
        <button class="button" aria-pressed={source === 'staged'} onclick={() => { sourceOverride = 'staged'; }}>Staged</button>
        <button class="button" aria-pressed={source === 'unstaged'} onclick={() => { sourceOverride = 'unstaged'; }}>Unstaged</button>
      </div>
    {/if}
    <div class="context-actions">
      {#if result?.metadata.review_identity}
        <button class="button" aria-pressed={viewed === 'seen'} onclick={() => markViewed(viewed !== 'seen', true)}><Check /> Viewed</button>
      {/if}
      <button class="button" title="Find in diff" aria-label="Find in diff" onclick={() => viewer?.openFind()}><Search /></button>
      <button class="button" title={split ? 'Unified diff' : 'Split diff'} aria-label={split ? 'Unified diff' : 'Split diff'} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
      <button class="button" onclick={copyPrompt}><Copy /> Copy as prompt</button>
    </div>
  </div>
  {#if viewed === 'changedSinceSeen'}<p class="change-note">Changed since you looked</p>{/if}
  <DiffViewer {patch} path={file.path} {theme} {colorblind} {split} state={viewState}
    metadata={file.previousPath ? { previousPath: file.previousPath } : undefined} bind:this={viewer}>
    {#snippet placeholder(state)}
      <div class="review-placeholder">
        {#if state === 'error'}
          <h2>Couldn’t open the diff</h2><p>{error}</p>
          <button class="button bordered" onclick={() => { retry += 1; }}>Retry diff</button>
        {:else if state === 'loading'}
          <p role="status">Reading diff…</p>
        {:else if image}
          <img alt={`Working copy of ${file.path}`} src={image} />
        {:else if state === 'binary'}
          <h2>{result?.metadata.after?.lfs || result?.metadata.before?.lfs ? 'Git LFS file' : 'Binary file changed'}</h2>
        {:else if state === 'large'}
          <h2>Diff exceeds the preview limit</h2><p>Open the checkout in an editor for the full file.</p>
        {:else if result?.metadata.line_endings_only}
          <h2>Only line endings changed</h2>
        {:else if file.kind === 'conflict'}
          <h2>File has a merge conflict</h2><p>Resolve it in your editor or agent tool.</p>
        {:else}
          <h2>No text changes to show</h2>
        {/if}
      </div>
    {/snippet}
  </DiffViewer>
</div>

<style>
  .local-review { display: flex; flex: 1; flex-direction: column; min-height: 0; min-width: 0; position: relative; }
  .file-tools { position: absolute; inset: 0 0 auto; z-index: 1; display: flex; justify-content: space-between; pointer-events: none; }
  .context-actions, .scope-actions { display: flex; margin: 4px; gap: 2px; padding: 2px; border-radius: 5px; background: var(--floating); pointer-events: auto; }
  .context-actions { margin-left: auto; opacity: 0; }
  .local-review:hover .context-actions, .context-actions:focus-within { opacity: 1; }
  .scope-actions { position: relative; }
  .scope-actions [aria-pressed="true"] { color: var(--selected-label); background: var(--selected); }
  .review-placeholder img { max-width: min(600px, 100%); max-height: 60vh; object-fit: contain; }
  .change-note { position: absolute; z-index: 1; inset: auto 10px 8px auto; padding: 6px 12px; border-radius: 4px; color: var(--muted); background: var(--surface); }
</style>
