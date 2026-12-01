import { describe, expect, it } from 'vitest';
import { emptyInventory, formatBranch, recordUpdate, type CleanupUpdate } from './cleanup-client';

type CheckoutUpdate = Extract<CleanupUpdate, { event: 'checkout' }>;

function checkout(path: string, changes: Partial<CheckoutUpdate> = {}): CheckoutUpdate {
  return {
    event: 'checkout',
    path,
    registration: null,
    tool: null,
    tier: 'review',
    reasons: [],
    size: { complete: true, logical_bytes: 16_384, files: 4, issues: [] },
    quiet_for_secs: null,
    ancestry: { state: 'unknown' },
    artifacts: [],
    ...changes,
  };
}

describe('cleanup inventory', () => {
  it('sums candidate lengths once and groups worktree and tool results independently', () => {
    const inventory = emptyInventory();
    const linked = String.raw`C:\fixture\worktree`;
    recordUpdate(inventory, checkout(linked, {
      artifacts: [{
        kind: 'npm',
        directory: 'node_modules',
        reasons: ['build_manifest_unverified'],
        size: { complete: false, logical_bytes: 2_048, files: 1, issues: ['reparse_point'] },
      }],
    }));
    recordUpdate(inventory, checkout('/fixture/finished', { tier: 'finished' }));
    recordUpdate(inventory, checkout('/fixture/main', { tier: 'kept', reasons: ['main_checkout'] }));
    recordUpdate(inventory, checkout('/fixture/leftover', { reasons: ['unmatched_tool_folder'] }));
    recordUpdate(inventory, { event: 'root_issue', path: '/fixture/link', issue: 'reparse_point' });

    expect(inventory.checked).toBe(4);
    expect(inventory.candidateBytes).toBe(2_048);
    expect(inventory.incompleteSizes).toBe(true);
    expect(inventory.candidates.map(({ path }) => path)).toEqual([linked + '\\node_modules']);
    expect(inventory.review.map(({ path }) => path)).toEqual([linked]);
    expect(inventory.finished).toHaveLength(1);
    expect(inventory.kept).toHaveLength(1);
    expect(inventory.leftovers).toHaveLength(1);
    expect(inventory.issues).toHaveLength(1);
  });

  it('shows non-UTF-8 Git refs without substituting replacement characters', () => {
    expect(formatBranch([0x66, 0x80])).toBe('Git ref bytes (66 80)');
    expect(formatBranch(Array.from(new TextEncoder().encode('refs/heads/雪')))).toBe('refs/heads/雪');
  });
});
