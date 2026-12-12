<script lang="ts">
  import { PanelLeft, Settings2 } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import WorkList from './WorkList.svelte';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, selectedId, checking, settingsOpen, writing, onOpen, onHide, onSettings }: {
    work: RecentWork;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    checking: boolean;
    settingsOpen: boolean;
    onOpen: (id: string) => void;
    onHide: () => void;
    onSettings: () => void;
  } = $props();

  // While the pointer is over the list, rows stay where they are. What they
  // say still updates, and new work joins when the pointer leaves.
  let held = $state.raw<RecentWork>();
  const shown = $derived(held ? holdOrder(held, work) : work);
</script>

<aside class="side" aria-label="Recent work">
  <div class="side-head">
    <h2>Recent work</h2>
    <span class="grow"></span>
    <button class="icon" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+\)" onclick={onHide}><PanelLeft /></button>
  </div>
  <div class="side-scroll" role="presentation"
    onpointerenter={() => { held = untrack(() => shown); }}
    onpointerleave={() => { held = undefined; }}>
    <WorkList work={shown} {checking} {selectedId} {writing} {onOpen} />
  </div>
  <div class="side-foot">
    <button class="button" aria-current={settingsOpen ? 'page' : undefined} onclick={onSettings}><Settings2 /> Settings</button>
  </div>
</aside>
