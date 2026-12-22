import {
  addCheckout, branchLine, daysAgo, demoBranch, hoursAgo, mainLine, markReviewed, minutesAgo, newRepository,
} from '../model';
import type { CommitInput, DemoRepository, Excerpt } from '../model';
import * as f from './storefront-files';

const maya = { name: 'Maya Chen', email: 'maya@example.com' };
const sam = { name: 'Sam Ortiz', email: 'sam@example.com' };
const priya = { name: 'Priya Raman', email: 'priya@example.com' };
const leo = { name: 'Leo Park', email: 'leo@example.com' };

const x = (path: string, at: number, before: string, after: string, kind?: Excerpt['kind']): Excerpt => ({ path, at, before, after, kind });

/** main, newest first. Squash merges of earlier pull requests, some written with agents. */
const history: CommitInput[] = [
  {
    subject: 'feat(product): swipeable image gallery (#127)', author: maya, at: hoursAgo(5),
    body: 'Swipe between product photos on touch screens; arrows and dots elsewhere.',
    excerpts: [x('src/routes/Product.svelte', 8, `{#await product then item}
  <main class="product">
    <img src={item.images[0]} alt={item.name} />
    <h1>{item.name}</h1>`, `{#await product then item}
  <main class="product">
    <Gallery images={item.images} label={item.name} />
    <h1>{item.name}</h1>`), x('src/components/Gallery.svelte', 1, '', `<script lang="ts">
  let { images, label }: { images: string[]; label: string } = $props();
  let index = $state(0);
  let start = 0;
</script>

<div class="gallery" role="region" aria-label={\`\${label} photos\`}
  ontouchstart={(event) => { start = event.touches[0].clientX; }}
  ontouchend={(event) => {
    const moved = event.changedTouches[0].clientX - start;
    if (Math.abs(moved) > 40) index = (index + (moved < 0 ? 1 : images.length - 1)) % images.length;
  }}>
  <img src={images[index]} alt={\`\${label}, photo \${index + 1} of \${images.length}\`} />
</div>
`, 'added')],
  },
  {
    subject: 'fix(a11y): describe product images for screen readers (#126)', author: sam, at: hoursAgo(28),
    excerpts: [x('src/components/ProductCard.svelte', 7, `<a class="product-card" href={\`/products/\${product.slug}\`}>
  <img src={product.images[0]} alt="" loading="lazy" />
  <span class="name">{product.name}</span>`, `<a class="product-card" href={\`/products/\${product.slug}\`}>
  <img src={product.images[0]} alt={product.name} loading="lazy" />
  <span class="name">{product.name}</span>`)],
  },
  {
    subject: 'chore(deps): update vite to 6.1.0 (#125)', author: priya, at: daysAgo(2),
    excerpts: [x('package.json', 13, `    "svelte-check": "^4.1.4",
    "typescript": "^5.7.3",
    "vite": "^6.0.11"
  }`, `    "svelte-check": "^4.1.4",
    "typescript": "^5.7.3",
    "vite": "^6.1.0"
  }`), x('package-lock.json', 24, `    "node_modules/vite": {
      "version": "6.0.11",
      "dev": true,`, `    "node_modules/vite": {
      "version": "6.1.0",
      "dev": true,`)],
  },
  {
    subject: 'feat(footer): add help and returns links (#124)', author: leo, at: daysAgo(3),
    excerpts: [x('src/App.svelte', 18, `  <Home />
{/if}`, `  <Home />
{/if}

<footer class="site-footer">
  <a href="/help">Help</a>
  <a href="/returns">Returns &amp; exchanges</a>
  <a href="/contact">Contact</a>
</footer>`)],
  },
  {
    subject: 'refactor(cart): keep cart state in a rune store (#122)', author: maya, at: daysAgo(4),
    body: 'One Cart class with $state lines replaces the writable store and its subscribers.',
    excerpts: [x('src/lib/cart-store.svelte.ts', 1, `import { writable } from 'svelte/store';
import { addLine, removeLine, setQuantity, type CartLine } from './cart';

export const lines = writable<CartLine[]>([]);`, `import { addLine, removeLine, setQuantity, type CartLine } from './cart';

const saved = localStorage.getItem('cart');

class Cart {
  lines = $state<CartLine[]>(saved ? JSON.parse(saved) : []);`)],
  },
  {
    subject: 'feat(newsletter): signup form with inline validation (#121)', author: sam, at: daysAgo(6),
    excerpts: [x('src/components/NewsletterForm.svelte', 1, '', `<script lang="ts">
  let email = $state('');
  const valid = $derived(/^[^@\\s]+@[^@\\s]+\\.[^@\\s]+$/.test(email));
</script>

<form class="newsletter" method="post" action="/api/newsletter">
  <label for="newsletter-email">Get new arrivals first</label>
  <input id="newsletter-email" type="email" name="email" bind:value={email} required />
  <button class="button" disabled={!valid}>Sign up</button>
</form>
`, 'added')],
  },
  {
    subject: 'fix(cart): keep line order stable when quantities change (#119)', author: priya, at: daysAgo(8),
    excerpts: [x('src/lib/cart.ts', 20, `  if (quantity <= 0) return removeLine(lines, id);
  const line = lines.find((item) => item.id === id)!;
  return [...removeLine(lines, id), { ...line, quantity }];
}`, `  if (quantity <= 0) return removeLine(lines, id);
  return lines.map((line) => line.id === id ? { ...line, quantity: Math.min(quantity, MAX_QUANTITY) } : line);
}`)],
  },
  {
    subject: 'style: tighten product card spacing on small screens (#118)', author: leo, at: daysAgo(9),
    excerpts: [x('src/styles/global.css', 31, `.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
  gap: 32px;
}`, `.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: clamp(12px, 3vw, 32px);
}`)],
  },
  {
    subject: 'feat(home): featured collections row (#116)', author: maya, at: daysAgo(11),
    excerpts: [x('src/routes/Home.svelte', 9, `<main class="home">
  <h1>New in: stoneware for slow mornings</h1>`, `<main class="home">
  <h1>New in: stoneware for slow mornings</h1>
  <nav class="collections" aria-label="Collections">
    <a href="/collections/kitchen">Kitchen</a>
    <a href="/collections/table">Table</a>
    <a href="/collections/linen">Linen</a>
  </nav>`)],
  },
  {
    subject: 'test(cart): cover merge, remove and quantity caps (#115)', author: sam, at: daysAgo(12),
    excerpts: [x('tests/cart.test.ts', 1, '', `import { describe, expect, it } from 'vitest';
import { addLine, MAX_QUANTITY, removeLine, setQuantity } from '../src/lib/cart';

const mug = { id: 'mug-stone', name: 'Stoneware mug', unitPrice: 1650, quantity: 1 };

describe('cart', () => {
  it('merges a line that is already in the cart', () => {
    expect(addLine([mug], { ...mug, quantity: 2 })).toEqual([{ ...mug, quantity: 3 }]);
  });
});
`, 'added')],
  },
  {
    subject: 'feat(product): show low stock on product cards (#113)', author: priya, at: daysAgo(14),
    excerpts: [x('src/components/ProductCard.svelte', 9, `  <span class="price">{formatMoney(product.price)}</span>
</a>`, `  <span class="price">{formatMoney(product.price)}</span>
  {#if product.inStock < 5}<span class="low-stock">Only {product.inStock} left</span>{/if}
</a>`)],
  },
  {
    subject: 'chore: format sources with Prettier (#111)', author: leo, at: daysAgo(15),
    excerpts: [x('src/lib/api.ts', 12, `export async function listProducts():Promise<Product[]>{
  const response=await fetch("/api/products")
  if(!response.ok) throw new Error(\`Products failed: \${response.status}\`)
  return response.json()
}`, `export async function listProducts(): Promise<Product[]> {
  const response = await fetch('/api/products');
  if (!response.ok) throw new Error(\`Products failed: \${response.status}\`);
  return response.json();
}`)],
  },
  {
    subject: 'feat(cart): cart page with quantity stepper (#109)', author: maya, at: daysAgo(17),
    excerpts: [x('src/components/CartLine.svelte', 16, `  <span class="quantity">{line.quantity}</span>`, `  <div class="stepper">
    <button aria-label={\`Fewer \${line.name}\`} onclick={() => onQuantity(line.quantity - 1)}>−</button>
    <span aria-live="polite">{line.quantity}</span>
    <button aria-label={\`More \${line.name}\`} onclick={() => onQuantity(line.quantity + 1)}>+</button>
  </div>`)],
  },
  {
    subject: 'fix(money): format prices in cents, not dollars (#108)', author: sam, at: daysAgo(19),
    excerpts: [x('src/lib/money.ts', 7, `export function formatMoney(amount: number, currency = 'USD'): string {
  return new Intl.NumberFormat('en-US', { style: 'currency', currency }).format(amount);
}`, `export function formatMoney(cents: Cents, currency = 'USD'): string {
  return new Intl.NumberFormat('en-US', { style: 'currency', currency }).format(cents / 100);
}`)],
  },
  {
    subject: 'feat(routes): product detail page (#105)', author: priya, at: daysAgo(22),
    excerpts: [x('src/lib/router.svelte.ts', 6, `function parse(path: string): Route {
  if (path === '/checkout') return { name: 'checkout' };
  return { name: 'home' };
}`, `function parse(path: string): Route {
  const product = /^\\/products\\/([\\w-]+)$/.exec(path);
  if (product) return { name: 'product', slug: product[1] };
  if (path === '/checkout') return { name: 'checkout' };
  return { name: 'home' };
}`)],
  },
  {
    subject: 'feat: product grid on the home page (#103)', author: leo, at: daysAgo(25),
    excerpts: [x('src/routes/Home.svelte', 1, `<main class="home">
  <h1>Fern &amp; Clay</h1>
</main>`, `<script lang="ts">
  import ProductCard from '../components/ProductCard.svelte';
  import { listProducts } from '../lib/api';

  const products = listProducts();
</script>

<main class="home">
  <h1>New in: stoneware for slow mornings</h1>`)],
  },
  {
    subject: 'chore: turn on strict TypeScript (#102)', author: maya, at: daysAgo(27),
    excerpts: [x('tsconfig.json', 2, `  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",`, `  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "strict": true,
    "verbatimModuleSyntax": true,`)],
  },
  {
    subject: 'chore: scaffold the storefront with Svelte and Vite', author: maya, at: daysAgo(30),
    excerpts: [x('README.md', 1, '', `# storefront

The web shop for a small homeware brand.
`, 'added'), x('src/main.ts', 1, '', `import { mount } from 'svelte';
import App from './App.svelte';

mount(App, { target: document.getElementById('app')! });
`, 'added')],
  },
];

