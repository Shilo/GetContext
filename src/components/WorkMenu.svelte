<script lang="ts">
  import { Search } from '@lucide/svelte';
  import WorkList from './WorkList.svelte';
  import { menuKeys, under } from './menu';
  import { shortcutLabel } from '../platform';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, dirty = $bindable(false), incomplete, onRetry, selectedId, checking, writing, onOpen, onSearch }: {
    work: RecentWork;
    dirty?: boolean;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    checking: boolean | 'paused';
    incomplete: number;
    onRetry: () => void;
    onOpen: (id: string) => void;
    onSearch: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let place = $state('');
  // The list as it was when the menu opened. Rows do not move while it is open.
  let opened = $state.raw<RecentWork>();
  // A list that was still empty when the menu opened shows rows as they arrive.
  const shown = $derived(!opened ? undefined : holdOrder(opened, work));

  export function show(anchor: HTMLElement) {
    opened = work;
    place = under(anchor, 460);
    dialog.showModal();
  }

  function choose(action: () => void) {
    dialog.close();
    action();
  }
</script>

<dialog
  bind:this={dialog}
  class="work-pop wide"
  id="work-menu"
  aria-label="Recent work"
  style={place}
  onclose={() => { if (!dialog.open) opened = undefined; }}
  onkeydown={(event) => menuKeys(event, dialog)}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}
>
  {#if shown}
    <div class="pop-content">
      <h2>Recent work</h2>
      <div class="scroll">
        <WorkList work={shown} bind:dirty {checking} {incomplete} {onRetry} {selectedId} {writing} onOpen={(id) => choose(() => onOpen(id))} />
      </div>
      <button class="menu-item" onclick={() => choose(onSearch)}>
        <Search />
        <span>Search all repositories…</span><kbd>{shortcutLabel('Ctrl+P').replace('+', ' ')}</kbd>
      </button>
    </div>
  {/if}
</dialog>
