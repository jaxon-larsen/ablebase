<script lang="ts">
  import PortfolioPreview from "$lib/components/PortfolioPreview.svelte";
  import { checkForUpdates, updaterState } from "$lib/updater.svelte";
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import {
    api,
    ApiError,
    type RevertPreview,
    type RecoverySummary,
    type Template,
  } from "$lib/api";
  import { changes, ask } from "$lib/changes.svelte";
  import { fieldLabel } from "$lib/text";
  let templates = $state<Template[]>([]),
    current = $state(""),
    message = $state(""),
    error = $state("");
  let model = $state<Awaited<ReturnType<typeof api<"embed.status">>>>();
  let history = $state<Awaited<ReturnType<typeof api<"library.revisions">>>>();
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
        : "Reverted change for " + target.target_id + ".";
    });
  }
  async function run(fn?: () => Promise<unknown>) {
    if (changes.busy) return;
    changes.busy = true;
    error = "";
    message = "";
    try {
      if (fn) await fn();
      current = (await api("library.settings")).default_template_id;
      templates = (await api("template.list")).templates;
      model = await api("embed.status");
      history = await api("library.revisions");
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
    void run();
  });
  let archive = $state(""),
    mode = $state("merge");
  let preview = $state<Awaited<ReturnType<typeof api<"library.restore">>>>();
  async function restore(apply = false) {
    if (
      apply &&
      !(await ask(
        mode === "replace"
          ? "Replace this library after saving a verified backup?"
          : "Merge imported evidence into this library?",
      ))
    )
      return;
    await run(async () => {
      if (!apply && !archive) {
        const file = await open({
          multiple: false,
          filters: [{ name: "Library backup", extensions: ["zip"] }],
        });
        if (typeof file !== "string") return;
        archive = file;
      }
      const preview_id = preview?.preview_id;
      preview = undefined;
      const result = await api("library.restore", {
        path: archive,
        mode,
        ...(apply ? { preview_id, confirm: true } : {}),
      });
      if (!apply) {
        preview = result;
        return;
      }
      archive = "";
      message = result.backup
        ? "Restored library. Prior library backed up at " + result.backup
        : "Merged evidence. Current drafts kept.";
    });
  }
  function backup() {
    return run(async () => {
      const path = await save({
        defaultPath: "library.zip",
      });
      if (!path) return;
      await api("library.backup", { path });
      message = "Saved " + path;
    });
  }
</script>

