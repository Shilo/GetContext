<script lang="ts">
  // The two merges with the base branch, as entries for any menu about this branch.
  import { t } from 'whisper-i18n/svelte';

  let { base, disabled, close, onUpdate, onInto }: {
    base: string;
    /** A write runs in this checkout, or a merge is being checked. */
    disabled: boolean;
    close: () => void;
    onUpdate: () => void;
    onInto: () => void;
  } = $props();
</script>

<button class="menu-item" {disabled} onclick={() => { close(); onUpdate(); }}><span>{t('merge.updateFrom', { base })}</span></button>
<button class="menu-item" {disabled} onclick={() => { close(); onInto(); }}><span>{t('merge.into', { base })}</span></button>
