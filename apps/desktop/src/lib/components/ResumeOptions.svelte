<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Density, type ResumeSelection } from "$lib/api";

  import type { DraftPreview } from "$lib/api";
  import DraftComparison from "./DraftComparison.svelte";

  const displayFields = ["institution", "location", "degree", "minor", "gpa", "graduation", "status"] as const;
  type EducationItem = { id: string; institution: string } & Partial<Record<typeof displayFields[number], string | null>>;
  let preview = $state<DraftPreview>();
  let defaults = $state<Record<string, string>>({});
  let resets = $state<Record<string, boolean>>({});

  let {
    selectionId,
    onSaved,
    onClose,
  }: {
    selectionId: string;
    onSaved: () => Promise<void>;
    onClose: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let loading = $state(true);
  let busy = $state(false);
  let error = $state("");
  let label = $state("");
  let original = $state(false);
  let density = $state<Density>("standard");
  let educations = $state<EducationItem[]>([]);
  let drafts = $state<Record<string, string>>({});
  let overrides = $state<Record<string, string | undefined>>({});
  // What the form showed when it opened; Apply only sends fields that differ from these.
  let initialLabel = $state("");
  let initialDensity = $state<Density>("standard");
  let initialFields = $state<Record<string, string>>({});

  onMount(() => {
    dialog.showModal();
    void load();
  });

  async function load() {
    loading = true;
    error = "";
    try {
      const [sel, eduList, settings] = await Promise.all([
        api<ResumeSelection>("selection.get", { id: selectionId }),
        api<{ items: EducationItem[] }>("entity.list", { kind: "education" }),
        api<{ render: { density: Density } }>("settings.get"),
      ]);
      original = !("outline" in sel.presentation);
      label = sel.label ?? "";
      density = sel.presentation.density ?? settings.render.density;
      initialLabel = label;
      initialDensity = density;
      const includedSet = new Set(sel.included.entities);
      const visibleEdu = (eduList.items ?? []).filter((e) => includedSet.has(e.id));
      educations = visibleEdu;
      overrides = sel.presentation.fields ?? {};
      for (const edu of visibleEdu) {
        for (const field of displayFields) {
          const key = edu.id + "/" + field;
          const fallback = field === "institution" ? sel.presentation.text?.[edu.id] : undefined;
          defaults[key] = fallback ?? edu[field] ?? "";
          drafts[key] = overrides[key] ?? defaults[key];
        }
      }
      initialFields = { ...drafts };
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function apply(dryRun: boolean) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      const fields: Record<string, string | null> = {};
      for (const [key, draft] of Object.entries(drafts)) {
        const next = draft.trim();
        if (!resets[key] && next === initialFields[key].trim()) continue;
        fields[key] = next === defaults[key].trim() ? null : next;
      }
      const params: Record<string, unknown> = { selection_id: selectionId, fields };
      if (label.trim() !== initialLabel.trim()) params.label = label;
      if (density !== initialDensity) params.density = density;
      if (dryRun) {
        preview = await api<DraftPreview>("resume.update", { ...params, dry_run: true });
        return;
      }
      if (Object.keys(fields).length || "label" in params || "density" in params) {
        await api("resume.update", params);
        await onSaved();
      }
      dialog.close();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="draft-options-heading"
  onclose={onClose}
  oncancel={(event) => {
    if (busy) event.preventDefault();
  }}
>
  <form onsubmit={(e) => { e.preventDefault(); void apply(false); }} oninput={() => preview = undefined}>
    <h2 id="draft-options-heading">Draft options</h2>

    {#if loading}
      <p class="muted" role="status">Loading draft options…</p>
    {:else}
      <label>
        <span>Draft name</span>
        <input bind:value={label} disabled={busy} placeholder="Optional label" />
      </label>

      {#if original}
      <label>
        <span>Layout density</span>
        <select bind:value={density} disabled={busy}>
          <option value="compact">Compact</option>
          <option value="standard">Standard</option>
          <option value="spacious">Spacious</option>
        </select>
      </label>

      {/if}
      {#if educations.length}
        <div class="edu-overrides">
          <h3>Education on this draft</h3>
          <p>Leave optional fields blank to hide them. Reset follows the library again.</p>
          {#each educations as edu (edu.id)}
            <details>
              <summary>{edu.institution}</summary>
              {#each displayFields as field}
                {@const key = edu.id + "/" + field}
                <div class="edu-row">
                  <label>
                    <span>{field === "gpa" ? "GPA" : field[0].toUpperCase() + field.slice(1)}</span>
                    <input bind:value={drafts[key]} disabled={busy} required={field === "institution"}
                      oninput={() => resets[key] = false} />
                  </label>
                  {#if overrides[key] !== undefined || drafts[key] !== defaults[key]}
                    <button type="button" disabled={busy} onclick={() => {
                      drafts[key] = defaults[key];
                      resets[key] = true;
                      preview = undefined;
                    }}>Reset</button>
                  {/if}
                </div>
              {/each}
            </details>
          {/each}
        </div>
      {/if}
    {/if}

    {#if error}
      <p class="err" role="alert">{error}</p>
    {/if}

    {#if preview}<DraftComparison {preview} />{/if}
    <footer>
      <button type="button" disabled={busy || loading} onclick={() => apply(true)}>Preview changes</button>
      <button type="button" disabled={busy} onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="primary" disabled={busy || loading}>
        {busy ? "Saving…" : "Apply"}
      </button>
    </footer>
  </form>
</dialog>

<style>
  dialog {
    width: min(36rem, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    padding: 1rem 1.2rem;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel);
    color: var(--ink);
  }

  dialog::backdrop {
    background: rgb(28 36 33 / 45%);
  }

  form,
  label,
  .edu-overrides {
    display: grid;
    gap: 0.45rem;
    min-width: 0;
  }

  form {
    gap: 0.85rem;
  }

  .edu-overrides {
    padding-top: 0.65rem;
    border-top: 1px solid var(--line);
  }

  .edu-row {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: end;
    gap: 0.5rem;
  }

  h2,
  h3,
  p {
    margin: 0;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
