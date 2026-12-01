const params = new URLSearchParams(location.search);
const variant = ['switcher', 'rail', 'reader'].includes(params.get('layout')) ? params.get('layout') : 'switcher';
const state = {
  repo: 'api-server', tree: 'auth', tab: 'Changes', index: 0, detail: true,
  page: 'review', theme: params.get('theme') ?? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark'),
  previous: null, commits: {}, ahead: {}, pending: new Set(), seen: {}, removed: new Set(), expanded: false,
};
const app = document.querySelector('#app');
const dialog = document.querySelector('#dialog');
const notice = document.querySelector('#notice');
const report = document.querySelector('#announcement');
const tabs = ['Changes', 'History', 'Files'];
const tree = () => repos[state.repo].find(item => item.id === state.tree);
const changed = () => state.commits[state.tree] ? [] : tree().files;
const filename = path => path.split('/').at(-1);
const escape = value => String(value).replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char]));
const glyphs = {
  activity: '<path d="M3 12h4l3-7 4 14 3-7h4"/>',
  settings: '<path d="M4 7h16M4 17h16"/><circle cx="8" cy="7" r="2" fill="var(--rail)"/><circle cx="16" cy="17" r="2" fill="var(--rail)"/>',
  grid: '<rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><rect x="14" y="14" width="6" height="6" rx="1"/>',
  branch: '<circle cx="6" cy="5" r="2"/><circle cx="18" cy="6" r="2"/><circle cx="6" cy="19" r="2"/><path d="M6 7v10m12-9a7 7 0 0 1-7 7H6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="M12 19V5m-5 5 5-5 5 5"/>',
  external: '<path d="M13 5h6v6m0-6-9 9m9-1v6H5V5h6"/>',
  more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
  sparkle: '<path d="M12 2c0 6-4 10-10 10 6 0 10 4 10 10 0-6 4-10 10-10-6 0-10-4-10-10Z"/>',
  file: '<path d="M6 3h8l4 4v14H6zm8 0v5h4"/>',
  back: '<path d="m11 5-7 7 7 7m-7-7h16"/>',
  close: '<path d="m6 6 12 12M6 18 18 6"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
};
const icon = name => `<svg class="icon" aria-hidden="true" viewBox="0 0 24 24">${glyphs[name]}</svg>`;
function button(action, label, content = label, classes = '', chrome = true, extra = ' data-focus="' + action + '"') {
  return `<button type="button" class="${classes}" data-act="${action}"${extra}${chrome ? ' data-chrome' : ''} aria-label="${escape(label)}" title="${escape(label)}">${content}</button>`;
}
const tile = (repo, letters) => button(`tile:${repo}`, repo, letters, `tile ${state.repo === repo ? 'selected' : ''}`, true, ` aria-pressed="${state.repo === repo}" data-focus="tile:${repo}"`);
const more = () => button('commands', 'More actions (Ctrl+K)', icon('more'), 'icon-button');
const labelTree = item => `${item.branch}${item.tool ? ' · ' + item.tool : ''}${item.changing ? ' · Changing' : ''}`;
const contextTree = () => `<span class="branch-name">${escape(tree().branch)}</span>${tree().tool ? `<span class="tool">${escape(tree().tool)}</span>` : ''}${tree().changing ? '<span class="live" title="Changing" role="img" aria-label="Changing"></span>' : ''}`;
const syncLabel = () => (state.ahead[state.tree] ?? tree().ahead ?? 0) ? `Push ${state.ahead[state.tree] ?? tree().ahead}` : 'Fetch';
function rail() {
  return `<nav class="rail" aria-label="Projects">
    ${button('activity', 'What’s new', icon('activity'), 'rail-button')}
    ${variant === 'switcher' ? tile('api-server', 'AS') + tile('billing-service', 'BS') : ''}
    ${variant === 'rail' ? tile('api-server', 'AS') + tile('billing-service', 'BS') + tile('web-app', 'WA') : ''}
    ${button('settings', 'Settings', icon('settings'), 'rail-button rail-end')}
  </nav>`;
}
function repositorySidebar() {
  return `<aside class="repo-sidebar" aria-label="Repositories">
    <header><h2>Repositories</h2>${button('collapse', 'Collapse repository sidebar', icon('close'), 'icon-button', false)}</header>
    ${Object.keys(repos).map(repo => row(`tile:${repo}`, repo, labelTree(repos[repo][0]))).join('')}
    ${row('all', 'Browse all worktrees')}
  </aside>`;
}
function toolbar() {
  const repo = `<span class="repo-name">${escape(state.repo)}</span>`;
  const otherActivity = Object.entries(repos).filter(([name, items]) => name !== state.repo && items.some(item => item.changing || (item.tool && item.files.length && !state.commits[item.id]))).length;
  let context = button('repos', `${state.repo} · ${otherActivity} other repositories with activity`, `${icon('grid')}${repo}<span class="count">${otherActivity}</span>${icon('down')}`, 'context');
  if (variant === 'rail') context = `<strong class="context identity" data-context>${repo}</strong>`;
  const branch = button('trees', labelTree(tree()), `${icon('branch')}${contextTree()}${icon('down')}`, 'context tree');
  if (variant === 'reader') context = button('all', `${state.repo} · ${labelTree(tree())}`, `${icon('branch')}${repo}<span class="divider"></span>${contextTree()}${icon('down')}`, 'context combined');
  return `<header class="toolbar">${context}${variant === 'reader' ? '' : branch}
    <span class="spacer"></span>
    ${button('sync', syncLabel(), `${icon('up')}<span>${syncLabel()}</span>`, 'soft sync')}
    ${variant === 'reader' ? more() : button('open', 'Open in', `${icon('external')}<span>Open in</span>${icon('down')}`, 'soft open')}
  </header>`;
}
function viewItems() {
  if (state.tab === 'Changes') return changed();
  if (state.tab === 'History') return [...(state.commits[state.tree] ? [state.commits[state.tree]] : []), ...history[state.repo]];
  return [...new Set([...tree().files, 'README.md'])];
}
function select(index, focus = false) {
  state.index = index;
  state.detail = true;
  render();
  if (focus) {
    const row = app.querySelector(`[data-focus="item:${index}"]`);
    (row?.getClientRects().length ? row : app.querySelector('[data-focus="files"], .document')).focus();
  }
}
function fileList(items) {
  return items.map((item, index) => {
    const seen = state.seen[state.tree]?.has(item);
    const folder = item.includes('/') ? item.slice(0, item.lastIndexOf('/')) : '';
    return button(`item:${index}`, item, `${icon('file')}<span class="file-text"><strong>${escape(filename(item))}</strong>${folder && state.tab !== 'History' ? `<small>${escape(folder)}</small>` : ''}</span>${state.tab === 'Changes' && !seen ? '<span class="unread" role="img" aria-label="Unread"></span>' : ''}`, `file-row ${index === state.index ? 'selected' : ''}`, false, ` data-focus="item:${index}" aria-current="${index === state.index}"`);
  }).join('');
}
function diff(path) {
  const [start, ...lines] = diffs[path];
  if (state.tab === 'Files') {
    const snapshot = lines.filter(line => line[0] !== '-').map(line => line.slice(1)).join('\n');
    return `<pre class="snapshot"><code>${escape(snapshot)}</code></pre>`;
  }
  let oldLine = start;
  let newLine = start;
  const oldCount = lines.filter(line => line[0] !== '+').length;
  const newCount = lines.filter(line => line[0] !== '-').length;
  return `<div class="code-scroll" tabindex="0" aria-label="Unified diff for ${escape(path)}"><div class="code-content">
    <div class="hunk">@@ -${start},${oldCount} +${start},${newCount} @@</div>
    ${lines.map(line => {
      const mark = line[0];
      const old = mark === '+' ? '' : oldLine++;
      const next = mark === '-' ? '' : newLine++;
      return `<div class="code-line ${mark === '+' ? 'added' : mark === '-' ? 'removed' : ''}"><span>${old}</span><span>${next}</span><span class="mark">${mark}</span><code>${escape(line.slice(1))}</code></div>`;
    }).join('')}
  </div></div>`;
}
function review() {
  const items = viewItems();
  const item = items[state.index];
  const count = changed().length;
  const pending = state.pending.has(state.tree);
  const commit = state.tab === 'Changes' && count ? button('commit', pending ? 'Writing commit message…' : `Commit ${count} ${count === 1 ? 'file' : 'files'} with AI`, `${icon('sparkle')}${pending ? 'Writing message…' : `Commit ${count} ${count === 1 ? 'file' : 'files'}`}`, 'primary commit', true, ` data-focus="commit" ${pending ? 'disabled' : ''}`) : '';
  const tabBar = `<nav class="tabs" aria-label="Repository views">${tabs.map(name => button(`tab:${name}`, name, name + (name === 'Changes' && count ? ` <span class="count">${count}</span>` : ''), name === state.tab ? 'active' : '', true, ` data-focus="tab:${name}" aria-current="${name === state.tab}"`)).join('')}</nav>`;
  const totals = state.tab === 'Changes' && item && diffs[item] ? diffs[item].slice(1).reduce((acc, line) => [acc[0] + (line[0] === '+'), acc[1] + (line[0] === '-')], [0, 0]) : null;
  return `${toolbar()}<div class="workspace ${state.detail && item ? 'detail' : ''}">
    <aside class="navigator">${tabBar}<div class="file-list">${fileList(items)}</div>${commit ? `<div class="actions">${commit}</div>` : ''}</aside>
    <section class="document" tabindex="-1" aria-label="${state.tab}">
      ${item ? `<header class="document-head">
        ${variant === 'reader' ? button('files', `Choose ${state.tab === 'History' ? 'commit' : 'file'}${state.tab !== 'History' ? ' · ' + item : ''}`, `${icon('file')}<span>${escape(item)}</span>${icon('down')}`, 'picker') : `${button('back', 'Back to list', icon('back'), 'icon-button narrow-back')}<h1>${escape(item)}</h1>`}
        ${totals ? `<span class="totals"><span>+${totals[0]}</span><span>−${totals[1]}</span></span>` : ''}
      </header>${state.tab === 'History' ? `<div class="empty"><h2>${escape(item)}</h2><p>${escape(labelTree(tree()))}</p></div>` : diffs[item] ? diff(item) : '<p class="empty">No preview for this file.</p>'}` : '<div class="empty"><h2>No uncommitted changes</h2><p>Open History to review earlier changes.</p></div>'}
    </section>
    ${variant === 'reader' ? `<div class="reader-bar">${tabBar}${commit}</div>` : ''}
  </div>`;
}
function cleanupPage() {
  const hasRebuildable = !state.removed.has(0);
  const hasFinished = !state.removed.has(1);
  return `<header class="toolbar">${button('review', 'Back to review', `${icon('back')} Review`, 'soft')}</header>
    <main class="cleanup"><h1>Free up space</h1>
      <p class="summary">${hasRebuildable || hasFinished ? `<strong>${hasRebuildable && hasFinished ? '3.8' : hasRebuildable ? '2.4' : '1.4'} GB</strong> available to reclaim` : 'No safe cleanup items remaining.'}</p>
      <div class="cleanup-list">${cleanup.map((group, index) => state.removed.has(index) ? '' : `
        <details><summary data-chrome><span><strong>${group.name}</strong><small>${group.detail}</small></span><span>${group.size}</span>${icon('down')}</summary>
        <ul>${group.items.map(item => `<li>${escape(item)}</li>`).join('')}</ul>
        ${index === 1 ? button('confirm:1', 'Review removal', 'Review removal', 'soft', false) : ''}
        </details>`).join('')}</div>
      ${hasRebuildable ? button('confirm:0', 'Review rebuildable files', 'Review rebuildable files', 'primary') : ''}
    </main>`;
}
function render() {
  document.documentElement.dataset.theme = state.theme;
  const expanded = state.expanded && state.page === 'review';
  app.className = `layout ${variant === 'rail' ? 'rail-led' : variant}${expanded ? ' expanded' : ''}`;
  app.innerHTML = `${rail()}${expanded ? repositorySidebar() : ''}<div class="surface">${state.page === 'review' ? review() : cleanupPage()}</div>`;
}

