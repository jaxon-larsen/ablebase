<script lang="ts">
  import { onMount } from "svelte";
  import type { DocumentBlock } from "$lib/api";

  let { blocks, initial, onSave, onClose }: {
    blocks: DocumentBlock[];
    initial: DocumentBlock;
    onSave: (block: DocumentBlock, text: string, library: boolean) => Promise<void>;
    onClose: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let target: HTMLSelectElement;
  let textArea: HTMLTextAreaElement;
  let block = $state<DocumentBlock | null>(null);
  let text = $state("");
  let library = $state(false);
  let busy = $state(false);
  let error = $state("");

  let isBlank = $derived(!text.trim());
  let canSave = $derived(!busy && !!block && !isBlank && (text !== block.text || library));

  function select(next: DocumentBlock) {
    block = next;
    text = next.text;
    library = false;
    error = "";
  }

  onMount(() => {
    select(initial);
    dialog.showModal();
    textArea.focus();
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!block || busy) return;
    if (isBlank) {
      error = "Text cannot be blank.";
      textArea.focus();
      return;
    }
    if (text === block.text && !library) return;
    busy = true;
    error = "";
    try {
      await onSave(block, text, library);
    } catch (e) {
      error = String(e);
      textArea.focus();
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} aria-labelledby="edit-text-heading" onclose={onClose}
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <form onsubmit={save}>
    <h2 id="edit-text-heading">Edit text</h2>
    <label>
      <span>Resume text to edit</span>
      <select bind:this={target} bind:value={() => block?.id ?? initial.id, (id: string) => {
        const next = blocks.find((item) => item.id === id);
        if (next) select(next);
      }} disabled={busy}>
        {#each blocks as item (item.id)}
          <option value={item.id}>{item.text}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>Text</span>
      <textarea bind:this={textArea} bind:value={text} disabled={busy} rows="4"></textarea>
    </label>
    <label class="scope"><input type="checkbox" bind:checked={library} disabled={busy} /> Also update the library</label>
    {#if library && block?.kind === "entity"}
      <p class="muted">The library edit updates the item's title or name.</p>
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <footer>
      <button type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={!canSave}>
        {busy ? "Saving…" : "Save changes"}
      </button>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    width: min(36rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    padding: 1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    color: var(--ink);
  }

  dialog::backdrop { background: rgb(28 36 33 / 45%); }
  form, label { display: grid; gap: 0.4rem; min-width: 0; }
  form { gap: 0.8rem; }
  textarea { min-height: 6rem; }
  .scope { display: flex; align-items: center; }
  .scope input { width: auto; accent-color: var(--accent); }
  p { margin: 0; }
  footer { display: flex; justify-content: flex-end; gap: 0.5rem; }
</style>
