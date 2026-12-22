import { getContext, setContext } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';

/**
 * One thing the user can do. Everything that lists actions (the command
 * palette, the shortcut sheet, a menu) and every keyboard shortcut reads it
 * from the registry, so a feature adds one entry and is found everywhere.
 */
export interface Action {
  id: string;
  label: string;
  run: () => unknown;
  /** False hides it from the palette, and its shortcut does nothing. */
  enabled: boolean;
  /** "Ctrl+Shift+L", "Ctrl+\\" or a plain key such as "J". The first is the one shown. */
  shortcuts?: readonly string[];
  /** The shortcut needs this too; the palette does not. */
  armed?: boolean;
  /** Other words to find it by. */
  keywords?: string;
  /** Left out of the palette: it only makes sense from the keyboard. */
  keyOnly?: boolean;
  /** Holding the key down runs it once. */
  once?: boolean;
  /** The shortcut also works while text is being typed. */
  whileTyping?: boolean;
}

const KEY = Symbol('actions');

/** The palette's order: the open work first, the app last. An action's area is its id up to the dot. */
const AREAS = ['commit', 'pullRequest', 'git', 'branch', 'files', 'review', 'history', 'checkout', 'view', 'changes', 'repository', 'sidebar', 'app'];
const rank = ({ id }: Action): number => {
  const at = AREAS.indexOf(id.slice(0, id.indexOf('.')));
  return at < 0 ? AREAS.indexOf('view') : at;
};

export class Actions {
  readonly #sources = new SvelteMap<symbol, () => readonly Action[]>();
  readonly list: readonly Action[] = $derived([...this.#sources.values()].flatMap((source) => source()));

  /** Adds a source of actions. It is read again when what it uses changes. Returns how to take it out. */
  add(source: () => readonly Action[]): () => void {
    const key = Symbol('source');
    this.#sources.set(key, source);
    return () => { this.#sources.delete(key); };
  }

  get(id: string): Action | undefined {
    return this.list.find((action) => action.id === id);
  }

  /**
   * The palette's list for what was typed: every word, in any order. What is
   * called that comes before what another client calls that, and a word's start
   * before its middle ("ai" is not "main").
   */
  search(query: string, locale: string): Action[] {
    const text = query.trim().toLocaleLowerCase(locale);
    const typed = text.split(/\s+/);
    const found = this.list.filter((action) => action.enabled && !action.keyOnly).flatMap((action) => {
      const label = action.label.toLocaleLowerCase(locale);
      const all = `${label} ${(action.keywords ?? '').toLocaleLowerCase(locale)}`;
      if (!typed.every((word) => all.includes(word))) return [];
      const start = (where: string) => typed.every((word) => where.split(/[^\p{L}\p{N}]+/u).some((part) => part.startsWith(word)));
      return [{ action, order: label.startsWith(text) ? 0 : start(label) ? 1 : start(all) ? 2 : 3 }];
    });
    return found.toSorted((a, b) => a.order - b.order || rank(a.action) - rank(b.action)).map(({ action }) => action);
  }

  /**
   * Runs the action a key press stands for. The browser's own meaning of a
   * known Ctrl shortcut (print, reload) is always suppressed, also when the
   * action cannot run now.
   */
  handle(event: KeyboardEvent, { dialogOpen, typing }: { dialogOpen: boolean; typing: boolean }): boolean {
    if (event.defaultPrevented || event.isComposing) return false;
    const matching = this.list.filter((action) => action.shortcuts?.some((shortcut) => matches(event, shortcut)));
    if (!matching.length) return false;
    if (event.ctrlKey || /^F\d/.test(event.key)) event.preventDefault();
    if (dialogOpen) return false;
    const action = matching.find((item) => item.enabled && item.armed !== false && (!typing || item.whileTyping));
    if (!action) return false;
    event.preventDefault();
    if (event.repeat && action.once) return true;
    void action.run();
    return true;
  }
}

/** Shortcuts ignore Caps Lock. "?" is a character, whichever key and Shift state types it. */
export function matches(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>, shortcut: string): boolean {
  const parts = shortcut.split('+');
  const key = parts.pop() ?? '';
  if (event.altKey || event.metaKey || event.ctrlKey !== parts.includes('Ctrl')) return false;
  if (event.key.toLowerCase() !== key.toLowerCase()) return false;
  // With Caps Lock on, a letter's case says nothing about Shift, but shiftKey does.
  return /^[a-z]$|^F\d+$/i.test(key) ? event.shiftKey === parts.includes('Shift') : true;
}

/** "Ctrl+Shift+L" as aria-keyshortcuts writes it. */
export const ariaShortcut = (shortcut: string): string => shortcut.replace('Ctrl', 'Control');

export const isTyping = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement && Boolean(target.closest('input, textarea, select, [contenteditable]'));

export function provideActions(actions: Actions) {
  setContext(KEY, actions);
}

/** Adds a component's actions for as long as it is on screen. Call it while the component is created. */
export function useActions(source: () => readonly Action[]) {
  const actions = getContext<Actions>(KEY);
  $effect(() => actions.add(source));
}
