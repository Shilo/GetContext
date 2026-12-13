// The storefront repository as main has it, plus the versions the agents wrote.
// Invented sample code: a small Svelte 5 + Vite shop.

export const base: Record<string, string> = {
  '.gitignore': `node_modules
dist
.env
.DS_Store
`,

  'README.md': `# storefront

The web shop for a small homeware brand: product pages, a cart and checkout.
Built with Svelte 5 and Vite.

## Develop

\`\`\`sh
npm install
npm run dev
\`\`\`

The dev server runs on http://localhost:5173 and proxies \`/api\` to the
orders service (see \`vite.config.ts\`).

## Layout

- \`src/routes\`: one component per page
- \`src/components\`: shared UI
- \`src/lib\`: cart state, money helpers and API calls
- \`tests\`: unit tests with Vitest

## Conventions

- Prices are integers in cents (\`Cents\`). Format them only at the edge with
  \`formatMoney\`.
- Keep components small; put rules in \`src/lib\` with a test beside them.
`,

  'package.json': `{
  "name": "storefront",
  "private": true,
  "version": "1.8.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "preview": "vite preview",
    "check": "svelte-check --tsconfig ./tsconfig.json"
  },
  "dependencies": {
    "svelte": "^5.20.0"
  },
  "devDependencies": {
    "@sveltejs/vite-plugin-svelte": "^5.0.3",
    "svelte-check": "^4.1.4",
    "typescript": "^5.7.3",
    "vite": "^6.1.0"
  }
}
`,

  'package-lock.json': `{
  "name": "storefront",
  "version": "1.8.0",
  "lockfileVersion": 3,
  "requires": true,
  "packages": {
    "": {
      "name": "storefront",
      "version": "1.8.0",
      "dependencies": {
        "svelte": "^5.20.0"
      },
      "devDependencies": {
        "@sveltejs/vite-plugin-svelte": "^5.0.3",
        "svelte-check": "^4.1.4",
        "typescript": "^5.7.3",
        "vite": "^6.1.0"
      }
    },
    "node_modules/svelte": {
      "version": "5.20.0",
      "license": "MIT"
    },
    "node_modules/vite": {
      "version": "6.1.0",
      "dev": true,
      "license": "MIT"
    }
  }
}
`,

  'index.html': `<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Fern &amp; Clay</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
`,

  'vite.config.ts': `import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte()],
  server: {
    proxy: { '/api': 'http://localhost:8787' },
  },
});
`,

  'tsconfig.json': `{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "Bundler",
    "strict": true,
    "verbatimModuleSyntax": true,
    "types": ["vite/client"]
  },
  "include": ["src/**/*.ts", "src/**/*.svelte", "tests/**/*.ts"]
}
`,

  'src/main.ts': `import { mount } from 'svelte';
import App from './App.svelte';
import './styles/global.css';
import './styles/checkout.css';

mount(App, { target: document.getElementById('app')! });
`,

  'src/App.svelte': `<script lang="ts">
  import Home from './routes/Home.svelte';
  import Product from './routes/Product.svelte';
  import Checkout from './routes/Checkout.svelte';
  import { route } from './lib/router.svelte';
</script>

<header class="site-header">
  <a class="brand" href="/">Fern &amp; Clay</a>
  <a class="cart-link" href="/checkout">Cart</a>
</header>

{#if route.name === 'product'}
  <Product slug={route.slug} />
{:else if route.name === 'checkout'}
  <Checkout />
{:else}
  <Home />
{/if}
`,

  'src/lib/router.svelte.ts': `export type Route =
  | { name: 'home' }
  | { name: 'product'; slug: string }
  | { name: 'checkout' };

function parse(path: string): Route {
  const product = /^\\/products\\/([\\w-]+)$/.exec(path);
  if (product) return { name: 'product', slug: product[1] };
  if (path === '/checkout') return { name: 'checkout' };
  return { name: 'home' };
}

export const route = $state<Route>(parse(location.pathname));

addEventListener('popstate', () => Object.assign(route, parse(location.pathname)));
`,

  'src/lib/money.ts': `export type Cents = number;

export function toCents(amount: number): Cents {
  return Math.round(amount * 100);
}

export function formatMoney(cents: Cents, currency = 'USD'): string {
  return new Intl.NumberFormat('en-US', { style: 'currency', currency }).format(cents / 100);
}
`,

  'src/lib/cart.ts': `import type { Cents } from './money';

export interface CartLine {
  id: string;
  name: string;
  unitPrice: Cents;
  quantity: number;
  image?: string;
}

export const MAX_QUANTITY = 20;

export function addLine(lines: CartLine[], line: CartLine): CartLine[] {
  const existing = lines.find((item) => item.id === line.id);
  if (!existing) return [...lines, line];
  return setQuantity(lines, line.id, existing.quantity + line.quantity);
}

export function setQuantity(lines: CartLine[], id: string, quantity: number): CartLine[] {
  if (quantity <= 0) return removeLine(lines, id);
  return lines.map((line) => line.id === id ? { ...line, quantity: Math.min(quantity, MAX_QUANTITY) } : line);
}

export function removeLine(lines: CartLine[], id: string): CartLine[] {
  return lines.filter((line) => line.id !== id);
}

export function lineTotal(line: CartLine): Cents {
  return line.unitPrice * line.quantity;
}
`,

  'src/lib/cart-store.svelte.ts': `import { addLine, removeLine, setQuantity, type CartLine } from './cart';

const saved = localStorage.getItem('cart');

class Cart {
  lines = $state<CartLine[]>(saved ? JSON.parse(saved) : []);

  add(line: CartLine) {
    this.lines = addLine(this.lines, line);
    this.save();
  }

  setQuantity(id: string, quantity: number) {
    this.lines = setQuantity(this.lines, id, quantity);
    this.save();
  }

  remove(id: string) {
    this.lines = removeLine(this.lines, id);
    this.save();
  }

  private save() {
    localStorage.setItem('cart', JSON.stringify(this.lines));
  }
}

export const cart = new Cart();
`,

  'src/lib/api.ts': `import type { Cents } from './money';

export interface Product {
  slug: string;
  name: string;
  price: Cents;
  images: string[];
  tags: string[];
  inStock: number;
}

export async function listProducts(): Promise<Product[]> {
  const response = await fetch('/api/products');
  if (!response.ok) throw new Error(\`Products failed: \${response.status}\`);
  return response.json();
}

export async function getProduct(slug: string): Promise<Product> {
  const response = await fetch(\`/api/products/\${encodeURIComponent(slug)}\`);
  if (!response.ok) throw new Error(\`Product \${slug} failed: \${response.status}\`);
  return response.json();
}
`,

  'src/components/CartLine.svelte': `<script lang="ts">
  import type { CartLine } from '../lib/cart';
  import { formatMoney } from '../lib/money';

  let { line, onQuantity, onRemove }: {
    line: CartLine;
    onQuantity: (quantity: number) => void;
    onRemove: () => void;
  } = $props();
</script>

<li class="cart-line">
  {#if line.image}<img src={line.image} alt="" width="64" height="64" />{/if}
  <div class="info">
    <span class="name">{line.name}</span>
    <span class="price">{formatMoney(line.unitPrice)}</span>
  </div>
  <div class="stepper">
    <button aria-label={\`Fewer \${line.name}\`} onclick={() => onQuantity(line.quantity - 1)}>−</button>
    <span aria-live="polite">{line.quantity}</span>
    <button aria-label={\`More \${line.name}\`} onclick={() => onQuantity(line.quantity + 1)}>+</button>
  </div>
  <button class="link" onclick={onRemove}>Remove</button>
</li>
`,

  'src/components/ProductCard.svelte': `<script lang="ts">
  import type { Product } from '../lib/api';
  import { formatMoney } from '../lib/money';

  let { product }: { product: Product } = $props();
</script>

<a class="product-card" href={\`/products/\${product.slug}\`}>
  <img src={product.images[0]} alt={product.name} loading="lazy" />
  <span class="name">{product.name}</span>
  <span class="price">{formatMoney(product.price)}</span>
  {#if product.inStock < 5}<span class="low-stock">Only {product.inStock} left</span>{/if}
</a>
`,

  'src/routes/Home.svelte': `<script lang="ts">
  import ProductCard from '../components/ProductCard.svelte';
  import { listProducts } from '../lib/api';

  const products = listProducts();
</script>

<main class="home">
  <h1>New in: stoneware for slow mornings</h1>
  {#await products}
    <p class="muted">Loading products…</p>
  {:then list}
    <div class="grid">
      {#each list as product (product.slug)}
        <ProductCard {product} />
      {/each}
    </div>
  {:catch}
    <p class="error">We couldn’t load the shop. Refresh to try again.</p>
  {/await}
</main>
`,

  'src/routes/Product.svelte': `<script lang="ts">
  import { getProduct } from '../lib/api';
  import { cart } from '../lib/cart-store.svelte';
  import { formatMoney } from '../lib/money';

  let { slug }: { slug: string } = $props();
  const product = $derived(getProduct(slug));
</script>

{#await product then item}
  <main class="product">
    <img src={item.images[0]} alt={item.name} />
    <h1>{item.name}</h1>
    <p class="price">{formatMoney(item.price)}</p>
    <button class="button primary" disabled={!item.inStock}
      onclick={() => cart.add({ id: item.slug, name: item.name, unitPrice: item.price, quantity: 1, image: item.images[0] })}>
      {item.inStock ? 'Add to cart' : 'Sold out'}
    </button>
  </main>
{/await}
`,

  'src/routes/Checkout.svelte': `<script lang="ts">
  import CartLineRow from '../components/CartLine.svelte';
  import { cart } from '../lib/cart-store.svelte';
  import { formatMoney } from '../lib/money';

  const subtotal = $derived(cart.lines.reduce((sum, line) => sum + line.unitPrice * line.quantity, 0));
</script>

<main class="checkout">
  <h1>Your cart</h1>
  {#if cart.lines.length}
    <ul class="lines">
      {#each cart.lines as line (line.id)}
        <CartLineRow {line} onQuantity={(quantity) => cart.setQuantity(line.id, quantity)} onRemove={() => cart.remove(line.id)} />
      {/each}
    </ul>
    <p class="subtotal">Subtotal <strong>{formatMoney(subtotal)}</strong></p>
    <a class="button primary" href="/checkout/shipping">Continue to shipping</a>
  {:else}
    <p class="empty">Your cart is empty. <a href="/">Keep shopping</a></p>
  {/if}
</main>
`,

  'src/styles/global.css': `:root {
  --ink: #1f2421;
  --muted: #66706a;
  --line: #dfe3dd;
  --surface: #ffffff;
  --page: #f6f5f1;
  --accent: #2f6b4f;
  font-family: system-ui, sans-serif;
  color: var(--ink);
  background: var(--page);
}

.button {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 10px 18px;
  border-radius: 999px;
  border: 1px solid var(--line);
}

.button.primary {
  background: var(--accent);
  border-color: var(--accent);
  color: white;
}
`,

  'src/styles/checkout.css': `.checkout {
  max-width: 960px;
  margin: 0 auto;
  padding: 32px 24px 64px;
}

.checkout h1 {
  font-size: 28px;
  margin-bottom: 24px;
}

.lines {
  display: grid;
  gap: 12px;
  padding: 0;
  list-style: none;
}

.subtotal {
  display: flex;
  justify-content: space-between;
  margin: 24px 0;
  font-size: 18px;
}

.empty {
  color: var(--muted);
}
`,

  'tests/cart.test.ts': `import { describe, expect, it } from 'vitest';
import { addLine, MAX_QUANTITY, removeLine, setQuantity } from '../src/lib/cart';

const mug = { id: 'mug-stone', name: 'Stoneware mug', unitPrice: 1650, quantity: 1 };

describe('cart', () => {
  it('merges a line that is already in the cart', () => {
    expect(addLine([mug], { ...mug, quantity: 2 })).toEqual([{ ...mug, quantity: 3 }]);
  });

  it('removes a line when its quantity reaches zero', () => {
    expect(setQuantity([mug], mug.id, 0)).toEqual([]);
  });

  it('caps quantities', () => {
    expect(setQuantity([mug], mug.id, 99)[0].quantity).toBe(MAX_QUANTITY);
  });

  it('removes by id', () => {
    expect(removeLine([mug], mug.id)).toEqual([]);
  });
});
`,
};

