<script lang="ts">
  import { ChevronDown, Clipboard, CornerUpRight } from '@lucide/svelte';
  import { formatDate, formatNumber, t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import { canSelect, formatBytes, label, name, parts, slot, type Item } from '../cleanup-client';

  let { rows, selected, toggle, onReview, disabled, selectedOnly = false }: {
    rows: Item[];
    selected: ReadonlySet<string>;
    toggle: (rows: Item[], value: boolean) => void;
    onReview: (checkout: string) => void;
    disabled: boolean;
    selectedOnly?: boolean;
  } = $props();

  let limit = $state(8);
  let copyStatus = $state('');
  let copiedPath = $state('');

  async function copy(path: string) {
    copiedPath = path;
    try {
      await navigator.clipboard.writeText(path);
      copyStatus = t('cleanup.list.copied');
    } catch {
      copyStatus = t('cleanup.list.copyManually');
    }
  }

  const advice = new Map<string, WhisperKey>([
    ['T3 Code', 'cleanup.list.advice.t3Code'], ['Claude', 'cleanup.list.advice.claude'], ['Codex', 'cleanup.list.advice.codex'],
  ]);

  function sessionAdvice(tool: string) {
    const key = advice.get(tool);
    return key ? t(key) : t('cleanup.list.advice.anyTool', { tool });
  }

  function quiet(seconds: number) {
    if (seconds < 3600) return t('cleanup.list.quiet.lessThanHour');
    const days = Math.floor(seconds / 86400);
    if (days) return t('cleanup.list.quiet.days', { count: days, n: formatNumber(days) });
    const hours = Math.floor(seconds / 3600);
    return t('cleanup.list.quiet.hours', { count: hours, n: formatNumber(hours) });
  }
</script>

<ul>
  {#each selectedOnly ? rows : rows.slice(0, limit) as item (item.id)}
    {@const checked = selected.has(item.id)}
    {@const repo = name(item.repository)}
    {@const detail = item.caution ?? (item.kind === 'build' && canSelect(item) ? null : item.reason)}
    <li class={{ checked }}>
      {#if canSelect(item)}
        <input type="checkbox" aria-label={t('cleanup.list.select', { repo, item: label(item), path: item.path })} {disabled}
          {checked} onchange={(event) => toggle([item], event.currentTarget.checked)} />
      {/if}
      <details ontoggle={() => { copyStatus = ''; }}>
        <summary>
          <span class="description">
            <span class="primary-line">
              {#if repo && item.kind !== 'repository'}<span class="repo">{repo}</span><span class="separator">/</span>{/if}
              <strong><bdi>{label(item)}</bdi></strong>
              {#if item.kind === 'build'}
                <span class="context">{item.branch ?? item.path.split(/[\\/]/).slice(-3, -1).join('/')}</span>
              {/if}
            </span>
            {#if item.origin || detail}
              <span class="subtitle">
                {#if item.origin}<span>{item.origin.session ? t('cleanup.list.toolThread', { tool: item.origin.tool }) : t('cleanup.list.likelyTool', { tool: item.origin.tool })}</span>{/if}
                {#if item.origin && detail}<span class="dot">·</span>{/if}
                {detail ?? ''}
              </span>
            {/if}
          </span>
          {#if item.bytes !== null}
            <span class="size">{item.partial ? t('cleanup.atLeast', { size: formatBytes(item.bytes) }) : formatBytes(item.bytes)}</span>
          {:else if item.kind === 'branch' && item.updated_secs}
            <span class="size" title={t('cleanup.list.lastActivity')}>{formatDate(item.updated_secs * 1000)}</span>
          {/if}
          <ChevronDown aria-hidden="true" />
        </summary>
        <div class="evidence">
          <bdi class="location">{item.path}</bdi>
          {#if detail !== item.reason}<p>{item.reason}</p>{/if}
          {#if item.repository && item.path !== item.repository}
            {@const [before, after] = parts(t('cleanup.list.project', { path: slot }))}
            <p>{before}<bdi>{item.repository}</bdi>{after}</p>
          {/if}
          {#each item.related as path (path)}
            {@const [before, after] = parts(t('cleanup.list.sameOrigin', { path: slot }))}
            <p>{before}<bdi>{path}</bdi>{after}</p>
          {/each}
          {#if item.oid}
            {@const [before, after] = parts(t('cleanup.commit', { oid: slot }))}
            {@const [baseBefore, baseAfter] = parts(t('cleanup.list.comparedWith', { base: slot }))}
            <p>{before}<code>{item.oid}</code>{after}{#if item.base} · {baseBefore}<bdi>{item.base}</bdi>{baseAfter}{/if}</p>
          {/if}
          {#if item.bytes !== null}
            <p>{t(item.partial ? 'cleanup.list.filesSoFar' : 'cleanup.files', { count: item.files, n: formatNumber(item.files) })}
              {#if item.quiet_secs !== null} · {quiet(item.quiet_secs)}{/if}
            </p>
          {/if}
          {#if item.origin}
            <p>{item.origin.evidence} · {item.origin.tool}</p>
            {#if item.kind === 'worktree' || item.kind === 'leftover'}<p>{sessionAdvice(item.origin.tool)}</p>{/if}
            {#if item.origin.session}
              {@const [before, after] = parts(t('cleanup.list.threadId', { id: slot }))}
              <p>{before}<code>{item.origin.session}</code>{after}</p>
            {/if}
          {:else if item.kind !== 'repository'}
            <p>{item.kind === 'branch' ? t('cleanup.list.unknownBranch') : t('cleanup.list.unknownFolder')}</p>
          {/if}
          <div class="links">
            <button class="button" onclick={() => copy(item.path)}><Clipboard /> {t('cleanup.list.copyPath')}</button>
            {#if item.checkout_id}
              <button class="button" onclick={() => onReview(item.checkout_id!)}><CornerUpRight /> {t('cleanup.list.reviewCheckout')}</button>
            {/if}
            <span role="status">{copiedPath === item.path ? copyStatus : ''}</span>
          </div>
        </div>
      </details>
    </li>
  {/each}
</ul>
{#if !selectedOnly && limit < rows.length}
  <button class="button more" onclick={() => { limit += 50; }}>{t('cleanup.list.showMore', { count: Math.min(rows.length - limit, 50), n: formatNumber(Math.min(rows.length - limit, 50)) })}</button>
{/if}

<style>
  ul { margin: 0; padding: 0; list-style: none; }
  li { display: flex; align-items: flex-start; border-block-start: 1px solid var(--line); }
  li:hover { background: var(--surface); }
  li.checked { background: var(--selected); }
  input { width: 16px; height: 16px; flex: none; margin: 15px 2px 0 12px; cursor: pointer; }
  details { flex: 1; min-width: 0; }
  summary { display: flex; align-items: center; gap: 12px; padding: 10px 12px; cursor: pointer; list-style: none; }
  summary:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  summary :global(svg) { width: 15px; height: 15px; flex: none; color: var(--muted); }
  details[open] summary :global(svg) { transform: rotate(180deg); }
  .description { flex: 1; min-width: 0; }
  .primary-line { display: flex; gap: 6px; align-items: baseline; }
  .primary-line > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  strong { font-weight: 600; }
  .separator { flex: none; color: var(--muted); }
  .repo { max-width: 40%; }
  .subtitle, .context, .size, .evidence { color: var(--muted); font-size: 13px; }
  .subtitle { display: block; margin-top: 2px; overflow-wrap: anywhere; }
  .dot { margin-inline: 5px; }
  .context { max-width: 36%; }
  .size { white-space: nowrap; font-variant-numeric: tabular-nums; }
  input + details .size { font-weight: 600; color: var(--label); }
  .evidence { padding: 2px 14px 10px 12px; overflow-wrap: anywhere; }
  .location { display: block; color: var(--label); user-select: text; }
  code, .location { font-family: Consolas, monospace; }
  .evidence p { margin-top: 4px; }
  .links { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin: 6px 0 0 -10px; }
  .links button, .more { color: var(--accent); }
  .more { margin: 4px 0; }
  @container (width < 530px) {
    summary { gap: 6px; flex-wrap: wrap; }
    .primary-line { flex-wrap: wrap; gap: 2px 5px; }
    .repo, .context { max-width: 100%; }
    .description { flex-basis: 65%; }
    .size { font-size: 12px; }
  }
</style>
