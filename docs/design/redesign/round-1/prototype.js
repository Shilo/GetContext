// Four ways to organize the same work, on one fixture. Choose with ?concept=
//   current   the shipped layout: rail, one repo · branch picker, Changes · History · Files
//   tree      every repository in a sidebar tree that expands to all of its checkouts
//   queue     the app opens to a review queue; one item at a time, no sidebar
//   worklist  a sidebar of recent work grouped by repository, with every repository below it
// Nothing here runs Git. Actions change the in-memory fixture and say what the app would do.
const F = window.FIXTURE;
const Q = new URLSearchParams(location.search);
const CONCEPT = ['current', 'tree', 'queue', 'worklist'].includes(Q.get('concept')) ? Q.get('concept') : 'worklist';
const CONTINUOUS = CONCEPT === 'queue' || CONCEPT === 'worklist';
const DAY = 1440;
const HORIZON = 3 * DAY;
const checkoutById = Object.fromEntries(F.checkouts.map((c) => [c.id, c]));
const repoById = Object.fromEntries(F.repos.map((r) => [r.id, r]));

const S = {
  theme: Q.get('theme') === 'light' ? 'light' : 'dark',
  page: CONCEPT === 'queue' ? 'home' : 'review',
  checkout: Q.get('checkout') && checkoutById[Q.get('checkout')] ? Q.get('checkout') : F.startCheckout,
  tab: 'main', file: null, commit: null,
  layer: null, railWide: Q.get('rail') === 'wide',
  sideHidden: Q.get('side') === 'hidden',
  open: new Set(), older: new Set(), allRepos: false, olderQueue: false, showRead: false,
  picked: null, notes: [], toast: null, query: '', focus: null,
};
if (CONCEPT === 'tree') S.open.add(checkoutById[S.checkout].repo);

// ── facts ────────────────────────────────────────────────────────────────────────
const esc = (text) => String(text).replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[ch]));
const plural = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
const ago = (m) => m < 3 ? 'now' : m < 60 ? `${m} min` : m < DAY ? `${Math.round(m / 60)} h` : m < 2 * DAY ? 'yesterday'
  : m < 14 * DAY ? `${Math.round(m / DAY)} days` : m < 60 * DAY ? `${Math.round(m / (7 * DAY))} weeks` : `${Math.round(m / (30 * DAY))} months`;
const label = (c) => c.branch ?? `Detached · ${c.head}`;
const current = () => checkoutById[S.checkout];
const checkoutsOf = (repoId) => F.checkouts.filter((c) => c.repo === repoId).sort((a, b) => a.last - b.last);
const uncommitted = (c) => c.files.filter((file) => file.where === 'uncommitted');
const unread = (c) => c.files.filter((file) => file.review !== 'seen');
const unseenCommits = (c) => c.commits.filter((commit) => !commit.seen);
const hasWork = (c) => unread(c).length > 0 || c.changing;
const fresh = (c) => hasWork(c) && c.last <= HORIZON;
const repoLabel = (r) => {
  const twins = F.repos.filter((other) => other.name === r.name);
  return twins.length > 1 ? { name: r.name, qual: r.path.split('\\').at(-2) } : { name: r.name, qual: '' };
};
const repoText = (r) => { const l = repoLabel(r); return l.qual ? `${l.name} (${l.qual})` : l.name; };
// A folder hint only when two checkouts of one repository would otherwise read the same.
const folderHint = (c) => checkoutsOf(c.repo).some((other) => other.id !== c.id && label(other) === label(c)) ? c.path.split('\\').at(-2) : '';
const summary = (c) => {
  const parts = [];
  if (uncommitted(c).length) parts.push(plural(uncommitted(c).length, 'uncommitted file'));
  if (unseenCommits(c).length) parts.push(plural(unseenCommits(c).length, 'new commit'));
  if (!parts.length) parts.push(c.files.length ? 'Reviewed' : 'No changes');
  return parts.join(' · ');
};
const toolName = (c) => c.tool ? F.tools[c.tool] : '';
const handoffTool = (c) => c.tool ? F.tools[c.tool] : 'T3 Code';
const diffOf = (file) => F.diffs[file.diff] ?? F.genericDiff(file);
const workRepos = () => {
  const groups = new Map();
  for (const c of F.checkouts.filter(fresh).sort((a, b) => a.last - b.last)) (groups.get(c.repo) ?? groups.set(c.repo, []).get(c.repo)).push(c);
  return [...groups].map(([repoId, list]) => ({ repo: repoById[repoId], list }));
};

// ── icons ────────────────────────────────────────────────────────────────────────
const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
const I = {
  branch: svg('<circle cx="6" cy="5" r="2.5"/><circle cx="6" cy="19" r="2.5"/><circle cx="18" cy="8" r="2.5"/><path d="M6 7.5v9M18 10.5c0 4-6 3-12 6"/>'),
  inbox: svg('<path d="M3 13h5l1.5 3h5L16 13h5"/><path d="M5 5h14l2 8v6H3v-6z"/>'),
  folder: svg('<path d="M3 6h6l2 2.5h10V19H3z"/>'),
  down: svg('<path d="m6 9 6 6 6-6"/>'), right: svg('<path d="m9 6 6 6-6 6"/>'), left: svg('<path d="m15 6-6 6 6 6"/>'),
  up: svg('<path d="M12 19V5M6 11l6-6 6 6"/>'), pull: svg('<path d="M12 5v14M6 13l6 6 6-6"/>'),
  sync: svg('<path d="M20 11a8 8 0 0 0-14-4L4 9M4 13a8 8 0 0 0 14 4l2-2"/><path d="M4 4v5h5M20 20v-5h-5"/>'),
  search: svg('<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>'),
  panel: svg('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M9.5 4.5v15"/>'),
  settings: svg('<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>'),
  spark: svg('<path d="M12 4v4M12 16v4M4 12h4M16 12h4M7 7l2 2M15 15l2 2M17 7l-2 2M9 15l-2 2"/>'),
  commit: svg('<circle cx="12" cy="12" r="3.5"/><path d="M3 12h5.5M15.5 12H21"/>'),
  check: svg('<path d="m5 12.5 4.5 4.5L19 7.5"/>'),
  open: svg('<path d="M13 5h6v6M19 5l-8 8M10 6H5v13h13v-5"/>'),
  file: svg('<path d="M7 3.5h7l4 4V20.5H7z"/><path d="M14 3.5v4h4"/>'),
};

