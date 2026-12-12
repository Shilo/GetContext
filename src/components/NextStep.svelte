<script lang="ts">
  import { ArrowUp, Check, ChevronDown, ExternalLink, Sparkles, X } from '@lucide/svelte';
  import { onDestroy } from 'svelte';
  import CommitBox from './CommitBox.svelte';
  import { openMenu, menuKeys } from './menu';
  import type { CheckoutStatus } from '../client';
  import { commitRecovery, groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory } from '../commit-client';
  import type { Step } from '../next-step';
  import { newRequest, noticed, splitDraft, usable } from '../next-step-client';
  import type { Assist, GhState, NextStepClient, PullRequestMemory, RouteInfo } from '../next-step-client';
  import type { ReviewPage } from '../review-client';
  import { plural } from '../review-page';
  import { inStack } from '../message-stack';
  import '../next-step.css';

  let {
    checkoutId, repository, folder, status, page, step, gh, assist, aiNotice, commitClient, client,
    onAnyway, onComplete, onPullRequest, onNotice, notify, last = $bindable(), opened = $bindable(),
  }: {
    checkoutId: string;
    repository: string;
    folder: string;
    status: CheckoutStatus;
    page: ReviewPage;
    /** What the button offers, from the folder's state (see next-step.ts). */
    step: Step;
    gh: GhState | undefined;
    assist: Assist | undefined;
    /** The draft route whose notice (recipient and billing) the user accepted. */
    aiNotice: string | undefined;
    commitClient: CommitClient;
    client: NextStepClient;
    onAnyway: () => void;
    /** A write finished: read the folder again. */
    onComplete: (wrote: 'commit' | 'push' | 'pullRequest') => void;
    /** Read the pull request's state again through gh. */
    onPullRequest: () => void;
    /** Saves the accepted notice; the request waits for it. */
    onNotice: (route: string) => Promise<void>;
    notify: (message: string) => void;
    last?: CommitMemory;
    opened?: PullRequestMemory;
  } = $props();

  let commitBox: ReturnType<typeof CommitBox>;
  let menu: HTMLDialogElement;
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let notice: HTMLDialogElement;
  let upstreamDialog: HTMLDialogElement;
  let pendingAi = $state.raw<{ route: RouteInfo; run: () => void }>();
  /** The AI request in progress, and whether Stop was pressed for it. */
  let request: number | undefined;
  let stopRequested = false;
  let form: HTMLDialogElement;
  let formMode = $state<'create' | 'edit'>('create');
  let formTitle = $state('');
  let formBody = $state('');
  let formError = $state('');
  let busy = $state('');
  let anchor = $state<HTMLElement>();

  const commitRoute = $derived(usable(assist?.commitDraft));
  // Review shows the working tree. A staged version may contain different text.
  const mixedVersions = $derived(groupFiles(status).some(file => file.staged && file.working));
  const prRoute = $derived(usable(assist?.pullRequestDraft));
  const commitTool = $derived(commitRoute?.tool ?? null);
  const prTool = $derived(prRoute?.tool ?? null);
  const why = $derived(assist?.commitDraft?.blocked ?? assist?.reason ?? '');

  function startRequest(): number {
    request = newRequest();
    stopRequested = false;
    return request;
  }

  /** Stop the request in progress. Its answer, if one still arrives, is not used. */
  function stop() {
    stopRequested = true;
    if (request !== undefined) void client.cancelDraft(request);
  }

  /**
   * Set when the user leaves this folder: a draft that arrives later is
   * dropped, so it can never commit or publish in a folder no longer shown.
   */
  let gone = false;
  onDestroy(() => {
    gone = true;
    stop();
  });

  /** Whether a draft for request `id` in `folder` may still be used. */
  const wanted = (id: number, folder: string) => !gone && !stopRequested && request === id && checkoutId === folder;

  function message(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure);
  }

  function showMenu() {
    if (!anchor) return;
    const box = anchor.getBoundingClientRect();
    const width = 340;
    menuPlace = `left:${Math.round(Math.max(8, Math.min(box.right - width, window.innerWidth - width - 8)))}px;top:${Math.round(box.bottom + 6)}px`;
    menuOpen = true;
    openMenu(menu);
  }

  function choose(action: () => void) {
    menu.close();
    action();
  }

  /** The first draft through a route names who gets the input and who pays, once per route. */
  function withNotice(route: RouteInfo, run: () => void) {
    if (noticed(aiNotice, route.key)) {
      run();
      return;
    }
    pendingAi = { route, run };
    notice.showModal();
  }

  async function approveUpstream(branch: string): Promise<boolean> {
    if (status.branch !== branch) return false;
    upstreamDialog.returnValue = '';
    upstreamDialog.showModal();
    const confirmed = await new Promise<boolean>((resolve) => {
      upstreamDialog.addEventListener('close', () => resolve(upstreamDialog.returnValue === 'publish'), { once: true });
    });
    return confirmed && status.branch === branch;
  }

  async function push(head: string | null, branch: string | null): Promise<string | undefined> {
    if (!head || !branch) return 'This folder is on no branch.';
    const needsUpstream = !status.upstream;
    const setUpstream = needsUpstream && await approveUpstream(branch);
    if (needsUpstream && !setUpstream) return 'Publishing was canceled.';
    try {
      await client.push(checkoutId, head, branch, setUpstream);
      onComplete('push');
      return undefined;
    } catch (failure) {
      return message(failure);
    }
  }

  async function commit(thenPush = false) {
    if (busy) return;
    if (step.kind !== 'commit') return;
    if (!commitRoute || mixedVersions) {
      commitBox.start({ push: thenPush, versions: mixedVersions });
      return;
    }
    const route = commitRoute;
    const snapshot = status;
    withNotice(route, () => {
      if (gone) return;
      if (step.kind !== 'commit' || snapshot !== status || route.key !== commitRoute?.key) {
        notify('The checkout or writer changed. Check your files before committing.');
        return;
      }
      void aiCommit(thenPush, route);
    });
  }

  /** The agent CLI writes the message from exactly the files committed, then the app commits. */
  async function aiCommit(thenPush: boolean, route: RouteInfo) {
    // The notice can close after the user left this folder: send nothing.
    if (gone) return;
    const snapshot = status;
    const files = groupFiles(snapshot);
    const id = startRequest();
    const folder = checkoutId;
    busy = 'Writing message…';
    try {
      const preview = await commitClient.prepare(checkoutId, selectionOf(files, files.map((file) => file.path)), snapshot);
      if (!wanted(id, folder)) return;
      const draft = await client.draftCommit(folder, preview.id, route.key, id);
      if (gone || checkoutId !== folder) return;
      if (!draft.text || !wanted(id, folder)) {
        commitBox.start({ push: thenPush, fallback: draft.text ? 'Stopped. Nothing was committed.' : draft.fallback ?? undefined });
        return;
      }
      busy = 'Committing…';
      const outcome = await commitClient.confirm(checkoutId, preview.id, draft.text);
      if (outcome.state !== 'complete') {
        notify(commitRecovery(outcome));
        onComplete('commit');
        return;
      }
      last = { receipt: outcome.receipt, files: preview.files.length, wrote: route.tool, pushed: false, notice: '', canUndo: Boolean(snapshot.head) };
      if (thenPush) {
        busy = 'Pushing…';
        const failed = await push(outcome.receipt.oid, snapshot.branch);
        last = { ...last, ...(failed ? { pushError: failed } : { pushed: true }) };
      }
      onComplete('commit');
    } catch (failure) {
      onComplete('commit');
      // Preparing or committing failed (the files changed, say). Nothing was
      // committed, so the form opens on what is there now.
      if (!gone) {
        busy = '';
        commitBox.start({ push: thenPush, fallback: `${message(failure)} Nothing was committed.` });
      }
    } finally {
      busy = '';
    }
  }

  async function pushOnly(count: number) {
    if (busy) return;
    const head = status.head;
    busy = 'Pushing…';
    const failed = await push(head, status.branch);
    busy = '';
    if (failed) notify(failed);
    else {
      if (last?.receipt?.oid === head && last) {
        last = { ...last, pushed: true };
        if (!last.dismissed) return;
      }
      notify(`Pushed ${plural(count, 'commit')}.`);
    }
  }

  function writeYourself(mode: 'create' | 'edit', title = '', body = '', fallback = '') {
    formMode = mode;
    formTitle = title;
    formBody = body;
    formError = fallback;
    form.showModal();
  }

  /** The newest commit's subject, when the branch has one commit: the title GitHub would suggest. */
  function suggestedTitle(): string {
    const commits = page.sections.filter((section) => section.kind === 'commit');
    return commits.length === 1 && commits[0].kind === 'commit' ? commits[0].commit.subject : '';
  }

  function pullRequest() {
    if (busy) return;
    if (!prRoute) {
      writeYourself('create', suggestedTitle());
      return;
    }
    const route = prRoute;
    withNotice(route, () => void aiPullRequest(route));
  }

  /** The branch a pull request draft describes. Publishing needs it unchanged. */
  interface Target { head: string; branch: string; base: string }

  function currentTarget(): Target | undefined {
    const { head, branch } = status;
    return head && branch && page.base ? { head, branch, base: page.base } : undefined;
  }

  function sameTarget(a: Target | undefined, b: Target | undefined): boolean {
    return Boolean(a && b && a.head === b.head && a.branch === b.branch && a.base === b.base);
  }

  async function aiPullRequest(route: RouteInfo) {
    const target = currentTarget();
    if (gone || !target) return;
    const id = startRequest();
    const folder = checkoutId;
    busy = 'Writing title and description…';
    try {
      const draft = await client.draftPullRequest(folder, route.key, id, target.head);
      if (gone || checkoutId !== folder) return;
      busy = '';
      if (!wanted(id, folder)) {
        writeYourself('create', suggestedTitle(), '', 'Stopped. Nothing was published.');
        return;
      }
      if (!draft.text) {
        writeYourself('create', suggestedTitle(), '', draft.fallback ?? '');
        return;
      }
      const { title, body } = splitDraft(draft.text);
      // The branch moved while the text was written: show it instead of publishing.
      if (!sameTarget(target, currentTarget())) {
        writeYourself('create', title, body, 'The branch changed while the text was written. Check it before opening the pull request.');
        return;
      }
      await create(title, body, route.tool, target);
    } catch (failure) {
      busy = '';
      if (gone || checkoutId !== folder) return;
      writeYourself('create', suggestedTitle(), '', `${message(failure)} Nothing was published.`);
    }
  }

  async function draftIntoForm(route: RouteInfo) {
    const target = currentTarget();
    if (gone || !target) return;
    const id = startRequest();
    const folder = checkoutId;
    busy = 'Writing title and description…';
    formError = '';
    try {
      const draft = await client.draftPullRequest(folder, route.key, id, target.head);
      if (gone || checkoutId !== folder) return;
      if (!wanted(id, folder)) {
        formError = 'Stopped. Your title and description are unchanged.';
        return;
      }
      if (!draft.text) {
        formError = draft.fallback ?? `${route.tool} couldn’t write a draft. You can try again.`;
        return;
      }
      // Another branch or base now: this text describes the old one.
      if (!sameTarget(target, currentTarget())) {
        formError = 'The branch changed while the text was written. Your title and description are unchanged.';
        return;
      }
      const { title, body } = splitDraft(draft.text);
      formTitle = title;
      formBody = body;
    } catch (failure) {
      formError = message(failure);
    } finally {
      busy = '';
    }
  }

  /**
   * Pushes the branch and runs gh pr create. There is no preview first, by the owner's decision.
   * `pinned` is the branch an AI draft describes: nothing is published for any other.
   */
  async function create(title: string, body: string, wrote: string, pinned?: Target): Promise<boolean> {
    const now = currentTarget();
    if (!now || (pinned && !sameTarget(pinned, now))) return false;
    const intended = pinned ?? now;
    const { head, branch, base } = intended;
    const folder = checkoutId;
    const { upstream } = status;
    formError = '';
    busy = 'Opening pull request…';
    try {
      const setUpstream = !upstream && await approveUpstream(branch);
      if (!upstream && !setUpstream) return false;
      // The upstream question waits on the user: check again that nothing moved meanwhile.
      if (gone || checkoutId !== folder) return false;
      if (!sameTarget(intended, currentTarget())) {
        const changed = 'The branch or base changed before publishing. Nothing was published.';
        if (form.open) formError = changed;
        else writeYourself('create', title, body, changed);
        return false;
      }
      const made = await client.createPullRequest(folder, head, branch, base, title, body, setUpstream);
      opened = { pullRequest: made, wrote };
      if (last?.receipt) last = { ...last, pushed: true };
      onComplete('pullRequest');
      onPullRequest();
      return true;
    } catch (failure) {
      formError = message(failure);
      if (!form.open) notify(formError);
      onComplete('push');
      return false;
    } finally {
      busy = '';
    }
  }

  async function submitForm() {
    if (busy || !formTitle.trim()) return;
    if (formMode === 'create') {
      if (await create(formTitle.trim(), formBody, 'You')) form.close();
      return;
    }
    const current = opened?.pullRequest ?? (gh?.gh === 'ready' ? gh.pullRequest : null);
    if (!current) return;
    busy = 'Saving…';
    try {
      const changed = await client.editPullRequest(checkoutId, current.number, formTitle.trim(), formBody);
      opened = { pullRequest: changed, wrote: 'You', edited: true };
      form.close();
      onPullRequest();
    } catch (failure) {
      formError = message(failure);
    } finally {
      busy = '';
    }
  }

  async function openOnGitHub(number: number) {
    try {
      await client.openPullRequest(checkoutId, number);
    } catch (failure) {
      notify(message(failure));
    }
  }
