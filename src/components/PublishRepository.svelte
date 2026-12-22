<script lang="ts">
  // "Publish to GitHub…": creates the repository there and pushes this branch.
  // A push can fail after the repository exists. Then the form only pushes.
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { CheckoutStatus, PublishTarget, RepositoryVisibility, SetupClient } from '../client';
  import { commitFiles } from '../next-step';
  import type { Notify } from '../notices.svelte';
  import { createdWithoutPush, isUsualDefault, repositoryNameProblem } from '../repository-setup';
  import { errorText } from '../write-runner.svelte';
  import type { WriteRunner } from '../write-runner.svelte';
  import '../next-step.css';
  import './dialog-form.css';

  let { setup, writes, notify, onPublished }: {
    setup: Pick<SetupClient, 'publishTarget' | 'publishRepository'>;
    writes: WriteRunner;
    /** Speaks about one checkout, for a push that ends after the form was closed. */
    notify: (checkoutId: string) => Notify;
    onPublished: (checkoutId: string, url: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let nameField = $state<HTMLInputElement>();
  /** What the form was opened for. It stays the same while the form is open. */
  let work = $state.raw<{ id: string; head: string; branch: string; left: number }>();
  let target = $state.raw<PublishTarget>();
  let checking = $state(false);
  /** Why there is no account to publish to, and what to do. */
  let noAccount = $state('');
  let name = $state('');
  let description = $state('');
  let visibility = $state<RepositoryVisibility>('private');
  let tried = $state(false);
  let error = $state('');
  /** The repository exists, only its branch is missing. */
  let created = $state<string>();
  let publishing = $state<string>();
  let request = 0;
  const busy = $derived(work !== undefined && publishing === work.id);
  const nameProblem = $derived(repositoryNameProblem(name.trim()));

  export function show(checkoutId: string, status: CheckoutStatus) {
    const { head, branch } = status;
    if (dialog.open || !head || !branch) return;
    const same = work?.id === checkoutId && (created || busy);
    work = { id: checkoutId, head, branch, left: commitFiles(status) };
    if (!same) {
      name = '';
      description = '';
      visibility = 'private';
      tried = false;
      error = '';
      created = undefined;
      void check();
    }
    dialog.showModal();
  }

  async function check() {
    if (!work) return;
    const mine = ++request;
    checking = true;
    target = undefined;
    noAccount = '';
    try {
      const found = await setup.publishTarget(work.id);
      if (mine !== request) return;
      target = found;
      name ||= found.suggestedName;
      requestAnimationFrame(() => { if (dialog.open) nameField?.select(); });
    } catch (failure) {
      if (mine === request) noAccount = errorText(failure);
    } finally {
      if (mine === request) checking = false;
    }
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!work || !target || publishing) return;
    tried = true;
    if (nameProblem) {
      nameField?.focus();
      return;
    }
    const { id, head, branch } = work;
    error = '';
    publishing = id;
    const result = await writes.run(id, 'push',
      () => setup.publishRepository(id, { head, branch }, name.trim(), visibility, description.trim()), { quiet: true });
    publishing = undefined;
    // The form may be closed by now, or open again for another checkout.
    const here = work?.id === id;
    if (result.ok) {
      if (here) {
        created = undefined;
        dialog.close();
      }
      onPublished(id, result.value.url);
      return;
    }
    const reason = result.busy ? t('next.busy') : result.error;
    if (here) created = createdWithoutPush(reason) ?? created;
    if (here && dialog.open) error = reason;
    else if (!result.stopped || createdWithoutPush(reason)) notify(id)(reason);
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="publish-heading">
  {#if work}
    <form class="step-form" onsubmit={submit}>
      <h2 id="publish-heading">{t('setup.publish.heading')}</h2>
      {#if checking}
        <p class="muted" role="status">{t('setup.publish.checking')}</p>
      {:else if noAccount}
        <p class="warning-text" role="alert">{noAccount}</p>
      {:else if target}
        <p class="muted">{t('setup.publish.account', { account: target.account, host: target.host === 'github.com' ? 'GitHub' : target.host })}</p>
        <div class="field">
          <label for="publish-name">{t('setup.publish.name')}</label>
          <input id="publish-name" bind:this={nameField} bind:value={name} spellcheck="false" autocomplete="off" disabled={busy || Boolean(created)}
            aria-invalid={Boolean((tried || name) && nameProblem)} aria-describedby="publish-name-error" />
          <p id="publish-name-error" class="field-error">{(tried || name) && nameProblem ? t(nameProblem) : ''}</p>
        </div>
        <fieldset disabled={busy || Boolean(created)}>
          <legend class="visually-hidden">{t('setup.publish.visibility')}</legend>
          <label><input type="radio" name="visibility" value="private" bind:group={visibility} /> {t('setup.publish.private')} <small>{t('setup.publish.privateHint')}</small></label>
          <label><input type="radio" name="visibility" value="public" bind:group={visibility} /> {t('setup.publish.public')} <small>{t('setup.publish.publicHint')}</small></label>
        </fieldset>
        <div class="field">
          <label for="publish-description">{t('setup.publish.description')} <small>{t('setup.optional')}</small></label>
          <input id="publish-description" bind:value={description} maxlength="350" autocomplete="off" disabled={busy || Boolean(created)} />
        </div>
        <p>{t('setup.publish.pushes', { branch: work.branch })}
          {#if work.left}{t('setup.publish.left', { count: work.left, n: formatNumber(work.left) })}{/if}</p>
        {#if !isUsualDefault(work.branch)}<p class="warning-text">{t('setup.publish.defaultBranch', { branch: work.branch })}</p>{/if}
      {/if}
      {#if error}<p class="field-error" role="alert">{error}</p>{/if}
      <footer>
        <button class="button" type="button" onclick={() => dialog.close()}>{t(busy ? 'history.close' : 'next.cancel')}</button>
        {#if noAccount}
          <button class="button bordered" type="button" onclick={check}>{t('setup.publish.checkAgain')}</button>
        {:else}
          <button class="button primary" disabled={!target || Boolean(publishing)}>
            {t(busy ? 'setup.publish.busy' : created ? 'setup.publish.pushAgain' : visibility === 'public' ? 'setup.publish.submitPublic' : 'setup.publish.submit')}
          </button>
        {/if}
      </footer>
    </form>
  {/if}
</dialog>

<style>
  .visually-hidden { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); overflow: hidden; white-space: nowrap; }
</style>
