<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Check, Search } from '../icons';
  import { toRead } from '../review-page';
  import type { Section } from '../review-page';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { PageStatus } from '../review-client';

  let { list, current, base, actions, onChoose }: {
    list: Section[];
    actions: Snippet;
    current: string | undefined;
    base: string | null;
    onChoose: (key: string) => void;
  } = $props();

  const statusLabels: Record<PageStatus, WhisperKey> = {
    added: 'review.outline.status.added', modified: 'review.outline.status.modified', deleted: 'review.outline.status.deleted',
    renamed: 'review.outline.status.renamed', copied: 'review.outline.status.copied', conflict: 'review.outline.status.conflict',
  };

  let query = $state('');
  let unreadOnly = $state(false);
  const files = $derived(list.flatMap(section => section.files));
  const generated = $derived(list.reduce((sum, section) => sum + section.generated.length, 0));
  const reviewed = $derived(files.filter(item => !toRead(item.file)).length);
  const needle = $derived(query.trim().toLowerCase());
  const matches = $derived(list.map(section => ({
    ...section,
    entries: [...section.files, ...section.generated].filter(item => (!unreadOnly || toRead(item.file)) && item.path.toLowerCase().includes(needle)),
  })).filter(section => section.entries.length));
</script>

<div class="outline">
  <div class="summary">
    <div class="total">{t('review.outline.title')}</div>
    <div class="scope" title={base ?? undefined}>{base ? t('review.outline.comparedWith', { base }) : t('review.outline.local')}</div>
    {#if files.length}
      <progress max={files.length} value={reviewed} aria-label={t('review.outline.progress')}></progress>
      <p>{generated
        ? t('review.outline.reviewedGenerated', { reviewed: formatNumber(reviewed), total: formatNumber(files.length), generated: formatNumber(generated) })
        : t('review.outline.reviewed', { reviewed: formatNumber(reviewed), total: formatNumber(files.length) })}</p>
    {:else}
      <p>{t('review.outline.generatedOnly')}</p>
    {/if}
  </div>
  <div class="find-row">
    <label><Search /><input type="search" placeholder={t('review.outline.filter')} aria-label={t('review.outline.find')} bind:value={query}
      onkeydown={(event) => {
        if (event.key !== 'Enter' || event.isComposing || !matches.length) return;
        // Focus moves to the file's fold button. Do not activate it with the same Enter.
        event.preventDefault();
        onChoose(matches[0].entries[0].key);
      }} /></label>
    <button class="only" aria-pressed={unreadOnly} onclick={() => { unreadOnly = !unreadOnly; }}>{#if unreadOnly}<Check />{/if}{t('review.outline.unreadOnly')}</button>
  </div>
  <div class="actions">{@render actions()}</div>
  <div class="entries">
    {#each matches as section (section.key)}
      <h2 title={section.title}>{section.title}</h2>
      {#each section.entries as item (item.key)}
        {@const changed = item.file.state === 'changedSinceSeen' && !item.file.generated}
        <button class={{ changed }} aria-current={item.key === current ? 'true' : undefined} title={item.path}
          onclick={() => onChoose(item.key)}>
          <span class="name"><b>{item.name}</b>{#if item.directory}<small>{item.directory}</small>{/if}</span>
          {#if item.file.generated}<span>{t('review.outline.generated')}</span>
          {:else if !toRead(item.file)}<Check aria-label={t('review.outline.reviewedMark')} />
          {:else if changed}<span>{t('review.changedSinceReview')}</span>
          {:else}<span class="kind" data-kind={item.file.status}>{t(statusLabels[item.file.status])}</span>{/if}
        </button>
      {/each}
    {:else}
      <p role="status">{t('review.outline.noMatch')}</p>
    {/each}
  </div>
  <div class="hint"><kbd>J</kbd> <kbd>K</kbd> {t('review.outline.stepHint')}</div>
</div>

<style>
  .outline { display: flex; flex-direction: column; min-height: 0; max-height: inherit; font: 13px/1.45 var(--ui); color: var(--ink2); }
  .summary { display: grid; grid-template-columns: minmax(max-content, 1fr) minmax(0, 1.4fr); align-items: center; gap: 8px 14px; padding: 14px 18px 8px; }
  .total { font-size: 15px; font-weight: 600; color: var(--ink); }
  .outline :global(svg) { width: 16px; height: 16px; flex: none; }
  .scope, .entries h2, .name b, small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .scope { text-align: right; }
  .summary p { grid-row: 2; grid-column: 1 / -1; }
  .summary progress + p { grid-column: 2; justify-self: end; }
  progress { display: block; min-width: 0; width: 100%; height: 4px; border: none; }
  progress::-webkit-progress-bar { background: var(--rule); border-radius: 2px; }
  progress::-webkit-progress-value { background: var(--focus); border-radius: 2px; }
  .find-row { display: flex; align-items: center; padding: 4px 14px; gap: 8px; }
  .find-row .only { gap: 5px; width: auto; flex: none; border: 1px solid var(--rule); white-space: nowrap; }
  .find-row .only[aria-pressed="true"] { background: var(--selected); color: var(--selected-label); border-color: var(--accent); }
  label { flex: 1; min-width: 0; display: flex; align-items: center; gap: 7px; margin: 0; padding-inline: 8px; border: 1px solid var(--rule); border-radius: 6px; background: var(--editor); }
  input { min-width: 0; flex: 1; height: 32px; background: transparent; border: none; color: var(--ink); }
  /* The box around it shows the focus. */
  input:focus-visible { outline: none; }
  label:focus-within { border-color: var(--focus); box-shadow: 0 0 0 1px var(--focus); }
  input::placeholder { color: var(--ink2); }
  .actions { display: flex; flex-wrap: wrap; gap: 2px; padding-inline: 12px; }
  .actions:empty { display: none; }
  .actions :global(button) { display: flex; align-items: center; gap: 6px; border: none; border-radius: 4px; background: none; color: var(--ink2); padding: 6px; min-height: 30px; }
  .actions :global(.next-unread) { color: var(--accent); font-weight: 600; }
  .actions :global(.revisit) { color: var(--amber-text); }
  .actions :global(button:hover) { background: var(--row-hover); }
  .entries { min-height: 0; overflow-y: auto; padding: 0 8px 12px; scrollbar-width: thin; }
  .entries h2 { margin: 9px 0 0; padding: 8px 10px 4px; font-size: 13px; color: var(--ink); }
  .entries p { padding: 7px 10px; }
  button { width: 100%; display: flex; align-items: center; gap: 12px; padding: 7px 10px; text-align: left; background: transparent; border: none; border-radius: 6px; font-size: 12px; }
  button:hover { background: var(--row-hover); }
  button[aria-current] { background: var(--selected); box-shadow: inset 3px 0 var(--accent); }
  .name { display: flex; align-items: baseline; gap: 8px; min-width: 0; flex: 1; }
  .name b { color: var(--ink); font-size: 13px; font-weight: 500; flex-shrink: 0; max-width: 80%; }
  small { font-size: 12px; }
  .changed, .kind[data-kind="conflict"] { color: var(--amber-text); }
  .kind[data-kind="added"] { color: var(--add-text); }
  .kind[data-kind="deleted"] { color: var(--remove-text); }
  .hint { display: flex; gap: 7px; align-items: flex-start; border-top: 1px solid var(--rule); margin: 0 18px; padding: 10px 0; }
  .hint :global(svg) { margin-top: 2px; }
  @media (max-height: 560px) {
    .hint, .scope, .summary progress { display: none; }
    .summary { padding-block: 10px 4px; display: flex; align-items: baseline; justify-content: space-between; flex-wrap: wrap; }
  }
</style>
