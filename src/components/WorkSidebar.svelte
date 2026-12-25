<script lang="ts">
  import { PanelLeft } from '../icons';
  import { t } from 'whisper-i18n/svelte';
  import { untrack, type Snippet } from 'svelte';
  import WorkList from './WorkList.svelte';
  import { holdOrder } from '../recent-work';
  import type { RecentWork } from '../recent-work';

  let { work, dirty = $bindable(false), incomplete, onRetry, selectedId, checking, writing, marking, onMark, onOpen, onSearch, onHide, files, children }: {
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
    onHide: () => void;
    /** The open checkout's changed files, under its row. */
    files?: Snippet;
    children: Snippet;
  } = $props();

  // Keep the relative order of existing matches while the user navigates.
  let held = $state.raw<RecentWork>();
  const shown = $derived(held ? holdOrder(held, work) : work);
</script>

<aside class="side" aria-label={t('work.title')}>
  <div class="side-head">
    <h2>{t('work.title')}</h2>
    <span class="grow"></span>
    <button class="icon" aria-label={t('work.hideSidebar')} title={t('work.hideSidebarShortcut')} onclick={onHide}><PanelLeft /></button>
  </div>
  <div class="side-scroll" role="presentation"
    onfocusin={() => { held ??= untrack(() => shown); }}
    onfocusout={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node) && !event.currentTarget.matches(':hover')) held = undefined; }}
    onpointerenter={() => { held ??= untrack(() => shown); }}
    onpointerleave={(event) => { if (!event.currentTarget.matches(':focus-within')) held = undefined; }}>
    <WorkList work={shown} bind:dirty {checking} {incomplete} {onRetry} {selectedId} {writing} {marking} {onMark} {onOpen} {onSearch} {files} />
  </div>
  <div class="side-foot">{@render children()}</div>
</aside>