export function storefront(): DemoRepository {
  const repository = newRepository('storefront', 'storefront', 'C:\\Code\\storefront', 'https://github.com/example/storefront.git');
  const main = mainLine(repository, f.base, history);

  addCheckout(repository, {
    id: 'storefront-main', path: 'C:\\Code\\storefront', branch: 'main', tool: null, main: true,
    head: main, fork: main, base: null, lastChanged: hoursAgo(5),
  });

  // Claude Code: the checkout redesign, two commits and work in progress.
  const redesign = branchLine(repository, main, [
    {
      subject: 'feat(checkout): add order summary totals', at: hoursAgo(2.2),
      body: 'summarize() works in cents: subtotal, percent discount, free shipping from $75 and tax.\nAdds Vitest and a test script.',
      files: {
        'src/lib/checkout/summary.ts': f.summaryTs, 'src/lib/checkout/summary.test.ts': f.summaryTest,
        'package.json': f.packageWithTests, 'package-lock.json': f.lockWithTests,
      },
    },
    {
      subject: 'feat(checkout): show the order summary beside the cart', at: minutesAgo(48),
      body: 'A sticky panel on wide screens that stacks under the cart below 820px.',
      files: { 'src/components/CheckoutSummary.svelte': f.checkoutSummary, 'src/styles/checkout.css': f.checkoutCss },
    },
  ]);
  const claude = addCheckout(repository, {
    id: 'storefront-checkout-redesign', path: 'C:\\Code\\storefront\\.claude\\worktrees\\checkout-redesign',
    branch: 'claude/checkout-redesign', tool: 'claude', head: redesign, fork: main, base: 'main',
    working: {
      'src/components/CartLine.svelte': f.cartLineNow,
      'src/routes/Checkout.svelte': f.checkoutRoute,
      'src/lib/checkout/coupons.ts': f.coupons,
      'src/components/PromoCodeField.svelte': f.promoField,
      'src/lib/money.ts': f.moneyNow,
    },
    untracked: ['src/lib/checkout/coupons.ts', 'src/components/PromoCodeField.svelte'],
    lastChanged: minutesAgo(4),
    ai: {
      findings: [
        { path: 'src/lib/checkout/summary.ts', find: 'const discount =',
          text: 'The discount is never rounded to whole cents. SPRING15 on a $19.99 mug gives 299.85, so the total can be a cent off the rows the summary shows. Round it with Math.round before subtracting.' },
        { path: 'src/lib/checkout/summary.ts', find: 'const shipping =',
          text: 'An empty cart is charged shipping: with no lines the subtotal is 0, which is under FREE_SHIPPING_FROM, so the summary shows $4.95 shipping and a $4.95 total. Checkout.svelte now renders the summary for an empty cart too.' },
        { path: 'src/lib/checkout/coupons.ts', find: 'return percent > 0',
          text: 'Any 1–3 digit percent is accepted, so a typo like SAVE150 gives 150% off and a negative total. Cap it at 100, or look the code up instead of trusting the number in it.' },
      ],
      walk: [
        { path: 'src/lib/checkout/summary.ts', why: 'Start here: every total on the page comes from summarize(), in cents.' },
        { path: 'src/lib/checkout/summary.test.ts', why: 'What the totals are expected to be. No test applies a discount yet.' },
        { path: 'src/lib/checkout/coupons.ts', why: 'Turns a typed promo code into the percent that summarize() takes.' },
        { path: 'src/components/PromoCodeField.svelte', why: 'The form that parses a code and reports a bad one.' },
        { path: 'src/components/CartLine.svelte', why: 'Each line now shows its total, with the unit price beside it for more than one.' },
        { path: 'src/routes/Checkout.svelte', why: 'Wires the cart, the coupon and the summary panel together.' },
        { path: 'src/styles/checkout.css', why: 'The two-column layout and the sticky summary.' },
        { path: 'src/lib/money.ts', why: 'Only formatting: a cached formatter and a discount row helper.' },
      ],
      commit: `feat(checkout): apply promo codes in the order summary

Add a promo code field under the order summary. Codes such as SPRING15
are parsed into a percent discount and passed to summarize(), and the
checkout page now uses the summary panel for every cart.

Money formatting caches one Intl.NumberFormat per currency and gains
formatDiscount for the discount row.`,
      subjects: {
        'src/components/CartLine.svelte': 'feat(cart): show each line total at checkout',
        'src/routes/Checkout.svelte': 'feat(checkout): pass the applied promo code to the summary',
        'src/lib/checkout/coupons.ts': 'feat(checkout): parse promo codes into a percent discount',
        'src/components/PromoCodeField.svelte': 'feat(checkout): add a promo code field',
        'src/lib/money.ts': 'perf(money): reuse one number formatter per currency',
      },
      pullRequest: `Redesign checkout with a live order summary

## What changed
- \`summarize()\` computes subtotal, discount, shipping, tax and total in cents
- New \`CheckoutSummary\` panel beside the cart, sticky on wide screens and stacked on narrow ones
- Promo codes such as \`SPRING15\` apply a percent discount
- Money formatting reuses one \`Intl.NumberFormat\` per currency

## Testing
- \`npm test\` covers the totals, free shipping and tax rounding
- Checked the checkout page with an empty cart, one item and a promo code`,
    },
  });
  markReviewed(claude, 'package.json', 'current');
  markReviewed(claude, 'src/components/CheckoutSummary.svelte', 'current');
  markReviewed(claude, 'src/lib/money.ts', f.moneyReviewed);

  // Codex: a small fix, pushed, with its pull request open.
  const fix = branchLine(repository, main, [{
    subject: 'fix(cart): keep stepper quantities whole', at: hoursAgo(3.5),
    body: 'A cleared or fractional quantity from the stepper became NaN or 2.7 items.\nclampQuantity() rounds down and keeps it between 0 and 20.',
    files: { 'src/lib/cart.ts': f.cartFixed, 'tests/cart.test.ts': f.cartTestFixed },
  }]);
  const codex = addCheckout(repository, {
    id: 'storefront-fix-cart-totals', path: 'C:\\Users\\dev\\.codex\\worktrees\\7f3a\\storefront',
    branch: 'codex/fix-cart-totals', tool: 'codex', head: fix, fork: main, base: 'main', lastChanged: hoursAgo(3.4),
    gh: { gh: 'ready', pullRequest: {
      number: 128, title: 'Keep cart stepper quantities whole', state: 'OPEN', draft: false, checks: 'Checks running',
      body: 'Rounds fractional quantities down and treats a cleared field as one item.', url: 'https://github.com/example/storefront/pull/128',
    } },
    ai: {
      findings: [{ path: 'src/lib/cart.ts', find: 'if (!Number.isFinite(quantity)) return 1;',
        text: 'The stepper is covered now, but addLine() still stores a new line exactly as it arrives, so a fractional quantity from the product page never goes through clampQuantity().' }],
      walk: [
        { path: 'src/lib/cart.ts', why: 'The fix: clampQuantity() and the stepper path that uses it.' },
        { path: 'tests/cart.test.ts', why: 'Two new cases: fractions and a cleared field.' },
      ],
      commit: 'fix(cart): keep stepper quantities whole',
      pullRequest: 'Keep cart stepper quantities whole\n\nRounds fractional quantities down and treats a cleared field as one item.',
    },
  });
  markReviewed(codex, 'tests/cart.test.ts', 'current');

  // T3 Code: search filters, nothing committed yet, one saved note.
  addCheckout(repository, {
    id: 'storefront-search-filters', path: 'C:\\Users\\dev\\.t3\\worktrees\\storefront\\search-filters',
    branch: 't3/search-filters', tool: 't3', head: main, fork: main, base: 'main', upstream: null,
    working: {
      'src/lib/search.ts': f.search,
      'src/components/FilterBar.svelte': f.filterBar,
      'src/routes/Home.svelte': f.homeWithFilters,
    },
    untracked: ['src/lib/search.ts', 'src/components/FilterBar.svelte'],
    lastChanged: minutesAgo(26),
    ai: {
      findings: [{ path: 'src/lib/search.ts', find: '(!query || product.name',
        text: 'Search only matches product names, so “linen” misses the linen napkins whose name is “Table napkins”. Match tags as well.' }],
      walk: [
        { path: 'src/lib/search.ts', why: 'Start here: the filtering and sorting rules.' },
        { path: 'src/components/FilterBar.svelte', why: 'The controls, bound to one Filters object.' },
        { path: 'src/routes/Home.svelte', why: 'Loads the products once and shows the filtered list.' },
      ],
      commit: `feat(home): search, tag filters and price sorting

Filter the home page grid by name, tags and stock, and sort it by
price. Shows a message when nothing matches.`,
      pullRequest: 'Search and filter the home page\n\nAdds a filter bar with search, tag chips, an in-stock toggle and price sorting.',
    },
  });

  // Finished work: merged branches whose worktrees are still on disk.
  addCheckout(repository, {
    id: 'storefront-product-gallery', path: 'C:\\Code\\storefront\\.claude\\worktrees\\product-gallery',
    branch: 'claude/product-gallery', tool: 'claude', head: main, fork: main, base: 'main', lastChanged: daysAgo(2),
  });
  addCheckout(repository, {
    id: 'storefront-image-alt', path: 'C:\\Users\\dev\\.codex\\worktrees\\b20c\\storefront',
    branch: 'codex/fix-image-alt', tool: 'codex', head: main, fork: main, base: 'main', lastChanged: daysAgo(2.2),
  });
  addCheckout(repository, {
    id: 'storefront-promo-banner', path: 'D:\\worktrees\\storefront\\promo-banner', branch: 'feature/promo-banner',
    tool: null, head: main, fork: main, base: 'main', lastChanged: daysAgo(9),
  });

  // Branches no folder has: one merged, one spike that exists only here and is in the way of the redesign's edits, and a teammate's on the remote.
  const spike = branchLine(repository, main, [{
    subject: 'spike: pay with a wallet button', author: maya, at: daysAgo(4),
    files: { 'src/lib/wallet.ts': 'export const walletReady = () => \'PaymentRequest\' in window;\n', 'src/lib/money.ts': f.moneyReviewed },
  }]);
  const cards = branchLine(repository, main, [{
    subject: 'feat(cart): redeem gift cards', author: sam, at: daysAgo(1),
    files: { 'src/lib/gift-cards.ts': 'export const isGiftCard = (code: string) => /^GC-\\d{8}$/.test(code);\n' },
  }]);
  repository.branches.push(demoBranch('fix/image-sizes', main, main), demoBranch('spike/wallet-button', spike, main, null));
  repository.remotes.push(demoBranch('sam/gift-cards', cards, main));
  return repository;
}

/** The note already waiting on the T3 Code checkout. */
export const storefrontNotes = [{
  checkoutId: 'storefront-search-filters', path: 'src/lib/search.ts', find: 'const query = filters.query',
  text: 'Debounce the search box? Typing fast filters the whole grid on every key.',
}];
