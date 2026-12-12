// Layout A, "One page", as a working prototype of the approved work-first design (REDESIGN.md §11).
// Recent work on the left; one continuous page per checkout; notes and AI findings in the margin beside
// their lines; one AI-first next step at the top right.
// Nothing here runs Git or calls a model. Actions change the in-memory fixture and say what the app would do.
//   ?theme=light|dark   ?side=hidden   ?checkout=sf-redesign   ?fast=1 (AI answers at once, for scripted runs)
const F = window.FIXTURE;
const Q = new URLSearchParams(location.search);
const DAY = 1440;
const HORIZON = 3 * DAY;
const FAST = Q.has('fast');
const checkoutById = Object.fromEntries(F.checkouts.map((c) => [c.id, c]));
const repoById = Object.fromEntries(F.repos.map((r) => [r.id, r]));

// ── additions to the shared fixture, for what the first prototype did not have ──
// Lockfiles and generated files fold under one line and never count as "to review".
checkoutById['sf-errors'].files.push(
  { path: 'package-lock.json', status: 'M', add: 212, del: 180, where: 'uncommitted', review: 'new', mech: true },
  { path: 'src/lib/api/schema.gen.ts', status: 'M', add: 96, del: 41, where: 'uncommitted', review: 'new', mech: true },
);
// Real code for the checkout the app opens on; the shared fixture only had filler there.
F.diffs.session = { hunks: [{ header: '@@ -18,8 +18,14 @@ import type { CookieOptions } from \'./types\';', lines: [
  [' ', 18, 18, 'export function sessionCookie(env: Env): CookieOptions {'],
  [' ', 19, 19, '  return {'],
  [' ', 20, 20, '    httpOnly: true,'],
  ['-', 21, null, "    sameSite: 'lax',"],
  ['-', 22, null, '    secure: false,'],
  ['-', 23, null, '    maxAge: 60 * 60 * 24 * 30,'],
  ['+', null, 21, "    sameSite: 'strict',"],
  ['+', null, 22, "    secure: env.NODE_ENV === 'production',"],
  ['+', null, 23, '    maxAge: env.SESSION_TTL_HOURS * 60 * 60,'],
  ['+', null, 24, "    path: '/',"],
  [' ', 24, 25, '  };'],
  [' ', 25, 26, '}'],
  ['+', null, 27, ''],
  ['+', null, 28, '// A new id on sign-in, so an id from before it cannot be reused.'],
  ['+', null, 29, 'export function rotateOnLogin(session: Session) {'],
  ['+', null, 30, '  session.id = crypto.randomUUID();'],
  ['+', null, 31, '}'],
] }] };
F.diffs.env = { hunks: [{ header: '@@ -7,3 +7,5 @@ import { num, parse, str } from \'./parse\';', lines: [
  [' ', 7, 7, 'export const env = parse({'],
  [' ', 8, 8, "  NODE_ENV: str({ default: 'development' }),"],
  ['+', null, 9, '  SESSION_TTL_HOURS: num({ default: 12 }),'],
  ['+', null, 10, '  SESSION_SECRET: str(),'],
  [' ', 9, 11, '});'],
] }] };
checkoutById['api-main'].files.forEach((file) => { file.diff = baseNameOf(file.path).replace('.ts', ''); });
// New line numbers that changed after the file was last marked reviewed.
const SINCE = { 'sf-redesign|src/lib/checkout/CheckoutForm.svelte': [37, 38, 39, 40, 43] };
// What the user's agent CLI would return for "Walk me through it": an order, and a sentence on each file.
const WALK = {
  'sf-redesign': [
    ['src/lib/checkout/postcode.ts', 'Start here. A new helper that decides whether a postcode is valid. The form depends on it.'],
    ['src/lib/checkout/CheckoutForm.svelte', 'The form now calls that helper and will not continue while there is an error. This is the part that changed after you read it.'],
    ['src/lib/cart/totals.ts', 'Totals lose the shipping line. Read this before the summary, which shows what it returns.'],
    ['src/lib/checkout/OrderSummary.svelte', 'A new component that shows the totals from the file above.'],
    ['src/lib/checkout/PaymentStep.svelte', 'Last, and not committed yet: the start of the payment step. Nothing else uses it so far.'],
  ],
};

function baseNameOf(path) { return path.slice(path.lastIndexOf('/') + 1); }
const stored = (key) => { try { return localStorage.getItem(`review-prototype:${key}`); } catch { return null; } };
const store = (key, value) => { try { localStorage.setItem(`review-prototype:${key}`, value); } catch { /* private window */ } };

const S = {
  // 'system' follows Windows; 'light' or 'dark' is the user's own choice.
  themeChoice: [Q.get('theme'), stored('theme')].find((value) => ['light', 'dark'].includes(value)) ?? 'system',
  theme: [Q.get('theme'), stored('theme')].find((value) => ['light', 'dark'].includes(value)) ?? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark'),
  checkout: checkoutById[Q.get('checkout')] ? Q.get('checkout') : F.startCheckout,
  // Open on first run, then as the user left it.
  sideHidden: Q.has('side') ? Q.get('side') === 'hidden' : stored('side') === 'hidden',
  page: 'work', tab: 'review', layer: null, fresh: false,
  older: new Set(), open: new Set(), allRepos: false, stale: false,
  notes: [], compose: null, draft: '', ai: {}, dismissed: new Set(), walk: new Set(), onlyNew: new Set(), toggled: new Set(),
  hist: new Set(), tree: new Set(['src']), viewFile: null,
  anyway: false, busy: null, toast: null, query: '', focus: null, at: null, jump: null, toTop: false, undo: null, lastCommit: null,
};

// ── facts ────────────────────────────────────────────────────────────────────────
const esc = (text) => String(text).replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[ch]));
const plural = (n, word, many) => `${n} ${n === 1 ? word : many ?? `${word}s`}`;
const ago = (m) => m < 3 ? 'now' : m < 60 ? `${m} min` : m < DAY ? `${Math.round(m / 60)} h` : m < 2 * DAY ? 'yesterday'
  : m < 14 * DAY ? `${Math.round(m / DAY)} days` : m < 60 * DAY ? `${Math.round(m / (7 * DAY))} weeks` : `${Math.round(m / (30 * DAY))} months`;
const since = (m) => m < 3 ? 'just now' : m >= DAY && m < 2 * DAY ? 'yesterday' : `${ago(m)} ago`;
const label = (c) => c.kind === 'pr' ? `PR #${c.pr.number} ${c.pr.title}` : c.branch ?? `No branch · ${c.head}`;
const current = () => checkoutById[S.checkout];
const checkoutsOf = (repoId) => F.checkouts.filter((c) => c.repo === repoId).sort((a, b) => a.last - b.last);
const uncommitted = (c) => c.files.filter((file) => file.where === 'uncommitted');
const unread = (c) => c.files.filter((file) => !file.mech && file.review !== 'seen');
const hasWork = (c) => unread(c).length > 0 || c.changing;
const fresh = (c) => hasWork(c) && c.last <= HORIZON;
// AI actions run through the user's installed agent CLI. T3 Code has none of its own, so it uses the default.
const writer = (c) => c.tool === 'codex' ? 'Codex' : 'Claude';
const writerCommand = (c) => c.tool === 'codex' ? 'codex exec' : 'claude -p';
const handoffTool = (c) => c.tool ? F.tools[c.tool] : 'T3 Code';
const toolLetter = { 'T3 Code': ['t', 'T'], Claude: ['c', 'C'], Codex: ['x', 'X'] };
const disc = (tool) => { const [cls, letter] = toolLetter[tool] ?? ['n', '']; return `<span class="tool ${cls}" aria-hidden="true">${letter}</span>`; };
const discOf = (c) => disc(c.tool ? F.tools[c.tool] : '');
const repoLabel = (r) => {
  const twins = F.repos.filter((other) => other.name === r.name);
  return twins.length > 1 ? { name: r.name, qual: r.path.slice(0, r.path.lastIndexOf('\\')) } : { name: r.name, qual: '' };
};
const repoText = (r) => { const l = repoLabel(r); return l.qual ? `${l.name} (in ${l.qual})` : l.name; };
// The tool's letter already says who made it, so a row drops the "t3/" prefix. A checkout with no branch is named by its files.
const rowName = (c) => {
  if (c.kind === 'pr') return label(c);
  if (!c.branch) {
    const loose = uncommitted(c);
    if (loose.length) return `${loose[0].path.split('/').pop()}${loose.length > 1 ? ` and ${loose.length - 1} more` : ''}`;
    return c.commits[0]?.subject ?? `No branch · ${c.head}`;
  }
  return c.tool && c.branch.startsWith(`${c.tool}/`) ? c.branch.slice(c.tool.length + 1) : c.branch;
};
const folderHint = (c) => checkoutsOf(c.repo).some((other) => other.id !== c.id && rowName(other) === rowName(c)) ? c.path.split('\\').at(-2) : '';
const summary = (c) => {
  const parts = [];
  if (unread(c).length) parts.push(`${unread(c).length} to review`);
  if (uncommitted(c).length && c.kind !== 'pr') parts.push(`${uncommitted(c).length} uncommitted`);
  if (!parts.length) parts.push(c.files.length ? 'Reviewed' : 'No changes');
  return parts.join(' · ');
};
const staleWork = () => F.checkouts.filter((c) => uncommitted(c).length && c.last > HORIZON).sort((a, b) => a.last - b.last);
const nextWork = (c) => F.checkouts.filter((other) => fresh(other) && other.id !== c.id && unread(other).length).sort((a, b) => a.last - b.last)[0];
const workRepos = () => {
  const groups = new Map();
  for (const c of F.checkouts.filter(fresh).sort((a, b) => a.last - b.last)) (groups.get(c.repo) ?? groups.set(c.repo, []).get(c.repo)).push(c);
  return [...groups].map(([repoId, list]) => ({ repo: repoById[repoId], list }));
};
const diffOf = (file) => F.diffs[file.diff] ?? F.genericDiff(file);
const fileKey = (c, file) => `${c.id}|${file.path}`;
const baseName = (path) => path.slice(path.lastIndexOf('/') + 1);
const notesOf = (c) => S.notes.filter((note) => note.checkout === c.id);
const findingsOf = (c) => S.ai[c.id] === 'done'
  ? (c.findings ?? []).filter((item) => !S.dismissed.has(item.text) && !S.notes.some((note) => note.checkout === c.id && note.text === item.text)) : [];
