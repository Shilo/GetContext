<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import type { DraftCheck, NextStepClient, RouteInfo } from '../next-step-client';
  import { newRequest } from '../next-step-client';
  import { Sparkles, X } from '../icons';
  import type { CheckoutStatus } from '../client';
  import { commitRecovery, groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory, CommitPreview, CommitPreviewFile, CommitReceipt, HookChange } from '../commit-client';
  import {
    clearText, commitWork, dropDraft, dropSuggestion, hasText, messageOf, offerMessage, runCommit, suggestMessage, updateWork,
  } from '../commit-drafts';
  import { patchLines } from '../commit-patch';
  import { hookFailedText } from '../handoff';
  import type { Notify } from '../notices.svelte';
  import { textOf } from '../review-client';
  import { formatSize } from './review-pane';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { inStack } from '../message-stack';

  /** Reading a selection asks Git: a run of quick clicks asks once. */
  const PREPARE_DELAY_MS = 250;
  /** Files listed under the message before "Show all". */
  const LISTED_FILES = 200;

  /** The manual commit: the message form, file choices, Edit message, and the message after a commit. */
  let {
    checkoutId, repository, folder, status, client, next, writer, reviewed, authorize, notify, onComplete, onPush, last = $bindable(),
  }: {
    checkoutId: string;
    repository: string;
    folder: string;
    status: CheckoutStatus;
    client: CommitClient;
    next: NextStepClient;
    writer: RouteInfo | null;
    /** Uncommitted files marked reviewed on the page. */
    reviewed: readonly string[];
    authorize: (route: RouteInfo, run: () => void) => void;
    /** A notice that shows in whatever folder is open. */
    notify: Notify;
    onComplete: () => void;
    /** Pushes after a commit; resolves to why it could not. */
    onPush: (head: string, branch: string | null) => Promise<string | undefined>;
    last?: CommitMemory;
  } = $props();

  // This component is made anew for each folder. A hook can outlive it, so
  // what a commit writes afterwards is addressed to the folder it began in.
  const origin = untrack(() => ({ id: checkoutId, notify }));
  let gone = false;

  let dialog = $state<HTMLDialogElement>();
  let summary = $state<HTMLInputElement>();
  let open = $state(false);
  let editing = $state(false);
  let thenPush = $state(false);
  let chooseOpen = $state(false);
  let query = $state('');
  let draftMessage = $state('');
  let included = $state.raw<string[]>([]);
  let workingFiles = $state.raw<string[]>([]);
  /** New files that usually hold secrets, which the app left out of a selection it made. */
  let secrets = $state.raw<string[]>([]);
  /** Everything is chosen and nobody touched the list. */
  let whole = false;
  /** Files ticked one by one. The app never unticks those. */
  let ticked = new Set<string>();
  /** The refusal whose text was copied for an agent. */
  let copied = $state.raw<object>();
  let undoing = $state(false);
  let preparing = $state(false);
  let error = $state('');
  let draftFallback = $state('');
  let prepared = $state.raw<CommitPreview>();
  /** The preview on screen is the version a hook formatted. */
  let formatted = $state(false);
  let frozen = $state.raw<CheckoutStatus>();
  let openFiles = $state.raw(new Set<string>());
  let showAll = $state(false);
  let authorName = $state('');
  let authorEmail = $state('');
  let savingAuthor = $state(false);
  let confirmStop = $state(false);
  let request = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let drafting = $state<number>();

  const work = $derived(commitWork(checkoutId));
  const receipt = $derived(last?.receipt);
  const running = $derived(work.running);
  const busy = $derived(Boolean(running) || undoing || savingAuthor);
  const locked = $derived(busy || drafting !== undefined);

  // A commit that ended while this folder was off screen reports here.
  $effect(() => {
    const { finished } = work;
    if (!finished) return;
    untrack(() => {
      updateWork(checkoutId, { finished: undefined });
      last = finished;
      onComplete();
    });
  });
  $effect(() => { if (!running) confirmStop = false; });
  // Once other work is on top, or another branch is open, the message is old news.
  $effect(() => {
    const { head } = status;
    const oid = receipt?.oid;
    untrack(() => {
      if (!oid || last?.notice || last?.pushError) return;
      if (head === oid) { if (last?.arrived !== oid) remember({ arrived: oid }); }
      else if (last?.arrived === oid && !last.dismissed) remember({ dismissed: true });
    });
  });
  // The form can open just before the page shows what a write left behind. "All files" then means the new ones.
  $effect(() => {
    const now = status;
    untrack(() => {
      if (!open || editing || !whole || locked || !frozen || now.branch !== frozen.branch) return;
      if (JSON.stringify([now.head, now.files]) !== JSON.stringify([frozen.head, frozen.files])) prepareAgain();
    });
  });

  function stopDraft() {
    if (drafting === undefined) return;
    void next.cancelDraft(drafting).catch(() => {
      draftFallback = t('commit.stopUnreached');
    });
    drafting = undefined;
  }
  onDestroy(() => {
    gone = true;
    ++request;
    clearTimeout(timer);
    stopDraft();
  });

  /** What a drafted message describes: the files, and which version of each. */
  function selectionKey(paths: readonly string[], working: readonly string[]): string {
    return JSON.stringify([[...paths].sort(), working.filter((path) => paths.includes(path)).sort()]);
  }

  function generate() {
    const route = writer;
    const preview = prepared;
    if (!route || !preview || preview.id === null || locked || hasText(work)) return;
    const { id: confirmation } = preview;
    authorize(route, async () => {
      if (!dialog?.open || prepared !== preview || writer?.key !== route.key || locked || hasText(work)) return;
      const id = newRequest();
      drafting = id;
      draftFallback = '';
      try {
        const result = await next.draftCommit(checkoutId, confirmation, route.key, id);
        if (drafting !== id || !dialog?.open || prepared !== preview) return;
        if (!result.text) {
          draftFallback = result.fallback || t('commit.generateFailed');
          return;
        }
        offerMessage(checkoutId, result.text, { tool: route.tool, about: selectionKey(included, workingFiles) });
        if (result.check) draftFallback = t(`commit.check.${result.check}`, { tool: route.tool });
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
  const reviewedFiles = $derived(frozenFiles.filter((file) => reviewed.includes(file.path)));
  const writingAllowed = $derived(Boolean(status.branch && !status.operation && !status.files.some((file) => file.kind === 'conflict')));
  // The backend checks the receipt, reflog and local remote-tracking refs.
  const canRewrite = $derived(Boolean(receipt && !last?.pushed && status.head === receipt.oid));
  const canUndo = $derived(canRewrite && Boolean(last?.canUndo));
  const shown = $derived(Boolean(last && !last.dismissed && (last.receipt || last.notice)));
  const problems = $derived((prepared?.problems ?? []).map(({ path, reason }) => ({ path: textOf(path), reason })));
  const unchanged = $derived((prepared?.unchanged ?? []).map(textOf));
  const secretsLeft = $derived(secrets.filter((path) => !selected.has(path) && frozenFiles.some((file) => file.path === path)));
  /** The error on screen is this refusal, so an agent can be given it. */
  const refused = $derived(error && work.refused?.reason === error ? work.refused : undefined);
  const ready = $derived(prepared?.id != null && !prepared.identity);
  const listed = $derived(prepared ? showAll ? prepared.files : prepared.files.slice(0, LISTED_FILES) : []);
  /** The one thing to do before Commit works. */
  const blocked = $derived.by(() => {
    if (busy || editing) return '';
    if (!included.length) return t('commit.needsFiles');
    if (problems.length) return t('commit.needsLeavingOut');
    if (prepared?.identity) return t('commit.needsAuthor');
    if (!work.subject.trim()) return t('commit.needsSummary');
    return '';
  });

  function remember(change: Partial<CommitMemory>) {
    last = { canUndo: false, notice: '', files: 0, wrote: 'You', pushed: false, ...last, ...change };
  }

  function message(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure);
  }

  export function isBusy(): boolean {
    return busy;
  }

  function show() {
    if (!dialog?.open) dialog?.showModal();
    open = true;
    // Svelte fills the form in first; the dialog would focus its Close button.
    void tick().then(() => {
      if (!dialog?.open) return;
      // Start where the work is: the message, or the files when none is chosen yet.
      const first = editing ? 'textarea' : included.length ? undefined : '.file-options input';
      (first ? dialog.querySelector<HTMLElement>(first) : summary)?.focus({ preventScroll: true });
      dialog.scrollTop = 0;
    });
  }

  /**
   * Opens the message form. "Choose which files" opens it with the file list
   * showing. `staged` takes only what is staged: a squash, apart from other work.
   */
  export function start(options: {
    choose?: boolean; versions?: boolean; staged?: boolean; push?: boolean; fallback?: string;
    /** A drafted message for all files that someone should read before it is used. */
    draft?: { text: string; tool: string; check: DraftCheck };
  } = {}) {
    if (busy || !writingAllowed || !files.length) return;
    editing = false;
    thenPush = Boolean(options.push);
    query = '';
    chooseOpen = Boolean(options.choose || options.versions);
    error = work.failure ?? '';
    updateWork(checkoutId, { failure: undefined });
    draftFallback = options.fallback ?? '';
    frozen = status;
    // Selection is opt-in. Keep the single-file and all-files message paths quick.
    const offered = options.staged ? files.filter((file) => file.staged) : files;
    included = options.choose && files.length > 1 ? [] : offered.map((file) => file.path);
    // What is staged is a choice, even when it is everything.
    whole = !options.staged && included.length === files.length;
    workingFiles = [];
    secrets = [];
    ticked = new Set();
    dropSuggestion(checkoutId);
    const { draft } = options;
    if (draft && !hasText(work)) {
      offerMessage(checkoutId, draft.text, { tool: draft.tool, about: selectionKey(included, workingFiles) });
      draftFallback = t(`commit.check.${draft.check}`, { tool: draft.tool });
    }
    void prepare(true);
    show();
  }

  /** Opens the form again on the attempt that was put aside or failed. */
  function resume() {
    if (busy) return;
    if (!frozen && !editing) {
      start();
      return;
    }
    error = work.failure ?? '';
    updateWork(checkoutId, { failure: undefined });
    if (editing) {
      show();
      return;
    }
    if (!prepared && !preparing) prepareAgain(true);
    show();
  }

  /** Opens the last commit's message for editing, while it can still change. */
  export function editMessage() {
    if (busy || !receipt || !canRewrite) return;
    editing = true;
    error = '';
    draftMessage = work.rewrite?.oid === receipt.oid ? work.rewrite.text : receipt.message;
    show();
  }

  /** Forgets the preview of the old selection and asks for the new one. */
  async function prepare(keepError = false) {
    clearTimeout(timer);
    const id = ++request;
    if (dropDraft(checkoutId, selectionKey(included, workingFiles))) draftFallback = t('commit.selectionChanged');
    prepared = undefined;
    formatted = false;
    if (!keepError) error = '';
    if (!frozen || !included.length) {
      preparing = false;
      return;
    }
    preparing = true;
    try {
      const review = await client.prepare(checkoutId, selectionOf(frozenFiles, included, workingFiles), frozen);
      if (id === request) present(review);
    } catch (failure) {
      if (id === request) error = message(failure);
    } finally {
      if (id === request) preparing = false;
    }
  }

  /**
   * Unticks new files that usually hold secrets, unless the user ticked them.
   * Returns true when the smaller selection is being read again.
   */
  function withoutSecrets(review: CommitPreview): boolean {
    const found = review.files.filter((file) => file.secretAdded).map((file) => textOf(file.path)).filter((path) => !ticked.has(path));
    if (!found.length) return false;
    secrets = [...new Set([...secrets, ...found])];
    chooseOpen = true;
    included = included.filter((path) => !found.includes(path));
    void prepare(true);
    return true;
  }

  function present(review: CommitPreview) {
    if (withoutSecrets(review)) return;
    prepared = review;
    showAll = false;
    openFiles = new Set(review.files.slice(0, 1).map((file) => textOf(file.path)));
    if (review.message) suggestMessage(checkoutId, review.message);
    if (review.identity) {
      authorName ||= review.identity.name;
      authorEmail ||= review.identity.email;
    }
  }

  /** Reads the folder as it is now, keeping the choices that still exist. */
  function prepareAgain(keepError = false) {
    frozen = status;
    const now = files.map((file) => file.path);
    included = whole ? now : included.filter((path) => now.includes(path));
    void prepare(keepError);
  }

  /** Changes the selection. Git reads it once the clicks pause. */
  function choose(paths: string[], working = workingFiles) {
    whole = false;
    included = paths;
    workingFiles = working;
    clearTimeout(timer);
    ++request;
    prepared = undefined;
    preparing = Boolean(paths.length);
    timer = setTimeout(() => void prepare(), PREPARE_DELAY_MS);
  }

  function toggle(path: string) {
    if (included.includes(path)) ticked.delete(path);
    else ticked.add(path);
    choose(included.includes(path) ? included.filter((item) => item !== path) : [...included, path]);
  }

  function changeSource(path: string, working: boolean) {
    choose(included, working ? [...workingFiles, path] : workingFiles.filter((item) => item !== path));
  }

  function selectReviewed() {
    // Review shows the file on disk, so that is the version that was reviewed.
    const mixed = reviewedFiles.filter((file) => file.staged && file.working).map((file) => file.path);
    choose(reviewedFiles.map((file) => file.path), [...new Set([...workingFiles, ...mixed])]);
  }

  function leaveOut() {
    const out = new Set(problems.map(({ path }) => path));
    const renamedFrom = new Map(frozenFiles.map((file) => [file.path, file.staged?.previousPath]));
    whole = false;
    included = included.filter((path) => !out.has(path) && !out.has(renamedFrom.get(path) ?? ''));
    void prepare();
  }

  async function saveAuthor() {
    if (busy || !authorName.trim() || !authorEmail.trim()) return;
    savingAuthor = true;
    error = '';
    try {
      await client.setIdentity?.(checkoutId, authorName.trim(), authorEmail.trim());
      savingAuthor = false;
      void prepare();
      summary?.focus();
    } catch (failure) {
      error = message(failure);
    } finally {
      savingAuthor = false;
    }
  }

  /**
   * Commits a prepared selection and says how it ended, wherever the user is
   * by then. Resolves to the receipt when a commit was made, or to
   * 'uncertain' when it may have been.
   */
  async function finish(target: CommitPreview, text: string, base: CheckoutStatus, wrote: string, undoable: boolean): Promise<CommitReceipt | 'uncertain' | undefined> {
    const { id: confirmation } = target;
    if (confirmation === null) return;
    // From here on it is these files. After a refusal the form stays with them.
    whole = false;
    const report = (memory: CommitMemory) => {
      if (gone) updateWork(origin.id, { finished: memory });
      else last = memory;
    };
    try {
      const outcome = await runCommit(origin.id, (onStep) => client.confirm(origin.id, confirmation, text, onStep));
      if (outcome.state === 'hookChanged') {
        reviewHook(outcome);
        return;
      }
      if (outcome.state === 'hookRefused') {
        updateWork(origin.id, { refused: { ...outcome, files: target.files.map((file) => textOf(file.path)), branch: base.branch } });
        failed(outcome.reason);
        if (!gone) prepareAgain(true);
        return;
      }
      if (outcome.state !== 'complete') {
        report({ canUndo: false, files: 0, wrote: 'You', pushed: false, notice: commitRecovery(outcome) });
        clearText(origin.id);
        return 'uncertain';
      }
      report({
        receipt: outcome.receipt, files: target.files.length, wrote, pushed: false, notice: '',
        canUndo: Boolean(base.head) && undoable,
      });
      clearText(origin.id);
      return outcome.receipt;
    } catch (failure) {
      failed(message(failure));
      if (!gone) prepareAgain(true);
      return;
    }
  }

  /** Shows a failure in the open form, else with the folder, and names the folder when another one is open. */
  function failed(reason: string) {
    if (!gone && dialog?.open) {
      error = reason;
      return;
    }
    updateWork(origin.id, { failure: reason });
    if (gone) origin.notify(t('commit.failedElsewhere'));
  }

  /** Copies what an agent needs to fix the cause of the refusal. */
  async function copyForAgent() {
    if (!refused) return;
    const { files: committed, branch } = refused;
    try {
      await navigator.clipboard.writeText(hookFailedText({ folder, repository, branch: branch ?? folder }, refused, committed));
      copied = refused;
    } catch {
      draftFallback = t('commit.copyFailed');
    }
  }

  /** A hook changed files: offers its version for review, to commit in one more click. */
  function reviewHook(change: HookChange) {
    failed(change.output ? `${change.reason}\n\n${change.output}` : change.reason);
    if (gone) return;
    ++request;
    preparing = false;
    if (change.preview) {
      present(change.preview);
      formatted = true;
      return;
    }
    // The hook edited the files on disk. Take that version, except where the
    // disk already held edits the user had left out.
    const changed = new Set(change.paths.map(textOf));
    const taken = frozenFiles.filter((file) => changed.has(file.path) && !(file.staged && file.working)).map((file) => file.path);
    workingFiles = [...new Set([...workingFiles, ...taken])];
    // The message still describes these files.
    const { drafted } = commitWork(checkoutId);
    if (drafted) updateWork(checkoutId, { drafted: { ...drafted, about: selectionKey(included, workingFiles) } });
    void prepare(true);
  }

  /**
   * Commits every file with a drafted message, without the form. The form
   * opens with that message when something needs the user.
   */
  export async function commitDrafted(target: CommitPreview, text: string, base: CheckoutStatus, tool: string, onPushing?: () => void) {
    if (busy || gone) return;
    editing = false;
    thenPush = Boolean(onPushing);
    frozen = base;
    included = groupFiles(base).map((file) => file.path);
    workingFiles = [];
    secrets = [];
    ticked = new Set();
    const own = commitWork(origin.id);
    const made = await finish(target, text, base, tool, true);
    if (!made) {
      offerMessage(origin.id, text, { tool, about: selectionKey(included, workingFiles) });
      if (!gone && commitWork(origin.id).failure) resume();
    } else {
      // Text typed earlier for another commit stays.
      updateWork(origin.id, { subject: own.subject, body: own.body, drafted: own.drafted });
      if (onPushing && made !== 'uncertain') await pushAfter(made, base.branch, onPushing);
    }
    if (!gone) onComplete();
  }

  async function pushAfter(made: CommitReceipt, branch: string | null, onPushing?: () => void) {
    if (gone) {
      const { finished } = commitWork(origin.id);
      if (finished) updateWork(origin.id, { finished: { ...finished, pushError: t('commit.leftBeforePush') } });
      return;
    }
    onPushing?.();
    const refused = await onPush(made.oid, branch);
    if (!gone) remember(refused ? { pushError: refused } : { pushed: true });
  }

  async function submit() {
    if (locked) return;
    if (editing) {
      await saveMessage();
      return;
    }
    if (blocked || !ready || !prepared || !frozen) return;
    const base = frozen;
    const wrote = work.drafted?.tool ?? 'You';
    const undoable = !workingFiles.some((path) => included.includes(path));
    error = '';
    const made = await finish(prepared, messageOf(work), base, wrote, undoable);
    if (made && made !== 'uncertain' && thenPush) await pushAfter(made, base.branch);
    if (gone) return;
    if (made) dialog?.close();
    onComplete();
  }

  async function saveMessage() {
    const previous = receipt;
    if (!previous || !draftMessage.trim()) return;
    error = '';
    try {
      const changed = await runCommit(origin.id, (onStep) => client.rewrite(origin.id, previous.oid, draftMessage, onStep));
      if (gone) {
        if (changed && last) updateWork(origin.id, { finished: { ...last, receipt: changed, wrote: 'You', dismissed: false } });
        return;
      }
      remember({ receipt: changed ?? undefined, wrote: 'You', dismissed: false });
      dialog?.close();
    } catch (failure) {
      failed(message(failure));
    }
    if (!gone) onComplete();
  }

  function stopCommit() {
    if (running?.step?.step === 'hook' && !confirmStop) {
      confirmStop = true;
      return;
    }
    confirmStop = false;
    updateWork(checkoutId, { running: { ...running, stopping: true } });
    client.stop?.(checkoutId).catch((failure) => { error = message(failure); });
  }

  function closeReview() {
    if (dialog?.open) return;
    open = false;
    if (editing && receipt) updateWork(checkoutId, { rewrite: { oid: receipt.oid, text: draftMessage } });
    stopDraft();
    // A running commit keeps its place: the form can open again on the result.
    if (running) return;
    clearTimeout(timer);
    ++request;
    prepared = undefined;
    preparing = false;
  }

  async function undo() {
    if (busy || !receipt || !canUndo) return;
    undoing = true;
    error = '';
    try {
      const { subject, message: undone } = receipt;
      await client.rewrite(checkoutId, receipt.oid);
      if (hasText(work)) notify(t('history.undoneOwnText', { subject }), { tone: 'success' });
      else offerMessage(checkoutId, undone);
      remember({ receipt: undefined, dismissed: true });
      onComplete();
    } catch (failure) {
      error = message(failure);
    } finally {
      undoing = false;
    }
  }

  function keys(event: KeyboardEvent) {
    if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey) || event.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    void submit();
  }

  function unfold(path: string, unfolded: boolean) {
    if (openFiles.has(path) === unfolded) return;
    const now = new Set(openFiles);
    if (unfolded) now.add(path);
    else now.delete(path);
    openFiles = now;
  }

  function noPatch({ content, size }: CommitPreviewFile): string {
    const named = content === 'binary' ? t('commit.binary') : content === 'tooLarge' ? t('commit.tooLarge')
      : content === 'notUtf8' ? t('commit.notUtf8') : '';
    return size == null ? named : `${named} · ${formatSize(size)}`;
  }
</script>

{#snippet progress()}
  {#if running?.step && running.step.step !== 'saving'}
    <div class="commit-progress">
      <p role="status"><i class="pulse"></i>{running.stopping ? t('commit.stopping')
        : running.step.step === 'hook' ? t('commit.runningHook', { hook: running.step.hook }) : t('commit.signing')}</p>
      {#if !running.stopping && client.stop}
        {#if confirmStop}
          <p class="warning-text" role="alert">{t('commit.stopWarning')}</p>
          <button class="button keep" type="button" onclick={() => { confirmStop = false; }}>{t('commit.keepWaiting')}</button>
          <button class="button bordered" type="button" onclick={stopCommit}>{t('commit.stopAnyway')}</button>
        {:else}
          <button class="button bordered" type="button" onclick={stopCommit}>{t('commit.stop')}</button>
        {/if}
      {/if}
    </div>
  {/if}
{/snippet}

{#if !open && (running?.step || work.failure)}
  <section class="step-message" aria-label={t('commit.attempt')} {@attach inStack}>
    {#if running}
      {@render progress()}
    {:else if work.failure}
      <p class="warning-text output" role="alert">{work.failure}</p>
      <span class="message-actions">
        <button class="text-action" onclick={resume} disabled={!writingAllowed || !files.length}>{t('commit.openForm')}</button>
        <button class="icon-button" aria-label={t('commit.dismissFailure')} onclick={() => updateWork(checkoutId, { failure: undefined })}><X /></button>
      </span>
    {/if}
  </section>
{/if}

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
    {#if error && !open}<p class="warning-text" role="status">{error}</p>{/if}
  </section>
{/if}

<dialog class="popover commit-dialog" bind:this={dialog} aria-labelledby="commit-heading"
  onclose={closeReview} onkeydown={keys}>
  <div class="commit-content">
    <header>
      <div><h2 id="commit-heading">{editing ? t('commit.editHeading') : t('commit.heading')}</h2>
          <p class="destination"><strong>{repository}</strong> · {editing ? status.branch : frozen?.branch}</p>
          <p class="destination muted">{folder}</p></div>
      <button class="button" type="button" aria-label={t('commit.close')} onclick={() => dialog?.close()}><X /></button>
    </header>
    {#if editing}
      <p class="muted">{t('commit.rewriteWarning')}</p>
      <label>{t('commit.messageLabel')} <textarea bind:value={draftMessage} rows="8" disabled={busy}></textarea></label>
    {:else}
      {#if draftFallback}<p class="muted" role="status">{draftFallback}</p>{/if}
      {#if secretsLeft.length}
        <p class="warning-text" role="status">{t('commit.secretsLeftOut', { count: secretsLeft.length, n: formatNumber(secretsLeft.length), path: secretsLeft[0] })}</p>
      {/if}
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
              <button class="button" disabled={locked} onclick={() => choose(included.length ? [] : frozenFiles.map(file => file.path))}>
                {included.length ? t('commit.clearSelection') : t('commit.selectAll')}</button>
              {#if reviewedFiles.length && reviewedFiles.length < frozenFiles.length}
                <button class="button" disabled={locked} onclick={selectReviewed}>{t('commit.selectReviewed')}</button>
              {/if}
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
      {#if problems.length}
        <section class="commit-problems" aria-label={t('commit.problems')}>
          <p class="warning-text" role="alert">{t('commit.problemsHeading', { count: problems.length, n: formatNumber(problems.length) })}</p>
          <ul>
            {#each problems as problem (problem.path)}<li><span class="path">{problem.path}</span> <span class="muted">{problem.reason}</span></li>{/each}
          </ul>
          <button class="button bordered" type="button" disabled={locked} onclick={leaveOut}>{t('commit.leaveOut')}</button>
        </section>
      {/if}
      {#if prepared?.identity}
        <form class="commit-author" onsubmit={(event) => { event.preventDefault(); void saveAuthor(); }}>
          <p>{t('commit.authorMissing')}</p>
          <label>{t('commit.authorName')} <input bind:value={authorName} autocomplete="name" maxlength="200" disabled={locked} /></label>
          <label>{t('commit.authorEmail')} <input bind:value={authorEmail} type="email" autocomplete="email" maxlength="200" disabled={locked} /></label>
          <button class="button bordered" disabled={locked || !authorName.trim() || !authorEmail.trim()}>{t('commit.saveAuthor')}</button>
        </form>
      {/if}
      {#if writer && !hasText(work)}
        <div class="draft-actions">
          {#if drafting !== undefined}
            <span role="status">{t('commit.writingMessage')}</span>
            <button class="button bordered" onclick={stopDraft}>{t('commit.stop')}</button>
          {:else}
            <button class="button bordered" onclick={generate} disabled={!ready || locked}>
              <Sparkles /> {t('commit.generate', { tool: writer.tool })}
            </button>
          {/if}
        </div>
      {/if}
      {#if work.drafted}<span class="muted">{t('commit.draftedByLabel', { tool: work.drafted.tool })}</span>{/if}
      <label>{t('commit.summary')} <input bind:this={summary} maxlength="200" disabled={locked}
        bind:value={() => work.subject, (subject) => updateWork(checkoutId, { subject })} /></label>
      <label>{t('commit.description')} <textarea rows="3" disabled={locked}
        bind:value={() => work.body, (body) => updateWork(checkoutId, { body })}></textarea></label>
      {#if unchanged.length}
        <p class="muted">{t('commit.unchanged', { count: unchanged.length, n: formatNumber(unchanged.length), path: unchanged[0] })}</p>
      {/if}
      {#if prepared?.files.length}
        {#key prepared.id}
          <section class="commit-review" aria-label={t('commit.prepared')}>
            <h3>{t('commit.changesToCommit')}</h3>
            <div class="review-files">
              {#each listed as file (textOf(file.path))}
                {@const path = textOf(file.path)}
                {@const plain = (file.content ?? 'text') === 'text'}
                {@const from = file.oldPath ? textOf(file.oldPath) : path}
                <details open={openFiles.has(path)} ontoggle={(event) => unfold(path, event.currentTarget.open)}>
                  <summary><span class="path">{from === path ? path : `${from} → ${path}`}</span>
                    <span class="muted">· {file.staged ? t('commit.staged') : t('commit.workingFile')}{plain ? '' : ` · ${noPatch(file)}`}</span></summary>
                  {#if openFiles.has(path)}
                    {#if !plain}<p class="muted">{t('commit.noPatch')}</p>{/if}
                    {#each file.patches as patch (patch.source)}
                      {@const { lines, hidden } = patchLines(patch.text)}
                      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need to scroll long lines.) -->
                      <pre tabindex="0" role="region" aria-label={t('commit.patchFor', { path })}><code>{#each lines as line, index (index)}<span class={line.kind}>{line.text || ' '}</span>{/each}</code></pre>
                      {#if hidden}<p class="muted">{t('commit.moreLines', { count: hidden, n: formatNumber(hidden) })}</p>{/if}
                    {/each}
                  {/if}
                </details>
              {/each}
              {#if listed.length < prepared.files.length}
                <button class="button" type="button" onclick={() => { showAll = true; }}>{t('commit.showAll', { count: prepared.files.length, n: formatNumber(prepared.files.length) })}</button>
              {/if}
            </div>
          </section>
        {/key}
      {/if}
    {/if}
    <div class="foot">
      {#if error}
        <p class="warning-text output" role="alert">{error}</p>
        {#if refused}
          <button class="button bordered" type="button" onclick={copyForAgent}>{t('commit.copyForAgent')}</button>
          {#if copied === refused}<p class="muted" role="status">{t('commit.copiedForAgent')}</p>{/if}
        {/if}
        {#if !editing && !prepared && !preparing && included.length}<button class="button bordered" type="button" onclick={() => prepareAgain()}>{t('commit.prepareAgain')}</button>{/if}
      {/if}
      {@render progress()}
      <footer>
        {#if preparing}<span class="muted hint" role="status">{t('commit.reading')}</span>
        {:else if blocked}<span class="muted hint" id="commit-blocked">{blocked}</span>{/if}
        <button class="button" type="button" onclick={() => dialog?.close()}>{running ? t('commit.hide') : t('commit.cancel')}</button>
        <button class="button primary" type="button" onclick={submit} title={t('commit.shortcut')}
          aria-describedby={blocked ? 'commit-blocked' : undefined}
          disabled={locked || (editing ? !draftMessage.trim() : Boolean(blocked) || !ready)}>
          {running ? t('commit.saving') : editing ? t('commit.saveMessage') : thenPush ? t('commit.commitAndPush') : !included.length ? t('commit.selectFiles')
            : formatted ? t('commit.commitFormatted') : t('commit.commitFiles', { count: included.length, n: formatNumber(included.length) })}
        </button>
      </footer>
    </div>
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
  /* What went wrong or is running stays in view with the buttons. */
  .foot {
    position: sticky; bottom: -18px; display: grid; gap: 10px;
    margin: 0 -18px -18px; padding: 12px 18px; background: var(--floating);
    border-top: 1px solid var(--rule);
  }
  .foot > p { margin: 0; }
  .foot > .button { justify-self: start; }
  footer { justify-content: flex-end; flex-wrap: wrap; }
  label { display: grid; gap: 5px; }
  input:not([type="checkbox"]), textarea { width: 100%; border: 1px solid var(--field); color: var(--label); background: var(--editor); padding: 7px; border-radius: 4px; font: inherit; }
  .file-options, .review-files { max-height: 32vh; overflow: auto; }
  .selection-tools { position: sticky; top: 0; background: var(--floating); }
  .file-options p { margin: 4px 0; color: var(--ink2); }
  .file-options { scroll-padding-top: 38px; }
  .file-option select { font: inherit; background: var(--editor); color: var(--ink); border: 1px solid var(--field); border-radius: 5px; padding: 4px; }
  .file-option .file-choice { flex: 1; min-width: 0; }
  details { padding-block: 4px; }
  .commit-review { display: grid; gap: 4px; min-width: 0; }
  .commit-review h3 { margin: 0; font-size: inherit; }
  .commit-review .path { overflow-wrap: anywhere; }
  .review-files { border: 1px solid var(--line); border-radius: 4px; padding-inline: 8px; }
  .review-files details + details { border-top: 1px solid var(--line); }
  pre { margin: 0; padding: 8px; overflow: auto; background: var(--editor); font: var(--fs-code, 12px)/var(--lh-code, 1.6) var(--font-mono, monospace); font-variant-ligatures: none; }
  pre code { display: block; width: max-content; min-width: 100%; font: inherit; }
  pre span { display: block; }
  pre .add { color: var(--add-text); background: var(--add-bg); }
  pre .remove { color: var(--remove-text); background: var(--remove-bg); }
  pre .hunk, pre .note { color: var(--ink2); }
  .output { max-height: 30vh; overflow: auto; white-space: pre-wrap; }
  .hint { margin-inline-end: auto; }
  .commit-progress { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .commit-progress p { margin: 0; flex: 1 1 220px; }
  .commit-progress .warning-text { flex-basis: 100%; }
  .commit-progress .pulse { display: inline-block; margin-inline-end: 8px; vertical-align: 1px; }
  .commit-progress .keep { margin-inline-start: auto; }
  .commit-problems, .commit-author { display: grid; gap: 8px; justify-items: start; }
  .commit-problems p, .commit-author p { margin: 0; }
  .commit-problems ul { max-height: 24vh; overflow: auto; margin: 0; padding-inline-start: 18px; }
  .commit-author label { width: 100%; }
  summary { cursor: pointer; }
  .file-choice { display: flex; align-items: center; gap: 8px; min-height: 30px; overflow-wrap: anywhere; cursor: pointer; }
  .file-option:hover { background: var(--row-hover); }
  .file-options > summary { padding-block: 5px; font-weight: 600; }
  .file-options .button { color: var(--accent); font-size: 13px; padding-inline: 0; }
</style>
