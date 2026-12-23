<script lang="ts">
  import { ArrowRight, ChevronDown, ChevronRight, RefreshCw, Sparkles } from '../icons';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import type { WorkRow } from '../recent-work';
  import ReviewOutline from './ReviewOutline.svelte';
  import AiHelp from './AiHelp.svelte';
  import FileBlock from './FileBlock.svelte';
  import NotesMargin from './NotesMargin.svelte';
  import ActionMenu from './ActionMenu.svelte';
  import { useActions } from '../actions.svelte';
  import { isTyped } from '../drafts.svelte';
  import type { NoteDraft } from '../drafts.svelte';
  import type { Notify } from '../notices.svelte';
  import { dismiss, findingTarget, openFindings, reviewInput, walkOrder } from '../ai-review';
  import type { AiState, Ask, FileVersion, Finding } from '../ai-review';
  import type { AiReviewClient } from '../ai-review-client';
  import { newRequest } from '../next-step-client';
  import type { RouteInfo } from '../next-step-client';
  import { menuKeys, under } from './menu';
  import { bytesOf, textOf } from '../review-client';
  import type { PageFile, ReviewClient, ReviewPage } from '../review-client';
  import type { AgentTool } from '../client';
  import { lineKey } from '../diff/line';
  import type { LineMark, ViewerLine } from '../diff/viewer';
  import { fileLines, findLine, fromClaude, lineHash, patchLines, promptText, routeFor, sameTarget, sentMessage, targetKey } from '../notes';
  import type { Note, NoteTarget, PlacedNote, PromptContext } from '../notes';
  import type { NotesClient } from '../notes-client';
  import {
    chipText, doneMessage, nestedNote, nextUnread, readingOrder, scopeOf, sectionDone, sections, toRead, withState,
  } from '../review-page';
  import type { Entry, PageOutline, Section, ReadingPlace, ReviewMenu } from '../review-page';
  import { formatNumber, getLocale, t } from 'whisper-i18n/svelte';
  import { intl } from 'whisper-i18n';
  import '../review-page.css';
  import '../notes.css';
  import '../ai-review.css';

  let { checkoutId, places, drafts, page, revision, client, theme, colorblind, context, updated, onRefresh, onPage, notify, tabs, listed, onOutline, actions, nextReview, onNextReview,
    banner, blankActions, fileActions, notes, notesClient, agent, about, onNotes, ai, aiTool, walkTool, aiState, aiNoticed, onAi, onAiNotice }: {
    checkoutId: string;
    places: Map<string, ReadingPlace>;
    /** The note being written in each checkout, by checkout ID. */
    drafts: SvelteMap<string, NoteDraft>;
    page: ReviewPage;
    /** Changes when a newer read of the page is shown. */
    revision: number;
    client: ReviewClient;
    theme: 'light' | 'dark' | 'system';
    colorblind: boolean;
    context: string;
    /** Files that changed in a newer read the reader has not asked for yet. */
    updated: number | undefined;
    onRefresh: () => void;
    onPage: (origin: string, version: number, update: (page: ReviewPage) => ReviewPage) => ReviewPage | undefined;
    notify: Notify;
    tabs: Snippet<[ReviewMenu?]>;
    /** The sidebar lists this page's files. */
    listed: boolean;
    /** What the page shows now, for that list. Undefined once the page is gone. */
    onOutline: (origin: string, outline: PageOutline | undefined) => void;
    nextReview: WorkRow | undefined;
    onNextReview: () => void;
    actions?: Snippet;
    /**
     * Above the files, inside the scrolling page: a state of the whole
     * checkout that needs an answer first, such as an unfinished merge.
     * It brings its own box and disappears by rendering nothing.
     */
    banner?: Snippet;
    /** What to do from a page with nothing on it. */
    blankActions?: Snippet;
    /**
     * More entries for a file's menu (the ⋯ in its header, or a right-click on
     * it), as `button.menu-item`. `item.file` says where the change is and
     * which version is shown; `line` is the line selected in the diff, if any.
     * `close` closes the menu: call it first.
     */
    fileActions?: Snippet<[{ item: Entry; line: number | undefined; close: () => void }]>;
    /** This checkout's notes; undefined until they are read. */
    notes: readonly Note[] | undefined;
    notesClient: NotesClient;
    /** The tool that made the work, which the notes go to. */
    agent: AgentTool | null;
    /** The repository, branch and folder, for the prompt. */
    about: PromptContext;
    onNotes: (origin: string, update: (notes: Note[]) => Note[]) => void;
    /** The review route's read-only review and reading order, on a click. */
    ai: AiReviewClient;
    /** The review route from Settings › AI, or undefined when there is none or it is off. */
    aiTool: RouteInfo | undefined;
    walkTool: RouteInfo | undefined;
    /** What Claude said about this checkout, kept on screen only. */
    aiState: AiState | undefined;
    /** The review route whose notice the user accepted, if any. */
    aiNoticed: string | undefined;
    /** Changes this checkout's AI state; the update sees the latest state. */
    onAi: (checkoutId: string, update: (state: AiState) => AiState) => void;
    onAiNotice: (route: string) => Promise<void>;
  } = $props();

  /** The reviewer's short name for labels: "Claude" for Claude Code. */
  const reviewer = $derived(aiState?.reviewer ?? (aiTool ?? walkTool)?.tool.replace(/ Code$/, '') ?? t('review.ai.reviewer'));
  /** A count for a plural message, with the number formatted for the language. */
  const counted = (count: number) => ({ count, n: formatNumber(count) });
  /** The review request in progress, so Stop reaches it even before it starts. */
  let aiRequest: number | undefined;
  let aiStopped = false;

  // A file is open until it is reviewed, a section until all of its files
  // are, generated files never. A fold the reader chose holds while what it
  // was chosen on holds: a newer read of the page keeps a reviewed file
  // folded, and keeps one the reader unfolded open.
  // This component is keyed by checkout. Capture its identity before a switch.
  const originId = untrack(() => checkoutId);
  const resume = untrack(() => {
    const saved = places.get(originId);
    return saved?.revision === revision ? saved : undefined;
  });
  const chosen = new SvelteMap<string, { open: boolean; on: string }>(resume?.folds);
  const blocks: Record<string, ReturnType<typeof FileBlock>> = $state({});
  let scroller = $state<HTMLElement>();
  let menu: HTMLDialogElement;
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let at = $state<string | undefined>(resume?.at);
  /** Marks are saved one after another, in the order they were asked for. */
  let marking: Promise<void> = Promise.resolve();
  /** Files whose diffs are being read, announced once for all of them. */
  const reading = new SvelteSet<string>();
  let fileMenu: ReturnType<typeof ActionMenu>;
  let menuItem = $state.raw<Entry>();
  let margin = $state<ReturnType<typeof NotesMargin>>();
  let aiHelp = $state<ReturnType<typeof AiHelp>>();
  let frame = 0;
  // A jump moves the page itself; the spy leaves the jumped-to file named.
  let quietUntil = 0;
  // The file the reader is at, and where it stood. Diffs above it are drawn late and change its place.
  let kept: { element: HTMLElement; top: number } | undefined;
  /** The height of a file's header, in pixels. */
  const FILE_HEADER = 40;

  // Notes on lines: the line a note is being written for, the line whose
  // card is pointed at, and a counter that moves the cards with the page.
  const editing = $derived(drafts.get(originId));
  const compose = $derived(editing?.target);
  /** A note started from the keyboard gives the keyboard back to its diff. */
  let composeByKeys = false;
  let lit = $state.raw<NoteTarget>();
  let layout = $state(0);
  let sending = $state(false);
  let pageElement: HTMLElement | undefined = $state();
  const noMarks: ReadonlyMap<string, LineMark> = new Map();
  const route = $derived(routeFor(agent));
  /** Where each note's line is now, by note ID. Until it is read, a note stays at its stored line. */
  let placed = $state.raw<ReadonlyMap<number, PlacedNote>>(new Map());
  const shownNotes = $derived((notes ?? []).map((note): PlacedNote => {
    const at = placed.get(note.id);
    return at ? { ...note, line: at.line, changed: at.changed, oldPath: at.oldPath } : note;
  }));
  const marks = $derived.by(() => {
    const byPath = new Map<string, Map<string, LineMark>>();
    const put = (target: NoteTarget, mark: LineMark) => {
      const lines = byPath.get(target.path) ?? new Map<string, LineMark>();
      byPath.set(target.path, lines);
      lines.set(lineKey(target), mark);
    };
    for (const { target } of findings) put(target, 'flag');
    for (const note of shownNotes) put(note, fromClaude(note) ? 'kept' : 'note');
    if (lit) put(lit, 'lit');
    if (compose) put(compose, 'picked');
    return byPath;
  });

  const list = $derived(sections(page));
  const nested = $derived(nestedNote(page));
  // Without the sidebar's list, a long review starts as names alone. Choose
  // once per visit. Incoming edits never switch the reading mode.
  let compact = $state(resume?.compact ?? untrack(() => !listed && readingOrder(list).filter(item => toRead(item.file)).length > 8));
  const walk = $derived(aiState?.walk);
  /** The page in Claude's order while it guides, else as delivered. */
  function layoutOf(sectioned: Section[]) {
    const plain = readingOrder(sectioned);
    if (!walk) return { guided: [], rest: [], others: sectioned, order: plain };
    const { guided, rest: unnamed } = walkOrder(plain, walk);
    const rest = unnamed.filter((item) => toRead(item.file));
    const placed = new Set([...guided.map(({ entry }) => entry.key), ...rest.map((item) => item.key)]);
    const others = sectioned.map((section) => ({ ...section, files: section.files.filter((item) => !placed.has(item.key)) }))
      .filter((section) => section.files.length || section.generated.length);
    return { guided, rest, others, order: [...guided.map(({ entry }) => entry), ...rest, ...readingOrder(others)] };
  }
  const shown = $derived(layoutOf(list));
  const order = $derived(shown.order);
  const revised = $derived(order.filter(item => item.file.state === 'changedSinceSeen'));
  /** A file's version on the page: a finding is about the version Claude read. */
  const versionOf = (file: PageFile): FileVersion => ({ source: file.source, status: file.status, blob: file.identity?.after?.oid ?? null });
  const versions = $derived(new Map(list.flatMap((section) => [...section.files, ...section.generated])
    .map((item) => [item.path, versionOf(item.file)] as const)));
  const deletedPaths = $derived(new Set(list.flatMap((section) => section.files)
    .filter((item) => item.file.status === 'deleted').map((item) => item.path)));
  const findings = $derived(openFindings(aiState, notes ?? [], versions)
    .map((finding) => ({ finding, target: findingTarget(finding, deletedPaths.has(finding.path)) })));
  const unreadNow = $derived(order.filter((item) => toRead(item.file)));
  let findingAt = -1;
  const done = $derived(doneMessage(page, order));
  const current = $derived(order.find(item => item.key === at) ?? unreadNow[0] ?? order[0]);
  const hasNotes = $derived(Boolean(shownNotes.length || findings.length || compose));
  const scan = $derived(compact && !walk);
  const chipLabel = $derived(chipText(order, at));
  $effect(() => {
    const guide = [...shown.guided.map(({ entry }) => entry), ...shown.rest];
    const groups = [...guide.length ? [{ key: 'walk', title: t('review.walk.title', { reviewer }), files: guide, generated: [] }] : [], ...shown.others];
    // A file in a folded section is not on the page, so the sidebar names none.
    const reading = current && (guide.includes(current) || shown.others.some((section) => section.files.includes(current) && sectionOpen(section))) ? current.key : undefined;
    onOutline(originId, { groups, current: at && list.some((section) => section.generated.some(({ key }) => key === at)) ? at : reading, choose: (key) => void jump(key, true) });
  });
  const isOpen = (key: string, byDefault: boolean, on: string) => {
    const choice = chosen.get(key);
    return choice?.on === on ? choice.open : byDefault;
  };
  const sectionOn = (section: Section) => sectionDone(section) ? 'done' : 'open';
  const sectionOpen = (section: Section) => isOpen(`sec\0${section.key}`, !sectionDone(section), sectionOn(section));
  const fileOpen = (item: Entry) => isOpen(item.key, !scan && item.file.state !== 'seen', item.file.state);

  // A folded unread file is a destination, including the first row of a large scan.
  const startHere = $derived(current && toRead(current.file)
    && (!fileOpen(current) || !list.some(section => section.key === current?.section && sectionOpen(section))));
  const destination = $derived(startHere ? current : nextUnread(order, current?.key));

  function goUnread() {
    if (destination) void jump(destination.key, true);
  }

  function toggleFile(item: Entry) {
    const open = fileOpen(item);
    if (scan && !open) {
      void jump(item.key, true);
      return;
    }
    at = item.key;
    fold(item.key, open, item.file.state);
  }

  function revisit() {
    const index = revised.findIndex(item => item.key === at && fileOpen(item));
    void jump(revised[(index + 1) % revised.length].key, true);
  }

  function toggleScan() {
    compact = !compact;
    for (const item of order) chosen.delete(item.key);
    if (scroller) scroller.scrollTop = 0;
    kept = undefined;
    at = undefined;
  }

  /** The reader folds or unfolds one thing: a file, a section, or a group of generated files. */
  function fold(key: string, open: boolean, on: string) {
    chosen.set(key, { open: !open, on });
  }
  const foldSection = (section: Section) => fold(`sec\0${section.key}`, sectionOpen(section), sectionOn(section));

  /** When folding a section takes away the file being read, the first file still on the page is next. */
  async function closeOrOpen(section: Section) {
    const reading = current?.key;
    foldSection(section);
    await tick();
    if (current?.key !== reading || (reading && blocks[reading]?.element()?.isConnected)) return;
    at = topFile()?.dataset.wrap ?? at;
  }

  function top(element: Element) {
    return element.getBoundingClientRect().top - (scroller?.getBoundingClientRect().top ?? 0);
  }

  /** Moves a file to the top of the page, where it stays while the diffs above it are drawn. */
  function toTop(element: HTMLElement) {
    if (!scroller) return;
    quietUntil = performance.now() + 250;
    scroller.scrollTop += top(element);
    kept = { element, top: 0 };
  }

  /** The first file in view. */
  function topFile(): HTMLElement | undefined {
    if (!scroller) return undefined;
    const limit = scroller.getBoundingClientRect().top + 2;
    return [...scroller.querySelectorAll<HTMLElement>('[data-wrap]')]
      .find((element) => !element.closest('.generated-files') && element.getBoundingClientRect().bottom > limit);
  }

  /** At the very top nothing is kept, so what appears there is seen. */
  function keepPlace() {
    let element = scroller?.scrollTop ? topFile() : undefined;
    // A file that scrolls in from above changes height as it is drawn. Until then the one below it is what is read.
    if (element && top(element) < 0 && element.querySelector('.viewport.waiting')) {
      const files = [...scroller!.querySelectorAll<HTMLElement>('[data-wrap]')];
      const next = files[files.indexOf(element) + 1];
      if (next && top(next) < scroller!.clientHeight) element = next;
    }
    kept = element && { element, top: top(element) };
  }

  function holdPlace() {
    if (!scroller || !kept?.element.isConnected) return;
    // A file that got shorter than what was read of it, as with only what is new, is read from its top.
    if (kept.top < 0 && kept.element.offsetHeight + kept.top < FILE_HEADER) kept.top = 0;
    const moved = top(kept.element) - kept.top;
    if (Math.abs(moved) > 1) scroller.scrollTop += moved;
  }

  async function jump(key: string, focus = false) {
    const item = order.find((entry) => entry.key === key)
      ?? list.flatMap(section => section.generated).find(entry => entry.key === key);
    const section = list.find((entry) => entry.key === item?.section);
    if (section && !sectionOpen(section)) foldSection(section);
    if (item?.file.generated) chosen.set(`gen\0${item.section}`, { open: true, on: 'generated' });
    else if (item && !fileOpen(item)) chosen.set(item.key, { open: true, on: item.file.state });
    at = key;
    await tick();
    const element = blocks[key]?.element();
    if (!element) return;
    toTop(element);
    if (focus) element.querySelector<HTMLElement>('.fold')?.focus({ preventScroll: true });
  }

  /** Marking folds the file where it stands, and the next unread file moves up under it. */
  function mark(item: Entry, reviewed: boolean): Promise<void> {
    const started = revision;
    marking = marking.then(() => saveMark(item, reviewed, started));
    return marking;
  }

  async function saveMark(item: Entry, reviewed: boolean, started: number) {
    if (gone || started !== revision || !client.setViewed) return;
    const origin = checkoutId;
    const apply = onPage;
    const save = client.setViewed;
    try {
      const identity = await blocks[item.key]?.identity() ?? item.file.identity;
      if (gone || started !== revision) return;
      if (!identity) {
        notify(t('review.markUnreadable'));
        return;
      }
      const element = blocks[item.key]?.element();
      const above = element ? top(element) < 0 : false;
      const state = await save(origin, identity, reviewed);
      const next = apply(origin, started, previous => withState(previous, item.section, item.file.path, state, identity));
      if (gone || !next) return;
      chosen.delete(item.key);
      chosen.delete(`sec\0${item.section}`);
      if (state !== 'seen') return;
      const following = nextUnread(layoutOf(sections(next)).order, item.key);
      at = following?.key ?? item.key;
      await tick();
      // A file read from inside folds to its header, kept at the top.
      const folded = blocks[item.key]?.element();
      if (above && folded) toTop(folded);
    } catch {
      notify(t('review.markFailed'));
    }
  }


  /**
   * M: reads on. A folded file opens first, so nothing is marked unseen; an
   * open one is marked and the next unread file takes the keyboard.
   */
  async function markAndAdvance() {
    const item = current;
    if (!item) return;
    if (!toRead(item.file) || item.file.source === 'conflict') return goUnread();
    if (startHere) return jump(item.key, true);
    await mark(item, true);
    if (!gone && at !== item.key && at) await jump(at, true);
  }

  /** J and K step through the files the page shows, in order. */
  function step(by: 1 | -1) {
    const wraps = [...(scroller?.querySelectorAll<HTMLElement>('[data-wrap]') ?? [])]
      .filter((element) => !element.closest('.generated-files')).map((element) => element.dataset.wrap ?? '');
    if (!wraps.length) return;
    const index = at ? wraps.indexOf(at) : -1;
    const next = index < 0 ? (by === 1 ? 0 : wraps.length - 1)
      : Math.max(0, Math.min(wraps.length - 1, index + by));
    void jump(wraps[next], true);
  }

  useActions(() => [
    { id: 'file.next', label: t('commands.nextFile'), shortcuts: ['J'], enabled: order.length > 0, keyOnly: true, run: () => step(1) },
    { id: 'file.previous', label: t('commands.previousFile'), shortcuts: ['K'], enabled: order.length > 0, keyOnly: true, run: () => step(-1) },
    { id: 'file.unread', label: t('commands.nextUnread'), shortcuts: ['N'], enabled: Boolean(destination), run: goUnread },
    { id: 'file.mark', label: t('commands.markReviewed'), keywords: 'viewed', shortcuts: ['M'], once: true, enabled: unreadNow.length > 0, run: markAndAdvance },
    { id: 'file.menu', label: t('commands.fileMenu', { name: current?.name ?? '' }), keywords: 'open editor explorer copy path ignore discard blame log history revert', enabled: Boolean(current && fileActions), run: showCurrentMenu },
    { id: 'ai.review', label: t('commands.aiReview', { who: reviewer }), keywords: 'ai', enabled: Boolean(aiTool && unreadNow.length && !aiState?.busy), run: () => aiHelp?.ask('review') },
    { id: 'ai.walk', label: t('commands.aiWalk', { who: reviewer }), keywords: 'ai walk', enabled: Boolean(walkTool && unreadNow.length && !aiState?.busy), run: () => aiHelp?.ask('walk') },
  ]);

  function showFileMenu(item: Entry, at: HTMLElement | MouseEvent) {
    menuItem = item;
    fileMenu.show(at);
  }

  /** From the palette: the menu opens under the file it is about. */
  async function showCurrentMenu() {
    const item = current;
    if (!item) return;
    await jump(item.key);
    const header = blocks[item.key]?.element().querySelector<HTMLElement>('.fold');
    if (header) showFileMenu(item, header);
  }

  /** The file at the top of the page is the one the file menu names. */
  function spy() {
    if (performance.now() >= quietUntil) keepPlace();
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (performance.now() < quietUntil) return;
      at = topFile()?.dataset.wrap ?? at;
    });
  }

  /** A click on a line, or Enter on it, starts a note there; a second one lets it go. */
  function startNote(path: string, line: ViewerLine, keyboard = false) {
    const target = { path, side: line.side, line: line.line };
    if (isTyped(editing)) {
      if (sameTarget(compose, target)) margin?.focusField();
      else notify(t('notes.finishDraft'));
      return;
    }
    composeByKeys = keyboard;
    if (sameTarget(compose, target)) drafts.delete(originId);
    else drafts.set(originId, { target: { ...target, hash: lineHash(blockOf(path)?.lineTextAt(target)) }, text: '', revision });
  }

  /** A saved note opens in place, as text that can be changed. */
  function editNote(note: Note) {
    if (isTyped(editing)) {
      notify(t('notes.finishDraft'));
      return;
    }
    composeByKeys = false;
    const { path, side, line, id, text, hash } = note;
    drafts.set(originId, { target: { path, side, line, hash }, text, revision, replaces: { id, text } });
    void tick().then(() => margin?.focusField());
  }

  function closeNote() {
    const target = compose;
    drafts.delete(originId);
    if (target && composeByKeys) blockOf(target.path)?.focusLines();
  }

  /** Escape gives the keyboard back to the page and keeps what was typed. */
  function leaveNote() {
    const block = compose && blockOf(compose.path);
    if (block) block.focusLines();
    else scroller?.focus({ preventScroll: true });
  }

  /** The block that shows a file's notes: its first, in page order. */
  function blockOf(path: string) {
    const item = order.find((entry) => entry.path === path && blocks[entry.key]);
    return item ? blocks[item.key] : undefined;
  }

  /** Where a note's line is now, or its file's header while the diff is not shown. */
  function anchor(target: NoteTarget): number | undefined {
    const block = blockOf(target.path);
    return block?.linePosition(target) ?? block?.element()?.getBoundingClientRect().top;
  }

  async function addNote(text: string): Promise<boolean> {
    const initial = editing;
    if (!initial) return false;
    const target = initial.target;
    const origin = checkoutId;
    const apply = onNotes;
    const old = shownNotes.find((note) => note.id === initial.replaces?.id);
    try {
      const note = await notesClient.add(origin, target, text);
      apply(origin, current => old && current.some(({ id }) => id === old.id)
        ? current.map((entry) => entry.id === old.id ? note : entry) : [...current, note]);
      // The new text is safe before the old goes. A leftover copy beats a lost note.
      if (old) await notesClient.remove(origin, old.id).catch(() => { apply(origin, current => [...current, old]); });
      // The finding was hidden by the note that kept its words, which has other words now.
      if (old && fromClaude(old)) onAi(origin, (state) => dismiss(state, old));
      if (drafts.get(origin) === initial) drafts.delete(origin);
      if (gone) return true;
      if (composeByKeys) blockOf(target.path)?.focusLines();
      return true;
    } catch (error) {
      notify(t('notes.saveFailed', { error: error instanceof Error ? error.message : String(error) }));
      return false;
    }
  }

  async function removeNote(note: Note) {
    const origin = checkoutId;
    const apply = onNotes;
    try {
      await notesClient.remove(origin, note.id);
      apply(origin, current => current.filter((entry) => entry.id !== note.id));
      if (lit && sameTarget(lit, note)) lit = undefined;
    } catch {
      notify(t('notes.removeFailed'));
    }
  }

  /**
   * Finds each note's line as the code is now: in the file's diff, else in the
   * file itself, because a line can leave the diff without changing.
   */
  async function locate(all: readonly Note[]): Promise<{ notes: PlacedNote[]; quotes: Map<string, string | undefined> }> {
    const found = new Map<number, PlacedNote>();
    const quotes = new Map<string, string | undefined>();
    for (const path of new Set(all.map((note) => note.path))) {
      const item = order.find((entry) => entry.path === path)
        ?? list.flatMap((section) => section.generated).find((entry) => entry.path === path);
      const scope = item ? scopeOf(page, item.file) : undefined;
      if (!item || !scope) continue;
      const oldPath = item.file.oldPath ? textOf(item.file.oldPath) : undefined;
      let whole: Map<number, string> | null | undefined;
      try {
        const response = await client.patch(checkoutId, scope, bytesOf(path), item.file.oldPath ?? undefined);
        const patch = textOf(response.bytes);
        const after = item.file.source === 'committed' ? response.metadata.review_identity?.after?.oid : undefined;
        for (const note of all.filter((entry) => entry.path === path)) {
          let lines = patchLines(patch, note.side);
          let line = findLine(note, lines);
          // A line outside the patch was unfolded, or the change around it is gone. One with the
          // same text inside the patch is another line while this one is still in its place.
          if (note.hash && line !== note.line && note.side === 'additions') {
            if (whole === undefined) {
              const file = after && client.blob ? await client.blob(checkoutId, after) : await client.file(checkoutId, bytesOf(path));
              whole = file.metadata.too_large || file.metadata.binary ? null : fileLines(textOf(file.bytes));
            }
            if (!whole && line === undefined) continue;
            const there = whole ? findLine(note, whole) : undefined;
            if (whole && there !== undefined && (line === undefined || there === note.line)) {
              line = there;
              lines = whole;
            }
          }
          const at = { ...note, line: line ?? note.line, changed: Boolean(note.hash) && line === undefined, oldPath };
          found.set(note.id, at);
          quotes.set(targetKey(at), lines.get(at.line));
        }
      } catch {
        // The note keeps its place, and is sent without its line of code.
      }
    }
    return { notes: all.map((note) => found.get(note.id) ?? note), quotes };
  }

  // A newer read of the page, or another note: find the lines again.
  let locating = 0;
  $effect(() => {
    void revision;
    const all = notes ?? [];
    const turn = ++locating;
    if (!all.some((note) => note.hash)) return;
    untrack(() => {
      void locate(all).then((result) => {
        if (turn === locating && !gone) placed = new Map(result.notes.map((note) => [note.id, note]));
      });
    });
  });

  /** The prompt as it will be copied, with each line of code read from the diff now. */
  async function prompt(sent: readonly Note[] = shownNotes): Promise<string> {
    const now = await locate(sent);
    return promptText(about, now.notes, now.quotes, order.map((entry) => entry.path));
  }

  /** Copies the notes as one prompt, opens the tool where the app can, and clears them. */
  async function sendNotes(preview?: { text: string; notes: readonly Note[] }) {
    if (sending || !shownNotes.length) return;
    sending = true;
    const origin = checkoutId;
    const apply = onNotes;
    const store = notesClient;
    const destination = route;
    const open = client.open;
    const report = notify;
    const sent = preview?.notes ?? [...shownNotes];
    try {
      const text = preview?.text ?? await prompt(sent);
      if (gone || sent.some(old => !shownNotes.some(note => note.id === old.id))) {
        notify(t('notes.changed'));
        return;
      }
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        notify(t('notes.copyFailed'));
        return;
      }
      let openError: string | undefined;
      if (destination.open) {
        try {
          await open(origin, destination.open);
        } catch (error) {
          openError = error instanceof Error ? error.message : String(error);
        }
      }
      if (openError) {
        notify(t('notes.keptForRetry', { message: sentMessage(destination, sent.length, openError) }));
        return;
      }
      const ids = sent.map((note) => note.id);
      const result = sentMessage(destination, sent.length, openError);
      const restore = async () => {
        try {
          for (const note of sent) {
            const again = await store.add(origin, note, note.text, fromClaude(note) ? 'claude' : undefined);
            apply(origin, current => [...current, again]);
          }
        } catch (error) {
          report(t('notes.saveFailed', { error: error instanceof Error ? error.message : String(error) }));
        }
      };
      try {
        await store.clear(origin, ids);
        apply(origin, current => current.filter((note) => !ids.includes(note.id)));
      } catch {
        notify(t('notes.keptInReview', { message: result }));
        return;
      }
      lit = undefined;
      if (editing?.replaces && !isTyped(editing)) drafts.delete(originId);
      report(result, { tone: 'success', action: { label: t('notes.restore'), run: () => void restore() } });
    } finally {
      sending = false;
    }
  }

  // The cards follow their lines when files fold, load or change height.
  $effect(() => {
    const element = pageElement;
    if (!element) return;
    const observer = new ResizeObserver(() => {
      holdPlace();
      layout += 1;
    });
    observer.observe(element);
    return () => observer.disconnect();
  });

  /** Reads the unread files' patches and asks Claude, read-only, in this folder. */
  async function askClaude(ask: Ask) {
    const started = revision;
    const todo = unreadNow;
    const route = ask === 'review' ? aiTool : walkTool;
    if (gone || !todo.length || aiState?.busy || !route) return;
    const id = newRequest();
    aiRequest = id;
    aiStopped = false;
    const origin = checkoutId;
    const apply = onAi;
    const source = client;
    const stopped = () => gone || aiStopped || revision !== started || aiRequest !== id;
    apply(origin, (state) => ({ ...state, busy: ask, request: id }));
    const done = (update: (state: AiState) => AiState = (state) => state) =>
      apply(origin, (state) => state.request === id ? { ...update(state), busy: undefined, request: undefined } : state);
    try {
      const read = versions;
      const files = todo.map(item => {
        const scope = scopeOf(page, item.file);
        const note = item.file.status === 'added' ? 'new file' : item.file.status === 'deleted' ? 'deleted'
          : item.file.oldPath ? `renamed from ${textOf(item.file.oldPath)}` : undefined;
        const patch = async () => {
          if (!scope) return '';
          try {
            const { metadata, bytes } = await source.patch(origin, scope, bytesOf(item.path), item.file.oldPath ?? undefined);
            return metadata.withheld ? null : textOf(bytes);
          } catch {
            // Listed without its patch. The reviewer can read it in the folder.
            return '';
          }
        };
        return { path: item.path, note, patch };
      });
      const { input, paths, left } = await reviewInput(files, undefined, stopped);
      if (stopped()) {
        done();
        if (!gone && aiStopped) notify(t('review.ai.stopped'), { tone: 'success' });
        return;
      }
      const help = await ai.run(origin, ask, input, paths, route.key, id);
      if (gone || revision !== started || aiRequest !== id) return done();
      const outcome = aiStopped ? null : help.outcome;
      if (!outcome) {
        done();
        if (gone) return;
        if (aiStopped) notify(t('review.ai.stopped'), { tone: 'success' });
        else notify(help.fallback ?? t('review.ai.unfinished', { tool: route.tool }));
        return;
      }
      if (outcome.kind === 'findings') {
        done((state) => ({ ...state, reviewer: route.tool.replace(/ Code$/, ''), findings: outcome.findings, dismissed: [], readOn: Object.fromEntries(read) }));
        findingAt = -1;
        await tick();
        if (outcome.findings.length) await nextFinding();
      } else {
        done((state) => ({ ...state, walk: outcome.order }));
        await tick();
        if (scroller) scroller.scrollTop = 0;
        kept = undefined;
      }
      if (left.length) notify(t('review.ai.omitted', { ...counted(left.length), reviewer }));
    } catch (error) {
      done();
      if (gone || revision !== started || aiRequest !== id) return;
      notify(t('review.ai.failed', { tool: route.tool, error: error instanceof Error ? error.message : String(error) }));
    }
  }

  onMount(() => {
    // Restore only the file anchor. Diff heights can change as the viewer loads.
    const draftFile = order.find(item => item.path === compose?.path);
    if (draftFile && resume) {
      void jump(draftFile.key);
      return;
    }
    const key = resume?.at;
    if (key && resume?.compact === undefined) {
      if (order.some(item => item.key === key && toRead(item.file))) void jump(key);
      else at = undefined;
      return;
    }
    if (key) {
      const handle = requestAnimationFrame(() => {
        const element = blocks[key]?.element();
        if (element && at === key) toTop(element);
      });
      return () => cancelAnimationFrame(handle);
    }
  });

  /** Leaving the page (another folder, tab or Settings) stops the reviewer: nothing reads on unseen. */
  let gone = false;
  onDestroy(() => {
    gone = true;
    onOutline(originId, undefined);
    if (!isTyped(editing)) drafts.delete(originId);
    places.set(originId, { revision, at, compact, folds: [...chosen] });
    cancelAnimationFrame(frame);
    if (aiRequest !== undefined && aiState?.busy) void stopClaude();
  });

  async function stopClaude() {
    try {
      aiStopped = true;
      if (aiRequest !== undefined) await ai.cancel(aiRequest);
    } catch {
      // The run ends on its own deadline.
    }
  }

  /** "Claude flagged N": the next finding's line, near the top of the page. */
  async function nextFinding() {
    if (!findings.length) return;
    findingAt = (findingAt + 1) % findings.length;
    const { target } = findings[findingAt];
    const item = order.find((entry) => entry.path === target.path);
    if (item) await jump(item.key);
    await tick();
    const y = anchor(target);
    if (y !== undefined && scroller) {
      quietUntil = performance.now() + 250;
      scroller.scrollTop += y - scroller.getBoundingClientRect().top - 140;
      keepPlace();
    }
  }

  /** A kept finding becomes an ordinary note, which the button under the notes sends. */
  async function keepFinding(finding: Finding) {
    const origin = checkoutId;
    const apply = onNotes;
    try {
      const target = findingTarget(finding, deletedPaths.has(finding.path));
      const hash = lineHash(blockOf(target.path)?.lineTextAt(target));
      const note = await notesClient.add(origin, { ...target, hash }, finding.text, 'claude');
      apply(origin, current => [...current, note]);
      if (lit && sameTarget(lit, target)) lit = undefined;
    } catch (error) {
      notify(t('notes.keepFailed', { error: error instanceof Error ? error.message : String(error) }));
    }
  }

  function showMenu(chip: HTMLButtonElement) {
    menuPlace = under(chip, 460);
    menuOpen = true;
    menu.showModal();
    void tick().then(() => menu.querySelector('input')?.focus());
  }

  function choose(key: string) {
    menu.close();
    void jump(key, true);
  }