const sendVerb = (tool, count) => tool === 'Claude' || tool === 'Codex' ? `Open ${tool} with ${plural(count, 'note')}` : `Copy ${plural(count, 'note')}, open ${tool}`;
const isOpen = (key, byDefault) => byDefault !== S.toggled.has(key);

// The page, top to bottom: what is not committed yet, then each commit, newest first.
function sections(c) {
  const out = [];
  const loose = uncommitted(c);
  const mech = loose.filter((file) => file.mech).length;
  if (loose.length) out.push({ key: 'uncommitted', title: 'Uncommitted', files: loose,
    sub: `${mech ? `${plural(loose.length, 'file')}: ${loose.length - mech} to read, ${mech} generated and folded below · ` : ''}${c.changing ? `${handoffTool(c)} is still writing here` : 'not committed yet'}` });
  for (const commit of c.commits) {
    const files = c.files.filter((file) => file.where === commit.id);
    if (files.length) out.push({ key: commit.id, title: commit.subject, sub: `committed ${since(commit.ago)}`, sha: commit.id, files });
  }
  return out;
}
const walkList = (c) => {
  const todo = unread(c);
  const known = (WALK[c.id] ?? []).map(([path, why]) => [todo.find((file) => file.path === path), why]).filter(([file]) => file);
  const rest = todo.filter((file) => !known.some(([other]) => other === file)).sort((a, b) => /test|spec/.test(a.path) - /test|spec/.test(b.path));
  return [...known, ...rest.map((file) => [file, /test|spec/.test(file.path) ? 'Tests for the changes above.' : `${file.status === 'A' ? 'A new file' : 'An existing file'}, ${file.add} lines added${file.del ? ` and ${file.del} removed` : ''}.`])];
};
const walking = (c) => S.walk.has(c.id) && unread(c).length > 0;
// Every file a person reads, in the order the page shows them.
const pageFiles = (c) => walking(c)
  ? [...walkList(c).map(([file]) => file), ...c.files.filter((file) => !file.mech && file.review === 'seen')]
  : sections(c).flatMap((section) => section.files.filter((file) => !file.mech));

// ── icons: one stroke weight throughout ──────────────────────────────────────────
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
  spark: svg('<path d="M12 3c.7 5 3.3 7.8 9 9-5.7 1.2-8.3 4-9 9-.7-5-3.3-7.8-9-9 5.7-1.2 8.3-4 9-9z"/>'),
  commit: svg('<circle cx="12" cy="12" r="3.5"/><path d="M3 12h5.5M15.5 12H21"/>'),
  check: svg('<path d="m5 12.5 4.5 4.5L19 7.5"/>'),
  open: svg('<path d="M13 5h6v6M19 5l-8 8M10 6H5v13h13v-5"/>'),
  file: svg('<path d="M7 3.5h7l4 4V20.5H7z"/><path d="M14 3.5v4h4"/>'),
  sun: svg('<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4"/>'),
  moon: svg('<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>'),
  note: svg('<path d="M5 5h14v10H10l-5 4z"/>'),
};

const act = (name, arg = '') => `data-act="${name}"${arg === '' ? '' : ` data-arg="${esc(arg)}"`}`;

// ── top bar ──────────────────────────────────────────────────────────────────────
function syncButton(c, stepIsPush) {
  if (c.kind === 'pr') return '';
  if (c.branch && c.ahead && !stepIsPush) return `<button class="button plain" ${act('push')}>${I.up} Push ${c.ahead}</button>`;
  if (c.branch && c.behind) return `<button class="button plain" ${act('pull')}>${I.pull} Pull ${c.behind}</button>`;
  return `<button class="button plain" ${act('fetch')}>${I.sync} Fetch</button>`;
}

// One next step, chosen by the state of the checkout: commit, then pull request, then its status.
function nextStep(c) {
  const loose = uncommitted(c);
  const go = (main, menu, text) => `<span class="go"><button ${act(main)} title="${esc(text)}">${main === 'push' ? I.up : I.spark} ${menu.label}</button>${menu.act
    ? `<button class="caret" ${act(menu.act)} aria-label="Other ways to do this" aria-haspopup="menu">${I.down}</button>` : ''}</span>`;
  if (c.kind === 'pr') return `<span class="status">${/passing/.test(c.pr.checks) ? I.check : ''}${esc(c.pr.checks)}</span><button class="button" ${act('github')}>${I.open} Open on GitHub</button>`;
  if (c.changing && !S.anyway && loose.length) return `<span class="status writing"><i class="pulse"></i>${handoffTool(c)} is still writing</span><button class="button" ${act('anyway')} title="Commit what is there now, without waiting for ${handoffTool(c)} to stop">Commit anyway</button>`;
  if (loose.length) return go('ai-commit', { label: `Commit ${plural(loose.length, 'file')}`, act: 'commit-menu' }, `${writer(c)} writes the message. You can edit or undo it afterwards.`);
  if (c.pr) return `<button class="button" ${act('github')} title="Open the pull request on GitHub">${I.open} PR #${c.pr.number} · ${esc(c.pr.checks)}</button>`;
  if (c.kind === 'linked' && c.branch && c.ahead) return `${unread(c).length ? `<span class="status warn">${plural(unread(c).length, 'file')} not reviewed</span>` : ''}${go('ai-pr', { label: 'Open pull request', act: 'pr-menu' }, `Pushes ${plural(c.ahead, 'commit')}. ${writer(c)} writes the title and description.`)}`;
  if (c.kind === 'main' && c.branch && c.ahead) return go('push', { label: `Push ${plural(c.ahead, 'commit')}` }, `Pushes ${label(c)} to its remote`);
  return '';
}

function topBar() {
  const c = current();
  const repo = repoById[c.repo];
  const hint = folderHint(c);
  const where = [c.kind === 'pr' ? 'Pull request · no folder on this computer' : c.kind === 'main' ? 'Main folder' : '', hint ? `folder ${hint}` : ''].filter(Boolean).join(' · ');
  const name = label(c);
  const slash = c.branch && c.kind !== 'pr' ? name.indexOf('/') + 1 : 0;
  const branch = `${discOf(c)}<span class="branch">${slash ? `<span class="prefix">${esc(name.slice(0, slash))}</span>` : ''}${esc(name.slice(slash))}</span>`;
  const tool = handoffTool(c);
  const loose = uncommitted(c);
  const stepIsPush = c.kind === 'main' && !loose.length && !c.pr && c.branch && c.ahead;
  return `<header class="top"><div class="crumb">
      <button class="chip" ${act('work-menu')} aria-haspopup="dialog" title="${esc(repo.path)} · switch to other work"><b>${esc(repoText(repo))}</b>${I.down}</button>
      ${c.kind === 'pr' ? `<span class="chip still">${branch}</span>` : `<button class="chip" ${act('branch-menu')} aria-haspopup="menu" title="The branch of this folder · ${esc(c.path)}">${branch}${I.down}</button>`}
      ${where ? `<span class="where">${esc(where)}</span>` : ''}</div>
    <span class="grow"></span>
    <button class="button plain" ${act('commands')} aria-label="Search and commands" title="Search and commands (Ctrl+K)">${I.search} Search <kbd>Ctrl K</kbd></button>
    ${syncButton(c, stepIsPush)}
    ${c.kind === 'pr' ? '' : `<span class="split"><button class="button" ${act('open-in', tool)}>${disc(tool)} Open in ${tool}</button><button class="button" ${act('open-menu')} aria-label="Open in another tool" aria-haspopup="menu">${I.down}</button></span>`}
    ${nextStep(c)}</header>`;
}

