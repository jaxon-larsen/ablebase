<script lang="ts">
  import type { Download } from "$lib/download.svelte";
  import { changes } from "$lib/changes.svelte";
  let { download }: { download: Download } = $props();
</script>

{#if download.pending || download.receipt || download.error}
  <div class="feedback">
    {#if download.pending}
      <p role="status">Saving file…</p>
    {:else}
      {#if download.receipt}
        <p role="status">
          Saved revision {download.receipt.revision} to {download.receipt.path}
        </p>
        {#if download.receipt.format === "docx"}
          <p>Page breaks in Word can differ from the PDF. Check them before sharing.</p>
        {/if}
      {/if}
      {#if download.error}<p role="alert" class="err">{download.error}</p>{/if}
      <div class="row">
        {#if download.receipt?.format === "docx"}
          <button disabled={changes.busy} onclick={() => download.openWord()}
            >Open in default app</button
          >
        {/if}
        <button class="text" onclick={() => download.clear()}>Dismiss</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .feedback {
    position: fixed;
    z-index: 10;
    bottom: 1rem;
    right: 1rem;
    max-width: min(32rem, calc(100vw - 2rem));
    max-height: 40dvh;
    overflow: auto;
    overflow-wrap: anywhere;
    padding: 0.85rem 1rem;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
  }
  .row {
    justify-content: flex-end;
    margin-top: 0.5rem;
  }
</style>
