<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/stores";
  import {
    decodeSelectionId,
    openPdf,
    pdfAssetUrl,
    renderSelection,
    resumeEditAndRender,
    type DocumentBlock,
    type RenderResult,
  } from "$lib/api";

  let selectionId = $derived(decodeSelectionId($page.params.selectionId ?? ""));
  let result = $state<RenderResult | null>(null);
  let selected = $state<DocumentBlock | null>(null);
  let draft = $state("");
  let scope = $state<"once" | "library">("once");
  let busy = $state(false);
  let error = $state("");
  let pdfUrl = $state("");

  async function load() {
    if (!selectionId) return;
    busy = true;
    error = "";
    try {
      result = await renderSelection(selectionId);
      pdfUrl = `${pdfAssetUrl(result.pdf_path)}?t=${Date.now()}`;
      if (selected) {
        const again = result.document_map.find((b) => b.id === selected?.id);
        if (again) {
          selected = again;
          draft = again.text;
        }
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function pick(block: DocumentBlock) {
    if (block.kind === "section" || block.kind === "header") {
      selected = block;
      draft = block.text;
      return;
    }
    selected = block;
    draft = block.text;
  }

  async function save() {
    if (!selected || !selectionId) return;
    if (selected.kind === "section" || selected.kind === "header") {
      error = "Pick a bullet, skill, or entity block to edit.";
      return;
    }
    busy = true;
    error = "";
    try {
      // Omit field — core infers text vs name from the target id.
      result = await resumeEditAndRender({
        selectionId,
        target: selected.id,
        scope,
        text: draft,
      });
      pdfUrl = `${pdfAssetUrl(result.pdf_path)}?t=${Date.now()}`;
      const again = result.document_map.find((b) => b.id === selected?.id);
      if (again) {
        selected = again;
        draft = again.text;
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(load);
</script>

<section class="editor">
  <header class="head">
    <div>
      <h1>Resume</h1>
      <p class="muted">{selectionId}</p>
    </div>
    <div class="actions">
      <button type="button" disabled={busy} onclick={load}>
        {busy ? "Working…" : "Recompile"}
      </button>
      {#if result}
        <button type="button" onclick={() => openPdf(result!.pdf_path)}>Open PDF</button>
        <span class="muted">{result.page_count} page · {result.pdf_bytes} bytes</span>
      {/if}
    </div>
  </header>

  {#if error}
    <p class="err">{error}</p>
  {/if}

  <div class="grid">
    <aside class="map">
      <h2>Document map</h2>
      {#if !result}
        <p class="muted">Compiling…</p>
      {:else}
        {#each result.document_map as block}
          <button
            type="button"
            class="block"
            class:section={block.kind === "section" || block.kind === "header"}
            class:selected={selected?.id === block.id}
            onclick={() => pick(block)}
          >
            <span class="kind">{block.kind}</span>
            <span class="text">{block.text}</span>
          </button>
        {/each}
      {/if}
    </aside>

    <div class="preview">
      <h2>PDF preview</h2>
      {#if pdfUrl}
        <iframe title="Resume PDF" src={pdfUrl}></iframe>
      {:else}
        <p class="muted">Waiting for render…</p>
      {/if}
    </div>

    <aside class="edit">
      <h2>Edit</h2>
      {#if !selected}
        <p class="muted">Select a block from the outline.</p>
      {:else if selected.kind === "section" || selected.kind === "header"}
        <p class="target muted">{selected.id}</p>
        <p class="muted">Sections and headers are structural — pick a bullet, skill, or entity to edit.</p>
      {:else}
        <p class="target muted">{selected.id}</p>
        <label>
          <span>Scope</span>
          <select bind:value={scope}>
            <option value="once">Once (this resume only)</option>
            <option value="library">Library (update evidence)</option>
          </select>
        </label>
        {#if scope === "library" && selected.kind === "entity"}
          <p class="muted warn">
            Library scope writes the primary field only (title / name / institution), not the full
            map line.
          </p>
        {/if}
        <label>
          <span>Text</span>
          <textarea bind:value={draft}></textarea>
        </label>
        <button class="primary" type="button" disabled={busy} onclick={save}>
          Save & recompile
        </button>
      {/if}
    </aside>
  </div>
</section>

<style>
  .head {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    align-items: flex-end;
    margin-bottom: 1rem;
    flex-wrap: wrap;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
  }

  .grid {
    display: grid;
    grid-template-columns: minmax(14rem, 18rem) minmax(0, 1fr) minmax(16rem, 20rem);
    gap: 0.85rem;
    min-height: calc(100vh - 10rem);
  }

  .map,
  .preview,
  .edit {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 0.75rem;
    box-shadow: var(--shadow);
    min-height: 0;
  }

  .map {
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .block {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.15rem;
    text-align: left;
    width: 100%;
    background: transparent;
    border-color: transparent;
    box-shadow: none;
    padding: 0.45rem 0.5rem;
  }

  .block.section {
    margin-top: 0.35rem;
    font-weight: 700;
  }

  .block:hover,
  .block.selected {
    background: var(--paper-2);
    border-color: var(--line);
  }

  .kind {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ink-muted);
  }

  .text {
    font-size: 0.9rem;
  }

  .preview {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  iframe {
    flex: 1;
    width: 100%;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: #fff;
    min-height: 32rem;
  }

  .edit {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  .edit label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    font-weight: 600;
    font-size: 0.9rem;
  }

  .edit label span {
    color: var(--ink-muted);
  }

  .target {
    margin: 0;
    font-size: 0.8rem;
    word-break: break-all;
  }

  .warn {
    margin: 0;
    font-size: 0.82rem;
  }

  @media (max-width: 1100px) {
    .grid {
      grid-template-columns: 1fr;
    }
    iframe {
      min-height: 24rem;
    }
  }
</style>