// ── recent work ──────────────────────────────────────────────────────────────────
function workRow(c, withRepo) {
  const name = withRepo ? `${repoText(repoById[c.repo])} · ${rowName(c)}` : rowName(c);
  const hint = folderHint(c);
  const sub = [summary(c), !c.branch && c.kind !== 'pr' ? 'no branch' : '', hint ? `folder ${hint}` : '',
    c.kind === 'pr' ? 'no local folder' : c.pr ? `PR #${c.pr.number}` : ''].filter(Boolean).join(' · ');
  return `<button class="work ${hasWork(c) ? 'unread' : ''}" ${act('open-checkout', c.id)} aria-current="${c.id === S.checkout && S.page !== 'settings'}" title="${esc(`${c.changing ? `${handoffTool(c)} is writing here now · ` : ''}${c.path || 'No folder on this computer'}`)}">
    ${discOf(c)}<span class="name">${esc(name)}</span><span class="when ${c.changing ? 'now' : ''}">${c.changing ? '<i class="dot"></i>writing now' : ago(c.last)}</span><span class="sub">${esc(sub)}</span></button>`;
}
function repoGroup(r, list, rest) {
  const l = repoLabel(r);
  const main = checkoutsOf(r.id).find((c) => c.kind === 'main');
  return `<button class="group" ${act('open-checkout', main.id)} aria-current="${main.id === S.checkout && !list.includes(main)}" title="Open the main folder · ${esc(r.path)}">
      <span class="repo">${esc(l.name)}${l.qual ? ` <span class="qual">in ${esc(l.qual)}</span>` : ''}</span><span class="main">${I.branch}${esc(label(main))}</span></button>
    ${list.map((c) => workRow(c)).join('')}
    ${rest.length ? `<button class="more" ${act('older', r.id)} aria-expanded="${S.older.has(r.id)}">${S.older.has(r.id) ? 'Hide' : 'Show'} ${plural(rest.length, 'more folder')}${rest.some(hasWork) ? '' : ', nothing to review'}</button>${S.older.has(r.id) ? rest.map((c) => workRow(c)).join('') : ''}` : ''}`;
}
function workBody() {
  const here = current();
  return workRepos().map(({ repo, list }) => {
    const rest = checkoutsOf(repo.id).filter((c) => !list.includes(c) && c.kind !== 'main');
    const pinned = here.repo === repo.id && !list.includes(here) ? [here] : [];
    return repoGroup(repo, [...list, ...pinned], rest.filter((c) => !pinned.includes(c)));
  }).join('');
}
function sideBar() {
  const quiet = F.repos.filter((r) => !workRepos().some((g) => g.repo.id === r.id)).sort((a, b) => a.name.localeCompare(b.name));
  const stale = staleWork();
  const n = F.checkouts.filter(fresh).length;
  if (S.sideHidden) return `<nav class="rail" aria-label="Workspace">
    <button class="rail-button" ${act('side')} aria-label="Show recent work, ${n} to review" title="Show recent work · ${n} to review">${I.inbox}<span class="badge">${n}</span><span>Work</span></button>
    <span class="grow"></span>
    <button class="rail-button" ${act('settings')} title="Settings">${I.settings}<span>Settings</span></button></nav>`;
  return `<aside class="side" aria-label="Recent work"><div class="side-head"><h1>Recent work</h1><span class="count">${n} to review</span><span class="grow"></span>
      <button class="icon" ${act('side')} aria-label="Hide sidebar" title="Hide sidebar">${I.panel}</button></div>
    <div class="side-scroll" data-scroll="side"><div class="groups">${workBody()}</div>
      <div class="folds">
      ${stale.length ? `<button class="fold-row pin-stale" ${act('stale')} aria-expanded="${S.stale}">${S.stale ? I.down : I.right}<span>Older uncommitted work</span><span class="n">${stale.length}</span></button>${S.stale ? stale.map((c) => workRow(c, true)).join('') : ''}` : ''}
      <button class="fold-row pin-repos" ${act('all-repos')} aria-expanded="${S.allRepos}">${S.allRepos ? I.down : I.right}<span>Other repositories</span><span class="n">${quiet.length}</span></button>
      ${S.allRepos ? quiet.map((r) => { const all = checkoutsOf(r.id); return all.length === 1
        ? `<button class="work plain" ${act('open-checkout', all[0].id)} aria-current="${all[0].id === S.checkout}" title="${esc(r.path)}">${I.folder}<span class="name">${esc(repoText(r))}</span><span class="when">${ago(all[0].last)}</span></button>`
        : repoGroup(r, all.filter((c) => c.kind !== 'main'), []); }).join('') : ''}</div>
    </div>
    <div class="side-foot"><button class="button plain" ${act('settings')} aria-current="${S.page === 'settings'}">${I.settings} Settings</button></div></aside>`;
}

// ── the page ─────────────────────────────────────────────────────────────────────
function diffBody(c, file, plain) {
  const key = fileKey(c, file);
  const sinceRead = new Set(file.review === 'changed' ? SINCE[key] ?? [] : []);
  const onlyNew = !plain && S.onlyNew.has(key) && sinceRead.size > 0;
  const flagged = plain ? [] : findingsOf(c).filter((item) => item.file === file.path).map((item) => item.line);
  const canNote = !plain && c.kind !== 'pr';
  let started = false; // one line per file is in the Tab order; arrow keys move between lines from there
  return `<div class="code"><div class="lines">${diffOf(file).hunks.map((hunk) => {
    const keep = hunk.lines.map((_, index) => !onlyNew || [-1, 0, 1].some((d) => sinceRead.has(hunk.lines[index + d]?.[2])));
    let gap = false;
    return `<div class="hunk">${esc(onlyNew ? `${plural(sinceRead.size, 'line')} changed since you read this file. The grey lines around them are for context.` : hunk.header)}</div>${hunk.lines.map(([sign, oldNo, newNo, text], index) => {
      if (!keep[index]) { const first = !gap; gap = true; return first && index ? '<div class="gap"></div>' : ''; }
      gap = false;
      const id = `${key}|${newNo ?? `o${oldNo}`}`;
      const noted = plain ? null : S.notes.find((note) => note.id === id);
      const marked = Boolean(noted);
      const tag = marked ? (noted.from ? `From ${noted.from}` : 'Your note') : flagged.includes(newNo) ? `${writer(c)} flagged this` : 'Add note';
      const tab = started ? -1 : 0;
      started = true;
      const cls = [onlyNew && !sinceRead.has(newNo) ? 'ctx' : '', sign === '+' ? 'add' : sign === '-' ? 'del' : '', sinceRead.has(newNo) ? 'new' : '', marked ? 'marked' : '', flagged.includes(newNo) ? 'flagged' : '', S.compose === id && !plain ? 'picked' : ''].filter(Boolean).join(' ');
      return `<div class="line ${cls}" data-line="${esc(id)}" data-tag="${tag}" ${canNote ? `${act('pick', id)} role="button" tabindex="${tab}" aria-label="Line ${newNo ?? oldNo}: ${esc(text.trim() || 'blank')}"` : ''}><u></u><i>${oldNo ?? ''}</i><i>${newNo ?? ''}</i><s>${sign === '+' ? '+' : sign === '-' ? '−' : ''}</s><code>${esc(text) || ' '}</code></div>`;
    }).join('')}`;
  }).join('')}</div></div>`;
}

function fileBlock(c, file, plain) {
  const key = fileKey(c, file);
  const seen = file.review === 'seen';
  const open = plain ? true : isOpen(key, !seen);
  const slash = file.path.lastIndexOf('/');
  const name = baseName(file.path);
  const changed = file.review === 'changed' && (SINCE[key] ?? []).length > 0;
  return `<section class="filewrap ${open ? '' : 'shut'}" ${plain ? '' : `data-wrap="${esc(key)}"`}><div class="file ${seen && !plain ? 'seen' : ''}" data-file="${esc(key)}">
      ${plain ? `<span class="path"><span class="dir">${esc(file.path.slice(0, slash + 1))}</span><b>${esc(name)}</b></span>`
        : `<button class="fold" ${act('fold', key)} aria-expanded="${open}" title="${open ? 'Fold' : 'Unfold'} this file">${open ? I.down : I.right}<span class="path"><span class="dir">${esc(file.path.slice(0, slash + 1))}</span><b>${esc(name)}</b></span></button>`}
      <span class="stat"><span class="plus">+${file.add}</span> <span class="minus">−${file.del}</span></span>
      ${file.review === 'changed' && !plain ? `<em><i class="since"></i><span class="long">Changed since you read it</span><span class="short">Changed</span></em>` : ''}
      <span class="grow"></span>
      ${changed && open && !plain ? `<button class="button small" ${act('only-new', key)} aria-pressed="${S.onlyNew.has(key)}" title="Hide the lines you already read"><span class="long">${S.onlyNew.has(key) ? 'Show the whole change' : 'Show only what is new'}</span><span class="short">${S.onlyNew.has(key) ? 'Show all' : 'Only new'}</span></button>` : ''}
      ${plain ? '' : `<button class="button small ${seen ? 'pressed' : ''}" ${act('toggle-read', file.path)} aria-pressed="${seen}" aria-label="${seen ? `${esc(name)} is reviewed. Mark as not reviewed` : `Mark ${esc(name)} reviewed`}">${seen ? `${I.check} Reviewed` : 'Mark reviewed'}</button>`}</div>
    ${open ? diffBody(c, file, plain) : ''}</section>`;
}

