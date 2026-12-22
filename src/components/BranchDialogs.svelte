<script lang="ts">
  // Whatever a branch action has to ask first, in one dialog.
  import { tick } from 'svelte';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { nameFrom } from '../branches';
  import type { Branches } from '../branches.svelte';
  import { errorText } from '../write-runner.svelte';

  let { branches, changed, writing }: {
    branches: Branches;
    /** Changed files in the checkout on screen, which come along to a new branch. */
    changed: number;
    writing: boolean;
  } = $props();

  let dialog: HTMLDialogElement;
  let field: HTMLInputElement | undefined = $state();
  let name = $state('');
  /** Why the name cannot be used: the last refusal, or a check of what was typed since. */
  let problem = $state('');
  let checking: ReturnType<typeof setTimeout> | undefined;
  const question = $derived(branches.question);
  const final = $derived(nameFrom(name));

  $effect(() => {
    clearTimeout(checking);
    if (!question) {
      dialog.close();
      return;
    }
    problem = question.kind === 'create' || question.kind === 'rename' ? question.error : '';
    if (dialog.open) return;
    name = question.kind === 'create' ? question.name : question.kind === 'rename' ? question.branch.name : '';
    dialog.showModal();
    // The field gets its name first, so typing replaces it.
    void tick().then(() => field?.select());
  });

  function typed() {
    problem = '';
    clearTimeout(checking);
    const asked = question;
    const value = final;
    if (!asked || !value) return;
    // The branch may keep its name, or change only its capital letters.
    if (asked.kind === 'rename' && asked.branch.name.toLowerCase() === value.toLowerCase()) return;
    checking = setTimeout(() => void branches.checkName(asked.checkoutId, value).catch((error: unknown) => ({ problem: errorText(error) })).then((result) => {
      if (question === asked && final === value) problem = result.problem ?? '';
    }), 300);
  }

  const close = () => { branches.question = undefined; };
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="branch-dialog-heading" onclose={() => { if (!dialog.open) close(); }}>
  {#if question?.kind === 'create' || question?.kind === 'rename'}
    <form class="step-form" onsubmit={(event) => { event.preventDefault(); clearTimeout(checking); if (final) void branches.submit(name); }}>
      <h2 id="branch-dialog-heading">{question.kind === 'create' ? t('branch.createHeading') : t('branch.renameHeading', { branch: question.branch.name })}</h2>
      {#if question.kind === 'create'}
        <p class="muted">{!question.start ? t('branch.startsHere') : 'name' in question.start ? t('branch.startsAt', { branch: question.start.name })
          : t('branch.startsAtCommit', { subject: question.start.subject })}
          {changed ? t('branch.willCome', { count: changed, n: formatNumber(changed) }) : ''}</p>
      {:else if question.branch.upstream}
        <p class="muted">{t('branch.renameRemote', { upstream: question.branch.upstream })}</p>
      {/if}
      <label>{t('branch.name')} <input bind:this={field} bind:value={name} oninput={typed} required spellcheck="false" autocomplete="off"
        aria-invalid={Boolean(problem)} aria-describedby="branch-name-note" /></label>
      <p id="branch-name-note" class={problem ? 'warning-text' : 'muted'} role={problem ? 'alert' : undefined}>
        {problem || (final && final !== name.trim() ? t('branch.savedAs', { branch: final }) : '')}</p>
      <footer>
        <button class="button" type="button" onclick={close}>{t('next.cancel')}</button>
        <button class="button primary" type="submit" disabled={!final || Boolean(problem) || writing} title={final ? undefined : t('branch.nameFirst')}>
          {question.kind === 'create' ? t('branch.createButton') : t('branch.renameButton')}</button>
      </footer>
    </form>
  {:else if question?.kind === 'unmerged'}
    <div class="step-form">
      <h2 id="branch-dialog-heading">{t('branch.deleteHeading', { branch: question.branch.name })}</h2>
      <p>{t('branch.unmerged', { count: question.commits.length, n: formatNumber(question.commits.length) })}</p>
      <ul class="replaced-commits">
        {#each question.commits as commit (commit.oid)}
          <li><span>{commit.subject || t('history.noSubject')}</span><small><code>{commit.oid.slice(0, 8)}</code></small></li>
        {/each}
        {#if question.more}<li class="muted">{t('diverged.more')}</li>{/if}
      </ul>
      <p class="muted">{t('branch.deleteUndo')}</p>
      <footer>
        <button class="button" onclick={close}>{t('next.cancel')}</button>
        <button class="button primary" disabled={writing} onclick={() => { if (question.kind === 'unmerged') void branches.remove(question.checkoutId, question.branch, true); }}>{t('branch.deleteButton')}</button>
      </footer>
    </div>
  {:else if question?.kind === 'blocked'}
    <div class="step-form">
      <h2 id="branch-dialog-heading">{t('branch.blockedHeading')}</h2>
      <p>{t('branch.blocked', { count: question.files.length, n: formatNumber(question.files.length), branch: question.name })}</p>
      <ul class="replaced-commits">
        {#each question.files as file (file)}<li class="path">{file}</li>{/each}
      </ul>
      <p class="muted">{t('branch.asideHelp', { count: question.count, n: formatNumber(question.count) })}
        {question.from ? t('branch.asideHelpOn', { branch: question.from }) : ''}</p>
      <footer>
        <button class="button" onclick={close}>{t('next.cancel')}</button>
        <button class="button primary" disabled={writing} onclick={() => void branches.setAsideAndSwitch()}>{t('branch.asideAndSwitch')}</button>
      </footer>
    </div>
  {/if}
</dialog>

<style>
  .path { white-space: normal; color: var(--ink); }
  #branch-name-note:empty { display: none; }
</style>
