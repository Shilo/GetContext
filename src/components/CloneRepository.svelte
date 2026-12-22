<script lang="ts">
  import { tick } from 'svelte';
  import { FolderOpen, X } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { CloneProblem, CloneResult, GitClient } from '../client';

  let { client, lastParent, onStart, onComplete, onOpen }: {
    client: GitClient;
    lastParent: string;
    onStart: () => void;
    onComplete: (result: Extract<CloneResult, { kind: 'complete' }>, parent: string) => string | undefined;
    onOpen: (id: string) => void;
  } = $props();

  type Field = 'remote' | 'parent' | 'name';
  const errors: Record<CloneProblem, { field?: Field; message: WhisperKey }> = {
    remote: { field: 'remote', message: 'clone.errors.remote' },
    parent: { field: 'parent', message: 'clone.errors.parent' },
    name: { field: 'name', message: 'clone.errors.name' },
    destination_exists: { field: 'name', message: 'clone.errors.destinationExists' },
    destination_unavailable: { field: 'parent', message: 'clone.errors.destinationUnavailable' },
    path_too_long: { field: 'parent', message: 'clone.errors.pathTooLong' },
    authentication: { field: 'remote', message: 'clone.errors.authentication' },
    host_key: { field: 'remote', message: 'clone.errors.hostKey' },
    connection: { field: 'remote', message: 'clone.errors.connection' },
    timed_out: { message: 'clone.errors.timedOut' },
    git_failed: { message: 'clone.errors.gitFailed' },
    move_failed: { field: 'parent', message: 'clone.errors.moveFailed' },
  };

  let dialog: HTMLDialogElement;
  let open = $state(false);
  let form: HTMLFormElement;
  let progressMessage: HTMLDivElement;
  let remote = $state('');
  let parent = $state('');
  let name = $state('');
  let nameEdited = false;
  let choosing = $state(false);
  let phase = $state<'cloning' | 'finishing'>();
  let fieldError = $state<{ field: Field; message: WhisperKey }>();
  // Text is read when shown, so a notice follows a change of language.
  let result = $state<{ message: () => string; path: string; remaining?: () => string; retry?: boolean; openId?: string }>();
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
    open = true;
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
      fieldError = { field: 'parent', message: 'clone.pickerFailed' };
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
        result = { message: () => t('clone.cloned'), path: outcome.repository.path, openId };
      } else if (outcome.kind === 'unlisted') {
        result = { message: () => t('clone.unlisted'), path: outcome.path };
      } else {
        const { field, message } = errors[outcome.problem];
        if (field) fieldError = { field, message };
        const path = outcome.remaining;
        const remaining = path ? (outcome.downloaded
          ? () => t('clone.downloadedAt', { path })
          : () => t('clone.incompleteAt', { path })) : undefined;
        result = { message: () => t(message), path: outcome.path ?? '', remaining, retry: true };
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
      // A string rejection is the core's own message and is shown as it is.
      const text = typeof error === 'string' ? error : undefined;
      result = { message: () => text ?? t('clone.interrupted'), path: destination, retry: true };
    } finally {
      phase = undefined;
    }
  }

  /** Closing without a new try gives up on a mistake that was shown beside its field. Files left on disk stay named. */
  function closed() {
    open = false;
    if (!phase && result?.retry && !result.remaining && fieldError) result = undefined;
  }
</script>

<dialog id="clone-dialog" class="clone-dialog" aria-labelledby="clone-heading" bind:this={dialog} onclose={closed}>
  <form bind:this={form} onsubmit={submit}>
    <h2 id="clone-heading">{t('clone.title')}</h2>
    <div class="field">
      <label for="clone-remote">{t('clone.remote')}</label>
      <input id="clone-remote" name="remote" value={remote}
        oninput={(event) => updateRemote(event.currentTarget.value)}
        placeholder={t('clone.remotePlaceholder')} spellcheck="false" autocomplete="off"
        aria-invalid={fieldError?.field === 'remote'} aria-describedby="clone-remote-error" />
      <p id="clone-remote-error" class="field-error">{fieldError?.field === 'remote' ? t(fieldError.message) : ''}</p>
    </div>
    <div class="field">
      <label for="clone-parent">{t('clone.parent')}</label>
      <div class="path-field">
        <input id="clone-parent" name="parent" bind:value={parent} oninput={() => clearError('parent')}
          spellcheck="false" autocomplete="off" aria-invalid={fieldError?.field === 'parent'}
          aria-describedby="clone-parent-error" />
        <button class="button bordered" type="button" onclick={browse} disabled={choosing}><FolderOpen /> {t('clone.browse')}</button>
      </div>
      <p id="clone-parent-error" class="field-error">{fieldError?.field === 'parent' ? t(fieldError.message) : ''}</p>
    </div>
    <div class="field">
      <label for="clone-name">{t('clone.name')}</label>
      <input id="clone-name" name="name" bind:value={name} oninput={() => { nameEdited = Boolean(name); clearError('name'); }}
        spellcheck="false" autocomplete="off" aria-invalid={fieldError?.field === 'name'} aria-describedby="clone-name-error" />
      <p id="clone-name-error" class="field-error">{fieldError?.field === 'name' ? t(fieldError.message) : ''}</p>
    </div>
    <div class="destination">
      <span>{t('clone.destination')}</span>
      {#if destination}<span class="path">{destination}</span>
      {:else}<span class="muted">{t('clone.destinationHint')}</span>{/if}
    </div>
    <div class="form-actions">
      <button class="button" type="button" onclick={() => dialog.close()}>{t('clone.cancel')}</button>
      <button class="button primary" type="submit" disabled={choosing}>{t('clone.submit')}</button>
    </div>
  </form>
</dialog>

<div class="notice clone-notice" hidden={!phase && (!result || open)}>
  <div class="clone-copy" role="status" aria-atomic="true" tabindex="-1" bind:this={progressMessage}>
    {#if phase}
      <strong>{phase === 'cloning' ? t('clone.cloning') : t('clone.finishing')}</strong>
      <span class="path">{destination}</span>
    {:else if result}
      <strong>{result.message()}</strong>
      {#if result.path}<span class="path">{result.path}</span>{/if}
      {#if result.remaining}<span>{result.remaining()}</span>{/if}
    {/if}
  </div>
  {#if !phase && result}
    {#if result.openId}
      <button class="button bordered" onclick={() => { if (result?.openId) onOpen(result.openId); result = undefined; }}>{t('clone.open')}</button>
    {:else if result.retry}
      <button class="button bordered" onclick={() => show(true)}>{t('clone.retry')}</button>
    {/if}
    <button class="icon-button" aria-label={t('clone.dismiss')} onclick={() => { result = undefined; }}><X /></button>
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
    border: 1px solid var(--field);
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
  .clone-copy { display: grid; flex: 1 1 150px; min-width: 0; gap: 3px; overflow-wrap: anywhere; }
  .clone-copy strong { font-weight: 600; }
  @media (max-width: 520px) {
    .clone-dialog { padding: 16px; }
  }
</style>
