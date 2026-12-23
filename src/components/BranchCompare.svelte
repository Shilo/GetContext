<script lang="ts">
  import { ArrowLeft, GitCompare } from '../icons';
  import { onMount } from 'svelte';
  import { t } from 'whisper-i18n/svelte';
  import { textOf, wholeVersions } from '../review-client';
  import type { BinaryResponse, PatchMetadata, RangeFiles, ReviewChange, ReviewClient, ReviewRef } from '../review-client';
  import type { WholeVersions } from '../diff/patch';
  import DiffViewer from './DiffViewer.svelte';
  import { errorMessage, pathKey } from './review-pane';
  import './review-pane.css';

  let { checkoutId, head, base, client, theme, colorblind, onBack }: {
    checkoutId: string;
    head: string;
    /** The branch this work started from, compared with first. */
    base: string | null;
    client: ReviewClient;
    theme: 'light' | 'dark' | 'system';
    colorblind: boolean;
    onBack: () => void;
  } = $props();

  let branches = $state.raw<ReviewRef[]>();
  let failed = $state('');
  let choice = $state.raw<ReviewRef>();
  const comparison = $derived(choice ? client.rangeFiles(checkoutId, head, choice.name) : undefined);
  let selection = $state.raw<{ range: RangeFiles; file: ReviewChange }>();
  const label = (branch: ReviewRef) => textOf(branch.name).replace(/^refs\/(?:heads|remotes)\//, '');

  let restFailed = $state.raw<BinaryResponse<PatchMetadata>>();
  const contextOf = (patch: BinaryResponse<PatchMetadata>): WholeVersions | undefined => {
    const identity = patch.metadata.review_identity;
    return client.blob && identity?.before && identity.after ? {
      read: () => wholeVersions(client, checkoutId, identity, true),
      failed: () => { restFailed = patch; },
    } : undefined;
  };

  onMount(async () => {
    try {
      const { refs } = await client.refs(checkoutId);
      branches = refs.filter(({ name }) => /^refs\/(?:heads|remotes)\//.test(textOf(name)));
      choice = base ? branches.find((branch) => label(branch) === base) ?? branches.find((branch) => label(branch).endsWith(`/${base}`)) : undefined;
    } catch (error) {
      failed = errorMessage(error, t('compare.branchesFailed'));
    }
  });
</script>

<section class="compare" aria-labelledby="compare-heading">
  <header>
    <button class="button" onclick={onBack}><ArrowLeft /> {t('compare.back')}</button>
    <h1 id="compare-heading">{t('compare.title')}</h1>
    {#if branches}
      {@const list = branches}
      <select aria-label={t('compare.base')} value={choice ? String(list.indexOf(choice)) : ''}
        onchange={(event) => { choice = list[Number(event.currentTarget.value || -1)]; }}>
        <option value="">{t('compare.chooseBase')}</option>
        {#each list as branch, index (pathKey(branch.name))}
          <option value={String(index)}>{label(branch)}</option>
        {/each}
      </select>
    {:else if failed}
      <p role="alert">{failed}</p>
    {:else}
      <span class="muted" role="status">{t('compare.finding')}</span>
    {/if}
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
              {#if restFailed === patch}<p class="muted" role="status">{t('diff.restFailed')}</p>{/if}
              <DiffViewer patch={textOf(patch.bytes)} path={textOf(file.path)} {theme} {colorblind} context={contextOf(patch)}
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
  header { min-height: var(--page-bar); padding: 4px 11px; display: flex; align-items: center; gap: 12px; border-bottom: 1px solid var(--line); background: var(--surface); }
  h1 { font-size: 16px; }
  select { max-width: min(420px, 50vw); background: var(--editor); border: 1px solid var(--field); border-radius: 4px; padding: 5px; }
  .comparison-body { display: grid; grid-template-columns: minmax(180px, 28%) minmax(0, 1fr); min-height: 0; flex: 1; }
  nav { overflow: auto; padding: 6px; background: var(--surface); border-right: 1px solid var(--line); }
  nav p { padding: 10px; }
  .comparison-patch { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
</style>
