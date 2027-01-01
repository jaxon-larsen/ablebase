<script lang="ts">
  import { onMount } from "svelte";
  import { api, ApiError, primary, type RevertPreview, type RecoverySummary } from "$lib/api";
  import { changes } from "$lib/changes.svelte";
  import { fieldLabel } from "$lib/text";

  let heading: HTMLHeadingElement;
  let message = $state(""), error = $state("");
  let names = $state.raw(new Map<string, string>());
  const dates = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
  function when(value: string) {
    const parsed = new Date(value);
    return Number.isNaN(parsed.valueOf()) ? value : dates.format(parsed);
  }
  const actions: Record<string, string> = {
    link: "Linked", unlink: "Unlinked",
    create: "Added", entry_update: "Edited", delete: "Deleted",
    resume_edit_library: "Edited from a résumé", upsert: "Updated",
    replace_import: "Replaced library", revert: "Reverted",
  };
  function label(id: string, kind: string) {
    return names.get(id) ?? fieldLabel(kind) + " · " + id.slice(-8);
  }
  async function loadNames() {
    const library = await api("entry.list");
    const next = new Map<string, string>();
    for (const entry of library.entries) {
      next.set(entry.id, primary(entry));
      for (const bullet of entry.bullets)
        next.set(bullet.id, primary(entry) + " · " + bullet.text);
    }
    names = next;
  }
  let history = $state.raw<Awaited<ReturnType<typeof api<"library.revisions">>>>();
  let revertPreview = $state<RevertPreview>();
  let staleRevert = $state(false);
  let overwriteConflicts = $state(false);
  let revertDialog = $state<HTMLDialogElement>();
  $effect(() => {
    if (revertPreview) revertDialog?.showModal();
    else revertDialog?.close();
  });
  function formatValue(value: unknown): string {
    if (value == null || value === "") return "Empty";
    if (typeof value === "object") return JSON.stringify(value);
    return String(value);
  }
  function closeRevert() {
    if (changes.busy) return;
    revertPreview = undefined;
    staleRevert = overwriteConflicts = false;
    error = "";
  }
  async function openRevert(id: number) {
    await run(async () => {
      overwriteConflicts = false;
      revertPreview = await api("library.revert", { id });
      staleRevert = false;
    });
  }
  async function applyRevert() {
    if (!revertPreview || staleRevert) return;
    const target = revertPreview;
    const force = overwriteConflicts;
    await run(async () => {
      const result = await api("library.revert", {
        id: target.id,
        preview_id: target.preview_id,
        confirm: true,
        overwrite_conflicts: force,
      });
      revertPreview = undefined;
      overwriteConflicts = false;
      message = result.backup
        ? "Library restored. Recovery backup saved to " + result.backup
        : "Change reverted.";
    });
  }
  async function run(fn?: () => Promise<unknown>) {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    message = "";
    try {
      if (fn) await fn();
      if (!revertPreview) {
        history = await api("library.revisions");
        await loadNames();
      }
    } catch (e) {
      if (revertPreview && e instanceof ApiError && e.code === "conflict") {
        staleRevert = true;
        overwriteConflicts = false;
      }
      error = e instanceof Error ? e.message : String(e);
    } finally {
      changes.busy = false;
    }
  }
  onMount(() => {
    heading.focus();
    void run();
  });
</script>

<div class="row title">
  <h1 tabindex="-1" bind:this={heading}>Change history</h1>
  <a href="/">Back to Library</a>