let returnFocus;
let displayedNotice;
const selectRepo = (repo, id) => {
  if (state.repo !== repo || state.tree !== id) {
    state.previous = [state.repo, state.tree];
    Object.assign(state, { repo, tree: id, tab: 'Changes', index: 0, detail: !matchMedia('(max-width: 760px)').matches, page: 'review' });
  }
};
const row = (action, label, detail = '') => button(action, detail ? `${label} · ${detail}` : label, `<strong>${escape(label)}</strong>${detail ? `<small>${escape(detail)}</small>` : ''}`, 'option', false);
const worktreeRows = (repo, trees = repos[repo], includeRepo = false) => trees.map(item =>
  row(`goto:${repo}:${item.id}`, includeRepo ? `${repo} · ${item.branch}` : item.branch,
    [item.tool, item.changing ? 'Changing' : '', item.id === state.tree ? 'Current worktree' : '', item.files.length && !state.commits[item.id] ? `${item.files.length} changed` : ''].filter(Boolean).join(' · '))).join('');
const shortcuts = [
  ['all', 'Switch repository or worktree', 'Ctrl+O'],
  ['activity', 'What’s new', ''],
  ['next', 'Next changing worktree', ''],
  ['backtree', 'Last worktree', 'Alt+←'],
  ['open', 'Open in', ''],
  ['cleanup', 'Free up space', ''],
  ['settings', 'Settings', ''],
  ['manual', 'Write commit message', ''],
  ['seen', 'Mark current file viewed', 'V'],
  ['copy', 'Copy file reference', ''],
];
const sidebarOption = () => matchMedia('(min-width: 1080px)').matches && state.page === 'review'
  ? row(state.expanded ? 'collapse' : 'expand', state.expanded ? 'Collapse repository sidebar' : 'Show repository sidebar') : '';