<h1>Settings</h1>
{#if error && !revertPreview}<p class="err" role="alert">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
<fieldset disabled={changes.busy} class="stack">
  <section class="panel stack">
    <h2>Library</h2>
    <label>
      Default template<select
        value={current}
        onchange={(e) => {
          const default_template_id = e.currentTarget.value;
          void run(() => api("library.settings", { default_template_id }));
        }}
      >
        {#each templates as t}<option value={t.template_id}>
            {t.name}
          </option>{/each}
      </select>
    </label>
    {#each templates.filter((t) => !t.built_in) as t}
      <div class="row">
        <strong>{t.name}</strong><button
          class="danger"
          onclick={async () => {
            if (await ask("Delete template " + t.name + "?"))
              void run(() =>
                api("template.delete", {
                  template_id: t.template_id,
                  expected_revision: t.revision,
                }),
              );
          }}
        >
          Delete template
        </button>
      </div>
    {/each}
    <div class="row" id="backup">
      <button onclick={backup}>Back up library</button>
    </div>
    <details id="restore" open={page.url.hash === "#restore"}>
      <summary>Restore from ZIP</summary>
      <div class="stack">
        <label>
          Archive path
          <div class="row">
            <input
              bind:value={archive}
              oninput={() => (preview = undefined)}
              placeholder="Choose a ZIP backup"
            />
            <button type="button" onclick={() => restore()}>Browse…</button>
          </div>
        </label>
        <label>
          Restore mode<select
            bind:value={mode}
            onchange={() => (preview = undefined)}
          >
            <option value="merge">
              Merge evidence and keep current drafts
            </option>
            <option value="replace">Back up and replace library</option>
          </select>
        </label>
        {#if archive && !preview}
          <div><button onclick={() => restore()}>Preview restore</button></div>
        {/if}
        {#if preview}
          <p role="status">
            ZIP v{preview.format_version} · {preview.entries} entries and {preview.bullets}
            bullets.
          </p>
          {#if preview.format_version < 3}
            <p>
              Skip {preview.skipped.drafts} drafts, {preview.skipped.postings} postings,
              {preview.skipped.presets} presets and old settings. {mode ===
              "replace"
                ? "Replacement starts without drafts."
                : ""}
            </p>
          {:else if mode === "replace"}<p>
              Restore {preview.resumes} résumés and their histories. Exported files
              remain separate.
            </p>
          {:else}<p>
              Skip {preview.resumes} archived résumés, templates and histories.
            </p>{/if}
          <div>
            <button
              class:danger={mode === "replace"}
              onclick={() => restore(true)}
            >
              {mode === "replace" ? "Back up and replace" : "Merge evidence"}
            </button>
          </div>
        {/if}
      </div>
    </details>
    <details id="history" open={page.url.hash === "#history"}>
      <summary>Recent shared changes</summary>
      {#each history?.items ?? [] as r}
        <div class="row">
          <strong>{r.action} · {r.target_id}</strong><small>
            {r.created_at}
          </small>
          {#if r.can_revert}
            <button onclick={() => openRevert(r.id)}>Review revert</button>
          {/if}
        </div>
      {/each}
    </details>
  </section>
  <section class="panel row">
    <h2>Portfolio</h2>
    <PortfolioPreview />
  </section>
  {#if model}
    <section class="panel stack">
      <h2>Local ranking</h2>
      <p>
        {model.enabled ? "Lightweight" : "Lexical"}
        {model.override_reason ?? ""} · {model.ready
          ? "Ready"
          : model.cached
            ? "Model cached"
            : "No cached model"}
      </p>
      <p class="muted">{model.cache_dir}</p>
      <div class="row">
        <button
          onclick={() =>
            run(() =>
              api(model?.saved_enabled ? "embed.disable" : "embed.enable"),
            )}
        >
          {model.saved_enabled ? "Disable" : "Enable"} lightweight ranking
        </button>
        <button
          disabled={!model.enabled}
          onclick={() => run(() => api("embed.preflight"))}
        >
          Prepare model (about 40 MB)
        </button>
        <button
          disabled={!model.can_delete}
          onclick={async () => {
            if (await ask("Delete downloaded model files?"))
              void run(() => api("embed.delete"));
          }}
        >
          Delete cached model
        </button>
      </div>
    </section>
  {/if}
  <section class="panel stack">
    <div class="row">
      <h2>App updates</h2>
      {#if updaterState.appVersion}<span
          >Ablebase {updaterState.appVersion}</span
        >{/if}
    </div>
    <div class="row">
      <button
        disabled={["checking", "downloading", "installing"].includes(
          updaterState.status,
        )}
        onclick={() => checkForUpdates()}>Check for updates</button
      >
      <span role="status">
        {#if updaterState.status === "checking"}Checking for updates…
        {:else if updaterState.status === "available"}Version {updaterState.availableVersion}
          is available.
        {:else if updaterState.status === "up-to-date"}Ablebase is up to date.
        {:else if updaterState.status === "downloading"}Downloading update…
        {:else if updaterState.status === "installing"}Installing update…
        {:else if updaterState.status === "error"}<span class="err"
            >{updaterState.error}</span
          >
        {:else if updaterState.configured === false}Update checks are
          unavailable in this build.
        {/if}
      </span>
    </div>
  </section>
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
      <h2 id="revert-title">
        Revert {revertPreview.action.replaceAll("_", " ")} · {revertPreview.target_id}
      </h2>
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
