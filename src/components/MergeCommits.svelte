<script lang="ts">
  // The commits a merge brings, newest first.
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { MergePreview } from '../integrate-client';
  import { ago } from '../recent-work';

  let { preview }: { preview: MergePreview } = $props();
  const left = $derived(preview.commitCount - preview.commits.length);
</script>

{#if preview.commits.length}
  <p>{t('merge.arriving', { count: preview.commitCount, n: formatNumber(preview.commitCount) })}</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex: a long list scrolls, which needs the keyboard too -->
  <ul class="replaced-commits" tabindex="0" aria-label={t('merge.arriving', { count: preview.commitCount, n: formatNumber(preview.commitCount) })}>
    {#each preview.commits as commit (commit.oid)}
      <li><span>{commit.subject || t('history.noSubject')}</span>
        <small>{commit.authorName} · {ago((Date.now() / 1000 - commit.authoredAt) / 60)} · <code>{commit.oid.slice(0, 8)}</code></small></li>
    {/each}
    {#if left > 0}<li class="muted">{t('merge.moreCommits', { n: formatNumber(left) })}</li>{/if}
  </ul>
{/if}
