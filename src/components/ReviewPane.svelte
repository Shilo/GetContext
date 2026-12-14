<script lang="ts">
  import { ChevronDown, Files, History } from '@lucide/svelte';
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
  import type { Checkout } from '../client';
  import type { ReviewMenu } from '../review-page';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import '../review-page.css';

  type ReviewTab = 'Review' | 'History' | 'Files';

  let { checkout, available, count, tab, pending, onRefresh, onTab, reviewPage, otherView }: {
    checkout: Checkout;
    available: boolean;
    /** Files to review, shown on the Review tab. */
    count: number | undefined;
    tab: ReviewTab;
    pending: boolean;
    onRefresh: () => void;
    onTab: (value: ReviewTab) => void;
    /** The Review page. It draws the page bar, with these tabs in it. */
    reviewPage: Snippet<[Snippet<[ReviewMenu?]>]>;
    otherView?: Snippet<[Exclude<ReviewTab, 'Review'>, Checkout]>;
  } = $props();

  const tabs: ReviewTab[] = ['Review', 'History', 'Files'];
  /** The tab values are identifiers App also uses; these are what the tabs say. */
  const tabLabels: Record<ReviewTab, WhisperKey> = { Review: 'review.tab', History: 'history.tab', Files: 'files.tab' };

  async function tabKeys(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const index = tabs.indexOf(tab);
    const next = { ArrowLeft: (index + tabs.length - 1) % tabs.length,
      ArrowRight: (index + 1) % tabs.length, Home: 0, End: tabs.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    onTab(tabs[next]);
    // The Review page draws its own bar, so the tab may have moved.
    await tick();
    document.getElementById(`review-tab-${tabs[next]}`)?.focus();
  }
</script>

{#snippet tabBar(menu?: ReviewMenu)}
  <div class="tabs" role="tablist" aria-label={t('review.tabs.label')}>
    {#each tabs as item (item)}
      {@const overview = item === 'Review' ? menu : undefined}
      <button
        id={`review-tab-${item}`}
        class={['tab', { 'file-chip': overview }]}
        title={overview ? t('review.tabs.findTitle', { current: overview.current }) : item === 'Files' ? t('files.tabTitle') : undefined}
        aria-haspopup={overview ? 'dialog' : undefined}
        aria-expanded={overview?.expanded}
        aria-describedby={overview ? 'review-menu-help' : undefined}
        role="tab"
        aria-selected={tab === item}
        aria-controls="review-panel"
        tabindex={item === tab ? 0 : -1}
        onclick={(event) => overview ? overview.show(event.currentTarget) : onTab(item)}
        onkeydown={(event) => {
          if (overview && (event.key === 'ArrowDown' || (event.shiftKey && event.key === 'F10'))) {
            event.preventDefault();
            overview.show(event.currentTarget);
          } else void tabKeys(event);
        }}
      >
        {t(tabLabels[item])}
        {#if overview}
          {#if overview.total}
            <span class="n">{count ? t('review.tabs.unread', { count, n: formatNumber(count) }) : t('review.tabs.reviewed')}</span>
          {/if}
          {#if overview.revised}<span class="revised">{t('review.tabs.changed', { count: overview.revised, n: formatNumber(overview.revised) })}</span>{/if}
          <ChevronDown aria-hidden="true" />
        {:else if item === 'Review' && tab !== item && count && available}
          <span class="n">{t('review.tabs.files', { count, n: formatNumber(count) })}</span>
        {/if}
      </button>
    {/each}
  </div>
  {#if menu}
    <span hidden id="review-menu-help">{t('review.tabs.help')}</span>
  {/if}
{/snippet}

<div class="review-column">
  {#if available && tab === 'Review'}
    {@render reviewPage(tabBar)}
  {:else}
    <div class="page-bar">
      {@render tabBar()}
      {#if available && pending}
        <button class="refresh-button" onclick={onRefresh} aria-keyshortcuts="R">{t('review.refreshChanges')} <kbd>R</kbd></button>
      {/if}
    </div>
    <div class="other-view" id="review-panel" role="tabpanel" aria-labelledby={`review-tab-${tab}`} tabindex="0">
      {#if !available}
        <div class="review-placeholder">
          <h2>{t('review.unavailable.title')}</h2>
          <p class="path">{checkout.path}</p>
          <p>{t('review.unavailable.text')}</p>
        </div>
      {:else if otherView && tab !== 'Review'}
        {@render otherView(tab, checkout)}
      {:else}
        <div class="review-placeholder">
          {#if tab === 'History'}<History />{:else}<Files />{/if}
          <h2>{tab === 'History' ? t('history.unavailable') : t('files.unavailable')}</h2>
        </div>
      {/if}
    </div>
  {/if}
</div>
