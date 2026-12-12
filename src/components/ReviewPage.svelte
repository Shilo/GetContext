<script lang="ts">
  import { ArrowRight, ListTree, ChevronDown, ChevronRight, RefreshCw, Sparkles } from '@lucide/svelte';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { innerWidth } from 'svelte/reactivity/window';
  import type { WorkRow } from '../recent-work';
  import ReviewOutline from './ReviewOutline.svelte';
  import AiHelp from './AiHelp.svelte';
  import FileBlock from './FileBlock.svelte';
  import NotesMargin from './NotesMargin.svelte';
  import { dismiss, findingTarget, openFindings, reviewInput, walkOrder } from '../ai-review';
  import type { AiState, Ask, Finding } from '../ai-review';
  import type { AiReviewClient } from '../ai-review-client';
  import { newRequest } from '../next-step-client';
  import type { RouteInfo } from '../next-step-client';
  import { menuKeys, under } from './menu';
  import { bytesOf, textOf } from '../review-client';
  import type { PageFile, ReviewClient, ReviewPage } from '../review-client';
  import type { AgentTool } from '../client';
  import { lineKey } from '../diff/line';
  import type { LineMark, ViewerLine } from '../diff/viewer';
  import { fromClaude, lineText, promptText, routeFor, sameTarget, sentMessage, targetKey } from '../notes';
  import type { Note, NoteTarget, PromptContext } from '../notes';
  import type { NotesClient } from '../notes-client';
  import { toolLetter } from '../recent-work';
  import {
    chipText, doneMessage, nextUnread, plural, readingOrder, scopeOf, sectionDone, sections, toRead, withState,
  } from '../review-page';
  import type { Entry, Section, ReadingPlace } from '../review-page';
  import '../review-page.css';
  import '../notes.css';
  import '../ai-review.css';

  let { checkoutId, places, drafts, page, revision, client, theme, colorblind, context, updated, onRefresh, onPage, notify, tabs, actions, nextReview, onNextReview,
    notes, notesClient, agent, about, onNotes, ai, aiTool, walkTool, aiState, aiNoticed, onAi, onAiNotice }: {
    checkoutId: string;
    places: Map<string, ReadingPlace>;
    drafts: SvelteMap<string, { target: NoteTarget; text: string; revision: number }>;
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
    notify: (message: string) => void;
    tabs: Snippet;
    nextReview: WorkRow | undefined;
    onNextReview: () => void;
    actions?: Snippet;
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
  const reviewer = $derived(aiState?.reviewer ?? (aiTool ?? walkTool)?.tool.replace(/ Code$/, '') ?? 'AI');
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
  let chip: HTMLButtonElement | undefined = $state();
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let at = $state<string | undefined>(resume?.at);
  let marking = $state<string>();
  let frame = 0;
  // A jump moves the page itself; the spy leaves the jumped-to file named.
  let quietUntil = 0;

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
  const shownNotes = $derived(notes ?? []);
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
  // Choose once per visit. Incoming edits never switch the reading mode.
  let compact = $state(resume?.compact ?? untrack(() => readingOrder(list).filter(item => toRead(item.file)).length > 8));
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
  const versionOf = (file: PageFile) => `${file.source}|${file.status}|${file.identity?.after?.oid ?? ''}`;
  const versions = $derived(new Map(list.flatMap((section) => [...section.files, ...section.generated])
    .map((item) => [item.path, versionOf(item.file)] as const)));
  const deletedPaths = $derived(new Set(list.flatMap((section) => section.files)
    .filter((item) => item.file.status === 'deleted').map((item) => item.path)));
  const findings = $derived(openFindings(aiState, shownNotes, versions)
    .map((finding) => ({ finding, target: findingTarget(finding, deletedPaths.has(finding.path)) })));
  const unreadNow = $derived(order.filter((item) => toRead(item.file)));
  let findingAt = -1;
  const done = $derived(doneMessage(page, order));
  const current = $derived(order.find(item => item.key === at) ?? unreadNow[0] ?? order[0]);
  const hasNotes = $derived(Boolean(shownNotes.length || findings.length || compose));
  const scan = $derived(compact && !walk);
  const chipLabel = $derived(chipText(order, at));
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
    at = undefined;
  }

  /** The reader folds or unfolds one thing: a file, a section, or a group of generated files. */
  function fold(key: string, open: boolean, on: string) {
    chosen.set(key, { open: !open, on });
  }
  const foldSection = (section: Section) => fold(`sec\0${section.key}`, sectionOpen(section), sectionOn(section));

  function top(element: Element) {
    return element.getBoundingClientRect().top - (scroller?.getBoundingClientRect().top ?? 0);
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
    if (!element || !scroller) return;
    quietUntil = performance.now() + 250;
    scroller.scrollTop += top(element);
    if (focus) element.querySelector<HTMLElement>('.fold')?.focus({ preventScroll: true });
  }

  /** Marking folds the file where it stands, and the next unread file moves up under it. */
  async function mark(item: Entry, reviewed: boolean) {
    if (marking || !client.setViewed) return;
    const started = revision;
    const origin = checkoutId;
    const apply = onPage;
    const save = client.setViewed;
    marking = item.key;
    try {
      const identity = await blocks[item.key]?.identity() ?? item.file.identity;
      if (gone || started !== revision) return;
      if (!identity) {
        notify('Couldn’t read this version of the file, so it was not marked.');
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
      if (above && folded && scroller) {
        quietUntil = performance.now() + 250;
        scroller.scrollTop += top(folded);
      }
    } catch {
      notify('Couldn’t save the review mark.');
    } finally {
      marking = undefined;
    }
  }

  /** J and K step through the files the page shows, in order. */
  function keys(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key !== 'j' && event.key !== 'k' && event.key !== 'n') return;
    if (document.querySelector('dialog[open]')) return;
    if (event.target instanceof HTMLElement && event.target.closest('input, textarea, select, [contenteditable]')) return;
    if (event.key === 'n') {
      event.preventDefault();
      goUnread();
      return;
    }
    const wraps = [...(scroller?.querySelectorAll<HTMLElement>('[data-wrap]') ?? [])]
      .filter((element) => !element.closest('.generated-files')).map((element) => element.dataset.wrap ?? '');
    if (!wraps.length) return;
    event.preventDefault();
    const index = at ? wraps.indexOf(at) : -1;
    const next = index < 0 ? (event.key === 'j' ? 0 : wraps.length - 1)
      : Math.max(0, Math.min(wraps.length - 1, index + (event.key === 'j' ? 1 : -1)));
    void jump(wraps[next], true);
  }

  /** The file at the top of the page is the one the file menu names. */
  function spy() {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (!scroller || performance.now() < quietUntil) return;
      const limit = scroller.getBoundingClientRect().top + 2;
      for (const element of scroller.querySelectorAll<HTMLElement>('[data-wrap]')) {
        if (element.closest('.generated-files')) continue;
        if (element.getBoundingClientRect().bottom > limit) {
          at = element.dataset.wrap;
          return;
        }
      }
    });
  }

  /** A click on a line, or Enter on it, starts a note there; a second one lets it go. */
  function startNote(path: string, line: ViewerLine, keyboard = false) {
    const target = { path, side: line.side, line: line.line };
    if (editing?.text.trim()) {
      notify('Add or cancel your current note before choosing another line.');
      return;
    }
    composeByKeys = keyboard;
    if (sameTarget(compose, target)) drafts.delete(originId);
    else drafts.set(originId, { target, text: '', revision });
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
    try {
      const note = await notesClient.add(origin, target, text);
      apply(origin, current => [...current, note]);
      if (drafts.get(origin) === initial) drafts.delete(origin);
      if (gone) return true;
      if (composeByKeys) blockOf(target.path)?.focusLines();
      return true;
    } catch (error) {
      notify(`Couldn’t save the note. ${error instanceof Error ? error.message : String(error)}`);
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
      notify('Couldn’t remove the note.');
    }
  }

  /** The prompt as it will be copied, with each line of code read from the diff now. */
  async function prompt(sent: readonly Note[] = shownNotes): Promise<string> {
    const quotes = new Map<string, string | undefined>();
    for (const path of new Set(sent.map((note) => note.path))) {
      const item = order.find((entry) => entry.path === path)
        ?? list.flatMap((section) => section.generated).find((entry) => entry.path === path);
      const scope = item ? scopeOf(page, item.file) : undefined;
      if (!item || !scope) continue;
      try {
        const response = await client.patch(checkoutId, scope, bytesOf(path), item.file.oldPath ?? undefined);
        const patch = textOf(response.bytes);
        for (const note of sent) if (note.path === path) quotes.set(targetKey(note), lineText(patch, note.side, note.line));
      } catch {
        // The note still goes, without its line of code.
      }
    }
    return promptText(about, sent, quotes, order.map((entry) => entry.path));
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
    const sent = preview?.notes ?? [...shownNotes];
    try {
      const text = preview?.text ?? await prompt(sent);
      if (gone || sent.some(old => !shownNotes.some(note => note.id === old.id))) {
        notify('The notes changed. Check the prompt again.');
        return;
      }
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        notify('Couldn’t copy notes. Notes kept.');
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
        notify(`${sentMessage(destination, sent.length, openError)} Notes kept for retry.`);
        return;
      }
      const ids = sent.map((note) => note.id);
      const result = sentMessage(destination, sent.length, openError);
      try {
        await store.clear(origin, ids);
        apply(origin, current => current.filter((note) => !ids.includes(note.id)));
      } catch {
        notify(`${result} Notes remain in Review.`);
        return;
      }
      lit = undefined;
      notify(result);
    } finally {
      sending = false;
    }
  }

  // The cards follow their lines when files fold, load or change height.
  $effect(() => {
    const element = pageElement;
    if (!element) return;
    const observer = new ResizeObserver(() => { layout += 1; });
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
            return textOf((await source.patch(origin, scope, bytesOf(item.path), item.file.oldPath ?? undefined)).bytes);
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
        if (!gone && aiStopped) notify('Stopped. Nothing was changed.');
        return;
      }
      const help = await ai.run(origin, ask, input, paths, route.key, id);
      if (gone || revision !== started || aiRequest !== id) return done();
      const outcome = aiStopped ? null : help.outcome;
      if (!outcome) {
        done();
        if (gone) return;
        notify(aiStopped ? 'Stopped. Nothing was changed.' : help.fallback ?? `${route.tool} couldn’t finish the review.`);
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
      }
      if (left.length) notify(`${plural(left.length, 'patch', 'patches')} omitted for size. ${reviewer} could read those files in the checkout.`);
    } catch (error) {
      done();
      if (gone || revision !== started || aiRequest !== id) return;
      notify(`${route.tool} couldn’t answer. ${error instanceof Error ? error.message : String(error)}`);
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
        if (!scroller || !element || at !== key) return;
        quietUntil = performance.now() + 250;
        scroller.scrollTop += top(element);
      });
      return () => cancelAnimationFrame(handle);
    }
  });

  /** Leaving the page (another folder, tab or Settings) stops the reviewer: nothing reads on unseen. */
  let gone = false;
  onDestroy(() => {
    gone = true;
    if (!editing?.text.trim()) drafts.delete(originId);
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
    }
  }

  /** A kept finding becomes an ordinary note, which the button under the notes sends. */
  async function keepFinding(finding: Finding) {
    const origin = checkoutId;
    const apply = onNotes;
    try {
      const target = findingTarget(finding, deletedPaths.has(finding.path));
      const note = await notesClient.add(origin, target, finding.text, 'claude');
      apply(origin, current => [...current, note]);
      if (lit && sameTarget(lit, target)) lit = undefined;
    } catch (error) {
      notify(`Couldn’t add it to your notes. ${error instanceof Error ? error.message : String(error)}`);
    }
  }

  function showMenu() {
    if (!chip) return;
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

<svelte:window onkeydown={keys} onresize={() => { layout += 1; }} />

<div class={['review-page', { reading: unreadNow.length > 0 || hasNotes }]}>
  <div class="page-bar">
    {@render tabs()}
    <span class="grow"></span>
    {#if (aiTool || walkTool) && (unreadNow.length || aiState?.busy)}
      <AiHelp reviewTool={aiTool} {walkTool} toRead={unreadNow.length} busy={aiState?.busy} flagged={findings.length}
        total={aiState?.findings?.length ?? 0} reviewed={aiState?.findings !== undefined} walking={Boolean(walk)}
        noticed={aiNoticed} onAsk={(ask) => void askClaude(ask)} onStop={() => void stopClaude()}
        onNext={() => void nextFinding()} onNotice={onAiNotice} />
    {/if}
    {@render actions?.()}
  </div>

  {#if page.sections.length}
    <nav class="reading-bar" aria-label="Changes overview">
      <button class="chip quiet file-chip" bind:this={chip} aria-haspopup="dialog" aria-controls="file-menu"
        title={`Find a changed file · ${chipLabel || 'Generated files'} · J and K step through files`} onclick={showMenu}>
        <ListTree /><span>{(innerWidth.current ?? 0) <= 1120 ? 'Overview' : chipLabel || 'Generated files'}</span><ChevronDown />
      </button>
      {#if order.length}
        <span class="progress-count">
          <progress max={order.length} value={order.length - unreadNow.length} aria-label="Review progress"></progress>
          {order.length - unreadNow.length} of {order.length} reviewed</span>
      {/if}
      <span class="reading-scope" title={page.base ?? undefined}>{page.base ? `Against ${page.base}` : 'Recent changes'}</span>
      <span class="grow"></span>
      {#if !walk && revised.length}
        <button class="revisit" onclick={revisit}>Revisit {plural(revised.length, 'changed file')}</button>
      {/if}
      {#if !walk && !hasNotes && unreadNow.length && (order.length > 3 || scan)}
        <button class="scan-toggle" aria-pressed={scan} onclick={toggleScan}>
          {scan ? 'Expand unread diffs' : 'Scan file names'}
        </button>
      {/if}
      {#if destination}
        <button class="next-unread" onclick={goUnread} aria-keyshortcuts="N" title={`${destination.path} · N`}>
          {startHere ? 'Open unread' : 'Next unread'}<ArrowRight />
        </button>
      {/if}
    </nav>
  {/if}

  <div class="page-scroll" id="review-panel" role="tabpanel" aria-labelledby="review-tab-Review" tabindex="-1"
    bind:this={scroller} onscroll={spy}>
    <div class={['sheet', { one: !hasNotes }]} {@attach (node) => {
      const moved = () => { layout += 1; };
      node.addEventListener('igc-layout', moved);
      return () => node.removeEventListener('igc-layout', moved);
    }}>
    <div class={['page', { scanning: scan }]} bind:this={pageElement}>
      {#if !page.sections.length}
        <div class="blank">
          {#if hasNotes}
            <h2>No changes left in this review</h2>
            <p>Check the file and line references before copying your feedback.</p>
          {:else if page.base}
            <h2>No changes against {page.base}</h2>
            <p>This folder matches its base branch. New work from an agent will show up here.</p>
          {:else}
            <h2>Nothing new here</h2>
            <p>New commits and uncommitted files in this folder will show up here.</p>
          {/if}
        </div>
      {/if}
      {#snippet fileBlock(item: Entry)}
        <FileBlock bind:this={blocks[item.key]} {checkoutId} {item} scope={scopeOf(page, item.file)} {revision}
          current={item.key === current?.key} {client} {theme} {colorblind} open={fileOpen(item)} scrollRoot={scroller} {context} {notify}
          onLine={(line, keyboard) => startNote(item.path, line, keyboard)} marks={marks.get(item.path) ?? noMarks}
          onFold={() => toggleFile(item)} onMark={(reviewed) => mark(item, reviewed)} />
      {/snippet}
      {#snippet sectionBlock(section: Section)}
        {@const open = sectionOpen(section)}
        {@const complete = sectionDone(section)}
        <h2 class={['sec', { done: complete }]}>
          <button onclick={() => foldSection(section)} aria-expanded={open}>
            {#if open}<ChevronDown />{:else}<ChevronRight />{/if}
            <span class="title">{section.title}</span>
            <span class="sub">{complete ? `${plural(section.files.length, 'file')} reviewed` : section.sub}</span>
            {#if section.sha}<span class="sha">{section.sha}</span>{/if}
          </button>
          {#if section === list[0] && open && !hasNotes && !scan && !walk && !complete}
            <span class="note-tip">Click a line to leave a note for {route.tool}.</span>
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
                title="Lockfiles and generated files stay folded and are not counted as files to review">
                {#if genOpen}<ChevronDown />{:else}<ChevronRight />{/if}
                <span>{plural(section.generated.length, 'generated file')}</span>
                <span class="names">{section.generated.map((item) => item.name).join(', ')}</span>
                <span class="show">{genOpen ? 'Hide' : 'Show'}</span>
              </button>
              {#if genOpen}
                {#each section.generated as item (item.key)}
                  <FileBlock bind:this={blocks[item.key]} {checkoutId} {item} scope={scopeOf(page, item.file)} {revision}
                    {client} {theme} {colorblind} open plain scrollRoot={scroller} {context} {notify}
                    onFold={() => fold(genKey, true, 'generated')} onMark={() => {}} />
                {/each}
              {/if}
            </div>
          {/if}
        {/if}
      {/snippet}
      {#if walk}
        <div class="walk-head">
          <div>
            <h2><Sparkles aria-hidden="true" /> {reviewer}’s reading order</h2>
            <p>{plural(shown.guided.length, 'file')} in the order to read them, each after what it depends on. Every file is still on the page.</p>
          </div>
          <span class="grow"></span>
          <button class="button bordered" onclick={() => onAi(checkoutId, (state) => ({ ...state, walk: undefined }))}>Back to commit order</button>
        </div>
        {#each shown.guided as { entry, why, index } (entry.key)}
          <p class="why"><b>{index}</b><span>{why}</span></p>
          {@render fileBlock(entry)}
        {/each}
        {#if shown.rest.length}
          <p class="why rest"><b aria-hidden="true">+</b><span>{shown.rest.length === 1
            ? `${reviewer} didn’t place this file. It is still part of the change.`
            : `${reviewer} didn’t place these ${shown.rest.length} files. They are still part of the change.`}</span></p>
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
        {/each}
      {/if}
      {#if page.truncated}
        <p class="page-note">Only the newest commits are listed. Files from older ones are under “Earlier commits”.</p>
      {/if}
      {#if done}
        <div class="blank small" role="status">
          <h2>{shownNotes.length ? 'Feedback ready to copy' : done.title}</h2>
          <p>{done.text}</p>
        </div>
      {/if}
      {#if nextReview && !hasNotes && (done || !order.length)}
        <div class="next-review">
          <button class="button bordered" onclick={onNextReview} title={nextReview.path} aria-keyshortcuts="Control+Shift+J">
            Next review <b>{nextReview.repository} · {nextReview.name}</b><ArrowRight />
          </button>
        </div>
      {/if}
    </div>
    {#if hasNotes}
      <NotesMargin notes={shownNotes} {findings} {reviewer} onKeep={(finding) => void keepFinding(finding)}
        onDismiss={(finding) => {
          onAi(checkoutId, (state) => dismiss(state, finding));
          // The card goes from under the pointer, so its line lets go too.
          if (lit && sameTarget(lit, findingTarget(finding, deletedPaths.has(finding.path)))) lit = undefined;
        }} {compose} {route} letter={toolLetter(agent)} {layout} {anchor} {sending}
        draft={editing?.text ?? ''} stale={Boolean(editing && editing.revision !== revision)}
        onDraft={(text) => { if (editing) drafts.set(originId, { ...editing, text }); }}
        onAdd={addNote} onCancel={() => { const target = compose; drafts.delete(originId); if (target && composeByKeys) blockOf(target.path)?.focusLines(); }}
        onRemove={removeNote} onSend={sendNotes} prompt={prompt} onLit={(target) => { lit = target; }} />
    {/if}
    </div>
  </div>

  {#if updated !== undefined}
    <div class="refresh-overlay">
      <button class="refresh-button" onclick={onRefresh} aria-keyshortcuts="R">
        <RefreshCw />
        {updated ? `${plural(updated, 'file')} updated` : 'Changes updated'}
        <kbd>R</kbd>
      </button>
    </div>
  {/if}
</div>

<dialog bind:this={menu} class="work-pop wide file-menu" id="file-menu" aria-label="Files in this review" style={menuPlace}
  onclose={() => { menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <ReviewOutline {list} current={current?.key} base={page.base} onChoose={choose} />
  {/if}
</dialog>
