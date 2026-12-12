<script lang="ts">
  // Choosing a review task is explicit. Opening this menu never sends code.
  import { ChevronDown, Sparkles } from '@lucide/svelte';
  import { flaggedLabel } from '../ai-review';
  import type { Ask } from '../ai-review';
  import { plural } from '../review-page';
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
  const who = $derived((reviewTool ?? walkTool)?.tool.replace(/ Code$/, '') ?? 'AI');

  let menu: HTMLDialogElement;
  let notice: HTMLDialogElement;
  let caret: HTMLButtonElement | undefined = $state();
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let pending = $state.raw<{ what: Ask; route: RouteInfo }>();

  /** The first run names the tool and what it reads, once. */
  function ask(what: Ask) {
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
    <span class="status" role="status"><i class="pulse"></i>{who} is reading {plural(toRead, 'file')}…</span>
    <button class="button bordered" onclick={onStop}>Stop</button>
  {:else}
    <span class="ai-split">
      {#if reviewTool && reviewed}
        <button class="button" disabled={!flagged} onclick={onNext}
          title={flagged ? `Go to the next line ${who} flagged` : 'Nothing left to decide on'}><Sparkles /> {flaggedLabel(flagged, total, who)}</button>
      {/if}
      <button class="button" bind:this={caret} aria-label={reviewed ? `More ways ${who} can help` : `Ask ${who}`}
        aria-haspopup="dialog" aria-expanded={menuOpen} onclick={showMenu}>
        {#if !reviewed}<Sparkles /> Ask {who}{/if}<ChevronDown />
      </button>
    </span>
  {/if}
</span>

<dialog bind:this={menu} class="work-pop step-menu ai-menu" aria-label={`${who} can help`} style={menuPlace}
  onclose={() => { if (!menu.open) menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if reviewTool}
        <button class="menu-item" onclick={() => ask('review')}>
          <Sparkles /><span class="two"><b>{reviewed ? 'Review again' : 'Review changes'}</b><span>Look for issues in {plural(toRead, 'unread file')}</span></span>
        </button>
      {/if}
      {#if walkTool}
        <button class="menu-item" onclick={() => ask('walk')}>
          <Sparkles /><span class="two"><b>{walking ? 'Walk me through it again' : 'Walk me through it'}</b><span>{who} puts the files in a reading order and says what each one does</span></span>
        </button>
      {/if}
      <p class="hint">{(reviewTool ?? walkTool)?.tool} can read this checkout during review and reading order.</p>
    </div>
  {/if}
</dialog>

<dialog bind:this={notice} class="popover step-dialog" aria-labelledby="ai-review-notice-heading">
  <div class="step-form">
    <h2 id="ai-review-notice-heading">{pending?.route.tool} reads this</h2>
    <p>The app gives {pending?.route.tool} a list of unread files and the patches that fit. It can read other files in this checkout, read-only, and sends what it reads to {pending?.route.recipient}{pending?.route.model ? ` (${pending.route.model})` : ''}. It’s paid by {pending?.route.billing}.</p>
    <p class="muted">Choose another reviewer, or turn this off, in Settings › AI.</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pending = undefined; }}>Cancel</button>
      <button class="button primary" onclick={() => {
        notice.close();
        const action = pending;
        pending = undefined;
        if (action) {
          void onNotice(action.route.key).then(() => onAsk(action.what));
        }
      }}>Continue</button>
    </footer>
  </div>
</dialog>