// ── pieces shared by every concept ───────────────────────────────────────────────
const act = (name, arg = '') => `data-act="${name}"${arg === '' ? '' : ` data-arg="${esc(arg)}"`}`;

function syncButton(c) {
  if (c.branch && c.ahead) return `<button class="button" ${act('push')}>${I.up} Push ${c.ahead}</button>`;
  if (c.branch && c.behind) return `<button class="button" ${act('pull')}>${I.pull} Pull ${c.behind}</button>`;
  return `<button class="button" ${act('fetch')}>${I.sync} Fetch</button>`;
}

function toolbar() {
  const c = current();
  const repo = repoById[c.repo];
  const hint = folderHint(c);
  let left;
  if (CONCEPT === 'current') {
    left = S.page === 'review' || S.page === 'news'
      ? `<button class="identity" ${act('picker', c.repo)} aria-haspopup="dialog" title="${esc(c.path)}">${I.branch}
          <strong>${esc(repo.name)}</strong><span class="sep">·</span><span class="branch">${esc(label(c))}</span>
          ${c.tool ? `<span class="tool">· ${toolName(c)}</span>` : ''}${hint ? `<span class="tool">(${esc(hint)})</span>` : ''}${I.down}</button>` : '';
  } else if (S.page === 'home') {
    left = `<span class="identity"><strong>Review queue</strong></span>`;
  } else {
    left = `${CONCEPT === 'queue' ? `<button class="button" ${act('home')}>${I.left} Queue</button>` : ''}
      ${S.sideHidden && CONCEPT !== 'queue' ? `<button class="icon-button" ${act('side')} aria-label="Show sidebar" title="Show sidebar">${I.panel}</button>` : ''}
      <div class="crumb"><span class="repo" title="${esc(repo.path)}">${esc(repoText(repo))}</span>
        <button class="identity" ${act('branch-menu')} aria-haspopup="menu" title="Branch of this folder">${I.branch}<span class="branch">${esc(label(c))}</span>${I.down}</button>
        <span class="where">${[toolName(c) || (c.kind === 'main' ? 'Main folder' : ''), hint ? `folder ${hint}` : '', c.changing ? 'changing now' : ''].filter(Boolean).join(' · ')}</span></div>`;
  }
  const tool = handoffTool(c);
  const openIn = CONCEPT === 'current'
    ? `<button class="button" ${act('open-menu')} aria-haspopup="menu">Open in ${I.down}</button>`
    : `<span class="split"><button class="button outline" ${act('handoff', tool)}>${I.open} ${S.notes.length ? `Send ${plural(S.notes.length, 'note')} to ${tool}` : `Open in ${tool}`}</button><button class="button outline" ${act('open-menu')} aria-label="Open in another tool" aria-haspopup="menu">${I.down}</button></span>`;
  const next = CONCEPT === 'queue' && S.page === 'review' ? nextInQueue() : null;
  return `<header class="toolbar">${left}<span class="grow"></span>
    ${S.page === 'review' ? `${next ? `<button class="button" ${act('open-checkout', next.id)}>Next: ${esc(repoById[next.repo].name)} · ${esc(label(next))} ${I.right}</button>` : ''}${syncButton(c)}${openIn}` : ''}
    <button class="button" ${act('commands')} aria-label="Commands" title="Commands (Ctrl+K)">${I.search} Commands <kbd>Ctrl K</kbd></button></header>`;
}

function diffLines(file, key) {
  return diffOf(file).hunks.map((hunk) => `<div class="hunk mono">${esc(hunk.header)}</div>${hunk.lines.map(([sign, oldNo, newNo, text], index) => {
    const id = `${key}:${newNo ?? `old${oldNo}`}`;
    const picked = S.picked === id;
    const note = S.notes.find((n) => n.id === id);
    return `<div class="line mono ${sign === '+' ? 'plus' : sign === '-' ? 'minus' : ''} ${picked ? 'picked' : ''}" ${act('pick-line', id)} role="button" tabindex="-1" aria-label="Line ${newNo ?? oldNo}: ${esc(text.trim() || 'blank')}">
      <span class="no">${oldNo ?? ''}</span><span class="no">${newNo ?? ''}</span><span class="sign">${sign === ' ' ? '' : sign}</span><span>${esc(text)}</span></div>
      ${note ? `<div class="note">${I.check}<span><b>Note for the agent:</b> ${esc(note.text)}</span></div>` : ''}
      ${picked ? `<div class="line-actions">${CONTINUOUS || CONCEPT === 'tree'
        ? `<input data-input="note" placeholder="Note for the agent about line ${newNo ?? oldNo}" aria-label="Note for the agent" value=""><button class="button outline" ${act('add-note', id)}>Add note</button>` : ''}
        <button class="button outline" ${act('copy-prompt', `${file.path}:${newNo ?? oldNo}`)}>Copy as prompt</button></div>` : ''}`;
  }).join('')}`).join('');
}