function sectionBlock(c, section) {
  const real = section.files.filter((file) => !file.mech);
  const mech = section.files.filter((file) => file.mech);
  const key = `sec|${c.id}|${section.key}`;
  const done = real.length > 0 && real.every((file) => file.review === 'seen');
  const open = isOpen(key, !done);
  const mechKey = `mech|${c.id}|${section.key}`;
  const mechOpen = isOpen(mechKey, false);
  return `<h2 class="sec ${done ? 'done' : ''}" data-sec="${esc(key)}"><button ${act('fold', key)} aria-expanded="${open}">${open ? I.down : I.right}<span class="title">${esc(section.title)}</span>
      <span class="sub">${done ? `${plural(real.length, 'file')} reviewed · ` : ''}${esc(section.sub)}</span>${section.sha ? `<span class="sha">${section.sha}</span>` : ''}</button></h2>
    ${open ? `${real.map((file) => fileBlock(c, file)).join('')}${mech.length ? `<button class="mech" ${act('fold', mechKey)} aria-expanded="${mechOpen}" title="Lockfiles and generated files stay folded and are not counted as files to review">${mechOpen ? I.down : I.right}<span>${plural(mech.length, 'generated file')}</span>
      <span class="names">${mech.map((file) => esc(baseName(file.path))).join(', ')}</span><span class="stat"><span class="plus">+${mech.reduce((n, file) => n + file.add, 0)}</span> <span class="minus">−${mech.reduce((n, file) => n + file.del, 0)}</span></span><span class="show">${mechOpen ? 'Hide' : 'Show'}</span></button>${mechOpen ? mech.map((file) => fileBlock(c, file, true)).join('') : ''}` : ''}` : ''}`;
}

function noteCard(c, note, index) {
  return `<div class="note" data-anchor="${esc(note.id)}" data-file-anchor="${esc(`${c.id}|${note.path}`)}"><h3>${note.from ? `${I.spark} From ${note.from}` : 'Your note'} <span>${esc(baseName(note.path))}:${note.line}</span></h3>
    <p>${esc(note.text)}</p><div class="row"><button class="button small plain" ${act('remove-note', index)} aria-label="Remove the note on line ${note.line}">Remove</button></div></div>`;
}
function margin(c) {
  const tool = handoffTool(c);
  const notes = notesOf(c);
  const found = findingsOf(c);
  const counts = [notes.length ? plural(notes.length, 'note') : '', found.length ? `${found.length} flagged by ${writer(c)}` : ''].filter(Boolean).join(' · ');
  const composing = S.compose?.startsWith(`${c.id}|`) ? S.compose : null;
  const [, path, line] = composing ? composing.split('|') : [];
  return `<div class="margin"><div class="margin-head"><h2>Notes for ${tool}</h2><span>${counts}</span>${!notes.length && !found.length && !composing ? `<p>Click a line of code to leave a note for ${tool}. Notes collect here, each with its file and line, and go to ${tool} together.</p>` : ''}</div>
    <div class="notes">
      ${S.notes.map((note, index) => note.checkout === c.id ? noteCard(c, note, index) : '').join('')}
      ${found.map((item) => `<div class="note ai" data-anchor="${esc(`${c.id}|${item.file}|${item.line}`)}" data-file-anchor="${esc(`${c.id}|${item.file}`)}"><h3>${I.spark} ${writer(c)} <span>${esc(baseName(item.file))}:${item.line}</span></h3><p>${esc(item.text)}</p>
        <div class="row"><button class="button small" ${act('keep-finding', item.text)}>Add to notes</button><button class="button small plain" ${act('dismiss', item.text)}>Dismiss</button></div></div>`).join('')}
      ${composing ? `<div class="note compose" data-anchor="${esc(composing)}" data-file-anchor="${esc(`${c.id}|${path}`)}"><h3>Note for ${tool} <span>${esc(baseName(path))}:${esc(line.replace(/^o/, ''))}</span></h3>
        <textarea data-input="note" rows="3" placeholder="What should ${tool} change here?" aria-label="Note for ${tool}">${esc(S.draft)}</textarea>
        <div class="row"><button class="button small strong" ${act('add-note')}>Add note</button><button class="button small plain" ${act('cancel-note')}>Cancel</button><span class="keys"><kbd>Enter</kbd> adds</span></div></div>` : ''}
    </div>
    ${notes.length ? `<div class="send"><button class="button wide" ${act('send-notes')}>${disc(tool)} ${sendVerb(tool, notes.length)}</button>
      <p>${tool === 'Claude' || tool === 'Codex' ? `Opens ${tool} in this folder with the ${notes.length === 1 ? 'note' : 'notes'} written into a new message. Nothing is sent until you press Enter there.` : `Copies the ${notes.length === 1 ? 'note' : 'notes'} with file and line, then opens ${tool}. Paste into its chat.`}
      <button class="link" ${act('preview-prompt')}>See the prompt</button></p></div>` : ''}</div>`;
}

function reviewPage(c) {
  if (!c.files.length) return `<div class="blank"><h2>No changes against ${esc(c.base)}</h2><p>This folder matches its base branch. New work from an agent will show up here.</p>${nextButton(c)}</div>`;
  let body;
  if (walking(c)) {
    const list = walkList(c);
    const rest = sections(c).map((section) => ({ ...section, files: section.files.filter((file) => file.mech || file.review === 'seen') })).filter((section) => section.files.length);
    body = `<div class="walk-head"><div><h2>${I.spark} ${writer(c)}’s reading order</h2><p>${plural(list.length, 'file')} to review, each after what it depends on.</p></div><span class="grow"></span><button class="button small" ${act('walk-off')}>Back to commit order</button></div>
      ${list.map(([file, why], index) => `<p class="why"><b>${index + 1}</b><span>${esc(why)}</span></p>${fileBlock(c, file)}`).join('')}${rest.map((section) => sectionBlock(c, section)).join('')}`;
  } else body = sections(c).map((section) => sectionBlock(c, section)).join('');
  const all = c.files.filter((file) => !file.mech).length;
  const pr = c.kind === 'pr';
  const toCommit = pr ? 0 : uncommitted(c).length;
  const toPush = !pr && !c.pr && c.branch && c.ahead;
  // With everything read, the page points at what is left to do here before it offers other work.
  const done = unread(c).length ? '' : `<div class="blank small"><h2>${all === 1 ? 'The file is' : all === 2 ? 'Both files are' : `All ${all} files are`} reviewed</h2>${toCommit
    ? `<p>${c.changing && !S.anyway ? `${handoffTool(c)} is still writing here, so there may be more to read soon.` : `${plural(toCommit, 'file')} ${toCommit === 1 ? 'is' : 'are'} not committed yet. The button at the top right commits ${toCommit === 1 ? 'it' : 'them'}.`}</p>`
    : toPush ? `<p>The button at the top right ${c.kind === 'linked' ? 'opens the pull request' : 'pushes it'}.</p>` : nextButton(c)}</div>`;
  return `<div class="scroller" data-scroll="review"><div class="sheet ${pr ? 'one' : ''}"><div class="page">${pr ? '<p class="notice">This pull request has no folder on this computer, so notes cannot go to an agent from here. Comment on it on GitHub.</p>' : ''}${body}${done}</div>${pr ? '' : margin(c)}</div></div>`;
}
const nextButton = (c) => { const next = nextWork(c); return next ? `<button class="button" ${act('open-checkout', next.id)}>${discOf(next)} Next: ${esc(repoById[next.repo].name)} · ${esc(rowName(next))} ${I.right}</button>` : ''; };

function historyPage(c) {
  const older = [['8c1e0d4', 'Merge release notes', 6 * DAY], ['52fa77b', 'Bump dependencies', 9 * DAY], ['e19d3aa', 'Fix flaky cart test', 12 * DAY]];
  const row = (id, subject, when, files, seen, mine) => `<button class="hrow" ${act('hist', id)} aria-expanded="${S.hist.has(id)}">${S.hist.has(id) ? I.down : I.right}<span class="title ${mine && !seen ? 'unread' : ''}">${esc(subject)}</span>
    ${mine && !seen ? '<span class="sub">not reviewed</span>' : ''}<span class="grow"></span><span class="sub">${files ? `${plural(files, 'file')} · ` : ''}${since(when)}</span><span class="sha">${id}</span></button>`;
  return `<div class="scroller" data-scroll="history"><div class="page solo">
    ${c.commits.length ? `<h2 class="list-title">On ${esc(label(c))}, not on ${esc(c.base)} yet</h2>` : ''}
    ${c.commits.map((commit) => `${row(commit.id, commit.subject, commit.ago, commit.files.length, commit.seen, true)}${S.hist.has(commit.id)
      ? commit.files.map((path) => fileBlock(c, c.files.find((file) => file.path === path && file.where === commit.id) ?? { path, status: 'M', add: 3, del: 1 }, true)).join('') : ''}`).join('')}
    <h2 class="list-title">On ${esc(c.base)}</h2>
    ${older.map(([id, subject, when]) => `${row(id, subject, when, 0, true, false)}${S.hist.has(id) ? fileBlock(c, { path: 'CHANGELOG.md', status: 'M', add: 4, del: 1 }, true) : ''}`).join('')}</div></div>`;
}

