// Step through a concept from the command line, for scripted walkthroughs and simulated first-use tests.
//   node drive.mjs <A|B|C|D|E> <run-name> [step ...]      E is the chosen UI in ui/ (REDESIGN §11)
// Steps replay from the launch screen every time, so a run is its list of steps:
//   e12            click element e12 as numbered in the previous output
//   "type:text"    type into the focused field
//   key:Escape     press a key
// Prints the numbered visible controls and writes a screenshot. Layouts are lettered so a reader of the
// output is not told which design they are looking at.
// Needs playwright-core from a scratch folder: set PLAYWRIGHT_CORE to its module directory. Uses installed Edge.
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_CORE ?? 'playwright-core');
const concepts = { A: 'current', B: 'tree', C: 'queue', D: 'worklist', E: 'ui' };
const [letter, run, ...steps] = process.argv.slice(2);
if (!concepts[letter] || !run) { console.error('usage: node drive.mjs <A|B|C|D|E> <run-name> [step ...]'); process.exit(2); }
const out = process.env.DRIVE_OUT ?? join(process.env.TEMP ?? '.', 'redesign-runs');
mkdirSync(out, { recursive: true });
// The chosen UI answers its simulated AI at once (fast=1) and starts with the sidebar as on first run.
const url = new URL(letter === 'E' ? './ui/index.html' : './index.html', import.meta.url);
url.search = `${process.env.DRIVE_QUERY ? `${process.env.DRIVE_QUERY}&` : ''}${letter === 'E' ? 'fast=1&side=open&theme=dark' : `concept=${concepts[letter]}`}`;

const number = () => {
  const seen = [];
  // Rows scrolled out of a list are still listed, marked as needing a scroll; clicking one scrolls to it.
  const visible = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden'; };
  const below = (el) => { const box = el.closest('.side-scroll, .list-scroll, .scroll, .scroller, .page, .diff-pane, .rail'); if (!box) return false; const r = el.getBoundingClientRect(), b = box.getBoundingClientRect(); return r.top >= b.bottom - 4 || r.bottom <= b.top + 4; };
  // A layer covers the page: only its controls can be reached.
  const layer = document.querySelector('.pop');
  const root = layer ?? document;
  document.querySelectorAll('[data-e]').forEach((el) => el.removeAttribute('data-e'));
  for (const el of root.querySelectorAll('button, input, textarea, [role="button"]')) {
    if (!visible(el)) continue;
    const id = `e${seen.length + 1}`;
    el.setAttribute('data-e', id);
    const kind = el.matches('input, textarea') ? 'field' : el.classList.contains('line') ? 'code line' : el.getAttribute('role') === 'tab' ? 'tab' : 'button';
    const name = (el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 130);
    const state = [el.getAttribute('aria-current') === 'true' || el.getAttribute('aria-current') === 'page' || el.getAttribute('aria-selected') === 'true' ? 'selected' : '',
      el.getAttribute('aria-expanded') === 'true' ? 'expanded' : el.getAttribute('aria-expanded') === 'false' ? 'collapsed' : ''].filter(Boolean).join(', ');
    seen.push(`${id}  ${kind}  "${name}"${state ? `  (${state})` : ''}${below(el) ? '  [not on screen until you scroll this list]' : ''}`);
  }
  if (layer) seen.push('(a panel is open over the page; key:Escape closes it)');
  const toast = document.querySelector('.toast')?.innerText;
  return { seen, toast, heading: document.querySelector('.identity, .crumb')?.innerText.replace(/\s+/g, ' ').trim() };
};

const browser = await chromium.launch({ channel: 'msedge' });
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 860 }, deviceScaleFactor: 1 });
  await page.goto(url.href);
  await page.evaluate(number);
  for (const step of steps) {
    if (/^e\d+$/.test(step)) {
      const target = page.locator(`[data-e="${step}"]`);
      if (!(await target.count())) { console.log(`STEP FAILED: there is no ${step} on this screen. Nothing was clicked.`); break; }
      await target.click();
    } else if (step.startsWith('type:')) await page.keyboard.type(step.slice(5));
    else if (step.startsWith('key:')) await page.keyboard.press(step.slice(4));
    else { console.log(`STEP FAILED: "${step}" is not a step.`); break; }
    await page.evaluate(number);
  }
  const state = await page.evaluate(number);
  const shot = join(out, `${run}-${String(steps.length).padStart(2, '0')}.png`);
  await page.mouse.move(0, 0);
  await page.screenshot({ path: shot });
  console.log(`Screenshot: ${shot}`);
  if (state.heading) console.log(`Top-left of window reads: ${state.heading}`);
  if (state.toast) console.log(`Message shown at the bottom: ${state.toast}`);
  console.log(`Controls you can use now:\n${state.seen.join('\n')}`);
} finally {
  await browser.close();
}