// claude/checkout-redesign, first commit: the totals and their test.
export const packageWithTests = base['package.json']
  .replace('"check": "svelte-check --tsconfig ./tsconfig.json"', '"check": "svelte-check --tsconfig ./tsconfig.json",\n    "test": "vitest run"')
  .replace('"vite": "^6.1.0"', '"vite": "^6.1.0",\n    "vitest": "^3.0.5"');

export const lockWithTests = base['package-lock.json']
  .replace('"vite": "^6.1.0"\n      }', '"vite": "^6.1.0",\n        "vitest": "^3.0.5"\n      }')
  .replace(`    "node_modules/vite": {`, `    "node_modules/@vitest/expect": {
      "version": "3.0.5",
      "dev": true,
      "license": "MIT"
    },
    "node_modules/@vitest/runner": {
      "version": "3.0.5",
      "dev": true,
      "license": "MIT"
    },
    "node_modules/tinypool": {
      "version": "1.0.2",
      "dev": true,
      "license": "MIT"
    },
    "node_modules/vite": {`)
  .replace(/("node_modules\/vite": \{\n {6}"version": "6\.1\.0",\n {6}"dev": true,\n {6}"license": "MIT"\n {4}\})/, `$1,
    "node_modules/vitest": {
      "version": "3.0.5",
      "dev": true,
      "license": "MIT",
      "bin": {
        "vitest": "vitest.mjs"
      }
    }`);