function filesPage(c) {
  if (S.viewFile) {
    const changed = c.files.find((file) => file.path === S.viewFile);
    const lines = changed ? diffOf(changed).hunks.flatMap((hunk) => hunk.lines.filter(([sign]) => sign !== '-').map(([, , no, text]) => [no, text]))
      : [[1, `# ${baseName(S.viewFile)}`], [2, ''], [3, 'The file as it is in this folder, read-only.']];
    return `<div class="scroller" data-scroll="file"><div class="page solo"><div class="file"><button class="button small" ${act('view-file', '')}>${I.left} Files</button><span class="path"><b>${esc(S.viewFile)}</b></span><span class="grow"></span>${changed ? '<span class="status">Changed in this folder</span>' : ''}</div>
      <div class="code"><div class="lines">${lines.map(([no, text]) => `<div class="line"><u></u><i></i><i>${no}</i><s></s><code>${esc(text) || ' '}</code></div>`).join('')}</div></div></div></div>`;
  }
  const paths = [...new Set([...c.files.map((file) => file.path), 'package.json', 'README.md', 'svelte.config.js'])].sort();
  const level = (prefix, depth) => {
    const names = [...new Set(paths.filter((path) => path.startsWith(prefix)).map((path) => path.slice(prefix.length).split('/')[0]))];
    const dirs = names.filter((name) => paths.some((path) => path.startsWith(`${prefix}${name}/`)));
    return [...dirs, ...names.filter((name) => !dirs.includes(name))].map((name) => {
      const full = `${prefix}${name}`;
      const pad = `style="padding-left:${16 + depth * 20}px"`;
      if (dirs.includes(name)) return `<button class="hrow" ${pad} ${act('tree', full)} aria-expanded="${S.tree.has(full)}">${S.tree.has(full) ? I.down : I.right}${I.folder}<span class="title">${esc(name)}</span></button>${S.tree.has(full) ? level(`${full}/`, depth + 1) : ''}`;
      const changed = c.files.some((file) => file.path === full);
      return `<button class="hrow" ${pad} ${act('view-file', full)}><span class="spacer"></span>${I.file}<span class="title">${esc(name)}</span>${changed ? '<span class="sub">changed in this folder</span>' : ''}</button>`;
    }).join('');
  };
  return `<div class="scroller" data-scroll="files"><div class="page solo tree"><h2 class="list-title ${c.kind === 'pr' ? '' : 'mono'}">${c.kind === 'pr' ? 'Files in this pull request' : esc(c.path)}</h2>${level('', 0)}</div></div>`;
}

function aiControl(c) {
  if (c.kind === 'pr' || !unread(c).length) return '';
  const state = S.ai[c.id];
  const n = unread(c).length;
  if (S.busy === c.id) return `<span class="status"><i class="pulse"></i>${writer(c)} is reading ${plural(n, 'file')}…</span><button class="button small" ${act('ai-stop')}>Stop</button>`;
  const more = `<button class="button" ${act('ai-menu')} aria-label="More ways ${writer(c)} can help" aria-haspopup="menu">${I.down}</button>`;
  if (state === 'done') { const found = findingsOf(c).length; return `<span class="split"><button class="button" ${act('next-finding')} ${found ? '' : 'disabled'}>${I.spark} ${found ? `${writer(c)} flagged ${found}` : `${writer(c)} flagged nothing${(c.findings ?? []).length ? ' else' : ''}`}</button>${more}</span>`; }
  return `<span class="split"><button class="button" ${act('ai-review')} title="Runs ${writerCommand(c)} on these changes and marks the lines worth a look">${I.spark} Ask ${writer(c)} to review</button>${more}</span>`;
}

function fileChipText(c) {
  const files = pageFiles(c);
  const todo = files.filter((file) => file.review !== 'seen');
  const at = files.find((file) => fileKey(c, file) === S.at) ?? todo[0] ?? files[0];
  if (!at) return '';
  if (!todo.length) return `All ${plural(files.length, 'file')} reviewed`;
  return at.review === 'seen' ? `${baseName(at.path)} · reviewed` : `File ${todo.indexOf(at) + 1} of ${todo.length} · ${baseName(at.path)}`;
}

function mainPane() {
  const c = current();
  if (S.page === 'settings') return settingsPage();
  const tab = (id, text, n) => `<button class="tab" role="tab" aria-selected="${S.tab === id}" ${act('tab', id)}>${text}${n ? ` <span class="n">${n}</span>` : ''}</button>`;
  return `<main class="main"><div class="bar"><div class="tabs" role="tablist">${tab('review', 'Review', unread(c).length)}${tab('history', 'History')}${tab('files', 'Files')}</div>
      ${S.tab === 'review' && pageFiles(c).length ? `<button class="chip quiet" ${act('file-menu')} aria-haspopup="menu" title="Jump to a file (J and K step through them)"><span id="file-chip">${esc(fileChipText(c))}</span>${I.down}</button>` : ''}
      <span class="grow"></span>${S.tab === 'review' ? aiControl(c) : ''}</div>
    ${S.tab === 'history' ? historyPage(c) : S.tab === 'files' ? filesPage(c) : reviewPage(c)}</main>`;
}

function settingsPage() {
  const choice = (value, text) => `<button class="button ${S.themeChoice === value ? 'pressed' : ''}" ${act('theme', value)} aria-pressed="${S.themeChoice === value}">${value === 'dark' ? I.moon : value === 'light' ? I.sun : ''} ${text}</button>`;
  return `<main class="main solo"><div class="scroller"><div class="settings"><button class="button plain back" ${act('back')}>${I.left} Back to the work</button><h1>Settings</h1>
    <section><h2>Appearance</h2><p>Dark or light, or whichever Windows is set to.</p><div class="row">${choice('system', 'Match Windows')}${choice('dark', 'Dark')}${choice('light', 'Light')}</div></section>
    <section><h2>Folders</h2><p>Repositories are found under these folders. Nothing in them is changed by looking.</p><div class="paths"><div><span class="mono">D:\\Projects</span><button class="button small plain" ${act('noop')}>Remove</button></div><div><span class="mono">D:\\Work</span><button class="button small plain" ${act('noop')}>Remove</button></div></div><div class="row"><button class="button" ${act('noop')}>Add a folder</button></div></section>
    <section><h2>AI help</h2><p>Commit messages, pull request text, review and reading order run through an agent command line already installed on this computer. This app holds no API key and makes no model calls of its own.</p><div class="row"><span class="chip still">${disc('Claude')} claude -p</span><span class="chip still">${disc('Codex')} codex exec</span></div></section>
    <section><h2>Space</h2><p>Finished agent folders and merged branches can be removed safely.</p><div class="row"><button class="button" ${act('noop')}>Free up space</button></div></section></div></div></main>`;
}

// ── layers ───────────────────────────────────────────────────────────────────────
const item = (action, arg, body, more = '') => `<button class="menu-item" role="menuitem" ${act(action, arg)} ${more}>${body}</button>`;
const pop = (style, role, name, body, cls = '') => `<div class="pop ${cls} ${S.fresh ? 'enter' : ''}" style="${style}" role="${role}" aria-label="${esc(name)}">${body}</div>`;

