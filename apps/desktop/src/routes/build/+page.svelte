<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";
  import { api, encodeSelectionId, libraryInfo, packJob, type LibraryInfo } from "$lib/api";

  let info = $state<LibraryInfo | null>(null);
  let title = $state("");
  let company = $state("");
  let jd = $state("");
  let layout = $state("default");
  let fileKind = $state("pdf");
  let busy = $state(false);
  let error = $state("");

  onMount(async () => {
    info = await libraryInfo();
    layout = info.layouts[0] ?? "default";
    fileKind = info.file_kinds[0] ?? "pdf";
  });

  function slugify(s: string): string {
    return s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 48) || "job";
  }

  async function build() {
    error = "";
    if (!jd.trim()) {
      error = "Paste a job description first.";
      return;
    }
    busy = true;
    try {
      const label = slugify([company, title].filter(Boolean).join("-") || "job");
      const id = `job/${label}-${Date.now().toString(36)}`;
      await api("job.upsert", {
        job: {
          id,
          title: title.trim() || null,
          company: company.trim() || null,
          jd_text: jd,
          mode: "job",
        },
      });
      const packed = await packJob(id, info?.page_target);
      await goto(`/resume/${encodeSelectionId(packed.selection_id)}`);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="build">
  <header>
    <h1>Build resume</h1>
    <p class="muted">
      Choose a layout, paste the job description, pack under a one-page budget, then edit from the
      document map.
    </p>
  </header>

  <div class="form">
    <div class="row2">
      <label>
        <span>Layout</span>
        <select bind:value={layout} disabled>
          <option value="default">default (Typst)</option>
        </select>
      </label>
      <label>
        <span>File kind</span>
        <select bind:value={fileKind} disabled>
          <option value="pdf">PDF</option>
        </select>
      </label>
    </div>

    <div class="row2">
      <label>
        <span>Job title (optional)</span>
        <input bind:value={title} placeholder="e.g. AI/ML Engineering Intern" />
      </label>
      <label>
        <span>Company (optional)</span>
        <input bind:value={company} placeholder="e.g. Acme Corp" />
      </label>
    </div>

    <label>
      <span>Job description</span>
      <textarea bind:value={jd} placeholder="Paste the full job description…"></textarea>
    </label>

    {#if error}
      <p class="err">{error}</p>
    {/if}

    <div class="actions">
      <button class="primary" type="button" disabled={busy} onclick={build}>
        {busy ? "Packing…" : "Pack & open editor"}
      </button>
      <p class="muted hint">Uses only claims already in your library. No invented text.</p>
    </div>
  </div>
</section>

<style>
  header {
    margin-bottom: 1.25rem;
    max-width: 40rem;
  }

  .form {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 1rem 1.1rem 1.2rem;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    max-width: 48rem;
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

  .row2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.75rem;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .hint {
    margin: 0;
    font-size: 0.88rem;
  }

  @media (max-width: 700px) {
    .row2 {
      grid-template-columns: 1fr;
    }
  }
</style>