export const summaryTs = `import type { CartLine } from '../cart';
import type { Cents } from '../money';

/** Orders from this subtotal, after discounts, ship free. */
export const FREE_SHIPPING_FROM: Cents = 7500;

export interface SummaryOptions {
  /** Percent off the subtotal, from a promo code. */
  discountPercent?: number;
  shippingRate: Cents;
  taxRate: number;
}

export interface Summary {
  items: number;
  subtotal: Cents;
  discount: Cents;
  shipping: Cents;
  tax: Cents;
  total: Cents;
}

export function summarize(lines: CartLine[], options: SummaryOptions): Summary {
  const items = lines.reduce((count, line) => count + line.quantity, 0);
  const subtotal = lines.reduce((sum, line) => sum + line.unitPrice * line.quantity, 0);
  const discount = options.discountPercent ? (subtotal * options.discountPercent) / 100 : 0;
  const discounted = subtotal - discount;
  const shipping = discounted >= FREE_SHIPPING_FROM ? 0 : options.shippingRate;
  const tax = Math.round(discounted * options.taxRate);
  return { items, subtotal, discount, shipping, tax, total: discounted + shipping + tax };
}
`;

export const summaryTest = `import { describe, expect, it } from 'vitest';
import { FREE_SHIPPING_FROM, summarize } from './summary';

const tee = { id: 'tee-black-m', name: 'Everyday tee', unitPrice: 2400, quantity: 2 };
const mug = { id: 'mug-stone', name: 'Stoneware mug', unitPrice: 1650, quantity: 1 };
const options = { shippingRate: 495, taxRate: 0.08 };

describe('summarize', () => {
  it('adds line totals, shipping and tax', () => {
    expect(summarize([tee, mug], options)).toEqual({
      items: 3, subtotal: 6450, discount: 0, shipping: 495, tax: 516, total: 7461,
    });
  });

  it('ships free from the threshold', () => {
    const summary = summarize([{ ...tee, quantity: 4 }], options);
    expect(summary.subtotal).toBeGreaterThanOrEqual(FREE_SHIPPING_FROM);
    expect(summary.shipping).toBe(0);
  });

  it('rounds tax to whole cents', () => {
    expect(summarize([mug], { ...options, taxRate: 0.0725 }).tax).toBe(120);
  });
});
`;

