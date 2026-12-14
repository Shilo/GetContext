<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { NextStepClient, RouteInfo } from '../next-step-client';
  import { newRequest, splitDraft } from '../next-step-client';
  import { Sparkles, X } from '@lucide/svelte';
  import type { CheckoutStatus } from '../client';
  import { commitRecovery, groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory, CommitPreview } from '../commit-client';
  import { textOf } from '../review-client';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { inStack } from '../message-stack';

  /** The manual commit: the message form, file choices, Edit message, and the message after a commit. */
  let { checkoutId, repository, folder, status, client, next, writer, authorize, onComplete, onPush, last = $bindable() }: {
    checkoutId: string;
    repository: string;
    folder: string;
    status: CheckoutStatus;
    client: CommitClient;
    next: NextStepClient;
    writer: RouteInfo | null;
    authorize: (route: RouteInfo, run: () => void) => void;
    onComplete: () => void;
    /** Pushes after a commit; resolves to why it could not. */
    onPush: (head: string, branch: string | null) => Promise<string | undefined>;
    last?: CommitMemory;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let editing = $state(false);
  let thenPush = $state(false);
  let chooseOpen = $state(false);
  let query = $state('');
  let draftSubject = $state('');
  let draftBody = $state('');
  let draftMessage = $state('');
  let included = $state.raw<string[]>([]);
  let workingFiles = $state.raw<string[]>([]);
  let busy = $state(false);
  let preparing = $state(false);
  let error = $state('');
  let draftFallback = $state('');
  let prepared = $state.raw<CommitPreview>();
  const receipt = $derived(last?.receipt);
  let frozen = $state.raw<CheckoutStatus>();
  let request = 0;
  let drafting = $state<number>();
  let generated = $state.raw<{ title: string; body: string; tool: string }>();
  const locked = $derived(busy || drafting !== undefined);

  function stopDraft() {
    if (drafting === undefined) return;
    void next.cancelDraft(drafting).catch(() => {
      draftFallback = t('commit.stopUnreached');
    });
    drafting = undefined;
  }
  onDestroy(stopDraft);

  function generate() {
    const route = writer;
    const preview = prepared;
    if (!route || !preview || locked || draftSubject || draftBody) return;
    authorize(route, async () => {
      if (!dialog?.open || prepared !== preview || writer?.key !== route.key || locked || draftSubject || draftBody) return;
      const id = newRequest();
      drafting = id;
      draftFallback = '';
      try {
        const result = await next.draftCommit(checkoutId, preview.id, route.key, id);
        if (drafting !== id || !dialog?.open || prepared !== preview) return;
        if (!result.text) {
          draftFallback = result.fallback || t('commit.generateFailed');
          return;
        }
        generated = { ...splitDraft(result.text), tool: route.tool };
        draftSubject = generated.title;
        draftBody = generated.body;
      } catch (failure) {
        if (drafting === id) draftFallback = message(failure);
      } finally {
        if (drafting === id) drafting = undefined;
      }
    });
  }
  const files = $derived(groupFiles(status));
  const frozenFiles = $derived(frozen ? groupFiles(frozen) : []);
  // Filtering never changes which paths are prepared or sent to the writer.
  const search = $derived(query.trim().toLowerCase());
  const selected = $derived(new Set(included));
  const visibleFiles = $derived(search ? frozenFiles.filter(file => file.path.toLowerCase().includes(search)) : frozenFiles);
  const hiddenCount = $derived(search ? included.length - visibleFiles.filter(file => selected.has(file.path)).length : 0);
  const writingAllowed = $derived(Boolean(status.branch && !status.operation && !status.files.some((file) => file.kind === 'conflict')));
  // The backend checks the receipt, reflog and local remote-tracking refs.
  const canRewrite = $derived(Boolean(receipt && !last?.pushed && status.head === receipt.oid));
  const canUndo = $derived(canRewrite && Boolean(last?.canUndo));
  const shown = $derived(Boolean(last && !last.dismissed && (last.receipt || last.notice)));

  function remember(change: Partial<CommitMemory>) {
    last = { canUndo: false, notice: '', files: 0, wrote: 'You', pushed: false, ...last, ...change };
  }

  function message(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure);
  }

  /** Opens the message form. "Choose which files" opens it with the file list showing. */
  export function start(options: { choose?: boolean; versions?: boolean; push?: boolean; fallback?: string } = {}) {
    if (busy || !writingAllowed || !files.length) return;
    editing = false;
    thenPush = Boolean(options.push);
    query = '';
    chooseOpen = Boolean(options.choose || options.versions);
    error = '';
    draftFallback = options.fallback ?? '';
    frozen = status;
    // Selection is opt-in. Keep the single-file and all-files message paths quick.
    included = options.choose && files.length > 1 ? [] : files.map((file) => file.path);
    workingFiles = [];
    void prepare();
    dialog?.showModal();
    if (dialog) dialog.scrollTop = 0;
  }

  /** Opens the last commit's message for editing, while it can still change. */
  export function editMessage() {
    if (busy || !receipt || !canRewrite) return;
    editing = true;
    error = '';
    draftMessage = receipt.message;
    dialog?.showModal();
  }

  async function prepare() {
    if (generated) {
      if (draftSubject === generated.title && draftBody === generated.body) {
        draftSubject = '';
        draftBody = '';
      } else if (draftSubject || draftBody) {
        draftFallback = t('commit.selectionChanged');
      }
      generated = undefined;
    }
    const id = ++request;
    prepared = undefined;
    error = '';
    if (!frozen || !included.length) {
      preparing = false;
      return;
    }
    preparing = true;
    try {
      const review = await client.prepare(checkoutId, selectionOf(frozenFiles, included, workingFiles), frozen);
      if (id === request) prepared = review;
    } catch (failure) {
      if (id === request) error = message(failure);
    } finally {
      if (id === request) preparing = false;
    }
  }

  function toggle(path: string) {
    included = included.includes(path) ? included.filter((item) => item !== path) : [...included, path];
    void prepare();
  }

  function changeSource(path: string, working: boolean) {
    workingFiles = working ? [...workingFiles, path] : workingFiles.filter((item) => item !== path);
    void prepare();
  }

  async function submit() {
    if (locked || (editing ? !draftMessage.trim() : !draftSubject.trim() || !prepared)) return;
    const target = prepared;
    const previous = receipt;
    busy = true;
    error = '';
    try {
      if (editing && previous) {
        const changed = await client.rewrite(checkoutId, previous.oid, draftMessage);
        remember({ receipt: changed ?? undefined, wrote: 'You', dismissed: false });
      } else if (target) {
        const text = draftBody ? `${draftSubject.trim()}\n\n${draftBody}` : draftSubject.trim();
        const outcome = await client.confirm(checkoutId, target.id, text);
        if (outcome.state === 'complete') {
          last = {
            receipt: outcome.receipt, files: target.files.length, wrote: generated?.tool ?? 'You', pushed: false, notice: '',
            canUndo: Boolean(frozen?.head) && !workingFiles.some((path) => included.includes(path)),
          };
          if (thenPush) {
            const failed = await onPush(outcome.receipt.oid, frozen?.branch ?? null);
            remember(failed ? { pushError: failed } : { pushed: true });
          }
        } else {
          last = {
            canUndo: false, files: 0, wrote: 'You', pushed: false,
            notice: commitRecovery(outcome),
          };
        }
      }
      draftSubject = '';
      draftBody = '';
      draftMessage = '';
      dialog?.close();
      onComplete();
    } catch (failure) {
      error = message(failure);
      if (!editing) prepared = undefined;
      onComplete();
    } finally {
      busy = false;
    }
  }

  function closeReview() {
    if (dialog?.open) return;
    stopDraft();
    ++request;
    prepared = undefined;
    preparing = false;
  }

  async function undo() {
    if (busy || !receipt || !canUndo) return;
    busy = true;
    error = '';
    try {
      await client.rewrite(checkoutId, receipt.oid);
      remember({ receipt: undefined, dismissed: true });
      onComplete();
    } catch (failure) {
      error = message(failure);
    } finally {
      busy = false;
    }
  }
