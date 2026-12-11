<script lang="ts">
  import { Check, Folder } from '@lucide/svelte';
  import { menuKeys, under } from './menu';

  let { path, branch, name, repository, others, writer, onFolders }: {
    /** The tool still writing in this folder, if one is. */
    writer?: string;
    /** The folder this menu is about, and the only one a switch would change. */
    path: string;
    branch: string | null;
    /** What the folder is called when it is on no branch. */
    name: string;
    repository: string;
    /** Other folders of the same repository. */
    others: number;
    onFolders: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let place = $state('');
  let open = $state(false);

  export function show(anchor: HTMLElement) {
    place = under(anchor, 430);
    open = true;
    dialog.showModal();
  }
</script>

<dialog
  bind:this={dialog}
  class="work-pop mid"
  id="branch-menu"
  aria-label="Branch of this folder"
  style={place}
  onclose={() => { open = false; }}
  onkeydown={(event) => menuKeys(event, dialog)}
  onclick={(event) => { if (event.target === dialog) dialog.close(); }}
>
  {#if open}
    <div class="pop-content">
      <h2>This folder</h2>
      <p class="hint mono">{path}</p>
      <div class="menu-item"><Check /><span>{#if branch}On <b>{branch}</b>{:else}On no branch · {name}{/if}</span></div>
      <h2>Switch this folder to another branch</h2>
      {#if writer}
        <p class="hint writing-hint">{writer} is still writing in this folder. Switching its branch now would move the work out from under it.</p>
      {/if}
      <p class="hint">
        Switching is not in this app yet. Switch in your agent tool or a terminal and this folder’s new branch shows here.
        Only this folder would change.
      </p>
      {#if others}
        <p class="hint">
          {others} other {others === 1 ? 'branch' : 'branches'} of {repository} {others === 1 ? 'is' : 'are'} open in
          {others === 1 ? 'its own folder' : 'their own folders'}. Opening one never changes this folder.
        </p>
        <button class="menu-item" onclick={() => { dialog.close(); onFolders(); }}>
          <Folder /><span>Show the folders of {repository}</span>
        </button>
      {/if}
    </div>
  {/if}
</dialog>
