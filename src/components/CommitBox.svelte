<script lang="ts">
  import { GitCommitHorizontal, X } from '@lucide/svelte';
  import type { CheckoutStatus, FileChange } from '../client';
  import type { CommitClient, CommitReceipt } from '../commit-client';

  let { checkoutId, status, client, onComplete }: {
    checkoutId: string;
    status: CheckoutStatus;
    client: CommitClient;
    onComplete: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let editing = $state(false);
  let draftSubject = $state('');
  let draftBody = $state('');
  let included = $state.raw<string[]>([]);
  let workingFiles = $state.raw<string[]>([]);
  let busy = $state(false);
  let preparing = $state(false);
  let error = $state('');
  let prepared = $state<number>();
  let receipt = $state.raw<CommitReceipt>();
  let canUndo = $state(false);
  let frozen = $state.raw<CheckoutStatus>();
  let request = 0;
  const files = $derived(groupFiles(status));
  const frozenFiles = $derived(frozen ? groupFiles(frozen) : []);
  const writingAllowed = $derived(Boolean(status.branch && !status.operation && !status.files.some((file) => file.kind === 'conflict')));
  const canRewrite = $derived(Boolean(receipt && !status.hasRemote));

  function message(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure);
  }

  function groupFiles(snapshot: CheckoutStatus) {
    const byPath = new Map<string, { path: string; staged?: FileChange; working?: FileChange }>();
    for (const file of snapshot.files) {
      if (file.kind === 'conflict') continue;
      const entry = byPath.get(file.path) ?? { path: file.path };
      if (file.kind !== 'untracked' && file.index) entry.staged = file;
      if (file.kind === 'untracked' || file.worktree) entry.working = file;
      byPath.set(file.path, entry);
    }
    return [...byPath.values()];
  }

  function open(edit: boolean) {
    if (busy || (edit ? !receipt : !writingAllowed)) return;
    editing = edit;
    error = '';
    if (edit) {
      draftSubject = receipt?.subject ?? '';
      draftBody = '';
    } else {
      frozen = status;
      included = files.map((file) => file.path);
      workingFiles = [];
      void prepare();
    }
    dialog?.showModal();
  }

  async function prepare() {
    const id = ++request;
    prepared = undefined;
    if (!frozen || !included.length) {
      preparing = false;
      return;
    }
    const keep = new Set(included);
    const selection = frozenFiles.filter(({ path }) => keep.has(path)).flatMap(({ path, staged, working }) => {
      if (staged && !workingFiles.includes(path)) return [{ file: staged, staged: true }];
      return working ? [{ file: working, staged: false }] : [];
    });
    preparing = true;
    error = '';
    try {
      const confirmation = await client.prepare(checkoutId, selection, frozen);
      if (id === request) prepared = confirmation.id;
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

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !draftSubject.trim() || (!editing && prepared === undefined)) return;
    const target = prepared;
    const previous = receipt;
    const text = [draftSubject.trim(), draftBody.trim()].filter(Boolean).join('\n\n');
    busy = true;
    error = '';
    try {
      if (editing && previous) {
        receipt = await client.rewrite(checkoutId, previous.oid, text) ?? undefined;
      } else if (target !== undefined) {
        receipt = await client.confirm(checkoutId, target, text);
        canUndo = Boolean(frozen?.head);
      }
      draftSubject = '';
      draftBody = '';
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

  async function undo() {
    if (busy || !receipt) return;
    busy = true;
    error = '';
    try {
      await client.rewrite(checkoutId, receipt.oid);
      receipt = undefined;
      onComplete();
    } catch (failure) {
      error = message(failure);
    } finally {
      busy = false;
    }
  }
</script>

<div class="commit-box">
  {#if receipt}
    <section class="commit-receipt" aria-label="Last commit">
      <span class="muted" role="status">Committed {receipt.oid.slice(0, 8)}</span>
      <strong title={receipt.subject}>{receipt.subject}</strong>
      {#each receipt.hookWarnings as warning (warning)}<p>{warning}</p>{/each}
      {#if canRewrite}
        <div class="receipt-actions">
          <button class="button" disabled={busy} onclick={() => open(true)}>Edit</button>
          {#if canUndo}<button class="button" disabled={busy} onclick={undo}>Undo</button>{/if}
        </div>
      {/if}
      {#if error && !dialog?.open}<p role="status">{error}</p>{/if}
    </section>
  {/if}
  {#if files.length && writingAllowed}
    <button class="button primary commit-button" onclick={() => open(false)}>
      <GitCommitHorizontal /> Commit {files.length} {files.length === 1 ? 'file' : 'files'}
    </button>
  {/if}
</div>

<dialog class="popover commit-dialog" bind:this={dialog} aria-labelledby="commit-heading"
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <form onsubmit={submit}>
    <header>
      <div><h2 id="commit-heading">{editing ? 'Edit commit message' : 'Commit changes'}</h2><span class="muted">{frozen?.branch ?? status.branch}</span></div>
      <button class="button" type="button" aria-label="Close commit" onclick={() => dialog?.close()} disabled={busy}><X /></button>
    </header>
    <label>Summary <input bind:value={draftSubject} required maxlength="200" /></label>
    <label>Description <textarea bind:value={draftBody} rows="4"></textarea></label>
    {#if !editing}
      <details>
        <summary>Choose files · {included.length} selected</summary>
        {#each frozenFiles as file (file.path)}
          <div class="file-option">
            <label class="file-choice"><input type="checkbox" checked={included.includes(file.path)} onchange={() => toggle(file.path)} disabled={busy} /> <span class="path">{file.path}</span></label>
            {#if file.staged && file.working}
              <select aria-label={`Version of ${file.path}`} value={workingFiles.includes(file.path) ? 'working' : 'staged'}
                disabled={busy || !included.includes(file.path)} onchange={(event) => changeSource(file.path, event.currentTarget.value === 'working')}>
                <option value="staged">Staged</option>
                <option value="working">Working file</option>
              </select>
            {/if}
          </div>
        {/each}
      </details>
    {/if}
    {#if error}
      <p class="warning-text" role="alert">{error}</p>
      {#if !editing && !prepared}<button class="button bordered" type="button" onclick={prepare}>Prepare again</button>{/if}
    {/if}
    <footer>
      {#if preparing}<span class="muted" role="status">Reading selected changes…</span>{/if}
      <button class="button" type="button" disabled={busy} onclick={() => dialog?.close()}>Cancel</button>
      <button class="button primary" type="submit" disabled={busy || !draftSubject.trim() || (!editing && prepared === undefined)}>
        {busy ? 'Saving…' : editing ? 'Save message' : 'Commit'}
      </button>
    </footer>
  </form>
</dialog>

<style>
  .commit-box { margin-top: auto; flex: none; padding: 10px; }
  .commit-box:empty { padding: 0; }
  .commit-button { width: 100%; justify-content: center; }
  .file-option { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
  .commit-receipt { border-top: 1px solid var(--line); padding: 8px 2px; display: grid; gap: 3px; }
  .commit-receipt strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .receipt-actions, footer, header { display: flex; gap: 8px; align-items: center; }
  .commit-dialog { width: min(520px, calc(100vw - 32px)); max-height: calc(100vh - 32px); padding: 18px; }
  form { display: grid; gap: 12px; }
  header { justify-content: space-between; }
  footer { justify-content: flex-end; }
  label { display: grid; gap: 5px; }
  input:not([type="checkbox"]), textarea { width: 100%; border: 1px solid var(--line); color: var(--label); background: var(--editor); padding: 7px; border-radius: 4px; font: inherit; }
  details { max-height: 28vh; overflow: auto; padding-block: 4px; }
  summary { cursor: pointer; }
  .file-choice { display: flex; align-items: center; gap: 6px; margin-top: 5px; }
</style>