</div>
<p class="muted">Changes to shared Library entries appear here. Use Undo in a résumé for draft edits.</p>
{#if error && !revertPreview}
  <div class="row err" role="alert">{error}<button onclick={() => run()}>Retry</button></div>
{/if}
{#if message}<p role="status">{message}</p>{/if}
<fieldset id="history" disabled={changes.busy}>
  {#if !history && changes.busy}
    <p role="status">Loading changes…</p>
  {:else if history}
    {#each history.items as r (r.id)}
      <div class="row record" data-action={r.action}>
        <div class="description">
          <strong>{actions[r.action] ?? fieldLabel(r.action)} {r.action === "replace_import" ? "" : r.target_kind.replaceAll("_", " ")}</strong>
          <time datetime={r.created_at}>{when(r.created_at)}</time>
          {#if r.action !== "replace_import"}
            <p>{label(r.target_id, r.target_kind)}</p>
          {/if}
          <details>
            <summary>Details</summary>
            <small>{r.target_id} · {r.source}</small>
          </details>
        </div>
        {#if r.can_revert}
          <button onclick={() => openRevert(r.id)}>Review revert</button>
        {/if}
      </div>
    {:else}
      <p>No changes yet.</p>
    {/each}
  {/if}
</fieldset>

{#snippet recovery(title: string, summary: RecoverySummary)}
  <div>
    <strong>{title}</strong>
    <p>{summary.entries} entries · {summary.templates} templates · {summary.receipts} receipts</p>
    {#each summary.resumes as draft}
      <p>{draft.label} · revision {draft.revision}</p>
    {:else}
      <p>No saved résumés</p>
    {/each}
  </div>
{/snippet}

<dialog
  bind:this={revertDialog}
  aria-labelledby="revert-title"
  oncancel={(e) => {
    e.preventDefault();
    closeRevert();
  }}
>
  {#if revertPreview}
    {@const id = revertPreview.id}
    <fieldset disabled={changes.busy} class="stack">
      <h2 id="revert-title">Review revert</h2>
      {#if revertPreview.action !== "replace_import"}
        <p>{label(revertPreview.target_id, revertPreview.target_kind)}</p>
      {/if}
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      {#if revertPreview.action === "replace_import"}
        <p class="warn">
          This replaces the entire library, including résumé edits and history.
          Ablebase will save a verified backup first.
        </p>
      {:else if revertPreview.legacy_full_snapshot}
        <p class="warn">
          This older revision restores a full snapshot. Review every field below
          before continuing.
        </p>
      {/if}
      {#if revertPreview.has_conflicts}
        <p class="warn">
          Some fields changed again after this revision. Confirming without
          override is blocked.
        </p>
      {/if}
      {#if revertPreview.diffs.length}
        <ul class="plain-list">
          {#each revertPreview.diffs as d}
            <li class="diff-row">
              {#if revertPreview.action === "replace_import"}
                {@render recovery("Current library", d.current as RecoverySummary)}
                {@render recovery("After revert", d.target as RecoverySummary)}
              {:else}
                <strong>
                  {fieldLabel(d.field)}
                  {#if d.privacy}<span class="badge">Visibility / publication</span>{/if}
                  {#if d.conflict}<span class="badge conflict">Changed since</span>{/if}
                </strong>
                <small class="muted">Current · {formatValue(d.current)}</small>
                <small>After revert · {formatValue(d.target)}</small>
              {/if}
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">No fields differ from this revision.</p>
      {/if}
      {#if !staleRevert && revertPreview.has_conflicts}
        <label>
          <input type="checkbox" bind:checked={overwriteConflicts} />
          Overwrite newer changes
        </label>
      {/if}
      <div class="row">
        <button type="button" onclick={closeRevert}>Cancel</button>
        {#if staleRevert}
          <button type="button" class="primary" onclick={() => openRevert(id)}>Refresh preview</button>
        {:else}
        <button
          type="button"
          class="danger"
          disabled={changes.busy ||
            (revertPreview.has_conflicts && !overwriteConflicts)}
          onclick={() => void applyRevert()}
        >
          Apply revert
        </button>
        {/if}
      </div>
    </fieldset>
  {/if}
</dialog>

<style>
  .title {
    border-bottom: 2px solid var(--ink);
    padding-bottom: 1rem;
    margin-bottom: 1rem;
  }
  h1:focus {
    outline: none;
  }
  #history {
    margin-top: 1rem;
  }
  .record {
    padding-block: 1rem;
    border-top: 1px solid var(--line);
  }
  .description {
    flex: 1 1 18rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  time {
    margin-left: 0.6rem;
    font-size: 0.9rem;
    color: var(--ink-muted);
  }
  .description p {
    margin: 0.2rem 0;
    font: 1.15rem/1.45 var(--font-display);
  }
  details {
    border: none;
    padding: 0;
  }
  summary {
    width: fit-content;
    color: var(--ink-muted);
    font-size: 0.86rem;
    font-weight: 400;
  }
  .plain-list {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 0.45rem;
    max-height: 18rem;
    overflow: auto;
  }
  .plain-list li {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--line);
    padding-bottom: 0.35rem;
  }
  .plain-list li.diff-row {
    display: grid;
    justify-content: stretch;
    overflow-wrap: anywhere;
  }
  .badge {
    font-size: 0.78rem;
    font-weight: 500;
    color: var(--accent-hover);
    margin-left: 0.35rem;
  }
  .badge.conflict {
    color: var(--danger);
  }
  dialog {
    max-width: 36rem;
    width: min(36rem, calc(100vw - 2rem));
  }
</style>