</script>

<span class="next-step" bind:this={anchor}>
  {#if busy}
    <span class="status" role="status"><i class="pulse"></i>{busy}</span>
    {#if busy.startsWith('Writing')}<button class="button" onclick={stop}>Stop</button>{/if}
  {:else if step.kind === 'blocked'}
    <span class="status">{step.text}</span>
  {:else if step.kind === 'writing'}
    <span class="status writing" role="status"><i class="pulse"></i>Files changed just now</span>
    <button class="button bordered" onclick={onAnyway}
      title="Show commit options until the next save or checkout switch">Skip wait</button>
  {:else if step.kind === 'commit'}
    <span class="go">
      <button class="go-main commit-button" onclick={() => commit()}
        title={mixedVersions ? 'Choose between staged and working versions before committing.'
          : commitTool ? `${commitTool} writes the message. You can edit or undo it afterwards.` : why}>
        {mixedVersions ? 'Check versions…' : step.files === 1 ? 'Commit 1 file' : `Commit all ${step.files} files`}
      </button>
      <button class="caret" title="Choose files, write a message, or commit and push"
        aria-haspopup="dialog" aria-expanded={menuOpen} onclick={showMenu}>
        {step.files > 1 ? 'Choose files' : 'Options'}<ChevronDown aria-hidden="true" />
      </button>
    </span>
  {:else if step.kind === 'pullRequest'}
    {#if step.unread}<span class="status warn">{plural(step.unread, 'file')} not reviewed</span>{/if}
    <span class="go">
      <button class="go-main" onclick={pullRequest}
        title={`${step.push ? `Pushes ${plural(step.commits, 'commit')}. ` : ''}${prTool ? `${prTool} writes the title and description.` : 'You write the title and description.'}`}>
        {#if prTool}<Sparkles />{/if} Open pull request
      </button>
      <button class="caret" aria-label="Other ways to do this" aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>
    </span>
  {:else if step.kind === 'push'}
    <span class="go">
      <button class="go-main" onclick={() => pushOnly(step.commits)} title={step.enable ?? 'Pushes this branch to its remote'}>
        <ArrowUp /> Push {plural(step.commits, 'commit')}
      </button>
      {#if step.enable}<button class="caret" aria-label="About pull requests" aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>{/if}
    </span>
  {:else if step.kind === 'open'}
    <span class="status pr-status" title={step.pullRequest.title}>
      {#if step.pullRequest.checks === 'Checks passing'}<Check />{/if}
      PR #{step.pullRequest.number}{step.pullRequest.draft ? ' (draft)' : ''} · {step.pullRequest.checks}
    </span>
    <button class="button bordered" onclick={() => openOnGitHub(step.pullRequest.number)}><ExternalLink /> Open on GitHub</button>
  {/if}
</span>

<CommitBox bind:this={commitBox} {checkoutId} {repository} {folder} {status} client={commitClient} bind:last
  writer={commitRoute} next={client} authorize={withNotice}
  onComplete={() => onComplete('commit')} onPush={push} />

{#if opened && !opened.dismissed}
  <section class="step-message" aria-label="Pull request" {@attach inStack}>
    <p role="status">
      {opened.edited ? 'Updated' : 'Opened'} PR #{opened.pullRequest.number} “<b>{opened.pullRequest.title}</b>”.
      {#if opened.wrote !== 'You'}Drafted by {opened.wrote}.{/if}
    </p>
    <span class="message-actions">
      <button class="text-action" onclick={() => opened && writeYourself('edit', opened.pullRequest.title, opened.pullRequest.body)}>Edit title and description</button>
      {#if step.kind !== 'open' || step.pullRequest.number !== opened.pullRequest.number}
        <button class="text-action" onclick={() => opened && openOnGitHub(opened.pullRequest.number)}>Open on GitHub</button>
      {/if}
      <button class="icon-button" aria-label="Dismiss the pull request message" onclick={() => { if (opened) opened = { ...opened, dismissed: true }; }}><X /></button>
    </span>
  </section>
{/if}

<dialog bind:this={menu} class="work-pop step-menu" aria-label="Other ways to do this" style={menuPlace}
  onclose={() => { if (!menu.open) menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if step.kind === 'commit'}
        <button class="menu-item" onclick={() => choose(() => commitBox.start({ choose: true }))}><span>Choose which files to commit…</span></button>
        <button class="menu-item" onclick={() => choose(() => commitBox.start({ versions: mixedVersions }))}><span>Write the message myself…</span></button>
        <button class="menu-item" onclick={() => choose(() => void commit(true))}><span>{mixedVersions ? 'Check versions and push…' : 'Commit and push'}</span></button>
        <p class="hint">{mixedVersions ? 'Staged and working versions differ. Check which version to include before drafting.' : commitTool ? `${commitTool} writes the message for all files when you use the main button.` : why}</p>
      {:else if step.kind === 'pullRequest'}
        <button class="menu-item" onclick={() => choose(() => void pushOnly(step.commits))}><span>Push only</span></button>
        <button class="menu-item" onclick={() => choose(() => writeYourself('create', suggestedTitle()))}><span>Write the title and description myself…</span></button>
        <p class="hint">
          {step.push ? 'The main button pushes the branch and opens a pull request on' : 'The main button opens a pull request on'} {page.base} with gh.
          {prTool ? `${prTool} writes the title and description.` : ''}
        </p>
      {:else if step.kind === 'push' && step.enable}
        <p class="hint">{step.enable}</p>
      {/if}
    </div>
  {/if}
</dialog>

<dialog bind:this={notice} class="popover step-dialog" aria-labelledby="ai-notice-heading">
  <div class="step-form">
    <h2 id="ai-notice-heading">{pendingAi?.route.tool} writes it</h2>
    <p>The app gives {pendingAi?.route.tool} the selected patch for a commit, or the branch’s commit subjects for a pull request. It goes to {pendingAi?.route.recipient}{pendingAi?.route.model ? ` (${pendingAi.route.model})` : ''}. It’s paid by {pendingAi?.route.billing}.</p>
    <p class="muted">Choose another writer, or turn this off, in Settings › AI.</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pendingAi = undefined; }}>Cancel</button>
      <button class="button primary" onclick={async () => { notice.close(); const action = pendingAi; pendingAi = undefined; if (action) { await onNotice(action.route.key); action.run(); } }}>Continue</button>
    </footer>
  </div>
</dialog>

<dialog bind:this={upstreamDialog} class="popover step-dialog" aria-labelledby="upstream-heading">
  <form class="step-form" method="dialog">
    <h2 id="upstream-heading">Publish {status.branch} and set its upstream?</h2>
    <p>The app pushes this branch and saves its upstream in this repository’s local Git config. Future pushes and pulls will use that upstream.</p>
    <footer>
      <button class="button" value="cancel">Cancel</button>
      <button class="button primary" value="publish">Publish and set upstream</button>
    </footer>
  </form>
</dialog>

<dialog bind:this={form} class="popover step-dialog" aria-labelledby="pr-form-heading"
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <form class="step-form" onsubmit={(event) => { event.preventDefault(); void submitForm(); }}>
    <h2 id="pr-form-heading">{formMode === 'create' ? `Open a pull request on ${page.base}` : 'Edit the pull request'}</h2>
    {#if formMode === 'create'}<p class="muted">The app pushes {status.branch} and opens the pull request with gh.</p>{/if}
    <label>Title <input bind:value={formTitle} maxlength="256" required readonly={Boolean(busy)} /></label>
    <label>Description <textarea bind:value={formBody} rows="8" readonly={Boolean(busy)}></textarea></label>
    {#if formError}<p class="warning-text" role="alert">{formError}</p>{/if}
    <footer>
      {#if busy}<span class="muted" role="status">{busy}</span>{/if}
      {#if formMode === 'create' && prRoute}
        {#if busy.startsWith('Writing')}
          <button class="button" type="button" onclick={stop}>Stop</button>
        {:else}
          <button class="button" type="button" disabled={Boolean(busy)}
            onclick={() => { const route = prRoute; if (route) withNotice(route, () => void draftIntoForm(route)); }}>Generate title and description</button>
        {/if}
      {/if}
      <button class="button" type="button" disabled={Boolean(busy)} onclick={() => form.close()}>Cancel</button>
      <button class="button primary" type="submit" disabled={Boolean(busy) || !formTitle.trim()}>
        {formMode === 'create' ? 'Open pull request' : 'Save'}
      </button>
    </footer>
  </form>
</dialog>
