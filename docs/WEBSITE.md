# Website

[shilo.github.io/GetContext](https://shilo.github.io/GetContext/) is one static page with a [live demo](https://shilo.github.io/GetContext/demo/). The [Pages workflow](../.github/workflows/pages.yml) builds and publishes it on every push to `main` that touches the site, the demo or the app's frontend.

| Path | What it is |
| --- | --- |
| [site/](../site/) | The page, its stylesheet and script, the not-found page and the captures in `site/shots/`. |
| [site/locales/](../site/locales/) | One file of text per language, and notes for translators. |
| [scripts/site-i18n.js](../scripts/site-i18n.js) | The language module. The build bundles it with [whisper-i18n](https://github.com/Shilo/whisper-i18n). |
| [site/THIRD-PARTY-NOTICES.txt](../site/THIRD-PARTY-NOTICES.txt) | Licenses of the packages in the page, the demo and the app. `npm run notices` rewrites it after a dependency change. |
| [demo/](../demo/) | An in-memory backend and sample repositories for the live demo. |
| [vite.demo.config.ts](../vite.demo.config.ts) | Builds the real frontend from `src/` against that backend. |
| [scripts/site.mjs](../scripts/site.mjs) | Assembles `_site/` and previews it. |
| [scripts/site-shots.mjs](../scripts/site-shots.mjs) | Captures the page's screenshots from the demo. |
| [scripts/site-smoke.mjs](../scripts/site-smoke.mjs) | Opens the built demo, and the page in another language, and fails on any error. |
| [site/site.test.ts](../site/site.test.ts) | Keeps the page, its script and the language files in agreement. Part of `npm test`. |

## Commands

- Build: `npm run site:build` writes `_site/` with the page, the brand folder, the social image, the language module and the demo.
- Preview: `npm run site:serve` opens `http://localhost:4173/GetContext/`, the same sub-path GitHub Pages uses. Page edits show on reload. The demo and the language module need one build first.
- Languages: `npm run check:locales` (part of `npm run check`) checks the website's and the app's language files against their English ones, and `npm test` fails when a website language lacks a key or changes a placeholder.
- Smoke check: `npm run site:smoke` after a build. It opens the demo and the page in German in one headless browser.
- Captures: `npm run site:shots [-- <name>]` after a build. It drives the demo in Edge and writes each capture in both themes at twice its display size. The clock is held still, so both themes show the same dates and commit ID. It stops if a capture would show the app still loading, run past the window, or come out a different size in each theme.
- Demo alone: `npx vite --config vite.demo.config.ts` serves it with hot reload on port 1421.

Keep every link on the page relative, because the site lives under `/GetContext/`. Only `404.html` uses absolute paths.

## Page

The page is short on purpose: the hero with the product window, Recent work, four feature tiles, two lines on how the app behaves, and downloads. Words come before their image, so the heading says what to look for. Add a feature by replacing a tile, not by adding a row.

Recent work leads because it is where the app differs most from other Git clients. It shows the list's two tabs side by side at the app's own size, To review and Uncommitted. Each has its name and one line under it. The name stays in English, as the capture shows it. The sample data gives each tab one folder the other lacks, so the two lists differ at a glance. A phone shows one list, as a narrow window does, with both captions under it.

The hero capture is the whole app window. Each tile capture is cropped to the one thing its heading names, such as the prompt dialog, and taken in the app's narrow layout so its text reads without zooming. The crop comes from the element's position in the demo, not from fixed coordinates. The commit tile marks every file reviewed before it commits, because review comes first.

Two tiles share a row at one height. Each tile's `--w` and `--h` in `site/index.html` are its capture's size, and the row divides its width by those ratios. Images rest on the row's floor, so two tiles stay level when one has more words. After a capture changes size, update those two numbers and the image's `width`, `height` and `srcset`. `--cw` and `--ch` do the same for the `-phone` capture, taken at 420 px, which tiles use at 980 px and below. The hero has a `-tablet` capture for 601 to 980 px and a `-phone` one below that.

The header stays small: the logo, one link to the features, the language, theme and source icons, and Download. The source code is linked from that icon, the hero's "Free and open source" note and the footer, so the hero keeps its one button. At 520 px and below Download is an icon, and at 420 px and below the source icon gives way to it. Links to GitHub open in a new tab, so the page stays open behind them. Installers download in place. The whole demo card starts the demo for a pointer, its bar included. The buttons do the same for a keyboard.

The headline carries the logo's `//` as a small mark. It is drawn by the stylesheet, so it is not read aloud, indexed or translated.

## Languages

The page reads in ten languages: English, Spanish, Simplified Chinese, Brazilian Portuguese, Japanese, German, French, Korean, Turkish and Indonesian. The demo and the captures stay in English, because the app has no translations yet.

English is the page itself, so a reader of English downloads nothing extra and the page works without JavaScript. For any other language the page fetches the language module (`assets/i18n.js`, about 2.4 kB compressed) and one file from `locales/`. A script in the page's head picks the language before the first paint: `?lang=de` in the address, then a choice saved from the menu, then the browser's languages. While that language loads, the page stays hidden for at most 1.5 seconds, so English never flashes first. The menu in the header lists each language under its own name, and Automatic follows the browser again. It is the page's own, drawn like the app's menus: a button and a list of rows in `site/index.html`, styled under `.language-menu` in `site.css`, with the chosen row marked.

To change or add text:

- Mark an element with `data-i18n="key"`, or an attribute with `data-i18n-attr="alt:key"`. A marked element holds text only, with no tags inside.
- Put the same English in `site/locales/en.json`. Text the script writes goes in the `english` table at the top of `site/assets/site.js` as well.
- Translate it in the other nine files. [TRANSLATING.md](../site/locales/TRANSLATING.md) has the tone and the terms, and the `whisper-translate` skill that ships with whisper-i18n does the work.
- Run `npm test` and `npm run check`. They fail when the page, the script and the files disagree, or a language lacks a key.

To add a language, add its file, its row in the menu, its entry in the head script's `known` list and in `LOCALES` in `scripts/site-i18n.js`. The test names any place you missed. Link previews and search results stay in English, because they do not run scripts.

## Live demo

The demo is the shipping interface. The frontend's clients already return fakes from `window.__GETCONTEXT_TEST_*__` hooks in development, and the demo build keeps those hooks by defining `import.meta.env.DEV` as true. `demo/backend.ts` installs them over the sample data in `demo/data/`. Nothing reaches Git, disk or a network, and AI drafts are canned.

On the page the demo starts inside the hero window when that window is at least 940 px wide. Narrower windows and phones open it in a new tab, where the app uses its narrow layout. `?theme=dark|light|system` and `?checkout=<id>` choose the starting state. A visitor who picked a theme on the page gets the demo in that theme.

The demo build keeps Vite's default browser targets. It has been run in Edge only. Firefox and Safari are [not yet checked](../TODO.md#website).

Change the sample data when a new feature needs showing. After a visible change to the app, rebuild and run the captures so the page matches what people will install.

## When you change the app

The demo is the app itself, built from `src/` on every publish, so its screens and behavior follow the app on their own. The sample data in `demo/data/` stays as it is, and so do its commit IDs.

- Every publish runs `npm run check` and `npm test`, builds the site, then runs `npm run site:smoke`. Any failure stops the publish, and the last good site stays up.
- A new method on a client (`src/*-client.ts`) fails `npm run check` until `demo/backend.ts` or `demo/cleanup.ts` answers it.
- A new `window.__GETCONTEXT_TEST_*__` hook fails `npm test` until `demo/backend.ts` installs it.
- Use `import.meta.env.DEV` only to gate a test hook. The demo build turns DEV on, so anything else behind it would ship on the public site. `npm test` checks this.
- A new first-run notice or preference needs a default in `preferences` in `demo/backend.ts`, so visitors are not stopped by a prompt.
- The captures do not update on their own. After a visible change, run `npm run site:build`, then `npm run site:shots`, and look at the new images.
- To check before pushing: `npm run check`, `npm test`, `npm run site:build`, `npm run site:smoke`.

## Downloads

The page reads the repository's releases from the GitHub API when it loads and turns on a platform's button when the newest full release carries a matching installer.

| Platform | Installer names |
| --- | --- |
| Windows | `*-setup.exe`, then `*.msi` |
| macOS | `*.dmg` |
| Linux | `*.AppImage`, then `*.deb` |

The hero has one action at every stage, Try the demo, with "Free and open source" under it. Downloading lives in the header and in the download section. Until the first release, the header's Download leads to the download section, the Windows slot says the installer is coming and links to the build instructions, and macOS and Linux show as planned. Publishing a release with a matching file is the only step needed. The header's Download becomes a split button: its main part downloads the installer for the visitor's platform, and the arrow joined to it leads to every download. Visitors on a platform without an installer get a plain Download button that leads to the list. One button on the first screen carries the main color: the header's Download when it downloads directly, and Try the demo otherwise. Drafts and prereleases are ignored. When a release carries several builds of one installer, Windows and Linux take the 64-bit Intel one. macOS takes a universal one, then an Intel one, which Apple silicon can also run. If GitHub cannot be reached, the Windows slot links to the releases page.

The page's own HTML describes the time before the first release, and that is what visitors without JavaScript and link previews see. After the first release, update that text in `site/index.html`: the three platform slots. Do the same for a platform's requirements line when macOS or Linux ships, in `PLATFORMS` in `site/assets/site.js`.

The page tells Windows visitors that SmartScreen may warn about an unsigned installer. Remove that note from `site/index.html` once releases are code signed.
