// GetContext website: theme switch, languages, in-place live demo and release-aware downloads.
(() => {
  'use strict';

  const REPOSITORY = 'Shilo/GetContext';
  const THEME_KEY = 'getcontext-theme';
  const GROUND = { light: '#f0f0f7', dark: '#14141c' };

  const root = document.documentElement;
  const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
  const systemTheme = () => (darkQuery.matches ? 'dark' : 'light');
  const forcedTheme = () => (root.dataset.theme === 'light' || root.dataset.theme === 'dark' ? root.dataset.theme : null);
  const currentTheme = () => forcedTheme() ?? systemTheme();

  const demoUrl = (theme) => `demo/?theme=${theme}`;

  // ---- Language -------------------------------------------------------------

  // English is the page as written. Any other language loads on demand (assets/i18n.js and one file
  // from locales/), so a reader of English downloads neither. Text this script writes is listed here
  // and again in site/locales/en.json; the rest is read from the markup before anything changes it.
  const LOCALE_KEY = 'getcontext-locale';
  const english = {
    'theme.dark': 'Switch to dark theme',
    'theme.light': 'Switch to light theme',
    'demo.starting': 'Starting the demo…',
    'demo.frame': 'GetContext live demo with sample data',
    'download.for': 'Download for {platform}',
    'download.available': 'Available for {platforms}',
    'download.latest': 'See GitHub for the latest build',
    'download.releases': 'Releases on GitHub',
  };
  for (const element of document.querySelectorAll('[data-i18n]')) english[element.dataset.i18n] = element.textContent;
  for (const element of document.querySelectorAll('[data-i18n-attr]')) {
    for (const pair of element.dataset.i18nAttr.split(';')) {
      const [name, key] = pair.split(':');
      english[key] = element.getAttribute(name);
    }
  }

  let language = null; // The language module, once a reader needs more than English.
  let languageLoading = null;
  let picking = null; // The language a choice from the menu is loading. The menu keeps showing it.
  let renderDownloads = null; // Draws the download buttons again, once GitHub has answered.
  const text = (key, values = {}) =>
    language ? language.t(key, values) : english[key].replace(/\{(\w+)\}/g, (match, name) => values[name] ?? match);

  const languageBox = document.querySelector('[data-language]');
  const languageToggle = languageBox?.querySelector('[data-language-toggle]');
  const languageMenu = languageBox?.querySelector('[data-language-menu]');
  const languageItems = [...(languageMenu?.querySelectorAll('[role="menuitemradio"]') ?? [])];

  function storedLocale() {
    try {
      return localStorage.getItem(LOCALE_KEY) ?? '';
    } catch (error) {
      return ''; // Storage can be blocked. The page then follows the browser's language.
    }
  }

  function markLanguage(locale) {
    for (const item of languageItems) item.setAttribute('aria-checked', String(item.value === locale));
  }

  function syncLanguageMenu() {
    if (picking !== null) return;
    // Before the module loads the page is in English: asked for in the address, chosen earlier, or the browser's.
    const chosen = language ? language.choice() : root.dataset.localeAsked || storedLocale();
    markLanguage(languageItems.some((item) => item.value === chosen) ? chosen : '');
  }

  // Runs after every change of language: the module has rewritten the marked text, this script's own follows.
  function renderLanguage() {
    applyTheme();
    if (stage) setStage(stage.dataset.state);
    if (demoFrame) demoFrame.title = text('demo.frame');
    renderDownloads?.();
    syncLanguageMenu();
  }

  // Resolves to the module as soon as it has started, so a choice from the menu need not wait for
  // the first language to finish loading.
  function loadLanguage() {
    if (languageLoading) return languageLoading;
    // The page may be waiting, hidden, for its first language. It shows once that is in place, or failed.
    const show = () => { delete root.dataset.i18nPending; };
    languageLoading = import('./i18n.js').then((module) => {
      const asked = root.dataset.localeAsked ?? '';
      language = module.start({ english, storageKey: LOCALE_KEY, asked, render: renderLanguage });
      language.ready.then(show, show);
      return language;
    });
    // A failed download leaves the page in English, and a later choice may try again.
    languageLoading.catch(() => {
      languageLoading = null;
      show();
    });
    return languageLoading;
  }

  async function pickLanguage(locale) {
    // A choice made here replaces a language named in the address.
    delete root.dataset.localeAsked;
    const url = new URL(location.href);
    if (url.searchParams.has('lang')) {
      url.searchParams.delete('lang');
      history.replaceState(null, '', url);
    }
    picking = locale;
    markLanguage(locale);
    try {
      await (await loadLanguage()).pick(locale);
    } catch (error) {
      // The language could not be downloaded. The menu goes back to what the page shows.
    }
    // A newer choice may have started while this one loaded. The menu follows the page once none is left.
    if (picking === locale) picking = null;
    syncLanguageMenu();
  }

  function openLanguageMenu(open) {
    languageMenu.hidden = !open;
    languageToggle.setAttribute('aria-expanded', String(open));
    if (open) languageItems.find((item) => item.getAttribute('aria-checked') === 'true')?.focus();
  }

  if (languageMenu) {
    languageToggle.addEventListener('click', () => openLanguageMenu(languageMenu.hidden));
    languageMenu.addEventListener('click', (event) => {
      const item = event.target.closest('[role="menuitemradio"]');
      if (!item) return;
      openLanguageMenu(false);
      languageToggle.focus();
      pickLanguage(item.value);
    });
    languageBox.addEventListener('keydown', (event) => {
      if (languageMenu.hidden) {
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
        openLanguageMenu(true);
        event.preventDefault();
        return;
      }
      if (event.key === 'Tab') return openLanguageMenu(false); // Focus moves on, and the menu does not stay behind it.
      if (event.key === 'Escape') {
        openLanguageMenu(false);
        languageToggle.focus();
        return;
      }
      const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      const last = languageItems.length - 1;
      const at = languageItems.indexOf(document.activeElement);
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? last : step ? (Math.max(at, 0) + step + last + 1) % (last + 1) : -1;
      if (next < 0) return;
      event.preventDefault();
      languageItems[next].focus();
    });
    // A press anywhere else closes it. Focus is not the signal: some browsers do not focus a pressed button.
    document.addEventListener('pointerdown', (event) => {
      if (!languageMenu.hidden && !languageBox.contains(event.target)) openLanguageMenu(false);
    });
    syncLanguageMenu();
    languageBox.hidden = false; // Hidden in the markup: it needs this script.
  }
  if (root.dataset.locale) loadLanguage().catch(() => {});

  // ---- Theme ----------------------------------------------------------------

  const themeToggle = document.querySelector('[data-theme-toggle]');
  const themeSources = document.querySelectorAll('source[data-theme-source]');
  const themeColors = document.querySelectorAll('meta[name="theme-color"]');
  const systemColors = [...themeColors].map((meta) => meta.content);

  function applyTheme() {
    const forced = forcedTheme();
    // Each capture ships once per theme, and once more for narrow windows (data-media). A forced theme
    // replaces the color-scheme half of each source's media query. Dark images are for screens only,
    // so a printed page keeps the light ones even under a forced dark theme.
    for (const source of themeSources) {
      const theme = source.dataset.themeSource;
      const width = source.dataset.media ?? '';
      let parts = theme === 'dark' ? ['screen', width, forced ? '' : '(prefers-color-scheme: dark)'] : [width];
      if (forced && theme !== forced) parts = theme === 'light' ? ['print', width] : ['not all'];
      source.media = parts.filter(Boolean).join(' and ') || 'all';
    }
    // A demo opened in its own tab starts in the chosen theme too.
    for (const link of document.querySelectorAll('a[data-demo-start]')) link.href = forced ? demoUrl(forced) : 'demo/';
    themeColors.forEach((meta, index) => { meta.content = forced ? GROUND[forced] : systemColors[index]; });
    if (themeToggle) {
      const label = text(currentTheme() === 'dark' ? 'theme.light' : 'theme.dark');
      themeToggle.setAttribute('aria-label', label);
      themeToggle.title = label;
    }
    syncDemoTheme();
  }

  function toggleTheme() {
    const next = currentTheme() === 'dark' ? 'light' : 'dark';
    // Choosing the system's own theme clears the override, so the page follows the system again.
    const override = next === systemTheme() ? null : next;
    if (override) root.dataset.theme = override;
    else delete root.dataset.theme;
    try {
      if (override) localStorage.setItem(THEME_KEY, override);
      else localStorage.removeItem(THEME_KEY);
    } catch (error) {
      // Storage can be blocked. The choice then lasts for this visit only.
    }
    applyTheme();
  }

  themeToggle?.addEventListener('click', toggleTheme);
  if (themeToggle) themeToggle.hidden = false; // Hidden in the markup: it needs this script.
  darkQuery.addEventListener('change', applyTheme);

  // ---- Live demo ------------------------------------------------------------

  // Below this width the app switches to its narrow layout, so the demo opens in its own tab instead.
  const MIN_INLINE_WIDTH = 940;
  const stage = document.querySelector('[data-stage]');
  const stageScreen = stage?.querySelector('[data-stage-screen]');
  const stageIdle = stage?.querySelector('[data-stage-idle]');
  const stageLive = stage?.querySelector('[data-stage-live]');
  const stageStatus = stage?.querySelector('[data-stage-status]');
  const demoStart = stage?.querySelector('[data-demo-bar]');
  const demoOpen = stage?.querySelector('[data-demo-open]');
  const demoExit = stage?.querySelector('[data-demo-exit]');
  const REVEAL_TIMEOUT_MS = 6000;
  let demoFrame = null;
  let demoTheme = null;
  let demoTrigger = null;
  let demoInBar = false; // The stage's own button appears once Download takes the hero's main button.
  let demoRun = 0; // Numbers each start, so a late message from a restarted demo is ignored.
  let revealTimer = 0;

  // Without a forced theme the demo follows the system by itself, so a system change never restarts it.
  const wantedDemoTheme = () => forcedTheme() ?? 'system';

  function setStage(state) {
    stage.dataset.state = state;
    const live = state !== 'idle';
    demoStart.hidden = live || !demoInBar;
    demoOpen.hidden = !live;
    demoExit.hidden = !live;
    stageIdle.hidden = live;
    stageLive.hidden = !live;
    const status = state === 'loading' ? text('demo.starting') : '';
    if (stageStatus.textContent !== status) stageStatus.textContent = status; // Written once, so it is announced once.
  }

  function startDemo(event) {
    if (!stage || stageScreen.clientWidth < MIN_INLINE_WIDTH) return; // The link opens the demo in a new tab.
    event.preventDefault();
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    stage.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
    if (demoFrame) return;
    demoTrigger = event.currentTarget;
    demoTheme = wantedDemoTheme();
    demoFrame = document.createElement('iframe');
    demoFrame.title = text('demo.frame');
    demoFrame.allow = 'clipboard-write';
    // The demo announces its first painted diff. The timer covers a demo that never does.
    demoFrame.addEventListener('load', () => {
      clearTimeout(revealTimer);
      revealTimer = setTimeout(revealDemo, REVEAL_TIMEOUT_MS);
    });
    demoFrame.src = `${demoUrl(demoTheme)}&run=${++demoRun}`;
    demoOpen.href = demoUrl(demoTheme);
    setStage('loading');
    stageScreen.append(demoFrame);
    demoExit.focus({ preventScroll: true }); // Stay with the demo while it loads.
  }

  function revealDemo() {
    clearTimeout(revealTimer);
    if (!demoFrame || stage.dataset.state !== 'loading') return;
    setStage('live');
    // Hand the keyboard to the demo unless the visitor has already moved on.
    const focused = document.activeElement;
    if (focused === demoExit || focused === document.body) demoFrame.focus({ preventScroll: true });
  }

  window.addEventListener('message', (event) => {
    if (event.origin !== location.origin || !demoFrame || event.source !== demoFrame.contentWindow) return;
    if (event.data?.type === 'getcontext-demo:ready' && event.data.run === String(demoRun)) revealDemo();
  });

  function exitDemo() {
    if (!demoFrame) return;
    clearTimeout(revealTimer);
    // The keyboard goes back to a demo button only if it was in the demo, not when the visitor has moved on.
    const focused = document.activeElement;
    const wasInDemo = focused === document.body || stage.contains(focused);
    demoFrame.remove();
    demoFrame = null;
    demoTheme = null;
    setStage('idle');
    if (!wasInDemo) return;
    const shown = (element) => element && !element.hidden && element.getClientRects().length > 0 && element.tabIndex >= 0;
    const back = [demoTrigger, demoStart, document.querySelector('[data-demo-hero]')].find(shown);
    back?.focus({ preventScroll: true });
  }

  function syncDemoTheme() {
    if (!demoFrame || demoTheme === wantedDemoTheme()) return;
    // The demo reads a chosen theme once at start, so choosing another restarts it.
    clearTimeout(revealTimer);
    demoTheme = wantedDemoTheme();
    setStage('loading');
    demoFrame.src = `${demoUrl(demoTheme)}&run=${++demoRun}`;
    demoOpen.href = demoUrl(demoTheme);
  }

  for (const trigger of document.querySelectorAll('[data-demo-start]')) trigger.addEventListener('click', startDemo);
  demoExit?.addEventListener('click', exitDemo);
  // A window narrowed below the app's desktop layout closes the demo instead of squeezing it.
  if (stageScreen && 'ResizeObserver' in window) {
    new ResizeObserver(() => {
      if (demoFrame && stageScreen.clientWidth < MIN_INLINE_WIDTH) exitDemo();
    }).observe(stageScreen);
  }

  // ---- Downloads ------------------------------------------------------------

  // A platform becomes downloadable when the latest GitHub release carries a matching installer.
  // `prefer` picks among several builds of one installer type, the one most machines can run first.
  // An Apple silicon Mac runs an Intel build, and not the other way around.
  const INTEL = /x64|amd64|x86_64/i;
  const PLATFORMS = {
    windows: { name: 'Windows', requirement: 'Windows 11', installers: [/-setup\.exe$/i, /\.msi$/i], prefer: [INTEL] },
    macos: { name: 'macOS', requirement: 'macOS', installers: [/\.dmg$/i], prefer: [/universal/i, INTEL] },
    linux: { name: 'Linux', requirement: 'Linux', installers: [/\.AppImage$/i, /\.deb$/i], prefer: [INTEL] },
  };
  const RELEASE_CACHE_KEY = 'getcontext-release';
  const RELEASE_CACHE_MS = 10 * 60 * 1000;
  const RELEASES_URL = `https://github.com/${REPOSITORY}/releases`;
  const DOWNLOAD_PATH = `/${REPOSITORY}/releases/download/`.toLowerCase();

  // Only this repository's own release files are ever linked.
  function isReleaseFile(url) {
    try {
      const parsed = new URL(url);
      return parsed.origin === 'https://github.com' && parsed.pathname.toLowerCase().startsWith(DOWNLOAD_PATH);
    } catch (error) {
      return false;
    }
  }

  function visitorPlatform() {
    const agent = navigator.userAgent ?? '';
    if (/android|iphone|ipad|ipod/i.test(agent)) return null;
    const platform = (navigator.userAgentData?.platform || navigator.platform || agent).toLowerCase();
    if (platform.includes('win')) return 'windows';
    // An iPad can call itself a Mac. A touch screen gives it away.
    if (platform.includes('mac')) return navigator.maxTouchPoints > 1 ? null : 'macos';
    if (platform.includes('linux') || platform.includes('x11')) return 'linux';
    return null;
  }

  function formatSize(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return '';
    const megabytes = bytes / (1024 * 1024);
    return `${megabytes >= 10 ? Math.round(megabytes) : megabytes.toFixed(1)} MB`;
  }

  function readCachedRelease() {
    try {
      const cached = JSON.parse(sessionStorage.getItem(RELEASE_CACHE_KEY) ?? 'null');
      if (cached && Date.now() - cached.at < RELEASE_CACHE_MS) return cached.release;
    } catch (error) {
      // A blocked or corrupt cache only costs one extra request.
    }
    return undefined;
  }

  function cacheRelease(release) {
    try {
      sessionStorage.setItem(RELEASE_CACHE_KEY, JSON.stringify({ at: Date.now(), release }));
    } catch (error) {
      // Storage can be blocked. The next page view asks GitHub again.
    }
  }

  // Resolves to the latest release, or null when none has been published yet.
  async function latestRelease() {
    const cached = readCachedRelease();
    if (cached !== undefined) return cached;
    // The list answers 200 with an empty array before the first release, where /releases/latest would
    // log a 404 in the visitor's console. Newest comes first; drafts and prereleases are skipped.
    const response = await fetch(`https://api.github.com/repos/${REPOSITORY}/releases?per_page=10`, {
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
    const list = await response.json();
    const latest = (Array.isArray(list) ? list : []).find((item) => !item.draft && !item.prerelease);
    const release = latest
      ? {
          version: String(latest.tag_name ?? ''),
          assets: (Array.isArray(latest.assets) ? latest.assets : []).map((asset) => ({
            name: String(asset.name ?? ''),
            size: Number(asset.size),
            url: String(asset.browser_download_url ?? ''),
          })),
        }
      : null;
    cacheRelease(release);
    return release;
  }

  function installerFor(platform, release) {
    if (!release) return null;
    const { installers, prefer } = PLATFORMS[platform];
    for (const pattern of installers) {
      const matches = release.assets.filter((item) => pattern.test(item.name) && isReleaseFile(item.url));
      if (!matches.length) continue;
      for (const build of prefer) {
        const match = matches.find((item) => build.test(item.name));
        if (match) return match;
      }
      return matches[0];
    }
    return null;
  }

  // The slot's words now come from this script, so the language module leaves them alone.
  // An installer downloads in place. Any other link is a page on GitHub, which opens in its own tab.
  function setSlotLink(link, label, words, href, primary, icon) {
    delete label.dataset.i18n;
    label.textContent = words;
    link.href = href;
    for (const [name, value] of [['target', '_blank'], ['rel', 'noopener'], ['aria-describedby', 'new-tab']]) {
      if (primary) link.removeAttribute(name);
      else link.setAttribute(name, value);
    }
    link.classList.toggle('primary', primary);
    link.classList.toggle('bordered', !primary);
    link.querySelector('use')?.setAttribute('href', icon);
    link.hidden = false;
  }

  function showDownloads(release) {
    const installers = {};
    for (const [platform, details] of Object.entries(PLATFORMS)) {
      const slot = document.querySelector(`[data-platform="${platform}"]`);
      const status = slot?.querySelector('[data-platform-status]');
      const link = slot?.querySelector('[data-platform-link]');
      const label = slot?.querySelector('[data-platform-label]');
      if (!status || !link || !label) continue;
      const installer = installerFor(platform, release);
      installers[platform] = installer;
      if (installer) {
        slot.dataset.state = 'available';
        delete status.dataset.i18n;
        status.textContent = [release.version, formatSize(installer.size), details.requirement].filter(Boolean).join(' · ');
        setSlotLink(link, label, text('download.button'), installer.url, true, '#i-download');
      }
      // Without an installer the slot keeps what the markup says: coming soon, or planned.
    }

    const help = document.querySelector('[data-unsigned-help]');
    if (help) help.hidden = !installers.windows;

    const primary = document.querySelector('[data-download-primary]');
    const primaryLabel = primary?.querySelector('[data-download-label]');
    const note = document.querySelector('[data-release-note]');
    const visitor = visitorPlatform();
    const available = Object.keys(PLATFORMS).filter((platform) => installers[platform]);
    if (!primary || !primaryLabel || !available.length) return;

    showTopDownload(visitor && installers[visitor] ? visitor : null, installers[visitor], release);

    // An installer exists, so Download becomes the hero's main action and the demo's button moves to its window.
    const heroDemo = document.querySelector('[data-demo-hero]');
    const hadFocus = heroDemo && document.activeElement === heroDemo;
    primary.hidden = false;
    if (heroDemo) heroDemo.hidden = true;
    if (hadFocus) primary.focus({ preventScroll: true });
    demoInBar = true;
    if (stage) setStage(stage.dataset.state);

    primary.querySelector('.version')?.remove();
    const version = document.createElement('span');
    version.className = 'version';
    version.textContent = release.version;
    if (visitor && installers[visitor]) {
      // The visitor's own platform has an installer: the button downloads it.
      primary.href = installers[visitor].url;
      primaryLabel.textContent = text('download.for', { platform: PLATFORMS[visitor].name });
      if (note) note.textContent = [PLATFORMS[visitor].requirement, formatSize(installers[visitor].size)].filter(Boolean).join(', ');
    } else {
      // Another platform, or a phone: show what exists and let the visitor choose below.
      primary.href = '#download';
      primaryLabel.textContent = text('download.button');
      const names = available.map((platform) => PLATFORMS[platform].name);
      if (note) note.textContent = text('download.available', { platforms: names.join(', ') });
    }
    primary.append(version);
    if (note) note.hidden = false;
  }

  // The header's button. With an installer for the visitor's platform it downloads that one, and the
  // arrow joined to it leads to the rest. Otherwise it stays one button that leads to the downloads.
  function showTopDownload(platform, installer, release) {
    const top = document.querySelector('[data-download-top]');
    const main = top?.querySelector('[data-download-top-main]');
    const short = top?.querySelector('[data-download-top-short]');
    const long = top?.querySelector('[data-download-top-long]');
    const more = top?.querySelector('[data-download-top-more]');
    if (!main || !short || !long || !more) return;
    main.classList.replace('bordered', 'primary');
    main.href = platform ? installer.url : '#download';
    main.title = platform ? [release.version, formatSize(installer.size)].filter(Boolean).join(' · ') : '';
    if (platform) long.textContent = text('download.for', { platform: PLATFORMS[platform].name });
    long.hidden = !platform;
    short.hidden = Boolean(platform);
    more.hidden = !platform;
    top.classList.toggle('joined', Boolean(platform));
  }

  // GitHub could not be asked (offline, blocked or rate limited), so the page cannot tell whether an
  // installer exists. Point at the releases page instead of claiming either way.
  function showReleasesLink() {
    const slot = document.querySelector('[data-platform="windows"]');
    const status = slot?.querySelector('[data-platform-status]');
    const link = slot?.querySelector('[data-platform-link]');
    const label = slot?.querySelector('[data-platform-label]');
    if (!status || !link || !label) return;
    slot.dataset.state = 'unknown';
    delete status.dataset.i18n;
    status.textContent = text('download.latest');
    setSlotLink(link, label, text('download.releases'), RELEASES_URL, false, '#i-external');
  }

  applyTheme();
  latestRelease()
    .then((release) => { renderDownloads = () => showDownloads(release); })
    .catch(() => { renderDownloads = showReleasesLink; })
    .then(() => renderDownloads());
})();
