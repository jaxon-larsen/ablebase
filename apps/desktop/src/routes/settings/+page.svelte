<script lang="ts">
  import { onMount } from "svelte";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { exportLibraryJson, exportLibraryZip, getSettings, importLibraryZip, saveSettings, type LibrarySettings, type PaperSize } from "$lib/api";

  const archiveFilters = [{ name: "Ablebase backup", extensions: ["zip"] }];
  let settings = $state<LibrarySettings | null>(null);
  let paperSize = $derived<PaperSize | null>(settings?.render.paper_size ?? null);
  let busy = $state(false);
  let error = $state("");
  let status = $state("");

  async function load() {
    busy = true;
    error = "";
    try {
      settings = await getSettings();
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

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.55rem;
  }

  p {
    margin: 0.5rem 0 0.8rem;
  }
</style>
