<script lang="ts">
  import { PanelsLeftBottom, PanelLeft, Settings2 } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import WorkList from './WorkList.svelte';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, dirty = $bindable(false), incomplete, onRetry, selectedId, checking, settingsOpen, writing, onOpen, onSearch, onHide, onSettings }: {
    work: RecentWork;
    dirty?: boolean;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    checking: boolean;
    incomplete: number;
    onRetry: () => void;
    settingsOpen: boolean;
    onOpen: (id: string) => void;
    onSearch: () => void;
    onHide: () => void;
    onSettings: () => void;
  } = $props();

  // Keep the relative order of existing matches while the user navigates.
  let held = $state.raw<RecentWork>();
  const shown = $derived(held ? holdOrder(held, work) : work);
</script>

<aside class="side" aria-label="Recent work">
  <div class="side-head">
    <PanelsLeftBottom aria-hidden="true" /><h2>Recent work</h2>
    <span class="grow"></span>
    <button class="icon" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+\)" onclick={onHide}><PanelLeft /></button>
  </div>
  <div class="side-scroll" role="presentation"
    onfocusin={() => { held ??= untrack(() => shown); }}
    onfocusout={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node) && !event.currentTarget.matches(':hover')) held = undefined; }}
    onpointerenter={() => { held ??= untrack(() => shown); }}
    onpointerleave={(event) => { if (!event.currentTarget.matches(':focus-within')) held = undefined; }}>
    <WorkList work={shown} bind:dirty {checking} {incomplete} {onRetry} {selectedId} {writing} {onOpen} {onSearch} />
  </div>
  <div class="side-foot">
    <button class="button" aria-current={settingsOpen ? 'page' : undefined} onclick={onSettings}><Settings2 /> Settings</button>
  </div>
</aside>
