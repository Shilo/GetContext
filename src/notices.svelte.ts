/** How long a success message stays. Errors, and messages with an action, stay until they are dismissed. */
export const SUCCESS_MS = 6000;

export type Tone = 'success' | 'error';

export interface NoticeAction { label: string; run: () => void }

export interface Notice {
  id: number;
  text: string;
  tone: Tone;
  /** The checkout the message is about. Shown by name while another one is open. */
  checkoutId?: string;
  action?: NoticeAction;
  /** Another thing to do next. */
  second?: NoticeAction;
  /** Its checkout was left: it waits there, out of the way of the next one. */
  left?: boolean;
}

/** Anything not marked a success is kept until it is dismissed, so no failure goes unseen. */
export type Notify = (text: string, options?: { tone?: Tone; action?: NoticeAction }) => void;

/** The messages at the foot of the window, oldest first. */
export class Notices {
  list = $state.raw<readonly Notice[]>([]);
  #next = 1;
  #timers = new Map<number, ReturnType<typeof setTimeout>>();
  #held = false;

  add(notice: Omit<Notice, 'id' | 'tone'> & { tone?: Tone }): number {
    const added: Notice = { tone: 'error', ...notice, id: this.#next++ };
    // Saying the same thing twice replaces it, so a retry does not pile up copies.
    // An action on a checkout stays: it may be the only way back for something its twin is not about.
    for (const old of this.list) {
      if (old.text === added.text && old.checkoutId === added.checkoutId && !(old.checkoutId && old.action)) this.dismiss(old.id);
    }
    // Good news replaces older good news about the same folder: only the last is news.
    if (this.#passing(added) && !this.#held) for (const old of this.list) if (this.#passing(old) && old.checkoutId === added.checkoutId) this.dismiss(old.id);
    this.list = [...this.list, added];
    if (!this.#held) this.#expire(added);
    return added.id;
  }

  /** A `notify` for one checkout, for components that only know their own. */
  about(checkoutId?: string): Notify {
    return (text, options) => { this.add({ text, checkoutId, ...options }); };
  }

  dismiss(id: number) {
    clearTimeout(this.#timers.get(id));
    this.#timers.delete(id);
    this.list = this.list.filter((notice) => notice.id !== id);
  }

  /**
   * Another checkout opened: what went well in the last one is no longer news.
   * An Undo waits in its own checkout, and a failure stays in sight.
   */
  leave() {
    for (const notice of this.list) if (this.#passing(notice)) this.dismiss(notice.id);
    this.list = this.list.map((notice) => notice.tone === 'success' && notice.checkoutId ? { ...notice, left: true } : notice);
  }

  /** What to show while a checkout is open. */
  shown(current: string | undefined): readonly Notice[] {
    return this.list.filter((notice) => !notice.left || notice.checkoutId === current);
  }

  /** A pointer or the keyboard is on the messages: none goes away under it. */
  hold(held: boolean) {
    this.#held = held;
    for (const timer of this.#timers.values()) clearTimeout(timer);
    this.#timers.clear();
    if (!held) this.list.forEach((notice) => this.#expire(notice));
  }

  #passing(notice: Notice) {
    return notice.tone === 'success' && !notice.action && !notice.second;
  }

  #expire(notice: Notice) {
    if (this.#passing(notice)) this.#timers.set(notice.id, setTimeout(() => this.dismiss(notice.id), SUCCESS_MS));
  }
}
