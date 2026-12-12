<script lang="ts">
  import { Check, CircleCheck, ChevronDown, ChevronRight, Columns2, Copy, Search } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import DiffViewer from './DiffViewer.svelte';
  import { bytesOf, textOf } from '../review-client';
  import type { BinaryResponse, PatchMetadata, PatchScope, ReviewClient, ReviewIdentity } from '../review-client';
  import type { Entry } from '../review-page';
  import type { LineMark, ViewerLine } from '../diff/viewer';

  let { checkoutId, item, scope, revision, client, theme, colorblind, open, current = false, plain = false, scrollRoot, context,
    onFold, onMark, notify, onLine, marks }: {
    checkoutId: string;
    item: Entry;
    /** Changes when a newer read of the page is shown. */
    revision: number;
    scope: PatchScope | undefined;
    client: ReviewClient;
    theme: 'light' | 'dark' | 'system';
    colorblind: boolean;
    open: boolean;
    current?: boolean;
    /** A generated file shown from its folded group: no marks. */
    plain?: boolean;
    scrollRoot: HTMLElement | undefined;
    context: string;
    onFold: () => void;
    onMark: (reviewed: boolean) => void;
    notify: (message: string) => void;
    /** Starts a note on a line. Generated files take none. */
    onLine?: (line: ViewerLine, keyboard?: boolean) => void;
    /** This file's lines with notes. */
    marks?: ReadonlyMap<string, LineMark>;
  } = $props();

  let wrap: HTMLElement;
  let near = $state(false);
  let result = $state.raw<BinaryResponse<PatchMetadata>>();
  let loading: Promise<BinaryResponse<PatchMetadata> | undefined> | undefined;
  let error = $state('');
  let retry = $state(0);
  let split = $state(false);
  let image = $state<string>();
  let onlyNew = $state(false);
  let compare = $state.raw<{ oldText: string; newText: string }>();
  let comparing = $state(false);
  let viewer: ReturnType<typeof DiffViewer> | undefined = $state();

  const file = $derived(item.file);
  const seen = $derived(file.state === 'seen');
  const changed = $derived(file.state === 'changedSinceSeen');
  const patch = $derived(result ? textOf(result.bytes) : '');
  const stat = $derived.by(() => {
    let add = 0;
    let del = 0;
    let body = false;
    for (const line of patch.split('\n')) {
      if (line.startsWith('@@')) body = true;
      else if (body && line.startsWith('+')) add += 1;
      else if (body && line.startsWith('-')) del += 1;
    }
    return { add, del };
  });
  const viewState = $derived(file.source === 'conflict' ? 'empty' : error ? 'error' : !result ? 'loading'
    : result.metadata.too_large ? 'large'
    : result.metadata.binary || result.metadata.after?.lfs || result.metadata.before?.lfs ? 'binary'
    : result.metadata.line_endings_only || !patch ? 'empty' : 'text');

  // Read the patch once the file is open and near the screen. A long page
  // mounts its file bodies only as they come close.
  $effect(() => {
    const root = scrollRoot;
    if (!open || near || !wrap) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        near = true;
        observer.disconnect();
      }
    }, { root, rootMargin: '1200px 0px' });
    observer.observe(wrap);
    return () => observer.disconnect();
  });

  $effect(() => {
    if (!near || !open || !scope || file.source === 'conflict') return;
    void retry;
    untrack(() => { void load(); });
  });

  // A newer read of the page reads the file again. The old text stays
  // mounted until the new one arrives, so nothing moves under the reader.
  let loadedFor: string | undefined;
  $effect(() => {
    const signature = `${revision}\0${JSON.stringify(scope)}`;
    untrack(() => {
      if (signature === loadedFor) return;
      const first = loadedFor === undefined;
      loadedFor = signature;
      if (first) return;
      loading = undefined;
      onlyNew = false;
      compare = undefined;
      if (near && open) void load();
      else result = undefined;
    });
  });

  function load(): Promise<BinaryResponse<PatchMetadata> | undefined> {
    const target = scope;
    if (!target || file.source === 'conflict') return Promise.resolve(undefined);
    if (loading) return loading;
    error = '';
    const path = bytesOf(item.path);
    const oldPath = file.oldPath ?? undefined;
    const request = client.patch(checkoutId, target, path, oldPath).then(async (response) => {
      if (loading !== request) return response;
      result = response;
      image = undefined;
      if (response.metadata.binary && /\.(?:png|gif|jpe?g|webp)$/i.test(item.path) && file.status !== 'deleted') {
        void preview(path);
      }
      return response;
    }, (failure: unknown) => {
      if (loading === request) {
        error = failure instanceof Error ? failure.message : String(failure);
        loading = undefined;
      }
      return undefined;
    });
    loading = request;
    return request;
  }

  async function preview(path: number[]) {
    try {
      const identity = result?.metadata.review_identity;
      const content = file.source === 'committed' && identity?.after && client.blob
        ? await client.blob(checkoutId, identity.after.oid)
        : await client.file(checkoutId, path);
      const type = imageType(content.bytes);
      if (type) image = URL.createObjectURL(new Blob([content.bytes], { type }));
    } catch {
      // The binary notice stays when the file cannot be read.
    }
  }

  $effect(() => {
    const url = image;
    return () => { if (url) URL.revokeObjectURL(url); };
  });

  /** The version the reader sees, for marking a file before its diff was read. */
  export async function identity(): Promise<ReviewIdentity | null> {
    if (file.identity) return file.identity;
    const response = result ?? await load();
    return response?.metadata.review_identity ?? null;
  }

  /** A line's top on screen, once the diff shows it. */
  export function linePosition(line: ViewerLine): number | undefined {
    return viewer?.linePosition(line);
  }

  /** Puts the keyboard back in the diff, after a note. */
  export function focusLines() {
    wrap?.querySelector<HTMLElement>('.viewport')?.focus({ preventScroll: true });
  }

  // "Only what is new" numbers removed lines on the reviewed version, which is
  // not the version notes speak of.
  const noteLine = (line: ViewerLine, keyboard?: boolean) => { if (!(onlyNew && line.side === 'deletions')) onLine?.(line, keyboard); };

  /** The wrapper the page scrolls to. */
  export function element(): HTMLElement {
    return wrap;
  }

  async function toggleOnlyNew() {
    if (onlyNew) {
      onlyNew = false;
      return;
    }
    const reviewed = file.reviewedBlob;
    if (!reviewed || !client.blob || comparing) return;
    comparing = true;
    try {
      const response = result ?? await load();
      const after = response?.metadata.review_identity?.after?.oid;
      const [before, now] = await Promise.all([
        client.blob(checkoutId, reviewed),
        file.source === 'committed' && after ? client.blob(checkoutId, after) : client.file(checkoutId, bytesOf(item.path)),
      ]);
      if (before.metadata.binary || now.metadata.binary || before.metadata.too_large || now.metadata.too_large) {
        notify('This file can’t be compared line by line.');
        return;
      }
      // Line endings differ between the object store and the folder.
      const text = (bytes: Uint8Array) => textOf(bytes).replace(/\r\n/g, '\n');
      compare = { oldText: text(before.bytes), newText: text(now.bytes) };
      onlyNew = true;
    } catch {
      notify('Couldn’t read the version you reviewed.');
    } finally {
      comparing = false;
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
    const oldPath = file.oldPath ? textOf(file.oldPath) : undefined;
    const onOld = range?.side === 'deletions';
    const path = onOld ? oldPath ?? item.path : item.path;
    const line = range ? `:${range.start}${range.start === range.end ? '' : `-${range.end}`}` : '';
    const ref = `${onOld ? 'Before change · ' : ''}@${path}${line}`;
    try {
      await navigator.clipboard.writeText([context, ref, content].filter(Boolean).join('\n\n'));
      notify('Review context copied.');
    } catch {
      notify('Couldn’t access the clipboard.');
    }
  }
</script>

<section class={['filewrap', { shut: !open, current }]} data-wrap={item.key} bind:this={wrap} aria-label={item.path}>
  <div class={['file', { seen: seen && !plain }]}>
    <button class="fold" onclick={onFold} aria-expanded={open} title={open ? 'Fold this file' : 'Unfold this file'}>
      {#if open}<ChevronDown />{:else}<ChevronRight />{/if}
      <span class="path" title={item.path}><span class="dir">{item.directory}</span><b>{item.name}</b></span>
    </button>
    {#if result && patch}<span class="stat"><span class="plus">+{stat.add}</span> <span class="minus">−{stat.del}</span></span>{/if}
    {#if file.status === 'added' || file.status === 'deleted' || (!open && !seen && file.status !== 'modified')}
      <span class="kind" data-kind={file.status}>{file.status === 'added' ? 'new file' : file.status}</span>
    {/if}
    {#if changed && !plain}<em class="changed"><i class="since"></i><span class="long">Changed since you read it</span><span class="short">Changed</span></em>{/if}
    <span class="grow"></span>
    {#if open && viewState === 'text'}
      <span class="tools">
        <button class="button small icon" title="Find in diff" aria-label={`Find in ${item.name}`} onclick={() => viewer?.openFind()}><Search /></button>
        <button class="button small icon" title={split ? 'Unified diff' : 'Split diff'} aria-label={split ? 'Unified diff' : 'Split diff'} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
        <button class="button small icon" title="Copy as prompt" aria-label={`Copy ${item.name} as prompt`} onclick={copyPrompt}><Copy /></button>
      </span>
    {/if}
    {#if changed && open && !plain && file.reviewedBlob}
      <button class="button small" aria-pressed={onlyNew} disabled={comparing} title="Hide the lines you already read" onclick={toggleOnlyNew}>
        <span class="long">{onlyNew ? 'Show the whole change' : 'Show only what is new'}</span><span class="short">{onlyNew ? 'Show all' : 'Only new'}</span>
      </button>
    {/if}
    {#if !plain && (open || seen)}
      <button class={['button', 'bordered', 'small', 'mark', { pressed: seen }]} aria-pressed={seen} disabled={file.beforeBaseline || file.source === 'conflict'}
        title={file.beforeBaseline ? 'Committed before the app started keeping review marks, so it counts as reviewed' : undefined}
        aria-label={seen ? `${item.name} is reviewed. Mark as not reviewed` : `Mark ${item.name} reviewed`}
        onclick={() => onMark(!seen)}>
        {#if seen}<Check /> Reviewed{:else}<CircleCheck aria-hidden="true" />Mark reviewed{/if}
      </button>
    {/if}
  </div>
  {#if open}
    <div class="body">
      {#if onlyNew && compare}
        <p class="only-new" role="status">Only what changed since you reviewed this file.</p>
        <DiffViewer fit patch="" path={item.path} {compare} {theme} {colorblind} {split} onLine={onLine && !plain ? noteLine : undefined} {marks} bind:this={viewer} />
      {:else}
        <DiffViewer fit {patch} path={item.path} {theme} {colorblind} {split} state={viewState}
          onLine={onLine && !plain ? noteLine : undefined} {marks}
          metadata={file.oldPath ? { previousPath: textOf(file.oldPath) } : undefined} bind:this={viewer}>
          {#snippet placeholder(state)}
            <div class="file-note">
              {#if file.source === 'conflict'}
                <b>This file has a merge conflict.</b> Resolve it in your editor or agent tool.
              {:else if state === 'error'}
                <b>Couldn’t open the diff.</b> {error}
                <button class="button small" onclick={() => { loading = undefined; retry += 1; }}>Retry</button>
              {:else if state === 'loading'}
                <span role="status">Reading diff…</span>
              {:else if image}
                <img alt={`Current version of ${item.path}`} src={image} />
              {:else if state === 'binary'}
                {result?.metadata.after?.lfs || result?.metadata.before?.lfs ? 'Git LFS file.' : 'Binary file changed.'}
              {:else if state === 'large'}
                This diff is past the preview limit. Open the folder in an editor for the whole file.
              {:else if result?.metadata.line_endings_only}
                Only line endings changed.
              {:else}
                No text changes to show.
              {/if}
            </div>
          {/snippet}
        </DiffViewer>
      {/if}
    </div>
  {/if}
</section>