// Second commit: the panel and its styles.
export const checkoutSummary = `<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Summary } from '../lib/checkout/summary';
  import { formatMoney } from '../lib/money';

  let { summary, currency = 'USD', children }: {
    summary: Summary;
    currency?: string;
    children?: Snippet;
  } = $props();

  const rows = $derived([
    { label: \`Subtotal (\${summary.items} \${summary.items === 1 ? 'item' : 'items'})\`, value: summary.subtotal },
    ...(summary.discount ? [{ label: 'Discount', value: -summary.discount }] : []),
    { label: 'Shipping', value: summary.shipping },
    { label: 'Estimated tax', value: summary.tax },
  ]);
</script>

<aside class="summary" aria-labelledby="summary-heading">
  <h2 id="summary-heading">Order summary</h2>
  <dl>
    {#each rows as row (row.label)}
      <div class="row">
        <dt>{row.label}</dt>
        <dd>{row.label === 'Shipping' && row.value === 0 ? 'Free' : formatMoney(row.value, currency)}</dd>
      </div>
    {/each}
  </dl>
  <div class="row total">
    <span>Total</span>
    <strong>{formatMoney(summary.total, currency)}</strong>
  </div>
  {@render children?.()}
</aside>
`;

/** The working edit: a line shows its total, and the unit price only when it differs. */
// The removal comes first and the additions follow it, so line numbers read in order in the diff.
export const cartLineNow = base['src/components/CartLine.svelte']
  .replace(`    <span class="price">{formatMoney(line.unitPrice)}</span>`, `    <span class="price">{formatMoney(line.unitPrice * line.quantity)}</span>
    {#if line.quantity > 1}
      <small class="each">{formatMoney(line.unitPrice)} each</small>
    {/if}`);