function fileBlock(c, file, withState) {
  const slash = file.path.lastIndexOf('/');
  const where = file.where === 'uncommitted' ? 'Uncommitted' : `Committed in ${file.where}`;
  return `<div class="file-head"><span class="path mono grow">${esc(file.path.slice(0, slash + 1))}<b>${esc(file.path.slice(slash + 1))}</b></span>
      <span class="mono"><span class="add">+${file.add}</span> <span class="del">−${file.del}</span></span>
      ${withState ? `<button class="button outline" ${act('toggle-read', file.path)} aria-pressed="${file.review === 'seen'}">${file.review === 'seen' ? `${I.check} Reviewed` : 'Mark reviewed'}</button>` : ''}</div>
    ${withState && CONTINUOUS ? `<div class="banner">${file.review === 'changed' ? `<span class="tag">Changed since you reviewed it.</span>` : ''}<span>${where}</span></div>` : ''}
    ${diffLines(file, `${c.id}:${file.path}`)}`;
}

// Changes · History · Files, as shipped: Changes holds uncommitted files only.
function classicList(c) {
  const files = uncommitted(c);
  if (S.tab === 'history') return historyList(c);
  if (S.tab === 'files') return filesList();
  return `<div class="list-scroll">${files.length ? files.map((file) => fileRow(file, false)).join('')
    : `<p class="empty">No local changes.<br>Commits are in History.</p>`}</div>
    ${files.length ? `<div class="list-foot"><button class="button primary" ${act('ai-commit')}>${I.spark} Commit ${plural(files.length, 'file')}</button>
      <button class="button" ${act('commit-sheet')}>Write message myself</button></div>` : ''}`;
}

// Review: everything this checkout changed against its base, unread first. Commit is a quiet footer.
function continuousList(c) {
  if (S.tab === 'history') return historyList(c);
  if (S.tab === 'files') return filesList();
  const todo = unread(c);
  const done = c.files.filter((file) => file.review === 'seen');
  const loose = uncommitted(c);
  return `<div class="list-scroll">
      ${c.files.length ? `<h2>To review <span>${todo.length}</span></h2>` : ''}
      ${todo.map((file) => fileRow(file, true)).join('')}
      ${c.files.length && !todo.length ? `<p class="empty">Everything here is reviewed.</p>` : ''}
      ${!c.files.length ? `<p class="empty">No changes against ${esc(c.base)}.</p>` : ''}
      ${done.length ? `<button class="scope" ${act('show-read')} aria-expanded="${S.showRead}">${S.showRead ? I.down : I.right} Reviewed <span>${done.length}</span></button>${S.showRead ? done.map((file) => fileRow(file, true)).join('') : ''}` : ''}
    </div>
    ${loose.length ? `<div class="list-foot"><div class="foot-line"><span class="grow muted">${plural(loose.length, 'uncommitted file')}</span>
      <button class="button outline" ${act('commit-sheet')}>${I.commit} Commit…</button></div></div>` : ''}`;
}

function fileRow(file, withState) {
  const slash = file.path.lastIndexOf('/');
  const state = !withState ? '' : file.review === 'changed' ? `<span class="tag">Changed since you reviewed it</span> · ` : '';
  const where = !withState ? '' : file.where === 'uncommitted' ? 'uncommitted' : `commit ${file.where}`;
  return `<button class="row ${file.review !== 'seen' ? 'unread' : ''}" ${act('file', file.path)} aria-current="${S.file === file.path}">
    <span class="status">${file.status}</span><span class="title">${esc(file.path.slice(slash + 1))}</span>
    <span class="stat mono"><span class="add">+${file.add}</span> <span class="del">−${file.del}</span></span>
    <span class="sub">${state}${esc(file.path.slice(0, slash + 1))}${where ? ` · ${where}` : ''}</span></button>`;
}

function historyList(c) {
  const older = [['8c1e0d4', 'Merge release notes', 6 * DAY], ['52fa77b', 'Bump dependencies', 9 * DAY], ['e19d3aa', 'Fix flaky cart test', 12 * DAY]];
  return `<div class="list-scroll">${c.commits.map((commit) => `<button class="row ${commit.seen ? '' : 'unread'}" ${act('commit', commit.id)} aria-current="${S.commit === commit.id}">
      ${I.commit}<span class="title">${esc(commit.subject)}</span><span class="stat muted">${ago(commit.ago)}</span>
      <span class="sub mono">${commit.id} · ${plural(commit.files.length, 'file')}${commit.seen ? '' : ' · not reviewed'}</span></button>`).join('')}
    ${c.commits.length ? `<h2>On ${esc(c.base)}</h2>` : ''}
    ${older.map(([id, subject, when]) => `<button class="row" ${act('commit', id)} aria-current="${S.commit === id}">${I.commit}<span class="title">${subject}</span><span class="stat muted">${ago(when)}</span><span class="sub mono">${id}</span></button>`).join('')}</div>`;
}

function filesList() {
  return `<div class="list-scroll">${['src/', 'tests/', 'static/', 'package.json', 'README.md', 'svelte.config.js'].map((name) =>
    `<button class="row" ${act('noop')}>${name.endsWith('/') ? I.folder : I.file}<span class="title">${name}</span></button>`).join('')}</div>`;
}

