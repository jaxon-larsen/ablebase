<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";
  import {
    api,
    buildResume,
    encodeSelectionId,
    ensureEmbedPreflight,
    FILE_KIND_LABELS,
    libraryInfo,
    resumeTitle,
    type Density,
    type Job,
    type ResumeFileKind,
    type ResumeSelection,
  } from "$lib/api";
  import { newEntityId } from "$lib/slug";

  let mode = $state<"job" | "general">("job");
  let title = $state("");
  let company = $state("");
  let name = $state("");
  let jd = $state("");
  let layout = $state<Density>("standard");
  let hasSpaciousDefault = $state(false);
  let hasLibraryRules = $state(false);
  let libraryEnforceRules = $state(false);
  let enforceRules = $state({ job: true, general: false });
  let pageTargets = $state({ job: 1, general: 4 });
  const tailoredPageOptions = [1, 2];
  const comprehensivePageOptions = [2, 3, 4, 5, 6, 7, 8, 9, 10];
  let fileKind = $state<ResumeFileKind>("pdf");
  const fileKinds: ResumeFileKind[] = ["pdf", "docx"];
  let busy = $state(false);
  let loadingDefaults = $state(true);
  let error = $state("");
  let status = $state("");
  let saved = $state<ResumeSelection[]>([]);
  let jobs = $state(new Map<string, Job>());
  let loadingSaved = $state(true);
  let savedError = $state("");
  const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  onMount(() => {
    void loadSaved();
    void libraryInfo().then(({ settings }) => {
      layout = settings.render.density;
      hasSpaciousDefault = layout === "spacious";
      pageTargets.job = settings.pack.page_target > 1 ? 2 : 1;
      const r = settings.rules;
      hasLibraryRules = r.enforce_rules || r.require_evidence || r.max_skills_per_heading !== null || r.detect_duplicate_skills || r.min_course_number !== null;
      libraryEnforceRules = r.enforce_rules;
      enforceRules.job = true;
      enforceRules.general = false;
    }).catch((e) => (error = String(e))).finally(() => (loadingDefaults = false));
  });

  async function loadSaved() {
    loadingSaved = true;
    savedError = "";
    try {
      const [selections, jobList] = await Promise.all([
        api<{ items: ResumeSelection[] }>("selection.list"),
        api<{ items: Job[] }>("job.list"),
      ]);
      saved = selections.items.sort((a, b) =>
        b.updated_at.localeCompare(a.updated_at) || a.id.localeCompare(b.id),
      );
      jobs = new Map(jobList.items.map((job) => [job.id, job]));
    } catch (e) {
      savedError = String(e);
    } finally {
      loadingSaved = false;
    }
  }

  function updatedLabel(timestamp: string) {
    const date = new Date(timestamp);
    return Number.isNaN(date.getTime()) ? "" : dateFormat.format(date);
  }

  async function build(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    error = "";
    status = "";
    if (mode === "job" && !jd.trim()) {
      error = "Paste a job description first.";
      return;
    }
    busy = true;
    let preflightWarning = "";
    try {
      if (mode === "job") {
        // Warm the embedding model here (first run may download) instead of mid-build. A
        // failure (e.g. offline) does not block: low-fit JDs fall back to general ranking,
        // and scoring itself reports a clear error if embeddings are truly required.
        status = "Preparing the ranking model (the first run downloads it)…";
        try {
          await ensureEmbedPreflight();
        } catch (e) {
          preflightWarning = `Ranking model unavailable (${String(e)}); continuing without it.`;
        }
      }
      status = preflightWarning
        ? `${preflightWarning} Selecting evidence for your resume…`
        : "Selecting evidence for your resume…";
      const label = name.trim() || (mode === "general" ? "Comprehensive resume" : null);
      const id = newEntityId("job", label || [company.trim(), title.trim()].filter(Boolean).join("-") || "resume");
      const enforceOverride = !hasLibraryRules
        ? null
        : !enforceRules[mode]
          ? false
          : mode === "general" && libraryEnforceRules
            ? true
            : null;
      const built = await buildResume({
        job: {
          id,
          title: mode === "job" ? title.trim() || null : null,
          company: mode === "job" ? company.trim() || null : null,
          jd_text: mode === "job" ? jd : "",
          mode,
        },
        density: layout,
        pageTarget: pageTargets[mode],
        label,
        fileKind,
        enforceRules: enforceOverride,
      });
      await goto(`/resume/${encodeSelectionId(built.selection_id)}`);
    } catch (e) {
      error = preflightWarning ? `${String(e)} — ${preflightWarning}` : String(e);
      status = "";
      void loadSaved();
    } finally {
      busy = false;
    }
  }
</script>

