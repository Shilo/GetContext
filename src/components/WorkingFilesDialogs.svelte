<script lang="ts">
  // Choosing what to discard, naming what is set aside, and the list of it.
  import { SvelteSet } from 'svelte/reactivity';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { FileChange } from '../client';
  import type { Stash } from '../worktree-client';
  import { ago } from '../recent-work';
  import type { WorkingFiles } from '../working-files.svelte';
  import { errorText } from '../write-runner.svelte';

  let { files, branch, writing }: {
    files: WorkingFiles;
    /** The branch on screen, to tell where another entry is from. */
    branch: string | null;
    writing: boolean;
  } = $props();

  let dialog: HTMLDialogElement;
  let name = $state('');
  const chosen = new SvelteSet<string>();
  let reading = $state.raw<Promise<void>>();
  const question = $derived(files.question);
  const wait = $derived(writing ? t('app.writeBusy') : undefined);

  $effect(() => {
    if (!question) {
      dialog.close();
      return;
    }
    if (dialog.open) return;
    name = question.kind === 'setAside' ? question.name : '';
    chosen.clear();
    reading = question.kind === 'list' ? files.read(question.checkoutId) : undefined;
    dialog.showModal();
  });

  const close = () => { files.question = undefined; };

  function chooseAll(list: readonly FileChange[]) {
    if (chosen.size === list.length) chosen.clear();
    else for (const { path } of list) chosen.add(path);
  }

  const kindOf = (file: FileChange) => file.kind === 'untracked' || file.index === 'A' ? t('review.outline.status.added')
    : file.index === 'D' || file.worktree === 'D' ? t('review.outline.status.deleted')
      : file.kind === 'rename' ? t('review.outline.status.renamed') : '';

  const about = (stash: Stash) => [
    stash.branch ?? t('app.noBranch'),
    t('review.section.files', { count: stash.files, n: formatNumber(stash.files) }),
    ago((Date.now() / 1000 - stash.createdAt) / 60),
    stash.app ? '' : t('aside.otherTool'),
  ].filter(Boolean).join(' · ');
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="files-dialog-heading" onclose={() => { if (!dialog.open) close(); }}>
  {#if question?.kind === 'discard'}
    {@const list = question.files}
    <form class="step-form" onsubmit={(event) => { event.preventDefault(); void files.discard(question.checkoutId, list.filter(({ path }) => chosen.has(path))); }}>
      <h2 id="files-dialog-heading">{t('working.discardHeading')}</h2>
      <p class="muted">{t('working.discardHelp')}</p>
      {#if list.length}
        <fieldset class="choices">
          <legend class="visually-hidden">{t('working.chooseFiles')}</legend>
          {#if list.length > 1}
            <label class="choice all"><input type="checkbox" checked={chosen.size === list.length} indeterminate={chosen.size > 0 && chosen.size < list.length}
              onchange={() => chooseAll(list)} /> {t('working.allFiles', { count: list.length, n: formatNumber(list.length) })}</label>
          {/if}
          {#each list as file (file.path)}
            <label class="choice"><input type="checkbox" checked={chosen.has(file.path)}
              onchange={() => { if (!chosen.delete(file.path)) chosen.add(file.path); }} />
              <span class="path">{file.path}</span><small>{kindOf(file)}</small></label>
          {/each}
        </fieldset>
      {:else}
        <p>{t('working.nothingToDiscard')}</p>
      {/if}
      <footer>
        <button class="button" type="button" onclick={close}>{t('next.cancel')}</button>
        <button class="button primary" type="submit" disabled={!chosen.size || writing} title={wait ?? (chosen.size ? undefined : t('working.chooseFirst'))}>
          {chosen.size ? t('working.discardFiles', { count: chosen.size, n: formatNumber(chosen.size) }) : t('working.discardChanges')}</button>
      </footer>
    </form>
  {:else if question?.kind === 'setAside'}
    <form class="step-form" onsubmit={(event) => { event.preventDefault(); void files.setAside(name); }}>
      <h2 id="files-dialog-heading">{t('aside.heading')}</h2>
      <p class="muted">{t('aside.help', { count: question.count, n: formatNumber(question.count) })}</p>
      <label>{t('aside.name')} <input bind:value={name} maxlength="200" autocomplete="off" placeholder={t('aside.namePlaceholder')} /></label>
      <footer>
        <button class="button" type="button" onclick={close}>{t('next.cancel')}</button>
        <button class="button primary" type="submit" disabled={writing} title={wait}>{t('aside.button')}</button>
      </footer>
    </form>
  {:else if question?.kind === 'list'}
    {@const entries = files.stashes(question.checkoutId)}
    <div class="step-form">
      <h2 id="files-dialog-heading">{t('aside.listHeading')}</h2>
      <p class="muted">{t('aside.listHelp')}</p>
      {#await reading}
        {#if !entries}<p role="status">{t('aside.reading')}</p>{/if}
      {:catch error}
        <p class="warning-text" role="alert">{errorText(error)}</p>
      {/await}
      {#if entries?.length}
        <ul class="replaced-commits entries">
          {#each entries as stash (stash.oid)}
            <li>
              <span class="entry"><span>{stash.message || t('aside.unnamed')}</span>
                <small class={{ here: stash.branch === branch }}>{about(stash)}</small></span>
              <button class="button bordered" disabled={writing} title={wait} onclick={() => void files.restore(question.checkoutId, stash)}>{t('aside.restore')}</button>
              <button class="button" disabled={writing} title={wait} onclick={() => void files.drop(question.checkoutId, stash)}>{t('aside.delete')}</button>
            </li>
          {/each}
        </ul>
      {:else if entries}<p>{t('aside.none')}</p>{/if}
      <footer><button class="button" onclick={close}>{t('aside.close')}</button></footer>
    </div>
  {/if}
</dialog>

<style>
  .choices { display: block; margin: 0; padding: 4px; max-height: 44vh; overflow: auto; border: 1px solid var(--rule); border-radius: 8px; }
  .choice { display: flex; align-items: center; gap: 10px; min-height: 32px; padding: 4px 8px; border-radius: 6px; cursor: pointer; }
  .choice:hover { background: var(--row-hover); }
  .choice input { flex: none; width: 16px; height: 16px; }
  .choice .path { flex: 1; white-space: normal; overflow-wrap: anywhere; color: var(--ink); }
  .choice small { flex: none; color: var(--ink2); }
  .all { border-bottom: 1px solid var(--rule); border-radius: 6px 6px 0 0; }
  .entries li { display: flex; align-items: center; gap: 8px; }
  .entry { flex: 1; min-width: 0; display: grid; }
</style>
