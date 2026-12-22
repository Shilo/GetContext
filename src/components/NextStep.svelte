<script lang="ts">
  import { ArrowUp, Check, ChevronDown, ExternalLink, Sparkles, X } from '@lucide/svelte';
  import { onDestroy } from 'svelte';
  import CommitBox from './CommitBox.svelte';
  import { openMenu, menuKeys } from './menu';
  import type { CheckoutStatus } from '../client';
  import { groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory } from '../commit-client';
  import type { Step } from '../next-step';
  import { newRequest, noticed, splitDraft, usable } from '../next-step-client';
  import type { Assist, GhState, NextStepClient, PullRequestMemory, RouteInfo } from '../next-step-client';
  import { textOf } from '../review-client';
  import type { ReviewPage } from '../review-client';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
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
  /** What is running now, as the key of its status line. */
  let busy = $state<WhisperKey | ''>('');
  /** An AI draft is being written: Stop is offered. */
  const writing = $derived(busy === 'next.writingMessage' || busy === 'next.writingPullRequest');
  let anchor = $state<HTMLElement>();

  const commitRoute = $derived(usable(assist?.commitDraft));
  // Review shows the working tree. A staged version may contain different text.
  const mixedVersions = $derived(groupFiles(status).some(file => file.staged && file.working));
  const reviewed = $derived(page.sections.flatMap((section) => section.kind === 'uncommitted'
    ? section.files.filter((file) => file.state === 'seen').map((file) => textOf(file.path)) : []));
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
    if (!head || !branch) return t('next.noBranch');
    const needsUpstream = !status.upstream;
    const setUpstream = needsUpstream && await approveUpstream(branch);
    if (needsUpstream && !setUpstream) return t('next.publishCanceled');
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
        notify(t('next.writerChanged'));
        return;
      }
      void aiCommit(thenPush, route);
    });
  }

  /** The agent CLI writes the message from exactly the files committed, then the app commits. */
  async function aiCommit(thenPush: boolean, route: RouteInfo) {
    // The notice can close after the user left this folder: send nothing.
    if (gone || commitBox.isBusy()) return;
    const snapshot = status;
    const files = groupFiles(snapshot);
    const id = startRequest();
    const folder = checkoutId;
    busy = 'next.writingMessage';
    try {
      const preview = await commitClient.prepare(checkoutId, selectionOf(files, files.map((file) => file.path)), snapshot);
      if (!wanted(id, folder)) return;
      // Something needs the user first: send nothing, and let the form say what.
      if (preview.id === null || preview.identity) {
        commitBox.start({ push: thenPush });
        return;
      }
      const draft = await client.draftCommit(folder, preview.id, route.key, id);
      if (gone || checkoutId !== folder) return;
      if (!draft.text || !wanted(id, folder)) {
        commitBox.start({ push: thenPush, fallback: draft.text ? t('next.stoppedCommit') : draft.fallback ?? undefined });
        return;
      }
      busy = 'next.committing';
      // The form keeps the message and says why when this doesn't end in a commit.
      await commitBox.commitDrafted(preview, draft.text, snapshot, route.tool, thenPush ? () => { busy = 'next.pushing'; } : undefined);
    } catch (failure) {
      // Preparing or drafting failed (the files changed, say). Nothing was
      // committed, so the form opens on what is there now.
      if (!gone) {
        onComplete('commit');
        commitBox.start({ push: thenPush, fallback: t('next.failedCommit', { error: message(failure) }) });
      }
    } finally {
      busy = '';
    }
  }

  async function pushOnly(count: number) {
    if (busy) return;
    const head = status.head;
    busy = 'next.pushing';
    const failed = await push(head, status.branch);
    busy = '';
    if (failed) notify(failed);
    else {
      if (last?.receipt?.oid === head && last) {
        last = { ...last, pushed: true };
        if (!last.dismissed) return;
      }
      notify(t('next.pushed', { count, n: formatNumber(count) }));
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
    busy = 'next.writingPullRequest';
    try {
      const draft = await client.draftPullRequest(folder, route.key, id, target.head);
      if (gone || checkoutId !== folder) return;
      busy = '';
      if (!wanted(id, folder)) {
        writeYourself('create', suggestedTitle(), '', t('next.stoppedPublish'));
        return;
      }
      if (!draft.text) {
        writeYourself('create', suggestedTitle(), '', draft.fallback ?? '');
        return;
      }
      const { title, body } = splitDraft(draft.text);
      // The branch moved while the text was written: show it instead of publishing.
      if (!sameTarget(target, currentTarget())) {
        writeYourself('create', title, body, t('next.branchChangedCheck'));
        return;
      }
      await create(title, body, route.tool, target);
    } catch (failure) {
      busy = '';
      if (gone || checkoutId !== folder) return;
      writeYourself('create', suggestedTitle(), '', t('next.failedPublish', { error: message(failure) }));
    }
  }

  async function draftIntoForm(route: RouteInfo) {
    const target = currentTarget();
    if (gone || !target) return;
    const id = startRequest();
    const folder = checkoutId;
    busy = 'next.writingPullRequest';
    formError = '';
    try {
      const draft = await client.draftPullRequest(folder, route.key, id, target.head);
      if (gone || checkoutId !== folder) return;
      if (!wanted(id, folder)) {
        formError = t('next.stoppedUnchanged');
        return;
      }
      if (!draft.text) {
        formError = draft.fallback ?? t('next.draftFailed', { tool: route.tool });
        return;
      }
      // Another branch or base now: this text describes the old one.
      if (!sameTarget(target, currentTarget())) {
        formError = t('next.branchChangedUnchanged');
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
    busy = 'next.openingPullRequest';
    try {
      const setUpstream = !upstream && await approveUpstream(branch);
      if (!upstream && !setUpstream) return false;
      // The upstream question waits on the user: check again that nothing moved meanwhile.
      if (gone || checkoutId !== folder) return false;
      if (!sameTarget(intended, currentTarget())) {
        const changed = t('next.targetChanged');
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
    busy = 'next.saving';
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
    <span class="status" role="status"><i class="pulse"></i>{t(busy)}</span>
    {#if writing}<button class="button" onclick={stop}>{t('next.stop')}</button>{/if}
  {:else if step.kind === 'blocked'}
    <span class="status">{step.text}</span>
  {:else if step.kind === 'writing'}
    <span class="status writing" role="status"><i class="pulse"></i>{t('next.filesChanged')}</span>
    <button class="button bordered" onclick={onAnyway}
      title={t('next.skipWaitHint')}>{t('next.skipWait')}</button>
  {:else if step.kind === 'commit'}
    {@const n = formatNumber(step.files)}
    <span class="go">
      <button class="go-main commit-button" onclick={() => commit()}
        title={mixedVersions ? t('next.chooseVersions')
          : commitTool ? t('next.commitToolWrites', { tool: commitTool }) : why}>
        {mixedVersions ? t('next.checkVersions') : t('next.commitAll', { count: step.files, n })}
      </button>
      <button class="caret" aria-label={t('next.commitOptions')} title={t('next.commitOptionsHint')}
        aria-haspopup="dialog" aria-expanded={menuOpen} onclick={showMenu}>
        <ChevronDown aria-hidden="true" />
      </button>
    </span>
  {:else if step.kind === 'pullRequest'}
    {@const commits = { count: step.commits, n: formatNumber(step.commits) }}
    {#if step.unread}<span class="status warn">{t('next.notReviewed', { count: step.unread, n: formatNumber(step.unread) })}</span>{/if}
    <span class="go">
      <button class="go-main" onclick={pullRequest}
        title={step.push
          ? prTool ? t('next.pushesToolWrites', { ...commits, tool: prTool }) : t('next.pushesYouWrite', commits)
          : prTool ? t('next.toolWritesPullRequest', { tool: prTool }) : t('next.youWritePullRequest')}>
        {#if prTool}<Sparkles />{/if} {t('next.openPullRequest')}
      </button>
      <button class="caret" aria-label={t('next.otherWays')} aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>
    </span>
  {:else if step.kind === 'push'}
    <span class="go">
      <button class="go-main" onclick={() => pushOnly(step.commits)} title={step.enable ? t(step.enable) : t('next.pushHint')}>
        <ArrowUp /> {t('next.pushCommits', { count: step.commits, n: formatNumber(step.commits) })}
      </button>
      {#if step.enable}<button class="caret" aria-label={t('next.aboutPullRequests')} aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>{/if}
    </span>
  {:else if step.kind === 'open'}
    {@const pr = step.pullRequest}
    <span class="status pr-status" title={pr.title}>
      {#if pr.checks === 'Checks passing'}<Check />{/if}
      {pr.draft ? t('next.prStatusDraft', { number: pr.number, checks: pr.checks }) : t('next.prStatus', { number: pr.number, checks: pr.checks })}
    </span>
    <button class="button bordered" onclick={() => openOnGitHub(step.pullRequest.number)}><ExternalLink /> {t('next.openOnGitHub')}</button>
  {/if}
</span>

<CommitBox bind:this={commitBox} {checkoutId} {repository} {folder} {status} client={commitClient} bind:last
  writer={commitRoute} next={client} authorize={withNotice} {notify} {reviewed}
  onComplete={() => onComplete('commit')} onPush={push} />

{#if opened && !opened.dismissed}
  {@const vars = { number: opened.pullRequest.number, title: '{title}' }}
  {@const [before, after = ''] = (opened.edited ? t('next.prUpdated', vars) : t('next.prOpened', vars)).split('{title}')}
  <section class="step-message" aria-label={t('next.pullRequest')} {@attach inStack}>
    <!-- The title is bold inside the sentence, so the sentence is split where it goes. -->
    <p role="status">
      {before}<b>{opened.pullRequest.title}</b>{after}
      {#if opened.wrote !== 'You'}{t('next.draftedBy', { tool: opened.wrote })}{/if}
    </p>
    <span class="message-actions">
      <button class="text-action" onclick={() => opened && writeYourself('edit', opened.pullRequest.title, opened.pullRequest.body)}>{t('next.editPullRequest')}</button>
      {#if step.kind !== 'open' || step.pullRequest.number !== opened.pullRequest.number}
        <button class="text-action" onclick={() => opened && openOnGitHub(opened.pullRequest.number)}>{t('next.openOnGitHub')}</button>
      {/if}
      <button class="icon-button" aria-label={t('next.dismissPullRequest')} onclick={() => { if (opened) opened = { ...opened, dismissed: true }; }}><X /></button>
    </span>
  </section>
{/if}

<dialog bind:this={menu} class="work-pop step-menu" aria-label={t('next.otherWays')} style={menuPlace}
  onclose={() => { if (!menu.open) menuOpen = false; }} onkeydown={(event) => menuKeys(event, menu)}
  onclick={(event) => { if (event.target === menu) menu.close(); }}>
  {#if menuOpen}
    <div class="pop-content">
      {#if step.kind === 'commit'}
        <button class="menu-item" onclick={() => choose(() => commitBox.start({ choose: true }))}><span>{t('next.chooseFiles')}</span></button>
        <button class="menu-item" onclick={() => choose(() => commitBox.start({ versions: mixedVersions }))}><span>{t('next.writeMessageMyself')}</span></button>
        <button class="menu-item" onclick={() => choose(() => void commit(true))}><span>{mixedVersions ? t('next.checkVersionsAndPush') : t('next.commitAndPush')}</span></button>
        <p class="hint">{mixedVersions ? t('next.versionsDiffer') : commitTool ? t('next.commitToolHint', { tool: commitTool }) : why}</p>
      {:else if step.kind === 'pullRequest'}
        <button class="menu-item" onclick={() => choose(() => void pushOnly(step.commits))}><span>{t('next.pushOnly')}</span></button>
        <button class="menu-item" onclick={() => choose(() => writeYourself('create', suggestedTitle()))}><span>{t('next.writePullRequestMyself')}</span></button>
        <p class="hint">
          {step.push ? t('next.mainButtonPushes', { base: page.base ?? '' }) : t('next.mainButtonOpens', { base: page.base ?? '' })}
          {prTool ? t('next.toolWritesPullRequest', { tool: prTool }) : ''}
        </p>
      {:else if step.kind === 'push' && step.enable}
        <p class="hint">{t(step.enable)}</p>
      {/if}
    </div>
  {/if}
</dialog>

<dialog bind:this={notice} class="popover step-dialog" aria-labelledby="ai-notice-heading">
  <div class="step-form">
    {#if pendingAi}
      {@const route = pendingAi.route}
      <h2 id="ai-notice-heading">{t('next.writesIt', { tool: route.tool })}</h2>
      <p>{route.model
        ? t('next.noticeModel', { tool: route.tool, recipient: route.recipient, model: route.model, billing: route.billing })
        : t('next.notice', { tool: route.tool, recipient: route.recipient, billing: route.billing })}</p>
    {/if}
    <p class="muted">{t('next.noticeSettings')}</p>
    <footer>
      <button class="button" onclick={() => { notice.close(); pendingAi = undefined; }}>{t('next.cancel')}</button>
      <button class="button primary" onclick={async () => { notice.close(); const action = pendingAi; pendingAi = undefined; if (action) { await onNotice(action.route.key); action.run(); } }}>{t('next.continue')}</button>
    </footer>
  </div>
</dialog>

<dialog bind:this={upstreamDialog} class="popover step-dialog" aria-labelledby="upstream-heading">
  <form class="step-form" method="dialog">
    <h2 id="upstream-heading">{t('next.publishHeading', { branch: status.branch ?? '' })}</h2>
    <p>{t('next.publishBody')}</p>
    <footer>
      <button class="button" value="cancel">{t('next.cancel')}</button>
      <button class="button primary" value="publish">{t('next.publish')}</button>
    </footer>
  </form>
</dialog>

<dialog bind:this={form} class="popover step-dialog" aria-labelledby="pr-form-heading"
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <form class="step-form" onsubmit={(event) => { event.preventDefault(); void submitForm(); }}>
    <h2 id="pr-form-heading">{formMode === 'create' ? t('next.formHeading', { base: page.base ?? '' }) : t('next.editHeading')}</h2>
    {#if formMode === 'create'}<p class="muted">{t('next.formHint', { branch: status.branch ?? '' })}</p>{/if}
    <label>{t('next.titleLabel')} <input bind:value={formTitle} maxlength="256" required readonly={Boolean(busy)} /></label>
    <label>{t('next.descriptionLabel')} <textarea bind:value={formBody} rows="8" readonly={Boolean(busy)}></textarea></label>
    {#if formError}<p class="warning-text" role="alert">{formError}</p>{/if}
    <footer>
      {#if busy}<span class="muted" role="status">{t(busy)}</span>{/if}
      {#if formMode === 'create' && prRoute}
        {#if writing}
          <button class="button" type="button" onclick={stop}>{t('next.stop')}</button>
        {:else}
          <button class="button" type="button" disabled={Boolean(busy)}
            onclick={() => { const route = prRoute; if (route) withNotice(route, () => void draftIntoForm(route)); }}>{t('next.generatePullRequest')}</button>
        {/if}
      {/if}
      <button class="button" type="button" disabled={Boolean(busy)} onclick={() => form.close()}>{t('next.cancel')}</button>
      <button class="button primary" type="submit" disabled={Boolean(busy) || !formTitle.trim()}>
        {formMode === 'create' ? t('next.openPullRequest') : t('next.save')}
      </button>
    </footer>
  </form>
</dialog>
