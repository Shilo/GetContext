<script lang="ts">
  // Both sides have commits: merge the remote in, or replace it. Replacing
  // lists what the remote loses, and needs its own confirmation.
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { CheckoutStatus } from '../client';
  import { ago } from '../recent-work';
  import type { Replacement } from '../sync.svelte';
  import { errorText } from '../write-runner.svelte';

  let { status, replacement, onReplace, onMerge }: {
    status: CheckoutStatus | undefined;
    /** Reads what a force push would drop from the remote. */
    replacement: () => Promise<Replacement>;
    /** Force pushes. Resolves to why it failed. */
    onReplace: (reviewed: Replacement) => Promise<string | undefined>;
    /** Merges the remote's commits into this branch. Without it, the choice is not offered. */
    onMerge?: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let reason = $state('');
  let reviewed = $state.raw<Replacement>();
  let reading = $state(false);
  let confirmed = $state(false);
  let error = $state('');
  let request = 0;

  /** `why` is the refusal that led here, if one did. */
  export function show(why = '') {
    if (dialog.open) return;
    reset();
    reason = why;
    dialog.showModal();
  }

  function reset() {
    request += 1;
    reviewed = undefined;
    reading = false;
    confirmed = false;
    error = '';
  }

  async function review() {
    const mine = ++request;
    reading = true;
    error = '';
    try {
      const next = await replacement();
      if (mine === request) reviewed = next;
    } catch (failure) {
      if (mine === request) error = errorText(failure);
    } finally {
      if (mine === request) reading = false;
    }
  }

  async function replace() {
    const target = reviewed;
    if (!target || !confirmed) return;
    // The header shows the progress. A failure comes back here, with the list read again.
    dialog.close();
    const failure = await onReplace(target);
    if (!failure) return;
    show(failure);
  }
</script>

<dialog bind:this={dialog} class="popover step-dialog" aria-labelledby="diverged-heading" onclose={() => { if (!dialog.open) reset(); }}>
  <div class="step-form">
    <h2 id="diverged-heading">{t('diverged.heading')}</h2>
    {#if reason}<p class="warning-text" role="alert">{reason}</p>{/if}
    {#if status?.behind}
      <p>{t('diverged.counts', { ahead: formatNumber(status.ahead), behind: formatNumber(status.behind), upstream: status.upstream ?? '' })}</p>
    {/if}
    {#if !reviewed}
      <p class="muted">{onMerge ? t('diverged.help') : t('diverged.helpNoMerge')}</p>
      {#if error}<p class="warning-text" role="alert">{error}</p>{/if}
      <footer>
        <button class="button" onclick={() => dialog.close()}>{t('next.cancel')}</button>
        <button class="button bordered" disabled={reading} onclick={review}>{reading ? t('diverged.reading') : t('diverged.replace')}</button>
        {#if onMerge}<button class="button primary" onclick={() => { dialog.close(); onMerge(); }}>{t('diverged.merge')}</button>{/if}
      </footer>
    {:else}
      <p>{t('diverged.lost', { count: reviewed.commits.length, n: formatNumber(reviewed.commits.length), upstream: reviewed.upstream })}</p>
      <ul class="replaced-commits">
        {#each reviewed.commits as commit (commit.oid)}
          <li><span>{commit.subject || t('history.noSubject')}</span>
            <small>{commit.authorName} · {ago((Date.now() / 1000 - commit.authoredAt) / 60)} · <code>{commit.oid.slice(0, 8)}</code></small></li>
        {/each}
        {#if reviewed.more}<li class="muted">{t('diverged.more')}</li>{/if}
      </ul>
      <label class="confirm-line"><input type="checkbox" bind:checked={confirmed} /> {t('diverged.confirm')}</label>
      <footer>
        <button class="button" onclick={() => dialog.close()}>{t('next.cancel')}</button>
        <button class="button primary" disabled={!confirmed} onclick={replace}>{t('diverged.replaceNow')}</button>
      </footer>
    {/if}
  </div>
</dialog>
