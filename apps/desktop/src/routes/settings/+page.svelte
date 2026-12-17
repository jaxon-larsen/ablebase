<script lang="ts">
  import { onMount } from "svelte";
  import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import {
    api,
    embedDelete,
    embedDisable,
    embedEnable,
    embedPreflight,
    embedStatus,
    exportLibraryJson,
    exportLibraryZip,
    getSettings,
    importLibraryZip,
    saveSettings,
    type Density,
    type EmbedderInfo,
    type FontPreset,
    type LibraryRevision,
    type LibrarySettings,
    type MlTier,
    type PaperSize,
  } from "$lib/api";
  import {
    checkForUpdates,
    installAndRestart,
    loadUpdaterMeta,
    updaterState,
  } from "$lib/updater.svelte";

  const DEFAULT_SECTION_TITLES: Record<string, string> = {
    education: "Education",
    skills: "Technical Skills",
    experience: "Work Experience",
    projects: "Selected Projects",
    publications: "Publications",
    classes: "Relevant Coursework",
    certifications: "Certifications",
    awards: "Awards",
  };

  const archiveFilters = [{ name: "Ablebase backup", extensions: ["zip"] }];
  let settings = $state<LibrarySettings | null>(null);
  let paperSize = $derived<PaperSize | null>(settings?.render.paper_size ?? null);
  let busy = $state(false);
  let error = $state("");
  let status = $state("");

  let densityDefault = $state<Density>("standard");
  let fontPreset = $state<FontPreset>("sans");
  let accentColor = $state("#0B57D0");
  let showGpa = $state(true);
  let showProjectType = $state(false);
  let sectionOrder = $state<string[]>([]);
  let sectionTitles = $state<Record<string, string>>({});

  let embedWeight = $state(0);
  let sparseBlend = $state(0);
  let lexicalFit = $state(1);
  let minSkills = $state(1);
  let maxSkills = $state<number | null>(null);
  let requireEvidence = $state(false);
  let maxSkillsPerHeading = $state<number | null>(null);
  let minCourseNumber = $state<number | null>(null);
  let detectDuplicateSkills = $state(false);
  let umbrellaCloudsText = $state("");
  let maxUmbrellaSkills = $state(3);
  let enforceRules = $state(false);
  let modelInfo = $state<EmbedderInfo | null>(null);
  let modelActionPending = $state(false);
  let preparingModel = $state(false);
  let preparationQueued = false;
  let preparationError = $state("");
  let preparationId = 0;
  let statusRequest = 0;
  let revisions = $state<LibraryRevision[]>([]);

  const selectedTier = $derived<MlTier>(modelInfo?.saved_tier ?? "off");

  /** Reload every panel from saved settings (initial load, revert, restore). */
  function syncRanking(s: LibrarySettings) {
    syncDefaults(s);
    syncRules(s);
  }

  /** Reload only the Resume defaults panel, so unsaved edits elsewhere survive its save. */
  function syncDefaults(s: LibrarySettings) {
    densityDefault = s.render.density;
    fontPreset = s.render.font_preset;
    accentColor = s.render.accent_color;
    showGpa = s.presentation.show_gpa;
    showProjectType = s.presentation.show_project_type;
    sectionOrder = [...s.presentation.section_order];
    // Keep titles for sections outside the default 8 so saving does not drop them.
    const titleKeys = new Set([
      ...Object.keys(DEFAULT_SECTION_TITLES),
      ...s.presentation.section_order,
      ...Object.keys(s.presentation.section_titles ?? {}),
    ]);
    sectionTitles = Object.fromEntries(
      [...titleKeys].map((sec) => [sec, s.presentation.section_titles?.[sec] ?? ""]),
    );
  }

  /** Reload only the Ranking & rules panel, so unsaved edits elsewhere survive its save. */
  function syncRules(s: LibrarySettings) {
    embedWeight = s.scoring.embed_weight_pct;
    sparseBlend = s.scoring.sparse_blend_pct;
    lexicalFit = s.scoring.lexical_fit_threshold;
    minSkills = s.presentation.min_skills;
    maxSkills = s.presentation.max_skills ?? null;
    requireEvidence = s.rules.require_evidence;
    maxSkillsPerHeading = s.rules.max_skills_per_heading ?? null;
    minCourseNumber = s.rules.min_course_number ?? null;
    detectDuplicateSkills = s.rules.detect_duplicate_skills;
    umbrellaCloudsText = (s.rules.umbrella_clouds ?? []).join(", ");
    maxUmbrellaSkills = s.rules.max_umbrella_skills;
    enforceRules = s.rules.enforce_rules;
  }

  async function refreshRevisions() {
    try {
      const res = await api<{ items: LibraryRevision[] }>("revision.list", { limit: 20 });
      revisions = res.items ?? [];
    } catch {
      revisions = [];
    }
  }

  async function refreshModelStatus() {
    const request = ++statusRequest;
    try {
      const info = await embedStatus();
      if (request === statusRequest) modelInfo = info;
    } catch (e) {
      if (request === statusRequest) {
        modelInfo = null;
        error = String(e);
      }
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
    const perHeading = maxSkillsPerHeading == null || String(maxSkillsPerHeading).trim() === ""
      ? null
      : Math.round(Number(maxSkillsPerHeading));
    if (perHeading !== null && (!Number.isFinite(perHeading) || perHeading < 1)) {
      error = "Max skills per heading must be empty or at least 1.";
      return;
    }
    const minCourse = minCourseNumber == null || String(minCourseNumber).trim() === ""
      ? null
      : Math.round(Number(minCourseNumber));
    if (minCourse !== null && (!Number.isFinite(minCourse) || minCourse < 0)) {
      error = "Minimum course number must be empty or a whole number of 0 or more.";
      return;
    }
    const umbrellaCap = Math.max(0, Math.round(Number(maxUmbrellaSkills) || 0));
    const umbrellaClouds = umbrellaCloudsText
      .split(",")
      .map((s) => s.trim().toLowerCase())
      .filter(Boolean);

    busy = true;
    error = "";
    status = "";
    const draft: LibrarySettings = {
      ...settings,
      scoring: {
        ...settings.scoring,
        embed_weight_pct: clampPct(embedWeight),
        sparse_blend_pct: clampPct(sparseBlend),
        lexical_fit_threshold: fit,
      },
      presentation: { ...settings.presentation, min_skills: min, max_skills: max },
      rules: {
        ...settings.rules,
        require_evidence: requireEvidence,
        max_skills_per_heading: perHeading,
        min_course_number: minCourse,
        detect_duplicate_skills: detectDuplicateSkills,
        umbrella_clouds: umbrellaClouds,
        max_umbrella_skills: umbrellaCap,
        enforce_rules: enforceRules,
      },
    };
    try {
      settings = await saveSettings(draft);
      syncRules(settings);
      status = "Ranking settings saved.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function prepareModel(tier?: MlTier) {
    const target = tier ?? modelInfo?.tier;
    if (!target || target === "off") return;
    if (preparingModel) {
      preparationQueued = true;
      return;
    }
    const id = ++preparationId;
    preparingModel = true;
    preparationError = "";
    try {
      modelInfo = await embedPreflight(target);
    } catch (e) {
      if (id === preparationId) preparationError = String(e);
    } finally {
      preparingModel = false;
      const queued = preparationQueued;
      preparationQueued = false;
      if (queued && !modelActionPending && modelInfo?.enabled) {
        void prepareModel(modelInfo.tier);
      } else if (!modelActionPending) {
        await refreshModelStatus();
      }
    }
  }

  async function selectMlTier(tier: MlTier, select?: HTMLSelectElement) {
    if (!modelInfo || modelActionPending || tier === selectedTier) return;
    modelActionPending = true;
    ++statusRequest;
    if (tier === "off") {
      ++preparationId;
      preparationQueued = false;
    }
    preparationError = "";
    error = "";
    try {
      modelInfo = await (tier === "off" ? embedDisable() : embedEnable(tier));
    } catch (e) {
      if (select) select.value = selectedTier;
      error = String(e);
      return;
    } finally {
      modelActionPending = false;
    }
    if (tier !== "off" && !modelInfo.ready) void prepareModel(tier);
  }

  async function downloadLightweightNow() {
    if (!modelInfo || modelActionPending) return;
    if (selectedTier !== "lightweight") {
      await selectMlTier("lightweight");
    } else {
      await prepareModel("lightweight");
    }
  }

  async function deleteDownloadedModels() {
    modelActionPending = true;
    ++statusRequest;
    error = "";
    try {
      modelInfo = await embedDelete();
      status = "Downloaded model files deleted.";
    } catch (e) {
      error = String(e);
    } finally {
      modelActionPending = false;
      await refreshModelStatus();
    }
  }

  async function load() {
    busy = true;
    error = "";
    try {
      settings = await getSettings();
      syncRanking(settings);
      await Promise.all([refreshModelStatus(), refreshRevisions()]);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function moveSection(index: number, delta: -1 | 1) {
    const nextIdx = index + delta;
    if (nextIdx < 0 || nextIdx >= sectionOrder.length) return;
    const copy = [...sectionOrder];
    const [item] = copy.splice(index, 1);
    copy.splice(nextIdx, 0, item);
    sectionOrder = copy;
  }

  async function saveDefaults() {
    if (!settings) return;
    const hex = accentColor.trim();
    if (!/^#[0-9a-fA-F]{6}$/.test(hex)) {
      error = "Accent color must be a 6-digit hex color like #0B57D0.";
      return;
    }
    const nextTitles: Record<string, string> = {};
    for (const [sec, title] of Object.entries(sectionTitles)) {
      const trimmed = title.trim();
      if (trimmed) nextTitles[sec] = trimmed;
    }
    busy = true;
    error = "";
    status = "";
    const draft: LibrarySettings = {
      ...settings,
      render: {
        ...settings.render,
        density: densityDefault,
        font_preset: fontPreset,
        accent_color: hex,
      },
      presentation: {
        ...settings.presentation,
        show_gpa: showGpa,
        show_project_type: showProjectType,
        section_order: [...sectionOrder],
        section_titles: nextTitles,
      },
    };
    try {
      settings = await saveSettings(draft);
      syncDefaults(settings);
      status = "Resume defaults saved.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function revertRevision(rev: LibraryRevision) {
    const ok = await ask(`Revert ${rev.action} on ${rev.target_id}?`, {
      title: "Revert library change",
      kind: "warning",
    });
    if (!ok) return;
    busy = true;
    error = "";
    status = "";
    try {
      await api("revision.revert", { id: rev.id });
      settings = await getSettings();
      syncRanking(settings);
      await refreshRevisions();
      status = `Reverted change #${rev.id} on ${rev.target_id}.`;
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
      const ok = await ask("Restore this backup? It will replace the current library, saved resumes, and settings.", {
        title: "Restore backup",
        kind: "warning",
      });
      if (!ok) return;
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

  onMount(() => {
    void load();
    void loadUpdaterMeta();
  });
</script>

<section class="settings">
  <h1>Settings</h1>

  <section class="panel" aria-labelledby="layout-heading">
    <h2 id="layout-heading">Resume defaults</h2>
    {#if paperSize !== null}
      <div class="ranking">
        <label>
          <span>Paper size</span>
          <select bind:value={() => paperSize ?? "us-letter", (next: PaperSize) => void savePaper(next)} disabled={busy}>
            <option value="us-letter">US Letter</option>
            <option value="a4">A4</option>
          </select>
        </label>
        <label>
          <span>Default density</span>
          <select bind:value={densityDefault} disabled={busy}>
            <option value="compact">Compact</option>
            <option value="standard">Standard</option>
            <option value="spacious">Spacious</option>
          </select>
        </label>
        <label>
          <span>Font style</span>
          <select bind:value={fontPreset} disabled={busy}>
            <option value="sans">Sans-serif (Liberation Sans)</option>
            <option value="serif">Serif (Libertinus Serif)</option>
          </select>
        </label>
        <label>
          <span>Link accent color</span>
          <div class="color-row">
            <input type="color" aria-label="Accent color picker" bind:value={accentColor} disabled={busy} />
            <input type="text" bind:value={accentColor} disabled={busy} placeholder="#0B57D0" />
          </div>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={showGpa} disabled={busy} />
          <span>Show GPA on education entries</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={showProjectType} disabled={busy} />
          <span>Show project type label</span>
        </label>
      </div>

      <details class="sub-panel">
        <summary>Section order &amp; headings</summary>
        <div class="section-list">
          {#each sectionOrder as sec, idx (sec)}
            <div class="section-row">
              <span class="sec-name">{DEFAULT_SECTION_TITLES[sec] ?? sec}</span>
              <input
                type="text"
                bind:value={sectionTitles[sec]}
                placeholder={DEFAULT_SECTION_TITLES[sec] ?? sec}
                disabled={busy}
              />
              <button type="button" disabled={busy || idx === 0} onclick={() => moveSection(idx, -1)}>Up</button>
              <button type="button" disabled={busy || idx === sectionOrder.length - 1} onclick={() => moveSection(idx, 1)}>Down</button>
            </div>
          {/each}
        </div>
      </details>

      <div class="actions">
        <button type="button" class="primary" disabled={busy} onclick={saveDefaults}>
          Save defaults
        </button>
      </div>
    {:else if busy}
      <p class="muted" role="status">Loading settings…</p>
    {:else}
      <button type="button" onclick={load}>Retry</button>
    {/if}
  </section>

  <section class="panel" aria-labelledby="ranking-heading">
    <h2 id="ranking-heading">Ranking</h2>
    {#if settings}
      <div class="ranking">
        <label>
          <span>ML resume-generation tools</span>
          <select
            value={selectedTier}
            disabled={busy || modelActionPending || !modelInfo || modelInfo.override_reason === "ABLEBASE_LEXICAL_ONLY"}
            onchange={(event) => selectMlTier(event.currentTarget.value as MlTier, event.currentTarget)}
          >
            {#if modelInfo}
              {#each modelInfo.available_tiers as option (option.tier)}
                <option value={option.tier} disabled={!option.available}>
                  {option.label}
                </option>
              {/each}
            {:else}
              <option value="off">Off (Lexical + BM25 only)</option>
            {/if}
          </select>
        </label>
      </div>
      <p class="muted" role="status">
        {#if modelInfo === null}
          ML model status unavailable.
        {:else if !modelInfo.enabled}
          {preparingModel
            ? "ML ranking is off. The current download is finishing."
            : "Off: fast local lexical + BM25 ranking with zero downloads."}
        {:else if preparingModel}
          {modelInfo.cached ? "Preparing Lightweight model…" : "Downloading Lightweight model (~40 MB)…"}
        {:else if preparationError}
          {preparationError}
        {:else if modelInfo.ready}
          Ready: {modelInfo.model_id}
        {:else if modelInfo.cached}
          Cached locally: {modelInfo.model_id}
        {:else}
          Download the Lightweight model (~40 MB) to enable local ML reranking.
        {/if}
        {#if modelInfo?.override_reason}
          {" "}({modelInfo.override_reason} active for this session.)
        {/if}
      </p>
      {#if modelInfo}
        <div class="actions">
          {#if !modelInfo.ready && (!modelInfo.enabled || preparationError || !preparingModel)}
            <button
              type="button"
              disabled={busy || modelActionPending || preparingModel || modelInfo.override_reason === "ABLEBASE_LEXICAL_ONLY"}
              onclick={downloadLightweightNow}
            >
              {#if preparationError || (modelInfo.enabled && modelInfo.cached)}
                Retry download
              {:else if modelInfo.enabled}
                Download Lightweight (~40 MB)
              {:else}
                Download &amp; enable ML resume-generation tools (~40 MB)
              {/if}
            </button>
          {/if}
          {#if modelInfo.model_bytes > 0}
            <span class="muted">Downloaded model files ({(modelInfo.model_bytes / 1_000_000).toFixed(1)} MB)</span>
          {/if}
          {#if modelInfo.can_delete && (modelInfo.model_bytes > 0 || preparingModel)}
            <button type="button" disabled={busy || modelActionPending} onclick={deleteDownloadedModels}>
              Remove downloaded models
            </button>
          {/if}
        </div>
      {/if}
      <form
        class="ranking"
        onsubmit={(event) => {
          event.preventDefault();
          void saveRanking();
        }}
      >
        <label>
          <span>ML blend weight (%)</span>
          <input type="number" min="0" max="100" step="1" bind:value={embedWeight} disabled={busy || !modelInfo?.enabled} />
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
        <label>
          <span>Max skills per heading</span>
          <input type="number" min="1" step="1" bind:value={maxSkillsPerHeading} disabled={busy} placeholder="No limit" />
        </label>
        <label>
          <span>Min course number</span>
          <input type="number" min="0" step="100" bind:value={minCourseNumber} disabled={busy} placeholder="All courses" />
        </label>
        <label>
          <span>Max indirect cloud skills</span>
          <input type="number" min="0" step="1" bind:value={maxUmbrellaSkills} disabled={busy} />
        </label>
        <label>
          <span>Cloud umbrellas (comma-separated)</span>
          <input type="text" bind:value={umbrellaCloudsText} disabled={busy} placeholder="aws, azure, gcp" />
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={requireEvidence} disabled={busy} />
          <span>Require evidence links for skills</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={detectDuplicateSkills} disabled={busy} />
          <span>Flag duplicate / overlapping skills</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={enforceRules} disabled={busy} />
          <span>Enforce validation rules strictly</span>
        </label>
        <div class="actions wide">
          <button type="submit" disabled={busy || modelActionPending}>Save ranking &amp; rules</button>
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

  <section class="panel" aria-labelledby="history-heading">
    <div class="row-head">
      <h2 id="history-heading">Library history</h2>
      <button type="button" disabled={busy} onclick={refreshRevisions}>Refresh</button>
    </div>
    {#if revisions.length === 0}
      <p class="muted">No recorded library edits yet.</p>
    {:else}
      <ul class="revisions">
        {#each revisions as rev (rev.id)}
          <li>
            <div>
              <strong>#{rev.id} · {rev.action}</strong>
              <span class="muted"> — {rev.target_id}{rev.field ? ` (${rev.field})` : ""}</span>
            </div>
            <button type="button" disabled={busy} onclick={() => revertRevision(rev)}>Revert</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="panel" aria-labelledby="updates-heading">
    <h2 id="updates-heading">App updates</h2>
    <p class="muted">
      {#if updaterState.appVersion}
        Installed version: v{updaterState.appVersion}
      {:else}
        Desktop updater status
      {/if}
      {#if updaterState.status === "checking"}
        — Checking for updates…
      {:else if updaterState.status === "up-to-date"}
        — Up to date.
      {:else if updaterState.status === "available" && updaterState.availableVersion}
        — v{updaterState.availableVersion} is ready to install.
      {:else if updaterState.status === "downloading"}
        — Downloading ({(updaterState.downloadedBytes / 1_000_000).toFixed(1)}{updaterState.contentLength ? ` / ${(updaterState.contentLength / 1_000_000).toFixed(1)}` : ""} MB)…
      {:else if updaterState.status === "installing"}
        — Installing and restarting…
      {/if}
    </p>
    {#if updaterState.error}
      <p class="err" role="alert">{updaterState.error}</p>
    {/if}
    {#if updaterState.cliNotice}
      <p class="muted" role="status">{updaterState.cliNotice}</p>
    {/if}
    <div class="actions">
      <button
        type="button"
        disabled={busy || updaterState.status === "checking" || updaterState.status === "downloading" || updaterState.status === "installing"}
        onclick={() => void checkForUpdates({ silent: false })}
      >
        Check for updates
      </button>
      {#if updaterState.availableVersion}
        <button
          type="button"
          class="primary"
          disabled={busy || updaterState.status === "downloading" || updaterState.status === "installing"}
          onclick={() => void installAndRestart()}
        >
          Update &amp; restart (v{updaterState.availableVersion})
        </button>
      {/if}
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

  .ranking .check input {
    width: auto;
    accent-color: var(--accent);
  }

  .color-row {
    display: grid;
    grid-template-columns: 3rem 1fr;
    gap: 0.4rem;
    align-items: center;
  }

  .color-row input[type="color"] {
    padding: 0.15rem;
    height: 2.25rem;
  }

  .sub-panel {
    margin: 0.85rem 0;
  }

  .sub-panel summary {
    cursor: pointer;
    font-weight: 600;
  }

  .section-list {
    display: grid;
    gap: 0.4rem;
    margin-top: 0.6rem;
  }

  .section-row {
    display: grid;
    grid-template-columns: 9.5rem 1fr auto auto;
    gap: 0.4rem;
    align-items: center;
  }

  .sec-name {
    font-size: 0.92rem;
    color: var(--ink-muted);
  }

  .row-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.5rem;
  }

  .revisions {
    list-style: none;
    padding: 0;
    margin: 0.5rem 0 0;
    display: grid;
    gap: 0.4rem;
  }

  .revisions li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 0.6rem;
    padding: 0.45rem 0.6rem;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: #fff;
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
