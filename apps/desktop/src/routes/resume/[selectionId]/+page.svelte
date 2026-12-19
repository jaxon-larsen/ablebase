<script lang="ts">
  import OutlineEditor from "$lib/components/OutlineEditor.svelte";
  let outline = $state<OutlineEditor>();
  const pending = $derived(outline?.hasPendingChanges() ?? false);
  let revision=$state(0);
  let modern=$state(false);
  import { page } from "$app/stores";
  import { save as saveDialog } from "@tauri-apps/plugin-dialog";
  import ResumeEvidence from "$lib/components/ResumeEvidence.svelte";
  import ResumeOptions from "$lib/components/ResumeOptions.svelte";
  import ResumeReview from "$lib/components/ResumeReview.svelte";
  import ResumeTextEditor from "$lib/components/ResumeTextEditor.svelte";
  import WordPreview from "$lib/components/WordPreview.svelte";
  import {
    api,
    FILE_KIND_LABELS,
    pdfAssetUrl,
    previewDocx,
    renderSelection,
    resumeTitle,
    saveResume,
    type DocxPreview,
    type DocumentBlock,
    type EvidencePatch,
    type Job,
    type OmittedSkill,
    type RenderResult,
    type ResumeFileKind,
    type ResumeSelection,
    type ValidateResult,
  } from "$lib/api";
  import { slugify } from "$lib/slug";

  let selectionId = $derived($page.params.selectionId ?? "");
  let result = $state<RenderResult | null>(null);
  let word = $state<DocxPreview | null>(null);
  let loadedSelectionId = $state("");
  let fileKind = $state<ResumeFileKind>("pdf");
  let saveMenuOpen = $state(false);
  let title = $state("Resume");
  let editTarget = $state<DocumentBlock | null>(null);
  let rendering = $state(true);
  let exporting = $state(false);
  let error = $state("");
  let renderError = $state("");
  let status = $state("");
  let evidenceNotice = $state("");
  let buildWarnings = $state<string[]>([]);
  let omittedSkills = $state<OmittedSkill[]>([]);
  let ruleIssues = $state<string[]>([]);
  let pdfUrl = $state("");
  let showEvidence = $state(false);
  let showReview = $state(false);
  let showOptions = $state(false);
  let previewViewport = $state<HTMLDivElement | null>(null);

  $effect(() => {
    const el = previewViewport;
    if (!el) return;
    el.addEventListener("click", handlePreviewClick);
    return () => el.removeEventListener("click", handlePreviewClick);
  });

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

  const safeSvg = $derived(result?.svg ? sanitizeSvg(result.svg) : "");
  const otherFileKind = $derived<ResumeFileKind>(fileKind === "pdf" ? "docx" : "pdf");
  const documentMap = $derived(word?.document_map ?? result?.document_map);
  const renderedIds = $derived(documentMap ? new Set(documentMap.map((block) => block.id)) : null);
  // Bullet wording can also update the library. Composite lines use the field editor.
  const editableBlocks = $derived(Array.from(new Map(documentMap?.filter(({kind,id})=>
    modern ? kind==="bullet" && id.includes(":") : kind==="bullet"||kind==="entity"||kind==="skill"
  ).map(block=>[block.id,block])).values()));

  async function loadTitle(selection: ResumeSelection) {
    title = resumeTitle(selection, undefined);
    const job = await api<Job>("job.get", { id: selection.job_id }).catch(() => undefined);
    title = resumeTitle(selection, job);
  }

  async function load(targetId = selectionId) {
    if (!targetId) return;
    rendering = true;
    renderError = "";
    error = "";
    status = "";
    try {
      const info=await api<{warnings:string[];report:{warnings?:string[];omitted_required_skills?:OmittedSkill[]}|null;selection:ResumeSelection}>("review.get",{id:targetId});
      if (loadedSelectionId !== targetId) {
        result = null;
        word = null;
        pdfUrl = "";
        editTarget = null;
        showEvidence = false;
        const selection = info.selection;
        fileKind = selection.presentation.file_kind ?? "pdf";
        modern=!!(selection.presentation as {outline?:unknown}).outline;
        loadedSelectionId = targetId;
        void loadTitle(selection);
      }
      buildWarnings=Array.from(new Set([...info.warnings,...(info.report?.warnings??[])]));
      omittedSkills=info.report?.omitted_required_skills??[];
      try {
        const validation = await api<ValidateResult>("validate", { selection_id: targetId });
        ruleIssues = [...validation.errors, ...validation.warnings].map((issue) => issue.message);
      } catch (e) {
        ruleIssues = [];
        error = String(e);
      }
      modern=!!(info.selection.presentation as {outline?:unknown}).outline;
      evidenceNotice="";
      revision++;
      if (fileKind === "docx") {
        const preview = await previewDocx(targetId);
        word = preview;
        return preview.document_map;
      }
      const pdf = await renderSelection(targetId);
      pdfUrl = pdfAssetUrl(pdf.pdf_path) + "?t=" + Date.now();
      result = pdf;
      if (!evidenceNotice) {
        if (pdf.overflow_pages && pdf.overflow_pages > 0) {
          evidenceNotice = `Resume overflows target by ${pdf.overflow_pages} ${pdf.overflow_pages === 1 ? "page" : "pages"}. Use Fit to target or edit the outline.`;
        } else if (pdf.trimmed && pdf.trimmed.length > 0) {
          evidenceNotice = `Trimmed ${pdf.trimmed.length} lower-priority ${pdf.trimmed.length === 1 ? "item" : "items"} to fit the page target.`;
        }
      }
      return pdf.document_map;
    } catch (e) {
      renderError = String(e);
    } finally {
      rendering = false;
    }
  }

  $effect(() => {
    const id = selectionId;
    if (id && id !== loadedSelectionId) {
      void load(id);
    }
  });

  async function applyEvidence(patch: EvidencePatch) {
    const retainedBullets = documentMap
      ?.filter((block) => block.kind === "bullet" && !patch.exclude.includes(block.id))
      .map((block) => block.id) ?? [];
    await api("selection.apply_evidence", {
      id: selectionId,
      ...patch,
    });
    showEvidence = false;
    evidenceNotice = "";
    const blocks = await load();
    if (!blocks) return;

    const visible = new Set(blocks.map((block) => block.id));
    const expected = [...retainedBullets, ...Object.values(patch.include).flat()];
    if (expected.some((id) => !visible.has(id))) {
      const missingNotice = "Some selected evidence is missing from the preview. Review your selection.";
      evidenceNotice = evidenceNotice ? `${missingNotice} ${evidenceNotice}` : missingNotice;
    }
  }

  async function saveText(block: DocumentBlock, text: string, library: boolean) {
    await api("resume.edit", {
      selection_id: selectionId,
      target: block.id,
      scope: library ? "library" : "once",
      text,
      confirm_library: library,
    });
    editTarget = null;
    evidenceNotice = "";
    await load();
  }

  async function exportResume(kind: ResumeFileKind) {
    if (!documentMap || pending || rendering || renderError || exporting) return;
    saveMenuOpen = false;
    exporting = true;
    error = "";
    status = "";
    try {
      const path = await saveDialog({
        defaultPath: slugify(title) + "." + kind,
        filters: [{ name: FILE_KIND_LABELS[kind], extensions: [kind] }],
      });
      if (!path) return;
      const extension = "." + kind;
      if (!path.toLowerCase().endsWith(extension)) {
        error = "Choose a filename ending in " + extension + ".";
        return;
      }
      const report = await saveResume(selectionId, path, kind);
      if (!report) {
        status = fileKind === "pdf"
          ? "Word document saved. Word may use more pages than the PDF preview."
          : "Word document saved.";
        return;
      }

      const pages = report.page_count;
      const omitted = report.trimmed.length;
      const overflow = report.overflow_pages;
      status = `PDF saved (${pages} ${pages === 1 ? "page" : "pages"}).`;
      if (omitted > 0) {
        status += ` Omitted ${omitted} ${omitted === 1 ? "item" : "items"} during export.`;
      }
      if (overflow > 0) {
        status += ` Exceeds the page target by ${overflow} ${overflow === 1 ? "page" : "pages"}.`;
      }
    } catch (e) {
      error = String(e);
    } finally {
      exporting = false;
    }
  }

  function handlePreviewClick(event: MouseEvent) {
    const target = event.target as Element | null;
    const anchor = target?.closest("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") || anchor.getAttribute("xlink:href") || "";
    if (!href.startsWith("block:")) return;

    event.preventDefault();
    event.stopPropagation();
    openTextEditor(href.slice(6));
  }

  function openTextEditor(id: string) {
    if (!rendering && !exporting && !renderError) {
      if (pending) return;
      error = "";
      editTarget = editableBlocks.find((block) => block.id === id) ?? null;
      if (!editTarget && modern) {
        const block = documentMap?.find(b => b.id === id);
        if (block) void outline?.editBlock(block);
      }
    }
  }
