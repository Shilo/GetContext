<script lang="ts">
  import { Search } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import WorkList from './WorkList.svelte';
  import { menuKeys, under } from './menu';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, dirty = $bindable(false), incomplete, onRetry, selectedId, checking, writing, marking, onMark, onOpen, onSearch }: {
    work: RecentWork;
    dirty?: boolean;
    writing?: ReadonlySet<string>;
    marking?: ReadonlySet<string>;
    onMark?: (ids: string[]) => Promise<void>;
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
  aria-label={t('work.title')}
  style={place}
  onclose={() => { if (!dialog.open) opened = undefined; }}
  onkeydown={(event) => menuKeys(event, dialog)}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}
>
  {#if shown}
    <div class="pop-content">
      <h2>{t('work.title')}</h2>
      <div class="scroll">
        <WorkList work={shown} bind:dirty {checking} {incomplete} {onRetry} {selectedId} {writing} {marking} {onMark} onOpen={(id) => choose(() => onOpen(id))} />
      </div>
      <button class="menu-item" onclick={() => choose(onSearch)}>
        <Search />
        <span>{t('work.searchAll')}</span><kbd>Ctrl P</kbd>
      </button>
    </div>
  {/if}
</dialog>
