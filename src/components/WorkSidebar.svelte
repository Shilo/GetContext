<script lang="ts">
  import { PanelLeft } from '@lucide/svelte';
  import { untrack, type Snippet } from 'svelte';
  import { mac, shortcutLabel } from '../platform';
  import WorkList from './WorkList.svelte';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, dirty = $bindable(false), incomplete, onRetry, selectedId, checking, writing, onOpen, onSearch, onHide, children }: {
    work: RecentWork;
    dirty?: boolean;
    writing?: ReadonlySet<string>;
    selectedId: string | undefined;
    checking: boolean | 'paused';
    incomplete: number;
    onRetry: () => void;
    onOpen: (id: string) => void;
    onSearch: () => void;
    onHide: () => void;
    children: Snippet;
  } = $props();

  // Keep the relative order of existing matches while the user navigates.
  let held = $state.raw<RecentWork>();
  const shown = $derived(held ? holdOrder(held, work) : work);
</script>

<aside class="side" aria-label="Recent work">
  <div class="side-head" data-tauri-drag-region={mac ? '' : undefined}>
    <h2>Recent work</h2>
    <span class="grow"></span>
    <button class="icon" aria-label="Hide sidebar" title={`Hide sidebar (${shortcutLabel('Ctrl+\\')})`} onclick={onHide}><PanelLeft /></button>
  </div>
  <div class="side-scroll" role="presentation"
    onfocusin={() => { held ??= untrack(() => shown); }}
    onfocusout={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node) && !event.currentTarget.matches(':hover')) held = undefined; }}
    onpointerenter={() => { held ??= untrack(() => shown); }}
    onpointerleave={(event) => { if (!event.currentTarget.matches(':focus-within')) held = undefined; }}>
    <WorkList work={shown} bind:dirty {checking} {incomplete} {onRetry} {selectedId} {writing} {onOpen} {onSearch} />
  </div>
  <div class="side-foot">{@render children()}</div>
</aside>
