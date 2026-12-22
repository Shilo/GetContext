<script lang="ts">
  // Choosing a review task is explicit. Opening this menu never sends code.
  import { ChevronDown, Sparkles } from '@lucide/svelte';
  import { flaggedLabel } from '../ai-review';
  import type { Ask } from '../ai-review';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import { openMenu, menuKeys, under } from './menu';
  import { noticed as accepted } from '../next-step-client';
  import type { RouteInfo } from '../next-step-client';

  let { reviewTool, walkTool, toRead, busy, flagged, total, reviewed, walking, noticed, onAsk, onStop, onNext, onNotice }: {
    reviewTool: RouteInfo | undefined;
    walkTool: RouteInfo | undefined;
    /** Files still to read: what Claude is asked about. */
    toRead: number;
    busy: Ask | undefined;
    /** Findings still to decide on, and how many Claude returned. */
    flagged: number;
    total: number;
    /** Whether Claude has reviewed this page yet. */
    reviewed: boolean;
    walking: boolean;
    /** The review route whose notice the user accepted, if any. */
    noticed: string | undefined;
    onAsk: (ask: Ask) => void;
    onStop: () => void;
    onNext: () => void;
    onNotice: (route: string) => Promise<void>;
  } = $props();

  /** "Claude" for Claude Code, the tool's name otherwise. */
  const who = $derived((reviewTool ?? walkTool)?.tool.replace(/ Code$/, '') ?? t('ai.fallbackName'));

  let menu: HTMLDialogElement;
  let notice: HTMLDialogElement;
  let caret: HTMLButtonElement | undefined = $state();
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let pending = $state.raw<{ what: Ask; route: RouteInfo }>();

  /** The first run names the tool and what it reads, once. */
  export function ask(what: Ask) {
    if (menuOpen) menu.close();
    const route = what === 'review' ? reviewTool : walkTool;
    if (!route) return;
    if (accepted(noticed, route.key)) {
      onAsk(what);
      return;
    }
    pending = { what, route };
    notice.showModal();
  }

  function showMenu() {
    if (!caret) return;
    menuPlace = under(caret, 340);
    menuOpen = true;
    openMenu(menu);
  }
</script>

<span class="ai-help">
  {#if busy}
    <span class="status" role="status"><i class="pulse"></i>{t('ai.reading', { count: toRead, n: formatNumber(toRead), who })}</span>
    <button class="button bordered" onclick={onStop}>{t('ai.stop')}</button>
  {:else}
    <span class="ai-split">
      {#if reviewTool && reviewed}
        <button class="button" disabled={!flagged} onclick={onNext}
          title={flagged ? t('ai.nextFlagged', { who }) : t('ai.nothingLeft')}><Sparkles /> {flaggedLabel(flagged, total, who)}</button>
      {/if}
      <button class="button" bind:this={caret} aria-label={reviewed ? t('ai.moreWays', { who }) : t('ai.ask', { who })}
        aria-haspopup="dialog" aria-expanded={menuOpen} onclick={showMenu}>
        {#if !reviewed}<Sparkles /> {t('ai.ask', { who })}{/if}<ChevronDown />
      </button>
    </span>
  {/if}
</span>

<dialog bind:this={menu} class="work-pop step-menu ai-menu" aria-label={t('ai.canHelp', { who })} style={menuPlace}
  onclose={() => { if (!menu.open) menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if reviewTool}
        <button class="menu-item" onclick={() => ask('review')}>
          <Sparkles /><span class="two"><b>{reviewed ? t('ai.reviewAgain') : t('ai.reviewChanges')}</b><span>{t('ai.lookForIssues', { count: toRead, n: formatNumber(toRead) })}</span></span>
        </button>
      {/if}
      {#if walkTool}
        <button class="menu-item" onclick={() => ask('walk')}>
          <Sparkles /><span class="two"><b>{walking ? t('ai.walkAgain') : t('ai.walk')}</b><span>{t('ai.walkHint', { who })}</span></span>
        </button>
      {/if}
      <p class="hint">{t('ai.canRead', { tool: (reviewTool ?? walkTool)?.tool ?? '' })}</p>
    </div>
  {/if}
</dialog>

<dialog bind:this={notice} class="popover step-dialog" aria-labelledby="ai-review-notice-heading">
  <div class="step-form">
    {#if pending}
      {@const route = pending.route}
      <h2 id="ai-review-notice-heading">{t('ai.readsThis', { tool: route.tool })}</h2>
      <p>{route.model
        ? t('ai.noticeModel', { tool: route.tool, recipient: route.recipient, model: route.model, billing: route.billing })
        : t('ai.notice', { tool: route.tool, recipient: route.recipient, billing: route.billing })}</p>
    {/if}
    <p class="muted">{t('ai.noticeSettings')}</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pending = undefined; }}>{t('ai.cancel')}</button>
      <button class="button primary" onclick={() => {
        notice.close();
        const action = pending;
        pending = undefined;
        if (action) {
          void onNotice(action.route.key).then(() => onAsk(action.what));
        }
      }}>{t('ai.continue')}</button>
    </footer>
  </div>
</dialog>
