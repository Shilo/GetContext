<script lang="ts">
  // A small menu under a button, or at the pointer for a right-click. One
  // instance serves a whole list: the caller remembers what it was opened for.
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';
  import { menuKeys, openMenu, under } from './menu';

  let { label, id, width = 300, children, onClose }: {
    label: string;
    id?: string;
    width?: number;
    /** The entries, as `button.menu-item`. Call the argument to close the menu first. */
    children: Snippet<[() => void]>;
    onClose?: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let place = $state('');
  let open = $state(false);

  export function show(at: HTMLElement | MouseEvent) {
    if (at instanceof MouseEvent) {
      at.preventDefault();
      place = `left:${Math.max(8, Math.min(at.clientX, window.innerWidth - width - 8))}px;top:${at.clientY}px`;
    } else place = under(at, width);
    open = true;
    openMenu(dialog);
    void tick().then(() => {
      // Near the foot of the window it opens upwards instead of past the edge.
      const box = dialog.getBoundingClientRect();
      const over = box.bottom - (window.innerHeight - 8);
      if (over > 0) dialog.style.top = `${Math.max(8, box.top - over)}px`;
    });
  }

  export function close() {
    dialog.close();
  }

  export function isOpen() {
    return open;
  }
</script>

<dialog bind:this={dialog} {id} class="work-pop" aria-label={label} style={`${place};width:${width}px`}
  onclose={() => {
    // The page with the menu can be gone when the event arrives.
    if (dialog?.open) return;
    open = false;
    onClose?.();
  }} onkeydown={(event) => menuKeys(event, dialog)}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}
  oncontextmenu={(event) => event.preventDefault()}>
  {#if open}<div class="pop-content">{@render children(close)}</div>{/if}
</dialog>
