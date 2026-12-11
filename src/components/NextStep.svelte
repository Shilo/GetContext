<script lang="ts">
  import { ArrowUp, Check, ChevronDown, ExternalLink, Sparkles, X } from '@lucide/svelte';
  import CommitBox from './CommitBox.svelte';
  import { menuKeys } from './menu';
  import type { CheckoutStatus } from '../client';
  import { commitRecovery, groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory } from '../commit-client';
  import type { Step } from '../next-step';
  import { splitDraft } from '../next-step-client';
  import type { Assist, GhState, NextStepClient, PullRequestMemory } from '../next-step-client';
  import type { ReviewPage } from '../review-client';
  import { plural } from '../review-page';
  import { inStack } from '../message-stack';
  import '../next-step.css';

  let {
    checkoutId, status, page, step, gh, assist, aiNotice, commitClient, client,
    onAnyway, onComplete, onPullRequest, onNotice, notify, last = $bindable(), opened = $bindable(),
  }: {
    checkoutId: string;
    status: CheckoutStatus;
    page: ReviewPage;
    /** What the button offers, from the folder's state (see next-step.ts). */
    step: Step;
    gh: GhState | undefined;
    assist: Assist | undefined;
    /** The agent CLI the user was already told gets the diff. */
    aiNotice: string | undefined;
    commitClient: CommitClient;
    client: NextStepClient;
    onAnyway: () => void;
    /** A write finished: read the folder again. */
    onComplete: (wrote: 'commit' | 'push' | 'pullRequest') => void;
    /** Read the pull request's state again through gh. */
    onPullRequest: () => void;
    onNotice: (tool: string) => void;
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
  let pendingAi = $state.raw<{ tool: string; run: () => void }>();
  let form: HTMLDialogElement;
  let formMode = $state<'create' | 'edit'>('create');
  let formTitle = $state('');
  let formBody = $state('');
  let formError = $state('');
  let busy = $state('');
  let anchor = $state<HTMLElement>();

  const commitTool = $derived(assist?.commitDraft ?? null);
  const prTool = $derived(assist?.pullRequestDraft ?? null);
  const why = $derived(assist?.reason ?? '');

  function message(failure: unknown): string {
    return failure instanceof Error ? failure.message : String(failure);
  }

  function showMenu() {
    if (!anchor) return;
    const box = anchor.getBoundingClientRect();
    const width = 340;
    menuPlace = `left:${Math.round(Math.max(8, Math.min(box.right - width, window.innerWidth - width - 8)))}px;top:${Math.round(box.bottom + 6)}px`;
    menuOpen = true;
    menu.showModal();
    menu.querySelector<HTMLButtonElement>('button')?.focus();
  }

  function choose(action: () => void) {
    menu.close();
    action();
  }

  /** The first draft names the tool that gets the diff, once. */
  function withNotice(tool: string, run: () => void) {
    if (aiNotice === tool) {
      run();
      return;
    }
    pendingAi = { tool, run };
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
    if (!commitTool) {
      commitBox.start({ push: thenPush });
      return;
    }
    withNotice(commitTool, () => void aiCommit(thenPush));
  }

  /** The agent CLI writes the message from exactly the files committed, then the app commits. */
  async function aiCommit(thenPush: boolean) {
    const snapshot = status;
    const files = groupFiles(snapshot);
    busy = 'Writing message…';
    try {
      const preview = await commitClient.prepare(checkoutId, selectionOf(files, files.map((file) => file.path)), snapshot);
      const draft = await client.draftCommit(checkoutId, preview.id);
      if (!draft.text) {
        commitBox.start({ push: thenPush, fallback: draft.fallback ?? undefined });
        return;
      }
      busy = 'Committing…';
      const outcome = await commitClient.confirm(checkoutId, preview.id, draft.text);
      if (outcome.state !== 'complete') {
        notify(commitRecovery(outcome));
        onComplete('commit');
        return;
      }
      last = { receipt: outcome.receipt, files: preview.files.length, wrote: commitTool ?? 'You', pushed: false, notice: '', canUndo: Boolean(snapshot.head) };
      if (thenPush) {
        busy = 'Pushing…';
        const failed = await push(outcome.receipt.oid, snapshot.branch);
        last = { ...last, ...(failed ? { pushError: failed } : { pushed: true }) };
      }
      onComplete('commit');
    } catch (failure) {
      notify(message(failure));
      onComplete('commit');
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
    if (!prTool) {
      writeYourself('create', suggestedTitle());
      return;
    }
    withNotice(prTool, () => void aiPullRequest());
  }

  async function aiPullRequest() {
    busy = 'Writing title and description…';
    try {
      const draft = await client.draftPullRequest(checkoutId);
      busy = '';
      if (!draft.text) {
        writeYourself('create', suggestedTitle(), '', draft.fallback ?? '');
        return;
      }
      const { title, body } = splitDraft(draft.text);
      await create(title, body, prTool ?? 'You');
    } catch (failure) {
      busy = '';
      notify(message(failure));
    }
  }

  async function draftIntoForm() {
    busy = 'Writing title and description…';
    formError = '';
    try {
      const draft = await client.draftPullRequest(checkoutId);
      if (!draft.text) {
        formError = draft.fallback ?? 'Claude Code couldn’t write a draft. You can try again.';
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

  /** Pushes the branch and runs gh pr create. There is no preview first, by the owner's decision. */
  async function create(title: string, body: string, wrote: string): Promise<boolean> {
    const { head, branch, upstream } = status;
    const base = page.base;
    if (!head || !branch || !base) return false;
    formError = '';
    busy = 'Opening pull request…';
    try {
      const setUpstream = !upstream && await approveUpstream(branch);
      if (!upstream && !setUpstream) return false;
      const made = await client.createPullRequest(checkoutId, head, branch, base, title, body, setUpstream);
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
    {#if busy.startsWith('Writing')}<button class="button" onclick={() => void client.cancelDraft()}>Stop</button>{/if}
  {:else if step.kind === 'blocked'}
    <span class="status">{step.text}</span>
  {:else if step.kind === 'writing'}
    <span class="status writing" role="status"><i class="pulse"></i>{step.tool} is still writing</span>
    <button class="button bordered" onclick={onAnyway}
      title={`Commit what is there now, without waiting for ${step.tool} to stop`}>Commit anyway</button>
  {:else if step.kind === 'commit'}
    <span class="go">
      <button class="go-main commit-button" onclick={() => commit()}
        title={commitTool ? `${commitTool} writes the message. You can edit or undo it afterwards.` : why}>
        {#if commitTool}<Sparkles />{/if} Commit {plural(step.files, 'file')}
      </button>
      <button class="caret" aria-label="Other ways to commit" aria-haspopup="menu" onclick={showMenu}><ChevronDown /></button>
    </span>
  {:else if step.kind === 'pullRequest'}
    {#if step.unread}<span class="status warn">{plural(step.unread, 'file')} not reviewed</span>{/if}
    <span class="go">
      <button class="go-main" onclick={pullRequest}
        title={`${step.push ? `Pushes ${plural(step.commits, 'commit')}. ` : ''}${prTool ? `${prTool} writes the title and description.` : 'You write the title and description.'}`}>
        {#if prTool}<Sparkles />{/if} Open pull request
      </button>
      <button class="caret" aria-label="Other ways to do this" aria-haspopup="menu" onclick={showMenu}><ChevronDown /></button>
    </span>
  {:else if step.kind === 'push'}
    <span class="go">
      <button class="go-main" onclick={() => pushOnly(step.commits)} title={step.enable ?? 'Pushes this branch to its remote'}>
        <ArrowUp /> Push {plural(step.commits, 'commit')}
      </button>
      {#if step.enable}<button class="caret" aria-label="About pull requests" aria-haspopup="menu" onclick={showMenu}><ChevronDown /></button>{/if}
    </span>
  {:else if step.kind === 'open'}
    <span class="status pr-status" title={step.pullRequest.title}>
      {#if step.pullRequest.checks === 'Checks passing'}<Check />{/if}
      PR #{step.pullRequest.number}{step.pullRequest.draft ? ' (draft)' : ''} · {step.pullRequest.checks}
    </span>
    <button class="button bordered" onclick={() => openOnGitHub(step.pullRequest.number)}><ExternalLink /> Open on GitHub</button>
  {/if}
</span>

<CommitBox bind:this={commitBox} {checkoutId} {status} client={commitClient} bind:last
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
  onclose={() => { menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if step.kind === 'commit'}
        <button class="menu-item" onclick={() => choose(() => void commit(true))}><span>Commit and push</span></button>
        <button class="menu-item" onclick={() => choose(() => commitBox.start())}><span>Write the message myself…</span></button>
        <button class="menu-item" onclick={() => choose(() => commitBox.start({ choose: true }))}><span>Choose which files to commit…</span></button>
        <p class="hint">{commitTool ? `The main button lets ${commitTool} write the message. You can edit or undo it afterwards.` : why}</p>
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
    <h2 id="ai-notice-heading">{pendingAi?.tool} writes it</h2>
    <p>The app gives {pendingAi?.tool} the selected patch for a commit or branch commit subjects for a pull request. Claude Code sends that input to its service through your Claude subscription.</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pendingAi = undefined; }}>Cancel</button>
      <button class="button primary" onclick={() => { notice.close(); const action = pendingAi; pendingAi = undefined; if (action) { onNotice(action.tool); action.run(); } }}>Continue</button>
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
      {#if formMode === 'create' && prTool}
        {#if busy.startsWith('Writing')}
          <button class="button" type="button" onclick={() => void client.cancelDraft()}>Stop</button>
        {:else}
          <button class="button" type="button" disabled={Boolean(busy)}
            onclick={() => withNotice(prTool, () => void draftIntoForm())}>Generate title and description</button>
        {/if}
      {/if}
      <button class="button" type="button" disabled={Boolean(busy)} onclick={() => form.close()}>Cancel</button>
      <button class="button primary" type="submit" disabled={Boolean(busy) || !formTitle.trim()}>
        {formMode === 'create' ? 'Open pull request' : 'Save'}
      </button>
    </footer>
  </form>
</dialog>