const layers = {
  work() {
    const quiet = F.repos.filter((r) => !workRepos().some((g) => g.repo.id === r.id)).length;
    return pop(S.layer.at, 'dialog', 'Recent work', `<h2>Recent work</h2><div class="scroll">${workBody()}</div>${item('commands', '', `${I.search}<span>Search ${quiet} other repositories…</span>`)}`, 'wide');
  },
  branch() {
    const c = current();
    const others = checkoutsOf(c.repo).filter((other) => other.id !== c.id);
    const tool = handoffTool(c);
    return pop(S.layer.at, 'menu', 'Branch of this folder', `<h2>This folder</h2><p class="hint mono">${esc(c.path)}</p>
      <div class="menu-item still">${I.check}<span>On <b>${esc(label(c))}</b></span></div>
      <h2>Switch this folder to another branch</h2>
      ${c.changing ? `<p class="hint">${tool} is still writing in this folder. Switching its branch now would move the work out from under it.</p>`
        : `${c.otherBranches.map((name) => item('switch-branch', name, `${I.branch}<span>${esc(name)}</span><span class="meta">Switch</span>`)).join('') || '<p class="hint">Every other local branch already has its own folder.</p>'}
          ${item('new-branch', '', `${I.branch}<span>New branch…</span>`)}`}
      ${others.length ? `<p class="hint">${plural(others.length, 'other branch', 'other branches')} of ${esc(repoById[c.repo].name)} ${others.length === 1 ? 'is' : 'are'} open in ${others.length === 1 ? 'its own folder' : 'their own folders'}. Opening one never changes this folder.</p>${item('show-folders', c.repo, `${I.folder}<span>Show the folders of ${esc(repoById[c.repo].name)}</span>`)}` : ''}`, 'mid');
  },
  open() {
    const c = current();
    const first = handoffTool(c);
    const names = [first, ...['T3 Code', 'Claude', 'Codex'].filter((name) => name !== first), 'VS Code', 'Terminal', 'File Explorer'];
    return pop(S.layer.at, 'menu', 'Open in', `<h2>Open this folder in</h2>${names.map((name, index) => item('open-in', name, `${toolLetter[name] ? disc(name) : I.open}<span>${name}</span>${index === 0 && c.tool ? '<span class="meta">made this work</span>' : ''}`)).join('')}
      ${item('copy-path', '', `${I.file}<span>Copy folder path</span>`)}`);
  },
  commands() {
    const text = S.query.trim().toLowerCase();
    const c = current();
    const commands = [['Push', 'push'], ['Pull', 'pull'], ['Fetch', 'fetch'], ['Commit…', 'commit-sheet'], ['Open in…', 'open-menu-center'], ['Switch branch…', 'branch-menu-center'],
      [`Ask ${writer(c)} to review`, 'ai-review'], ['Walk me through it', 'walk'], ['Mark everything here reviewed', 'mark-all'],
      [`Switch to ${S.theme === 'dark' ? 'light' : 'dark'} theme`, 'theme-flip'], [S.sideHidden ? 'Show sidebar' : 'Hide sidebar', 'side'], ['Free up space', 'noop'], ['Settings', 'settings'],
    ].filter(([name]) => name.toLowerCase().includes(text));
    const hits = text ? F.checkouts.filter((other) => text.split(/\s+/).every((term) => `${repoById[other.repo].name} ${label(other)} ${other.path} ${other.tool ? F.tools[other.tool] : ''}`.toLowerCase().includes(term))).slice(0, 12) : [];
    return pop('left:calc(50% - 290px);top:76px;width:580px', 'dialog', 'Search and commands', `<input class="search" data-input="commands" placeholder="Type a command, repository or branch" aria-label="Type a command, repository or branch" value="${esc(S.query)}">
      <div class="scroll">${hits.length ? `<h2>Work</h2>${hits.map((other) => item('open-checkout', other.id, `${discOf(other)}<span class="two"><b>${esc(repoText(repoById[other.repo]))} · ${esc(label(other))}</b><span>${esc([summary(other), ago(other.last)].join(' · '))}</span></span>`)).join('')}` : ''}
      ${commands.length ? `<h2>Commands</h2>${commands.map(([name, action]) => item(action, '', `<span>${name}</span>`)).join('')}` : ''}
      ${!hits.length && !commands.length ? '<p class="hint">Nothing matches.</p>' : ''}</div>`);
  },
  files() {
    const c = current();
    const row = (file) => {
      const key = fileKey(c, file);
      const notes = notesOf(c).filter((note) => note.path === file.path).length;
      const found = findingsOf(c).filter((entry) => entry.file === file.path).length;
      const slash = file.path.lastIndexOf('/');
      return item('jump', key, `<span class="two"><b class="${file.review === 'seen' ? 'read' : ''}">${esc(baseName(file.path))}</b><span>${esc(file.path.slice(0, slash + 1))}${file.status === 'A' ? ' · new file' : ''}</span></span>
        ${file.review === 'changed' ? '<span class="tag">Changed since you read it</span>' : ''}${found ? `<span class="tag plainer">${I.spark}${found}</span>` : ''}${notes ? `<span class="tag plainer">${I.note}${notes}</span>` : ''}
        <span class="stat"><span class="plus">+${file.add}</span> <span class="minus">−${file.del}</span></span><span class="tick">${file.review === 'seen' ? I.check : ''}</span>`, `aria-current="${key === S.at}"`);
    };
    const groups = walking(c)
      ? [[`${writer(c)}’s reading order`, walkList(c).map(([file]) => file)], ['Reviewed', c.files.filter((file) => !file.mech && file.review === 'seen')]]
      : sections(c).map((section) => [section.title, section.files.filter((file) => !file.mech)]);
    return pop(S.layer.at, 'menu', 'Files in this review', `<div class="scroll tall">${groups.filter(([, files]) => files.length).map(([title, files]) => `<h2>${esc(title)}</h2>${files.map(row).join('')}`).join('')}</div>
      <p class="hint keys"><kbd>J</kbd> <kbd>K</kbd> next and previous file</p>`, 'wide');
  },
  ai() {
    const c = current();
    return pop(S.layer.at, 'menu', `${writer(c)} can help`, `${S.ai[c.id] === 'done' ? item('ai-review', '', `${I.spark}<span class="two"><b>Review again</b><span>Read the changes as they are now</span></span>`) : ''}
      ${item('walk', '', `${I.spark}<span class="two"><b>Walk me through it</b><span>${writer(c)} puts the files in a reading order and says what each one does</span></span>`)}
      <p class="hint">Runs <span class="mono">${writerCommand(c)}</span> on this computer. This app sends nothing itself.</p>`, 'mid');
  },
  step() {
    const c = current();
    const items = S.layer.kind === 'commit'
      ? [['Commit and push', 'ai-commit-push'], ['Write the message myself…', 'commit-sheet'], ['Choose which files to commit…', 'commit-sheet']]
      : [['Push only', 'push'], ['Write the title and description myself…', 'pr-sheet']];
    return pop(S.layer.at, 'menu', 'Other ways to do this', `${items.map(([name, action]) => item(action, '', `<span>${name}</span>`)).join('')}
      <p class="hint">${S.layer.kind === 'commit' ? `The main button lets ${writer(c)} write the message. You can edit or undo it afterwards.` : `The main button pushes and lets ${writer(c)} write the title and description.`}</p>`, 'mid');
  },
  commit() {
    const c = current();
    const files = uncommitted(c);
    return pop('left:calc(50% - 280px);top:96px;width:560px', 'dialog', 'Commit', `<h1>Commit to ${esc(label(c))}</h1>
      <div class="checks">${files.map((file) => `<label><input type="checkbox" data-input="commit-file" value="${esc(file.path)}" checked><span class="mono">${esc(file.path)}</span><span class="stat"><span class="plus">+${file.add}</span> <span class="minus">−${file.del}</span></span></label>`).join('')}</div>
      <textarea data-input="message" rows="3" placeholder="Write the message, or leave this empty and ${writer(c)} writes it" aria-label="Commit message"></textarea>
      <div class="actions"><button class="button plain" ${act('close')}>Cancel</button><button class="button solid" ${act('do-commit')}>${I.commit} Commit</button></div>`, 'dialog');
  },
  message() {
    return pop('left:calc(50% - 280px);top:96px;width:560px', 'dialog', 'Edit commit message', `<h1>Edit the commit message</h1><p class="hint">The commit has not been pushed, so changing its message is safe.</p>
      <textarea data-input="message" rows="3" aria-label="Commit message">${esc(S.lastCommit?.subject ?? '')}</textarea>
      <div class="actions"><button class="button plain" ${act('close')}>Cancel</button><button class="button solid" ${act('save-message')}>Save message</button></div>`, 'dialog');
  },
  prompt() {
    const c = current();
    return pop('left:calc(50% - 320px);top:96px;width:640px', 'dialog', 'The prompt', `<h1>What ${handoffTool(c)} will get</h1><pre class="prompt">${esc(promptText(c))}</pre>
      <div class="actions"><button class="button plain" ${act('close')}>Close</button><button class="button solid" ${act('send-notes')}>${sendVerb(handoffTool(c), notesOf(c).length)}</button></div>`, 'dialog');
  },
};
const promptText = (c) => [`Review notes for ${repoById[c.repo].name}, ${label(c)}:`, ...notesOf(c).map((note) => `\n${note.path}:${note.line}\n    ${note.code.trim()}\n${note.text}`)].join('\n');

// ── render ───────────────────────────────────────────────────────────────────────
function render() {
  document.documentElement.dataset.theme = S.theme;
  const scrolled = Object.fromEntries([...document.querySelectorAll('[data-scroll]')].map((el) => [el.dataset.scroll, el.scrollTop]));
  const active = document.activeElement?.dataset?.act ? `[data-act="${document.activeElement.dataset.act}"]${document.activeElement.dataset.arg ? `[data-arg="${CSS.escape(document.activeElement.dataset.arg)}"]` : ''}` : null;
  const sheet = S.layer && ['commit', 'message', 'prompt', 'commands'].includes(S.layer.type);
  document.getElementById('app').innerHTML = `<div class="shell" style="--side:${S.sideHidden ? 64 : 304}px">${topBar()}${sideBar()}${mainPane()}
    ${S.layer ? `<div class="scrim ${sheet ? 'dim' : ''}" ${act('close')}></div>${layers[S.layer.type]()}` : ''}
    ${S.toast ? `<div class="toast ${S.fresh ? 'enter' : ''}" role="status"><span>${esc(S.toast.text)}</span>${(S.toast.actions ?? []).map(([text, action]) => `<button ${act(action)}>${text}</button>`).join('')}</div>` : ''}</div>`;
  S.fresh = false;
  for (const el of document.querySelectorAll('[data-scroll]')) if (scrolled[el.dataset.scroll] && !(S.toTop && el.dataset.scroll === 'review')) el.scrollTop = scrolled[el.dataset.scroll];
  S.toTop = false;
  if (S.reveal) { document.querySelector(S.reveal)?.scrollIntoView({ block: 'nearest' }); S.reveal = null; }
  const scroller = document.querySelector('[data-scroll="review"]');
  if (S.jump && scroller) {
    const target = S.jump.map((sel) => document.querySelector(sel)).find(Boolean);
    if (target) scroller.scrollTop += target.getBoundingClientRect().top - scroller.getBoundingClientRect().top - (S.jumpPad ?? 0);
    const edge = scroller.getBoundingClientRect().top;
    const cut = [...scroller.querySelectorAll('.sec')].find((el) => el.getBoundingClientRect().top < edge - 1 && el.getBoundingClientRect().bottom > edge + 1);
    if (cut) scroller.scrollTop -= edge - cut.getBoundingClientRect().top;
  }
  S.jump = null; S.jumpPad = 0;
  placeNotes();
  spy();
  scroller?.addEventListener('scroll', spy, { passive: true });
  if (S.focus) { const input = document.querySelector(`[data-input="${S.focus}"]`); if (input) { input.focus({ preventScroll: true }); input.setSelectionRange?.(input.value.length, input.value.length); } S.focus = null; }
  else if (S.layer && !document.querySelector('.pop')?.contains(document.activeElement)) document.querySelector('.pop button, .pop input')?.focus({ preventScroll: true });
  else if (active) document.querySelector(active)?.focus({ preventScroll: true });
}

