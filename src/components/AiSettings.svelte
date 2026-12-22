<script lang="ts">
  // Settings › AI: who writes commit messages and pull requests, who reviews,
  // where each sends the text and who pays, and API keys. Keys go to the
  // Windows Credential Manager and are never shown again, only "saved".
  import { t } from 'whisper-i18n/svelte';
  import type { WhisperKey } from 'whisper-i18n';
  import type { AiOptions, AiSettingsClient, Assist, Credential, RouteInfo } from '../next-step-client';

  let { client, on, assist, draftRoute, reviewRoute, onToggle, onRoute }: {
    client: AiSettingsClient;
    on: boolean;
    assist: Assist | undefined;
    /** The saved route keys, or the default. */
    draftRoute: string;
    reviewRoute: string;
    onToggle: (on: boolean) => Promise<void>;
    onRoute: (scope: 'drafts' | 'review', key: string) => Promise<void>;
  } = $props();

  const KEYS: { credential: Credential; name: string; used: WhisperKey }[] = [
    { credential: 'anthropic', name: 'Anthropic', used: 'ai.keyForAnthropic' },
    { credential: 'openAi', name: 'OpenAI', used: 'ai.keyForOpenAi' },
    { credential: 'deepSeek', name: 'DeepSeek', used: 'ai.keyForDeepSeek' },
  ];
  const OPENAI_MODEL = 'gpt-5-mini';

  let options = $state.raw<AiOptions>();
  let models = $state.raw<string[]>();
  let modelsFailed = $state('');
  let problem = $state('');
  let typing = $state<Partial<Record<Credential, string>>>({});
  let openAiModel = $state('');
  let busy = $state(false);

  const kindOf = (key: string) => key.startsWith('opencode:') ? 'opencode' : key.startsWith('api:openai:') ? 'openai' : key;
  const modelOf = (key: string) => key.slice(key.indexOf(':', key.startsWith('api:') ? 4 : 0) + 1);
  /** Who pays, up to the first comma: the line below the list says the rest about the chosen one. */
  const label = ({ tool, model, billing }: RouteInfo) => {
    const paidBy = billing.split(',')[0];
    return model ? t('ai.routeLabelModel', { tool, model, billing: paidBy }) : t('ai.routeLabel', { tool, billing: paidBy });
  };

  let draftKind = $derived(kindOf(draftRoute));
  let reviewKind = $derived(kindOf(reviewRoute));

  $effect(() => {
    if (!on || options) return;
    client.options().then((value) => { options = value; }, (error) => { problem = text(error); });
  });
  $effect(() => {
    if ((draftKind === 'opencode' || reviewKind === 'opencode') && !models && !modelsFailed) loadModels();
  });

  function text(error: unknown) {
    return error instanceof Error ? error.message : String(error);
  }

  function loadModels() {
    modelsFailed = '';
    client.opencodeModels().then((value) => { models = value; }, (error) => { modelsFailed = text(error); });
  }

  async function choose(scope: 'drafts' | 'review', kind: string) {
    problem = '';
    // An OpenCode model decides who receives the text and who pays, so it is
    // never picked for the user: the route changes when they choose one. The
    // OpenAI API has a visible default model: the recipient and the key stay
    // the same, and the line below and the first-use notice name the model.
    if (kind === 'opencode') {
      if (!models) loadModels();
      if (scope === 'drafts') draftKind = 'opencode';
      else reviewKind = 'opencode';
      return;
    }
    if (kind === 'openai') {
      await onRoute(scope, `api:openai:${openAiModel.trim() || OPENAI_MODEL}`);
      return;
    }
    await onRoute(scope, kind);
  }

  async function saveKey(credential: Credential) {
    const key = typing[credential]?.trim() ?? '';
    if (!key) return;
    busy = true;
    problem = '';
    try {
      await client.saveKey(credential, key);
      typing = { ...typing, [credential]: '' };
      options = await client.options();
      await onRoute('drafts', draftRoute);
    } catch (error) {
      problem = text(error);
    } finally {
      busy = false;
    }
  }

  async function removeKey(credential: Credential) {
    busy = true;
    problem = '';
    try {
      await client.deleteKey(credential);
      options = await client.options();
      await onRoute('drafts', draftRoute);
    } catch (error) {
      problem = text(error);
    } finally {
      busy = false;
    }
  }
</script>

