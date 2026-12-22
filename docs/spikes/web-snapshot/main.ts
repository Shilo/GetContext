// Prototype: the real interface over a snapshot that the user's own Git wrote.
// The snapshot arrives in the link (after #d=), as a dropped or chosen file, or as pasted text.
// Nothing is sent anywhere: this page makes no network request with the snapshot.
import { parseSnapshot, toRepositories } from './snapshot';

const MARKS = 'getcontext-snapshot:marks';
const KEPT = 'getcontext-snapshot:text';

async function fromLink(): Promise<string | null> {
  const match = /^#d=([A-Za-z0-9_-]+)$/.exec(location.hash);
  if (!match) return null;
  const bytes = Uint8Array.from(atob(match[1].replaceAll('-', '+').replaceAll('_', '/')), (char) => char.charCodeAt(0));
  const text = await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'))).text();
  // Drop the snapshot from the address bar once it is read.
  history.replaceState(null, '', location.pathname + location.search);
  return text;
}

function fromPerson(): Promise<string> {
  const intake = document.querySelector<HTMLElement>('#intake')!;
  intake.hidden = false;
  return new Promise((resolve) => {
    const take = (text: string) => {
      if (!text.startsWith('@@@ snapshot ')) {
        intake.querySelector('.problem')!.textContent = 'That is not a snapshot. Run the command above and use the file it writes.';
        return;
      }
      intake.hidden = true;
      resolve(text);
    };
    intake.querySelector<HTMLInputElement>('input')!.addEventListener('change', async (event) => {
      const file = (event.target as HTMLInputElement).files?.[0];
      if (file) take(await file.text());
    });
    document.addEventListener('dragover', (event) => event.preventDefault());
    document.addEventListener('drop', async (event) => {
      event.preventDefault();
      const file = event.dataTransfer?.files[0];
      if (file) take(await file.text());
    });
    document.addEventListener('paste', (event) => {
      const text = event.clipboardData?.getData('text/plain');
      if (text) take(text);
    });
  });
}

const started = performance.now();
const text = await fromLink() ?? sessionStorage.getItem(KEPT) ?? await fromPerson();
// Kept for this tab only, so a reload shows the same review.
try { sessionStorage.setItem(KEPT, text); } catch { /* Too large to keep; a reload asks for the file again. */ }

const built = toRepositories(parseSnapshot(text));

// Review marks outlive the snapshot: a file marked reviewed stays reviewed in the
// next snapshot unless its content changed, and then it comes back as changed.
type Saved = Record<string, Record<string, string[]>>;
const saved: Saved = JSON.parse(localStorage.getItem(MARKS) ?? '{}');
for (const checkout of built.checkouts) {
  for (const [path, versions] of Object.entries(saved[checkout.checkout.path] ?? {})) checkout.marks.set(path, versions);
}

Object.assign(globalThis, { __SNAPSHOT__: built });
const { installDemo } = await import('../../../demo/backend');
installDemo(new URLSearchParams(location.search));

const review = (window as unknown as { __GETCONTEXT_TEST_REVIEW__: { setViewed: (...args: unknown[]) => Promise<unknown> } }).__GETCONTEXT_TEST_REVIEW__;
const setViewed = review.setViewed.bind(review);
review.setViewed = async (...args) => {
  const result = await setViewed(...args);
  const checkout = built.checkouts.find((item) => item.checkout.id === args[0]);
  if (checkout) {
    saved[checkout.checkout.path] = Object.fromEntries(checkout.marks);
    localStorage.setItem(MARKS, JSON.stringify(saved));
  }
  return result;
};

document.title = 'GetContext snapshot review (prototype)';
Object.assign(globalThis, {
  __SNAPSHOT_STATS__: { ...built.counts, characters: text.length, parseMs: Math.round(performance.now() - started) },
});
await import('../../../src/main');