// Margin notes sit beside the line they are about. When two would overlap, the later one moves down.
function placeNotes() {
  const box = document.querySelector('.notes');
  if (!box) return;
  const top = box.getBoundingClientRect().top;
  const find = (el) => document.querySelector(`[data-line="${CSS.escape(el.dataset.anchor)}"]`) ?? document.querySelector(`[data-file="${CSS.escape(el.dataset.fileAnchor)}"]`);
  const cards = [...box.querySelectorAll('.note')].map((el) => { const anchor = find(el); return { el, y: anchor ? anchor.getBoundingClientRect().top - top : Infinity }; }).sort((a, b) => a.y - b.y);
  let floor = 8;
  for (const { el, y } of cards) { const at = Math.max(y === Infinity ? floor : y - 6, floor); el.style.top = `${at}px`; el.classList.toggle('moved', y === Infinity || at > y + 8); floor = at + el.offsetHeight + 8; }
  box.style.minHeight = `${floor}px`;
}

// The file chip names the file at the top of the page as it scrolls.
function spy() {
  const scroller = document.querySelector('[data-scroll="review"]');
  const chip = document.getElementById('file-chip');
  if (!scroller || !chip) return;
  const edge = scroller.getBoundingClientRect().top + 56;
  const wraps = [...scroller.querySelectorAll('[data-wrap]')];
  const at = wraps.find((el) => el.getBoundingClientRect().bottom > edge) ?? wraps.at(-1);
  S.at = at?.dataset.wrap ?? null;
  chip.textContent = fileChipText(current());
}

// ── actions ──────────────────────────────────────────────────────────────────────
const say = (text, actions) => { S.toast = { text, actions }; S.fresh = true; };
const under = (el, side = 'left') => { const r = el.getBoundingClientRect(); return side === 'left' ? `left:${Math.round(Math.max(8, r.left))}px;top:${Math.round(r.bottom + 6)}px` : `right:${Math.round(Math.max(8, innerWidth - r.right))}px;top:${Math.round(r.bottom + 6)}px`; };
const layer = (type, at, more = {}) => { S.layer = { type, at, ...more }; S.fresh = true; S.query = ''; };
const selectorOf = (attr, value) => `[${attr}="${CSS.escape(value)}"]`;
function openCheckout(id) { Object.assign(S, { checkout: id, page: 'work', tab: 'review', layer: null, compose: null, draft: '', anyway: false, query: '', at: null, viewFile: null, toTop: true }); }
function runAi(done) {
  const c = current();
  S.layer = null; S.page = 'work'; S.tab = 'review';
  if (FAST) return done(c);
  S.busy = c.id;
  S.aiTimer = setTimeout(() => { S.busy = null; S.toast = null; done(c); render(); }, 1500);
}