export const checkoutCss = `.checkout {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 340px;
  gap: 0 32px;
  align-items: start;
  max-width: 1120px;
  margin: 0 auto;
  padding: 32px 24px 64px;
}

.checkout h1 {
  grid-column: 1 / -1;
  font-size: 28px;
  margin-bottom: 24px;
}

.lines {
  display: grid;
  gap: 12px;
  padding: 0;
  list-style: none;
}

.summary {
  position: sticky;
  top: 24px;
  padding: 20px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--surface);
}

.summary .row {
  display: flex;
  justify-content: space-between;
  padding: 6px 0;
}

.summary .total {
  margin-top: 8px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
  font-size: 18px;
}

.empty {
  color: var(--muted);
}

@media (max-width: 820px) {
  .checkout {
    grid-template-columns: 1fr;
  }

  .summary {
    position: static;
  }
}
`;

// What Claude is writing now, not committed yet.
export const checkoutRoute = `<script lang="ts">
  import CartLineRow from '../components/CartLine.svelte';
  import CheckoutSummary from '../components/CheckoutSummary.svelte';
  import PromoCodeField from '../components/PromoCodeField.svelte';
  import { cart } from '../lib/cart-store.svelte';
  import type { Coupon } from '../lib/checkout/coupons';
  import { summarize } from '../lib/checkout/summary';

  const SHIPPING_RATE = 495;
  const TAX_RATE = 0.08;

  let coupon = $state<Coupon | null>(null);
  const summary = $derived(summarize(cart.lines, {
    discountPercent: coupon?.percent,
    shippingRate: SHIPPING_RATE,
    taxRate: TAX_RATE,
  }));
</script>

<main class="checkout">
  <h1>Checkout</h1>
  {#if cart.lines.length}
    <ul class="lines">
      {#each cart.lines as line (line.id)}
        <CartLineRow {line} onQuantity={(quantity) => cart.setQuantity(line.id, quantity)} onRemove={() => cart.remove(line.id)} />
      {/each}
    </ul>
  {:else}
    <p class="empty">Your cart is empty. <a href="/">Keep shopping</a></p>
  {/if}
  <CheckoutSummary {summary}>
    <PromoCodeField applied={coupon} onApply={(next) => { coupon = next; }} />
    <a class="button primary" href="/checkout/shipping">Continue to shipping</a>
  </CheckoutSummary>
</main>
`;