function showDialog(title, content, placeholder = '') {
  if (!dialog.open) returnFocus = document.activeElement?.dataset.focus;
  dialog.scrollTop = 0;
  dialog.innerHTML = `<header><h2 id="dialog-title">${title}</h2>${button('close', 'Close', icon('close'), 'icon-button', false)}</header>
    ${placeholder ? `<label class="sr" for="filter">${placeholder}</label><input id="filter" type="search" placeholder="${placeholder}" autocomplete="off">` : ''}
    <div class="dialog-body">${content}${placeholder ? '<p class="no-results" hidden>No matches.</p>' : ''}</div>`;
  if (!dialog.open) dialog.showModal();
  (dialog.querySelector('input, .option, .primary') ?? dialog.querySelector('button')).focus();
}
function dismiss() {
  if (dialog.open) dialog.close();
}
function focusContext() {
  const selector = state.page === 'cleanup' ? '[data-focus="review"]' : '.toolbar .context[data-act], .rail .tile.selected';
  app.querySelector(selector)?.focus();
}
dialog.addEventListener('close', () => {
  if (dialog.open || app.contains(document.activeElement) || notice.contains(document.activeElement)) return;
  const target = [...app.querySelectorAll('[data-focus]')].find(element => element.dataset.focus === returnFocus && element.getClientRects().length);
  if (target) target.focus();
  else focusContext();
});
dialog.addEventListener('input', event => {
  if (event.target.id !== 'filter') return;
  const query = event.target.value.trim().toLowerCase();
  const options = [...dialog.querySelectorAll('.option')];
  options.forEach(option => { option.hidden = !option.getAttribute('aria-label').toLowerCase().includes(query); });
  dialog.querySelector('.no-results').hidden = options.some(option => !option.hidden);
});
function notify(message, actions = '', key = '') {
  displayedNotice = key;
  notice.innerHTML = `<span class="notice-text">${escape(message)}</span>${actions}${button('dismiss', 'Dismiss notification', icon('close'), 'icon-button', false)}`;
  notice.hidden = false;
  report.textContent = message;
}
function commitMessage(message, id = state.tree) {
  state.commits[id] = message;
  state.ahead[id] = (state.ahead[id] ?? Object.values(repos).flat().find(item => item.id === id).ahead ?? 0) + 1;
  if (id === state.tree) { state.index = 0; render(); }
  const edit = button(`edit:${id}`, 'Edit', 'Edit', 'soft', false);
  const undo = button(`undo:${id}`, 'Undo', 'Undo', 'soft', false);
  notify(`Committed · ${message}`, edit + undo, id);
}
function markViewed() {
  const item = changed()[state.index];
  if (state.tab !== 'Changes' || !item || state.seen[state.tree]?.has(item)) return;
  (state.seen[state.tree] ??= new Set()).add(item);
  const row = app.querySelector(`[data-focus="item:${state.index}"]`);
  row?.querySelector('.unread')?.remove();
  report.textContent = `${filename(item)} marked viewed`;
}
let seenTimer;
function scheduleViewed() {
  clearTimeout(seenTimer);
  if (state.detail && state.page === 'review') seenTimer = setTimeout(markViewed, 4500);
}
const commitSubjects = { auth: 'Validate bearer tokens in session middleware', detached: 'Increase database pool capacity', nav: 'Label primary navigation', retry: 'Cap exponential retry delays', 'web-main': 'Default to system theme' };
function messageDialog(id) {
  const editing = Boolean(id);
  showDialog(editing ? 'Edit commit message' : 'Write commit message', `<form data-commit-id="${id ?? ''}">
    <label for="subject">Commit message</label><input id="subject" required maxlength="180" value="${escape(editing ? state.commits[id] : '')}">
    <footer>${button('close', 'Cancel', 'Cancel', 'soft', false)}<button class="primary" type="submit">${editing ? 'Save message' : 'Commit'}</button></footer>
  </form>`);
}
dialog.addEventListener('submit', event => {
  event.preventDefault();
  const message = event.target.querySelector('#subject').value.trim();
  if (!message) { event.target.querySelector('#subject').reportValidity(); return; }
  const id = event.target.dataset.commitId;
  dismiss();
  if (id) {
    state.commits[id] = message;
    render();
    notify(`Updated commit · ${message}`, button(`undo:${id}`, 'Undo', 'Undo', 'soft', false) + button(`edit:${id}`, 'Edit', 'Edit', 'soft', false), id);
  } else commitMessage(message);
});
function activate(action) {
  const [name, value, id] = action.split(':');
  switch (name) {
    case 'repos':
      showDialog('Switch repository', Object.keys(repos).map(repo => row(`tile:${repo}`, repo, labelTree(repos[repo][0]))).join('') + row('all', 'Browse all worktrees') + sidebarOption(), 'Filter repositories');
      break;
    case 'all':
      showDialog('Switch repository or worktree', Object.entries(repos).map(([repo, trees]) => worktreeRows(repo, trees, true)).join(''), 'Filter repositories or worktrees');
      break;
    case 'trees':
      showDialog('Switch worktree', worktreeRows(state.repo), 'Filter worktrees');
      break;
    case 'activity':
      showDialog('What’s new', Object.entries(repos).map(([repo, trees]) => worktreeRows(repo, trees.filter(item => item.changing || (item.tool && item.files.length && !state.commits[item.id])), true)).join('') + row('all', 'Browse all worktrees') + sidebarOption());
      break;
    case 'expand':
    case 'collapse':
      state.expanded = name === 'expand';
      dismiss();
      render();
      if (state.expanded) app.querySelector('[data-focus="collapse"]').focus();
      else app.querySelector('[data-focus="activity"]').focus();
      break;
    case 'tile':
    case 'goto':
      selectRepo(value, id ?? repos[value][0].id);
      dismiss();
      render();
      focusContext();
      scheduleViewed();
      break;
    case 'backtree':
    case 'next': {
      const next = name === 'backtree' ? state.previous : Object.entries(repos).flatMap(([repo, trees]) => trees.filter(item => item.changing && item.id !== state.tree).map(item => [repo, item.id]))[0];
      if (next) activate(`goto:${next.join(':')}`);
      break;
    }
    case 'tab':
      Object.assign(state, { tab: value, index: 0, detail: variant === 'reader' || !matchMedia('(max-width: 760px)').matches });
      render();
      app.querySelector(`[data-focus="tab:${value}"]:is(.navigator *)`)?.focus();
      if (variant === 'reader') app.querySelector(`.reader-bar [data-focus="tab:${value}"]`)?.focus();
      scheduleViewed();
      break;
    case 'files':
      showDialog(state.tab === 'History' ? 'Choose commit' : 'Choose file', viewItems().map((item, index) => row(`item:${index}`, item)).join(''), state.tab === 'History' ? 'Filter commits' : 'Filter files');
      break;
    case 'item':
      dismiss();
      select(Number(value), true);
      scheduleViewed();
      break;
    case 'back':
      state.detail = false;
      render();
      app.querySelector(`[data-focus="item:${state.index}"]`)?.focus();
      scheduleViewed();
      break;
    case 'settings':
      showDialog('Settings', row('theme', state.theme === 'dark' ? 'Use light theme' : 'Use dark theme') + row('cleanup', 'Free up space') + row('commands', 'All commands', 'Ctrl+K'));
      break;
    case 'theme':
      state.theme = state.theme === 'dark' ? 'light' : 'dark';
      render();
      activate('settings');
      break;
    case 'commands':
      showDialog('Commands', shortcuts.filter(([key]) => key !== 'manual' || changed().length).map(args => row(...args)).join(''), 'Filter commands');
      break;
    case 'open': {
      const targets = ['Claude', 'Codex', 'T3 Code', 'File Explorer'];
      if (tree().tool) targets.unshift(...targets.splice(targets.indexOf(tree().tool), 1));
      showDialog('Open in', `<p class="dialog-context">${escape(state.repo)} · ${escape(tree().branch)}</p>${targets.map(target => row(`handoff:${target}`, target)).join('')}`);
      break;
    }
    case 'handoff':
      dismiss();
      notify(`Preview · ${value} would open ${state.repo} · ${tree().branch}`);
      break;
    case 'sync': {
      const label = syncLabel();
      if (label.startsWith('Push')) {
        state.ahead[state.tree] = 0;
        if (displayedNotice === state.tree) notice.hidden = true;
      }
      render();
      app.querySelector('[data-focus="sync"]').focus();
      notify(label.startsWith('Push') ? 'Preview · Pushed local commits' : 'Preview · Fetch complete');
      break;
    }
    case 'commit': {
      const commitTree = state.tree;
      state.pending.add(commitTree);
      render();
      report.textContent = `Writing the message with ${tree().tool === 'Codex' ? 'Codex' : 'Claude'}`;
      setTimeout(() => {
        state.pending.delete(commitTree);
        commitMessage(commitSubjects[commitTree], commitTree);
        if (document.activeElement === document.body && !dialog.open) notice.querySelector('button')?.focus();
      }, 450);
      break;
    }
    case 'manual':
      if (changed().length && !state.pending.has(state.tree)) messageDialog();
      break;
    case 'edit':
      messageDialog(value);
      break;
    case 'undo':
      delete state.commits[value];
      state.ahead[value] -= 1;
      state.index = 0;
      render();
      if (state.tree === value) app.querySelector('[data-focus="commit"]:is(.actions *, .reader-bar *)')?.focus();
      notify('Commit undone · Files restored to Changes');
      scheduleViewed();
      break;
    case 'seen':
      dismiss();
      markViewed();
      break;
    case 'copy': {
      const path = viewItems()[state.index];
      dismiss();
      if (path && state.tab !== 'History') {
        navigator.clipboard.writeText(`@${path}`).then(() => notify('File reference copied')).catch(() => notify(`File reference · @${path}`));
      }
      break;
    }
    case 'cleanup':
    case 'review':
      dismiss();
      notice.hidden = true;
      state.page = name;
      render();
      focusContext();
      scheduleViewed();
      break;
    case 'confirm': {
      const group = cleanup[Number(value)];
      showDialog(`Remove ${group.name.toLowerCase()}?`, `<p>${group.proof}</p><ul>${group.items.map(item => `<li>${escape(item)}</li>`).join('')}</ul>
        <footer>${button('close', 'Cancel', 'Cancel', 'soft', false)}${button(`remove:${value}`, `Remove ${group.size}`, `Remove ${group.size}`, 'danger', false)}</footer>`);
      break;
    }
    case 'remove':
      state.removed.add(Number(value));
      dismiss();
      render();
      notify(`Preview · Reclaimed ${cleanup[Number(value)].size}`);
      break;
    case 'close':
      dismiss();
      break;
    case 'dismiss':
      notice.hidden = true;
      focusContext();
      break;
  }
}
document.addEventListener('click', event => {
  const control = event.target.closest('[data-act]');
  if (control) activate(control.dataset.act);
});
document.addEventListener('keydown', event => {
  const key = event.key.toLowerCase();
  if ((event.ctrlKey || event.metaKey) && ['k', 'o'].includes(key)) {
    event.preventDefault();
    activate(key === 'k' ? 'commands' : 'all');
    return;
  }
  if (dialog.open) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp' || (event.key === 'Enter' && event.target.id === 'filter')) {
      const options = [...dialog.querySelectorAll('.option:not([hidden])')];
      if (!options.length) return;
      event.preventDefault();
      const index = options.indexOf(document.activeElement);
      if (event.key === 'Enter') options[0].click();
      else options[index < 0 ? (event.key === 'ArrowDown' ? 0 : options.length - 1) : (index + (event.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length].focus();
    }
    return;
  }
  if (event.altKey && event.key === 'ArrowLeft') {
    event.preventDefault();
    activate('backtree');
  }
  if (event.altKey || event.ctrlKey || event.metaKey || state.page !== 'review') return;
  if (key === 'v') markViewed();
  if (key === 'j' || key === 'k') {
    const index = state.index + (key === 'j' ? 1 : -1);
    if (index >= 0 && index < viewItems().length) { select(index, true); scheduleViewed(); }
  }
});
if (variant !== 'reader' && matchMedia('(max-width: 760px)').matches) state.detail = false;
render();
scheduleViewed();
