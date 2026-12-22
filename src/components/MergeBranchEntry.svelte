<script lang="ts">
  // "Merge into {current}…" for the menu of one branch in the branch menu's
  // list. Not mounted yet: BranchMenu has no rows of its own. In App, pass
  // `onMerge={(name) => void merging.start(id, { kind: 'branch', name }, { confirm: true })}`.
  import { t } from 'whisper-i18n/svelte';

  let { name, current, disabled = false, close, onMerge }: {
    /** The branch of the row: a local name, or `origin/name`. */
    name: string;
    /** The branch the checkout is on. Without one there is nothing to merge into. */
    current: string | null;
    disabled?: boolean;
    close: () => void;
    onMerge: (name: string) => void;
  } = $props();
</script>

{#if current && name !== current}
  <button class="menu-item" {disabled} onclick={() => { close(); onMerge(name); }}><span>{t('merge.branchInto', { current })}</span></button>
{/if}
