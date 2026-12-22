<script lang="ts">
  // Shown in place of the workspace while Git is missing, too old or broken.
  import { SquareTerminal } from '@lucide/svelte';
  import { t } from 'whisper-i18n/svelte';
  import { WINGET } from '../../shell-client';
  import type { GitReport, ShellClient } from '../../shell-client';
  import CopyButton from './CopyButton.svelte';

  let { client, report, onReport }: {
    client: ShellClient;
    /** The last answer of client.gitStatus(), with a problem. */
    report: GitReport;
    /** A new answer. Without a problem, load the workspace. */
    onReport: (report: GitReport) => void;
  } = $props();

  let checking = $state(false);
  let checked = $state(false);
  let error = $state('');

  const title = $derived(report.problem === 'missing' ? t('shell.git.missingTitle')
    : report.problem === 'tooOld' ? t('shell.git.oldTitle') : t('shell.git.brokenTitle'));
  const text = $derived(report.problem === 'missing' ? t('shell.git.missingText')
    : report.problem === 'tooOld' ? t('shell.git.oldText', { version: report.version ?? '', minimum: report.minimum })
      : t('shell.git.brokenText'));

  async function check(shown = true) {
    if (checking) return;
    checking = true;
    error = '';
    try {
      const next = await client.gitStatus();
      checked = shown;
      onReport(next);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause);
    } finally {
      checking = false;
    }
  }

  function open() {
    client.openLink('gitDownload').catch((cause: unknown) => {
      error = cause instanceof Error ? cause.message : String(cause);
    });
  }
</script>

<!-- Installing Git happens in another window, so coming back checks again. -->
<svelte:window onfocus={() => void check(false)} />

<section class="empty-workspace">
  <div class="empty-content">
    <div class="empty-icon"><SquareTerminal /></div>
    <h1>{title}</h1>
    <p>{text}</p>
    {#if report.path}<p class="path" title={report.path}>{report.path}</p>{/if}
    {#if report.detail}<p class="warning-text">{report.detail}</p>{/if}
    <p>{t('shell.git.install')}</p>
    <div class="command"><code>{WINGET}</code><CopyButton text={WINGET} label={t('shell.copyCommand')} /></div>
    <div class="actions">
      <button class="button primary" disabled={checking} onclick={() => check()}>{checking ? t('shell.git.checking') : t('shell.git.retry')}</button>
      <button class="button" onclick={open}>{t('shell.git.download')}</button>
    </div>
    <p role="status">{checked && !checking && !error ? t('shell.git.stillThere') : ''}</p>
    {#if error}<p class="warning-text" role="alert">{error}</p>{/if}
  </div>
</section>

<style>
  .command { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 10px; }
  code { padding: 7px 10px; border: 1px solid var(--line); border-radius: 6px; background: var(--surface); font: 13px/1.5 var(--code); user-select: all; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 20px; }
</style>
