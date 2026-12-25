<script lang="ts">
  // Composition only: which page is open, and which component gets what. State
  // that a feature can own lives in the modules imported below.
  import { onMount, tick, untrack } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { SvelteMap } from 'svelte/reactivity';
  import { ArrowLeft, HardDrive, PanelLeft, Settings2 } from './icons';
  import { Actions, isTyping, provideActions } from './actions.svelte';
  import { createAiReviewClient } from './ai-review-client';
  import { createBranchClient } from './branch-client';
  import { suggestName } from './branches';
  import { Branches, changedPaths, seenIn } from './branches.svelte';
  import type { AiState } from './ai-review';
  import { Catalog } from './catalog.svelte';
  import { CheckoutSessions } from './checkout-session.svelte';
  import { checkoutLabel, choicesFor, repoPathQualifier } from './checkouts';
  import { createClient, createSetupClient, hasDesktopTransport } from './client';
  import type { CheckoutStatus, CloneResult, CreatedRepository, FolderKind, Preference, Repository, RootFolder } from './client';
  import { createCommitClient } from './commit-client';
  import type { CommitMemory } from './commit-client';
  import { clearText, commitWork, messageOf, offerMessage } from './commit-drafts';
  import AiSettings from './components/AiSettings.svelte';
  import BranchDialogs from './components/BranchDialogs.svelte';
  import BranchList from './components/BranchList.svelte';
  import ChangedFiles from './components/ChangedFiles.svelte';
  import CheckoutHeader from './components/CheckoutHeader.svelte';
  import CheckoutPicker from './components/CheckoutPicker.svelte';
  import CloneRepository from './components/CloneRepository.svelte';
  import CommandPalette from './components/CommandPalette.svelte';
  import CreateRepository from './components/CreateRepository.svelte';
  import DivergedDialog from './components/DivergedDialog.svelte';
  import EmptyWorkspace from './components/EmptyWorkspace.svelte';
  import FileActions from './components/FileActions.svelte';
  import MergeDialog from './components/MergeDialog.svelte';
  import MergeEntries from './components/MergeEntries.svelte';
  import MergeIntoDialog from './components/MergeIntoDialog.svelte';
  import type NextStep from './components/NextStep.svelte';
  import NoticeStack from './components/NoticeStack.svelte';
  import PublishRepository from './components/PublishRepository.svelte';
  import RevertDialog from './components/RevertDialog.svelte';
  import ReviewPane from './components/ReviewPane.svelte';
  import SettingsPage from './components/SettingsPage.svelte';
  import About from './components/shell/About.svelte';
  import GitSetup from './components/shell/GitSetup.svelte';
  import MissingRepositories from './components/shell/MissingRepositories.svelte';
  import UntrustedFolders from './components/shell/UntrustedFolders.svelte';
  import ShortcutSheet from './components/ShortcutSheet.svelte';
  import UpstreamDialog from './components/UpstreamDialog.svelte';
  import WorkingFilesDialogs from './components/WorkingFilesDialogs.svelte';
  import WorkMenu from './components/WorkMenu.svelte';
  import WorkSidebar from './components/WorkSidebar.svelte';
  import { Drafts } from './drafts.svelte';
  import { FolderMarks } from './folder-marks.svelte';
  import { createHistoryClient } from './history-client';
  import type { WebTarget } from './history-client';
  import { HistoryWrites } from './history-writes.svelte';
  import { createIntegrateClient } from './integrate-client';
  import { Merging } from './merging.svelte';
  import { headerSync, isDivergedStatus, isWriting, nextStep, SETTLE_MS } from './next-step';
  import type { HeaderSync } from './next-step';
  import { createAiSettingsClient, createNextStepClient, usable, withNotice } from './next-step-client';
  import type { Assist, PullRequestMemory } from './next-step-client';
  import type { Note } from './notes';
  import { createNotesClient } from './notes-client';
  import { Notices } from './notices.svelte';
  import { isUnfinished } from './operation';
  import { Operations } from './operations.svelte';
  import { PullRequests } from './pull-requests.svelte';
  import { currentBranch, recentWork, workName, workOrder } from './recent-work';
  import { createReviewClient } from './review-client';
  import type { ReviewClient } from './review-client';
  import { unreadCount } from './review-page';
  import type { PageOutline } from './review-page';
  import { createShellClient, networkNote, watchErrors } from './shell-client';
  import type { GitReport } from './shell-client';
  import { Sync } from './sync.svelte';
  import { siteName, WebSites } from './web-links.svelte';
  import { WorkQueue } from './work-queue.svelte';
  import { canDiscard } from './working-files';
  import { WorkingFiles } from './working-files.svelte';
  import { createWorktreeClient } from './worktree-client';
  import { errorText, STOPPABLE, WriteRunner } from './write-runner.svelte';
  import type { WriteKind } from './write-runner.svelte';
  import { t } from 'whisper-i18n/svelte';

  type Page = 'review' | 'settings' | 'compare' | 'cleanup';
  type Sidebar = 'open' | 'collapsed';
  type Theme = 'system' | 'dark' | 'light';
  type ReviewTab = 'Review' | 'History' | 'Files';

  const desktop = hasDesktopTransport();
  const nativeWindow = isTauri();
  const client = createClient();
  const commitClient = createCommitClient();
  const reviewClient = countingViewed(createReviewClient());
  const nextClient = createNextStepClient();
  const notesClient = createNotesClient();
  const aiClient = createAiReviewClient();
  const aiSettings = createAiSettingsClient();
  const shellClient = createShellClient();
  const historyClient = createHistoryClient();
  const setupClient = createSetupClient();

  let page = $state<Page>('review');
  let tab = $state<ReviewTab>('Review');
  let savedCheckoutId = $state<string>();
  let previousCheckoutId = $state<string>();
  let disposed = false;

  // ── state each feature owns ──────────────────────────────────────────
  const notices = new Notices();
  const report = notices.about();
  const drafts = new Drafts();
  const actions = new Actions();
  provideActions(actions);
  const catalog = new Catalog(client, { changed: loadTarget, report, paused: () => page === 'cleanup', empty: (root) => void offerRepository(root) });
  const workQueue = new WorkQueue({
    repositories: () => catalog.repositories,
    read: desktop ? reviewClient.recentWork : undefined,
    paused: () => page === 'cleanup',
  });
  const sessions = new CheckoutSessions({
    read: async (id) => reviewClient.snapshot ? reviewClient.snapshot(id) : [await client.checkoutStatus(id), await reviewClient.page?.(id)],
    readPage: reviewClient.page,
    current: () => targetId,
    paused: () => page === 'cleanup',
    replaced: endAi,
  });
  const pullRequests = new PullRequests((id, branch) => nextClient.pullRequest(id, branch));
  /** Everything that writes to a checkout goes through here. */
  const writes = new WriteRunner({
    refresh,
    settled: (id) => sessions.settled(id),
    failed: (id, error) => notices.about(id)(error),
    stopped: (id) => notices.about(id)(t('sync.stopped'), { tone: 'success' }),
  });
  const sync = new Sync({
    client: reviewClient,
    writes,
    status: (id) => sessions.status(id),
    done: (id, kind) => {
      const said: Partial<Record<WriteKind, string>> = { fetch: t('app.fetched'), pull: t('app.updated') };
      notices.about(id)(said[kind] ?? t('app.pushed'), { tone: 'success' });
      if (kind === 'fetch' || kind === 'pull') readPullRequest(id);
    },
    failed: (id, error) => notices.about(id)(error),
    diverged: (id, reason) => {
      if (id === targetId) divergedDialog.show(reason);
      else notices.about(id)(reason);
    },
  });
  const folderMarks = new FolderMarks({
    client: reviewClient, queue: workQueue, notices,
    nameOf: (id) => { const row = work.all.get(id); return row ? [row.repository, row.name].join(' · ') : ''; },
    changed: marksChanged,
  });
  const webSites = new WebSites(historyClient);
  const historyWrites = new HistoryWrites({
    client: historyClient,
    commits: commitClient,
    writes,
    notices,
    undone: (id, oid) => {
      const last = commits.get(id);
      if (last?.receipt?.oid === oid) commits.set(id, { ...last, receipt: undefined, dismissed: true });
    },
    ask: async (id, refusal, commit) => {
      // Never a question about a folder that is no longer on screen.
      if (id === targetId) return revertDialog.ask(refusal, commit.subject || t('history.noSubject'));
      notices.about(id)(refusal.message);
      return false;
    },
    conflicts: (id) => { if (id === targetId) showTab('Review'); },
  });
  /** The file whose history the History tab lists, until its chip is closed or another checkout opens. */
  let followed = $state.raw<number[]>();
  /** The folder added last, while no repository was found in it. */
  let emptyFolder = $state.raw<{ root: RootFolder; kind: FolderKind | undefined }>();
  /** Each checkout's notes on lines, read from the store when it is first shown. */
  const notesBy = new SvelteMap<string, Note[]>();
  const notesRead = new Set<string>();
  const workingFiles = new WorkingFiles({
    client: createWorktreeClient(), writes, notices, notesClient, notes: notesBy, drafts,
    status: (id) => sessions.status(id),
    current: () => targetId,
  });
  const branches = new Branches({
    client: createBranchClient(), writes,
    notify: (id) => notices.about(id),
    status: (id) => sessions.status(id),
    current: () => targetId,
    setAside: (id, seen) => workingFiles.putAside(id, seen),
    // The branch may be open in another folder than the one it was renamed from.
    renamed: (id, old, name) => catalog.repositories.find((repo) => repo.checkouts.some((checkout) => checkout.id === id))
      ?.checkouts.forEach((checkout) => drafts.renameBranch(checkout.id, old, name)),
  });
  const integrate = createIntegrateClient();
  const operations = new Operations({
    client: integrate, writes,
    status: (id) => sessions.status(id),
    ended: (id, how, was, message) => {
      const said = was.operation === 'bisect' ? t('operation.searchEnded')
        : how === 'aborted' ? t('operation.aborted') : t(`operation.finished.${was.operation}`);
      notices.add({ checkoutId: id, text: said, tone: 'success' });
      if (message) notices.about(id)(message);
    },
    stopped: (id, text) => { if (id !== targetId) notices.about(id)(text); },
  });
  const merging = new Merging({
    client: integrate, writes,
    status: (id) => sessions.status(id),
    current: () => targetId,
    branches: async (id) => {
      await branches.read(id);
      const list = branches.list(id);
      return [...list?.local ?? [], ...(list?.remote ?? []).map(({ remote, name }) => ({ name: `${remote}/${name}` }))].map(({ name }) => name);
    },
    say: (checkoutId, text, options) => notices.add({ checkoutId, text, ...options }),
    unsay: (notice) => notices.dismiss(notice),
    stopped: (id, message) => {
      operations.say(id, message);
      if (id === targetId) showTab('Review');
      else notices.about(id)(t('merge.waiting'));
    },
    commit: (id, message) => {
      offerMessage(id, message);
      formFor = { id, stale: sessions.status(id) };
      if (id !== targetId) selectCheckout(id);
      else showTab('Review');
    },
    withdraw: (id, message) => { if (messageOf(commitWork(id)).trim() === message.trim()) clearText(id); },
    cleanup: (id) => choices.some(({ checkout }) => checkout.id === id && !checkout.main) ? { label: t('merge.cleanUp'), run: showCleanup } : undefined,
  });
  /** The files of the review on screen, which the sidebar lists under its folder. */
  let outline = $state.raw<PageOutline & { id: string }>();
  /** A squash is staged here: its commit form opens once the page shows it. */
  let formFor = $state.raw<{ id: string; stale: CheckoutStatus | undefined }>();
  /** What Claude said about each checkout: on screen only, never stored. */
  const aiBy = new SvelteMap<string, AiState>();
  /** Each checkout's last commit, so its Undo survives a tab switch and an empty page. */
  const commits = new SvelteMap<string, CommitMemory | undefined>();
  /** Each checkout's last pull request action, for its message. */
  const opened = new SvelteMap<string, PullRequestMemory | undefined>();
  /** When the watcher last saw a folder's own files change. */
  const fileEvents = new SvelteMap<string, number>();
  /** Skip only this checkout's current quiet period. Another save reinstates it. */
  let skippedWait = $state<string>();
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let settleClock = $state(Date.now());

  let initializing = $state(desktop);
  let startupError = $state('');
  /** Whether this PC has a Git the app can use. Without one, nothing else is read. */
  let gitReport = $state.raw<GitReport>();
  const preferenceWrites = new Map<Preference, Promise<void>>();
  let assist = $state.raw<Assist>();
  let aiNotice = $state<string>();
  let aiReviewNotice = $state<string>();
  /** The routes chosen in Settings › AI, as keys. The backend checks each request against them. */
  let draftRoute = $state('claude-subscription');
  let reviewRoute = $state('claude-subscription');
  /** Whether the agent CLI may draft commit messages and pull requests. On unless turned off. */
  let aiDrafts = $state(true);
  let theme = $state<Theme>('system');
  let colorblind = $state(false);
  let nativeTitleBar = $state(false);
  let changingTitleBar = $state(false);
  let sidebar = $state<Sidebar>('open');
  let narrow = $state(false);
  let localEdits = $state(false);
  let cloneParent = $state('');
  let selectionRevision = 0;
  let cloneStarted = { revision: 0, id: undefined as string | undefined, page: 'review' as Page };
  let preferenceReturnPage: Exclude<Page, 'settings'> = 'review';
  let cleanupReturnPage: Exclude<Page, 'cleanup'> = 'review';

  let header: ReturnType<typeof CheckoutHeader>;
  let picker: ReturnType<typeof CheckoutPicker>;
  let clone: ReturnType<typeof CloneRepository>;
  let palette: ReturnType<typeof CommandPalette>;
  let shortcuts: ReturnType<typeof ShortcutSheet>;
  let upstreamDialog: ReturnType<typeof UpstreamDialog>;
  let divergedDialog: ReturnType<typeof DivergedDialog>;
  let revertDialog: ReturnType<typeof RevertDialog>;
  let createDialog: ReturnType<typeof CreateRepository>;
  let publishDialog: ReturnType<typeof PublishRepository>;
  let workMenu: ReturnType<typeof WorkMenu>;
  /** What shows a repository. It loads with the first one. */
  let workspace = $state.raw<typeof import('./workspace')>();
  let workspaceError = $state<string>();
  let nextStepBox: ReturnType<typeof NextStep> | undefined = $state();
  let cleanupButton: HTMLButtonElement | undefined = $state();
  let workButton: HTMLButtonElement | undefined = $state();

  // ── the open checkout ────────────────────────────────────────────────
  const choices = $derived(choicesFor(catalog.repositories));
  const shownRepositories = $derived(catalog.repositories.filter((repo) => !repo.hidden));
  const target = $derived(choices.find(({ checkout }) => checkout.id === savedCheckoutId)
    ?? choices.find(({ checkout, repository }) => checkout.available && repository.available)
    ?? choices[0]);
  const targetId = $derived(target?.checkout.id);
  const status = $derived(sessions.status(targetId));
  const targetPage = $derived(sessions.page(targetId));
  const updated = $derived(sessions.updated(targetId));
  const readError = $derived(sessions.error(targetId));
  const gh = $derived(targetId && status ? pullRequests.get(targetId, status.branch) : undefined);
  const running = $derived(writes.busy(targetId));
  const targetSummary = $derived(targetId ? workQueue.summaries.get(targetId) : undefined);
  const targetBranch = $derived(!target ? null : status ? status.branch : currentBranch(target.checkout, targetSummary));
  const targetName = $derived(target ? targetBranch ?? workName(target.checkout, targetSummary) : '');
  const writingIds = $derived(new Set([...fileEvents].filter(([, at]) => isWriting(at, settleClock)).map(([id]) => id)));
  const step = $derived(targetId && status && targetPage ? nextStep({
    status,
    branchCommits: targetPage.base ? targetPage.sections.filter((section) => section.kind === 'commit').length : 0,
    unread: unreadCount(targetPage),
    base: targetPage.base,
    writing: writingIds.has(targetId),
    anyway: skippedWait === targetId,
    gh,
  }) : undefined);
  const headerAction = $derived(status && headerSync(status, step, gh));
  const site = $derived(webSites.site(targetId));
  const web = $derived.by(() => {
    const links = webSites.get(targetId);
    const url = links?.branch ?? links?.repository;
    return url ? { label: t('history.viewOn', { site: siteName(url) }), url, open: () => openWeb({ kind: links?.branch ? 'branch' : 'repository' }) } : undefined;
  });
  /** The newest commit exists only here, as far as the last reads say. The undo itself checks again. */
  const canUndoLast = $derived(Boolean(status?.head && status.branch && !status.operation && !running
    && (!status.hasRemote || (status.upstream && !status.publish ? status.ahead : targetSummary?.unpushed))));
  const canPublishRepository = $derived(Boolean(status?.head && status.branch && !status.hasRemote && !status.operation && !running));

  /** The branch this one can be merged with: the one it started from. */
  const mergeBase = $derived(status?.branch && status.head && targetPage?.base && status.branch !== targetPage.base && !isUnfinished(status)
    ? targetPage.base : undefined);
  const mergeWait = $derived(Boolean(running) || merging.checking(targetId));

  const opensWorkspace = $derived(Boolean(target));
  $effect(() => {
    if (opensWorkspace) loadWorkspace();
  });
  function loadWorkspace() {
    workspaceError = undefined;
    import('./workspace').then((parts) => { workspace = parts; }).catch((error) => { workspaceError = errorText(error); });
  }

  // ── recent work ──────────────────────────────────────────────────────
  const markFolders = folderMarks.available ? (ids: string[]) => folderMarks.mark(ids) : undefined;
  /** The open row stays listed after its last file is reviewed, until another checkout opens. */
  let keptId = $state<string>();
  const work = $derived(recentWork(catalog.repositories, workQueue.summaries, workQueue.clock, targetId, notesBy, drafts.notes, keptId));
  $effect(() => {
    if (work.groups.some((group) => group.matches.some((row) => row.id === targetId))) keptId = targetId;
    else if (keptId !== targetId) keptId = undefined;
  });
  const incomplete = $derived(choices.filter(({ repository, checkout }) =>
    repository.available && checkout.available && workQueue.missing.has(checkout.id)).length);
  /** A running push or fetch keeps the header, which can stop it. */
  const appPage = $derived((page === 'settings' || page === 'cleanup') && !(running && STOPPABLE.has(running.kind)));
  const checking = $derived(page === 'cleanup' ? 'paused' : initializing || workQueue.busy);
  const pendingNotes = $derived([...work.all.values()].reduce((sum, row) => sum + row.noteCount, 0));
  const firstRun = $derived(!target && !catalog.roots.length && page === 'review');
  // A narrow window has no room for the list beside the review, whatever was chosen.
  const sideOpen = $derived(sidebar === 'open' && !narrow);
  const integratedTitleBar = $derived(nativeWindow && !nativeTitleBar);
  const previousCheckout = $derived(choices.find(({ checkout, repository }) =>
    checkout.id === previousCheckoutId && checkout.available && repository.available));
  const nextReviewId = $derived.by(() => {
    const order = workOrder(work, writingIds);
    const index = targetId ? order.indexOf(targetId) : -1;
    return order.slice(index + 1).concat(order.slice(0, Math.max(index, 0))).find((id) => id !== targetId);
  });
  const where = $derived(target ? [
    target.checkout.main ? t('app.mainFolder') : '',
    work.all.get(target.checkout.id)?.folder ? t('app.folderNamed', { folder: work.all.get(target.checkout.id)?.folder ?? '' }) : '',
    networkNote(target.repository),
  ].filter(Boolean).join(' · ') : '');

  /** Which checkout a message is about, while another one is open. */
  function nameOf(id: string): string {
    const choice = choices.find(({ checkout }) => checkout.id === id);
    return choice ? [choice.repository.name, sessions.status(id)?.branch ?? workName(choice.checkout, workQueue.summaries.get(id)), choice.checkout.path].join(' · ') : '';
  }

  // Notes belong to the checkout: read once, then kept here across switches.
  $effect(() => {
    const id = targetId;
    if (!id || notesRead.has(id)) return;
    notesRead.add(id);
    notesClient.list(id).then((list) => {
      // A note added before the read came back is kept beside the stored ones.
      const added = (notesBy.get(id) ?? []).filter((note) => !list.some((stored) => stored.id === note.id));
      notesBy.set(id, [...list, ...added]);
    }, (error: unknown) => {
      notesRead.delete(id);
      notices.about(id)(t('app.notesReadFailed', { error: errorText(error) }));
    });
  });

  // Opening a checkout, or switching its branch, reads the pull request once the branch is known.
  $effect(() => {
    const id = targetId;
    const branch = status?.branch ?? null;
    if (desktop && id && status?.hasRemote) untrack(() => pullRequests.ensure(id, branch));
  });

  // Links change with the branch and its remote, never by themselves.
  $effect(() => {
    if (!desktop || !targetId || !status) return;
    const id = targetId;
    const state = JSON.stringify([status.branch, status.upstream, status.publish, status.hasRemote, status.ahead === 0]);
    untrack(() => webSites.ensure(id, state));
  });

  $effect(() => {
    const id = targetId;
    const now = status;
    if (id && now) untrack(() => historyWrites.settle(id, now));
  });

  // The status counts what is set aside, so the list is read only when that number changes.
  $effect(() => {
    const id = targetId;
    const count = status?.stashCount;
    if (desktop && id && count !== undefined) untrack(() => workingFiles.ensure(id, count));
  });

  // An unfinished merge or rebase is explained once for each status that shows one.
  $effect(() => {
    const id = targetId;
    const now = status;
    if (!desktop || !id || !now) return;
    untrack(() => {
      operations.follow(id, now);
      merging.follow(id, now);
    });
  });

  $effect(() => {
    if (!formFor || !status || !nextStepBox) return;
    if (formFor.id !== targetId) formFor = undefined;
    else if (status !== formFor.stale) {
      formFor = undefined;
      untrack(() => nextStepBox?.commitSquash());
    }
  });

  // The remote state on screen is pinned now, so a click acts on what was shown.
  $effect(() => {
    if (desktop && targetId && status?.upstream && !status.publish && !status.operation && (status.ahead || status.behind)) {
      void sync.review(targetId)?.catch(() => { /* A click reads it again and says why it failed. */ });
    }
  });

  // The last commit reached the remote by any way: it can no longer be undone here.
  $effect(() => {
    const last = targetId ? commits.get(targetId) : undefined;
    if (targetId && last?.receipt && !last.pushed && status?.head === last.receipt.oid
      && status.upstream && !status.publish && status.ahead === 0) commits.set(targetId, { ...last, pushed: true, pushError: undefined });
  });

  // Resume on the new page. Svelte effect teardowns still see the old page.
  let pausedForCleanup = false;
  $effect(() => {
    if (page === 'cleanup') {
      pausedForCleanup = true;
      workQueue.pause();
    } else if (pausedForCleanup) {
      pausedForCleanup = false;
      untrack(() => {
        sessions.resume();
        loadTarget();
      });
    }
  });

  /** A file marked viewed changes the counts of every checkout that shows it. */
  function countingViewed(inner: ReviewClient): ReviewClient {
    const { setViewed } = inner;
    if (!setViewed) return inner;
    return {
      ...inner,
      setViewed: async (checkoutId, identity, viewed) => {
        const result = await setViewed(checkoutId, identity, viewed);
        const repository = catalog.repositories.find((repo) => repo.checkouts.some((checkout) => checkout.id === checkoutId));
        workQueue.add([checkoutId, ...(repository?.checkouts ?? [])
          .filter((checkout) => workQueue.summaries.get(checkout.id)?.toReview).map((checkout) => checkout.id)]);
        return result;
      },
    };
  }

  /** Whole folders were marked, or unmarked. A version they share is marked in every folder that has it. */
  function marksChanged(ids: string[]) {
    const sharing = catalog.repositories.filter((repo) => repo.checkouts.some((checkout) => ids.includes(checkout.id)))
      .flatMap((repo) => repo.checkouts.map((checkout) => checkout.id));
    // A read that began before the marks still reports the old counts of the folders themselves.
    workQueue.add(sharing.filter((id) => workQueue.running || !ids.includes(id)));
    for (const id of sharing) sessions.reconcileMarks(id).catch(() => notices.about(id)(t('app.reviewMarksFailed')));
  }

  /** Drops what the reviewer said, and stops it if it is still reading: nothing runs on unseen. */
  function endAi(id: string) {
    const state = aiBy.get(id);
    if (!state) return;
    aiBy.delete(id);
    if (!state.busy || state.request === undefined) return;
    void aiClient.cancel(state.request).catch(() => { /* The run ends on its own deadline. */ });
    if (id === targetId) notices.about(id)(t('app.aiStopped'), { tone: 'success' });
  }

  // ── preferences ──────────────────────────────────────────────────────
  function savePreference(key: Preference, value: string) {
    if (!desktop) return;
    const previous = preferenceWrites.get(key) ?? Promise.resolve();
    const write = previous.then(() => client.setPreference(key, value)).catch((error) => {
      report(t('app.settingSaveFailed', { error: errorText(error) }));
    });
    preferenceWrites.set(key, write);
  }

  function loadAssist(): Promise<void> {
    return nextClient.assist().then((value) => { assist = value; }, () => { assist = undefined; });
  }

  /** Saves a route from Settings › AI, then reads what it can do. */
  async function setRoute(scope: 'drafts' | 'review', key: string) {
    const preference = scope === 'drafts' ? 'aiDraftRoute' : 'aiReviewRoute';
    if (scope === 'drafts') draftRoute = key;
    else {
      reviewRoute = key;
      [...aiBy.keys()].forEach(endAi);
    }
    savePreference(preference, key);
    await preferenceWrites.get(preference);
    await loadAssist();
  }

  /** Records the notice the user accepted for a route, before the request that needs it. */
  async function acceptNotice(preference: 'aiNotice' | 'aiReviewNotice', route: string) {
    const list = withNotice(preference === 'aiNotice' ? aiNotice : aiReviewNotice, route);
    if (preference === 'aiNotice') aiNotice = list;
    else aiReviewNotice = list;
    savePreference(preference, list);
    await preferenceWrites.get(preference);
  }

  /** The Settings switch for drafting through the agent CLI. The backend reads it too. */
  async function setAiDrafts(on: boolean) {
    aiDrafts = on;
    if (!on) [...aiBy.keys()].forEach(endAi);
    savePreference('aiDrafts', on ? 'on' : 'off');
    await preferenceWrites.get('aiDrafts');
    await loadAssist();
  }

  async function changeTitleBar(native: boolean, persist = true) {
    if (!nativeWindow || changingTitleBar) return;
    changingTitleBar = true;
    try {
      await getCurrentWindow().setDecorations(native);
      nativeTitleBar = native;
      if (persist) savePreference('nativeTitleBar', String(native));
    } catch {
      report(t('app.titleBarFailed'));
    } finally {
      changingTitleBar = false;
    }
  }

  // ── start and file events ────────────────────────────────────────────
  async function initialize() {
    initializing = true;
    startupError = '';
    const [rootResult, repositoryResult, preferenceResult] = await Promise.allSettled([
      client.getRoots(), client.listRepositories(), client.getPreferences(),
    ]);
    if (disposed) return;

    if (rootResult.status === 'fulfilled') catalog.roots = rootResult.value;
    if (repositoryResult.status === 'fulfilled') catalog.repositories = repositoryResult.value;
    if (preferenceResult.status === 'fulfilled') {
      const preferences = preferenceResult.value;
      savedCheckoutId = preferences.selectedCheckout;
      aiNotice = preferences.aiNotice;
      aiReviewNotice = preferences.aiReviewNotice;
      draftRoute = preferences.aiDraftRoute ?? draftRoute;
      reviewRoute = preferences.aiReviewRoute ?? reviewRoute;
      aiDrafts = preferences.aiDrafts !== 'off';
      cloneParent = preferences.cloneParent ?? '';
      if (preferences.theme === 'dark' || preferences.theme === 'light') theme = preferences.theme;
      colorblind = preferences.colorblindDiff === 'true';
      if (nativeWindow && preferences.nativeTitleBar === 'true') void changeTitleBar(true, false);
      // Open on first run, then as the user left it.
      sidebar = preferences.sidebar === 'collapsed' ? 'collapsed' : 'open';
    }
    const failure = [rootResult, repositoryResult, preferenceResult].find((result) => result.status === 'rejected');
    if (failure?.status === 'rejected') startupError = t('app.workspaceLoadFailed', { error: errorText(failure.reason) });
    gitReport = await shellClient.gitStatus().catch(() => undefined);
    if (disposed) return;
    initializing = false;
    if (gitReport?.problem) return;
    loadTarget();
    void loadAssist();
    workQueue.checked = Date.now();
    void catalog.scanAll();
  }

  onMount(() => {
    const narrowWindow = window.matchMedia('(max-width: 900px)');
    const fit = () => { narrow = narrowWindow.matches; };
    fit();
    narrowWindow.addEventListener('change', fit);
    if (!desktop) return () => narrowWindow.removeEventListener('change', fit);
    void initialize();
    const stopWatchingErrors = watchErrors(shellClient);
    // Keeps "12 min" and the 3-day window current without reading anything.
    const ticking = setInterval(() => { workQueue.clock = Date.now(); }, 60_000);
    // Coming back to the app is when a missed change would show.
    const returned = () => {
      if (document.visibilityState === 'visible' && !initializing && Date.now() - workQueue.checked > 5 * 60_000) workQueue.readAll();
    };
    window.addEventListener('focus', returned);
    let unlisten: (() => void) | undefined;
    void client.watch(({ checkoutIds, rootIds, writingIds }) => {
      const writing = writingIds?.filter((id) => !writes.changesFiles(id));
      if (disposed) return;
      if (writing?.length) {
        const at = Date.now();
        if (skippedWait && writing.includes(skippedWait)) skippedWait = undefined;
        writing.forEach((id) => fileEvents.set(id, at));
        settle();
      }
      rootIds.filter((id) => catalog.roots.some((root) => root.id === id)).forEach((id) => void catalog.scan(id));
      for (const id of checkoutIds) sessions.invalidate(id);
      workQueue.add(checkoutIds);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch((error) => {
      if (!disposed) report(t('app.liveUpdatesUnavailable', { error: errorText(error) }));
    });
    return () => {
      disposed = true;
      stopWatchingErrors();
      unlisten?.();
      clearInterval(ticking);
      clearTimeout(settleTimer);
      catalog.dispose();
      sessions.dispose();
      workQueue.dispose();
      window.removeEventListener('focus', returned);
      narrowWindow.removeEventListener('change', fit);
    };
  });

  /** "Still writing" ends a while after the last file event; nothing is read to know it. */
  function settle() {
    clearTimeout(settleTimer);
    settleClock = Date.now();
    const next = Math.min(...[...fileEvents.values()].map((at) => at + SETTLE_MS).filter((at) => at > settleClock));
    if (Number.isFinite(next)) settleTimer = setTimeout(settle, next - settleClock + 50);
  }

  // ── reading and choosing a checkout ──────────────────────────────────
  function loadTarget() {
    if (page === 'cleanup') return;
    keepRepository();
    workQueue.addNew();
    if (target?.checkout.available && target.repository.available) sessions.ensure(target.checkout.id);
  }

  /** The checkout last on screen, and its repository. */
  let onScreen: { id: string; path: string; repositoryId: string } | undefined;

  /** The open checkout can go away, as when an agent removes its worktree. Another repository never takes its place unsaid. */
  function keepRepository() {
    const left = onScreen;
    const known = left && catalog.repositories.find(({ id }) => id === left.repositoryId);
    // A repository the user just hid is not missed.
    if (left && !known?.hidden && !choices.some(({ checkout }) => checkout.id === left.id)) {
      const home = known?.checkouts.find((checkout) => checkout.main && checkout.available);
      if (home) savedCheckoutId = home.id;
      if (target) report(t('app.checkoutGone', { folder: left.path }));
    }
    onScreen = target && { id: target.checkout.id, path: target.checkout.path, repositoryId: target.repository.id };
  }

  function refresh(id: string) {
    sessions.refresh(id);
    workQueue.add([id], 300);
    void sessions.settled(id).then(tick).then(keepKeyboard);
  }

  /** An action often takes its own button away. The keyboard then goes on in the review, not at the top of the window. */
  function keepKeyboard() {
    if (page !== 'review' || document.activeElement !== document.body || document.querySelector('dialog[open]')) return;
    document.getElementById('review-panel')?.focus({ preventScroll: true });
  }

  /** Shows the newer read, or reads again when there is none. */
  function showNewest() {
    if (targetId && !sessions.apply(targetId)) refresh(targetId);
  }

  function readPullRequest(id: string) {
    const now = sessions.status(id);
    if (now?.hasRemote) void pullRequests.read(id, now.branch);
  }

  /** Opens a piece of work where its unreviewed files are. */
  function openWork(id: string) {
    selectCheckout(id);
    tab = 'Review';
  }

  function openNextReview() {
    if (nextReviewId) openWork(nextReviewId);
  }

  function selectCheckout(id: string) {
    if (!choices.some(({ checkout }) => checkout.id === id)) {
      report(t('app.checkoutRemoved'));
      return;
    }
    if (id !== targetId) {
      skippedWait = undefined;
      previousCheckoutId = targetId;
      tab = 'Review';
      followed = undefined;
      pullRequests.expire(id);
      notices.leave();
    }
    selectionRevision += 1;
    savedCheckoutId = id;
    page = 'review';
    savePreference('selectedCheckout', id);
    loadTarget();
  }

  async function hideRepository(repository: Repository) {
    await catalog.setHidden(repository, true);
    if (choices.some(({ checkout }) => checkout.id === savedCheckoutId)) return;
    savedCheckoutId = undefined;
    loadTarget();
  }

  function completeClone({ root, repository }: Extract<CloneResult, { kind: 'complete' }>, parent: string) {
    // Read selection before merging, since finding the first checkout can
    // change the fallback selection by itself.
    const main = repository.checkouts.find((checkout) => checkout.main && checkout.available);
    const current = targetId;
    const keepReview = cloneStarted.revision !== selectionRevision || cloneStarted.page !== 'review'
      || page !== 'review' || (current && current !== cloneStarted.id && current !== main?.id)
      // A form or a question is about the checkout it was opened in.
      || document.querySelector('dialog[open]');
    catalog.addCloned(root, repository);
    cloneParent = parent;
    savePreference('cloneParent', parent);
    if (!main || keepReview) return main?.id;
    if (main.id === targetId && !cloneStarted.id) tab = 'Review';
    const focus = document.activeElement;
    selectCheckout(main.id);
    if (!cloneStarted.id) {
      void tick().then(() => {
        if (!focus?.isConnected && document.activeElement === document.body) header.focus();
      });
    }
  }

  async function openClonedCheckout(id: string) {
    selectCheckout(id);
    await tick();
    header.focus();
  }

  // ── pages and panels ─────────────────────────────────────────────────
  function setSidebar(value: Sidebar) {
    sidebar = value;
    savePreference('sidebar', value);
  }

  function showWork() {
    if (!narrow) setSidebar('open');
    else if (workButton) workMenu.show(workButton);
  }

  function toggleSidebar() {
    if (sideOpen) setSidebar('collapsed');
    else showWork();
  }

  let returnFocus: HTMLElement | null = null;
  function closeSettings() {
    page = preferenceReturnPage;
    void tick().then(() => {
      if (returnFocus?.isConnected) returnFocus.focus();
      else header.focus();
    });
  }

  function showSettings() {
    if (page !== 'settings') returnFocus = document.activeElement as HTMLElement | null;
    if (page !== 'settings' && !(page === 'cleanup' && cleanupReturnPage === 'settings')) preferenceReturnPage = page;
    page = 'settings';
  }

  function showCleanup() {
    if (page !== 'cleanup' && !(page === 'settings' && preferenceReturnPage === 'cleanup')) cleanupReturnPage = page;
    page = 'cleanup';
  }

  async function closeCleanup() {
    page = cleanupReturnPage;
    await tick();
    if (page !== cleanupReturnPage) return;
    if (page === 'settings') document.getElementById('storage-cleanup')?.focus();
    else cleanupButton?.focus();
  }

  function showTab(value: ReviewTab) {
    page = 'review';
    tab = value;
  }

  // ── history, links and new repositories ──────────────────────────────
  function openFileHistory(path: number[] | undefined) {
    followed = path;
    if (path) showTab('History');
  }

  async function openWeb(target: WebTarget) {
    const id = targetId;
    if (!id) return;
    try {
      await historyClient.openWeb(id, target);
    } catch (error) {
      notices.about(id)(errorText(error));
    }
  }

  async function undoLastCommit(commit?: { oid: string; subject: string }) {
    const oid = commit?.oid ?? status?.head;
    if (targetId && oid) await historyWrites.undoLast(targetId, { oid, subject: commit?.subject ?? targetSummary?.subject ?? '' });
  }

  /** The user added a folder without any repository: says so where they look, and offers to create one. */
  async function offerRepository(root: RootFolder) {
    const kind = await setupClient.folderKind(root.path).catch(() => undefined);
    if (disposed || catalog.holdsAny(root.id)) return;
    emptyFolder = { root, kind };
    if (page === 'review' && !target) return;
    notices.add({
      text: kind?.inside ? t('setup.create.insideOther', { path: root.path, inside: kind.inside }) : t('setup.create.noneFound', { path: root.path }),
      tone: 'success',
      action: kind && !kind.problem ? { label: t('setup.create.here'), run: () => createDialog.show(root.path) } : undefined,
    });
  }

  async function openCreated({ root, repository }: CreatedRepository) {
    catalog.addCloned(root, repository);
    emptyFolder = undefined;
    const main = repository.checkouts.find((checkout) => checkout.available);
    if (main) await openClonedCheckout(main.id);
  }

  /** For work on no branch, named after its newest commit or else its folder. */
  function createBranchHere() {
    if (!target) return;
    const newest = targetPage?.sections.find((section) => section.kind === 'commit');
    const name = status?.branch ? '' : suggestName(newest?.kind === 'commit' ? newest.commit.subject : undefined, target.checkout.path);
    branches.askCreate(target.checkout.id, { name });
  }

  const canOpen = (id: string) => choices.some(({ checkout, repository }) => checkout.id === id && checkout.available && repository.available);

  // ── sync ─────────────────────────────────────────────────────────────
  /** Links the branch to a remote branch of its own name, after asking. */
  async function publish(id: string) {
    const now = sessions.status(id);
    if (!now?.head || !now.branch || !await upstreamDialog.approve(now)) return;
    const { head, branch } = now;
    const result = await writes.run(id, 'push', () => nextClient.push(id, head, branch, true));
    if (result.ok) notices.about(id)(t('next.published', { branch }), { tone: 'success' });
  }

  function runSync(action: HeaderSync) {
    const id = targetId;
    if (!id) return;
    if (action === 'pull') void sync.pull(id);
    else if (action === 'push') void sync.push(id);
    else if (action === 'publish') void publish(id);
    else divergedDialog.show();
  }

  $effect(() => actions.add(() => {
    const has = Boolean(target);
    const reviewing = page === 'review' && tab === 'Review';
    const linked = Boolean(status?.upstream && !status.publish && !status.operation && !running);
    const diverged = Boolean(status && isDivergedStatus(status));
    return [
      { id: 'checkout.switch', label: t('commands.switchCheckout'), keywords: 'open repository worktree folder project', shortcuts: ['Ctrl+P'], whileTyping: true, enabled: Boolean(choices.length), run: () => picker.show(target?.repository.id) },
      { id: 'checkout.previous', label: t('commands.previousCheckout'), keywords: 'back', shortcuts: ['Ctrl+Shift+L'], whileTyping: true, enabled: Boolean(previousCheckout),
        run: () => { if (previousCheckout) selectCheckout(previousCheckout.checkout.id); } },
      { id: 'review.next', label: t('commands.nextReview'), shortcuts: ['Ctrl+Shift+J'], enabled: Boolean(nextReviewId), run: openNextReview },
      { id: 'review.markFolder', label: t('commands.markFolder'), keywords: 'clear done viewed mark folder', enabled: folderMarks.available && Boolean(targetSummary?.toReview),
        run: () => { if (targetId) return folderMarks.mark([targetId]); } },
      { id: 'review.markAll', label: t('commands.markAll'), keywords: 'clear inbox done viewed every folder', enabled: folderMarks.available && work.count > 0, run: () => folderMarks.mark(workOrder(work)) },
      { id: 'view.review', label: t('commands.showReview'), keywords: 'changes diff', enabled: has && !reviewing, run: () => showTab('Review') },
      { id: 'view.history', label: t('commands.showHistory'), keywords: 'log commits graph', enabled: has && !(page === 'review' && tab === 'History'), run: () => showTab('History') },
      { id: 'view.files', label: t('commands.showFiles'), keywords: 'tree explorer', enabled: has && !(page === 'review' && tab === 'Files'), run: () => showTab('Files') },
      // A reload would drop drafts, so its keys read the changes again instead.
      { id: 'changes.refresh', label: t('commands.refreshChanges'), keywords: 'reload', shortcuts: ['R', ...(nativeWindow ? ['F5', 'Ctrl+R'] : [])],
        armed: page === 'review' && (updated !== undefined || Boolean(readError) || Boolean(target?.repository.network)), enabled: Boolean(target?.checkout.available), run: showNewest },
      { id: 'git.pull', label: t('commands.pull'), keywords: 'sync', enabled: linked && !diverged && Boolean(status?.behind), run: () => runSync('pull') },
      { id: 'git.push', label: t('commands.push'), keywords: 'sync', enabled: linked && (headerAction === 'push' || (!reviewing && step?.kind === 'push')), run: () => runSync('push') },
      { id: 'git.diverged', label: t('next.chooseSync'), keywords: 'pull push merge rebase force', enabled: linked && diverged, run: () => runSync('diverged') },
      { id: 'git.fetch', label: t('commands.fetch'), keywords: 'sync pull refresh remote prune', enabled: Boolean(status?.hasRemote && !running), run: () => { if (targetId) void sync.fetch(targetId); } },
      { id: 'history.undoLast', label: t('history.undoLast'), keywords: 'amend reset uncommit', enabled: canUndoLast, run: () => undoLastCommit() },
      { id: 'repository.web', label: t('commands.viewRepositoryOn', { site: site ?? '' }), enabled: Boolean(site), run: () => openWeb({ kind: 'repository' }) },
      { id: 'repository.publish', label: t('setup.publish.command'), keywords: 'push remote upload', enabled: canPublishRepository, run: () => { if (targetId && status) publishDialog.show(targetId, status); } },
      { id: 'repository.create', label: t('setup.create.command'), keywords: 'new init', enabled: desktop && !initializing, run: () => createDialog.show() },
      { id: 'branch.switch', label: t('commands.switchBranch'), keywords: 'checkout new delete remote', enabled: Boolean(status) && !appPage, run: () => header.branches() },
      { id: 'branch.create', label: t('commands.createBranch'), keywords: 'new', enabled: Boolean(status && !running), run: createBranchHere },
      { id: 'branch.rename', label: t('commands.renameBranch'), enabled: Boolean(status?.branch && status.head && !running),
        run: () => { if (targetId) return branches.askRenameCurrent(targetId); } },
      { id: 'git.updateFrom', label: mergeBase ? t('merge.updateFrom', { base: mergeBase }) : '', keywords: 'merge sync rebase pull', enabled: Boolean(mergeBase) && !mergeWait,
        run: () => { if (targetId) return merging.start(targetId, { kind: 'base' }); } },
      { id: 'git.mergeInto', label: mergeBase ? t('merge.into', { base: mergeBase }) : '', keywords: 'accept squash', enabled: Boolean(mergeBase) && !mergeWait,
        run: () => { if (targetId && mergeBase) return merging.openInto(targetId, mergeBase); } },
      { id: 'branch.merge', label: t('merge.chooseBranch', { current: status?.branch ?? '' }), keywords: 'squash', enabled: Boolean(status?.branch && status.head && !isUnfinished(status)) && !mergeWait,
        run: () => { if (targetId) return merging.choose(targetId); } },
      { id: 'git.undoMerge', label: t('merge.undoMerge'), enabled: merging.canUndo(targetId) && !running, run: () => { if (targetId) return merging.undo(targetId); } },
      { id: 'files.discard', label: t('commands.discard'), keywords: 'revert undo reset restore clean all', enabled: Boolean(status?.files.some(canDiscard) && !running && updated === undefined),
        run: () => { if (targetId) workingFiles.askDiscard(targetId); } },
      { id: 'files.setAside', label: t('commands.setAside'), keywords: 'stash shelve', enabled: Boolean(status?.head && status.files.length && !isUnfinished(status) && !running && updated === undefined),
        run: () => { if (targetId) workingFiles.askSetAside(targetId); } },
      { id: 'files.setAsideList', label: t('commands.setAsideList'), keywords: 'stash pop apply unstash restore', enabled: Boolean(status?.stashCount || workingFiles.stashes(targetId)?.length),
        run: () => { if (targetId) workingFiles.showList(targetId); } },
      { id: 'branch.compare', label: t('commands.compare'), keywords: 'diff', enabled: Boolean(status?.head), run: () => { page = 'compare'; } },
      { id: 'branch.web', label: t('commands.viewBranchOn', { site: site ?? '' }), keywords: 'open browser', enabled: Boolean(webSites.get(targetId)?.branch), run: () => openWeb({ kind: 'branch' }) },
      { id: 'checkout.openIn', label: t('commands.openIn'), keywords: 'vs code cursor editor explorer terminal shell', enabled: has && !appPage, run: () => header.openIn() },
      { id: 'repository.add', label: t('commands.addFolder'), keywords: 'open existing local repository', enabled: desktop && !catalog.choosing, run: () => catalog.chooseFolder() },
      { id: 'repository.clone', label: t('commands.cloneRepository'), keywords: 'download', enabled: desktop && !initializing, run: () => clone.show() },
      { id: 'repository.hide', label: t('commands.hideRepository'), keywords: 'remove', enabled: has, run: () => { if (target) return hideRepository(target.repository); } },
      { id: 'sidebar.toggle', label: sideOpen ? t('commands.hideSidebar') : t('commands.showSidebar'), shortcuts: ['Ctrl+\\'], whileTyping: true, enabled: desktop, run: toggleSidebar },
      { id: 'app.settings', label: t('commands.settings'), keywords: 'preferences options theme dark light language colorblind ai api keys folders account', enabled: desktop, run: showSettings },
      { id: 'app.cleanup', label: t('commands.freeUpSpace'), keywords: 'cleanup clean up storage disk', enabled: desktop, run: showCleanup },
      { id: 'app.shortcuts', label: t('commands.shortcuts'), keywords: 'help keys', shortcuts: ['?'], enabled: true, run: () => shortcuts.show() },
      { id: 'app.commands', label: t('commands.label'), shortcuts: ['Ctrl+K', 'Ctrl+Shift+P'], keyOnly: true, whileTyping: true, enabled: true, run: () => palette.show() },
    ];
  }));
</script>

<svelte:window onkeydown={(event) => actions.handle(event, { dialogOpen: Boolean(document.querySelector('dialog[open]')), typing: isTyping(event) })} />

{#snippet workspaceTools(buttonClass: 'button' | 'rail-button')}
  {#if desktop}
    <button class={buttonClass} bind:this={cleanupButton} aria-current={page === 'cleanup' ? 'page' : undefined}
      title={t('app.cleanupTitle')} onclick={showCleanup}>
      <HardDrive /><span>{t('app.cleanup')}</span>
    </button>
  {/if}
  <button class={buttonClass} aria-current={page === 'settings' ? 'page' : undefined} onclick={showSettings}>
    <Settings2 /><span>{t('app.settings')}</span>
  </button>
{/snippet}

{#snippet changedFiles()}{#if outline}<ChangedFiles {outline} />{/if}{/snippet}

{#snippet mergeEntries(close: () => void)}
  {#if targetId && mergeBase}
    {@const id = targetId}
    {@const base = mergeBase}
    <MergeEntries {base} disabled={mergeWait} {close}
      onUpdate={() => void merging.start(id, { kind: 'base' })} onInto={() => void merging.openInto(id, base)} />
  {/if}
{/snippet}

<div class={['shell', { 'side-collapsed': !sideOpen, welcome: firstRun }]} data-theme={theme} data-colorblind={colorblind}>
  <CheckoutHeader bind:this={header} {target} qualifier={target && repoPathQualifier(target.repository, shownRepositories)}
    branch={targetBranch} name={targetName} {where} {status} sync={headerAction}
    running={running ?? (merging.checking(targetId) ? { kind: 'mergeCheck' } : undefined)} client={reviewClient}
    notify={notices.about(targetId)} {web} {theme} integrated={integratedTitleBar} {firstRun} {appPage}
    onSwitch={() => picker.show(target?.repository.id)}
    onFetch={() => { if (targetId) void sync.fetch(targetId); }} onCompare={() => { page = 'compare'; }}
    onSync={runSync} onStop={() => { if (targetId) void sync.stop(targetId); }}
    onSettings={showSettings} onCommands={() => palette.show()}>
    {#snippet branchList(menu)}
      {#if targetId}
        <BranchList checkoutId={targetId} {...menu} {branches} busy={Boolean(running)} {canOpen} onOpen={selectCheckout} onCreate={createBranchHere} notify={notices.about(targetId)}
          onMerge={(name) => { if (targetId) void merging.start(targetId, { kind: 'branch', name }, { confirm: true }); }} />
        {@render mergeEntries(menu.close)}
      {/if}
    {/snippet}
  </CheckoutHeader>

  {#if firstRun}
    <div class="welcome-rail"></div>
  {:else if sideOpen}
    <WorkSidebar bind:dirty={localEdits} {work} {incomplete} {checking} writing={writingIds} marking={folderMarks.busy} onMark={markFolders}
      selectedId={page === 'review' ? targetId : undefined}
      onRetry={() => workQueue.readAll()} onOpen={openWork} onSearch={() => picker.show()} onHide={() => setSidebar('collapsed')}
      files={page === 'review' && outline?.id === targetId && outline?.groups.length ? changedFiles : undefined}>
      {@render workspaceTools('button')}
    </WorkSidebar>
  {:else}
    <nav class="rail" aria-label={t('app.workspace')}>
      <button
        class="rail-button"
        bind:this={workButton}
        aria-label={pendingNotes ? t('app.showWorkNotesLabel', { n: work.count, count: pendingNotes }) : t('app.showWorkLabel', { n: work.count })}
        aria-haspopup={narrow ? 'dialog' : undefined}
        title={t('app.showWorkTitle')}
        onclick={showWork}
      >
        <PanelLeft />{#if work.count}<span class="badge">{work.count}</span>{/if}<span>{t('app.work')}</span>
        {#if pendingNotes}<span class="rail-notes">{t('app.notes', { count: pendingNotes })}</span>{/if}
      </button>
      <span class="grow"></span>
      {@render workspaceTools('rail-button')}
    </nav>
  {/if}

  <main class="main-content" aria-label={t('app.workspaceContent')}>
    {#if page === 'settings'}
      <SettingsPage {catalog} {desktop} {theme} {colorblind} onCleanup={showCleanup} onClose={closeSettings}
        titleBar={nativeWindow ? { native: nativeTitleBar, changing: changingTitleBar, change: (native) => void changeTitleBar(native) } : undefined}
        onTheme={(value) => { theme = value; savePreference('theme', value); }}
        onColorblind={(on) => { colorblind = on; savePreference('colorblindDiff', String(on)); }}>
        {#snippet ai()}
          {#if desktop}
            <AiSettings client={aiSettings} on={aiDrafts} {assist} {draftRoute} {reviewRoute} onToggle={setAiDrafts} onRoute={setRoute} />
          {/if}
        {/snippet}
        {#snippet folders()}
          <UntrustedFolders client={shellClient} scanning={catalog.scanning} onTrusted={() => void catalog.scanAll()} />
          <MissingRepositories client={shellClient} repositories={catalog.repositories} onForgotten={(id, rootIds) => catalog.forget(id, rootIds)} />
        {/snippet}
        {#snippet about()}<About client={shellClient} />{/snippet}
      </SettingsPage>
    {:else if gitReport?.problem}
      <GitSetup client={shellClient} report={gitReport} onReport={(report) => {
        gitReport = report;
        if (!report.problem) void initialize();
      }} />
    {:else if page === 'cleanup'}
      {#await import('./components/CleanupPane.svelte')}
        <p class="muted" role="status">{t('app.openingCleanup')}</p>
      {:then module}
        <module.default onBack={closeCleanup} onReview={openWork}
          roots={catalog.roots} discoveryIssues={catalog.issues} draftCheckouts={drafts.checkouts} selectedCheckout={targetId}
          onAdd={() => catalog.chooseFolder()} onRefresh={() => catalog.scanAll()}
          discoveryBusy={initializing || catalog.scanning} readsBusy={workQueue.running || sessions.reading} />
      {:catch}
        <button class="button" onclick={closeCleanup}><ArrowLeft /> {t('app.back')}</button>
        <p role="alert">{t('app.cleanupFailed')}</p>
      {/await}
    {:else if page === 'compare' && target && status?.head && workspace}
      {#key target.checkout.id}
        <workspace.BranchCompare checkoutId={target.checkout.id} head={status.head} base={targetPage?.base ?? null} client={reviewClient} {theme} {colorblind}
          onBack={() => showTab('Review')} />
      {/key}
    {:else if target}
      <ReviewPane
        checkout={target.checkout}
        available={target.checkout.available && target.repository.available}
        count={targetPage ? unreadCount(targetPage) : undefined}
        {tab}
        pending={updated !== undefined}
        onRefresh={showNewest}
        onTab={(value) => { tab = value; }}
      >
        {#snippet reviewPage(tabBar)}
          {#if targetPage && workspace}
            {@const parts = workspace}
            {#key target.checkout.id}
              {@const id = target.checkout.id}
              {@const notify = notices.about(id)}
              <parts.ReviewPage
                checkoutId={id}
                places={sessions.places}
                drafts={drafts.notes}
                page={targetPage}
                revision={sessions.revision(id)}
                client={reviewClient}
                {theme}
                {colorblind}
                context={`${target.repository.name} · ${checkoutLabel(target.checkout)}\n${target.checkout.path}`}
                nextReview={nextReviewId ? work.all.get(nextReviewId) : undefined}
                onNextReview={openNextReview}
                {updated}
                onRefresh={showNewest}
                onPage={(origin, version, update) => sessions.change(origin, version, update)}
                {notify}
                tabs={tabBar}
                listed={sideOpen}
                onOutline={(origin, shown) => { if (shown) outline = { ...shown, id: origin }; else if (outline?.id === origin) outline = undefined; }}
                notes={notesBy.get(id)}
                {notesClient}
                agent={target.checkout.tool}
                about={{ repository: target.repository.name, branch: targetBranch ?? checkoutLabel(target.checkout), folder: target.checkout.path }}
                onNotes={(origin, update) => notesBy.set(origin, update(notesBy.get(origin) ?? []))}
                ai={aiClient}
                aiTool={usable(assist?.reviewFindings) ?? undefined}
                walkTool={usable(assist?.readingOrder) ?? undefined}
                aiState={aiBy.get(id)}
                aiNoticed={aiReviewNotice}
                onAi={(origin, update) => aiBy.set(origin, update(aiBy.get(origin) ?? {}))}
                onAiNotice={(route) => acceptNotice('aiReviewNotice', route)}
              >
                {#snippet banner()}
                  {#if readError}
                    <div class="page-banner" role="alert">
                      <span>{t('app.staleChanges', { error: readError })}</span>
                      <button class="button bordered" onclick={() => refresh(id)}>{t('app.tryAgain')}</button>
                    </div>
                  {/if}
                  {#if status}
                    <parts.OperationPanel checkoutId={id} {status} {operations} busy={Boolean(running)} agent={target.checkout.tool} {notify}
                      about={{ repository: target.repository.name, branch: targetBranch ?? checkoutLabel(target.checkout), folder: target.checkout.path }}
                      onOpenInEditor={(path) => void workingFiles.open(id, path)} />
                  {/if}
                  {#if status}<parts.SetAsideLine checkoutId={id} branch={status.branch} files={workingFiles} busy={Boolean(running)} />{/if}
                {/snippet}
                {#snippet blankActions()}
                  <div class="blank-actions">
                    {#if status?.hasRemote}<button class="button bordered" disabled={Boolean(running)} onclick={() => sync.fetch(id)}>{t('commands.fetch')}</button>{/if}
                    {#if status?.head}<button class="button bordered" onclick={() => showTab('History')}>{t('commands.showHistory')}</button>{/if}
                  </div>
                {/snippet}
                {#snippet fileActions({ item, line, close })}
                  <FileActions checkoutId={id} folder={target.checkout.path} path={item.path} {line} deleted={item.file.status === 'deleted'}
                    change={item.section === 'uncommitted' ? status?.files.find((file) => file.path === item.path) : undefined} files={workingFiles} busy={Boolean(running)} {close}
                    onFileHistory={openFileHistory} />
                {/snippet}
                {#snippet actions()}
                  {#if status && step}
                    <parts.NextStep bind:this={nextStepBox} checkoutId={id} repository={target.repository.name} folder={target.checkout.path} {status} page={targetPage} {step}
                      {gh} {assist} {aiNotice} {commitClient} client={nextClient} {drafts} {writes} {updated} onRefresh={showNewest}
                      bind:last={() => commits.get(id), (value) => commits.set(id, value)}
                      bind:opened={() => opened.get(id), (value) => opened.set(id, value)}
                      onAnyway={() => { skippedWait = id; }}
                      onComplete={() => {
                        if (skippedWait === id) skippedWait = undefined;
                        refresh(id);
                      }}
                      onPullRequest={() => readPullRequest(id)}
                      onNotice={(route) => acceptNotice('aiNotice', route)}
                      approveUpstream={(now) => upstreamDialog.approve(now)}
                      onDiverged={() => divergedDialog.show()}
                      onPublishRepository={() => publishDialog.show(id, status)}
                      onCreateBranch={createBranchHere}
                      onCleanup={target.checkout.main ? undefined : showCleanup}
                      mergeMenu={mergeBase ? mergeEntries : undefined}
                      {notify}>
                      {#snippet folderMenu(close)}
                        <button class="menu-item" onclick={() => { close(); workingFiles.askSetAside(id); }}><span>{t('commands.setAside')}</span></button>
                        <button class="menu-item" onclick={() => { close(); workingFiles.askDiscard(id); }}><span>{t('commands.discard')}</span></button>
                      {/snippet}
                      {#snippet operation(at)}
                        <parts.OperationStep operation={at.operation} unfinished={operations.get(id)} busy={Boolean(running)} {updated} onRefresh={showNewest}
                          onFinish={(how) => void operations.finish(id, how)} />
                      {/snippet}
                    </parts.NextStep>
                  {/if}
                {/snippet}
              </parts.ReviewPage>
            {/key}
          {:else}
            <div class="page-bar">{@render tabBar()}</div>
            <div class="review-placeholder">
              {#if readError || workspaceError}
                <h2>{t('app.changesFailed')}</h2>
                <p>{readError || workspaceError}</p>
                <button class="button bordered" onclick={readError ? showNewest : loadWorkspace}>{t('app.tryAgain')}</button>
              {:else}
                <h2 role="status">{t('app.readingChanges')}</h2>
              {/if}
            </div>
          {/if}
        {/snippet}
        {#snippet otherView(view, checkout)}
          <!-- Not keyed by revision: both catch up in place, so what was selected or opened stays. -->
          {#if workspace}{@const parts = workspace}{#key `${checkout.id}\0${view}`}
            {#if view === 'History'}
              <parts.HistoryPane checkoutId={checkout.id} head={status?.head ?? null} client={reviewClient} notify={notices.about(checkout.id)}
                search={historyClient.search} file={followed} onFile={openFileHistory}>
                {#snippet renderPatch(item)}
                  {#key item.patch}
                    <parts.HistoryReview {item} client={reviewClient} {theme} {colorblind}
                      onMarked={(id) => sessions.reconcileMarks(id).catch(() => notices.about(id)(t('app.reviewMarksFailed')))} />
                  {/key}
                {/snippet}
                {#snippet commitActions({ commit, isHead, close })}
                  <parts.CommitActions checkoutId={checkout.id} {commit} {isHead} {status} {site} busy={Boolean(running)} client={historyClient}
                    notify={notices.about(checkout.id)} {close} onUndo={() => void undoLastCommit(commit)}
                    onCreateBranchFrom={(oid) => branches.askCreate(checkout.id, { start: { oid, subject: commit.subject || t('history.noSubject') } })}
                    onRevert={() => { if (status) void historyWrites.revert(checkout.id, { head: status.head, branch: status.branch }, commit); }} />
                {/snippet}
              </parts.HistoryPane>
            {:else}
              <parts.FilesPane checkoutId={checkout.id} client={reviewClient} revision={sessions.revision(checkout.id)} files={status?.files ?? []} {theme}>
                {#snippet fileActions({ path, committed, close })}
                  <FileActions checkoutId={checkout.id} folder={checkout.path} {path} files={workingFiles} busy={Boolean(running)} {close}
                    onFileHistory={committed ? openFileHistory : undefined}
                    web={site && committed ? { label: t('history.viewOn', { site }), open: () => void openWeb({ kind: 'file', path, line: null }) } : undefined} />
                {/snippet}
              </parts.FilesPane>
            {/if}
          {/key}{/if}
        {/snippet}
      </ReviewPane>
    {:else}
      <EmptyWorkspace {catalog} {desktop} {initializing} {startupError} onRetry={initialize} onClone={() => clone.show()}
        empty={emptyFolder} onCreate={(path) => createDialog.show(path)} />
    {/if}
  </main>

  {#if page !== 'settings' && (catalog.scanning && target || catalog.issues.length || startupError && target)}
    <div class="background-status" role="status">
      {#if startupError && target}<span>{startupError}</span>{/if}
      {#if catalog.scanning && target}<span>{t('app.findingRepositories')}</span>{/if}
      {#if catalog.issues.length}<button class="text-button" onclick={showSettings}>{t('app.scanIssues')}</button>{/if}
    </div>
  {/if}

  <NoticeStack {notices} current={targetId} {nameOf}>
    <CloneRepository bind:this={clone} {client} lastParent={cloneParent}
      onStart={() => { cloneStarted = { revision: selectionRevision, id: targetId, page }; }}
      onComplete={completeClone} onOpen={openClonedCheckout} />
  </NoticeStack>

  <CheckoutPicker bind:this={picker} repositories={catalog.repositories} summaries={workQueue.summaries} {work} writing={writingIds}
    onCommands={() => palette.show()} selectedId={targetId} onSelect={selectCheckout} />
  <WorkMenu bind:this={workMenu} bind:dirty={localEdits} {work} {incomplete} {checking} writing={writingIds} marking={folderMarks.busy} onMark={markFolders}
    selectedId={page === 'review' ? targetId : undefined}
    onRetry={() => workQueue.readAll()} onOpen={openWork} onSearch={() => picker.show()} />
  <CommandPalette bind:this={palette} {actions} />
  <ShortcutSheet bind:this={shortcuts} {actions} />
  <UpstreamDialog bind:this={upstreamDialog} />
  <RevertDialog bind:this={revertDialog} />
  <CreateRepository bind:this={createDialog} {client} setup={setupClient} onCreated={openCreated} />
  <PublishRepository bind:this={publishDialog} setup={setupClient} {writes} notify={(id) => notices.about(id)}
    onPublished={(id, url) => notices.about(id)(t('setup.publish.done', { url: url.replace('https://', '') }), {
      tone: 'success', action: { label: t('history.viewOn', { site: siteName(url) }), run: () => void historyClient.openWeb(id, { kind: 'repository' }).catch((error: unknown) => notices.about(id)(errorText(error))) },
    })} />
  <BranchDialogs {branches} changed={status ? changedPaths(status) : 0} writing={Boolean(running)} />
  <WorkingFilesDialogs files={workingFiles} branch={status?.branch ?? null} writing={Boolean(running)} />
  <MergeDialog {merging} busy={Boolean(running)} onSetAside={async (id) => {
    const now = sessions.status(id);
    if (!now) return false;
    return (await writes.run(id, 'stash', () => workingFiles.putAside(id, seenIn(now)))).ok;
  }} />
  <MergeIntoDialog {merging} busy={Boolean(running)} onOpen={selectCheckout} />
  <DivergedDialog bind:this={divergedDialog} {status} onMerge={() => { if (targetId) void merging.start(targetId, { kind: 'upstream' }); }} replacement={() => sync.replacement(targetId ?? '')}
    onReplace={async (reviewed) => {
      const id = targetId;
      if (!id) return undefined;
      const error = await sync.forcePush(id, reviewed);
      if (!error || id === targetId) return error;
      notices.about(id)(error);
      return undefined;
    }} />
</div>
