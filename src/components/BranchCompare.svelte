<script lang="ts">
  import { ArrowLeft, GitCompare } from '@lucide/svelte';
  import { t } from 'whisper-i18n/svelte';
  import { textOf } from '../review-client';
  import type { RangeFiles, ReviewChange, ReviewClient } from '../review-client';
  import DiffViewer from './DiffViewer.svelte';
  import { errorMessage, pathKey } from './review-pane';
  import './review-pane.css';

  let { checkoutId, head, client, theme, colorblind, onBack }: {
    checkoutId: string;
    head: string;
    client: ReviewClient;
    theme: 'light' | 'dark' | 'system';
    colorblind: boolean;
    onBack: () => void;
  } = $props();

  const references = $derived(client.refs(checkoutId));
  let comparison = $state.raw<Promise<RangeFiles>>();
  let selection = $state.raw<{ range: RangeFiles; file: ReviewChange }>();

  function compare(refs: { name: number[] }[], index: string) {
    const ref = refs[Number(index)];
    selection = undefined;
    comparison = index === '' || !ref ? undefined : client.rangeFiles(checkoutId, head, ref.name);
  }
</script>

<section class="compare" aria-labelledby="compare-heading">
  <header>
    <button class="button" onclick={onBack}><ArrowLeft /> {t('compare.back')}</button>
    <h1 id="compare-heading">{t('compare.title')}</h1>
    {#await references}
      <span class="muted" role="status">{t('compare.finding')}</span>
    {:then { refs }}
      {@const branches = refs.filter(({ name }) => /^refs\/(?:heads|remotes)\//.test(textOf(name)))}
      <select aria-label={t('compare.base')} onchange={(event) => compare(branches, event.currentTarget.value)}>
        <option value="">{t('compare.chooseBase')}</option>
        {#each branches as branch, index (pathKey(branch.name))}
          <option value={index}>{textOf(branch.name).replace(/^refs\/(?:heads|remotes)\//, '')}</option>
        {/each}
      </select>
    {:catch error}
      <p role="status">{errorMessage(error, t('compare.branchesFailed'))}</p>
    {/await}
  </header>
  {#if comparison}
    {#await comparison}
      <div class="review-placeholder"><p role="status">{t('compare.comparing')}</p></div>
    {:then result}
      {@const file = selection?.range === result ? selection.file : result.files[0]}
      <div class="comparison-body">
        <nav aria-label={t('compare.changedFiles')}>
          {#each result.files as candidate (pathKey(candidate.path))}
            <button class="file-row" aria-current={file === candidate ? 'true' : undefined}
              title={textOf(candidate.path)} onclick={() => { selection = { range: result, file: candidate }; }}>
              <span class="path">{textOf(candidate.path)}</span>
            </button>
          {:else}
            <p class="muted">{t('compare.noDifferences')}</p>
          {/each}
        </nav>
        <div class="comparison-patch">
          {#if file}
            {#await client.patch(checkoutId, { kind: 'range', range: result.range }, file.path, file.old_path ?? undefined)}
              <div class="review-placeholder"><p role="status">{t('compare.readingDiff')}</p></div>
            {:then patch}
              <DiffViewer patch={textOf(patch.bytes)} path={textOf(file.path)} {theme} {colorblind}
                state={patch.metadata.too_large ? 'large' : patch.metadata.binary ? 'binary' : 'text'} />
            {:catch error}
              <div class="review-placeholder"><p>{errorMessage(error, t('compare.diffFailed'))}</p></div>
            {/await}
          {/if}
        </div>
      </div>
    {:catch error}
      <div class="review-placeholder"><p>{errorMessage(error, t('compare.compareFailed'))}</p></div>
    {/await}
  {:else}
    <div class="review-placeholder"><GitCompare /><h2>{t('compare.choose')}</h2></div>
  {/if}
</section>

<style>
  .compare { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  header { min-height: 52px; padding: 6px 11px; display: flex; align-items: center; gap: 12px; border-bottom: 1px solid var(--line); background: var(--surface); }
  h1 { font-size: 16px; }
  select { margin-left: auto; background: var(--editor); border: 1px solid var(--line); border-radius: 4px; padding: 5px; }
  .comparison-body { display: grid; grid-template-columns: minmax(180px, 28%) minmax(0, 1fr); min-height: 0; flex: 1; }
  nav { overflow: auto; padding: 6px; background: var(--surface); border-right: 1px solid var(--line); }
  nav p { padding: 10px; }
  .comparison-patch { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
</style>
