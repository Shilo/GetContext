// One fixture for every concept, shaped like the measured machine (docs/research/10-redesign-research.md §6):
// many repositories, few with fresh work, one repository holding most of the agent checkouts,
// look-alike branch names, two detached checkouts at the same commit, and a duplicate repository name.
// Times are minutes before "now". Nothing here touches Git.
window.FIXTURE = (() => {
  const tools = { t3: 'T3 Code', claude: 'Claude', codex: 'Codex' };
  const H = 60, D = 1440;

  const repos = [];
  const checkouts = [];
  const repo = (id, name, path) => { repos.push({ id, name, path }); return id; };
  const checkout = (c) => {
    checkouts.push({
      kind: 'linked', tool: null, base: 'main', ahead: 0, behind: 0, changing: false,
      commits: [], files: [], otherBranches: [], ...c,
    });
  };
  // Review state per file: 'new' (never read), 'changed' (read, then edited again), 'seen'.
  // where: 'uncommitted' or the short ID of the commit that last touched it.
  const f = (path, status, add, del, where, review, diff) => ({ path, status, add, del, where, review, diff });

  // ── storefront: the busy repository ─────────────────────────────────────────────
  repo('storefront', 'storefront', 'D:\\Projects\\storefront');
  checkout({
    id: 'sf-main', repo: 'storefront', kind: 'main', branch: 'main', head: '41c07be', path: 'D:\\Projects\\storefront',
    last: 2 * D, behind: 2, otherBranches: ['release/2.4', 'hotfix/tax-rounding'],
  });
  checkout({
    id: 'sf-redesign', repo: 'storefront', branch: 't3/checkout-flow-redesign', head: 'd81f0a3', tool: 't3',
    path: 'C:\\Users\\dev\\.t3\\worktrees\\storefront\\t3-5b1c9e02', last: 2, changing: true, ahead: 4,
    aiMessage: 'Add payment step to checkout',
    pullRequest: { title: 'Redesign the checkout flow', body: 'Splits checkout into address, payment and summary steps, validates postcodes, and moves order totals into OrderSummary.' },
    findings: [
      { file: 'src/lib/checkout/CheckoutForm.svelte', line: 38, text: 'This effect validates the postcode on every keystroke, so the error shows while the user is still typing. Validate on blur or on Continue.' },
      { file: 'src/lib/cart/totals.ts', line: 14, text: 'Shipping is no longer part of the total. If that is intended, the cart page still shows a shipping row.' },
    ],
    commits: [
      { id: 'd81f0a3', subject: 'Move totals into OrderSummary', ago: 25, seen: false, files: ['src/lib/checkout/OrderSummary.svelte', 'src/lib/cart/totals.ts'] },
      { id: '7e2b914', subject: 'Validate postcode before continuing', ago: 50, seen: false, files: ['src/lib/checkout/CheckoutForm.svelte', 'src/lib/checkout/postcode.ts'] },
      { id: 'a90c3d7', subject: 'Add address step to checkout', ago: D - 150, seen: true, files: ['src/lib/checkout/AddressStep.svelte', 'src/lib/checkout/steps.ts', 'src/routes/checkout/+page.svelte'] },
      { id: '3f5a6c1', subject: 'Extract CheckoutForm from cart page', ago: D - 100, seen: true, files: ['src/lib/checkout/CheckoutForm.svelte', 'src/routes/checkout/+page.svelte'] },
    ],
    files: [
      f('src/lib/checkout/PaymentStep.svelte', 'A', 38, 0, 'uncommitted', 'new', 'payment'),
      f('src/lib/checkout/CheckoutForm.svelte', 'A', 61, 0, '7e2b914', 'changed', 'form'),
      f('src/lib/checkout/postcode.ts', 'A', 17, 0, '7e2b914', 'new', 'postcode'),
      f('src/lib/checkout/OrderSummary.svelte', 'A', 44, 0, 'd81f0a3', 'new', 'summary'),
      f('src/lib/cart/totals.ts', 'M', 9, 14, 'd81f0a3', 'new', 'totals'),
      f('src/lib/checkout/AddressStep.svelte', 'A', 52, 0, 'a90c3d7', 'seen'),
      f('src/lib/checkout/steps.ts', 'A', 21, 0, 'a90c3d7', 'seen'),
      f('src/routes/checkout/+page.svelte', 'M', 12, 47, 'a90c3d7', 'seen'),
    ],
  });
  checkout({
    id: 'sf-errors', repo: 'storefront', branch: 'claude/checkout-error-states-a3f2', head: '41c07be', tool: 'claude',
    path: 'D:\\Projects\\storefront\\.claude\\worktrees\\checkout-error-states-a3f2', last: 40,
    files: [
      f('src/lib/checkout/errors.ts', 'A', 33, 0, 'uncommitted', 'new'),
      f('src/lib/checkout/CheckoutForm.svelte', 'M', 18, 4, 'uncommitted', 'new'),
      f('src/lib/ui/Alert.svelte', 'M', 6, 2, 'uncommitted', 'new'),
      f('tests/checkout-errors.spec.ts', 'A', 58, 0, 'uncommitted', 'new'),
    ],
  });
  checkout({
    id: 'sf-tests', repo: 'storefront', branch: 't3/checkout-flow-tests', head: 'c44e19b', tool: 't3',
    path: 'C:\\Users\\dev\\.t3\\worktrees\\storefront\\t3-8a70f3d1', last: 2 * H, ahead: 3,
    commits: [
      { id: 'c44e19b', subject: 'Cover the address step', ago: 2 * H, seen: false, files: ['tests/checkout/address.spec.ts'] },
      { id: '19ab6e0', subject: 'Cover empty-cart redirect', ago: 2 * H + 20, seen: false, files: ['tests/checkout/redirect.spec.ts'] },
      { id: '0d3c7f2', subject: 'Add checkout test fixtures', ago: 2 * H + 45, seen: false, files: ['tests/checkout/fixtures.ts'] },
    ],
    files: [
      f('tests/checkout/address.spec.ts', 'A', 74, 0, 'c44e19b', 'new'),
      f('tests/checkout/redirect.spec.ts', 'A', 31, 0, '19ab6e0', 'new'),
      f('tests/checkout/fixtures.ts', 'A', 46, 0, '0d3c7f2', 'new'),
    ],
  });
  checkout({
    id: 'sf-codex-a', repo: 'storefront', branch: null, head: '9f3c2a1', tool: 'codex',
    path: 'C:\\Users\\dev\\.codex\\worktrees\\4e1b\\storefront', last: 3 * H,
    files: [
      f('src/lib/cart/coupon.ts', 'M', 11, 3, 'uncommitted', 'new'),
      f('src/lib/cart/coupon.test.ts', 'M', 20, 0, 'uncommitted', 'new'),
    ],
  });
  checkout({
    id: 'sf-codex-b', repo: 'storefront', branch: null, head: '9f3c2a1', tool: 'codex',
    path: 'C:\\Users\\dev\\.codex\\worktrees\\a07c\\storefront', last: 6 * D,
  });
  checkout({
    id: 'sf-badge', repo: 'storefront', branch: 't3/cart-badge-fix', head: 'b7710ce', tool: 't3',
    path: 'C:\\Users\\dev\\.t3\\worktrees\\storefront\\t3-22d4a9b7', last: D + 3 * H,
    files: [f('src/lib/cart/Badge.svelte', 'M', 4, 4, 'uncommitted', 'new')],
  });
  checkout({
    id: 'sf-copy', repo: 'storefront', branch: 't3/checkout-flow-copy', head: 'e02d5f8', tool: 't3',
    path: 'C:\\Users\\dev\\.t3\\worktrees\\storefront\\t3-91c3e6a0', last: 5 * D, ahead: 2,
    commits: [
      { id: 'e02d5f8', subject: 'Shorten checkout button labels', ago: 5 * D, seen: true, files: ['src/lib/checkout/copy.ts'] },
      { id: '6610b3a', subject: 'Rewrite checkout helper text', ago: 5 * D + 30, seen: true, files: ['src/lib/checkout/copy.ts'] },
    ],
    files: [f('src/lib/checkout/copy.ts', 'M', 23, 19, 'e02d5f8', 'seen')],
  });
  [
    ['t3/checkout-flow-spike', 12], ['t3/cart-drawer-animation', 16], ['t3/product-grid-lazy-images', 19],
    ['t3/search-empty-state', 23], ['t3/footer-links-audit', 27], ['t3/order-history-pagination', 34],
  ].forEach(([branch, days], i) => checkout({
    id: `sf-old-${i}`, repo: 'storefront', branch, head: `${(0x5a17c3 + i * 7919).toString(16)}0`, tool: 't3',
    path: `C:\\Users\\dev\\.t3\\worktrees\\storefront\\t3-${(0x3d00a1 + i * 104729).toString(16)}`, last: days * D, merged: true,
  }));

  // ── other repositories with fresh work ──────────────────────────────────────────
  repo('web-app-p', 'web-app', 'D:\\Projects\\web-app');
  checkout({ id: 'wa-main', repo: 'web-app-p', kind: 'main', branch: 'main', head: '0b61f77', path: 'D:\\Projects\\web-app', last: 4 * D, otherBranches: ['release/2.4', 'feature/onboarding'] });
  checkout({
    id: 'wa-nav', repo: 'web-app-p', branch: 't3/nav-polish', head: '5dda5b2', tool: 't3',
    path: 'C:\\Users\\dev\\.t3\\worktrees\\web-app\\t3-0c9e55f1', last: 10, ahead: 1,
    commits: [{ id: '5dda5b2', subject: 'Polish nav spacing', ago: 10, seen: false, files: ['src/routes/+layout.svelte', 'src/lib/components/Header.svelte'] }],
    files: [
      f('src/routes/+layout.svelte', 'M', 2, 1, '5dda5b2', 'new'),
      f('src/lib/components/Header.svelte', 'M', 4, 2, '5dda5b2', 'new'),
      f('src/lib/stores/theme.ts', 'M', 5, 1, 'uncommitted', 'new'),
    ],
  });
  repo('web-app-w', 'web-app', 'D:\\Work\\web-app');
  checkout({ id: 'ww-main', repo: 'web-app-w', kind: 'main', branch: 'main', head: '77aa102', path: 'D:\\Work\\web-app', last: 41 * D });

  repo('api-server', 'api-server', 'D:\\Projects\\api-server');
  checkout({
    id: 'api-main', repo: 'api-server', kind: 'main', branch: 'main', head: 'e4f09a2', path: 'D:\\Projects\\api-server', last: 25, ahead: 1,
    aiMessage: 'Harden session cookie settings',
    otherBranches: ['release/2.4', 'feature/rate-limits', 'spike/grpc'],
    files: [
      f('src/middleware/session.ts', 'M', 9, 3, 'uncommitted', 'new'),
      f('src/config/env.ts', 'M', 2, 0, 'uncommitted', 'new'),
    ],
  });
  checkout({
    id: 'api-auth', repo: 'api-server', branch: 'claude/fix-auth-a3f2', head: '2c8d41e', tool: 'claude',
    path: 'D:\\Projects\\api-server\\.claude\\worktrees\\fix-auth-a3f2', last: D + 2 * H, ahead: 1,
    commits: [{ id: '2c8d41e', subject: 'Reject expired refresh tokens', ago: D + 2 * H, seen: false, files: ['src/auth/refresh.ts', 'src/auth/refresh.test.ts'] }],
    files: [
      f('src/auth/refresh.ts', 'M', 14, 6, '2c8d41e', 'new'),
      f('src/auth/refresh.test.ts', 'M', 27, 0, '2c8d41e', 'new'),
    ],
  });

  checkout({
    id: 'api-pr-231', repo: 'api-server', kind: 'pr', branch: 'codex/login-rate-limit', head: 'b3e7a10', tool: 'codex', path: '',
    last: 90, ahead: 2, pr: { number: 231, checks: 'Checks passing', title: 'Add rate limiting to login' },
    commits: [
      { id: 'b3e7a10', subject: 'Return 429 with Retry-After', ago: 90, seen: false, files: ['src/auth/login.ts'] },
      { id: '4a1d9c2', subject: 'Add a sliding-window rate limiter', ago: 100, seen: false, files: ['src/middleware/rate-limit.ts', 'src/middleware/rate-limit.test.ts'] },
    ],
    files: [
      f('src/auth/login.ts', 'M', 12, 2, 'b3e7a10', 'new'),
      f('src/middleware/rate-limit.ts', 'A', 48, 0, '4a1d9c2', 'new'),
      f('src/middleware/rate-limit.test.ts', 'A', 63, 0, '4a1d9c2', 'new'),
    ],
  });

  repo('design-tokens', 'design-tokens', 'D:\\Projects\\design-tokens');
  checkout({ id: 'dt-main', repo: 'design-tokens', kind: 'main', branch: 'main', head: 'aa31c08', path: 'D:\\Projects\\design-tokens', last: 12 * D });
  checkout({
    id: 'dt-contrast', repo: 'design-tokens', branch: 'codex/add-contrast-tokens', head: '6be2d90', tool: 'codex',
    path: 'C:\\Users\\dev\\.codex\\worktrees\\c2d8\\design-tokens', last: 5 * H, ahead: 0,
    pr: { number: 18, checks: 'Checks passing' },
    commits: [
      { id: '6be2d90', subject: 'Document contrast pairs', ago: 5 * H, seen: false, files: ['README.md'] },
      { id: '1f7ac55', subject: 'Add high-contrast color tokens', ago: 5 * H + 15, seen: false, files: ['tokens/color.json'] },
    ],
    files: [f('tokens/color.json', 'M', 36, 2, '1f7ac55', 'new'), f('README.md', 'M', 12, 0, '6be2d90', 'new')],
  });

  repo('docs-site', 'docs-site', 'D:\\Work\\docs-site');
  checkout({
    id: 'docs-main', repo: 'docs-site', kind: 'main', branch: 'main', head: '9d04e6b', path: 'D:\\Work\\docs-site', last: 3 * D + 2 * H,
    files: [f('content/guides/install.md', 'M', 7, 2, 'uncommitted', 'new')],
  });

  // ── quiet repositories: most of the inventory, some with old uncommitted files ──
  [
    ['admin-console', 'Work', 22, 0], ['analytics-pipeline', 'Work', 64, 3], ['auth-proxy', 'Projects', 18, 0],
    ['billing-service', 'Work', 9, 0], ['brand-assets', 'Projects', 120, 1], ['cli-tools', 'Projects', 31, 0],
    ['data-export', 'Work', 47, 0], ['email-templates', 'Work', 15, 2], ['feature-flags', 'Projects', 26, 0],
    ['game-jam', 'Projects', 210, 5], ['icon-set', 'Projects', 88, 0], ['infra', 'Work', 8, 0],
    ['legacy-cms', 'Work', 300, 4], ['marketing-site', 'Work', 13, 0], ['mobile-app', 'Work', 11, 0],
    ['notification-hub', 'Projects', 55, 0], ['old-prototype', 'Projects', 400, 7], ['payments-sdk', 'Work', 20, 0],
    ['search-indexer', 'Projects', 72, 0], ['status-page', 'Work', 38, 0], ['style-guide', 'Projects', 95, 0],
    ['test-harness', 'Projects', 29, 0],
  ].forEach(([name, root, days, dirty], i) => {
    repo(name, name, `D:\\${root}\\${name}`);
    checkout({
      id: `${name}-main`, repo: name, kind: 'main', branch: i % 5 === 3 ? 'master' : 'main', head: `${(0x1c0de5 + i * 15485863).toString(16).slice(0, 7)}`,
      path: `D:\\${root}\\${name}`, last: days * D,
      files: Array.from({ length: dirty }, (_, n) => f(`notes/scratch-${n + 1}.md`, 'M', 3, 1, 'uncommitted', 'new')),
    });
  });

  // Short, deterministic diffs. Lines: [' '|'+'|'-', old line no, new line no, text].
  const diffs = {
    form: {
      hunks: [{
        header: '@@ -34,9 +34,14 @@ <script lang="ts">', lines: [
          [' ', 34, 34, "  let postcode = $state('');"],
          [' ', 35, 35, '  let error = $state<string | null>(null);'],
          [' ', 36, 36, ''],
          ['-', 37, null, '  function next() {'],
          ['-', 38, null, '    step = nextStep(step);'],
          ['-', 39, null, '  }'],
          ['+', null, 37, '  // Runs on every keystroke.'],
          ['+', null, 38, '  $effect(() => {'],
          ['+', null, 39, "    error = isValidPostcode(postcode) ? null : 'Enter a valid postcode';"],
          ['+', null, 40, '  });'],
          ['+', null, 41, ''],
          ['+', null, 42, '  function next() {'],
          ['+', null, 43, '    if (error) return;'],
          ['+', null, 44, '    step = nextStep(step);'],
          ['+', null, 45, '  }'],
          [' ', 40, 46, '</script>'],
        ],
      }],
    },
    postcode: {
      hunks: [{
        header: '@@ -0,0 +1,8 @@', lines: [
          ['+', null, 1, 'const UK = /^[A-Z]{1,2}\\d[A-Z\\d]? ?\\d[A-Z]{2}$/i;'],
          ['+', null, 2, 'const US = /^\\d{5}(-\\d{4})?$/;'],
          ['+', null, 3, ''],
          ['+', null, 4, 'export function isValidPostcode(value: string): boolean {'],
          ['+', null, 5, '  const text = value.trim();'],
          ['+', null, 6, '  return UK.test(text) || US.test(text);'],
          ['+', null, 7, '}'],
        ],
      }],
    },
    summary: {
      hunks: [{
        header: '@@ -0,0 +1,9 @@', lines: [
          ['+', null, 1, '<script lang="ts">'],
          ['+', null, 2, "  import { orderTotals } from '$lib/cart/totals';"],
          ['+', null, 3, '  let { cart } = $props();'],
          ['+', null, 4, '  const totals = $derived(orderTotals(cart));'],
          ['+', null, 5, '</script>'],
          ['+', null, 6, ''],
          ['+', null, 7, '<dl class="summary">'],
          ['+', null, 8, '  <dt>Subtotal</dt><dd>{totals.subtotal}</dd>'],
          ['+', null, 9, '  <dt>Total</dt><dd>{totals.total}</dd>'],
        ],
      }],
    },
    totals: {
      hunks: [{
        header: '@@ -12,10 +12,7 @@ export function orderTotals(cart: Cart) {', lines: [
          [' ', 12, 12, '  const subtotal = sum(cart.lines.map(lineTotal));'],
          ['-', 13, null, '  const shipping = cart.shipping ?? 0;'],
          ['-', 14, null, '  const tax = Math.round(subtotal * cart.taxRate);'],
          ['-', 15, null, '  return { subtotal, shipping, tax, total: subtotal + shipping + tax };'],
          ['+', null, 13, '  const tax = Math.round(subtotal * cart.taxRate);'],
          ['+', null, 14, '  return { subtotal, tax, total: subtotal + tax };'],
          [' ', 16, 15, '}'],
        ],
      }],
    },
    payment: {
      hunks: [{
        header: '@@ -0,0 +1,7 @@', lines: [
          ['+', null, 1, '<script lang="ts">'],
          ['+', null, 2, '  let { onpay } = $props();'],
          ['+', null, 3, "  let method = $state<'card' | 'invoice'>('card');"],
          ['+', null, 4, '</script>'],
          ['+', null, 5, ''],
          ['+', null, 6, '<fieldset>'],
          ['+', null, 7, '  <legend>Payment</legend>'],
        ],
      }],
    },
  };
  const genericDiff = (file) => ({
    hunks: [{
      header: `@@ -1,${Math.max(file.del, 1) + 2} +1,${file.add + 2} @@`, lines: [
        [' ', 1, 1, `// ${file.path.split('/').pop()}`],
        ...Array.from({ length: Math.min(file.del, 3) }, (_, n) => ['-', n + 2, null, `  previous line ${n + 1}`]),
        ...Array.from({ length: Math.min(file.add, 5) }, (_, n) => ['+', null, n + 2, `  updated line ${n + 1}`]),
        [' ', 6, 8, ''],
      ],
    }],
  });

  return { tools, repos, checkouts, diffs, genericDiff, startCheckout: 'api-main' };
})();