</script>

<section class="editor">
  <header class="head">
    <div>
      <a class="back" href="/build">← Saved resumes</a>
      <h1>{title}</h1>
    </div>
    <div class="actions">
      <button type="button" disabled={rendering || exporting} onclick={() => (showReview = true)}>
        Review
      </button>
      <button type="button" disabled={pending || rendering || exporting} onclick={() => (showOptions = true)}>
        Draft options
      </button>
      {#if !modern}<button type="button" disabled={rendering || exporting} onclick={() => (showEvidence = true)}>
        Choose evidence
      </button>{/if}
      {#if documentMap && !pending && !rendering && !exporting && !renderError}
        <details class="save-menu" bind:open={saveMenuOpen}>
          <summary>Save as…</summary>
          <div class="file-options">
            <button type="button" onclick={() => exportResume(fileKind)}>{FILE_KIND_LABELS[fileKind]}</button>
            <button type="button" onclick={() => exportResume(otherFileKind)}>{FILE_KIND_LABELS[otherFileKind]}</button>
          </div>
        </details>
      {:else}
        <button type="button" class="primary" disabled>{exporting ? "Saving…" : "Save as…"}</button>
      {/if}
    </div>
  </header>

  {#if buildWarnings.length || omittedSkills.length || ruleIssues.length}
    <div class="warn" role="alert">
      <strong>Review before exporting</strong>
      <ul>
        {#each buildWarnings as warning (warning)}<li>{warning}</li>{/each}
        {#each omittedSkills as skill (skill.id)}<li>Omitted required skill: {skill.name} ({skill.reason})</li>{/each}
        {#each ruleIssues as issue (issue)}<li>{issue}</li>{/each}
      </ul>
    </div>
  {/if}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if status}<p class="muted" role="status">{status}</p>{/if}
  {#if evidenceNotice}<p class="muted" role="status">{evidenceNotice}</p>{/if}

  <div class="workspace">
    <OutlineEditor bind:this={outline} {selectionId} {revision} onSaved={async()=>{await load()}}/>
  <section class="preview" aria-label="Resume preview">
    <div class="preview-bar">
      <span class="muted" role="status">
        {#if rendering}
          Updating preview…
        {:else if word && !renderError}
          Word preview · {word.page_target? "Target "+word.page_target+(word.page_target===1?" page":" pages"):"Unlimited length"} · Word sets page breaks
        {:else if result && !renderError}
          {result.page_count} {result.page_count === 1 ? "page" : "pages"}
        {/if}
      </span>
      {#if pending}
        <span class="muted">Apply changes to update the preview and export.</span>
      {:else if modern}
        <span class="muted">Click a heading, entry or bullet to edit.</span>
      {/if}
      {#if editableBlocks.length && !pending && !renderError}
        <button type="button" disabled={rendering || exporting} onclick={() => openTextEditor(editableBlocks[0].id)}>{modern ? "Edit bullets" : "Edit text"}</button>
      {/if}
    </div>

    {#if renderError}
      <p class="err" role="alert">{renderError}</p>
      <button type="button" onclick={() => load()}>Retry preview</button>
    {:else if word}
      <WordPreview preview={word} onEdit={openTextEditor} disabled={rendering || exporting} />
    {:else if safeSvg}
      <div class="svg-viewport" role="region" aria-label="Interactive resume preview" bind:this={previewViewport}>
        {@html safeSvg}
      </div>
    {:else if pdfUrl}
      <iframe title="Resume preview" src={pdfUrl}></iframe>
    {/if}
  </section>
  </div>
</section>

{#if showEvidence}
  <ResumeEvidence {selectionId} {renderedIds} onApply={applyEvidence} onClose={() => (showEvidence = false)} />
{/if}

{#if showReview}
  <ResumeReview {selectionId} onClose={() => (showReview = false)} />
{/if}

{#if showOptions}
  <ResumeOptions
    {selectionId}
    onSaved={async () => {
      loadedSelectionId = "";
      evidenceNotice = "";
      await load();
    }}
    onClose={() => (showOptions = false)}
  />
{/if}

{#if editTarget}
  <ResumeTextEditor blocks={editableBlocks} initial={editTarget} onSave={saveText} onClose={() => (editTarget = null)} />
{/if}

<style>
 .workspace {display:grid;gap:1rem;grid-template-columns:minmax(18rem, 23rem) minmax(0,1fr);align-items:start}
 @media(max-width:880px){.workspace{grid-template-columns:1fr}}

  .editor {
    display: grid;
    gap: 0.8rem;
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 0.65rem 1rem;
  }

  .head h1 {
    margin: 0.25rem 0 0;
    overflow-wrap: anywhere;
  }

  .actions, .preview-bar {
    display: flex;
    align-items: center;
    gap: 0.55rem;
  }

  .save-menu { position: relative; }
  .save-menu summary {
    cursor: pointer;
    border-radius: 6px;
    background: var(--accent);
    color: white;
    padding: 0.48rem 0.85rem;
  }

  .file-options {
    position: absolute;
    top: calc(100% + 0.25rem);
    right: 0;
    z-index: 2;
    min-width: 10rem;
    padding: 0.25rem;
    display: grid;
    gap: 0.25rem;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--panel);
    box-shadow: 0 4px 12px rgb(28 36 33 / 12%);
  }

  .file-options button { text-align: left; }

  .preview {
    display: grid;
    justify-items: center;
    gap: 0.7rem;
    border-radius: 10px;
    padding: 0.75rem;
    background: var(--paper-2);
  }

  .preview-bar {
    justify-content: space-between;
    width: min(100%, 52rem);
    min-height: 2.4rem;
  }

  .editor p {
    margin: 0;
  }

  .svg-viewport {
    width: min(100%, 52rem);
    display: grid;
    gap: 1rem;
  }

  .svg-viewport :global(svg) {
    display: block;
    width: 100%;
    height: auto;
    background: #fff;
    box-shadow: 0 4px 20px rgb(28 36 33 / 12%);
  }

  .svg-viewport :global(a[href^="block:"]),
  .svg-viewport :global(a[xlink\:href^="block:"]) {
    cursor: pointer;
  }

  .svg-viewport :global(a[href^="block:"]:hover),
  .svg-viewport :global(a[xlink\:href^="block:"]:hover) {
    outline: 2px dashed var(--accent);
    outline-offset: 3px;
  }

  iframe {
    width: min(100%, 52rem);
    min-height: 70vh;
    border: 0;
  }
</style>
