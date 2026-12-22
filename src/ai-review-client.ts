import { invoke, isTauri } from '@tauri-apps/api/core';
import { t } from 'whisper-i18n/svelte';
import type { Ask, Help } from './ai-review';

/** AI review and the reading order, through the review route chosen in Settings, read-only, on a click. */
export interface AiReviewClient {
  run(checkoutId: string, ask: Ask, input: string, paths: string[], route: string, request: number): Promise<Help>;
  /** Stops that run. Nothing was changed by it. */
  cancel(request: number): Promise<void>;
}

declare global {
  interface Window { __GETCONTEXT_TEST_AI__?: AiReviewClient; }
}

export function createAiReviewClient(): AiReviewClient {
  if (import.meta.env.DEV && window.__GETCONTEXT_TEST_AI__) return window.__GETCONTEXT_TEST_AI__;
  if (!isTauri()) {
    return {
      run: async () => ({ outcome: null, fallback: t('ai.desktopOnly') }),
      cancel: async () => {},
    };
  }
  return {
    run: (checkoutId, ask, input, paths, route, request) => invoke('ai_review', { checkoutId, ask, input, paths, route, request }),
    cancel: (request) => invoke('cancel_ai_review', { request }),
  };
}