const actions = {
  noop() { S.layer = null; },
  close() { S.layer = null; S.query = ''; },
  back() { S.page = 'work'; },
  'open-checkout': openCheckout,
  side() { S.sideHidden = !S.sideHidden; S.layer = null; store('side', S.sideHidden ? 'hidden' : 'open'); },
  theme(value) { S.themeChoice = value; S.theme = value === 'system' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : value; store('theme', value); },
  'theme-flip'() { actions.theme(S.theme === 'dark' ? 'light' : 'dark'); S.layer = null; },
  settings() { S.page = 'settings'; S.layer = null; },
  tab(id) { S.tab = id; S.compose = null; S.viewFile = null; },
  older(id) { S.older.has(id) ? S.older.delete(id) : S.older.add(id); },
  'all-repos'() { S.allRepos = !S.allRepos; if (S.allRepos) S.reveal = '.pin-repos'; },
  stale() { S.stale = !S.stale; if (S.stale) S.reveal = '.pin-stale'; },
  'work-menu'(_, el) { layer('work', under(el)); },
  'branch-menu'(_, el) { layer('branch', under(el)); },
  'branch-menu-center'() { layer('branch', 'left:calc(50% - 215px);top:76px'); },
  'open-menu'(_, el) { layer('open', under(el.parentElement, 'right')); },
  'open-menu-center'() { layer('open', 'left:calc(50% - 150px);top:76px'); },
  commands() { layer('commands'); S.focus = 'commands'; },
  'file-menu'(_, el) { layer('files', under(el)); },
  'ai-menu'(_, el) { layer('ai', under(el.parentElement, 'right')); },
  'commit-menu'(_, el) { layer('step', under(el.parentElement, 'right'), { kind: 'commit' }); },
  'pr-menu'(_, el) { layer('step', under(el.parentElement, 'right'), { kind: 'pr' }); },
  'show-folders'(repo) { S.layer = null; S.sideHidden = false; S.older.add(repo); },
  hist(id) { S.hist.has(id) ? S.hist.delete(id) : S.hist.add(id); },
  tree(path) { S.tree.has(path) ? S.tree.delete(path) : S.tree.add(path); },
  'view-file'(path) { S.viewFile = path || null; },

  // reading
  fold(key) { S.toggled.has(key) ? S.toggled.delete(key) : S.toggled.add(key); },
  jump(key) {
    const c = current();
    const file = c.files.find((entry) => fileKey(c, entry) === key);
    const section = sections(c).find((entry) => entry.files.includes(file));
    const secKey = `sec|${c.id}|${section?.key}`;
    if (section && !walking(c) && !isOpen(secKey, !section.files.filter((entry) => !entry.mech).every((entry) => entry.review === 'seen'))) actions.fold(secKey);
    S.layer = null; S.jump = [selectorOf('data-wrap', key)]; S.at = key;
  },
  step(direction) {
    const wraps = [...document.querySelectorAll('[data-wrap]')].map((el) => el.dataset.wrap);
    const next = wraps[Math.max(0, Math.min(wraps.length - 1, wraps.indexOf(S.at) + Number(direction)))];
    if (next) S.jump = [selectorOf('data-wrap', next)];
  },
  'only-new'(key) { S.onlyNew.has(key) ? S.onlyNew.delete(key) : S.onlyNew.add(key); },
  'toggle-read'(path) {
    const c = current();
    const file = c.files.find((entry) => entry.path === path);
    const key = fileKey(c, file);
    const wrap = document.querySelector(selectorOf('data-wrap', key));
    const scroller = document.querySelector('[data-scroll="review"]');
    const stuck = wrap && scroller && wrap.getBoundingClientRect().top < scroller.getBoundingClientRect().top;
    file.review = file.review === 'seen' ? 'new' : 'seen';
    S.toggled.delete(key);
    c.commits.forEach((commit) => { commit.seen = commit.files.every((p) => c.files.find((entry) => entry.path === p)?.review === 'seen'); });
    // The file folds where it stands, and the next one moves up under it.
    if (file.review === 'seen') {
      const section = sections(c).find((entry) => entry.files.includes(file));
      S.toggled.delete(`sec|${c.id}|${section.key}`);
      if (stuck) S.jump = [selectorOf('data-wrap', key), selectorOf('data-sec', `sec|${c.id}|${section.key}`)];
    }
  },
  'mark-all'() {
    const c = current();
    const before = c.files.map((file) => file.review);
    c.files.forEach((file) => { file.review = 'seen'; });
    c.commits.forEach((commit) => { commit.seen = true; });
    S.layer = null; S.undo = () => { c.files.forEach((file, index) => { file.review = before[index]; }); };
    say(`Marked ${plural(c.files.length, 'file')} in ${label(c)} reviewed.`, [['Undo', 'undo']]);
  },

  // notes
  pick(id, el) {
    if (S.compose === id) { S.compose = null; return; }
    S.compose = id; S.draft = ''; S.code = el.querySelector('code').textContent; S.focus = 'note';
  },
  'cancel-note'() { S.compose = null; S.draft = ''; },
  'add-note'() {
    const text = (document.querySelector('[data-input="note"]')?.value ?? S.draft).trim();
    if (!text) { S.focus = 'note'; return say('Type the note first.'); }
    const [checkout, path, line] = S.compose.split('|');
    S.notes.push({ id: S.compose, checkout, path, line: line.replace(/^o/, ''), code: S.code ?? '', text });
    S.compose = null; S.draft = '';
  },
  'remove-note'(index) { S.notes.splice(Number(index), 1); },
  'keep-finding'(text) {
    const c = current();
    const found = c.findings.find((entry) => entry.text === text);
    const file = c.files.find((entry) => entry.path === found.file);
    const code = diffOf(file).hunks.flatMap((hunk) => hunk.lines).find(([, , no]) => no === found.line)?.[3] ?? '';
    S.notes.push({ id: `${c.id}|${found.file}|${found.line}`, checkout: c.id, path: found.file, line: String(found.line), code, text, from: writer(c) });
  },
  dismiss(text) { S.dismissed.add(text); },
  'preview-prompt'() { layer('prompt'); },
  'send-notes'() {
    const c = current();
    const tool = handoffTool(c);
    const notes = notesOf(c);
    S.layer = null;
    say(tool === 'Claude' || tool === 'Codex'
      ? `${tool} opened in ${c.path} with ${plural(notes.length, 'note')} written into a new message, file and line included. Nothing is sent until you press Enter there.`
      : `${plural(notes.length, 'note')} copied with file and line. ${tool} is opening in ${c.path}: paste into its chat with Ctrl V.`);
    S.notes = S.notes.filter((note) => note.checkout !== c.id);
  },
  'open-in'(tool) {
    const c = current();
    const kept = notesOf(c).length;
    S.layer = null;
    say(`Opened ${c.path} in ${tool}.${kept ? ` Your ${plural(kept, 'note')} ${kept === 1 ? 'is' : 'are'} still here: use the button under ${kept === 1 ? 'it' : 'them'} to send ${kept === 1 ? 'it' : 'them'} along.` : ''}`);
  },
  'copy-path'() { S.layer = null; say(`Copied ${current().path}`); },

  // AI help, through the user's own agent command line
  'ai-review'() {
    runAi((c) => {
      S.ai[c.id] = 'done'; S.dismissed.clear();
      const found = c.findings ?? [];
      const n = unread(c).length;
      say(found.length ? `${writer(c)} read ${plural(n, 'file')} and flagged ${plural(found.length, 'line')}. They are in the margin beside the code.` : `${writer(c)} read ${plural(n, 'file')} and flagged nothing.`);
      if (found.length) { S.jump = [selectorOf('data-line', `${c.id}|${found[0].file}|${found[0].line}`), selectorOf('data-wrap', `${c.id}|${found[0].file}`)]; S.jumpPad = 140; }
    });
  },
  walk() {
    runAi((c) => {
      S.walk.add(c.id); S.toTop = true;
      say(`${writer(c)} put ${plural(unread(c).length, 'file')} in a reading order, with a sentence on each.`);
    });
  },
  'walk-off'() { S.walk.delete(S.checkout); S.toTop = true; },
  'ai-stop'() { clearTimeout(S.aiTimer); S.busy = null; say('Stopped. Nothing was changed.'); },
  'next-finding'() {
    const c = current();
    const found = findingsOf(c);
    if (!found.length) return;
    S.findingAt = ((S.findingAt ?? -1) + 1) % found.length;
    const entry = found[S.findingAt];
    S.jump = [selectorOf('data-line', `${c.id}|${entry.file}|${entry.line}`), selectorOf('data-wrap', `${c.id}|${entry.file}`)]; S.jumpPad = 140;
  },

  // the next step
  anyway() { S.anyway = true; },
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
  github() { say(`Opened pull request #${current().pr.number} on GitHub.`); },
  'commit-sheet'() { if (!uncommitted(current()).length) { S.layer = null; return say('Nothing to commit in this folder.'); } layer('commit'); S.focus = 'message'; },
  'ai-commit'() { commit(uncommitted(current()), ''); },
  'ai-commit-push'() { commit(uncommitted(current()), ''); const c = current(); const n = c.ahead; c.ahead = 0; S.toast.text += ` Pushed ${plural(n, 'commit')}.`; S.toast.actions = [['Edit message', 'edit-message']]; },
  'do-commit'() {
    const chosen = [...document.querySelectorAll('[data-input="commit-file"]:checked')].map((el) => el.value);
    if (!chosen.length) return say('Choose at least one file to commit.');
    commit(uncommitted(current()).filter((file) => chosen.includes(file.path)), document.querySelector('[data-input="message"]').value.trim());
  },
  undo() { S.undo?.(); S.undo = null; say('Undone.'); },
  'edit-message'() { layer('message'); S.focus = 'message'; },
  'save-message'() {
    const text = document.querySelector('[data-input="message"]').value.trim();
    if (!text) return say('A commit needs a message.');
    S.lastCommit.subject = text; S.layer = null; say(`Message changed to “${text}”.`);
  },
  'ai-pr'() {
    const c = current();
    const text = c.pullRequest ?? { title: c.commits[0]?.subject ?? label(c) };
    const n = c.ahead; c.ahead = 0; c.pr = { number: 232, checks: 'Checks running' };
    say(`Pushed ${plural(n, 'commit')} and opened pull request #232 “${text.title}”. ${writer(c)} wrote the title and description.`, [['Edit title and description', 'pr-edit'], ['Open on GitHub', 'github']]);
  },
  'pr-edit'() { say('The title and description open for editing, filled with what was written.'); },
  'pr-sheet'() { S.layer = null; say('A title and description form opens, empty, for you to write.'); },
};

function commit(files, typed) {
  const c = current();
  const subject = typed || c.aiMessage || `Update ${baseName(files[0].path)}${files.length > 1 ? ` and ${plural(files.length - 1, 'more file')}` : ''}`;
  const id = Math.random().toString(16).slice(2, 9);
  files.forEach((file) => { file.where = id; });
  const entry = { id, subject, ago: 0, seen: files.every((file) => file.mech || file.review === 'seen'), files: files.map((file) => file.path) };
  c.commits.unshift(entry); c.ahead += 1; S.layer = null; S.lastCommit = entry;
  S.undo = () => { files.forEach((file) => { file.where = 'uncommitted'; }); c.commits.splice(c.commits.indexOf(entry), 1); c.ahead = Math.max(0, c.ahead - 1); };
  say(`Committed ${plural(files.length, 'file')}: “${subject}”${typed ? '.' : `. ${writer(c)} wrote the message.`}`, [['Edit message', 'edit-message'], ['Undo', 'undo']]);
}

document.addEventListener('click', (event) => {
  const el = event.target.closest('[data-act]');
  if (!el || el.disabled) return;
  if (el.dataset.act === 'pick' && String(getSelection())) return; // selecting code is not asking for a note
  S.toast = null;
  actions[el.dataset.act]?.(el.dataset.arg ?? '', el);
  render();
});
document.addEventListener('input', (event) => {
  const id = event.target.dataset?.input;
  if (id === 'commands') { S.query = event.target.value; S.focus = id; render(); }
  if (id === 'note') S.draft = event.target.value;
});
document.addEventListener('keydown', (event) => {
  const typing = event.target.matches?.('input, textarea');
  if (event.key === 'Escape' && (S.layer || S.compose)) { S.layer ? actions.close() : actions['cancel-note'](); render(); }
  else if (event.key.toLowerCase() === 'k' && event.ctrlKey) { event.preventDefault(); actions.commands(); render(); }
  else if (event.key === 'Enter' && !event.shiftKey && event.target.dataset?.input === 'note') { event.preventDefault(); S.toast = null; actions['add-note'](); render(); }
  else if (event.target.matches?.('.line[role="button"]') && ['ArrowDown', 'ArrowUp', 'Enter', 'n'].includes(event.key)) {
    event.preventDefault();
    const lines = [...document.querySelectorAll('.line[role="button"]')];
    if (event.key.startsWith('Arrow')) lines[lines.indexOf(event.target) + (event.key === 'ArrowDown' ? 1 : -1)]?.focus();
    else event.target.click();
  }
  else if (S.layer && (event.key === 'ArrowDown' || event.key === 'ArrowUp') && !event.target.matches?.('textarea')) {
    const items = [...document.querySelectorAll('.pop input.search, .pop button.menu-item')];
    if (!items.length) return;
    event.preventDefault();
    items[Math.max(0, Math.min(items.length - 1, items.indexOf(document.activeElement) + (event.key === 'ArrowDown' ? 1 : -1)))].focus();
  }
  else if (event.key === 'Enter' && event.target.dataset?.input === 'commands') { event.preventDefault(); document.querySelector('.pop button.menu-item')?.click(); }
  else if (!typing && !S.layer && !event.ctrlKey && !event.altKey && !event.metaKey && (event.key === 'j' || event.key === 'k') && S.page === 'work' && S.tab === 'review') { actions.step(event.key === 'j' ? 1 : -1); render(); }
});
// A note is tied to a line: pointing at one lights the other.
document.addEventListener('mouseover', (event) => {
  const note = event.target.closest?.('.note');
  document.querySelector('.line.lit')?.classList.remove('lit');
  if (note) document.querySelector(`[data-line="${CSS.escape(note.dataset.anchor)}"]`)?.classList.add('lit');
});
addEventListener('resize', placeNotes);
window.__state = S;
render();
