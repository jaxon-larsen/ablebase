<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Density, type ResumeSelection } from "$lib/api";

  type EducationItem = {
    id: string;
    institution: string;
    degree?: string | null;
    graduation?: string | null;
  };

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
  let gradDrafts = $state<Record<string, string>>({});
  let originalGrads = $state<Record<string, string | undefined>>({});
  // What the form showed when it opened; Apply only sends fields that differ from these.
  let initialLabel = $state("");
  let initialDensity = $state<Density>("standard");
  let initialGrads = $state<Record<string, string>>({});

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
      const fields = sel.presentation.fields ?? {};
      const drafts: Record<string, string> = {};
      const originals: Record<string, string | undefined> = {};
      for (const edu of visibleEdu) {
        const key = `${edu.id}/graduation`;
        const override = fields[key];
        originals[key] = override;
        drafts[key] = override !== undefined ? override : (edu.graduation ?? "");
      }
      gradDrafts = drafts;
      originalGrads = originals;
      initialGrads = { ...drafts };
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function clearGraduation(edu: EducationItem) {
    if (busy) return;
    const key = `${edu.id}/graduation`;
    busy = true;
    error = "";
    try {
      await api("resume.edit", {
        selection_id: selectionId,
        target: key,
        scope: "once",
        field: "clear_field_override",
      });
      await onSaved();
      await load();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    error = "";
    let saved = 0;
    try {
      // Send only what changed, so an untouched draft keeps following library defaults
      // (e.g. a later change to the default density).
      if (label.trim() !== initialLabel.trim()) {
        await api("resume.edit", {
          selection_id: selectionId,
          target: "label",
          scope: "once",
          field: "label",
          text: label,
        });
        saved++;
      }
      if (density !== initialDensity) {
        await api("resume.edit", {
          selection_id: selectionId,
          target: "density",
          scope: "once",
          field: "density",
          text: density,
        });
        saved++;
      }
      for (const edu of educations) {
        const key = `${edu.id}/graduation`;
        const nextVal = (gradDrafts[key] ?? "").trim();
        if (nextVal === (initialGrads[key] ?? "").trim()) continue;
        const libVal = (edu.graduation ?? "").trim();
        const hadOverride = originalGrads[key] !== undefined;
        if (nextVal === libVal) {
          if (!hadOverride) continue;
          await api("resume.edit", {
            selection_id: selectionId,
            target: key,
            scope: "once",
            field: "clear_field_override",
          });
        } else {
          await api("resume.edit", {
            selection_id: selectionId,
            target: key,
            scope: "once",
            field: "field_override",
            text: nextVal,
          });
        }
        saved++;
      }
      if (saved > 0) await onSaved();
      dialog.close();
    } catch (e) {
      error = saved > 0
        ? `Saved ${saved} change${saved === 1 ? "" : "s"}, then failed: ${String(e)}`
        : String(e);
      if (saved > 0) {
        // Show the partial save in the preview and reset the form to what is now stored.
        await onSaved().catch(() => {});
        await load();
      }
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
  <form onsubmit={save}>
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
          <h3>Graduation display (this resume only)</h3>
          {#each educations as edu (edu.id)}
            {@const key = `${edu.id}/graduation`}
            <div class="edu-row">
              <label>
                <span>{edu.institution}{edu.degree ? ` — ${edu.degree}` : ""}</span>
                <input
                  bind:value={gradDrafts[key]}
                  disabled={busy}
                  placeholder="Leave blank to hide date on this draft"
                />
              </label>
              {#if originalGrads[key] !== undefined}
                <button type="button" disabled={busy} onclick={() => clearGraduation(edu)}>
                  Reset
                </button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    {/if}

    {#if error}
      <p class="err" role="alert">{error}</p>
    {/if}

    <footer>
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
