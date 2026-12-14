<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { isTauri } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import {
    ArrowDown, ArrowLeft, ArrowUp, ChevronDown, Clipboard, FolderGit2, FolderOpen, FolderPlus,
    GitBranch, GitFork, HardDrive, PanelLeft, Search, Settings2, SquareTerminal, X,
  } from '@lucide/svelte';
  import CheckoutPicker from './components/CheckoutPicker.svelte';
  import CloneRepository from './components/CloneRepository.svelte';
  import BranchCompare from './components/BranchCompare.svelte';
  import { openMenu, menuKeys } from './components/menu';
  import { ariaShortcut, fileManager, mac, platform, primaryKey, shortcutLabel } from './platform';
  import type { ReadingPlace } from './review-page';
  import FilesPane from './components/FilesPane.svelte';
  import HistoryPane from './components/HistoryPane.svelte';
  import HistoryReview from './components/HistoryReview.svelte';
  import NextStep from './components/NextStep.svelte';
  import ReviewPage from './components/ReviewPage.svelte';
  import ReviewPane from './components/ReviewPane.svelte';
  import WindowControls from './components/WindowControls.svelte';
  import WorkMenu from './components/WorkMenu.svelte';
  import WorkSidebar from './components/WorkSidebar.svelte';
  import { checkoutLabel, choicesFor, repoPathQualifier, toolNames } from './checkouts';
  import { createClient, hasDesktopTransport } from './client';
  import type { CheckoutStatus, CloneResult, Preference, Repository, RootFolder } from './client';
  import { createCommitClient } from './commit-client';
  import type { CommitMemory } from './commit-client';
  import AiSettings from './components/AiSettings.svelte';
  import { createAiSettingsClient, createNextStepClient, usable, withNotice } from './next-step-client';
  import type { Assist, GhState, PullRequestMemory } from './next-step-client';
  import { isWriting, nextStep, SETTLE_MS } from './next-step';
  import { STACK_ID } from './message-stack';
  import { createNotesClient } from './notes-client';
  import { createAiReviewClient } from './ai-review-client';
  import type { AiState } from './ai-review';
  import type { Note, NoteTarget } from './notes';
  import { createReviewClient } from './review-client';
  import type { HandoffTool, ReviewClient, ReviewPage as WorkPage, SyncAction } from './review-client';
  import { changedFiles, unreadCount } from './review-page';
  import { currentBranch, readWorkBatches, recentWork, workName, workOrder } from './recent-work';
  import type { WorkSummary } from './recent-work';

  type Page = 'review' | 'settings' | 'compare' | 'cleanup';
  type Sidebar = 'open' | 'collapsed';
  type Theme = 'system' | 'dark' | 'light';
  type ReviewTab = 'Review' | 'History' | 'Files';
  interface ReviewState {
    pending?: CheckoutStatus;
    page?: WorkPage;
    error?: string;
  }
  interface ScanState {
    running: boolean;
    warning?: string;
  }

  const desktop = hasDesktopTransport();
  const nativeWindow = isTauri();
  const client = createClient();
  const commitClient = createCommitClient();
  const reviewClient = countingViewed(createReviewClient());
  const nextClient = createNextStepClient();
  const notesClient = createNotesClient();
  /** Each checkout's notes on lines, read from the store when it is first shown. */
  const notesBy = new SvelteMap<string, Note[]>();
  const drafts = new SvelteMap<string, { target: NoteTarget; text: string; revision: number }>();
  const draftCheckouts = $derived([...drafts].filter(([, draft]) => draft.text.trim()).map(([id]) => id));
  const places = new Map<string, ReadingPlace>();
  let localEdits = $state(false);
  const aiClient = createAiReviewClient();
  /** What Claude said about each checkout: on screen only, never stored. */
  const aiBy = new SvelteMap<string, AiState>();
  const notesRead = new Set<string>();
  const scans = new SvelteMap<number, ScanState>();
  const reviews = new SvelteMap<string, ReviewState>();
  const displayedStatuses = new SvelteMap<string, CheckoutStatus>();
  const pages = new SvelteMap<string, WorkPage>();
  const revisions = new SvelteMap<string, number>();
  /** Each checkout's last commit, so its Undo survives a tab switch and an empty page. */
  const commits = new SvelteMap<string, CommitMemory | undefined>();
  /** Each checkout's last pull request action, for its message. */
  const opened = new SvelteMap<string, PullRequestMemory | undefined>();
  /** When the watcher last saw a folder's own files change. */
  const writes = new SvelteMap<string, number>();
  /** Skip only this checkout's current quiet period. Another save reinstates it. */
  let skippedWait = $state<string>();
  /** gh and the pull request, read when a checkout is opened or fetched. */
  const ghStates = new SvelteMap<string, GhState>();
  const pullRequestsRead = new Set<string>();
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let settleClock = $state(Date.now());
  let assist = $state.raw<Assist>();
  let aiNotice = $state<string>();
  let aiReviewNotice = $state<string>();
  /** The routes chosen in Settings › AI, as keys. The backend checks each request against them. */
  let draftRoute = $state('claude-subscription');
  let reviewRoute = $state('claude-subscription');
  const aiSettings = createAiSettingsClient();
  const summaries = new SvelteMap<string, WorkSummary>();
  const queuedScans = new Set<number>();
  const queuedStatus = new Set<string>();
  const readingStatus = new SvelteSet<string>();
  const applyingStatus = new Set<string>();
  const preferenceWrites = new Map<Preference, Promise<void>>();
  const queuedWork = new Set<string>();
  const requestedWork = new Set<string>();
  let workTimer: ReturnType<typeof setTimeout> | undefined;
  let workRunning = $state(false);
  const missingWork = new SvelteSet<string>();
  let workChecked = 0;
  let catalogRevision = 0;
  let disposed = false;

  let roots = $state.raw<RootFolder[]>([]);
  let repositories = $state.raw<Repository[]>([]);
  let initializing = $state(desktop);
  let choosing = $state(false);
  let removing = $state<number>();
  let startupError = $state('');
  let notice = $state('');
  let clone: ReturnType<typeof CloneRepository>;
  let checkoutTrigger: HTMLButtonElement | undefined = $state();
  let cleanupButton: HTMLButtonElement | undefined = $state();
  let workButton: HTMLButtonElement | undefined = $state();
  let cloneParent = $state('');
  let selectionRevision = 0;
  let cloneStarted = { revision: 0, id: undefined as string | undefined, page: 'review' as Page };
  let savedCheckoutId = $state<string>();
  let previousCheckoutId = $state<string>();
  let page = $state<Page>('review');
  let preferenceReturnPage: Exclude<Page, 'settings'> = 'review';
  let cleanupReturnPage: Exclude<Page, 'cleanup'> = 'review';
  let tab = $state<ReviewTab>('Review');
  let theme = $state<Theme>('system');
  let colorblind = $state(false);
  /** Whether the agent CLI may draft commit messages and pull requests. On unless turned off. */
  let aiDrafts = $state(true);
  // Linux starts with the system title bar (see tauri.linux.conf.json); Windows starts integrated.
  let nativeTitleBar = $state(platform === 'linux');
  let changingTitleBar = $state(false);
  let sidebar = $state<Sidebar>('open');
  let narrow = $state(false);
  let workBusy = $state(false);
  const checking = $derived(page === 'cleanup' ? 'paused' : initializing || workBusy);
  let clock = $state(Date.now());
  let picker: ReturnType<typeof CheckoutPicker>;
  let workMenu: ReturnType<typeof WorkMenu>;
  let commands: HTMLDialogElement;
  let handoff: HTMLDialogElement;
  let copyPath = $state('');
  let handoffId = $state<string>();
  let handoffTool = $state('');
  let syncing = $state<string>();
  let syncTarget = $state.raw<{ id: string; status: CheckoutStatus; token?: string; error?: string }>();
  let commandQuery = $state('');

  const choices = $derived(choicesFor(repositories));
  const incomplete = $derived(choices.filter(({ repository, checkout }) =>
    repository.available && checkout.available && missingWork.has(checkout.id)).length);
  // macOS keeps its own window buttons over the top-left corner, and the page draws the rest of the title bar.
  const macTitleBar = nativeWindow && mac;
  const integratedTitleBar = $derived(nativeWindow && !mac && !nativeTitleBar);
  const shownRepositories = $derived(repositories.filter((repo) => !repo.hidden));
  const hiddenRepositories = $derived(repositories.filter((repo) => repo.hidden));
  const target = $derived(choices.find(({ checkout }) => checkout.id === savedCheckoutId)
    ?? choices.find(({ checkout, repository }) => checkout.available && repository.available)
    ?? choices[0]);
  const targetId = $derived(target?.checkout.id);
  const firstRun = $derived(!target && !roots.length && page === 'review');
  const work = $derived(recentWork(repositories, summaries, clock, targetId, notesBy, drafts));
  const pendingNotes = $derived([...work.all.values()].reduce((sum, row) => sum + row.noteCount, 0));
  // A narrow window has no room for the list beside the review, whatever was chosen.
  const sideOpen = $derived(sidebar === 'open' && !narrow);
  const review = $derived(targetId ? reviews.get(targetId) : undefined);
  const displayedStatus = $derived(targetId ? displayedStatuses.get(targetId) : undefined);
  const targetPage = $derived(targetId ? pages.get(targetId) : undefined);
  const pendingFiles = $derived(review?.pending ? (targetPage && review.page ? changedFiles(targetPage, review.page) : 0) : undefined);
  const syncAction = $derived.by<SyncAction | undefined>(() => {
    const status = displayedStatus;
    if (!status?.head || !status.branch || !status.upstream) return undefined;
    return status.behind > 0 ? 'pull_fast_forward' : status.ahead > 0 ? 'push' : 'fetch';
  });
  const writingIds = $derived(new Set([...writes].filter(([, at]) => isWriting(at, settleClock)).map(([id]) => id)));
  const targetTool = $derived(target?.checkout.tool ? toolNames[target.checkout.tool] : target?.checkout.main ? 'Something' : 'An agent');
  const step = $derived(targetId && displayedStatus && targetPage ? nextStep({
    status: displayedStatus,
    branchCommits: targetPage.base ? targetPage.sections.filter((section) => section.kind === 'commit').length : 0,
    unread: unreadCount(targetPage),
    base: targetPage.base,
    writing: writingIds.has(targetId),
    anyway: skippedWait === targetId,
    tool: targetTool,
    gh: ghStates.get(targetId),
  }) : undefined);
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
      notice = `Couldn’t read the notes. ${message(error)}`;
    });
  });
  const reviewedSync = $derived(syncTarget?.id === targetId && syncTarget?.status === displayedStatus ? syncTarget : undefined);

  $effect(() => {
    const id = targetId;
    const status = displayedStatus;
    if (!desktop || !id || !syncAction || !status || status.operation || !reviewClient.reviewSyncTarget) return;
    let stale = false;
    void reviewClient.reviewSyncTarget(id, status).then((token) => {
      if (!stale) syncTarget = { id, status, token };
    }, (error: unknown) => {
      if (!stale) syncTarget = { id, status, error: message(error) };
    });
    return () => { stale = true; };
  });
  const scanning = $derived([...scans.values()].some((scan) => scan.running));
  const scanWarnings = $derived([...scans.values()].filter((scan) => scan.warning).length);
  const discoveryIssues = $derived(roots.flatMap((root) => {
    const warning = scans.get(root.id)?.warning;
    return warning ? [{ path: root.path, message: warning }] : [];
  }));
  const previousCheckout = $derived(choices.find(({ checkout, repository }) =>
    checkout.id === previousCheckoutId && checkout.available && repository.available));
  const nextReviewId = $derived.by(() => {
    const order = workOrder(work, writingIds);
    const index = targetId ? order.indexOf(targetId) : -1;
    return order.slice(index + 1).concat(order.slice(0, Math.max(index, 0))).find((id) => id !== targetId);
  });
  const targetSummary = $derived(targetId ? summaries.get(targetId) : undefined);
  const targetBranch = $derived(!target ? null
    : displayedStatus ? displayedStatus.branch : currentBranch(target.checkout, targetSummary));
  const targetName = $derived(target ? targetBranch ?? workName(target.checkout, targetSummary) : '');
  // Keep the full branch name, with a quieter prefix.
  const branchSlash = $derived(targetBranch ? targetBranch.indexOf('/') + 1 : 0);
  const repoQualifier = $derived(target ? repoPathQualifier(target.repository, shownRepositories) : undefined);
  const where = $derived(target ? [
    target.checkout.main ? 'Main folder' : '',
    work.all.get(target.checkout.id)?.folder ? `folder ${work.all.get(target.checkout.id)?.folder}` : '',
  ].filter(Boolean).join(' · ') : '');

  function message(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  function savePreference(key: Preference, value: string) {
    if (!desktop) return;
    const previous = preferenceWrites.get(key) ?? Promise.resolve();
    const write = previous.then(() => client.setPreference(key, value)).catch((error) => {
      notice = `Couldn’t save the setting. ${message(error)}`;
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
      aiBy.clear();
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
    if (!on) aiBy.clear();
    savePreference('aiDrafts', on ? 'on' : 'off');
    await preferenceWrites.get('aiDrafts');
    await loadAssist();
  }

  /** A file marked viewed changes the counts of every checkout that shows it. */
  function countingViewed(inner: ReviewClient): ReviewClient {
    const { setViewed } = inner;
    if (!setViewed) return inner;
    return {
      ...inner,
      setViewed: async (checkoutId, identity, viewed) => {
        const result = await setViewed(checkoutId, identity, viewed);
        const repository = repositories.find((repo) => repo.checkouts.some((checkout) => checkout.id === checkoutId));
        queueWork([checkoutId, ...(repository?.checkouts ?? [])
          .filter((checkout) => summaries.get(checkout.id)?.toReview).map((checkout) => checkout.id)]);
        return result;
      },
    };
  }

  function queueWork(ids: Iterable<string>, delay = 1500) {
    if (!desktop || !reviewClient.recentWork) return;
    for (const id of ids) queuedWork.add(id);
    if (!queuedWork.size || page === 'cleanup') return;
    workBusy = true;
    workTimer ??= setTimeout(() => {
      workTimer = undefined;
      void runWork();
    }, delay);
  }

  async function runWork() {
    if (workRunning || disposed || !reviewClient.recentWork || page === 'cleanup') return;
    // A repository's checkouts go together, main folder first, so commits
    // that several of them hold are counted once.
    const ids = repositories.filter((repository) => repository.available && !repository.hidden)
      .flatMap((repository) => [...repository.checkouts].sort((a, b) => Number(b.main) - Number(a.main)))
      .filter((checkout) => checkout.available && queuedWork.has(checkout.id)).map((checkout) => checkout.id);
    queuedWork.clear();
    if (!ids.length) {
      workBusy = false;
      return;
    }
    workRunning = true;
    let paused = false;
    const missed = await readWorkBatches(ids, reviewClient.recentWork, item => {
      missingWork.delete(item.checkoutId);
      summaries.set(item.checkoutId, item);
    }, () => {
      paused ||= page === 'cleanup';
      return disposed || paused;
    });
    workRunning = false;
    if (disposed) return;
    if (paused) {
      // The unread portion is still queued, not a failed summary.
      queueWork(missed, 300);
      return;
    }
    clock = Date.now();
    for (const id of missed) {
      summaries.delete(id);
      missingWork.add(id);
    }
    if (queuedWork.size) queueWork([], 300);
    else workBusy = false;
  }

  /** Reads the checkouts that have not been read yet. */
  function queueNewWork() {
    const fresh = choices.filter(({ checkout, repository }) =>
      checkout.available && repository.available && !requestedWork.has(checkout.id)).map(({ checkout }) => checkout.id);
    fresh.forEach((id) => requestedWork.add(id));
    queueWork(fresh);
  }

  function refreshAllWork() {
    workChecked = Date.now();
    queueWork(choices.filter(({ checkout, repository }) => checkout.available && repository.available)
      .map(({ checkout }) => checkout.id), 0);
  }

  async function initialize() {
    initializing = true;
    startupError = '';
    const [rootResult, repositoryResult, preferenceResult] = await Promise.allSettled([
      client.getRoots(), client.listRepositories(), client.getPreferences(),
    ]);
    if (disposed) return;

    if (rootResult.status === 'fulfilled') roots = rootResult.value;
    if (repositoryResult.status === 'fulfilled') repositories = repositoryResult.value;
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
      const systemTitleBar = preferences.nativeTitleBar ? preferences.nativeTitleBar === 'true' : platform === 'linux';
      if (nativeWindow && !mac && systemTitleBar !== nativeTitleBar) void changeTitleBar(systemTitleBar, false);
      // Open on first run, then as the user left it.
      sidebar = preferences.sidebar === 'collapsed' ? 'collapsed' : 'open';
    }
    const failure = [rootResult, repositoryResult, preferenceResult].find((result) => result.status === 'rejected');
    if (failure?.status === 'rejected') startupError = `Couldn’t load the saved workspace. ${message(failure.reason)}`;
    initializing = false;
    loadTarget();
    loadAssist();
    workChecked = Date.now();
    roots.forEach((root) => void scan(root.id));
  }

  onMount(() => {
    const narrowWindow = window.matchMedia('(max-width: 900px)');
    const fit = () => { narrow = narrowWindow.matches; };
    fit();
    narrowWindow.addEventListener('change', fit);
    if (!desktop) return () => narrowWindow.removeEventListener('change', fit);
    void initialize();
    // Keeps "12 min" and the 3-day window current without reading anything.
    const ticking = setInterval(() => { clock = Date.now(); }, 60_000);
    // Coming back to the app is when a missed change would show.
    const returned = () => {
      if (document.visibilityState === 'visible' && !initializing && Date.now() - workChecked > 5 * 60_000) refreshAllWork();
    };
    window.addEventListener('focus', returned);
    let unlisten: (() => void) | undefined;
    void client.watch(({ checkoutIds, rootIds, writingIds: writing }) => {
      if (disposed) return;
      if (writing?.length) {
        const at = Date.now();
        if (skippedWait && writing.includes(skippedWait)) skippedWait = undefined;
        writing.forEach((id) => writes.set(id, at));
        settle();
      }
      rootIds.filter((id) => roots.some((root) => root.id === id)).forEach((id) => void scan(id));
      for (const id of checkoutIds) invalidateStatus(id);
      queueWork(checkoutIds);
    }).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    }).catch((error) => {
      if (!disposed) notice = `Live updates aren’t available. ${message(error)}`;
    });
    return () => {
      disposed = true;
      unlisten?.();
      clearInterval(ticking);
      clearTimeout(workTimer);
      clearTimeout(settleTimer);
      window.removeEventListener('focus', returned);
      narrowWindow.removeEventListener('change', fit);
    };
  });

  /** "Still writing" ends a while after the last file event; nothing is read to know it. */
  function settle() {
    clearTimeout(settleTimer);
    settleClock = Date.now();
    const next = Math.min(...[...writes.values()].map((at) => at + SETTLE_MS).filter((at) => at > settleClock));
    if (Number.isFinite(next)) settleTimer = setTimeout(settle, next - settleClock + 50);
  }

  /** Reads gh and the pull request for a checkout. Only on opening, a fetch, or the app's own pull request actions. */
  async function readPullRequest(id: string) {
    const status = displayedStatuses.get(id);
    if (!status?.hasRemote) return;
    pullRequestsRead.add(id);
    try {
      const state = await nextClient.pullRequest(id, status.branch);
      if (!disposed) ghStates.set(id, state);
    } catch (error) {
      if (!disposed) ghStates.set(id, { gh: 'unavailable', reason: message(error) });
    }
  }

  // Opening a checkout reads its pull request once its branch is known.
  $effect(() => {
    const id = targetId;
    if (desktop && id && displayedStatus && !pullRequestsRead.has(id)) void readPullRequest(id);
  });

  function mergeRepository(repository: Repository) {
    const previous = repositories.find((repo) => repo.id === repository.id);
    if (previous) {
      const rootIds = [...new Set([...previous.rootIds, ...repository.rootIds])];
      repositories = repositories.map((repo) => repo.id === repository.id ? { ...repository, rootIds } : repo);
    } else {
      repositories = [...repositories, repository];
    }
    loadTarget();
  }

  async function reconcileCatalog() {
    const revision = catalogRevision;
    try {
      const next = await client.listRepositories();
      if (disposed || revision !== catalogRevision || scanning) return;
      const byId = new Map(next.map((repo) => [repo.id, repo]));
      const stable = repositories.flatMap((repo) => {
        const updated = byId.get(repo.id);
        byId.delete(repo.id);
        return updated ? [updated] : [];
      });
      repositories = [...stable, ...byId.values()];
      loadTarget();
    } catch (error) {
      if (!disposed && revision === catalogRevision) notice = `Couldn’t update the repository list. ${message(error)}`;
    }
  }

  async function scan(id: number) {
    if (scans.get(id)?.running) {
      queuedScans.add(id);
      return;
    }
    catalogRevision += 1;
    scans.set(id, { running: true });
    let warning: string | undefined;
    try {
      const result = await client.scanRoot(id, (update) => {
        if (disposed || !roots.some((root) => root.id === id)) return;
        if (update.kind === 'repository') mergeRepository(update.repository);
        if (update.kind === 'warning') warning ??= `${update.path} · ${update.message}`;
      }, page === 'cleanup');
      if (!result.complete) warning ??= 'The scan did not finish.';
    } catch (error) {
      warning = message(error);
    }
    if (disposed || !roots.some((root) => root.id === id)) return;
    scans.set(id, { running: false, warning });
    if (queuedScans.delete(id)) void scan(id);
    else if (!scanning) void reconcileCatalog();
  }

  async function chooseFolder() {
    if (choosing) return;
    choosing = true;
    notice = '';
    try {
      const path = await client.chooseFolder();
      if (!path) return;
      const root = await client.addRoot(path);
      if (!roots.some(({ id }) => id === root.id)) roots = [...roots, root];
      await scan(root.id);
    } catch (error) {
      notice = `Couldn’t add the folder. ${message(error)}`;
    } finally {
      choosing = false;
    }
  }

  async function removeFolder(root: RootFolder) {
    if (removing !== undefined || scans.get(root.id)?.running) return;
    removing = root.id;
    try {
      await client.removeRoot(root.id);
      catalogRevision += 1;
      roots = roots.filter(({ id }) => id !== root.id);
      scans.delete(root.id);
      repositories = repositories.flatMap((repo) => {
        const rootIds = repo.rootIds.filter((id) => id !== root.id);
        return rootIds.length ? [{ ...repo, rootIds }] : [];
      });
      loadTarget();
      if (!scanning) await reconcileCatalog();
    } catch (error) {
      notice = `Couldn’t remove the folder from the client. ${message(error)}`;
    } finally {
      removing = undefined;
    }
  }

  // Ordinary status and Recent work reads can update shared index timestamps.
  // Keep discovery live, but defer those reads while Free up space is open.
  const deferredStatus = new Set<string>();
  function invalidateStatus(id: string) {
    if (id === targetId) {
      if (page === 'cleanup') deferredStatus.add(id);
      else void loadStatus(id);
    } else {
      // A shared ref event can name every sibling. Keep foreground slots for the reader.
      displayedStatuses.delete(id);
      reviews.delete(id);
      pages.delete(id);
      aiBy.delete(id);
      if (readingStatus.has(id)) queuedStatus.add(id);
    }
  }

  // Resume on the new page. Svelte effect teardowns still see the old page.
  let pausedForCleanup = false;
  $effect(() => {
    if (page === 'cleanup') {
      pausedForCleanup = true;
      clearTimeout(workTimer);
      workTimer = undefined;
      workBusy = false;
    } else if (pausedForCleanup) {
      pausedForCleanup = false;
      untrack(() => {
        for (const id of deferredStatus) invalidateStatus(id);
        deferredStatus.clear();
        loadTarget();
      });
    }
  });

  function loadTarget() {
    if (page === 'cleanup') return;
    queueNewWork();
    if (!target?.checkout.available || !target.repository.available) return;
    const id = target.checkout.id;
    if (!displayedStatuses.has(id) && !reviews.has(id) && !readingStatus.has(id)) void loadStatus(id);
  }

  async function loadStatus(id: string) {
    if (readingStatus.has(id)) {
      queuedStatus.add(id);
      return;
    }
    readingStatus.add(id);
    try {
      do {
        if (page === 'cleanup') {
          deferredStatus.add(id);
          break;
        }
        queuedStatus.delete(id);
        try {
          const [next, nextPage] = reviewClient.snapshot
            ? await reviewClient.snapshot(id)
            : [await client.checkoutStatus(id), await reviewClient.page?.(id)];
          if (disposed || (queuedStatus.has(id) && id !== targetId)) break;
          // An event during the first read requests a follow-up, without starving first paint.
          const previous = displayedStatuses.get(id);
          // Status cannot detect a second edit to an already-modified path.
          if (!applyingStatus.has(id) && previous && (previous.files.length || next.files.length || previous.head !== next.head)) {
            reviews.set(id, { pending: next, page: nextPage });
          } else {
            displayedStatuses.set(id, next);
            const current = pages.get(id);
            const sameBase = previous && previous.branch === next.branch && previous.head === next.head
              && !previous.files.length && !next.files.length && current && nextPage
              && current.before === nextPage.before && current.base === nextPage.base;
            if (sameBase && !applyingStatus.has(id)) pages.set(id, nextPage);
            else showPage(id, nextPage);
            reviews.delete(id);
          }
        } catch (error) {
          if (!disposed && !queuedStatus.has(id)) reviews.set(id, { ...reviews.get(id), error: message(error) });
        }
      } while (!disposed && id === targetId && queuedStatus.has(id));
    } finally {
      readingStatus.delete(id);
      queuedStatus.delete(id);
      applyingStatus.delete(id);
    }
  }

  // A history mark can describe a different patch than the aggregate review.
  // Ask Git for the matching states without replacing a pending working tree.
  async function reconcileHistoryMark(id: string) {
    const previous = pages.get(id);
    if (!previous || !reviewClient.page) return;
    try {
      const fresh = await reviewClient.page(id);
      if (previous !== pages.get(id) || fresh.head !== previous.head || fresh.before !== previous.before) return;
      const committed = new Map(fresh.sections.flatMap(section => section.files)
        .filter(file => file.source === 'committed').map(file => [JSON.stringify(file.path), file]));
      const next = { ...previous, sections: previous.sections.map(section => ({
        ...section, files: section.files.map(file => file.source === 'committed'
          ? committed.get(JSON.stringify(file.path)) ?? file : file),
      })) };
      pages.set(id, { ...next, toReview: unreadCount(next) });
    } catch {
      notice = 'Couldn’t update review marks. Refresh changes to try again.';
    }
  }

  function applyStatus() {
    if (!targetId) return;
    if (review?.pending && !review.error) {
      displayedStatuses.set(targetId, review.pending);
      showPage(targetId, review.page);
      reviews.delete(targetId);
    } else refreshStatus(targetId);
  }

  /** A newer read of a page replaces what is on screen only here, so nothing moves under the reader. */
  function showPage(id: string, next: WorkPage | undefined) {
    if (!next) return;
    // Working files can change without a new HEAD or status code.
    if (pages.has(id)) aiBy.delete(id);
    const revision = (revisions.get(id) ?? 0) + 1;
    const saved = places.get(id);
    // A watcher evicted this inactive checkout. Keep its anchor, never its old patch or folds.
    if (!pages.has(id) && saved) places.set(id, { revision, at: saved.at, folds: [] });
    else places.delete(id);
    pages.set(id, next);
    revisions.set(id, revision);
  }

  function refreshStatus(checkoutId: string) {
    applyingStatus.add(checkoutId);
    void loadStatus(checkoutId);
    queueWork([checkoutId], 300);
  }

  /** Opens a piece of work where its unreviewed files are. */
  function openWork(id: string) {
    selectCheckout(id);
    tab = 'Review';
  }

  function selectCheckout(id: string) {
    if (!choices.some(({ checkout }) => checkout.id === id)) {
      notice = 'This checkout has been removed. Choose another checkout.';
      return;
    }
    if (id !== targetId) {
      skippedWait = undefined;
      previousCheckoutId = targetId;
      tab = 'Review';
      pullRequestsRead.delete(id);
    }
    selectionRevision += 1;
    savedCheckoutId = id;
    page = 'review';
    savePreference('selectedCheckout', id);
    loadTarget();
  }

  function completeClone({ root, repository }: Extract<CloneResult, { kind: 'complete' }>, parent: string) {
    // Read selection before merging, since finding the first checkout can
    // change the fallback selection by itself.
    const main = repository.checkouts.find((checkout) => checkout.main && checkout.available);
    const current = targetId;
    const keepReview = cloneStarted.revision !== selectionRevision || cloneStarted.page !== 'review'
      || page !== 'review' || (current && current !== cloneStarted.id && current !== main?.id);
    catalogRevision += 1;
    if (!roots.some(({ id }) => id === root.id)) roots = [...roots, root];
    mergeRepository(repository);
    void scan(root.id);
    cloneParent = parent;
    savePreference('cloneParent', parent);
    if (!main || keepReview) return main?.id;
    if (main.id === targetId && !cloneStarted.id) tab = 'Review';
    const focus = document.activeElement;
    selectCheckout(main.id);
    if (!cloneStarted.id) {
      void tick().then(() => {
        if (!focus?.isConnected && document.activeElement === document.body) checkoutTrigger?.focus();
      });
    }
  }

  async function openClonedCheckout(id: string) {
    selectCheckout(id);
    await tick();
    checkoutTrigger?.focus();
  }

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
      else checkoutTrigger?.focus();
    });
  }

  function showSettings() {
    if (page !== 'settings') returnFocus = document.activeElement as HTMLElement | null;
    if (page !== 'settings' && !(page === 'cleanup' && cleanupReturnPage === 'settings')) preferenceReturnPage = page;
    page = 'settings';
  }

  async function changeTitleBar(native: boolean, persist = true) {
    if (!nativeWindow || changingTitleBar) return;
    changingTitleBar = true;
    try {
      await getCurrentWindow().setDecorations(native);
      nativeTitleBar = native;
      if (persist) savePreference('nativeTitleBar', String(native));
    } catch {
      notice = 'Couldn’t change the title bar.';
    } finally {
      changingTitleBar = false;
    }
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

  async function setHidden(repository: Repository, hidden: boolean) {
    try {
      await client.setRepositoryHidden(repository.id, hidden);
      repositories = repositories.map((item) => item.id === repository.id ? { ...item, hidden } : item);
      if (hidden && !choices.some(({ checkout }) => checkout.id === savedCheckoutId)) savedCheckoutId = undefined;
      loadTarget();
    } catch (error) {
      notice = `Couldn’t update repository visibility. ${message(error)}`;
    }
  }

  function showCommands() {
    commandQuery = '';
    if (!commands.open) commands.showModal();
  }

  function commandKeys(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const buttons = [...commands.querySelectorAll('button')];
      if (!buttons.length) return;
      event.preventDefault();
      const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
      const next = event.key === 'ArrowDown' ? index + 1 : index < 0 ? buttons.length - 1 : index - 1;
      buttons[(next + buttons.length) % buttons.length].focus();
    } else if (event.key === 'Enter' && event.target instanceof HTMLInputElement) {
      event.preventDefault();
      commands.querySelector('button')?.click();
    }
  }

  function showHandoff() {
    if (!target) return;
    handoffId = target.checkout.id;
    handoffTool = target.checkout.tool ? toolNames[target.checkout.tool] : '';
    copyPath = target.checkout.path;
    openMenu(handoff);
  }

  async function copyCheckoutPath() {
    const path = copyPath;
    try {
      await navigator.clipboard.writeText(path);
      handoff.close();
      notice = 'Checkout path copied.';
    } catch {
      const field = handoff.querySelector('input');
      field?.focus();
      field?.select();
    }
  }

  async function openCheckout(tool: HandoffTool) {
    const id = handoffId;
    if (!id) return;
    handoff.close();
    try {
      await reviewClient.open(id, tool);
    } catch (error) {
      notice = message(error);
    }
  }

  async function syncCheckout(action = syncAction) {
    const id = targetId;
    const token = reviewedSync?.token;
    const destination = [target?.repository.name, targetName, target?.checkout.path].filter(Boolean).join(' · ');
    const feedback = (text: string) => targetId === id ? text : `${destination} — ${text}`;
    if (!action || !id || !token || syncing) return;
    syncing = id;
    try {
      await reviewClient.sync(id, action, token);
      notice = feedback(action === 'push' ? 'Commits pushed.' : action === 'fetch' ? 'Upstream fetched.' : 'Checkout updated.');
      refreshStatus(id);
      if (action !== 'push') void readPullRequest(id);
    } catch (error) {
      notice = feedback(message(error));
    } finally {
      syncing = undefined;
    }
  }

  const actions = $derived([
    { label: 'Switch checkout', run: () => picker.show(target?.repository.id), shortcut: 'Ctrl+P', enabled: Boolean(choices.length) },
    { label: 'Previous checkout', run: () => { if (previousCheckout) selectCheckout(previousCheckout.checkout.id); }, enabled: Boolean(previousCheckout), shortcut: 'Ctrl+Shift+L' },
    { label: 'Next folder to review', run: openNextReview, shortcut: 'Ctrl+Shift+J', enabled: Boolean(nextReviewId) },
    { label: 'Add folder', run: chooseFolder, enabled: desktop && !choosing },
    { label: 'Clone repository', run: () => clone.show(), enabled: desktop && !initializing },
    { label: 'Hide current repository', run: () => { if (target) return setHidden(target.repository, true); }, enabled: Boolean(target) },
    { label: 'Refresh changes', run: applyStatus, enabled: Boolean(target?.checkout.available) },
    { label: 'Compare with branch', run: () => { page = 'compare'; }, enabled: Boolean(displayedStatus?.head) },
    { label: 'Fetch', run: () => syncCheckout('fetch'), enabled: Boolean(reviewedSync?.token && !syncing) },
    { label: 'Open in', run: showHandoff, enabled: Boolean(target) },
    { label: sideOpen ? 'Hide sidebar' : 'Show sidebar', run: toggleSidebar, enabled: desktop, shortcut: 'Ctrl+\\' },
    { label: 'Settings', run: showSettings, enabled: desktop },
    { label: 'Free up space', keywords: 'cleanup clean up storage disk', run: showCleanup, enabled: desktop },
  ].filter((action) => action.enabled && `${action.label} ${action.keywords ?? ''}`.toLowerCase().includes(commandQuery.trim().toLowerCase())));

  function openNextReview() {
    if (nextReviewId) openWork(nextReviewId);
  }

  function handleKeys(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || document.querySelector('dialog[open]')) return;
    if (primaryKey(event) && !event.shiftKey && !event.altKey && event.key.toLowerCase() === 'p' && choices.length) {
      event.preventDefault();
      picker.show(target?.repository.id);
      return;
    }
    if (primaryKey(event) && event.shiftKey && !event.altKey && event.key.toLowerCase() === 'j' && nextReviewId
        && !(event.target instanceof HTMLElement && event.target.closest('input, textarea, select, [contenteditable]'))) {
      event.preventDefault();
      openNextReview();
      return;
    }
    if (primaryKey(event) && event.shiftKey && !event.altKey && event.key.toLowerCase() === 'l' && previousCheckout) {
      event.preventDefault();
      selectCheckout(previousCheckout.checkout.id);
      return;
    }
    if (primaryKey(event) && !event.altKey && (
      event.key.toLowerCase() === 'k' || (event.shiftKey && event.key.toLowerCase() === 'p')
    )) {
      event.preventDefault();
      showCommands();
      return;
    }
    if (primaryKey(event) && !event.altKey && event.key === '\\' && desktop) {
      event.preventDefault();
      toggleSidebar();
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey ||
        (event.target instanceof HTMLElement && event.target.closest('input, textarea, select, [contenteditable]'))) return;
    if (event.key.toLowerCase() === 'r' && page === 'review' && review?.pending) applyStatus();
  }