export const coupons = `/** Promo codes are a word and a percent, like SPRING15 or WELCOME10. */
const CODE = /^([A-Z]{3,12})(\\d{1,3})$/;

export interface Coupon {
  code: string;
  percent: number;
}

export function parseCoupon(input: string): Coupon | null {
  const code = input.trim().toUpperCase();
  const match = CODE.exec(code);
  if (!match) return null;
  const percent = Number(match[2]);
  return percent > 0 ? { code, percent } : null;
}

export function describeCoupon(coupon: Coupon): string {
  return \`\${coupon.code} · \${coupon.percent}% off\`;
}
`;

export const promoField = `<script lang="ts">
  import { describeCoupon, parseCoupon, type Coupon } from '../lib/checkout/coupons';

  let { applied, onApply }: {
    applied: Coupon | null;
    onApply: (coupon: Coupon | null) => void;
  } = $props();

  let code = $state('');
  let error = $state('');

  function apply(event: SubmitEvent) {
    event.preventDefault();
    const coupon = parseCoupon(code);
    error = coupon ? '' : 'That code doesn’t look right. Check it and try again.';
    if (!coupon) return;
    onApply(coupon);
    code = '';
  }
</script>

{#if applied}
  <p class="applied">
    {describeCoupon(applied)}
    <button type="button" class="link" onclick={() => onApply(null)}>Remove</button>
  </p>
{:else}
  <form class="promo" onsubmit={apply}>
    <label for="promo-code">Promo code</label>
    <input id="promo-code" bind:value={code} autocomplete="off" spellcheck="false" />
    <button type="submit" class="button" disabled={!code.trim()}>Apply</button>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </form>
{/if}
`;

/** The money helpers as the reader last reviewed them: the formatter cache, before formatDiscount. */
export const moneyReviewed = `export type Cents = number;

const formatters = new Map<string, Intl.NumberFormat>();

export function toCents(amount: number): Cents {
  return Math.round(amount * 100);
}

/** One formatter per currency: building one is slow on long carts. */
function formatter(currency: string): Intl.NumberFormat {
  let format = formatters.get(currency);
  if (!format) {
    format = new Intl.NumberFormat('en-US', { style: 'currency', currency });
    formatters.set(currency, format);
  }
  return format;
}

export function formatMoney(cents: Cents, currency = 'USD'): string {
  return formatter(currency).format(cents / 100);
}
`;

export const moneyNow = `${moneyReviewed}
/** A discount row: "−$4.50", or "$0.00" when nothing is taken off. */
export function formatDiscount(cents: Cents, currency = 'USD'): string {
  return cents > 0 ? \`−\${formatMoney(cents, currency)}\` : formatMoney(0, currency);
}
`;

// codex/fix-cart-totals: whole quantities from the stepper.
export const cartFixed = base['src/lib/cart.ts'].replace(
  `export function setQuantity(lines: CartLine[], id: string, quantity: number): CartLine[] {
  if (quantity <= 0) return removeLine(lines, id);
  return lines.map((line) => line.id === id ? { ...line, quantity: Math.min(quantity, MAX_QUANTITY) } : line);
}`,
  `/** Quantities typed into the stepper arrive as text; keep them whole and in range. */
export function clampQuantity(quantity: number): number {
  if (!Number.isFinite(quantity)) return 1;
  return Math.min(Math.max(Math.floor(quantity), 0), MAX_QUANTITY);
}

export function setQuantity(lines: CartLine[], id: string, quantity: number): CartLine[] {
  const whole = clampQuantity(quantity);
  if (whole === 0) return removeLine(lines, id);
  return lines.map((line) => line.id === id ? { ...line, quantity: whole } : line);
}`,
);