function detail(c) {
  if (S.tab === 'history') {
    const commit = c.commits.find((item) => item.id === S.commit);
    if (!commit) return `<p class="empty">${S.commit ? 'An older commit on the base branch.' : 'Choose a commit to read its changes.'}</p>`;
    return `<div class="banner"><b>${esc(commit.subject)}</b><span class="mono">${commit.id}</span><span>${ago(commit.ago)} ago</span></div>
      ${commit.files.map((path) => fileBlock(c, c.files.find((file) => file.path === path) ?? { path, status: 'M', add: 3, del: 1, where: commit.id }, false)).join('')}`;
  }
  if (S.tab === 'files') return `<p class="empty">Choose a file to read it at this checkout.</p>`;
  const pool = CONTINUOUS ? c.files : uncommitted(c);
  const file = pool.find((item) => item.path === S.file) ?? (CONTINUOUS ? unread(c)[0] ?? pool[0] : pool[0]);
  if (!file) return `<p class="empty">${CONTINUOUS ? `Nothing to review in this checkout.` : 'No local changes in this checkout.'}</p>`;
  return fileBlock(c, file, true);
}

function reviewPane() {
  const c = current();
  const mainTab = CONTINUOUS ? ['Review', unread(c).length] : ['Changes', uncommitted(c).length];
  const tab = (id, text, n) => `<button class="tab" role="tab" aria-selected="${S.tab === id}" ${act('tab', id)}>${text}${n ? ` <span class="n">${n}</span>` : ''}</button>`;
  return `<div class="review"><div class="list-pane"><div class="tabs" role="tablist">${tab('main', ...mainTab)}${tab('history', 'History')}${tab('files', 'Files')}</div>
    ${CONTINUOUS ? continuousList(c) : classicList(c)}</div><div class="diff-pane">${detail(c)}</div></div>`;
}

// ── concept: current ─────────────────────────────────────────────────────────────
function currentRail() {
  const c = current();
  const repo = repoById[c.repo];
  return `<nav class="rail ${S.railWide ? 'wide' : ''}" aria-label="Workspace">
    <button class="rail-button" ${act('news')} aria-label="What’s new" title="What’s new" aria-current="${S.page === 'news' ? 'page' : 'false'}">${I.inbox}${S.railWide ? '<span>What’s new</span>' : ''}</button>
    ${S.railWide ? F.repos.map((r) => `<button class="rail-button" ${act('picker', r.id)} title="${esc(r.path)}">${I.folder}<span>${esc(repoLabel(r).name)}${repoLabel(r).qual ? ` · ${repoLabel(r).qual}` : ''}</span></button>`).join('')
      : `<button class="rail-button" ${act('review')} aria-label="Review ${esc(repo.name)}" title="${esc(repo.path)}"><span class="tile">${esc(repo.name.slice(0, 2).toUpperCase())}</span></button>`}
    <div class="rail-bottom"><button class="rail-button" ${act('rail')} aria-label="${S.railWide ? 'Collapse sidebar' : 'Expand sidebar'}" title="${S.railWide ? 'Collapse sidebar' : 'Expand sidebar'}">${I.panel}${S.railWide ? '<span>Collapse sidebar</span>' : ''}</button>
    <button class="rail-button" ${act('settings')} aria-label="Settings" title="Settings">${I.settings}${S.railWide ? '<span>Settings</span>' : ''}</button></div></nav>`;
}

function newsPage() {
  const changes = F.checkouts.filter((c) => uncommitted(c).length).sort((a, b) => a.last - b.last);
  const commits = F.checkouts.flatMap((c) => unseenCommits(c).map((commit) => ({ c, commit }))).sort((a, b) => a.commit.ago - b.commit.ago);
  return `<div class="page"><h1>What’s new</h1>
    <section><h2>Current changes</h2>${changes.map((c) => `<button class="menu-item" ${act('open-checkout', c.id)}>${I.branch}<span class="two"><b>${esc(repoById[c.repo].name)} · ${esc(label(c))}</b><span class="mono">${esc(c.path)}</span></span><span class="meta">${toolName(c)}</span></button>`).join('')}</section>
    <section><h2>Unreviewed commits</h2>${commits.map(({ c, commit }) => `<button class="menu-item" ${act('open-commit', `${c.id}|${commit.id}`)}>${I.commit}<span class="two"><b>${esc(commit.subject)}</b><span>${esc(repoById[c.repo].name)} · ${esc(label(c))}</span></span></button>`).join('')}</section></div>`;
}