</script>

<svelte:window onkeydown={handleKeys} />

{#snippet workspaceTools(buttonClass: 'button' | 'rail-button')}
  {#if desktop}
    <button class={buttonClass} bind:this={cleanupButton} aria-current={page === 'cleanup' ? 'page' : undefined}
      title="Free up space across projects" onclick={showCleanup}>
      <HardDrive /><span>Cleanup</span>
    </button>
  {/if}
  <button class={buttonClass} aria-current={page === 'settings' ? 'page' : undefined} onclick={showSettings}>
    <Settings2 /><span>Settings</span>
  </button>
{/snippet}

<div class={['shell', { 'side-collapsed': !sideOpen, welcome: firstRun, 'mac-title-bar': macTitleBar }]} data-theme={theme} data-colorblind={colorblind}>
  <header class={['toolbar', { 'integrated-toolbar': integratedTitleBar }]}>
    {#if target}
      <div class="crumb">
        <button class="chip checkout-trigger" bind:this={checkoutTrigger} aria-haspopup="dialog" aria-controls="checkout-picker"
          aria-keyshortcuts={ariaShortcut('Ctrl+P')} title={`Switch checkout · ${target.checkout.path}`}
          onclick={() => picker.show(target?.repository.id)}>
          <FolderGit2 />
          <b class="repo-name">{target.repository.name}{#if repoQualifier}{' '}<span class="qual">(in {repoQualifier})</span>{/if}</b>
          <GitBranch />
          <span class="branch">{#if branchSlash}<span class="prefix">{targetName.slice(0, branchSlash)}</span>{/if}{targetName.slice(branchSlash)}</span>
          {#if !targetBranch}<span class="detached">No branch</span>{/if}
          <ChevronDown />
        </button>
        {#if target.checkout.tool}<span class="where">{toolNames[target.checkout.tool]}</span>{/if}
        {#if where}<span class="where">{where}</span>{/if}
      </div>
    {:else}
      <picture class="app-name" data-tauri-drag-region={integratedTitleBar || macTitleBar ? '' : undefined}>
        {#if theme === 'system'}
          <source media="(prefers-color-scheme: dark)" srcset={`${import.meta.env.BASE_URL}brand/inline.svg`} />
        {/if}
        <img src={`${import.meta.env.BASE_URL}brand/${theme === 'dark' ? 'inline.svg' : 'inline-light.svg'}`}
          width="120" height="22" alt="GetContext" draggable="false" />
      </picture>
    {/if}
    {#if integratedTitleBar || macTitleBar}<div class="toolbar-drag" data-tauri-drag-region aria-hidden="true"></div>{/if}

    <div class="toolbar-actions">
      {#if target}
        {#if syncAction && syncAction !== 'fetch' && step?.kind !== 'push'}
          <button class="button" onclick={() => syncCheckout()} disabled={Boolean(syncing || !reviewedSync?.token)}
            title={displayedStatus?.operation ?? reviewedSync?.error ?? displayedStatus?.upstream ?? ''}>
            {#if syncAction === 'push'}<ArrowUp /> Push {displayedStatus?.ahead ?? ''}
            {:else}<ArrowDown /> Pull {displayedStatus?.behind ?? ''}{/if}
          </button>
        {/if}
        <button class="button outlined" aria-haspopup="dialog" aria-controls="handoff-dialog" onclick={showHandoff}>
          Open in <ChevronDown class="disclosure-icon" />
        </button>
      {/if}
      {#if firstRun}<button class="button" onclick={showSettings}><Settings2 /> Settings</button>{/if}
      {#if !target}<button class="button commands-trigger" aria-label="Commands" aria-haspopup="dialog" title={`Commands (${shortcutLabel('Ctrl+K')})`} onclick={showCommands}>
        <Search /> <span>Commands</span> <kbd>{shortcutLabel('Ctrl+K').replace('+', ' ')}</kbd>
      </button>{/if}
    </div>
    {#if integratedTitleBar}<WindowControls onError={(value) => { notice = value; }} />{/if}
  </header>

  {#if firstRun}
    <div class="welcome-rail"></div>
  {:else if sideOpen}
    <WorkSidebar bind:dirty={localEdits}
      {work} {incomplete} onRetry={refreshAllWork}
      selectedId={page === 'review' ? targetId : undefined}
      {checking}
      writing={writingIds}
      onOpen={openWork}
      onSearch={() => picker.show()}
      onHide={() => setSidebar('collapsed')}
    >
      {@render workspaceTools('button')}
    </WorkSidebar>
  {:else}
    <nav class="rail" aria-label="Workspace">
      <button
        class="rail-button"
        bind:this={workButton}
        aria-label={`Show recent work, ${work.count} to review${pendingNotes ? `, ${pendingNotes} notes to share` : ''}`}
        aria-haspopup={narrow ? 'dialog' : undefined}
        title={`Show recent work (${shortcutLabel('Ctrl+\\')})`}
        onclick={showWork}
      >
        <PanelLeft />{#if work.count}<span class="badge">{work.count}</span>{/if}<span>Work</span>
        {#if pendingNotes}<span class="rail-notes">{pendingNotes} {pendingNotes === 1 ? 'note' : 'notes'}</span>{/if}
      </button>
      <span class="grow"></span>
      {@render workspaceTools('rail-button')}
    </nav>
  {/if}

  <main class="main-content" aria-label="Workspace content">
    {#if page === 'settings'}
      <div class="settings-page">
        <header class="settings-title">
          <button class="button" aria-label="Back" title="Back" onclick={closeSettings}><ArrowLeft /></button>
          <h1 tabindex="-1" {@attach (node) => { node.focus(); }}>Settings</h1>
        </header>

        {#if desktop}
          <section class="settings-section" aria-labelledby="storage-heading">
            <h2 id="storage-heading">Storage</h2>
            <div class="setting-row">
              <span>Build files, worktrees and local branches</span>
              <button id="storage-cleanup" class="button bordered" onclick={showCleanup}>Free up space</button>
            </div>
          </section>
        {/if}

        {#if hiddenRepositories.length}
          <section class="settings-section" aria-labelledby="hidden-heading">
            <h2 id="hidden-heading">Hidden repositories</h2>
            {#each hiddenRepositories as repository (repository.id)}
              <div class="setting-row">
                <span title={repository.path}>{repository.name}</span>
                <button class="button bordered" onclick={() => setHidden(repository, false)}>Show repository</button>
              </div>
            {/each}
          </section>
        {/if}

        <section class="settings-section" aria-labelledby="appearance-heading">
          <h2 id="appearance-heading">Appearance</h2>
          <label class="setting-row">
            Theme
            <select value={theme} onchange={(event) => {
              theme = event.currentTarget.value as Theme;
              if (desktop) savePreference('theme', theme);
            }}>
              <option value="system">System</option>
              <option value="light">Light</option>
              <option value="dark">Dark</option>
            </select>
          </label>
          <label class="setting-row">
            Colorblind diff colors
            <input type="checkbox" checked={colorblind} onchange={(event) => {
              colorblind = event.currentTarget.checked;
              if (desktop) savePreference('colorblindDiff', String(colorblind));
            }} />
          </label>
          {#if nativeWindow && !mac}
            <label class="setting-row">
              {platform === 'windows' ? 'Use Windows title bar' : 'Use system title bar'}
              <input type="checkbox" checked={nativeTitleBar} disabled={changingTitleBar} onchange={(event) => changeTitleBar(event.currentTarget.checked)} />
            </label>
          {/if}
        </section>

        {#if desktop}
          <AiSettings client={aiSettings} on={aiDrafts} {assist} {draftRoute} {reviewRoute} onToggle={setAiDrafts} onRoute={setRoute} />
        {/if}

        {#if desktop}
          <section class="settings-section" aria-labelledby="folder-heading">
            <div class="section-heading">
              <h2 id="folder-heading">Repository folders</h2>
              <button class="button bordered" onclick={chooseFolder} disabled={choosing}><FolderPlus /> Add folder</button>
            </div>
            {#each roots as root (root.id)}
              {@const state = scans.get(root.id)}
              <div class="root-row">
                <div>
                  <div class="path" title={root.path}>{root.path}</div>
                  {#if root.checkoutOnly}<p class="muted">Cloned repository</p>{/if}
                  {#if state?.running}<p class="muted">Scanning…</p>{/if}
                  {#if state?.warning}<p class="warning-text">{state.warning}</p>{/if}
                </div>
                {#if state?.warning && !state.running}
                  <button class="button" onclick={() => scan(root.id)}>Retry scan</button>
                {/if}
                <button class="button" disabled={state?.running || removing !== undefined} aria-label={`Remove folder ${root.path} from client`} onclick={() => removeFolder(root)}>Remove</button>
              </div>
            {:else}
              <p class="muted">Add a parent folder to discover its Git repositories.</p>
            {/each}
          </section>
        {/if}
      </div>
    {:else if page === 'cleanup'}
      {#await import('./components/CleanupPane.svelte')}
        <p class="muted" role="status">Opening Free up space…</p>
      {:then module}
        <module.default onBack={closeCleanup} onReview={openWork}
          {roots} {discoveryIssues} {draftCheckouts} selectedCheckout={targetId} onAdd={chooseFolder}
          onRefresh={() => Promise.all(roots.map((root) => scan(root.id))).then(() => {})}
          discoveryBusy={initializing || scanning} readsBusy={workRunning || readingStatus.size > 0} />
      {:catch}
        <button class="button" onclick={closeCleanup}><ArrowLeft /> Back</button>
        <p role="alert">Couldn’t open Free up space. Reopen the app to try again.</p>
      {/await}
    {:else if page === 'compare' && target && displayedStatus?.head}
      {#key target.checkout.id}
        <BranchCompare checkoutId={target.checkout.id} head={displayedStatus.head} client={reviewClient} {theme} {colorblind}
          onBack={() => { page = 'review'; tab = 'Review'; }} />
      {/key}
    {:else if target}
      <ReviewPane
        checkout={target.checkout}
        available={target.checkout.available && target.repository.available}
        count={targetPage ? unreadCount(targetPage) : undefined}
        {tab}
        pending={pendingFiles !== undefined}
        onRefresh={applyStatus}
        onTab={(value) => { tab = value; }}
      >
        {#snippet reviewPage(tabBar)}
          {#if targetPage}
            {#key target.checkout.id}
              {@const id = target.checkout.id}
              <ReviewPage
                checkoutId={id}
                {places} {drafts}
                page={targetPage}
                revision={revisions.get(target.checkout.id) ?? 0}
                client={reviewClient}
                {theme}
                {colorblind}
                context={`${target.repository.name} · ${checkoutLabel(target.checkout)}\n${target.checkout.path}`}
                nextReview={nextReviewId ? work.all.get(nextReviewId) : undefined}
                onNextReview={openNextReview}
                updated={pendingFiles}
                onRefresh={applyStatus}
                onPage={(origin, version, update) => {
                  const previous = pages.get(origin);
                  if (!previous || revisions.get(origin) !== version) return;
                  const next = update(previous);
                  pages.set(origin, next);
                  return next;
                }}
                notify={(value) => { notice = value; }}
                tabs={tabBar}
                notes={notesBy.get(target.checkout.id)}
                {notesClient}
                agent={target.checkout.tool}
                about={{ repository: target.repository.name, branch: targetBranch ?? checkoutLabel(target.checkout), folder: target.checkout.path }}
                onNotes={(origin, update) => notesBy.set(origin, update(notesBy.get(origin) ?? []))}
                ai={aiClient}
                aiTool={usable(assist?.reviewFindings) ?? undefined}
                walkTool={usable(assist?.readingOrder) ?? undefined}
                aiState={aiBy.get(target.checkout.id)}
                aiNoticed={aiReviewNotice}
                onAi={(id, update) => aiBy.set(id, update(aiBy.get(id) ?? {}))}
                onAiNotice={(route) => acceptNotice('aiReviewNotice', route)}
              >
                {#snippet actions()}
                  {#if displayedStatus && step}
                    <NextStep checkoutId={id} repository={target.repository.name} folder={target.checkout.path} status={displayedStatus} page={targetPage} {step}
                      gh={ghStates.get(id)} {assist} {aiNotice} {commitClient} client={nextClient}
                      bind:last={() => commits.get(id), (value) => commits.set(id, value)}
                      bind:opened={() => opened.get(id), (value) => opened.set(id, value)}
                      onAnyway={() => { skippedWait = id; }}
                      onComplete={(wrote) => {
                        if (wrote === 'commit' && skippedWait === id) skippedWait = undefined;
                        refreshStatus(id);
                      }}
                      onPullRequest={() => void readPullRequest(id)}
                      onNotice={(route) => acceptNotice('aiNotice', route)}
                      notify={(value) => { notice = value; }} />
                  {/if}
                {/snippet}
              </ReviewPage>
            {/key}
          {:else}
            <div class="page-bar">{@render tabBar()}</div>
            <div class="review-placeholder">
              {#if review?.error}
                <h2>Couldn’t read the changes</h2>
                <p>{review.error}</p>
                <button class="button bordered" onclick={applyStatus}>Try again</button>
              {:else}
                <h2 role="status">Reading changes…</h2>
              {/if}
            </div>
          {/if}
        {/snippet}
        {#snippet otherView(view, checkout)}
          {#key `${checkout.id}\0${view}\0${revisions.get(checkout.id) ?? 0}`}
            {#if view === 'History'}
              <HistoryPane checkoutId={checkout.id} client={reviewClient}>
                {#snippet renderPatch(item)}
                  {#key item.patch}
                    <HistoryReview {item} onMarked={reconcileHistoryMark} client={reviewClient} {theme} {colorblind} />
                  {/key}
                {/snippet}
              </HistoryPane>
            {:else}
              <FilesPane checkoutId={checkout.id} client={reviewClient} />
            {/if}
          {/key}
        {/snippet}
      </ReviewPane>
    {:else}
      <section class="empty-workspace">
        <div class="empty-content">
          <div class="empty-icon"><FolderGit2 /></div>
          {#if !desktop}
            <h1>Open the desktop app</h1>
            <p>Local repositories are available from GetContext on your computer.</p>
          {:else if initializing}
            <h1>Opening your workspace</h1>
            <p role="status">Loading saved repositories…</p>
          {:else if startupError}
            <h1>Couldn’t open your workspace</h1>
            <p>{startupError}</p>
            <button class="button primary" onclick={initialize}>Try again</button>
          {:else if scanning}
            <h1>Finding repositories</h1>
            <p role="status">Repositories will appear as they’re found.</p>
          {:else}
            <h1>{roots.length ? 'No Git checkouts found' : 'Find your repositories'}</h1>
            {#if roots.length}<p>Choose another folder or review your scan folders in Settings.</p>{/if}
            <div class="empty-actions">
              <button class="start-option" onclick={chooseFolder} disabled={choosing} aria-label={choosing ? 'Opening picker…' : 'Add folder'} aria-describedby="local-help">
                <FolderPlus /><span><strong>{choosing ? 'Opening picker…' : 'Add folder'}</strong>
                <small id="local-help">Find local projects and linked worktrees in a parent folder.</small></span>
              </button>
              <button class="start-option" aria-haspopup="dialog" aria-controls="clone-dialog" onclick={() => clone.show()} aria-label="Clone repository" aria-describedby="clone-help">
                <GitFork /><span><strong>Clone repository</strong>
                <small id="clone-help">Download a project from a Git URL.</small></span>
              </button>
            </div>
          {/if}
        </div>
      </section>
    {/if}
  </main>

  {#if page !== 'settings' && (scanning && target || scanWarnings > 0 || startupError && target)}
    <div class="background-status" role="status">
      {#if startupError && target}<span>{startupError}</span>{/if}
      {#if scanning && target}<span>Finding repositories…</span>{/if}
      {#if scanWarnings > 0}<button class="text-button" onclick={showSettings}>Review scan issues</button>{/if}
    </div>
  {/if}

  <div class="notice-stack" id={STACK_ID}>
    {#if notice}
      <div class="notice">
        <span role="status">{notice}</span>
        <button class="icon-button" aria-label="Dismiss message" onclick={() => { notice = ''; }}><X /></button>
      </div>
    {/if}
    <CloneRepository bind:this={clone} {client} lastParent={cloneParent}
      onStart={() => { cloneStarted = { revision: selectionRevision, id: targetId, page }; }}
      onComplete={completeClone} onOpen={openClonedCheckout} />
  </div>

  <CheckoutPicker bind:this={picker} {repositories} {summaries} {work} writing={writingIds} onCommands={showCommands} selectedId={targetId} onSelect={selectCheckout} />
  <WorkMenu bind:this={workMenu} bind:dirty={localEdits} {work} {incomplete} onRetry={refreshAllWork} selectedId={page === 'review' ? targetId : undefined} {checking} writing={writingIds}
    onOpen={openWork} onSearch={() => picker.show()} />


  <dialog class="popover commands-popover" aria-label="Commands" bind:this={commands} onkeydown={commandKeys} onclick={(event) => { if (event.target === commands) commands.close(); }}>
    <div class="popover-content">
      <label class="search-field"><Search /> <input type="search" aria-label="Search commands" placeholder="Search commands" bind:value={commandQuery} /></label>
      <div class="command-list">
        {#each actions as action (action.label)}
          <button class="picker-row" onclick={() => { commands.close(); void action.run(); }}>
            {action.label}{#if action.shortcut}<kbd>{shortcutLabel(action.shortcut)}</kbd>{/if}
          </button>
        {:else}
          <p class="picker-empty">No commands available.</p>
        {/each}
      </div>
    </div>
  </dialog>

  <dialog class="popover handoff-popover" id="handoff-dialog" aria-label="Open in" bind:this={handoff} onkeydown={(event) => menuKeys(event, handoff)} onclick={(event) => { if (event.target === handoff) handoff.close(); }}>
    <div class="popover-content handoff-content">
      {#if handoffTool === 'T3 Code' || (handoffTool === 'Codex' && platform !== 'linux')}
        <button class="picker-row" onclick={() => openCheckout(handoffTool === 'Codex' ? 'codex' : 't3_code')}><FolderOpen /> {handoffTool}</button>
      {/if}
      <button class="picker-row" onclick={copyCheckoutPath}><Clipboard /> Copy checkout path{handoffTool ? ` for ${handoffTool}` : ''}</button>
      <button class="picker-row" onclick={() => openCheckout('vs_code')}><FolderOpen /> Visual Studio Code</button>
      <button class="picker-row" onclick={() => openCheckout('cursor')}><FolderOpen /> Cursor</button>
      <button class="picker-row" onclick={() => openCheckout('explorer')}><FolderOpen /> {fileManager}</button>
      <button class="picker-row" onclick={() => openCheckout('terminal')}><SquareTerminal /> Terminal</button>
      <input class="handoff-path path" aria-label="Checkout path" readonly value={copyPath} />
    </div>
  </dialog>
</div>
