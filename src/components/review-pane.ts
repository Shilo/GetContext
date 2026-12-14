import { formatNumber, t } from 'whisper-i18n/svelte';
import type { WhisperKey } from 'whisper-i18n';
import { textOf } from '../review-client';
import type { BinaryResponse, PatchMetadata, ReviewChange, ReviewRange } from '../review-client';

export interface HistoryPatch {
  checkoutId: string;
  range: ReviewRange;
  change: ReviewChange;
  patch: BinaryResponse<PatchMetadata>;
}

/** One Tab stop per list. Arrow movement never requests a new patch or blob. */
export function navigateRows(container: HTMLElement) {
  const selector = 'button.review-pane-row:enabled';
  let active: HTMLButtonElement | undefined;
  const rows = () => [...container.querySelectorAll<HTMLButtonElement>(selector)];
  function update() {
    const buttons = rows();
    if (!active || !container.contains(active)) {
      active = buttons.find(button => button.hasAttribute('aria-current')) ?? buttons[0];
    }
    for (const button of buttons) button.tabIndex = button === active ? 0 : -1;
  }
  function focus(event: FocusEvent) {
    const button = event.target;
    if (!(button instanceof HTMLButtonElement) || !button.matches(selector)) return;
    if (active) active.tabIndex = -1;
    active = button;
    active.tabIndex = 0;
  }
  function move(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.altKey || event.metaKey || event.ctrlKey ||
      !(event.target instanceof HTMLButtonElement) || !event.target.matches(selector)) return;
    const buttons = rows();
    const index = buttons.indexOf(event.target);
    const next = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: buttons.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    buttons[Math.max(0, Math.min(buttons.length - 1, next))]?.focus();
  }
  const observer = new MutationObserver(update);
  observer.observe(container, { childList: true, subtree: true });
  update();
  container.addEventListener('focusin', focus);
  container.addEventListener('keydown', move);
  return () => {
    observer.disconnect();
    container.removeEventListener('focusin', focus);
    container.removeEventListener('keydown', move);
  };
}

export const pathKey = (path: number[]): string => path.join(',');

export function childPath(directory: number[], name: number[]): number[] {
  return directory.length ? [...directory, 47, ...name] : name;
}

export function refLabel(name: number[]): string {
  const ref = textOf(name);
  if (ref.startsWith('refs/tags/')) return t('files.ref.tag', { name: ref.slice(10) });
  if (ref.startsWith('refs/remotes/')) return t('files.ref.remote', { name: ref.slice(13) });
  return ref.replace(/^refs\/heads\//, '');
}

export function errorMessage(error: unknown, fallback: string): string {
  if (error instanceof Error && error.message) return error.message;
  return typeof error === 'string' && error ? error : fallback;
}

export function formatSize(bytes: number): string {
  const units: WhisperKey[] = ['files.size.b', 'files.size.kib', 'files.size.mib', 'files.size.gib', 'files.size.tib', 'files.size.pib'];
  const magnitude = Math.min(units.length - 1, Math.max(0, Math.floor(Math.log2(bytes) / 10)));
  return t(units[magnitude], { n: formatNumber(bytes / 1024 ** magnitude, { maximumFractionDigits: 1 }) });
}

export function imageMimeType(bytes: Uint8Array): string | undefined {
  const startsWith = (signature: number[], offset = 0) =>
    signature.every((byte, index) => bytes[offset + index] === byte);

  if (startsWith([137, 80, 78, 71, 13, 10, 26, 10])) return 'image/png';
  if (startsWith([255, 216, 255])) return 'image/jpeg';
  if (startsWith([71, 73, 70, 56, 55, 97]) || startsWith([71, 73, 70, 56, 57, 97])) return 'image/gif';
  if (startsWith([82, 73, 70, 70]) && startsWith([87, 69, 66, 80], 8)) return 'image/webp';
}