{#snippet where(route: RouteInfo | null | undefined, kind: string)}
  {#if route && kindOf(route.key) === kind}
    <p class="muted ai-where">
      {route.model
        ? t('ai.sendsToModel', { recipient: route.recipient, model: route.model, billing: route.billing })
        : t('ai.sendsTo', { recipient: route.recipient, billing: route.billing })}
      {#if route.blocked}<span class="warning-text">{route.blocked}</span>{/if}
    </p>
  {/if}
{/snippet}

{#snippet modelPicker(scope: 'drafts' | 'review', key: string)}
  {#if models?.length}
    <label class="setting-row">
      {t('ai.openCodeModel')}
      <select value={key.startsWith('opencode:') ? modelOf(key) : ''} onchange={(event) => void onRoute(scope, `opencode:${event.currentTarget.value}`)}>
        {#if !key.startsWith('opencode:')}<option value="" disabled>{t('ai.chooseModel')}</option>{/if}
        {#each models as model (model)}<option value={model}>{model}</option>{/each}
      </select>
    </label>
  {:else if modelsFailed}
    <p class="warning-text">{modelsFailed} <button class="button small" onclick={loadModels}>{t('ai.tryAgain')}</button></p>
  {:else}
    <p class="muted">{t('ai.readingModels')}</p>
  {/if}
{/snippet}

<section class="settings-section" aria-labelledby="ai-heading">
  <h2 id="ai-heading">{t('ai.heading')}</h2>
  <label class="setting-row">
    {t('ai.toggle')}
    <input type="checkbox" checked={on} onchange={(event) => void onToggle(event.currentTarget.checked)} />
  </label>
  {#if on}
    <label class="setting-row">
      {t('ai.writer')}
      <select value={draftKind} onchange={(event) => void choose('drafts', event.currentTarget.value)}>
        {#each options?.drafts ?? [] as route (route.key)}<option value={route.key}>{label(route)}</option>{/each}
        <option value="opencode">{t('ai.openCodeRoute')}</option>
        <option value="openai">{t('ai.openAiRoute')}</option>
        {#if !options}<option value={draftKind}>{assist?.commitDraft ? label(assist.commitDraft) : draftKind}</option>{/if}
      </select>
    </label>
    {#if draftKind === 'opencode'}{@render modelPicker('drafts', draftRoute)}{/if}
    {#if draftKind === 'openai'}
      <div class="setting-row">
        <label for="openai-model">{t('ai.openAiModel')}</label>
        <span>
          <input id="openai-model" class="ai-text" placeholder={modelOf(draftRoute) || OPENAI_MODEL} bind:value={openAiModel} />
          <button class="button small" disabled={!openAiModel.trim()} onclick={() => void choose('drafts', 'openai')}>{t('ai.use')}</button>
        </span>
      </div>
    {/if}
    {@render where(assist?.commitDraft, draftKind)}

    <label class="setting-row">
      {t('ai.reviewer')}
      <select value={reviewKind} onchange={(event) => void choose('review', event.currentTarget.value)}>
        {#each options?.review ?? [] as route (route.key)}<option value={route.key}>{label(route)}</option>{/each}
        <option value="opencode">{t('ai.openCodeRoute')}</option>
        {#if !options}<option value={reviewKind}>{assist?.reviewFindings ? label(assist.reviewFindings) : reviewKind}</option>{/if}
      </select>
    </label>
    {#if reviewKind === 'opencode'}{@render modelPicker('review', reviewRoute)}{/if}
    {@render where(assist?.reviewFindings, reviewKind)}
    <p class="muted scope">{t('ai.scope')}</p>

    <details class="key-settings">
    <summary>{t('ai.apiKeys')}</summary>
    <p class="muted">{t('ai.keysKept')}</p>
    {#each KEYS as { credential, name, used } (credential)}
      {@const saved = options?.keys[credential]}
      <div class="setting-row">
        <div>
          <div>{name}</div>
          <p class="muted">{t(used)} {saved ? t('ai.keySaved') : t('ai.keyNotSet')}</p>
        </div>
        <span class="ai-key">
          <input type="password" class="ai-text" autocomplete="off" spellcheck="false" aria-label={t('ai.apiKey', { name })}
            placeholder={saved ? t('ai.replaceKey') : t('ai.pasteKey')} bind:value={typing[credential]} />
          <button class="button small" disabled={busy || !typing[credential]?.trim()} onclick={() => void saveKey(credential)}>{t('ai.save')}</button>
          {#if saved}<button class="button small" disabled={busy} aria-label={t('ai.removeKey', { name })} onclick={() => void removeKey(credential)}>{t('ai.remove')}</button>{/if}
        </span>
      </div>
    {/each}
    </details>
  {:else}
    <p class="muted">{assist?.reason ?? ''}</p>
  {/if}
  {#if problem}<p class="warning-text" role="alert">{problem}</p>{/if}
</section>

<style>
  .ai-where { margin-block: 6px 12px; font-size: 13px; }
  .ai-where .warning-text { display: block; }
  .scope { max-width: 65ch; font-size: 13px; }
  .key-settings { margin-top: 12px; border-block: 1px solid var(--rule); }
  .key-settings summary { padding: 10px 0; cursor: pointer; font-weight: 600; }
  .ai-key { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .setting-row .ai-text {
    width: 190px; height: auto; padding: 5px 8px; border-radius: 5px;
    background: var(--surface); border: 1px solid var(--field);
  }
</style>