<section class="build">
  <header>
    <h1>Build resume</h1>
  </header>

  <div class="build-grid">
    <form class="form" onsubmit={build}>
      <label>
        <span>Resume type</span>
        <select bind:value={mode} disabled={busy}>
          <option value="job">Tailored to a job</option>
          <option value="general">Comprehensive</option>
        </select>
      </label>
      {#if mode === "job"}
        <label>
          <span>Job description</span>
          <textarea bind:value={jd} placeholder="Paste the job description" required></textarea>
        </label>
      {/if}

      <div class="layout-options">
        <label>
          <span>Layout</span>
          <select bind:value={layout} disabled={busy || loadingDefaults}>
            <option value="standard">Standard</option>
            <option value="compact">Compact</option>
            {#if hasSpaciousDefault}<option value="spacious">Spacious</option>{/if}
          </select>
        </label>
        <label>
          <span>Page target</span>
          <select bind:value={pageTargets[mode]} disabled={busy || loadingDefaults}>
            {#each (mode === "job" ? tailoredPageOptions : comprehensivePageOptions) as pages (pages)}
              <option value={pages}>{pages} {pages === 1 ? "page" : "pages"}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>File kind</span>
          <select bind:value={fileKind} disabled={busy || loadingDefaults}>
            {#each fileKinds as kind (kind)}
              <option value={kind}>{FILE_KIND_LABELS[kind]}</option>
            {/each}
          </select>
        </label>
      </div>

      <details>
        <summary>Resume labels (optional)</summary>
        <div class="labels">
          {#if mode === "job"}
            <label><span>Company</span><input bind:value={company} /></label>
            <label><span>Job title</span><input bind:value={title} /></label>
          {/if}
          <label><span>Draft name</span><input bind:value={name} /></label>
        </div>
        {#if hasLibraryRules}
          <label class="rule-toggle">
            <input type="checkbox" bind:checked={enforceRules[mode]} disabled={busy || loadingDefaults} />
            <span>Strict rules: treat validate findings as errors (heading caps apply whenever set; course level and evidence always apply)</span>
          </label>
        {/if}
      </details>

      {#if error}
        <p class="err" role="alert">{error}</p>
      {/if}
      {#if status}
        <p class="status muted" role="status">{status}</p>
      {/if}

      <div class="actions">
        <button class="primary" type="submit" disabled={busy || loadingDefaults}>
          {busy ? "Building…" : "Build resume"}
        </button>
      </div>
    </form>
    <aside class="saved" aria-labelledby="saved-resumes">
      <h2 id="saved-resumes">Saved resumes</h2>
      {#if loadingSaved}
        <p class="muted" role="status">Loading resumes…</p>
      {:else if savedError}
        <p class="err" role="alert">{savedError}</p>
        <button type="button" onclick={loadSaved}>Try again</button>
      {:else if saved.length === 0}
        <p class="muted">Resumes you build will appear here.</p>
      {:else}
        <ul>
          {#each saved as selection (selection.id)}
            {@const job = jobs.get(selection.job_id)}
            {@const jobLabel = [job?.company, job?.title].filter(Boolean).join(" · ")}
            {@const updated = updatedLabel(selection.updated_at)}
            <li>
              <a href={`/resume/${encodeSelectionId(selection.id)}`}>
                <strong>{resumeTitle(selection, job)}</strong>
                {#if selection.label && jobLabel && selection.label !== jobLabel}
                  <span>{jobLabel}</span>
                {/if}
                {#if updated}
                  <time class="muted" datetime={selection.updated_at}>{updated}</time>
                {/if}
              </a>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>
  </div>
</section>

<style>
  header {
    margin-bottom: 1.25rem;
    max-width: 40rem;
  }

  .build-grid {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    align-items: start;
    gap: 1rem;
  }

  .form,
  .saved {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 1rem 1.1rem 1.2rem;
    box-shadow: var(--shadow);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .saved ul {
    list-style: none;
    margin: 0.55rem 0 0;
    padding: 0;
  }

  .saved li + li {
    border-top: 1px solid var(--line);
  }

  .saved a {
    display: grid;
    gap: 0.15rem;
    padding: 0.65rem 0;
    overflow-wrap: anywhere;
  }

  .saved time {
    font-size: 0.85rem;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-weight: 600;
    font-size: 0.92rem;
  }

  label span {
    color: var(--ink-muted);
    font-weight: 600;
  }

  .layout-options,
  .labels {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.75rem;
  }

  summary {
    width: fit-content;
    cursor: pointer;
    color: var(--accent);
  }

  .labels {
    margin-top: 0.6rem;
  }

  .rule-toggle {
    flex-direction: row;
    align-items: center;
    margin-top: 0.75rem;
    font-weight: 500;
  }

  .rule-toggle input {
    width: auto;
    margin: 0;
    accent-color: var(--accent);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .status {
    margin: 0;
    font-size: 0.88rem;
  }

  @media (max-width: 700px) {
    .labels,
    .build-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
