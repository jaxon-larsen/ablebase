<script lang="ts">
  import { checkForUpdates, updaterState } from "$lib/updater.svelte";
  import { onMount } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { api, type Template } from "$lib/api";
  import { changes, ask } from "$lib/changes.svelte";
  let templates = $state<Template[]>([]),
    current = $state(""),
    message = $state(""),
    error = $state("");
  let model = $state<Awaited<ReturnType<typeof api<"embed.status">>>>();
  let history = $state<Awaited<ReturnType<typeof api<"library.revisions">>>>();
  async function run(fn?: () => Promise<unknown>) {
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
      error = String(e);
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
  function download(portfolio: boolean) {
    return run(async () => {
      const path = await save({
        defaultPath: portfolio ? "portfolio.json" : "library.zip",
      });
      if (!path) return;
      await api(portfolio ? "portfolio.export" : "library.backup", { path });
      message = "Saved " + path;
    });
  }
</script>

<h1>Settings</h1>
{#if error}<p class="err" role="alert">{error}</p>{/if}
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
    <div class="row">
      <button onclick={() => download(false)}>Back up library</button><button
        onclick={() => download(true)}
      >
        Export portfolio
      </button>
    </div>
    <details>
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
    <details>
      <summary>Recent shared changes</summary>
      {#each history?.items ?? [] as r}
        <div class="row">
          <strong>{r.action} · {r.target_id}</strong><small>
            {r.created_at}
          </small>
          <button
            onclick={async () => {
              if (await ask("Revert this shared change in the library?"))
                void run(() => api("library.revert", { id: r.id }));
            }}
          >
            Revert
          </button>
        </div>
      {/each}
    </details>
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
      {#if updaterState.appVersion}<span>Ablebase {updaterState.appVersion}</span>{/if}
    </div>
    <div class="row">
      <button
        disabled={["checking", "downloading", "installing"].includes(updaterState.status)}
        onclick={() => checkForUpdates()}
      >Check for updates</button>
      <span role="status">
        {#if updaterState.status === "checking"}Checking for updates…
        {:else if updaterState.status === "available"}Version {updaterState.availableVersion} is available.
        {:else if updaterState.status === "up-to-date"}Ablebase is up to date.
        {:else if updaterState.status === "downloading"}Downloading update…
        {:else if updaterState.status === "installing"}Installing update…
        {:else if updaterState.status === "error"}<span class="err">{updaterState.error}</span>
        {:else if updaterState.configured === false}Update checks are unavailable in this build.
        {/if}
      </span>
    </div>
  </section>
</fieldset>
