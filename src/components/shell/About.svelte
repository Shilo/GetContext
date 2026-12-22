<script lang="ts">
  // Settings › About: version, licenses, links and help for a bug report.
  // Nothing here goes online: links open in the browser on a click.
  import { onMount } from 'svelte';
  import { t } from 'whisper-i18n/svelte';
  import type { AppInfo, AppLink, ShellClient } from '../../shell-client';
  import CopyButton from './CopyButton.svelte';

  let { client }: { client: ShellClient } = $props();

  const id = $props.id();
  let info = $state.raw<AppInfo>();
  let error = $state('');

  const fail = (cause: unknown) => { error = cause instanceof Error ? cause.message : String(cause); };
  onMount(() => { client.appInfo().then((value) => { info = value; }, fail); });

  function open(link: AppLink) {
    error = '';
    client.openLink(link).catch(fail);
  }
</script>

<section class="settings-section" aria-labelledby={id}>
  <h2 {id}>{t('shell.about.heading')}</h2>
  <div class="setting-row">
    <span>GetContext {info?.version ?? ''}{#if info?.commit}{' '}<code class="muted">{info.commit}</code>{/if}</span>
    <button class="button bordered" title={t('shell.about.updatesHint')} onclick={() => open('releases')}>{t('shell.about.updates')}</button>
  </div>
  <div class="setting-row">
    <span>{t('shell.about.license')}</span>
    <span class="links">
      <button class="button" onclick={() => open('repository')}>{t('shell.about.source')}</button>
      <button class="button" onclick={() => open('license')}>{t('shell.about.licenseText')}</button>
      <button class="button" onclick={() => open('notices')}>{t('shell.about.notices')}</button>
      <button class="button" onclick={() => open('rustNotices')}>{t('shell.about.rustNotices')}</button>
    </span>
  </div>
  <div class="setting-row">
    <div>
      <div>{t('shell.about.diagnostics')}</div>
      <p class="muted">{t('shell.about.diagnosticsHint')}</p>
    </div>
    <span class="links">
      <CopyButton text={() => client.diagnostics()} label={t('shell.about.copyDiagnostics')} />
      <button class="button bordered" onclick={() => open('logs')}>{t('shell.about.openLogs')}</button>
    </span>
  </div>
  {#if error}<p class="warning-text" role="alert">{error}</p>{/if}
</section>

<style>
  .links { display: flex; flex-wrap: wrap; align-items: center; justify-content: end; gap: 6px; }
  code { font: 12px var(--code); user-select: all; }
</style>
