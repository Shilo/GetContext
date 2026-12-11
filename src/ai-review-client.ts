import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Ask, Help } from './ai-review';

/** AI review and the reading order, through the user's Claude Code, read-only, on a click. */
export interface AiReviewClient {
  run(checkoutId: string, ask: Ask, input: string, paths: string[]): Promise<Help>;
  /** Stops the run in progress. Nothing was changed by it. */
  cancel(): Promise<void>;
}

declare global {
  interface Window { __IGC_TEST_AI__?: AiReviewClient; }
}

export function createAiReviewClient(): AiReviewClient {
  if (import.meta.env.DEV && window.__IGC_TEST_AI__) return window.__IGC_TEST_AI__;
  if (!isTauri()) {
    return {
      run: async () => ({ outcome: null, fallback: 'AI review runs in the desktop app.' }),
      cancel: async () => {},
    };
  }
  return {
    run: (checkoutId, ask, input, paths) => invoke('ai_review', { checkoutId, ask, input, paths }),
    cancel: () => invoke('cancel_ai_review'),
  };
}
