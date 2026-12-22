<script lang="ts">
  import { ArrowUp, Check, ChevronDown, ExternalLink, GitMerge, Sparkles, X } from '../icons';
  import { onDestroy } from 'svelte';
  import type { Snippet } from 'svelte';
  import CommitBox from './CommitBox.svelte';
  import { openMenu, menuKeys } from './menu';
  import type { CheckoutStatus, GitOperation } from '../client';
  import { groupFiles, selectionOf } from '../commit-client';
  import type { CommitClient, CommitMemory } from '../commit-client';
  import type { Step } from '../next-step';
  import { useActions } from '../actions.svelte';
  import type { Drafts } from '../drafts.svelte';
  import type { Notify } from '../notices.svelte';
  import type { WriteRunner } from '../write-runner.svelte';
  import { newRequest, noticed, sameText, splitDraft, usable, withTemplate } from '../next-step-client';
  import type { Assist, GhState, NextStepClient, PullRequest, PullRequestMemory, RouteInfo } from '../next-step-client';
  import { divergedText, textOf } from '../review-client';
  import type { ReviewPage } from '../review-client';
  import { formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import { inStack } from '../message-stack';
  import '../next-step.css';

  let {
    checkoutId, repository, folder, status, page, step, gh, assist, aiNotice, commitClient, client,
    drafts, writes, updated, onRefresh, onAnyway, onComplete, onPullRequest, onNotice, notify,
    approveUpstream, onDiverged, onCreateBranch, onPublishRepository, onCleanup, operation, folderMenu, mergeMenu,
    last = $bindable(), opened = $bindable(),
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
    /** Unsent pull request text, kept while the app runs. */
    drafts: Drafts;
    /** Runs pushes, so one checkout never gets two at once. The header shows their progress. */
    writes: WriteRunner;
    /** Files changed that the page does not show yet: nothing is committed before they are seen. */
    updated: number | undefined;
    onRefresh: () => void;
    onAnyway: () => void;
    /** A write finished: read the folder again. */
    onComplete: (wrote: 'commit' | 'push' | 'pullRequest') => void;
    /** Read the pull request's state again through gh. */
    onPullRequest: () => void;
    /** Saves the accepted notice; the request waits for it. */
    onNotice: (route: string) => Promise<void>;
    notify: Notify;
    /** Asks before a branch is published and linked to its remote branch. */
    approveUpstream: (status: CheckoutStatus) => Promise<boolean>;
    /** Opens the choice between merging the remote and replacing it. */
    onDiverged: () => void;
    /** Opens "Create branch…" for work on no branch. Without it, the step only says what is wrong. */
    onCreateBranch?: () => void;
    /** Opens "Publish to GitHub…" for a repository without a remote. */
    onPublishRepository?: () => void;
    /** Opens cleanup, for a linked folder whose pull request is merged. */
    onCleanup?: () => void;
    /** Replaces the plain sentence while Git is mid-merge or files are in conflict. */
    operation?: Snippet<[{ operation: GitOperation | null; conflicts: number }]>;
    /**
     * More entries at the end of the commit arrow's menu, as `button.menu-item`:
     * things to do with the folder's changes other than committing them all.
     * Call the argument to close the menu first.
     */
    folderMenu?: Snippet<[() => void]>;
    /** The same, about the branch: shown wherever its commits are pushed or published, too. */
    mergeMenu?: Snippet<[() => void]>;
    last?: CommitMemory;
    opened?: PullRequestMemory;
  } = $props();

  type Of<Kind extends Step['kind']> = Extract<Step, { kind: Kind }>;

  let commitBox: ReturnType<typeof CommitBox>;
  let menu: HTMLDialogElement;
  let menuPlace = $state('');
  let menuOpen = $state(false);
  let notice: HTMLDialogElement;
  let pendingAi = $state.raw<{ route: RouteInfo; run: () => void }>();
  /** The AI request in progress, and whether Stop was pressed for it. */
  let request: number | undefined;
  let stopRequested = false;
  let form: HTMLDialogElement;
  let formMode = $state<'create' | 'edit'>('create');
  let formTitle = $state('');
  let formBody = $state('');
  let formError = $state('');
  /** Open the pull request as a draft. */
  let formDraft = $state(false);
  /** The template the app filled in. On its own it is not worth keeping. */
  let formTemplate = '';
  /** What the open form is about. The checkout can move to another branch under it. */
  let formAbout: { about: string | number | null; suggested: string } = { about: null, suggested: '' };
  /** The text on GitHub when the user started to edit it. */
  let original: { title: string; body: string } | undefined;
  /** What gh said when "Try again" was pressed, until it answers anew. */
  let retried = $state.raw<GhState>();
  /** What is running now, as the key of its status line. */
  let busy = $state<WhisperKey | ''>('');
  /** An AI draft is being written: Stop is offered. */
  const writing = $derived(busy === 'next.writingMessage' || busy === 'next.writingPullRequest');
  let anchor = $state<HTMLElement>();
  const running = $derived(writes.busy(checkoutId));
  /** The branch has no remote branch of its own to push to yet. */
  const needsUpstream = $derived(status.publish || !status.upstream);

  const commitRoute = $derived(usable(assist?.commitDraft));
  // Review shows the working tree. A staged version may contain different text.
  const mixedVersions = $derived(groupFiles(status).some(file => file.staged && file.working));
  const reviewed = $derived(page.sections.flatMap((section) => section.kind === 'uncommitted'
    ? section.files.filter((file) => file.state === 'seen').map((file) => textOf(file.path)) : []));
  const prRoute = $derived(usable(assist?.pullRequestDraft));
  const commitTool = $derived(commitRoute?.tool ?? null);
  const prTool = $derived(prRoute?.tool ?? null);
  const why = $derived(assist?.commitDraft?.blocked ?? assist?.reason ?? '');

  /** Opens the commit form for a squash that was just staged, with its message in it. */
  export function commitSquash() {
    commitBox.start({ staged: true });
  }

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
    if (form?.open) keepForm();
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

  /** Pushes one commit's branch. Resolves to why it failed, as text to show. */
  async function push(head: string | null, branch: string | null): Promise<string | undefined> {
    if (!head || !branch) return t('next.noBranch');
    const folder = checkoutId;
    const setUpstream = needsUpstream;
    if (setUpstream && !(status.branch === branch && await approveUpstream(status))) return t('next.publishCanceled');
    const result = await writes.run(folder, 'push', () => client.push(folder, head, branch, setUpstream), { quiet: true });
    if (result.ok) return undefined;
    return result.busy ? t('next.busy') : divergedText(result.error) ?? result.error;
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
      if (step.kind !== 'commit' || snapshot !== status || updated !== undefined || route.key !== commitRoute?.key) {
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
      if (preview.id === null || preview.identity || preview.files.some((file) => file.secretAdded)) {
        commitBox.start({ push: thenPush });
        return;
      }
      const draft = await client.draftCommit(folder, preview.id, route.key, id);
      if (gone || checkoutId !== folder) return;
      if (!draft.text || !wanted(id, folder)) {
        commitBox.start({ push: thenPush, fallback: draft.text ? t('next.stoppedCommit') : draft.fallback ?? undefined });
        return;
      }
      if (draft.check) {
        commitBox.start({ push: thenPush, draft: { text: draft.text, tool: route.tool, check: draft.check } });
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

  async function pushOnly() {
    if (busy) return;
    const { head, branch } = status;
    if (!head || !branch) return;
    const folder = checkoutId;
    const setUpstream = needsUpstream;
    if (setUpstream && !await approveUpstream(status)) return;
    const result = await writes.run(folder, 'push', () => client.push(folder, head, branch, setUpstream), { quiet: true });
    if (result.ok) {
      if (last?.receipt?.oid === head) {
        last = { ...last, pushed: true };
        if (!last.dismissed) return;
      }
      notify(setUpstream ? t('next.published', { branch }) : t('app.pushed'), { tone: 'success' });
    } else if (!result.busy && !result.stopped) {
      const diverged = divergedText(result.error);
      if (diverged !== undefined && !gone) onDiverged();
      else notify(diverged ?? result.error);
    }
  }

  /** Reads the text on GitHub first: someone may have changed it since the app last did. */
  async function edit(known: PullRequest) {
    if (busy) return;
    const folder = checkoutId;
    busy = 'next.readingPullRequest';
    try {
      const now = await client.readPullRequest(folder, known.number);
      if (gone || checkoutId !== folder) return;
      const kept = drafts.pullRequest(folder, known.number);
      // Text kept from an older version is checked against GitHub's again when it is saved.
      original = kept?.original ?? { title: now.title, body: now.body };
      formMode = 'edit';
      formAbout = { about: known.number, suggested: '' };
      formTitle = kept?.title ?? now.title;
      formBody = kept?.body ?? now.body;
      formError = kept || sameText(now, known) ? '' : t('next.changedOnGitHub');
      form.showModal();
    } catch (failure) {
      notify(message(failure));
    } finally {
      busy = '';
    }
  }

  /** Opens the form with the text given, else with what was typed before, else with GitHub's own suggestion. */
  function writeYourself(text?: { title: string; body: string }, error = '') {
    const kept = drafts.pullRequest(checkoutId, status.branch);
    const from = text ?? kept ?? { title: suggestedTitle(), body: '' };
    formMode = 'create';
    formAbout = { about: status.branch, suggested: suggestedTitle() };
    formTemplate = '';
    formTitle = from.title;
    formBody = from.body;
    formError = error || (text ? '' : kept?.error ?? '');
    form.showModal();
    if (!text && !kept) void fillTemplate();
  }

  /** Puts the repository's template into the empty form. The user can type before it arrives. */
  async function fillTemplate() {
    const folder = checkoutId;
    const { head } = status;
    if (!head) return;
    const template = await client.pullRequestTemplate(folder, head).catch(() => null);
    if (!template || gone || checkoutId !== folder || !form.open || formMode !== 'create' || formBody.trim()) return;
    formTemplate = template;
    formBody = template;
  }

  /** Closing the form keeps what was typed. An untouched suggestion is not worth keeping. */
  function keepForm() {
    const { about, suggested } = formAbout;
    if (formMode === 'edit') {
      const changed = original && !sameText({ title: formTitle, body: formBody }, original);
      drafts.setPullRequest(checkoutId, about, changed ? { title: formTitle, body: formBody, original } : undefined);
      return;
    }
    const typed = formTitle !== suggested || (formBody.trim() && formBody.trim() !== formTemplate);
    drafts.setPullRequest(checkoutId, about, typed ? { title: formTitle, body: formBody, error: formError } : undefined);
  }

  /** The newest commit's subject, when the branch has one commit: the title GitHub would suggest. */
  function suggestedTitle(): string {
    const commits = page.sections.filter((section) => section.kind === 'commit');
    return commits.length === 1 && commits[0].kind === 'commit' ? commits[0].commit.subject : '';
  }

  function pullRequest(asDraft = false) {
    if (busy || running) return;
    formDraft = asDraft;
    if (!prRoute || drafts.pullRequest(checkoutId, status.branch)) {
      writeYourself();
      return;
    }
    const route = prRoute;
    withNotice(route, () => void publishWithAi(route));
  }

  /** The question about the upstream comes first, so a "no" never throws written text away. */
  async function publishWithAi(route: RouteInfo) {
    if (gone) return;
    const approved = needsUpstream && await approveUpstream(status) ? status.branch : undefined;
    if (needsUpstream && !approved) return;
    await aiPullRequest(route, approved ?? undefined);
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

  async function aiPullRequest(route: RouteInfo, approved?: string) {
    const target = currentTarget();
    if (gone || !target) return;
    const id = startRequest();
    const folder = checkoutId;
    busy = 'next.writingPullRequest';
    try {
      const [draft, template] = await Promise.all([
        client.draftPullRequest(folder, route.key, id, target.head),
        client.pullRequestTemplate(folder, target.head).catch(() => null),
      ]);
      if (gone || checkoutId !== folder) return;
      busy = '';
      if (!wanted(id, folder)) {
        writeYourself(undefined, t('next.stoppedPublish'));
        return;
      }
      if (!draft.text) {
        writeYourself(undefined, draft.fallback ?? '');
        return;
      }
      const { title, body: drafted } = splitDraft(draft.text);
      const body = withTemplate(drafted, template);
      // The branch moved while the text was written: show it instead of publishing.
      if (!sameTarget(target, currentTarget())) {
        writeYourself({ title, body }, t('next.branchChangedCheck'));
        return;
      }
      // Someone has to read this first: a template asks things only they know.
      if (draft.check || template) {
        writeYourself({ title, body }, draft.check ? t(`next.check.${draft.check}`, { tool: route.tool }) : t('next.fillTemplate'));
        return;
      }
      await create(title, body, route.tool, target, approved);
    } catch (failure) {
      busy = '';
      if (gone || checkoutId !== folder) return;
      writeYourself(undefined, t('next.failedPublish', { error: message(failure) }));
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
      formBody = withTemplate(body, formTemplate);
      if (draft.check) formError = t(`next.check.${draft.check}`, { tool: route.tool });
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
  async function create(title: string, body: string, wrote: string, pinned?: Target, approved?: string): Promise<boolean> {
    const now = currentTarget();
    if (!now || (pinned && !sameTarget(pinned, now))) return false;
    const intended = pinned ?? now;
    const { head, branch, base } = intended;
    const folder = checkoutId;
    const setUpstream = needsUpstream;
    const asDraft = formDraft;
    const refuse = (error: string) => {
      drafts.setPullRequest(folder, branch, { title, body, error });
      if (gone) notify(error);
      else if (form.open) formError = error;
      else writeYourself({ title, body }, error);
      return false;
    };
    formError = '';
    if (setUpstream && approved !== branch && !await approveUpstream(status)) return false;
    // The upstream question waits on the user: check again that nothing moved meanwhile.
    if (gone || checkoutId !== folder) return false;
    if (!sameTarget(intended, currentTarget())) return refuse(t('next.targetChanged'));
    busy = 'next.openingPullRequest';
    const result = await writes.run(folder, 'pullRequest', () => client.createPullRequest(folder, head, branch, base, title, body, setUpstream, asDraft), { quiet: true });
    busy = '';
    if (!result.ok) return refuse(result.busy ? t('next.busy') : divergedText(result.error) ?? result.error);
    // The pull request's own message says the rest: nothing is left to do about the commit.
    if (last?.receipt) last = { ...last, pushed: true, dismissed: true };
    if ('complete' in result.value) {
      // GitHub's page has the rest. A description too long for the link stays here to copy.
      onPullRequest();
      if (!result.value.complete) return refuse(t('next.inBrowserCopy'));
      drafts.setPullRequest(folder, branch, undefined);
      notify(t('next.inBrowser'), { tone: 'success' });
      return true;
    }
    drafts.setPullRequest(folder, branch, undefined);
    opened = { pullRequest: result.value, wrote };
    onPullRequest();
    return true;
  }

  async function submitForm() {
    if (busy || !formTitle.trim()) return;
    if (formMode === 'create') {
      if (await create(formTitle.trim(), formBody, 'You')) {
        formTitle = '';
        formBody = '';
        form.close();
      }
      return;
    }
    const current = opened?.pullRequest ?? (gh?.gh === 'ready' ? gh.pullRequest : null);
    if (!current) return;
    busy = 'next.saving';
    try {
      const now = await client.readPullRequest(checkoutId, current.number);
      if (original && !sameText(now, original)) {
        // Saving now would silently replace someone else's words. A second Save means it.
        original = { title: now.title, body: now.body };
        formError = t('next.changedWhileEditing');
        return;
      }
      const changed = await client.editPullRequest(checkoutId, current.number, formTitle.trim(), formBody);
      opened = { pullRequest: changed, wrote: 'You', edited: true };
      original = { title: formTitle, body: formBody };
      form.close();
      onPullRequest();
    } catch (failure) {
      formError = message(failure);
    } finally {
      busy = '';
    }
  }

  useActions(() => {
    const free = !busy && !running;
    const commits = step.kind === 'commit' && free && updated === undefined;
    return [
      { id: 'commit.all', label: t('commands.commitAll'), keywords: 'stage save', enabled: commits, run: () => void commit() },
      { id: 'commit.push', label: t('next.commitAndPush'), keywords: 'sync', enabled: commits, run: () => void commit(true) },
      { id: 'commit.choose', label: t('next.chooseFiles'), keywords: 'stage unstage partial', enabled: commits, run: () => commitBox.start({ choose: true }) },
      { id: 'git.publish', label: t('next.publishBranch'), keywords: 'push sync upstream remote', enabled: free && Boolean(status.publish) && ['publish', 'pullRequest', 'unavailable'].includes(step.kind), run: () => void pushOnly() },
      { id: 'git.pushStep', label: t('commands.push'), keywords: 'sync', enabled: free && step.kind === 'push', run: () => void pushOnly() },
      { id: 'pullRequest.open', label: t('next.openPullRequest'), keywords: 'pr create', enabled: free && step.kind === 'pullRequest', run: () => pullRequest() },
      { id: 'pullRequest.view', label: t('commands.viewPullRequest'), keywords: 'pr', enabled: step.kind === 'open',
        run: () => { if (step.kind === 'open') void openOnGitHub(step.pullRequest.number); } },
    ];
  });

  async function openOnGitHub(number: number) {
    try {
      await client.openPullRequest(checkoutId, number);
    } catch (failure) {
      notify(message(failure));
    }
  }
</script>

<!-- One snippet for each kind of step, so a kind can change without touching the others. -->
{#snippet operationStep(at: Of<'operation'>)}
  {#if operation}{@render operation(at)}
  {:else}<span class="status">{at.operation ? t(`next.finish.${at.operation}`) : t('next.resolveConflicts')}</span>{/if}
{/snippet}

{#snippet writingStep()}
  <span class="status writing" role="status"><i class="pulse"></i>{t('next.filesChanged')}</span>
  <button class="button bordered" onclick={onAnyway}
    title={t('next.skipWaitHint')}>{t('next.skipWait')}</button>
{/snippet}

{#snippet createBranchStep(at: Of<'createBranch'>)}
  <span class="status">{at.files ? t('next.noBranchCommit') : t('next.noBranchCommits', { count: at.commits, n: formatNumber(at.commits) })}</span>
  {#if onCreateBranch}
    <span class="go"><button class="go-main" onclick={onCreateBranch}>{t('next.createBranch')}</button></span>
  {/if}
{/snippet}

{#snippet commitStep(at: Of<'commit'>)}
  {@const n = formatNumber(at.files)}
  <span class="go">
    {#if updated !== undefined}
      <button class="go-main" onclick={onRefresh} title={t('next.showFirstHint')}>{t('next.showFirst')}</button>
    {:else}
      <button class="go-main commit-button" disabled={Boolean(running)} onclick={() => commit()}
        title={mixedVersions ? t('next.chooseVersions')
          : commitTool ? t('next.commitToolWrites', { tool: commitTool }) : why}>
        {mixedVersions ? t('next.checkVersions') : t('next.commitAll', { count: at.files, n })}
      </button>
      <button class="caret" disabled={Boolean(running)} aria-label={t('next.commitOptions')} title={t('next.commitOptionsHint')}
        aria-haspopup="dialog" aria-expanded={menuOpen} onclick={showMenu}>
        <ChevronDown aria-hidden="true" />
      </button>
    {/if}
  </span>
{/snippet}

{#snippet divergedStep(at: Of<'diverged'>)}
  <span class="status">{t('next.diverged', { ahead: formatNumber(at.ahead), behind: formatNumber(at.behind) })}</span>
  <span class="go"><button class="go-main" disabled={Boolean(running)} onclick={onDiverged}>{t('next.chooseSync')}</button></span>
{/snippet}

{#snippet pushButton(label: string, hint: string, enable: WhisperKey | undefined)}
  <span class="go">
    <button class="go-main" disabled={Boolean(running)} onclick={pushOnly} title={enable ? t(enable) : hint}><ArrowUp /> {label}</button>
    {#if enable || mergeMenu}<button class="caret" disabled={Boolean(running)} aria-label={enable ? t('next.aboutPullRequests') : t('next.otherWays')} aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>{/if}
  </span>
{/snippet}

{#snippet publishRepositoryStep()}
  <!-- Quieter than the other steps: a repository may well stay on this PC. -->
  {#if onPublishRepository}
    <button class="button bordered" disabled={Boolean(running)} title={t('setup.publish.stepHint')} onclick={onPublishRepository}><ArrowUp /> {t('setup.publish.command')}</button>
  {/if}
{/snippet}

{#snippet pullRequestStep(at: Of<'pullRequest'>)}
  {@const commits = { count: at.commits, n: formatNumber(at.commits) }}
  {#if at.unread}<span class="status warn not-reviewed">{t('next.notReviewed', { count: at.unread, n: formatNumber(at.unread) })}</span>{/if}
  <span class="go">
    <button class="go-main" disabled={Boolean(running)} onclick={() => pullRequest()}
      title={at.push
        ? prTool ? t('next.pushesToolWrites', { ...commits, tool: prTool }) : t('next.pushesYouWrite', commits)
        : prTool ? t('next.toolWritesPullRequest', { tool: prTool }) : t('next.youWritePullRequest')}>
      {#if prTool}<Sparkles />{/if} {t('next.openPullRequest')}
    </button>
    <button class="caret" disabled={Boolean(running)} aria-label={t('next.otherWays')} aria-haspopup="dialog" onclick={showMenu}><ChevronDown /></button>
  </span>
{/snippet}

{#snippet unavailableStep(at: Of<'unavailable'>)}
  <span class="status warn reason" title={at.reason}>{at.reason}</span>
  <button class="button bordered" disabled={gh !== undefined && retried === gh} onclick={() => { retried = gh; onPullRequest(); }}>{t('next.tryAgain')}</button>
{/snippet}

{#snippet openStep({ pullRequest: pr }: Of<'open'>)}
  {@const checks = t(`next.checks.${pr.checkState}`)}
  <span class="status pr-status" title={pr.title}>
    {#if pr.checkState === 'passing'}<Check />{/if}
    {pr.draft ? t('next.prStatusDraft', { number: pr.number, checks }) : t('next.prStatus', { number: pr.number, checks })}
  </span>
  <button class="button bordered" onclick={() => openOnGitHub(pr.number)}><ExternalLink /> {t('next.openOnGitHub')}</button>
{/snippet}

{#snippet mergedStep({ pullRequest: pr }: Of<'merged'>)}
  <span class="status pr-status" title={pr.title}><GitMerge /> {t('next.merged', { number: pr.number })}</span>
  {#if onCleanup}<button class="button bordered" onclick={onCleanup}>{t('next.cleanUp')}</button>{/if}
{/snippet}

<span class="next-step" bind:this={anchor}>
  {#if busy && busy !== 'next.pushing'}
    <span class="status" role="status"><i class="pulse"></i>{t(busy)}</span>
    {#if writing}<button class="button" onclick={stop}>{t('next.stop')}</button>{/if}
  {:else if step.kind === 'operation'}{@render operationStep(step)}
  {:else if step.kind === 'writing'}{@render writingStep()}
  {:else if step.kind === 'createBranch'}{@render createBranchStep(step)}
  {:else if step.kind === 'commit'}{@render commitStep(step)}
  {:else if step.kind === 'diverged'}{@render divergedStep(step)}
  {:else if step.kind === 'publish'}{@render pushButton(t('next.publishBranch'), t('next.publishHint', { branch: step.branch }), step.enable)}
  {:else if step.kind === 'push'}{@render pushButton(t('next.pushCommits', { count: step.commits, n: formatNumber(step.commits) }), t('next.pushHint'), step.enable)}
  {:else if step.kind === 'publishRepository'}{@render publishRepositoryStep()}
  {:else if step.kind === 'pullRequest'}{@render pullRequestStep(step)}
  {:else if step.kind === 'unavailable'}{@render unavailableStep(step)}
  {:else if step.kind === 'open'}{@render openStep(step)}
  {:else if step.kind === 'merged'}{@render mergedStep(step)}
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
      <button class="text-action" disabled={Boolean(busy)} onclick={() => opened && void edit(opened.pullRequest)}>{t('next.editPullRequest')}</button>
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
        {#if folderMenu}<hr class="menu-rule" />{/if}
        {@render folderMenu?.(() => menu.close())}
        {#if mergeMenu}<hr class="menu-rule" />{/if}
        {@render mergeMenu?.(() => menu.close())}
        <p class="hint">{mixedVersions ? t('next.versionsDiffer') : commitTool ? t('next.commitToolHint', { tool: commitTool }) : why}</p>
      {:else if step.kind === 'pullRequest'}
        <button class="menu-item" onclick={() => choose(() => void pushOnly())}><span>{status.publish ? t('next.publishOnly') : t('next.pushOnly')}</span></button>
        <button class="menu-item" onclick={() => choose(() => pullRequest(true))}><span>{t('next.openAsDraft')}</span></button>
        <button class="menu-item" onclick={() => choose(() => { formDraft = false; writeYourself(); })}><span>{t('next.writePullRequestMyself')}</span></button>
        {#if mergeMenu}<hr class="menu-rule" />{/if}
        {@render mergeMenu?.(() => menu.close())}
        <p class="hint">
          {step.push ? t('next.mainButtonPushes', { base: page.base ?? '' }) : t('next.mainButtonOpens', { base: page.base ?? '' })}
          {prTool ? t('next.toolWritesPullRequest', { tool: prTool }) : ''}
        </p>
      {:else if step.kind === 'push' || step.kind === 'publish'}
        {@render mergeMenu?.(() => menu.close())}
        {#if step.enable}<p class="hint">{t(step.enable)}</p>{/if}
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

<dialog bind:this={form} class="popover step-dialog" aria-labelledby="pr-form-heading"
  oncancel={(event) => { if (busy) event.preventDefault(); }} onclose={() => { if (!form.open) keepForm(); }}>
  <form class="step-form" onsubmit={(event) => { event.preventDefault(); void submitForm(); }}>
    <h2 id="pr-form-heading">{formMode === 'edit' ? t('next.editHeading') : formDraft ? t('next.formHeadingDraft', { base: page.base ?? '' }) : t('next.formHeading', { base: page.base ?? '' })}</h2>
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
