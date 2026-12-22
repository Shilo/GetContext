import { tick } from 'svelte';

/** Conditional menu actions mount after Svelte applies the opening state. */
export function openMenu(dialog: HTMLDialogElement) {
  dialog.showModal();
  void tick().then(() => {
    if (dialog.open) dialog.querySelector<HTMLElement>('[data-first-focus], button:enabled')?.focus();
  });
}

/** Where a menu of the given width opens: under its button, inside the window. */
export function under(anchor: HTMLElement, width: number): string {
  const box = anchor.getBoundingClientRect();
  const left = Math.max(8, Math.min(box.left, window.innerWidth - width - 8));
  return `left:${Math.round(left)}px;top:${Math.round(box.bottom + 6)}px`;
}

/** Up and Down move between a menu's buttons, past a row's own extra button (`data-aside`). */
export function menuKeys(event: KeyboardEvent, menu: HTMLElement) {
  if (event.isComposing || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return;
  const buttons = [...menu.querySelectorAll<HTMLButtonElement>('button:enabled:not([data-aside])')];
  if (!buttons.length) return;
  event.preventDefault();
  const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
  const next = event.key === 'ArrowDown' ? index + 1 : index < 0 ? buttons.length - 1 : index - 1;
  buttons[(next + buttons.length) % buttons.length].focus();
}