function pickerLayer() {
  const { repo, browsing } = S.layer;
  const text = S.query.trim().toLowerCase();
  const row = (c, withRepo) => `<button class="menu-item" ${act('open-checkout', c.id)}>${I.branch}<span class="two"><b>${withRepo ? `${esc(repoById[c.repo].name)} · ` : ''}${esc(label(c))}</b><span class="mono">${esc(c.path)}</span></span>
    <span class="meta">${[c.id === S.checkout ? 'Current' : '', toolName(c) || (c.kind === 'main' ? 'Main checkout' : '')].filter(Boolean).join(' · ')}</span></button>`;
  let body;
  if (browsing) {
    body = `<h2>Repositories</h2><div class="scroll">${F.repos.map((r) => `<button class="menu-item" ${act('picker-repo', r.id)}>${I.folder}<span class="two"><b>${esc(r.name)}</b><span class="mono">${esc(r.path)}</span></span><span class="meta">${I.right}</span></button>`).join('')}</div>`;
  } else if (text) {
    const hits = F.checkouts.filter((c) => text.split(/\s+/).every((term) => `${repoById[c.repo].name} ${label(c)} ${c.path} ${toolName(c)}`.toLowerCase().includes(term)));
    body = `<h2>Matching checkouts</h2><div class="scroll">${hits.map((c) => row(c, true)).join('') || '<p class="hint">No matching checkouts.</p>'}</div>`;
  } else {
    // The shipped picker lists a repository's checkouts in Git's order: main first, then by folder.
    const list = F.checkouts.filter((c) => c.repo === repo).sort((a, b) => (b.kind === 'main') - (a.kind === 'main') || a.path.localeCompare(b.path));
    body = `<h2>${esc(repoById[repo].name)}</h2><div class="scroll">${list.map((c) => row(c, false)).join('')}</div>`;
  }
  return `<div class="pop" style="left:12px;top:52px;width:540px" role="dialog" aria-label="Switch checkout">
    <button class="button outline" ${act('picker-browse')}>${browsing ? `${I.left} Back to checkouts` : `${I.folder} Browse repositories`}</button>
    ${browsing ? '' : `<input class="search" data-input="picker" placeholder="Search all checkouts" aria-label="Search all checkouts" value="${esc(S.query)}">`}${body}</div>`;
}

// ── concept: tree ────────────────────────────────────────────────────────────────
function treeSide() {
  return `<aside class="side" aria-label="Repositories"><div class="side-head"><h2>Repositories</h2><button class="icon-button" ${act('side')} aria-label="Hide sidebar" title="Hide sidebar">${I.panel}</button></div>
    <div class="side-scroll">${[...F.repos].sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path)).map((r) => {
      const open = S.open.has(r.id);
      const list = F.checkouts.filter((c) => c.repo === r.id).sort((a, b) => (b.kind === 'main') - (a.kind === 'main') || label(a).localeCompare(label(b)));
      const l = repoLabel(r);
      return `<button class="group" ${act('toggle-repo', r.id)} aria-expanded="${open}" title="${esc(r.path)}">${open ? I.down : I.right}<span>${esc(l.name)}</span>${l.qual ? `<span class="qual">${l.qual}</span>` : ''}
          ${list.some(hasWork) ? '<span class="dot" style="margin-left:auto" title="Has changes"></span>' : ''}</button>
        ${open ? list.map((c) => `<button class="tree-row" ${act('open-checkout', c.id)} aria-current="${c.id === S.checkout}" title="${esc(c.path)}">${I.branch}<span class="grow" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(label(c))}</span>${hasWork(c) ? '<span class="dot"></span>' : ''}</button>`).join('') : ''}`;
    }).join('')}</div>
    <div class="side-foot"><button class="rail-button" ${act('settings')}>${I.settings}<span>Settings</span></button></div></aside>`;
}

// ── concept: queue ───────────────────────────────────────────────────────────────
const queueItems = () => F.checkouts.filter(hasWork).sort((a, b) => a.last - b.last);
const nextInQueue = () => { const list = queueItems().filter((c) => c.last <= HORIZON); const at = list.findIndex((c) => c.id === S.checkout); return list[at + 1] ?? (at === -1 ? list[0] : null); };
function queueRow(c) {
  const hint = folderHint(c);
  return `<button class="q-row ${hasWork(c) ? 'unread' : ''}" ${act('open-checkout', c.id)}><span class="dot ${c.changing ? 'live' : ''}"></span>
    <span class="title"><span class="repo">${esc(repoText(repoById[c.repo]))}</span> · ${esc(label(c))}</span><span class="when">${c.changing ? 'changing now' : ago(c.last)}</span>
    <span class="sub">${[summary(c), toolName(c), hint ? `folder ${hint}` : ''].filter(Boolean).join(' · ')}</span></button>`;
}
function queueHome() {
  const items = queueItems();
  const groups = [['Today', (c) => c.last < DAY], ['Earlier this week', (c) => c.last >= DAY && c.last <= HORIZON]];
  const older = items.filter((c) => c.last > HORIZON);
  return `<div class="page"><h1>Review queue</h1><p class="lede">Work with changes you have not reviewed, newest first.</p>
    ${groups.map(([name, test]) => { const list = items.filter(test); return list.length ? `<section><h2>${name}</h2>${list.map(queueRow).join('')}</section>` : ''; }).join('')}
    ${older.length ? `<section><button class="scope" ${act('older-queue')} aria-expanded="${S.olderQueue}">${S.olderQueue ? I.down : I.right} Older, with uncommitted files <span>${older.length}</span></button>${S.olderQueue ? older.map(queueRow).join('') : ''}</section>` : ''}</div>`;
}
function queueRail() {
  return `<nav class="rail" aria-label="Workspace">
    <button class="rail-button" ${act('home')} aria-label="Review queue" title="Review queue" aria-current="${S.page === 'home' ? 'page' : 'false'}">${I.inbox}</button>
    <button class="rail-button" ${act('browse')} aria-label="All repositories" title="All repositories">${I.folder}</button>
    <div class="rail-bottom"><button class="rail-button" ${act('settings')} aria-label="Settings" title="Settings">${I.settings}</button></div></nav>`;
}

