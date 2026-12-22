<script lang="ts">
  // "File history" in a file's menu: opens History with only that file's commits.
  import { t } from 'whisper-i18n/svelte';

  let { path, close, onFileHistory }: {
    /** The file's path as Git has it. Leave the entry out for a file no commit has. */
    path: number[];
    /** Closes the menu. */
    close: () => void;
    onFileHistory: (path: number[]) => void;
  } = $props();
</script>

<button class="menu-item" onclick={() => { close(); onFileHistory(path); }}><span>{t('history.file.entry')}</span></button>