export const cartTestFixed = base['tests/cart.test.ts']
  .replace(`import { addLine, MAX_QUANTITY, removeLine, setQuantity } from '../src/lib/cart';`,
    `import { addLine, clampQuantity, MAX_QUANTITY, removeLine, setQuantity } from '../src/lib/cart';`)
  .replace(`  it('removes by id', () => {`, `  it('rounds fractional quantities down', () => {
    expect(setQuantity([mug], mug.id, 2.7)[0].quantity).toBe(2);
  });

  it('treats a cleared field as one item', () => {
    expect(clampQuantity(Number.NaN)).toBe(1);
  });

  it('removes by id', () => {`);

// t3/search-filters: filters on the home page, all uncommitted.
export const search = `import type { Product } from './api';

export interface Filters {
  query: string;
  tags: string[];
  inStockOnly: boolean;
  sort: 'featured' | 'price-asc' | 'price-desc';
}

export const NO_FILTERS: Filters = { query: '', tags: [], inStockOnly: false, sort: 'featured' };

export function filterProducts(products: Product[], filters: Filters): Product[] {
  const query = filters.query.trim().toLowerCase();
  const matches = products.filter((product) =>
    (!query || product.name.toLowerCase().includes(query))
    && filters.tags.every((tag) => product.tags.includes(tag))
    && (!filters.inStockOnly || product.inStock > 0));
  if (filters.sort === 'featured') return matches;
  const direction = filters.sort === 'price-asc' ? 1 : -1;
  return [...matches].sort((a, b) => (a.price - b.price) * direction);
}

export function allTags(products: Product[]): string[] {
  return [...new Set(products.flatMap((product) => product.tags))].sort();
}
`;

export const filterBar = `<script lang="ts">
  import type { Filters } from '../lib/search';

  let { filters = $bindable(), tags }: { filters: Filters; tags: string[] } = $props();

  function toggle(tag: string) {
    filters.tags = filters.tags.includes(tag)
      ? filters.tags.filter((item) => item !== tag)
      : [...filters.tags, tag];
  }
</script>

<div class="filter-bar" role="search">
  <input type="search" placeholder="Search mugs, bowls, linen…" aria-label="Search products" bind:value={filters.query} />
  <div class="tags" aria-label="Filter by tag">
    {#each tags as tag (tag)}
      <button class="chip" aria-pressed={filters.tags.includes(tag)} onclick={() => toggle(tag)}>{tag}</button>
    {/each}
  </div>
  <label><input type="checkbox" bind:checked={filters.inStockOnly} /> In stock</label>
  <select aria-label="Sort" bind:value={filters.sort}>
    <option value="featured">Featured</option>
    <option value="price-asc">Price, low to high</option>
    <option value="price-desc">Price, high to low</option>
  </select>
</div>
`;

export const homeWithFilters = `<script lang="ts">
  import FilterBar from '../components/FilterBar.svelte';
  import ProductCard from '../components/ProductCard.svelte';
  import { listProducts, type Product } from '../lib/api';
  import { allTags, filterProducts, NO_FILTERS } from '../lib/search';

  let products = $state<Product[]>([]);
  let failed = $state(false);
  let filters = $state({ ...NO_FILTERS });
  const shown = $derived(filterProducts(products, filters));

  listProducts().then((list) => { products = list; }, () => { failed = true; });
</script>

<main class="home">
  <h1>New in: stoneware for slow mornings</h1>
  <FilterBar bind:filters tags={allTags(products)} />
  {#if failed}
    <p class="error">We couldn’t load the shop. Refresh to try again.</p>
  {:else if shown.length}
    <div class="grid">
      {#each shown as product (product.slug)}
        <ProductCard {product} />
      {/each}
    </div>
  {:else if products.length}
    <p class="muted">Nothing matches these filters.</p>
  {:else}
    <p class="muted">Loading products…</p>
  {/if}
</main>
`;