// ── concept: worklist ────────────────────────────────────────────────────────────
function workRow(c) {
  const name = label(c);
  const slash = c.branch ? name.indexOf('/') + 1 : 0;
  const hint = folderHint(c);
  return `<button class="work-row ${hasWork(c) ? 'unread' : ''}" ${act('open-checkout', c.id)} aria-current="${c.id === S.checkout}" title="${esc(c.path)}">
    <span class="dot ${c.changing ? 'live' : hasWork(c) ? '' : 'none'}"></span><span class="name">${slash ? `<span class="prefix">${esc(name.slice(0, slash))}</span>` : ''}${esc(name.slice(slash))}</span><span class="when">${c.changing ? 'now' : ago(c.last)}</span>
    <span class="sub">${[summary(c), toolName(c), hint ? `folder ${hint}` : ''].filter(Boolean).join(' · ')}</span></button>`;
}
function repoGroup(r, list, rest, open) {
  const l = repoLabel(r);
  return `<button class="group" ${act('toggle-repo', r.id)} aria-expanded="${open}" title="${esc(r.path)}">${open ? I.down : I.right}<span>${esc(l.name)}</span>${l.qual ? `<span class="qual">${l.qual}</span>` : ''}<span class="count">${list.length || ''}</span></button>
    ${open ? `${list.map(workRow).join('')}${rest.length ? `<button class="more" ${act('older', r.id)} aria-expanded="${S.older.has(r.id)}">${S.older.has(r.id) ? 'Hide' : 'Show'} ${plural(rest.length, 'other checkout')}</button>${S.older.has(r.id) ? rest.map(workRow).join('') : ''}` : ''}` : ''}`;
}
function workSide() {
  const groups = workRepos();
  const here = current();
  const quiet = F.repos.filter((r) => !groups.some((g) => g.repo.id === r.id)).sort((a, b) => a.name.localeCompare(b.name));
  return `<aside class="side" aria-label="Work"><div class="side-head"><h2>Recent work</h2><button class="icon-button" ${act('side')} aria-label="Hide sidebar" title="Hide sidebar">${I.panel}</button></div>
    <div class="side-scroll">
      ${groups.map(({ repo, list }) => {
        const rest = checkoutsOf(repo.id).filter((c) => !list.includes(c));
        const pinned = here.repo === repo.id && !list.includes(here) ? [here] : [];
        return repoGroup(repo, [...list, ...pinned], rest.filter((c) => !pinned.includes(c)), !S.open.has(`closed:${repo.id}`));
      }).join('')}
      <button class="group" ${act('all-repos')} aria-expanded="${S.allRepos}" style="margin-top:14px">${S.allRepos ? I.down : I.right}<span>Other repositories</span><span class="count">${quiet.length}</span></button>
      ${S.allRepos ? quiet.map((r) => { const all = checkoutsOf(r.id); return all.length === 1
        ? `<button class="tree-row" ${act('open-checkout', all[0].id)} aria-current="${all[0].id === S.checkout}" title="${esc(r.path)}">${I.folder}<span class="grow">${esc(repoText(r))}</span><span class="muted" style="font-size:12px">${ago(all[0].last)}</span></button>`
        : repoGroup(r, all, [], S.open.has(r.id)); }).join('') : ''}
    </div>
    <div class="side-foot"><button class="rail-button" ${act('settings')}>${I.settings}<span>Settings</span></button></div></aside>`;
}

// ── layers shared by the new concepts ────────────────────────────────────────────
function branchLayer() {
  const c = current();
  const others = checkoutsOf(c.repo).filter((other) => other.id !== c.id);
  return `<div class="pop" style="left:${S.layer.x}px;top:52px;width:430px" role="menu" aria-label="Branch of this folder">
    <h2>This folder</h2><p class="hint mono">${esc(c.path)}</p>
    <div class="menu-item">${I.check}<span>On <b>${esc(label(c))}</b></span></div>
    <h2>Switch this folder to another branch</h2>
    ${c.otherBranches.map((name) => `<button class="menu-item" role="menuitem" ${act('switch-branch', name)}>${I.branch}<span>${esc(name)}</span><span class="meta">Switch</span></button>`).join('') || '<p class="hint">Every other local branch already has its own folder.</p>'}
    <button class="menu-item" role="menuitem" ${act('new-branch')}>${I.branch}<span>New branch…</span></button>
    ${others.length ? `<h2>Branches open in their own folders</h2><div class="scroll">${others.map((other) => `<button class="menu-item" role="menuitem" ${act('open-checkout', other.id)}>${I.open}<span>${esc(label(other))}</span><span class="meta">${[toolName(other), ago(other.last)].filter(Boolean).join(' · ')} · Open</span></button>`).join('')}</div>` : ''}</div>`;
}

function openLayer() {
  const c = current();
  const first = handoffTool(c);
  const names = [first, ...['T3 Code', 'Claude', 'Codex'].filter((name) => name !== first), 'VS Code', 'Terminal', 'File Explorer'];
  return `<div class="pop" style="right:150px;top:52px;width:300px" role="menu" aria-label="Open in">
    <h2>Open this folder in</h2>${names.map((name, index) => `<button class="menu-item" role="menuitem" ${act('handoff', name)}>${I.open}<span>${name}</span>${index === 0 && c.tool ? '<span class="meta">made this checkout</span>' : ''}</button>`).join('')}
    <button class="menu-item" role="menuitem" ${act('copy-path')}>${I.file}<span>Copy folder path</span></button></div>`;
}