</script>

{#if shown && last}
  <section class="step-message" aria-label={t('commit.lastCommit')} {@attach inStack}>
    {#if last.notice}<p class="warning-text" role="alert">{last.notice}</p>{/if}
    {#if receipt}
      {@const count = last.files || 1}
      {@const [before, after = ''] = t('commit.committed', { count, n: formatNumber(count), subject: '{subject}' }).split('{subject}')}
      <!-- The subject is bold inside the sentence, so the sentence is split where it goes. -->
      <p role="status">
        {before}<b title={receipt.oid}>{receipt.subject}</b>{after}
        {#if last.wrote !== 'You'}{t('commit.draftedBy', { tool: last.wrote })}{/if}
        {#if last.pushed}{' '}{t('commit.pushed')}{/if}
        {#if last.pushError}{' '}<span class="warning-text">{t('commit.notPushed', { error: last.pushError })}</span>{/if}
      </p>
      {#each receipt.hookWarnings as warning (warning)}<p class="muted">{warning}</p>{/each}
    {/if}
    <span class="message-actions">
      {#if canRewrite}<button class="text-action" disabled={busy} onclick={editMessage}>{t('commit.editMessage')}</button>{/if}
      {#if canUndo}<button class="text-action" disabled={busy} onclick={undo}>{t('commit.undo')}</button>{/if}
      <button class="icon-button" aria-label={t('commit.dismiss')} onclick={() => remember({ dismissed: true })}><X /></button>
    </span>
    {#if error && !dialog?.open}<p class="warning-text" role="status">{error}</p>{/if}
  </section>
{/if}

<dialog class="popover commit-dialog" bind:this={dialog} aria-labelledby="commit-heading"
  onclose={closeReview} oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <div class="commit-content">
    <header>
      <div><h2 id="commit-heading">{editing ? t('commit.editHeading') : t('commit.heading')}</h2>
          <p class="destination"><strong>{repository}</strong> · {editing ? status.branch : frozen?.branch}</p>
          <p class="destination muted">{folder}</p></div>
      <button class="button" type="button" aria-label={t('commit.close')} onclick={() => dialog?.close()} disabled={busy}><X /></button>
    </header>
    {#if editing}
      <p class="muted">{t('commit.rewriteWarning')}</p>
      <label>{t('commit.messageLabel')} <textarea bind:value={draftMessage} rows="8"></textarea></label>
    {:else}
      {#if draftFallback}<p class="muted" role="status">{draftFallback}</p>{/if}
      {#if frozenFiles.some(file => file.staged && file.working)}
        <p class="warning-text">{t('commit.chooseVersions')}</p>
      {/if}
      <details class="file-options" open={chooseOpen}>
        <summary>{t('commit.chooseFiles', { count: included.length, n: formatNumber(included.length) })}</summary>
        {#if frozenFiles.length > 1}
          <div class="selection-tools">
            {#if frozenFiles.length > 8}
              <input type="search" aria-label={t('commit.filter')} placeholder={t('commit.filter')} spellcheck="false"
                bind:value={query} onkeydown={(event) => {
                  if (event.key === 'Escape' && query) {
                    event.preventDefault();
                    event.stopPropagation();
                    query = '';
                  }
                }} />
            {/if}
            {#if !search}
              <button class="button" disabled={locked} onclick={() => {
                included = included.length ? [] : frozenFiles.map(file => file.path);
                void prepare();
              }}>{included.length ? t('commit.clearSelection') : t('commit.selectAll')}</button>
            {/if}
          </div>
          {#if hiddenCount}<p role="status">{t('commit.hiddenSelected', { count: hiddenCount, n: formatNumber(hiddenCount) })}</p>{/if}
        {/if}
        {#each visibleFiles as file (file.path)}
          <div class="file-option">
            <label class="file-choice"><input type="checkbox" checked={selected.has(file.path)} onchange={() => toggle(file.path)} disabled={locked} /> <span class="path">{file.path}</span></label>
            {#if file.staged && file.working}
              <select aria-label={t('commit.versionOf', { path: file.path })} value={workingFiles.includes(file.path) ? 'working' : 'staged'}
                disabled={locked || !selected.has(file.path)} onchange={(event) => changeSource(file.path, event.currentTarget.value === 'working')}>
                <option value="staged">{t('commit.staged')}</option>
                <option value="working">{t('commit.workingFile')}</option>
              </select>
            {/if}
          </div>
        {:else}
          <p role="status">{t('commit.noMatches')}</p>
        {/each}
      </details>
      {#if writer && !draftSubject && !draftBody}
        <div class="draft-actions">
          {#if drafting !== undefined}
            <span role="status">{t('commit.writingMessage')}</span>
            <button class="button bordered" onclick={stopDraft}>{t('commit.stop')}</button>
          {:else}
            <button class="button bordered" onclick={generate} disabled={!prepared || locked}>
              <Sparkles /> {t('commit.generate', { tool: writer.tool })}
            </button>
          {/if}
        </div>
      {/if}
      {#if generated}<span class="muted">{t('commit.draftedByLabel', { tool: generated.tool })}</span>{/if}
      <label>{t('commit.summary')} <input bind:value={draftSubject} maxlength="200" disabled={locked} /></label>
      <label>{t('commit.description')} <textarea bind:value={draftBody} rows="3" disabled={locked}></textarea></label>
      {#if prepared}
        {#key prepared.id}
          <section class="commit-review" aria-label={t('commit.prepared')}>
            <h3>{t('commit.changesToCommit')}</h3>
            <div class="review-files">
              {#each prepared.files as file, index (textOf(file.path))}
                <details open={index === 0}>
                  <summary class="path">{textOf(file.path)} <span class="muted">· {file.staged ? t('commit.staged') : t('commit.workingFile')}</span></summary>
                  {#each file.patches as patch (patch.source)}
                    <h4>{patch.source === 'staged' ? t('commit.lastToStaged')
                      : patch.source === 'untracked' ? t('commit.newFileContents')
                      : file.patches.length > 1 ? t('commit.stagedToWorking') : t('commit.lastToWorking')}</h4>
                    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll long lines.) -->
                    <pre tabindex="0" role="region" aria-label={t('commit.patchFor', { path: textOf(file.path) })}>{patch.text}</pre>
                  {/each}
                </details>
              {/each}
            </div>
          </section>
        {/key}
      {/if}
    {/if}
    {#if error}
      <p class="warning-text" role="alert">{error}</p>
      {#if !editing && !prepared && included.length}<button class="button bordered" type="button" onclick={prepare}>{t('commit.prepareAgain')}</button>{/if}
    {/if}
    <footer>
      {#if preparing}<span class="muted" role="status">{t('commit.reading')}</span>{/if}
      <button class="button" type="button" disabled={busy} onclick={() => dialog?.close()}>{t('commit.cancel')}</button>
      <button class="button primary" type="button" onclick={submit} disabled={locked || (editing ? !draftMessage.trim() : !draftSubject.trim() || !prepared)}>
        {busy ? t('commit.saving') : editing ? t('commit.saveMessage') : thenPush ? t('commit.commitAndPush') : !included.length ? t('commit.selectFiles')
          : t('commit.commitFiles', { count: included.length, n: formatNumber(included.length) })}
      </button>
    </footer>
  </div>
</dialog>

<style>
  .destination { overflow-wrap: anywhere; margin-top: 4px; }
  .destination.muted { font: 12px/18px var(--code); }
  .file-option { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
  .draft-actions, footer, header { display: flex; gap: 8px; align-items: center; }
  .commit-dialog {
    inset: 0;
    margin: auto;
    width: min(680px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 18px;
    overflow: auto;
    scroll-padding-bottom: 68px;
    background: var(--floating);
    box-shadow: var(--shadow);
  }
  .commit-content { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; }
  header { justify-content: space-between; }
  footer {
    position: sticky; bottom: -18px; justify-content: flex-end; flex-wrap: wrap;
    margin: 0 -18px -18px; padding: 12px 18px; background: var(--floating);
    border-top: 1px solid var(--rule);
  }
  label { display: grid; gap: 5px; }
  input:not([type="checkbox"]), textarea { width: 100%; border: 1px solid var(--line); color: var(--label); background: var(--editor); padding: 7px; border-radius: 4px; font: inherit; }
  .file-options, .review-files { max-height: 32vh; overflow: auto; }
  .selection-tools { position: sticky; top: 0; background: var(--floating); }
  .file-options p { margin: 4px 0; color: var(--ink2); }
  .file-options { scroll-padding-top: 38px; }
  .file-option select { font: inherit; background: var(--editor); color: var(--ink); border: 1px solid var(--line); border-radius: 5px; padding: 4px; }
  .file-option .file-choice { flex: 1; min-width: 0; }
  details { padding-block: 4px; }
  .commit-review { display: grid; gap: 4px; min-width: 0; }
  .commit-review h3, .commit-review h4 { margin: 0; font-size: inherit; }
  .commit-review h4 { padding-block: 4px; }
  .review-files { border: 1px solid var(--line); border-radius: 4px; padding-inline: 8px; }
  .review-files details + details { border-top: 1px solid var(--line); }
  pre { margin: 0; padding: 8px; overflow: auto; background: var(--editor); font: var(--fs-code, 12px)/var(--lh-code, 1.6) var(--font-mono, monospace); }
  summary { cursor: pointer; }
  .file-choice { display: flex; align-items: center; gap: 8px; min-height: 30px; overflow-wrap: anywhere; cursor: pointer; }
  .file-option:hover { background: var(--row-hover); }
  .file-options > summary { padding-block: 5px; font-weight: 600; }
  .file-options .button { color: var(--accent); font-size: 13px; padding-inline: 0; }
</style>
