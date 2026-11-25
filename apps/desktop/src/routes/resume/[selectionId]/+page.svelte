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
  let showModal = $state(false);
  let viewMode = $state<"svg" | "pdf">("svg");
  let previewViewport = $state<HTMLDivElement | null>(null);

  $effect(() => {
    const el = previewViewport;
    if (!el) return;
    el.addEventListener("click", handlePreviewClick);
    return () => el.removeEventListener("click", handlePreviewClick);
  });

  function isStructuralBlock(block: DocumentBlock | null): boolean {
    return block?.kind === "section" || block?.kind === "header";
  }

  function sanitizeSingleSvg(raw: string): string {
    if (typeof DOMParser === "undefined") return "";
    const doc = new DOMParser().parseFromString(raw, "image/svg+xml");
    if (doc.querySelector("parsererror")) return "";
    const root = doc.documentElement;
    if (!root || root.tagName.toLowerCase() !== "svg") return "";

    const blockedTags = new Set([
      "script",
      "foreignobject",
      "iframe",
      "object",
      "embed",
      "animate",
      "animatemotion",
      "animatetransform",
      "set",
    ]);

    const walk = (el: Element) => {
      for (const child of Array.from(el.children)) {
        if (blockedTags.has(child.tagName.toLowerCase())) {
          child.remove();
          continue;
        }
        walk(child);
      }
      for (const attr of Array.from(el.attributes)) {
        const name = attr.name.toLowerCase();
        const val = attr.value.trim();
        if (name.startsWith("on")) {
          el.removeAttribute(attr.name);
        } else if (name === "href" || name === "xlink:href") {
          const safe =
            val.startsWith("block:") ||
            val.startsWith("#") ||
            /^https?:\/\//i.test(val) ||
            /^mailto:/i.test(val);
          if (!safe) {
            el.removeAttribute(attr.name);
          }
        } else if (name === "style" && /url\s*\(/i.test(val)) {
          el.removeAttribute(attr.name);
        }
      }
      if (el.tagName.toLowerCase() === "style" && el.textContent) {
        el.textContent = el.textContent
          .replace(/@import[^;]*;?/gi, "")
          .replace(/url\s*\([^)]*\)/gi, "");
      }
      if (el.tagName.toLowerCase() === "use") {
        const href = (el.getAttribute("href") || el.getAttribute("xlink:href") || "").trim();
        if (href && !href.startsWith("#")) {
          el.remove();
        }
      }
    };

    walk(root);
    return new XMLSerializer().serializeToString(root);
  }

  function sanitizeSvg(raw: string): string {
    return raw
      .split("<!-- PAGE_BREAK -->")
      .map((part) => part.trim())
      .filter(Boolean)
      .map(sanitizeSingleSvg)
      .filter(Boolean)
      .join("\n");
  }

  let safeSvg = $derived(result?.svg ? sanitizeSvg(result.svg) : "");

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
    selected = block;
    draft = block.text;
  }

  function handlePreviewClick(e: MouseEvent) {
    const target = e.target as Element | null;
    const anchor = target?.closest("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") || anchor.getAttribute("xlink:href") || "";
    if (href.startsWith("block:")) {
      e.preventDefault();
      e.stopPropagation();
      const blockId = href.slice(6);
      const found = result?.document_map.find((b) => b.id === blockId);
      if (found) {
        pick(found);
        if (!isStructuralBlock(found)) {
          showModal = true;
        }
      }
    }
  }

  async function save() {
    if (!selected || !selectionId) return;
    if (isStructuralBlock(selected)) {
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

  async function saveModal() {
    await save();
    if (!error) {
      showModal = false;
    }
  }

  onMount(load);
</script>

{#snippet editForm(block: DocumentBlock, rows?: number)}
  <label>
    <span>Scope</span>
    <select bind:value={scope}>
      <option value="once">Once (this resume only)</option>
      <option value="library">Library (update permanent evidence)</option>
    </select>
  </label>
  {#if scope === "library" && block.kind === "entity"}
    <p class="muted warn">
      Library scope writes the primary field only (title / name / institution), not the full map
      line.
    </p>
  {/if}
  <label>
    <span>Text</span>
    <textarea {rows} bind:value={draft}></textarea>
  </label>
{/snippet}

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
      <div class="preview-head">
        <h2>Resume preview</h2>
        {#if result?.svg}
          <div class="view-toggles">
            <button
              type="button"
              class="pill"
              class:active={viewMode === "svg"}
              onclick={() => (viewMode = "svg")}
            >
              Interactive (Click to edit)
            </button>
            <button
              type="button"
              class="pill"
              class:active={viewMode === "pdf"}
              onclick={() => (viewMode = "pdf")}
            >
              PDF Viewer
            </button>
          </div>
        {/if}
      </div>

      {#if viewMode === "svg" && safeSvg}
        <div
          class="svg-viewport"
          role="region"
          aria-label="Interactive resume preview"
          bind:this={previewViewport}
        >
          {@html safeSvg}
        </div>
      {:else if pdfUrl}
        <iframe title="Resume PDF" src={pdfUrl}></iframe>
      {:else}
        <p class="muted">Waiting for render…</p>
      {/if}
    </div>

    <aside class="edit">
      <h2>Edit</h2>
      {#if !selected}
        <p class="muted">Select a block from the outline.</p>
      {:else if isStructuralBlock(selected)}
        <p class="target muted">{selected.id}</p>
        <p class="muted">Sections and headers are structural — pick a bullet, skill, or entity to edit.</p>
      {:else}
        <p class="target muted">{selected.id}</p>
        {@render editForm(selected)}
        <button class="primary" type="button" disabled={busy} onclick={save}>
          Save &amp; recompile
        </button>
      {/if}
    </aside>
  </div>
</section>

{#if showModal && selected && !isStructuralBlock(selected)}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={() => (showModal = false)}
    onkeydown={(e) => {
      if (e.key === "Escape") showModal = false;
    }}
  >
    <div
      class="modal"
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
    >
      <div class="modal-head">
        <h3>Edit {selected.kind}</h3>
        <button class="close" type="button" onclick={() => (showModal = false)}>✕</button>
      </div>
      <p class="target muted">{selected.id}</p>
      {@render editForm(selected, 4)}
      <div class="modal-actions">
        <button type="button" onclick={() => (showModal = false)}>Cancel</button>
        <button class="primary" type="button" disabled={busy} onclick={saveModal}>
          {busy ? "Recompiling…" : "Save & recompile"}
        </button>
      </div>
    </div>
  </div>
{/if}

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

  .preview-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .preview-head h2 {
    margin: 0;
  }

  .view-toggles {
    display: flex;
    gap: 0.4rem;
  }

  .pill {
    font-size: 0.78rem;
    padding: 0.25rem 0.65rem;
    border-radius: 999px;
    background: transparent;
    border: 1px solid var(--line);
    cursor: pointer;
    color: var(--ink-muted);
  }

  .pill.active {
    background: var(--paper-2);
    color: var(--ink);
    font-weight: 600;
    border-color: var(--ink-muted);
  }

  .svg-viewport {
    background: #ffffff;
    border-radius: 8px;
    padding: 1rem;
    overflow: auto;
    flex: 1;
    min-height: 32rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    border: 1px solid var(--line);
  }

  .svg-viewport :global(svg) {
    max-width: 100%;
    height: auto;
    box-shadow: 0 4px 20px rgba(0, 0, 0, 0.12);
  }

  .svg-viewport :global(a[href^="block:"]),
  .svg-viewport :global(a[xlink\:href^="block:"]) {
    cursor: pointer;
    transition: outline 0.12s ease;
  }

  .svg-viewport :global(a[href^="block:"]:hover),
  .svg-viewport :global(a[xlink\:href^="block:"]:hover) {
    outline: 2px dashed #0b57d0 !important;
    outline-offset: 3px;
    border-radius: 3px;
    background: rgba(11, 87, 208, 0.08);
  }

  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 1000;
    backdrop-filter: blur(2px);
  }

  .modal {
    background: var(--panel, #1e1e1e);
    border: 1px solid var(--line, #333);
    border-radius: 12px;
    width: 90%;
    max-width: 32rem;
    padding: 1.5rem;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.4);
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .modal-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .modal-head h3 {
    margin: 0;
    font-size: 1.15rem;
    text-transform: capitalize;
  }

  .modal-head .close {
    background: none;
    border: none;
    font-size: 1.2rem;
    cursor: pointer;
    color: var(--ink-muted, #888);
  }

  .modal label {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-weight: 600;
    font-size: 0.9rem;
  }

  .modal label span {
    color: var(--ink-muted);
  }

  .modal textarea {
    min-height: 6rem;
    font-family: inherit;
    font-size: 0.95rem;
    line-height: 1.4;
    padding: 0.5rem;
  }

  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.75rem;
    margin-top: 0.5rem;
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
