<script lang="ts">
  // "Create repository…": in a folder, or in a new one inside it.
  import { FolderOpen } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import type { CreatedRepository, FolderKind, GitClient, SetupClient } from '../client';
  import { destinationOf } from '../repository-setup';
  import { errorText } from '../write-runner.svelte';
  import '../next-step.css';
  import './dialog-form.css';

  let { client, setup, onCreated }: {
    client: Pick<GitClient, 'chooseFolder'>;
    setup: Pick<SetupClient, 'folderKind' | 'createRepository'>;
    onCreated: (created: CreatedRepository) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let folderField: HTMLInputElement;
  let nameField: HTMLInputElement;
  let folder = $state('');
  let name = $state('');
  let kind = $state.raw<FolderKind>();
  let error = $state('');
  let busy = $state(false);
  let checks = 0;
  /** In a new folder inside this one, this folder itself need not be free. */
  const problem = $derived(error || (!name.trim() && kind?.problem) || '');
  const destination = $derived(destinationOf(folder, name));

  export function show(at = '') {
    if (dialog.open) return;
    if (!busy) {
      name = '';
      use(at);
    }
    dialog.showModal();
    (at ? nameField : folderField).focus();
  }

  /** Says at once when a folder cannot become a repository, before the button is tried. */
  function use(path: string) {
    folder = path;
    kind = undefined;
    error = '';
    const mine = ++checks;
    if (!path.trim()) return;
    setup.folderKind(path.trim()).then((value) => { if (mine === checks) kind = value; }, () => { /* Create says why. */ });
  }

  async function browse() {
    try {
      const picked = await client.chooseFolder();
      if (!picked) return;
      use(picked);
      nameField.focus();
    } catch (failure) {
      error = errorText(failure);
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    if (!folder.trim()) {
      error = t('setup.create.folderMissing');
      folderField.focus();
      return;
    }
    busy = true;
    error = '';
    try {
      const created = await setup.createRepository(folder.trim(), name.trim() || null);
      dialog.close();
      onCreated(created);
    } catch (failure) {
      error = errorText(failure);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="create-heading" oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <form class="step-form" onsubmit={submit}>
    <h2 id="create-heading">{t('setup.create.heading')}</h2>
    <div class="field">
      <label for="create-folder">{t('setup.create.folder')}</label>
      <div class="path-field">
        <input id="create-folder" bind:this={folderField} value={folder} oninput={(event) => { folder = event.currentTarget.value; kind = undefined; error = ''; checks += 1; }}
          onchange={(event) => use(event.currentTarget.value)} spellcheck="false" autocomplete="off" disabled={busy}
          aria-invalid={Boolean(problem)} aria-describedby="create-error" />
        <button class="button bordered" type="button" disabled={busy} onclick={browse}><FolderOpen /> {t('clone.browse')}</button>
      </div>
    </div>
    <div class="field">
      <label for="create-name">{t('setup.create.name')} <small>{t('setup.optional')}</small></label>
      <input id="create-name" bind:this={nameField} bind:value={name} oninput={() => { error = ''; }} spellcheck="false" autocomplete="off" disabled={busy} />
    </div>
    <p id="create-error" class="field-error" role="alert">{problem}</p>
    {#if destination && !problem}
      <div>
        <p class="muted">{t(kind && !kind.empty && !name.trim() ? 'setup.create.keepsFiles' : 'setup.create.inFolder')}</p>
        <p class="plain-path">{destination}</p>
      </div>
    {/if}
    <footer>
      <button class="button" type="button" disabled={busy} onclick={() => dialog.close()}>{t('next.cancel')}</button>
      <button class="button primary" disabled={busy || Boolean(!name.trim() && kind?.problem)}>{t(busy ? 'setup.create.busy' : 'setup.create.submit')}</button>
    </footer>
  </form>
</dialog>
