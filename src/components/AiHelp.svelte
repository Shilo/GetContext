<script lang="ts">
  // The page bar's AI help (layout A): "Ask Claude to review", then "Claude
  // flagged N", with "Walk me through it" in the menu beside it. Each runs
  // the user's Claude Code read-only, on a click, after a one-time notice.
  import { ChevronDown, Sparkles } from '@lucide/svelte';
  import { flaggedLabel } from '../ai-review';
  import type { Ask } from '../ai-review';
  import { plural } from '../review-page';
  import { menuKeys, under } from './menu';

  let { reviewTool, walkTool, toRead, busy, flagged, total, reviewed, walking, noticed, onAsk, onStop, onNext, onNotice }: {
    reviewTool: string | undefined;
    walkTool: string | undefined;
    /** Files still to read: what Claude is asked about. */
    toRead: number;
    busy: Ask | undefined;
    /** Findings still to decide on, and how many Claude returned. */
    flagged: number;
    total: number;
    /** Whether Claude has reviewed this page yet. */
    reviewed: boolean;
    walking: boolean;
    /** The tool the user was told reads the folder, if any. */
    noticed: string | undefined;
    onAsk: (ask: Ask) => void;
    onStop: () => void;
    onNext: () => void;
    onNotice: (tool: string) => void;
  } = $props();

  let menu: HTMLDialogElement;
  let notice: HTMLDialogElement;
  let caret: HTMLButtonElement | undefined = $state();
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let pending = $state.raw<{ what: Ask; tool: string }>();

  /** The first run names the tool and what it reads, once. */
  function ask(what: Ask) {
    if (menuOpen) menu.close();
    const tool = what === 'review' ? reviewTool : walkTool;
    if (!tool) return;
    if (noticed === tool) {
      onAsk(what);
      return;
    }
    pending = { what, tool };
    notice.showModal();
  }

  function showMenu() {
    if (!caret) return;
    menuPlace = under(caret, 340);
    menuOpen = true;
    menu.showModal();
    menu.querySelector<HTMLButtonElement>('button')?.focus();
  }
</script>

<span class="ai-help">
  {#if busy}
    <span class="status" role="status"><i class="pulse"></i>Claude is reading {plural(toRead, 'file')}…</span>
    <button class="button bordered" onclick={onStop}>Stop</button>
  {:else}
    <span class="ai-split">
      {#if reviewTool && reviewed}
        <button class="button" disabled={!flagged} onclick={onNext}
          title={flagged ? 'Go to the next line Claude flagged' : 'Nothing left to decide on'}><Sparkles /> {flaggedLabel(flagged, total)}</button>
      {:else if reviewTool}
        <button class="button" onclick={() => ask('review')}
          title={`Runs ${reviewTool} on this computer over the ${plural(toRead, 'file')} you have not read, and marks the lines worth a look`}><Sparkles /> Ask Claude to review</button>
      {:else if walkTool}
        <button class="button" onclick={() => ask('walk')}><Sparkles /> Walk me through it</button>
      {/if}
      {#if reviewTool && (walkTool || reviewed)}
        <button class="button" bind:this={caret} aria-label="More ways Claude can help" aria-haspopup="menu" onclick={showMenu}><ChevronDown /></button>
      {/if}
    </span>
  {/if}
</span>

<dialog bind:this={menu} class="work-pop step-menu ai-menu" aria-label="Claude can help" style={menuPlace}
  onclose={() => { menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if reviewTool && reviewed}
        <button class="menu-item" onclick={() => ask('review')}>
          <Sparkles /><span class="two"><b>Review again</b><span>Read the changes as they are now</span></span>
        </button>
      {/if}
      {#if walkTool}
        <button class="menu-item" onclick={() => ask('walk')}>
          <Sparkles /><span class="two"><b>{walking ? 'Walk me through it again' : 'Walk me through it'}</b><span>Claude puts the files in a reading order and says what each one does</span></span>
        </button>
      {/if}
      <p class="hint">Claude Code can read this checkout during review and reading order.</p>
    </div>
  {/if}
</dialog>

<dialog bind:this={notice} class="popover step-dialog" aria-labelledby="ai-review-notice-heading">
  <div class="step-form">
    <h2 id="ai-review-notice-heading">{pending?.tool} reads this</h2>
    <p>The app gives {pending?.tool} a list of unread files and the patches that fit. Claude Code can read other files in the checkout and may send that context to its service through your Claude subscription.</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pending = undefined; }}>Cancel</button>
      <button class="button primary" onclick={() => {
        notice.close();
        const action = pending;
        pending = undefined;
        if (action) {
          onNotice(action.tool);
          onAsk(action.what);
        }
      }}>Continue</button>
    </footer>
  </div>
</dialog>
