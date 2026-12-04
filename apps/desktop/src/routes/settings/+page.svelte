<script lang="ts">
  import { onMount } from "svelte";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import {
    EMBEDDING_MODELS,
    embedPreflight,
    embedStatus,
    exportLibraryJson,
    exportLibraryZip,
    getSettings,
    importLibraryZip,
    saveSettings,
    type EmbedderInfo,
    type LibrarySettings,
    type PaperSize,
  } from "$lib/api";

  const archiveFilters = [{ name: "Ablebase backup", extensions: ["zip"] }];
  let settings = $state<LibrarySettings | null>(null);
  let paperSize = $derived<PaperSize | null>(settings?.render.paper_size ?? null);
  let busy = $state(false);
  let error = $state("");
  let status = $state("");

  let embedModel = $state("");
  let embedWeight = $state(0);
  let sparseBlend = $state(0);
  let lexicalFit = $state(1);
  let minSkills = $state(1);
  let maxSkills = $state<number | null>(null);
  let requireEvidence = $state(false);
  let modelInfo = $state<EmbedderInfo | null>(null);

  const modelOptions = $derived(
    embedModel && !(EMBEDDING_MODELS as readonly string[]).includes(embedModel)
      ? [embedModel, ...EMBEDDING_MODELS]
      : [...EMBEDDING_MODELS],
  );

  function syncRanking(s: LibrarySettings) {
    embedModel = s.scoring.embedding_model;
    embedWeight = s.scoring.embed_weight_pct;
    sparseBlend = s.scoring.sparse_blend_pct;
    lexicalFit = s.scoring.lexical_fit_threshold;
    minSkills = s.presentation.min_skills;
    maxSkills = s.presentation.max_skills ?? null;
    requireEvidence = s.rules.require_evidence;
  }

  async function refreshModelStatus() {
    try {
      modelInfo = await embedStatus();
    } catch (e) {
      modelInfo = null;
      error = String(e);
    }
  }

  function clampPct(value: number): number {
    return Number.isFinite(value) ? Math.min(100, Math.max(0, Math.round(value))) : 0;
  }

  async function saveRanking() {
    if (!settings) return;
    const max = maxSkills == null || String(maxSkills).trim() === "" ? null : Math.round(Number(maxSkills));
    const min = Math.max(1, Math.round(Number(minSkills) || 1));
    if (max !== null && (!Number.isFinite(max) || max < min)) {
      error = "Max skills must be empty or at least the minimum.";
      return;
    }
    const fit = Math.round(Number(lexicalFit));
    if (!Number.isFinite(fit) || fit < 0 || fit > 40) {
      error = "Lexical fit threshold must be a whole number from 0 to 40.";
      return;
    }
    busy = true;
    error = "";
    status = "";
    const draft: LibrarySettings = {
      ...settings,
      scoring: {
        ...settings.scoring,
        embedding_model: embedModel,
        embed_weight_pct: clampPct(embedWeight),
        sparse_blend_pct: clampPct(sparseBlend),
        lexical_fit_threshold: fit,
      },
      presentation: { ...settings.presentation, min_skills: min, max_skills: max },
      rules: { ...settings.rules, require_evidence: requireEvidence },
    };
    try {
      settings = await saveSettings(draft);
      syncRanking(settings);
      status = "Ranking settings saved.";
      await refreshModelStatus();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function checkModel() {
    busy = true;
    error = "";
    status = "";
    try {
      modelInfo = await embedPreflight();
      status = modelInfo.ready ? "Model is ready." : "Model is not ready.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function load() {
    busy = true;
    error = "";
    try {
      settings = await getSettings();
      syncRanking(settings);
      await refreshModelStatus();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function savePaper(next: PaperSize) {
    if (!settings) return;
    const previous = settings;
    busy = true;
    error = "";
    status = "";
    const draft: LibrarySettings = {
      ...settings,
      render: { ...settings.render, paper_size: next },
    };
    settings = draft;
    try {
      settings = await saveSettings(draft);
      status = "Paper size saved.";
    } catch (e) {
      settings = previous;
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function backUp() {
    busy = true;
    error = "";
    status = "";
    try {
      const path = await saveDialog({ filters: archiveFilters, defaultPath: "ablebase-backup.zip" });
      if (!path) return;
      await exportLibraryZip(path, true);
      status = "Library backup saved.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function exportLibrary() {
    busy = true;
    error = "";
    status = "";
    try {
      const path = await saveDialog({
        filters: [{ name: "Portfolio JSON", extensions: ["json"] }],
        defaultPath: "ablebase.json",
      });
      if (!path) return;
      await exportLibraryJson(path);
      status = "Portfolio data exported.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function restore() {
    busy = true;
    error = "";
    status = "";
    try {
      const archive = await openDialog({ filters: archiveFilters, multiple: false });
      if (!archive || Array.isArray(archive)) return;
      if (!confirm("Restore this backup? It will replace the current library, saved resumes, and settings.")) return;
      await importLibraryZip(archive, "replace", true);
      settings = await getSettings();
      syncRanking(settings);
      await refreshModelStatus();
      status = "Library restored.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  onMount(load);
</script>

<section class="settings">
  <h1>Settings</h1>

  <section class="panel" aria-labelledby="layout-heading">
    <h2 id="layout-heading">Resume defaults</h2>
    {#if paperSize !== null}
      <label>
        <span>Paper size</span>
        <select bind:value={() => paperSize ?? "us-letter", (next: PaperSize) => void savePaper(next)} disabled={busy}>
          <option value="us-letter">US Letter</option>
          <option value="a4">A4</option>
        </select>
      </label>
    {:else if busy}
      <p class="muted" role="status">Loading settings…</p>
    {:else}
      <button type="button" onclick={load}>Retry</button>
    {/if}
  </section>

  <section class="panel" aria-labelledby="ranking-heading">
    <h2 id="ranking-heading">Ranking</h2>
    {#if settings}
      <p class="muted" role="status">
        {#if modelInfo === null}
          Model status unavailable.
        {:else if modelInfo.ready}
          Model ready: {modelInfo.model_id}
        {:else}
          Model not ready: {modelInfo.model_id}{modelInfo.error ? ` — ${modelInfo.error}` : ""}
        {/if}
      </p>
      <form
        class="ranking"
        onsubmit={(event) => {
          event.preventDefault();
          void saveRanking();
        }}
      >
        <label>
          <span>Embedding model</span>
          <select bind:value={embedModel} disabled={busy}>
            {#each modelOptions as model (model)}
              <option value={model}>{model}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>Embedding weight (%)</span>
          <input type="number" min="0" max="100" step="1" bind:value={embedWeight} disabled={busy} />
        </label>
        <label>
          <span>Sparse blend (%)</span>
          <input type="number" min="0" max="100" step="1" bind:value={sparseBlend} disabled={busy} />
        </label>
        <label title="Minimum weight of job-named skills to tailor ranking; below it, the resume uses general ranking. 0 turns the check off.">
          <span>Lexical fit threshold (0–40)</span>
          <input type="number" min="0" max="40" step="1" bind:value={lexicalFit} disabled={busy} />
        </label>
        <label>
          <span>Min skills</span>
          <input type="number" min="1" step="1" bind:value={minSkills} disabled={busy} />
        </label>
        <label>
          <span>Max skills (optional)</span>
          <input type="number" min="1" step="1" bind:value={maxSkills} disabled={busy} placeholder="No limit" />
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={requireEvidence} disabled={busy} />
          <span>Require evidence for skills</span>
        </label>
        <div class="actions wide">
          <button type="submit" disabled={busy}>Save ranking</button>
          <button type="button" disabled={busy} onclick={checkModel}>Check model</button>
        </div>
      </form>
    {:else if busy}
      <p class="muted" role="status">Loading settings…</p>
    {/if}
  </section>

  <section class="panel" aria-labelledby="portfolio-heading">
    <h2 id="portfolio-heading">Portfolio data</h2>
    <p class="muted">Save a JSON file with the evidence visible on your portfolio.</p>
    <button type="button" disabled={busy} onclick={exportLibrary}>Export library…</button>
  </section>

  <section class="panel" aria-labelledby="backup-heading">
    <h2 id="backup-heading">Library backup</h2>
    <p class="muted">A backup includes your evidence, saved resumes, and library settings.</p>
    <div class="actions">
      <button type="button" disabled={busy} onclick={backUp}>Back up library…</button>
      <button type="button" disabled={busy} onclick={restore}>Restore backup…</button>
    </div>
  </section>

  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if status}<p class="muted" role="status">{status}</p>{/if}
</section>

<style>
  .settings {
    display: grid;
    gap: 1rem;
    max-width: 42rem;
  }

  .panel {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 1rem 1.15rem;
    box-shadow: var(--shadow);
  }

  label {
    display: grid;
    gap: 0.35rem;
    max-width: 13rem;
    margin-top: 0.65rem;
  }

  .ranking {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
    gap: 0.25rem 0.85rem;
  }

  .ranking label {
    max-width: none;
  }

  .ranking .wide {
    grid-column: 1 / -1;
  }

  .ranking .check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    grid-column: 1 / -1;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  p {
    margin: 0.5rem 0 0.8rem;
  }
</style>
