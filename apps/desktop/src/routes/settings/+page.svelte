<script lang="ts">
  import { onMount } from "svelte";
  import { isTauri } from "@tauri-apps/api/core";
  import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
  import {
    applySettingsPreset,
    exportLibraryZip,
    getSettings,
    importLibraryZip,
    saveSettings,
    type Density,
    type FontPreset,
    type LibrarySettings,
    type PaperSize,
  } from "$lib/api";
  import { csvToList, listToCsv } from "$lib/slug";

  const BUILTIN_SECTION_LABELS: Record<string, string> = {
    education: "Education",
    skills: "Technical Skills",
    experience: "Work Experience",
    projects: "Selected Projects",
    publications: "Publications",
    classes: "Relevant Coursework",
    certifications: "Certifications",
    awards: "Awards",
  };

  let settings = $state<LibrarySettings | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state("");
  let status = $state("");

  // Editable form drafts for lists/maps
  let newHeading = $state("");
  let newCategoryKey = $state("");
  let newCategoryTarget = $state("");
  let newAliasFrom = $state("");
  let newAliasTo = $state("");

  let downrankedTagsCsv = $state("");
  let softMarkersCsv = $state("");
  let technicalMarkersCsv = $state("");
  let commonMissingCsv = $state("");
  let boostAutomation = $state(false);

  // Zip export/import UI state
  let exportIncludeJobs = $state(false);
  let importMode = $state<"merge" | "replace">("merge");
  let importOverwriteSettings = $state(false);

  function syncDrafts(s: LibrarySettings) {
    settings = structuredClone(s);
    downrankedTagsCsv = listToCsv(s.scoring.downranked_tags);
    softMarkersCsv = listToCsv(s.scoring.soft_markers);
    technicalMarkersCsv = listToCsv(s.scoring.technical_jd_markers);
    commonMissingCsv = listToCsv(s.scoring.common_missing_terms);
    boostAutomation = s.scoring.boost_rules.includes("automation");
    newCategoryTarget = s.presentation.skill_headings[0] ?? "Other";
  }

  async function load() {
    loading = true;
    error = "";
    try {
      const s = await getSettings();
      syncDrafts(s);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  onMount(load);

  $effect(() => {
    if (!settings) return;
    const headings = settings.presentation.skill_headings;
    if (headings.length > 0 && !headings.includes(newCategoryTarget)) {
      newCategoryTarget = headings[0];
    }
  });

  function moveItem(arr: string[], index: number, delta: number) {
    const next = index + delta;
    if (next < 0 || next >= arr.length) return;
    const copy = [...arr];
    const [item] = copy.splice(index, 1);
    copy.splice(next, 0, item);
    return copy;
  }

  function moveSection(index: number, delta: number) {
    if (!settings) return;
    const updated = moveItem(settings.presentation.section_order, index, delta);
    if (updated) settings.presentation.section_order = updated;
  }

  function updateSectionTitle(sec: string, value: string) {
    if (!settings) return;
    if (value.trim()) {
      settings.presentation.section_titles[sec] = value;
    } else {
      delete settings.presentation.section_titles[sec];
    }
  }

  function moveHeading(index: number, delta: number) {
    if (!settings) return;
    const updated = moveItem(settings.presentation.skill_headings, index, delta);
    if (updated) settings.presentation.skill_headings = updated;
  }

  function addHeading() {
    if (!settings) return;
    const trimmed = newHeading.trim();
    if (!trimmed) return;
    if (!settings.presentation.skill_headings.includes(trimmed)) {
      settings.presentation.skill_headings = [...settings.presentation.skill_headings, trimmed];
    }
    newHeading = "";
  }

  function removeHeading(index: number) {
    if (!settings || settings.presentation.skill_headings.length <= 1) return;
    settings.presentation.skill_headings = settings.presentation.skill_headings.filter(
      (_, i) => i !== index,
    );
  }

  function addCategoryRule() {
    if (!settings) return;
    const key = newCategoryKey.trim().toLowerCase();
    const target = newCategoryTarget.trim();
    if (!key || !target) return;
    settings.presentation.category_map = {
      ...settings.presentation.category_map,
      [key]: target,
    };
    newCategoryKey = "";
  }

  function updateCategoryRule(key: string, heading: string) {
    if (!settings) return;
    settings.presentation.category_map = {
      ...settings.presentation.category_map,
      [key]: heading,
    };
  }

  function removeCategoryRule(key: string) {
    if (!settings) return;
    const next = { ...settings.presentation.category_map };
    delete next[key];
    settings.presentation.category_map = next;
  }

  function removeSkillOverride(skillId: string) {
    if (!settings) return;
    const next = { ...settings.presentation.skill_heading_overrides };
    delete next[skillId];
    settings.presentation.skill_heading_overrides = next;
  }

  function addAlias() {
    if (!settings) return;
    const from = newAliasFrom.trim().toLowerCase();
    const to = newAliasTo.trim().toLowerCase();
    if (!from || !to) return;
    settings.scoring.aliases = { ...settings.scoring.aliases, [from]: to };
    newAliasFrom = "";
    newAliasTo = "";
  }

  function removeAlias(from: string) {
    if (!settings) return;
    const next = { ...settings.scoring.aliases };
    delete next[from];
    settings.scoring.aliases = next;
  }

  function commitScoringDrafts(s: LibrarySettings): LibrarySettings {
    const next = structuredClone(s);
    next.scoring.downranked_tags = csvToList(downrankedTagsCsv.toLowerCase());
    next.scoring.soft_markers = csvToList(softMarkersCsv.toLowerCase());
    next.scoring.technical_jd_markers = csvToList(technicalMarkersCsv.toLowerCase());
    next.scoring.common_missing_terms = csvToList(commonMissingCsv.toLowerCase());
    const otherBoosts = next.scoring.boost_rules.filter((r) => r !== "automation");
    next.scoring.boost_rules = boostAutomation ? [...otherBoosts, "automation"] : otherBoosts;
    return next;
  }

  async function handleSave(e: SubmitEvent) {
    e.preventDefault();
    if (!settings) return;
    busy = true;
    error = "";
    status = "";
    try {
      const payload = commitScoringDrafts(settings);
      const saved = await saveSettings(payload);
      syncDrafts(saved);
      status = "Settings saved to library database.";
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function applyPreset(preset: "neutral" | "tech-starter") {
    const label = preset === "tech-starter" ? "Tech / CS Starter" : "Neutral Defaults";
    if (!confirm(`Replace current library settings with ${label}?`)) return;
    busy = true;
    error = "";
    status = "";
    try {
      const saved = await applySettingsPreset(preset);
      syncDrafts(saved);
      status = `Applied ${label} preset.`;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function handleExportZip() {
    if (!isTauri()) {
      error = "Export only works in the Ablebase window.";
      return;
    }
    error = "";
    status = "";
    busy = true;
    try {
      const path = await saveDialog({
        filters: [{ name: "Ablebase Archive", extensions: ["zip"] }],
        defaultPath: "ablebase-library.zip",
      });
      if (!path) return;
      const res = await exportLibraryZip(path, exportIncludeJobs);
      status = `Exported library archive to ${res.path}`;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function handleImportZip() {
    if (!isTauri()) {
      error = "Import only works in the Ablebase window.";
      return;
    }
    error = "";
    status = "";
    busy = true;
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: "Ablebase Archive", extensions: ["zip"] }],
      });
      if (!selected || Array.isArray(selected)) return;
      if (
        importMode === "replace" &&
        !confirm(
          "Replace mode clears all existing entities, jobs, selections, and settings in the current database before importing. Continue?",
        )
      ) {
        return;
      }
      const includeSettings =
        importMode === "replace" ? true : importOverwriteSettings ? true : undefined;
      const res = await importLibraryZip(selected, importMode, includeSettings);
      await load();
      status = `Imported ${res.upserted} records (${importMode}).`;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<section class="settings-page">
  <header class="page-head">
    <div>
      <h1 id="settings-heading">Settings</h1>
      <p class="muted">
        Stored inside the active SQLite library so layout, skill categories, and scoring rules travel
        with your database and .zip backups.
      </p>
    </div>
  </header>

  {#if error}
    <p class="err banner-msg" role="alert">{error}</p>
  {/if}
  {#if status}
    <p class="ok banner-msg" role="status" aria-live="polite">{status}</p>
  {/if}

  {#if loading}
    <p class="muted">Loading settings…</p>
  {:else if settings}
    <form class="settings-form" onsubmit={handleSave} aria-labelledby="settings-heading">
      <div class="panels">
        <!-- Panel 1: Resume Layout & Sections -->
        <fieldset class="panel">
          <legend>Resume Layout &amp; Sections</legend>

          <fieldset class="radio-group">
            <legend>Paper size</legend>
            <div class="radio-row">
              {#each [
                { value: "us-letter" as PaperSize, label: "US Letter" },
                { value: "a4" as PaperSize, label: "A4" },
              ] as opt}
                <div class="radio-opt">
                  <input
                    type="radio"
                    id={`paper-${opt.value}`}
                    name="paper_size"
                    value={opt.value}
                    bind:group={settings.render.paper_size}
                  />
                  <label for={`paper-${opt.value}`}>{opt.label}</label>
                </div>
              {/each}
            </div>
          </fieldset>

          <fieldset class="radio-group">
            <legend>Spacing density</legend>
            <div class="radio-row">
              {#each [
                { value: "compact" as Density, label: "Compact" },
                { value: "standard" as Density, label: "Standard" },
                { value: "spacious" as Density, label: "Spacious" },
              ] as opt}
                <div class="radio-opt">
                  <input
                    type="radio"
                    id={`density-${opt.value}`}
                    name="density"
                    value={opt.value}
                    bind:group={settings.render.density}
                  />
                  <label for={`density-${opt.value}`}>{opt.label}</label>
                </div>
              {/each}
            </div>
          </fieldset>

          <fieldset class="radio-group">
            <legend>Font preset</legend>
            <div class="radio-row">
              {#each [
                { value: "sans" as FontPreset, label: "Sans-serif" },
                { value: "serif" as FontPreset, label: "Serif" },
              ] as opt}
                <div class="radio-opt">
                  <input
                    type="radio"
                    id={`font-${opt.value}`}
                    name="font_preset"
                    value={opt.value}
                    bind:group={settings.render.font_preset}
                  />
                  <label for={`font-${opt.value}`}>{opt.label}</label>
                </div>
              {/each}
            </div>
          </fieldset>

          <div class="row2">
            <div class="field">
              <label for="accent-hex">Link accent color</label>
              <span id="accent-hint" class="hint">6-digit hex color (e.g. #0B57D0).</span>
              <div class="color-pair">
                <input
                  id="accent-picker"
                  type="color"
                  aria-label="Accent color picker"
                  bind:value={settings.render.accent_color}
                />
                <input
                  id="accent-hex"
                  name="accent_color"
                  type="text"
                  pattern="^#[0-9A-Fa-f]{6}$"
                  required
                  autocorrect="off"
                  autocapitalize="none"
                  spellcheck="false"
                  aria-describedby="accent-hint"
                  bind:value={settings.render.accent_color}
                />
              </div>
            </div>

            <div class="field">
              <label for="page-target">Default page target</label>
              <span id="page-hint" class="hint">Soft page budget (0.5 to 10.0).</span>
              <input
                id="page-target"
                name="page_target"
                type="number"
                min="0.5"
                max="10"
                step="0.5"
                required
                aria-describedby="page-hint"
                bind:value={settings.pack.page_target}
              />
            </div>
          </div>

          <div class="check-row">
            <input
              id="show-project-type"
              name="show_project_type"
              type="checkbox"
              bind:checked={settings.presentation.show_project_type}
            />
            <label for="show-project-type">Show project type beneath project titles</label>
          </div>

          <div class="field">
            <span class="sublabel">Section order &amp; custom headings</span>
            <p class="hint">Leave custom heading blank to use the built-in title.</p>
            <ul class="order-list">
              {#each settings.presentation.section_order as sec, idx}
                <li class="order-row">
                  <span class="sec-key">{sec}</span>
                  <input
                    type="text"
                    aria-label={`Custom heading for ${sec}`}
                    placeholder={BUILTIN_SECTION_LABELS[sec] ?? sec}
                    value={settings.presentation.section_titles[sec] ?? ""}
                    oninput={(e) => updateSectionTitle(sec, e.currentTarget.value)}
                  />
                  <div class="btn-group">
                    <button
                      type="button"
                      disabled={idx === 0}
                      aria-label={`Move ${sec} up`}
                      onclick={() => moveSection(idx, -1)}
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      disabled={idx === settings.presentation.section_order.length - 1}
                      aria-label={`Move ${sec} down`}
                      onclick={() => moveSection(idx, 1)}
                    >
                      ↓
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
          </div>
        </fieldset>

        <!-- Panel 2: Skill Headings & Categories -->
        <fieldset class="panel">
          <legend>Skill Headings &amp; Category Rules</legend>

          <div class="field">
            <span class="sublabel">Resume skill row headings</span>
            <ul class="order-list">
              {#each settings.presentation.skill_headings as heading, idx}
                <li class="heading-row">
                  <input
                    type="text"
                    aria-label={`Skill heading ${idx + 1}`}
                    bind:value={settings.presentation.skill_headings[idx]}
                  />
                  <div class="btn-group">
                    <button
                      type="button"
                      disabled={idx === 0}
                      aria-label={`Move ${heading} up`}
                      onclick={() => moveHeading(idx, -1)}
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      disabled={idx === settings.presentation.skill_headings.length - 1}
                      aria-label={`Move ${heading} down`}
                      onclick={() => moveHeading(idx, 1)}
                    >
                      ↓
                    </button>
                    <button
                      type="button"
                      class="danger"
                      disabled={settings.presentation.skill_headings.length <= 1}
                      aria-label={`Remove ${heading}`}
                      onclick={() => removeHeading(idx)}
                    >
                      ×
                    </button>
                  </div>
                </li>
              {/each}
            </ul>
            <div class="inline-add">
              <label class="visually-hidden" for="new-skill-heading">New skill heading</label>
              <input
                id="new-skill-heading"
                type="text"
                placeholder="Add heading (e.g. Cloud)"
                bind:value={newHeading}
              />
              <button type="button" onclick={addHeading}>Add heading</button>
            </div>
          </div>

          <div class="field">
            <span class="sublabel">Category → heading mapping</span>
            <p class="hint">
              Maps stored <code>skill.category</code> values to resume row headings.
            </p>
            {#if Object.keys(settings.presentation.category_map).length > 0}
              <ul class="rule-list">
                {#each Object.entries(settings.presentation.category_map) as [cat, target]}
                  <li class="rule-row">
                    <span class="mono">{cat}</span>
                    <select
                      aria-label={`Heading for category ${cat}`}
                      value={target}
                      onchange={(e) => updateCategoryRule(cat, e.currentTarget.value)}
                    >
                      {#each settings.presentation.skill_headings as h}
                        <option value={h}>{h}</option>
                      {/each}
                      {#if !settings.presentation.skill_headings.includes(target)}
                        <option value={target}>{target}</option>
                      {/if}
                    </select>
                    <button
                      type="button"
                      class="danger"
                      aria-label={`Remove rule for ${cat}`}
                      onclick={() => removeCategoryRule(cat)}
                    >
                      ×
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="hint">No explicit category rules yet.</p>
            {/if}

            <div class="inline-add">
              <label class="visually-hidden" for="new-cat-key">Category key</label>
              <input
                id="new-cat-key"
                type="text"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
                placeholder="category (e.g. devops)"
                bind:value={newCategoryKey}
              />
              <label class="visually-hidden" for="new-cat-target">Target heading</label>
              <select id="new-cat-target" bind:value={newCategoryTarget}>
                {#each settings.presentation.skill_headings as h}
                  <option value={h}>{h}</option>
                {/each}
              </select>
              <button type="button" onclick={addCategoryRule}>Add rule</button>
            </div>
          </div>

          <div class="field">
            <span class="sublabel">Per-skill heading overrides</span>
            {#if Object.keys(settings.presentation.skill_heading_overrides).length > 0}
              <ul class="rule-list">
                {#each Object.entries(settings.presentation.skill_heading_overrides) as [sid, target]}
                  <li class="rule-row">
                    <span class="mono">{sid}</span>
                    <span>→ {target}</span>
                    <button
                      type="button"
                      class="danger"
                      aria-label={`Remove override for ${sid}`}
                      onclick={() => removeSkillOverride(sid)}
                    >
                      ×
                    </button>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="hint">
                None set. Edit any skill in <strong>Library</strong> to override its row heading.
              </p>
            {/if}
          </div>
        </fieldset>

        <!-- Panel 3: Scoring & Library Portability -->
        <fieldset class="panel">
          <legend>Scoring Rules &amp; Library Portability</legend>

          <div class="preset-bar">
            <button type="button" disabled={busy} onclick={() => applyPreset("tech-starter")}>
              Apply Tech / CS Starter Preset
            </button>
            <button type="button" disabled={busy} onclick={() => applyPreset("neutral")}>
              Reset to Neutral Defaults
            </button>
          </div>

          <div class="check-row">
            <input
              id="downrank-soft"
              name="downrank_soft_roles"
              type="checkbox"
              bind:checked={settings.scoring.downrank_soft_roles}
            />
            <label for="downrank-soft">
              Downrank tagged soft/volunteer items when JD matches technical markers
            </label>
          </div>

          <div class="check-row">
            <input
              id="boost-automation"
              name="boost_automation"
              type="checkbox"
              bind:checked={boostAutomation}
            />
            <label for="boost-automation">
              Boost <code>automation</code> terms when JD mentions automate / automation
            </label>
          </div>

          <div class="field">
            <span class="sublabel">Term aliases (synonym → canonical)</span>
            {#if Object.keys(settings.scoring.aliases).length > 0}
              <ul class="rule-list">
                {#each Object.entries(settings.scoring.aliases) as [from, to]}
                  <li class="rule-row">
                    <span class="mono">{from}</span>
                    <span class="mono">→ {to}</span>
                    <button
                      type="button"
                      class="danger"
                      aria-label={`Remove alias ${from}`}
                      onclick={() => removeAlias(from)}
                    >
                      ×
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
            <div class="inline-add">
              <label class="visually-hidden" for="alias-from">Alias term</label>
              <input
                id="alias-from"
                type="text"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
                placeholder="short (e.g. k8s)"
                bind:value={newAliasFrom}
              />
              <label class="visually-hidden" for="alias-to">Canonical term</label>
              <input
                id="alias-to"
                type="text"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
                placeholder="canonical (e.g. kubernetes)"
                bind:value={newAliasTo}
              />
              <button type="button" onclick={addAlias}>Add alias</button>
            </div>
          </div>

          <div class="field">
            <label for="downranked-tags">Downranked tags (comma-separated)</label>
            <input
              id="downranked-tags"
              name="downranked_tags"
              type="text"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
              bind:value={downrankedTagsCsv}
            />
          </div>

          <div class="field">
            <label for="soft-markers">Soft role/skill markers (comma-separated)</label>
            <input
              id="soft-markers"
              name="soft_markers"
              type="text"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
              bind:value={softMarkersCsv}
            />
          </div>

          <div class="field">
            <label for="tech-markers">Technical JD detection markers (comma-separated)</label>
            <input
              id="tech-markers"
              name="technical_jd_markers"
              type="text"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
              bind:value={technicalMarkersCsv}
            />
          </div>

          <div class="field">
            <label for="common-missing">Common missing terms watchlist (comma-separated)</label>
            <input
              id="common-missing"
              name="common_missing_terms"
              type="text"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
              bind:value={commonMissingCsv}
            />
          </div>

          <div class="portability">
            <h3>Library Backup (.zip)</h3>
            <div class="check-row">
              <input
                id="export-jobs"
                type="checkbox"
                bind:checked={exportIncludeJobs}
              />
              <label for="export-jobs">Include jobs &amp; selections in export</label>
            </div>
            <div class="actions">
              <button type="button" disabled={busy} onclick={handleExportZip}>
                Export Library (.zip)…
              </button>
            </div>

            <fieldset class="radio-group">
              <legend>Import mode</legend>
              <div class="radio-row">
                <div class="radio-opt">
                  <input
                    id="import-merge"
                    type="radio"
                    name="import_mode"
                    value="merge"
                    bind:group={importMode}
                  />
                  <label for="import-merge">Merge into current</label>
                </div>
                <div class="radio-opt">
                  <input
                    id="import-replace"
                    type="radio"
                    name="import_mode"
                    value="replace"
                    bind:group={importMode}
                  />
                  <label for="import-replace">Replace current DB</label>
                </div>
              </div>
            </fieldset>

            {#if importMode === "merge"}
              <div class="check-row">
                <input
                  id="import-overwrite-settings"
                  type="checkbox"
                  bind:checked={importOverwriteSettings}
                />
                <label for="import-overwrite-settings">
                  Overwrite existing DB settings on merge
                </label>
              </div>
            {/if}

            <div class="actions">
              <button type="button" disabled={busy} onclick={handleImportZip}>
                Import Library (.zip)…
              </button>
            </div>
          </div>
        </fieldset>
      </div>

      <div class="save-bar">
        <button id="settings-save-btn" class="primary" type="submit" disabled={busy}>
          {busy ? "Saving…" : "Save settings"}
        </button>
      </div>
    </form>
  {/if}
</section>

<style>
  .page-head {
    margin-bottom: 1rem;
    max-width: 48rem;
  }

  .banner-msg {
    padding: 0.65rem 0.9rem;
    border-radius: 8px;
    margin: 0 0 1rem;
  }

  .ok {
    background: #e7f3ee;
    border: 1px solid #b5d8c8;
    color: var(--ink);
  }

  .err.banner-msg {
    background: #f8e8e4;
    border: 1px solid #e5c4bc;
  }

  .settings-form {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .panels {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(22rem, 1fr));
    gap: 1rem;
    align-items: start;
  }

  fieldset.panel {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 1rem 1.1rem;
    box-shadow: var(--shadow);
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    min-width: 0;
  }

  fieldset.panel > legend {
    font-family: var(--font-display);
    font-weight: 650;
    font-size: 1.08rem;
    padding: 0 0.35rem;
  }

  fieldset.radio-group {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 0.55rem 0.75rem 0.65rem;
    margin: 0;
  }

  fieldset.radio-group legend {
    font-weight: 600;
    font-size: 0.88rem;
    color: var(--ink-muted);
    padding: 0 0.25rem;
  }

  .radio-row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9rem;
  }

  .radio-opt,
  .check-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }

  .radio-opt input,
  .check-row input {
    width: auto;
    accent-color: var(--accent);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .field label,
  .sublabel {
    font-weight: 600;
    font-size: 0.9rem;
    color: var(--ink-muted);
  }

  .hint {
    margin: 0;
    font-size: 0.82rem;
    color: var(--ink-muted);
  }

  .row2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.75rem;
  }

  .color-pair {
    display: grid;
    grid-template-columns: 3rem 1fr;
    gap: 0.45rem;
    align-items: center;
  }

  input[type="color"] {
    height: 2.35rem;
    padding: 0.15rem;
    cursor: pointer;
  }

  input:user-invalid {
    border-color: var(--danger);
  }

  :where(button, input, select):focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .order-list,
  .rule-list {
    list-style: none;
    padding: 0;
    margin: 0.25rem 0 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .order-row {
    display: grid;
    grid-template-columns: 6.5rem 1fr auto;
    gap: 0.4rem;
    align-items: center;
  }

  .heading-row {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.4rem;
    align-items: center;
  }

  .rule-row {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: 0.4rem;
    align-items: center;
  }

  .sec-key,
  .mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.84rem;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .btn-group {
    display: flex;
    gap: 0.25rem;
  }

  .btn-group button,
  .rule-row button {
    padding: 0.3rem 0.55rem;
  }

  .inline-add {
    display: flex;
    gap: 0.4rem;
    margin-top: 0.3rem;
  }

  .inline-add button {
    white-space: nowrap;
  }

  .preset-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.45rem;
  }

  .portability {
    border-top: 1px solid var(--line);
    padding-top: 0.85rem;
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  .portability h3 {
    font-size: 1rem;
    margin: 0;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .save-bar {
    position: sticky;
    bottom: 0;
    background: color-mix(in srgb, var(--paper) 92%, transparent);
    backdrop-filter: blur(6px);
    padding: 0.75rem 0;
    border-top: 1px solid var(--line);
    display: flex;
    justify-content: flex-end;
  }

  button.danger {
    color: var(--danger);
  }

  .visually-hidden {
    position: absolute;
    clip-path: inset(50%);
    overflow: hidden;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    border: 0;
    white-space: nowrap;
  }
</style>
