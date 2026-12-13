# Website

[shilo.github.io/GetContext](https://shilo.github.io/GetContext/) is one static page with a [live demo](https://shilo.github.io/GetContext/demo/). The [Pages workflow](../.github/workflows/pages.yml) builds and publishes it on every push to `main` that touches the site, the demo or the app's frontend.

| Path | What it is |
| --- | --- |
| [site/](../site/) | The page, its stylesheet and script, the not-found page and the captures in `site/shots/`. No build step and no dependencies. |
| [demo/](../demo/) | An in-memory backend and sample repositories for the live demo. |
| [vite.demo.config.ts](../vite.demo.config.ts) | Builds the real frontend from `src/` against that backend. |
| [scripts/site.mjs](../scripts/site.mjs) | Assembles `_site/` and previews it. |
| [scripts/site-shots.mjs](../scripts/site-shots.mjs) | Captures the page's screenshots from the demo. |

## Commands

- Build: `npm run site:build` writes `_site/` with the page, the brand folder, the social image and the demo.
- Preview: `npm run site:serve` opens `http://localhost:4173/GetContext/`, the same sub-path GitHub Pages uses. Page edits show on reload. The demo needs one build first.
- Captures: `npm run site:shots [-- <name>]` after a build. It drives the demo in Edge and writes each capture in both themes at twice its display size. The clock is held still, so both themes show the same dates and commit ID. It stops if a capture would show the app still loading, run past the window, or come out a different size in each theme.
- Demo alone: `npx vite --config vite.demo.config.ts` serves it with hot reload on port 1421.

Keep every link on the page relative, because the site lives under `/GetContext/`. Only `404.html` uses absolute paths.

## Page

The page is short on purpose: the hero with the product window, four feature tiles, two lines on how the app behaves, and downloads. The tiles follow the four parts of the tagline in order, each with one capture, a heading and one sentence. Add a feature by replacing a tile, not by adding a row.

The hero capture is the whole app window. Each tile capture is cropped to the one thing its heading names, such as the prompt dialog, and taken in the app's narrow layout so its text reads without zooming. The crop comes from the element's position in the demo, not from fixed coordinates. The first tile shows a search across repositories on wide screens, where the hero already shows the work list, and the work list on narrow ones. The commit tile marks every file reviewed before it commits, because review comes first.

Two tiles share a row at one height. Each tile's `--w` and `--h` in `site/index.html` are its capture's size, and the row divides its width by those ratios. After a capture changes size, update those two numbers and the image's `width`, `height` and `srcset`. `--cw` and `--ch` do the same for the `-phone` capture, taken at 420 px, which tiles use at 980 px and below. The hero has a `-tablet` capture for 601 to 980 px and a `-phone` one below that.

## Live demo

The demo is the shipping interface. The frontend's clients already return fakes from `window.__IGC_TEST_*__` hooks in development, and the demo build keeps those hooks by defining `import.meta.env.DEV` as true. `demo/backend.ts` installs them over the sample data in `demo/data/`. Nothing reaches Git, disk or a network, and AI drafts are canned.

On the page the demo starts inside the hero window when that window is at least 940 px wide. Narrower windows and phones open it in a new tab, where the app uses its narrow layout. `?theme=dark|light|system` and `?checkout=<id>` choose the starting state. A visitor who picked a theme on the page gets the demo in that theme.

The demo build keeps Vite's default browser targets. It has been run in Edge only. Firefox and Safari are [not yet checked](../TODO.md#website).

Change the sample data when a new feature needs showing. After a visible change to the app, rebuild and run the captures so the page matches what people will install.

## Downloads

The page reads the repository's releases from the GitHub API when it loads and turns on a platform's button when the newest full release carries a matching installer.

| Platform | Installer names |
| --- | --- |
| Windows | `*-setup.exe`, then `*.msi` |
| macOS | `*.dmg` |
| Linux | `*.AppImage`, then `*.deb` |

Until the first release, the hero's main button is Try the live demo, the Windows slot says the installer is coming and links to the build instructions, and macOS and Linux show as planned. Publishing a release with a matching file is the only step needed: the hero's main button becomes Download with the version, and the demo keeps its button on the hero window. Visitors on a platform without an installer get a plain Download button that leads to the list. Drafts and prereleases are ignored. When a release carries several builds of one installer, Windows and Linux take the 64-bit Intel one. macOS takes a universal one, then an Intel one, which Apple silicon can also run. If GitHub cannot be reached, the Windows slot links to the releases page.

The page's own HTML describes the time before the first release, and that is what visitors without JavaScript and link previews see. After the first release, update that text in `site/index.html`: the hero note and the three platform slots. Do the same for a platform's requirements line when macOS or Linux ships, in `PLATFORMS` in `site/assets/site.js`.

The page tells Windows visitors that SmartScreen may warn about an unsigned installer. Remove that note from `site/index.html` once releases are code signed.