function commandsLayer() {
  const text = S.query.trim().toLowerCase();
  const commands = [
    [CONCEPT === 'queue' ? 'Review queue' : CONCEPT === 'current' ? 'What’s new' : '', CONCEPT === 'queue' ? 'home' : 'news'],
    ['Push', 'push'], ['Pull', 'pull'], ['Fetch', 'fetch'], ['Commit…', 'commit-sheet'], ['Open in…', 'open-menu'],
    [CONCEPT === 'current' ? '' : 'Switch branch…', 'branch-menu'], ['Compare with another branch', 'noop'], ['Free up space', 'noop'], ['Settings', 'settings'],
  ].filter(([name]) => name && name.toLowerCase().includes(text));
  const hits = text ? F.checkouts.filter((c) => text.split(/\s+/).every((term) => `${repoById[c.repo].name} ${label(c)} ${c.path} ${toolName(c)}`.toLowerCase().includes(term))).slice(0, 12) : [];
  return `<div class="pop" style="left:calc(50% - 290px);top:76px;width:580px" role="dialog" aria-label="Commands">
    <input class="search" data-input="commands" placeholder="Type a command, repository or branch" aria-label="Type a command, repository or branch" value="${esc(S.query)}">
    <div class="scroll">${hits.length ? `<h2>Checkouts</h2>${hits.map((c) => `<button class="menu-item" ${act('open-checkout', c.id)}>${I.branch}<span class="two"><b>${esc(repoText(repoById[c.repo]))} · ${esc(label(c))}</b><span>${[summary(c), toolName(c), ago(c.last)].filter(Boolean).join(' · ')}</span></span></button>`).join('')}` : ''}
    ${commands.length ? `<h2>Commands</h2>${commands.map(([name, action]) => `<button class="menu-item" ${act(action)}>${name}</button>`).join('')}` : ''}</div></div>`;
}

function browseLayer() {
  return `<div class="pop" style="left:64px;top:52px;width:420px" role="dialog" aria-label="All repositories"><h2>All repositories</h2><div class="scroll">
    ${[...F.repos].sort((a, b) => a.name.localeCompare(b.name)).map((r) => { const all = checkoutsOf(r.id); return repoGroup(r, all, [], S.open.has(r.id)); }).join('')}</div></div>`;
}

function commitLayer() {
  const c = current();
  const files = uncommitted(c);
  return `<div class="pop sheet" style="left:calc(50% - 260px);top:110px;width:520px" role="dialog" aria-label="Commit">
    <h2>Commit ${plural(files.length, 'file')} to ${esc(label(c))}</h2><p class="hint">${files.map((file) => esc(file.path)).join(', ')}</p>
    <textarea data-input="message" placeholder="Write the message yourself, or leave this empty and let ${handoffTool(c)} write it" aria-label="Commit message"></textarea>
    <div class="actions"><button class="button" ${act('close')}>Cancel</button><button class="button primary" ${act('commit')}>${I.commit} Commit</button></div></div>`;
}

const layers = { picker: pickerLayer, branch: branchLayer, open: openLayer, commands: commandsLayer, browse: browseLayer, commit: commitLayer };

function render() {
  const side = CONCEPT === 'current' ? currentRail() : CONCEPT === 'queue' ? queueRail()
    : S.sideHidden ? '<span></span>' : CONCEPT === 'tree' ? treeSide() : workSide();
  const page = S.page === 'news' ? newsPage() : S.page === 'home' ? queueHome() : S.page === 'settings'
    ? `<div class="page"><h1>Settings</h1><p class="lede">Folders, appearance, hidden repositories and Free up space.</p></div>` : reviewPane();
  // Keep each list where the reader left it across a redraw.
  const boxes = ['.side-scroll', '.list-scroll', '.diff-pane', '.page', '.rail'];
  const scrolled = boxes.map((sel) => document.querySelector(sel)?.scrollTop ?? 0);
  document.getElementById('app').innerHTML = `<div class="shell" data-theme="${S.theme}" data-concept="${CONCEPT}">${toolbar()}${side}<main class="main">${page}</main>
    ${S.layer ? `<div class="scrim" ${act('close')}></div>${layers[S.layer.type]()}` : ''}
    ${S.toast ? `<div class="toast" role="status">${esc(S.toast)}</div>` : ''}</div>`;
  boxes.forEach((sel, i) => { const el = document.querySelector(sel); if (el && scrolled[i]) el.scrollTop = scrolled[i]; });
  if (S.focus) { const input = document.querySelector(`[data-input="${S.focus}"]`); if (input) { input.focus(); input.setSelectionRange?.(input.value.length, input.value.length); } S.focus = null; }
}

