<script lang="ts">
  import { tick } from 'svelte';
  import { FolderOpen, X } from '@lucide/svelte';
  import type { CloneProblem, CloneResult, GitClient } from '../client';
  import { fileManager } from '../platform';

  let { client, lastParent, onStart, onComplete, onOpen }: {
    client: GitClient;
    lastParent: string;
    onStart: () => void;
    onComplete: (result: Extract<CloneResult, { kind: 'complete' }>, parent: string) => string | undefined;
    onOpen: (id: string) => void;
  } = $props();

  type Field = 'remote' | 'parent' | 'name';
  const errors: Record<CloneProblem, { field?: Field; message: string }> = {
    remote: { field: 'remote', message: 'Enter an HTTPS, SSH, or local file URL for a Git repository. Use your Git credential helper for sign-in.' },
    parent: { field: 'parent', message: 'Choose an existing folder on your computer.' },
    name: { field: 'name', message: 'Enter a folder name of up to 255 characters, without < > : " / \\ | ? * or a reserved Windows name.' },
    destination_exists: { field: 'name', message: 'A file or folder already exists at this destination. Choose a different name or parent folder.' },
    destination_unavailable: { field: 'parent', message: 'Couldn’t write to this location. Choose a folder you can write to.' },
    path_too_long: { field: 'parent', message: 'Git hit a path length limit. Try a shorter parent folder or folder name.' },
    authentication: { field: 'remote', message: 'Git couldn’t sign in. Check your access and your Git credential helper or SSH agent, then retry.' },
    host_key: { field: 'remote', message: 'SSH couldn’t verify the server. Verify the host key with your Git provider, then retry.' },
    connection: { field: 'remote', message: 'Git couldn’t reach the repository. Check the URL, your access, and your connection.' },
    timed_out: { message: 'Git stopped after 15 minutes. Check your connection before retrying.' },
    git_failed: { message: 'Git couldn’t finish the clone. Check the URL, available disk space, and your Git setup before retrying.' },
    move_failed: { field: 'parent', message: 'Git downloaded the repository, but couldn’t move it into the destination.' },
  };

  let dialog: HTMLDialogElement;
  let form: HTMLFormElement;
  let progressMessage: HTMLDivElement;
  let remote = $state('');
  let parent = $state('');
  let name = $state('');
  let nameEdited = false;
  let choosing = $state(false);
  let phase = $state<'cloning' | 'finishing'>();
  let fieldError = $state<{ field: Field; message: string }>();
  let result = $state<{ message: string; path: string; remaining?: string; retry?: boolean; openId?: string }>();
  const destination = $derived(parent.trim() && name.trim()
    ? `${parent.trim().replace(/[\\/]+$/, '')}\\${name}` : '');

  export function show(retry = false) {
    if (phase) {
      progressMessage.focus();
      return;
    }
    if (dialog.open) return;
    if (!retry && !result?.retry) {
      remote = '';
      parent = lastParent;
      name = '';
      nameEdited = false;
      fieldError = undefined;
    }
    dialog.showModal();
    (form.elements.namedItem(fieldError?.field ?? 'remote') as HTMLInputElement).focus();
  }

  function clearError(field: Field) {
    if (fieldError?.field === field) fieldError = undefined;
  }

  function updateRemote(value: string) {
    remote = value;
    clearError('remote');
    if (nameEdited) return;
    const valueToParse = value.trim();
    try {
      const path = valueToParse.includes('://') ? new URL(valueToParse).pathname
        : valueToParse.match(/^[\w.@-]+:(?!:)(.+)$/)?.[1] ?? '';
      const segment = path.replace(/\/+$/, '').split('/').at(-1) ?? '';
      name = decodeURIComponent(segment).replace(/\.git$/i, '');
    } catch {
      name = '';
    }
  }

  async function browse() {
    choosing = true;
    try {
      const picked = await client.chooseFolder(true);
      if (picked) {
        parent = picked;
        clearError('parent');
        (form.elements.namedItem('name') as HTMLInputElement).focus();
      }
    } catch {
      fieldError = { field: 'parent', message: 'Couldn’t open the folder picker. Enter the parent folder path here.' };
    } finally {
      choosing = false;
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (phase || choosing) return;
    fieldError = undefined;
    result = undefined;
    phase = 'cloning';
    onStart();
    dialog.close();
    const launchFocus = document.activeElement;
    try {
      const outcome = await client.cloneRepository(remote.trim(), parent.trim(), name, () => {
        if (phase === 'cloning') phase = 'finishing';
      });
      if (outcome.kind === 'complete') {
        const openId = onComplete(outcome, parent.trim());
        result = { message: 'Repository cloned', path: outcome.repository.path, openId };
      } else if (outcome.kind === 'unlisted') {
        result = { message: 'The clone is on disk. Use Add folder to open this checkout in the app.', path: outcome.path };
      } else {
        const { field, message } = errors[outcome.problem];
        if (field) fieldError = { field, message };
        const remaining = outcome.remaining ? (outcome.downloaded
          ? `Downloaded checkout saved at ${outcome.remaining}\\checkout. Use Add folder to open it there.`
          : `An incomplete clone may remain at ${outcome.remaining}. Check it in ${fileManager} before removing it.`) : undefined;
        result = { message, path: outcome.path ?? '', remaining, retry: true };
        // Correct input errors in place when focus is still on the launch control.
        // A reader who resumed review can return through the notice.
        if (field && !outcome.remaining && ['remote', 'parent', 'name', 'destination_exists', 'destination_unavailable', 'path_too_long'].includes(outcome.problem)
          && document.activeElement === launchFocus && !document.querySelector('dialog[open]')) {
          phase = undefined;
          await tick();
          if (document.activeElement === launchFocus && !document.querySelector('dialog[open]')) show(true);
        }
      }
    } catch (error) {
      result = { message: typeof error === 'string' ? error : 'The clone was interrupted. Check the destination folder before retrying.', path: destination, retry: true };
    } finally {
      phase = undefined;
    }
  }

</script>

<dialog id="clone-dialog" class="clone-dialog" aria-labelledby="clone-heading" bind:this={dialog}>
  <form bind:this={form} onsubmit={submit}>
    <h2 id="clone-heading">Clone repository</h2>
    <div class="field">
      <label for="clone-remote">Repository URL</label>
      <input id="clone-remote" name="remote" value={remote}
        oninput={(event) => updateRemote(event.currentTarget.value)}
        placeholder="https://host/owner/repository.git" spellcheck="false" autocomplete="off"
        aria-invalid={fieldError?.field === 'remote'} aria-describedby="clone-remote-error" />
      <p id="clone-remote-error" class="field-error">{fieldError?.field === 'remote' ? fieldError.message : ''}</p>
    </div>
    <div class="field">
      <label for="clone-parent">Parent folder</label>
      <div class="path-field">
        <input id="clone-parent" name="parent" bind:value={parent} oninput={() => clearError('parent')}
          spellcheck="false" autocomplete="off" aria-invalid={fieldError?.field === 'parent'}
          aria-describedby="clone-parent-error" />
        <button class="button bordered" type="button" onclick={browse} disabled={choosing}><FolderOpen /> Browse…</button>
      </div>
      <p id="clone-parent-error" class="field-error">{fieldError?.field === 'parent' ? fieldError.message : ''}</p>
    </div>
    <div class="field">
      <label for="clone-name">Repository folder name</label>
      <input id="clone-name" name="name" bind:value={name} oninput={() => { nameEdited = Boolean(name); clearError('name'); }}
        spellcheck="false" autocomplete="off" aria-invalid={fieldError?.field === 'name'} aria-describedby="clone-name-error" />
      <p id="clone-name-error" class="field-error">{fieldError?.field === 'name' ? fieldError.message : ''}</p>
    </div>
    <div class="destination">
      <span>Destination</span>
      {#if destination}<span class="path">{destination}</span>
      {:else}<span class="muted">Choose a parent folder and enter a folder name.</span>{/if}
    </div>
    <div class="form-actions">
      <button class="button bordered" type="button" onclick={() => dialog.close()}>Cancel</button>
      <button class="button primary" type="submit" disabled={choosing}>Clone</button>
    </div>
  </form>
</dialog>

<div class="notice clone-notice" hidden={!phase && !result}>
  <div class="clone-copy" role="status" aria-atomic="true" tabindex="-1" bind:this={progressMessage}>
    {#if phase}
      <strong>{phase === 'cloning' ? 'Cloning repository…' : 'Preparing checkout…'}</strong>
      <span class="path">{destination}</span>
    {:else if result}
      <strong>{result.message}</strong>
      {#if result.path}<span class="path">{result.path}</span>{/if}
      {#if result.remaining}<span>{result.remaining}</span>{/if}
    {/if}
  </div>
  {#if !phase && result}
    {#if result.openId}
      <button class="button bordered" onclick={() => { if (result?.openId) onOpen(result.openId); result = undefined; }}>Open repository</button>
    {:else if result.retry}
      <button class="button bordered" onclick={() => show(true)}>Edit and retry</button>
    {/if}
    <button class="icon-button" aria-label="Dismiss clone message" onclick={() => { result = undefined; }}><X /></button>
  {/if}
</div>

<style>
  .clone-dialog {
    box-sizing: border-box;
    width: min(480px, calc(100% - 32px));
    max-height: calc(100% - 32px);
    padding: 24px;
    border: 0;
    border-radius: 12px;
    background: var(--floating);
    color: var(--label);
    box-shadow: var(--shadow);
  }
  .clone-dialog::backdrop { background: oklch(10% .006 265 / .40); }
  form { display: grid; gap: 13px; }
  h2 { margin: 0 0 4px; font-size: 17px; }
  .field { display: grid; gap: 5px; min-width: 0; }
  label { font-weight: 600; }
  .path-field { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px; }
  input {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    min-height: 34px;
    padding: 6px 9px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 6px;
    color: var(--label);
    font: inherit;
  }
  input::placeholder { color: var(--muted); }
  input[aria-invalid="true"] { border-color: var(--changed); }
  .field-error { margin: 0; color: var(--changed); }
  .field-error:empty { display: none; }
  .destination {
    display: grid;
    gap: 4px;
    padding: 9px 11px;
    background: var(--surface);
    border-radius: 6px;
    overflow-wrap: anywhere;
  }
  .form-actions { display: flex; justify-content: flex-end; gap: 8px; padding-top: 3px; }
  .clone-notice[hidden] { display: none; }
  .clone-notice {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 9px;
    padding: 9px 10px 9px 12px;
  }
  .clone-copy { display: grid; flex: 1 1 190px; min-width: 0; gap: 3px; overflow-wrap: anywhere; }
  .clone-copy strong { font-weight: 600; }
  @media (max-width: 520px) {
    .clone-dialog { padding: 16px; }
  }
</style>
