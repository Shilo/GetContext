<script lang="ts">
  import { Check, ChevronDown, ChevronRight, RefreshCw } from '@lucide/svelte';
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import FileBlock from './FileBlock.svelte';
  import NotesMargin from './NotesMargin.svelte';
  import { menuKeys, under } from './menu';
  import { bytesOf, textOf } from '../review-client';
  import type { ReviewClient, ReviewPage } from '../review-client';
  import type { AgentTool } from '../client';
  import { lineKey } from '../diff/viewer';
  import type { LineMark, ViewerLine } from '../diff/viewer';
  import { lineText, promptText, routeFor, sameTarget, sentMessage, targetKey } from '../notes';
  import type { Note, NoteTarget, PromptContext } from '../notes';
  import type { NotesClient } from '../notes-client';
  import { toolLetter } from '../recent-work';
  import {
    chipText, doneMessage, nextUnread, plural, readingOrder, scopeOf, sectionDone, sections, toRead, withState,
  } from '../review-page';
  import type { Entry, Section } from '../review-page';
  import '../review-page.css';
  import '../notes.css';

  let { checkoutId, page, revision, client, theme, colorblind, context, updated, onRefresh, onPage, notify, tabs, actions,
    notes, notesClient, agent, about, onNotes }: {
    checkoutId: string;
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
    onPage: (page: ReviewPage) => void;
    notify: (message: string) => void;
    tabs: Snippet;
    actions?: Snippet;
    /** This checkout's notes; undefined until they are read. */
    notes: readonly Note[] | undefined;
    notesClient: NotesClient;
    /** The tool that made the work, which the notes go to. */
    agent: AgentTool | null;
    /** The repository, branch and folder, for the prompt. */
    about: PromptContext;
    onNotes: (notes: Note[]) => void;
  } = $props();

  // A file is open until it is reviewed, a section until all of its files
  // are, generated files never. A fold the reader chose holds while what it
  // was chosen on holds: a newer read of the page keeps a reviewed file
  // folded, and keeps one the reader unfolded open.
  const chosen = new SvelteMap<string, { open: boolean; on: string }>();
  const blocks: Record<string, ReturnType<typeof FileBlock>> = $state({});
  let scroller = $state<HTMLElement>();
  let menu: HTMLDialogElement;
  let chip: HTMLButtonElement | undefined = $state();
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let at = $state<string>();
  let marking = $state<string>();
  let frame = 0;
  // A jump moves the page itself; the spy leaves the jumped-to file named.
  let quietUntil = 0;

  // Notes on lines: the line a note is being written for, the line whose
  // card is pointed at, and a counter that moves the cards with the page.
  let compose = $state.raw<NoteTarget>();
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
    for (const note of shownNotes) put(note, 'note');
    if (lit) put(lit, 'lit');
    if (compose) put(compose, 'picked');
    return byPath;
  });

  const list = $derived(sections(page));
  const order = $derived(readingOrder(list));
  const done = $derived(doneMessage(page, order));
  const chipLabel = $derived(chipText(order, at));
  const isOpen = (key: string, byDefault: boolean, on: string) => {
    const choice = chosen.get(key);
    return choice?.on === on ? choice.open : byDefault;
  };
  const sectionOn = (section: Section) => sectionDone(section) ? 'done' : 'open';
  const sectionOpen = (section: Section) => isOpen(`sec\0${section.key}`, !sectionDone(section), sectionOn(section));
  const fileOpen = (item: Entry) => isOpen(item.key, item.file.state !== 'seen', item.file.state);

  /** The reader folds or unfolds one thing: a file, a section, or a group of generated files. */
  function fold(key: string, open: boolean, on: string) {
    chosen.set(key, { open: !open, on });
  }
  const foldSection = (section: Section) => fold(`sec\0${section.key}`, sectionOpen(section), sectionOn(section));

  function top(element: Element) {
    return element.getBoundingClientRect().top - (scroller?.getBoundingClientRect().top ?? 0);
  }

  async function jump(key: string, focus = false) {
    const item = order.find((entry) => entry.key === key);
    const section = list.find((entry) => entry.key === item?.section);
    if (section && !sectionOpen(section)) foldSection(section);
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
    marking = item.key;
    try {
      const identity = await blocks[item.key]?.identity() ?? item.file.identity;
      if (!identity) {
        notify('Couldn’t read this version of the file, so it was not marked.');
        return;
      }
      const element = blocks[item.key]?.element();
      const above = element ? top(element) < 0 : false;
      const state = await client.setViewed(checkoutId, identity, reviewed);
      chosen.delete(item.key);
      chosen.delete(`sec\0${item.section}`);
      const next = withState(page, item.section, item.file.path, state, identity);
      onPage(next);
      if (state !== 'seen') return;
      const following = nextUnread(readingOrder(sections(next)), item.key);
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
    if (event.key !== 'j' && event.key !== 'k') return;
    if (document.querySelector('dialog[open]')) return;
    if (event.target instanceof HTMLElement && event.target.closest('input, textarea, select, [contenteditable]')) return;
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
    composeByKeys = keyboard;
    compose = sameTarget(compose, target) ? undefined : target;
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
    const target = compose;
    if (!target) return false;
    try {
      const note = await notesClient.add(checkoutId, target, text);
      onNotes([...shownNotes, note]);
      if (sameTarget(compose, target)) compose = undefined;
      if (composeByKeys) blockOf(target.path)?.focusLines();
      return true;
    } catch (error) {
      notify(`Couldn’t save the note. ${error instanceof Error ? error.message : String(error)}`);
      return false;
    }
  }

  async function removeNote(note: Note) {
    try {
      await notesClient.remove(checkoutId, note.id);
      onNotes(shownNotes.filter((entry) => entry.id !== note.id));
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
  async function sendNotes() {
    if (sending || !shownNotes.length) return;
    sending = true;
    const sent = [...shownNotes];
    try {
      const text = await prompt(sent);
      try {
        await navigator.clipboard.writeText(text);
      } catch {
        notify('Couldn’t copy to the clipboard, so the notes are still here.');
        return;
      }
      let openError: string | undefined;
      if (route.open) {
        try {
          await client.open(checkoutId, route.open);
        } catch (error) {
          openError = error instanceof Error ? error.message : String(error);
        }
      }
      const ids = sent.map((note) => note.id);
      try {
        await notesClient.clear(checkoutId, ids);
        onNotes(shownNotes.filter((note) => !ids.includes(note.id)));
      } catch {
        notify('The notes were copied, but couldn’t be cleared here.');
        return;
      }
      lit = undefined;
      notify(sentMessage(route, sent.length, about.folder, openError));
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

  function showMenu() {
    if (!chip) return;
    menuPlace = under(chip, 460);
    menuOpen = true;
    menu.showModal();
    menu.querySelector<HTMLButtonElement>('[aria-current="true"]')?.focus();
  }

  function choose(key: string) {
    menu.close();
    void jump(key, true);
  }
</script>

<svelte:window onkeydown={keys} onresize={() => { layout += 1; }} />

<div class="review-page">
  <div class="page-bar">
    {@render tabs()}
    {#if order.length}
      <button class="chip quiet file-chip" bind:this={chip} aria-haspopup="dialog" aria-controls="file-menu"
        title="Jump to a file (J and K step through them)" onclick={showMenu}>
        <span>{chipLabel}</span><ChevronDown />
      </button>
    {/if}
    <span class="grow"></span>
    {@render actions?.()}
  </div>

  <div class="page-scroll" id="review-panel" role="tabpanel" aria-labelledby="review-tab-Review" tabindex="-1"
    bind:this={scroller} onscroll={spy}>
    <div class={['sheet', { one: !page.sections.length }]} {@attach (node) => {
      const moved = () => { layout += 1; };
      node.addEventListener('igc-layout', moved);
      return () => node.removeEventListener('igc-layout', moved);
    }}>
    <div class="page" bind:this={pageElement}>
      {#if !page.sections.length}
        <div class="blank">
          {#if page.base}
            <h2>No changes against {page.base}</h2>
            <p>This folder matches its base branch. New work from an agent will show up here.</p>
          {:else}
            <h2>Nothing new here</h2>
            <p>New commits and uncommitted files in this folder will show up here.</p>
          {/if}
        </div>
      {/if}
      {#each list as section (section.key)}
        {@const open = sectionOpen(section)}
        {@const complete = sectionDone(section)}
        <h2 class={['sec', { done: complete }]}>
          <button onclick={() => foldSection(section)} aria-expanded={open}>
            {#if open}<ChevronDown />{:else}<ChevronRight />{/if}
            <span class="title">{section.title}</span>
            <span class="sub">{complete ? `${plural(section.files.length, 'file')} reviewed · ` : ''}{section.sub}</span>
            {#if section.sha}<span class="sha">{section.sha}</span>{/if}
          </button>
        </h2>
        {#if open}
          {#each section.files as item (item.key)}
            <FileBlock bind:this={blocks[item.key]} {checkoutId} {item} scope={scopeOf(page, item.file)} {revision}
              {client} {theme} {colorblind} open={fileOpen(item)} scrollRoot={scroller} {context} {notify}
              onLine={(line, keyboard) => startNote(item.path, line, keyboard)} marks={marks.get(item.path) ?? noMarks}
              onFold={() => fold(item.key, fileOpen(item), item.file.state)} onMark={(reviewed) => mark(item, reviewed)} />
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
      {/each}
      {#if page.truncated}
        <p class="page-note">Only the newest commits are listed. Files from older ones are under “Earlier commits”.</p>
      {/if}
      {#if done}
        <div class="blank small" role="status">
          <h2>{done.title}</h2>
          <p>{done.text}</p>
        </div>
      {/if}
    </div>
    {#if page.sections.length}
      <NotesMargin notes={shownNotes} {compose} {route} letter={toolLetter(agent)} {layout} {anchor} {sending}
        onAdd={addNote} onCancel={() => { const target = compose; compose = undefined; if (target && composeByKeys) blockOf(target.path)?.focusLines(); }}
        onRemove={removeNote} onSend={sendNotes} prompt={() => prompt()} onLit={(target) => { lit = target; }} />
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
    <div class="pop-content">
      <div class="scroll">
        {#each list.filter((section) => section.files.length) as section (section.key)}
          <h2>{section.title}</h2>
          {#each section.files as item (item.key)}
            <button class="menu-item file-row-menu" aria-current={item.key === at ? 'true' : undefined} onclick={() => choose(item.key)}>
              <span class="two">
                <b class={{ read: !toRead(item.file) }}>{item.name}</b>
                <span>{item.directory}{item.file.status === 'added' ? ' · new file' : ''}</span>
              </span>
              {#if item.file.state === 'changedSinceSeen'}<span class="tag">Changed since you read it</span>{/if}
              <span class="tick">{#if item.file.state === 'seen'}<Check />{/if}</span>
            </button>
          {/each}
        {/each}
      </div>
      <p class="hint keys"><kbd>J</kbd> <kbd>K</kbd> next and previous file</p>
    </div>
  {/if}
</dialog>