// ── actions ──────────────────────────────────────────────────────────────────────
function openCheckout(id) { Object.assign(S, { checkout: id, page: 'review', tab: 'main', file: null, commit: null, layer: null, picked: null, showRead: false, query: '' }); }
const say = (text) => { S.toast = text; };
const actions = {
  noop() {},
  close() { S.layer = null; S.query = ''; },
  picker(repo) { S.layer = { type: 'picker', repo, browsing: false }; S.query = ''; S.focus = 'picker'; },
  'picker-browse'() { S.layer.browsing = !S.layer.browsing; S.query = ''; },
  'picker-repo'(repo) { S.layer = { type: 'picker', repo, browsing: false }; },
  'open-checkout': openCheckout,
  'open-commit'(arg) { const [id, commit] = arg.split('|'); openCheckout(id); S.tab = 'history'; S.commit = commit; },
  news() { S.page = 'news'; S.layer = null; },
  home() { S.page = 'home'; S.layer = null; },
  review() { S.page = 'review'; },
  settings() { S.page = 'settings'; S.layer = null; },
  rail() { S.railWide = !S.railWide; },
  side() { S.sideHidden = !S.sideHidden; },
  browse() { S.layer = { type: 'browse' }; },
  commands() { S.layer = { type: 'commands' }; S.query = ''; S.focus = 'commands'; },
  'toggle-repo'(id) {
    const key = CONCEPT === 'worklist' && S.layer?.type !== 'browse' && workRepos().some((g) => g.repo.id === id) ? `closed:${id}` : id;
    S.open.has(key) ? S.open.delete(key) : S.open.add(key);
  },
  older(id) { S.older.has(id) ? S.older.delete(id) : S.older.add(id); },
  'all-repos'() { S.allRepos = !S.allRepos; },
  'older-queue'() { S.olderQueue = !S.olderQueue; },
  'show-read'() { S.showRead = !S.showRead; },
  tab(id) { S.tab = id; S.picked = null; },
  file(path) { S.file = path; S.picked = null; },
  commit(id) { if (S.layer?.type === 'commit') return actions.doCommit(); S.commit = id; },
  'toggle-read'(path) { const file = current().files.find((item) => item.path === path); file.review = file.review === 'seen' ? 'new' : 'seen'; },
  'pick-line'(id) { S.picked = S.picked === id ? null : id; if (S.picked && CONCEPT !== 'current') S.focus = 'note'; },
  'add-note'(id) {
    const text = document.querySelector('[data-input="note"]')?.value.trim();
    if (!text) return say('Type the note first.');
    S.notes.push({ id, text, checkout: S.checkout }); S.picked = null;
  },
  'copy-prompt'(where) { say(`Copied as a prompt: @${where} with the selected line and ${repoById[current().repo].name} · ${label(current())}.`); },
  'copy-path'() { S.layer = null; say(`Copied ${current().path}`); },
  'open-menu'() { S.layer = { type: 'open' }; },
  handoff(tool) {
    const c = current();
    S.layer = null;
    const notes = S.notes.filter((note) => note.checkout === c.id);
    say(notes.length ? `Opened ${c.path} in ${tool} and copied ${plural(notes.length, 'note')} as a prompt to paste.` : `Opened ${c.path} in ${tool}.`);
    if (notes.length) S.notes = S.notes.filter((note) => note.checkout !== c.id);
  },
  'branch-menu'(_, el) { S.layer = { type: 'branch', x: Math.max(12, Math.round((el?.getBoundingClientRect().left ?? 200))) }; },
  'switch-branch'(name) {
    const c = current();
    c.otherBranches = [...c.otherBranches.filter((other) => other !== name), ...(c.branch ? [c.branch] : [])];
    c.branch = name; c.ahead = 0; c.behind = 0; S.layer = null;
    say(`Switched ${c.path} to ${name}.${uncommitted(c).length ? ` ${plural(uncommitted(c).length, 'uncommitted file')} came along.` : ''}`);
  },
  'new-branch'() { S.layer = null; say('New branch: name it, then this folder switches to it.'); },
  push() { const c = current(); S.layer = null; say(c.ahead ? `Pushed ${plural(c.ahead, 'commit')} from ${label(c)}.` : 'Nothing to push.'); c.ahead = 0; },
  pull() { const c = current(); S.layer = null; say(c.behind ? `Pulled ${plural(c.behind, 'commit')} into ${label(c)}.` : 'Already up to date.'); c.behind = 0; },
  fetch() { S.layer = null; say('Fetched. Already up to date.'); },
  'ai-commit'() { actions.doCommit(true); },
  'commit-sheet'() { if (!uncommitted(current()).length) { S.layer = null; return say('Nothing to commit in this checkout.'); } S.layer = { type: 'commit' }; S.focus = 'message'; },
  doCommit(generated) {
    const c = current();
    const files = uncommitted(c);
    const typed = document.querySelector('[data-input="message"]')?.value.trim();
    const subject = typed || `Update ${files[0].path.split('/').pop()}${files.length > 1 ? ` and ${plural(files.length - 1, 'more file')}` : ''}`;
    const id = Math.random().toString(16).slice(2, 9);
    files.forEach((file) => { file.where = id; });
    c.commits.unshift({ id, subject, ago: 0, seen: files.every((file) => file.review === 'seen'), files: files.map((file) => file.path) });
    c.ahead += 1; S.layer = null;
    say(`Committed ${plural(files.length, 'file')}: “${subject}”${typed ? '' : ` (message written by ${handoffTool(c)})`}. Edit message · Undo`);
  },
};
actions.commit = (id) => { S.commit = id; };

document.addEventListener('click', (event) => {
  const el = event.target.closest('[data-act]');
  if (!el) return;
  if (event.target.closest('input, textarea') && el.dataset.act === 'pick-line') return;
  S.toast = null;
  const name = el.dataset.act === 'commit' && S.layer?.type === 'commit' ? 'doCommit' : el.dataset.act;
  actions[name]?.(el.dataset.arg ?? '', el);
  render();
});
document.addEventListener('input', (event) => {
  const id = event.target.dataset?.input;
  if (id === 'picker' || id === 'commands') { S.query = event.target.value; S.focus = id; render(); }
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && S.layer) { actions.close(); render(); }
  else if (event.key === 'k' && event.ctrlKey) { event.preventDefault(); actions.commands(); render(); }
  else if (event.key === 'Enter' && event.target.dataset?.input === 'note') { actions['add-note'](S.picked); render(); }
});
window.__state = S;
render();
