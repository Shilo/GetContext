<script lang="ts">
  import { ChevronDown, ChevronRight, Columns2, Ellipsis, Search, Square, SquareCheckBig } from '../icons';
  import { untrack } from 'svelte';
  import DiffViewer from './DiffViewer.svelte';
  import { bytesOf, textOf, wholeVersions } from '../review-client';
  import type { BinaryResponse, PatchMetadata, PatchScope, ReviewClient, ReviewIdentity } from '../review-client';
  import type { Entry } from '../review-page';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { PageStatus } from '../review-client';
  import type { WholeVersions } from '../diff/patch';
  import type { LineMark, ViewerLine } from '../diff/viewer';
  import type { Notify } from '../notices.svelte';
  import { lineText } from '../notes';
  import { turnedLines, turnsDirection } from '../direction';

  /** Changed lines past which the page asks before it draws a diff. */
  const LONG_DIFF = 20_000;

  let { checkoutId, item, scope, revision, client, theme, colorblind, open, current = false, plain = false, scrollRoot, context,
    onFold, onMark, onMenu, onReading, notify, onLine, marks }: {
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
    /** Opens the page's file menu for this file, under its button or at the pointer. */
    onMenu: (at: HTMLElement | MouseEvent) => void;
    /** Tells the page while this diff is read, for its one live region. */
    onReading: (reading: boolean) => void;
    notify: Notify;
    /** Starts a note on a line. Generated files take none. */
    onLine?: (line: ViewerLine, keyboard?: boolean) => void;
    /** This file's lines with notes. */
    marks?: ReadonlyMap<string, LineMark>;
  } = $props();

  const kindLabels: Record<PageStatus, WhisperKey> = {
    added: 'review.file.kind.added', modified: 'review.file.kind.modified', deleted: 'review.file.kind.deleted',
    renamed: 'review.file.kind.renamed', copied: 'review.file.kind.copied', conflict: 'review.file.kind.conflict',
  };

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
  /** The reader asked for a diff that would hold up the page. */
  let showLong = $state(false);
  let conflictTexts = $state.raw<{ oldText: string; newText: string }>();
  let conflictRead = 0;
  let viewer: ReturnType<typeof DiffViewer> | undefined = $state();

  /** Line endings differ between the object store and the folder. */
  const plainText = (bytes: Uint8Array) => textOf(bytes).replace(/\r\n/g, '\n');

  const file = $derived(item.file);
  const conflict = $derived(item.file.source === 'conflict' ? conflictTexts : undefined);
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
  const turned = $derived(turnedLines(patch));
  const viewState = $derived(file.source === 'conflict' ? 'empty' : error ? 'error' : !result ? 'loading'
    : result.metadata.too_large ? 'large'
    : result.metadata.binary || result.metadata.after?.lfs || result.metadata.before?.lfs ? 'binary'
    : result.metadata.line_endings_only || !patch ? 'empty'
    : stat.add + stat.del > LONG_DIFF && !showLong ? 'long' : 'text');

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
    if (!near || !open || (!scope && file.source !== 'conflict')) return;
    void retry;
    untrack(() => { void load(); });
  });

  $effect(() => {
    if (!near || !open || viewState !== 'loading') return;
    untrack(() => onReading(true));
    return () => untrack(() => onReading(false));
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
    if (file.source === 'conflict') void readConflict();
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

  /** Both whole versions, when the reader unfolds the lines around a change. */
  const surroundings: WholeVersions = {
    read: () => wholeVersions(client, checkoutId, result?.metadata.review_identity, file.source === 'committed'),
    failed: () => notify(t('diff.restFailed')),
  };

  /** A file in conflict has no diff in Git. The folder's version, with its markers, is shown against the last commit. */
  async function readConflict() {
    const started = conflictRead += 1;
    const path = bytesOf(item.path);
    const [before, now] = await Promise.all([client.file(checkoutId, path, bytesOf('HEAD')), client.file(checkoutId, path)]
      .map((read) => read.catch(() => undefined)));
    if (started !== conflictRead) return;
    // Deleted or unreadable in the folder: the note says what to do.
    const readable = now && !now.metadata.binary && !now.metadata.too_large && !before?.metadata.binary && !before?.metadata.too_large;
    conflictTexts = readable ? { oldText: before ? plainText(before.bytes) : '', newText: plainText(now.bytes) } : undefined;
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

  /** The text of a line in the diff that was read, which a note remembers by its hash. */
  export function lineTextAt(line: ViewerLine): string | undefined {
    if (conflict) return conflict.newText.split('\n')[line.line - 1];
    return lineText(patch, line.side, line.line) ?? viewer?.getLineText(line);
  }

  /** Puts the keyboard back in the diff, after a note. */
  export function focusLines() {
    wrap?.querySelector<HTMLElement>('.viewport')?.focus({ preventScroll: true });
  }

  // "Only what is new" numbers removed lines on the reviewed version, which is
  // not the version notes speak of.
  const noteLine = (line: ViewerLine, keyboard?: boolean) => { if (!((onlyNew || conflict) && line.side === 'deletions')) onLine?.(line, keyboard); };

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
        notify(t('review.file.cantCompare'));
        return;
      }
      compare = { oldText: plainText(before.bytes), newText: plainText(now.bytes) };
      onlyNew = true;
    } catch {
      notify(t('review.file.reviewedUnreadable'));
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

  /** The line being read, for a menu entry that opens the file there. */
  export function selectedLine(): number | undefined {
    const range = viewer?.getSelectedRange();
    return range && range.side !== 'deletions' ? range.start : undefined;
  }

  export async function copyPrompt() {
    const range = viewer?.getSelectedRange();
    const content = viewer?.getSelectedText();
    const oldPath = file.oldPath ? textOf(file.oldPath) : undefined;
    const onOld = range?.side === 'deletions';
    const path = onOld ? oldPath ?? item.path : item.path;
    const line = range ? `:${range.start}${range.start === range.end ? '' : `-${range.end}`}` : '';
    const ref = `${onOld ? 'Before change · ' : ''}@${path}${line}`;
    try {
      await navigator.clipboard.writeText([context, ref, content].filter(Boolean).join('\n\n'));
      notify(t('review.file.contextCopied'), { tone: 'success' });
    } catch {
      notify(t('review.file.clipboardFailed'));
    }
  }
</script>

<section class={['filewrap', { shut: !open, current }]} data-wrap={item.key} bind:this={wrap} aria-label={item.path}>
  <!-- svelte-ignore a11y_no_static_element_interactions: a right-click is a second way to the ⋯ button beside it -->
  <div class={['file', { seen: seen && !plain }]} oncontextmenu={onMenu}>
    <button class="fold" onclick={onFold} aria-expanded={open} title={open ? t('review.file.fold') : t('review.file.unfold')}>
      {#if open}<ChevronDown />{:else}<ChevronRight />{/if}
      <span class="path" title={item.path}><span class="dir">{item.directory}</span><b>{item.name}</b></span>
    </button>
    {#if file.status === 'added' || file.status === 'deleted' || (!open && !seen && file.status !== 'modified')}
      <span class="kind" data-kind={file.status}>{t(kindLabels[file.status])}</span>
    {/if}
    {#if result && patch}<span class="stat">
      {#if stat.add || file.status !== 'deleted'}<span class="plus">+{stat.add}</span>{/if}
      {#if stat.del || file.status !== 'added'}<span class="minus">−{stat.del}</span>{/if}
    </span>{/if}
    {#if changed && !plain}<em class="changed"><i class="since"></i><span class="long">{t('review.changedSinceReview')}</span><span class="short">{t('review.file.changedShort')}</span></em>{/if}
    <span class="grow"></span>
    <span class="tools">
      {#if open && viewState === 'text'}
        <button class="button small icon" title={t('diff.find')} aria-label={t('diff.findIn', { name: item.name })} onclick={() => viewer?.openFind()}><Search /></button>
        <button class="button small icon" title={split ? t('diff.unified') : t('diff.split')} aria-label={split ? t('diff.unified') : t('diff.split')} aria-pressed={split} onclick={() => { split = !split; }}><Columns2 /></button>
      {/if}
      <button class="button small icon" title={t('review.file.actions')} aria-label={t('review.file.actionsFor', { name: item.name })}
        aria-haspopup="dialog" onclick={(event) => onMenu(event.currentTarget)}><Ellipsis /></button>
    </span>
    {#if changed && open && !plain && file.reviewedBlob}
      <button class="button small" aria-pressed={onlyNew} disabled={comparing} title={t('review.file.onlyNewTitle')} onclick={toggleOnlyNew}>
        <span class="long">{onlyNew ? t('review.file.showWhole') : t('review.file.showOnlyNew')}</span><span class="short">{onlyNew ? t('review.file.showAll') : t('review.file.onlyNew')}</span>
      </button>
    {/if}
    {#if !plain && (open || seen)}
      <button class={['button', 'small', 'mark', { pressed: seen }]} aria-pressed={seen} disabled={file.beforeBaseline || file.source === 'conflict'}
        title={file.beforeBaseline ? t('review.file.beforeBaseline') : undefined}
        aria-label={seen ? t('review.file.unmarkLabel', { name: item.name }) : t('review.file.markLabel', { name: item.name })}
        onclick={() => onMark(!seen)}>
        {#if seen}<SquareCheckBig />{:else}<Square />{/if}<span class="word">{t('review.file.reviewed')}</span>
      </button>
    {/if}
  </div>
  {#if open}
    <div class="body">
      {#if turnsDirection(item.path)}<p class="only-new">{t('review.file.turnedName')}</p>{/if}
      {#if turned.length}<p class="only-new">{t('review.file.turned', { count: turned.length, n: formatNumber(turned.length), line: turned[0] })}</p>{/if}
      {#if onlyNew && compare}
        <p class="only-new" role="status">{t('review.file.onlyNewNote')}</p>
        <DiffViewer fit patch="" path={item.path} {compare} {theme} {colorblind} {split} onLine={onLine && !plain ? noteLine : undefined} {marks} bind:this={viewer} />
      {:else if conflict}
        <p class="only-new"><b>{t('review.file.conflict')}</b> {t('review.file.conflictHelp')}</p>
        <DiffViewer fit patch="" path={item.path} compare={conflict} {theme} {colorblind} {split} onLine={onLine && !plain ? noteLine : undefined} {marks} bind:this={viewer} />
      {:else}
        <DiffViewer fit {patch} path={item.path} {theme} {colorblind} {split} state={viewState}
          onLine={onLine && !plain ? noteLine : undefined} {marks}
          metadata={file.oldPath ? { previousPath: textOf(file.oldPath) } : undefined}
          context={client.blob ? surroundings : undefined} bind:this={viewer}>
          {#snippet placeholder(state)}
            <div class="file-note">
              {#if file.source === 'conflict'}
                <b>{t('review.file.conflict')}</b> {t('review.file.conflictHelp')}
              {:else if state === 'error'}
                <b>{t('review.file.diffFailed')}</b> {error}
                <button class="button small" onclick={() => { loading = undefined; retry += 1; }}>{t('review.file.retry')}</button>
              {:else if state === 'loading'}
                {t('review.file.reading')}
              {:else if image}
                <img alt={t('review.file.imageAlt', { path: item.path })} src={image} />
              {:else if state === 'binary'}
                {result?.metadata.after?.lfs || result?.metadata.before?.lfs ? t('review.file.lfs') : t('review.file.binary')}
              {:else if state === 'large'}
                {t('review.file.large')}
              {:else if state === 'long'}
                {t('review.file.long', { count: stat.add + stat.del, n: formatNumber(stat.add + stat.del) })}
                <button class="button small" onclick={() => { showLong = true; }}>{t('review.file.showLong')}</button>
              {:else if result?.metadata.line_endings_only}
                {t('review.file.lineEndings')}
              {:else}
                {t('review.file.noText')}
              {/if}
            </div>
          {/snippet}
        </DiffViewer>
      {/if}
    </div>
  {/if}
</section>