</script>

<svelte:window onresize={() => { layout += 1; }} />

<div class={['review-page', { reading: unreadNow.length > 0 || hasNotes }]}>
  <div class="page-bar">
    {@render tabs(page.sections.length ? {
      show: showMenu, expanded: menuOpen, current: chipLabel || t('review.menu.generatedFiles'),
      total: order.length, revised: revised.length,
    } : undefined)}
    <span class="grow"></span>
    {#if (aiTool || walkTool) && (unreadNow.length || aiState?.busy)}
      <AiHelp bind:this={aiHelp} reviewTool={aiTool} {walkTool} toRead={unreadNow.length} busy={aiState?.busy} flagged={findings.length}
        total={aiState?.findings?.length ?? 0} reviewed={aiState?.findings !== undefined} walking={Boolean(walk)}
        noticed={aiNoticed} onAsk={(ask) => void askClaude(ask)} onStop={() => void stopClaude()}
        onNext={() => void nextFinding()} onNotice={onAiNotice} />
    {/if}
    {@render actions?.()}
  </div>

  <p class="visually-hidden" role="status">{reading.size ? t('review.file.reading') : ''}</p>
  <div class="page-scroll" id="review-panel" role="tabpanel" aria-labelledby="review-tab-Review" tabindex="-1"
    bind:this={scroller} onscroll={spy} onpointerdown={keepPlace} onkeydown={keepPlace}>
    <div class={['sheet', { one: !hasNotes }]} {@attach (node) => {
      const moved = () => { layout += 1; };
      node.addEventListener('getcontext-layout', moved);
      return () => node.removeEventListener('getcontext-layout', moved);
    }}>
    <div class={['page', { scanning: scan }]} bind:this={pageElement}>
      {@render banner?.()}
      {#if !page.sections.length}
        <div class="blank">
          {#if hasNotes}
            <h2>{t('review.empty.notesTitle')}</h2>
            <p>{t('review.empty.notesText')}</p>
          {:else if page.base}
            <h2>{t('review.empty.baseTitle', { base: page.base })}</h2>
            <p>{t('review.empty.baseText')}</p>
          {:else}
            <h2>{t('review.empty.title')}</h2>
            <p>{t('review.empty.text')}</p>
          {/if}
          {#if !hasNotes}{@render blankActions?.()}{/if}
        </div>
      {/if}
      {#snippet fileBlock(item: Entry)}
        <FileBlock bind:this={blocks[item.key]} {checkoutId} {item} scope={scopeOf(page, item.file)} {revision}
          current={item.key === current?.key} {client} {theme} {colorblind} open={fileOpen(item)} scrollRoot={scroller} {context} {notify}
          onLine={(line, keyboard) => startNote(item.path, line, keyboard)} marks={marks.get(item.path) ?? noMarks}
          onMenu={(at) => showFileMenu(item, at)} onReading={(now) => { if (now) reading.add(item.key); else reading.delete(item.key); }}
          onFold={() => toggleFile(item)} onMark={(reviewed) => void mark(item, reviewed)} />
      {/snippet}
      {#snippet sectionBlock(section: Section)}
        {@const open = sectionOpen(section)}
        {@const complete = sectionDone(section)}
        <h2 class={['sec', { done: complete }]}>
          <button onclick={() => void closeOrOpen(section)} aria-expanded={open}>
            {#if open}<ChevronDown />{:else}<ChevronRight />{/if}
            <span class="title">{section.title}</span>
            <span class="sub">{complete ? t('review.section.reviewed', counted(section.files.length)) : section.sub}</span>
            {#if section.sha}<span class="sha">{section.sha}</span>{/if}
          </button>
          {#if section === list[0] && open && !hasNotes && !scan && !walk && !complete}
            <span class="note-tip">{t('review.noteTip')}</span>
          {/if}
        </h2>
        {#if open}
          {#each section.files as item (item.key)}
            {@render fileBlock(item)}
          {/each}
          {#if section.generated.length}
            {@const genKey = `gen\0${section.key}`}
            {@const genOpen = isOpen(genKey, false, 'generated')}
            <div class="generated-files">
              <button class="mech" onclick={() => fold(genKey, genOpen, 'generated')} aria-expanded={genOpen}
                title={t('review.generated.title')}>
                {#if genOpen}<ChevronDown />{:else}<ChevronRight />{/if}
                <span>{t('review.generated.count', counted(section.generated.length))}</span>
                <span class="names">{intl('ListFormat', { type: 'unit' }, getLocale()).format(section.generated.map((item) => item.name))}</span>
              </button>
              {#if genOpen}
                {#each section.generated as item (item.key)}
                  <FileBlock bind:this={blocks[item.key]} {checkoutId} {item} scope={scopeOf(page, item.file)} {revision}
                    {client} {theme} {colorblind} open plain scrollRoot={scroller} {context} {notify}
                    onMenu={(at) => showFileMenu(item, at)} onReading={(now) => { if (now) reading.add(item.key); else reading.delete(item.key); }}
                    onFold={() => fold(genKey, true, 'generated')} onMark={() => {}} />
                {/each}
              {/if}
            </div>
          {/if}
        {/if}
      {/snippet}
      {#snippet nestedLine()}
        {#if nested}<p class="page-note nested-note" title={nested.all}>{nested.text}</p>{/if}
      {/snippet}
      {#if walk || list[0]?.key !== 'uncommitted'}{@render nestedLine()}{/if}
      {#if walk}
        <div class="walk-head">
          <div>
            <h2><Sparkles aria-hidden="true" /> {t('review.walk.title', { reviewer })}</h2>
            <p>{t('review.walk.text', counted(shown.guided.length))}</p>
          </div>
          <span class="grow"></span>
          <button class="button bordered" onclick={() => onAi(checkoutId, (state) => ({ ...state, walk: undefined }))}>{t('review.walk.back')}</button>
        </div>
        {#each shown.guided as { entry, why, index } (entry.key)}
          <p class="why"><b>{index}</b><span>{why}</span></p>
          {@render fileBlock(entry)}
        {/each}
        {#if shown.rest.length}
          <p class="why rest"><b aria-hidden="true">+</b><span>{t('review.walk.rest', { ...counted(shown.rest.length), reviewer })}</span></p>
          {#each shown.rest as entry (entry.key)}
            {@render fileBlock(entry)}
          {/each}
        {/if}
        {#each shown.others as section (section.key)}
          {@render sectionBlock(section)}
        {/each}
      {:else}
        {#each list as section (section.key)}
          {@render sectionBlock(section)}
          {#if section.key === 'uncommitted'}{@render nestedLine()}{/if}
        {/each}
      {/if}
      {#if page.truncated}
        <p class="page-note">{t('review.truncated')}</p>
      {/if}
      {#if done}
        <div class="blank small" role="status">
          <h2>{shownNotes.length ? t('review.done.feedback') : done.title}</h2>
          <p>{done.text}</p>
        </div>
      {/if}
      {#if nextReview && !hasNotes && (done || !order.length)}
        <div class="next-review">
          <button class="button bordered" onclick={onNextReview} title={nextReview.path} aria-keyshortcuts="Control+Shift+J">
            {t('review.nextReview')} <b>{nextReview.repository} · {nextReview.name}</b><ArrowRight />
          </button>
        </div>
      {/if}
    </div>
    {#if hasNotes}
      <NotesMargin bind:this={margin} notes={shownNotes} {findings} {reviewer} onKeep={(finding) => void keepFinding(finding)}
        onDismiss={(finding) => {
          onAi(checkoutId, (state) => dismiss(state, finding));
          // The card goes from under the pointer, so its line lets go too.
          if (lit && sameTarget(lit, findingTarget(finding, deletedPaths.has(finding.path)))) lit = undefined;
        }} {compose} replaces={editing?.replaces} {route} {layout} {anchor} {sending}
        draft={editing?.text ?? ''} stale={Boolean(editing && editing.revision !== revision)}
        onDraft={(text) => { if (editing) drafts.set(originId, { ...editing, text }); }}
        onAdd={addNote} onCancel={closeNote} onLeave={leaveNote} onEdit={editNote}
        onRemove={removeNote} onSend={sendNotes} prompt={prompt} onLit={(target) => { lit = target; }} />
    {/if}
    </div>
  </div>

  {#if updated !== undefined}
    <div class="refresh-overlay">
      <button class="refresh-button" onclick={onRefresh} aria-keyshortcuts="R">
        <RefreshCw />
        {updated ? t('review.refresh.files', counted(updated)) : t('review.refresh.changes')}
        <kbd>R</kbd>
      </button>
    </div>
  {/if}
</div>

<ActionMenu bind:this={fileMenu} label={menuItem ? t('review.file.actionsFor', { name: menuItem.name }) : t('review.file.actions')}>
  {#snippet children(close)}
    {#if menuItem}
      {@const item = menuItem}
      <button class="menu-item" onclick={() => { close(); void blocks[item.key]?.copyPrompt(); }}><span>{t('review.file.copyPrompt')}</span></button>
      {@render fileActions?.({ item, line: blocks[item.key]?.selectedLine(), close })}
    {/if}
  {/snippet}
</ActionMenu>

<dialog bind:this={menu} class="work-pop wide file-menu" id="file-menu" aria-label={t('review.menu.label')} style={menuPlace}
  onclose={() => { if (!menu.open) menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <ReviewOutline {list} current={current?.key} base={page.base} onChoose={choose}>
      {#snippet actions()}
        {#if destination}
          <button class="next-unread" onclick={() => { menu.close(); goUnread(); }} aria-keyshortcuts="N" title={destination.path}>
            {startHere ? t('review.menu.openUnread') : t('review.menu.nextUnread')} <kbd aria-hidden="true">N</kbd>
          </button>
        {/if}
        {#if !walk && revised.length}
          <button class="revisit" onclick={() => { menu.close(); revisit(); }}>{t('review.menu.revisit', counted(revised.length))}</button>
        {/if}
        {#if !walk && !hasNotes && unreadNow.length && (order.length > 3 || scan)}
          <button aria-pressed={scan} onclick={() => { menu.close(); toggleScan(); }}>
            {scan ? t('review.menu.expand') : t('review.menu.scan')}
          </button>
        {/if}
      {/snippet}
    </ReviewOutline>
  {/if}
</dialog>
