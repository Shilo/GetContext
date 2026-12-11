<script lang="ts">
  import { Search } from '@lucide/svelte';
  import WorkList from './WorkList.svelte';
  import { menuKeys, under } from './menu';
  import { RECENT_WORK_DAYS, holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, selectedId, checking, writing, onOpen, onSearch }: {
    work: RecentWork;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    checking: boolean;
    onOpen: (id: string) => void;
    onSearch: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let place = $state('');
  // The list as it was when the menu opened. Rows do not move while it is open.
  let opened = $state.raw<RecentWork>();
  // A list that was still empty when the menu opened shows rows as they arrive.
  const shown = $derived(!opened ? undefined : opened.groups.length ? holdOrder(opened, work) : work);
  const quiet = $derived(work.quiet.length);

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
  onclose={() => { opened = undefined; }}
  onkeydown={(event) => menuKeys(event, dialog)}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}
>
  {#if shown}
    <div class="pop-content">
      <h2>Recent work</h2>
      <div class="scroll">
        {#if shown.groups.length}
          <WorkList work={shown} {selectedId} {writing} onOpen={(id) => choose(() => onOpen(id))} />
        {:else}
          <p class="hint" role="status">
            {checking ? 'Checking your folders…' : `Nothing to review from the last ${RECENT_WORK_DAYS} days.`}
          </p>
        {/if}
      </div>
      <button class="menu-item" onclick={() => choose(onSearch)}>
        <Search />
        <span>{quiet ? `Search ${quiet} other ${quiet === 1 ? 'repository' : 'repositories'}…` : 'Search all repositories…'}</span>
      </button>
    </div>
  {/if}
</dialog>
