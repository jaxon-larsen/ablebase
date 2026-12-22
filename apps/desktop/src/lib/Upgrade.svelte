<script lang="ts">
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { atPath, type Info, type Conversion } from "$lib/api";
  import { ask, changes } from "$lib/changes.svelte";

  let {
    source,
    finish,
    cancel,
  }: {
    source: Info & { converted_to?: string };
    finish: (path: string, message: string) => Promise<void>;
    cancel: () => void;
  } = $props();
  let destination = $state(""),
    reader = $state(""),
    recovery = $state(""),
    error = $state("");
  let preview = $state<Conversion>();
  async function choose(kind: "destination" | "reader" | "recovery") {
    const path =
      kind === "destination"
        ? await save({
            defaultPath: "converted.db",
            filters: [{ name: "SQLite", extensions: ["db"] }],
          })
        : await open({ directory: kind === "recovery", multiple: false });
    if (typeof path !== "string") return;
    preview = undefined;
    if (kind === "destination") destination = path;
    if (kind === "reader") reader = path;
    if (kind === "recovery") recovery = path;
  }
  async function run(apply = false) {
    if (
      apply &&
      !(await ask(
        "Keep the original and use the converted library as the active library?",
      ))
    )
      return;
    changes.busy = true;
    error = "";
    try {
      const result = await atPath(source.db_path, "library.upgrade", {
        destination: destination || undefined,
        reader: recovery ? undefined : reader || undefined,
        recovery_dir: recovery || undefined,
        ...(apply ? { confirm: true, preview_id: preview?.preview_id } : {}),
      });
      if (result.status === "preview") {
        destination = result.destination;
        preview = result;
      } else {
        changes.busy = false;
        await finish(
          result.destination,
          "Original kept at " +
            source.db_path +
            ". " +
            (result.recovery_dir
              ? "Recovery files at " + result.recovery_dir + ". "
              : "") +
            "Repoint explicit paths, including ABLEBASE_DB, before opening again.",
        );
      }
    } catch (e) {
      preview = undefined;
      error = String(e);
    } finally {
      changes.busy = false;
    }
  }
</script>

<fieldset class="panel stack" disabled={changes.busy}>
  <h1>Upgrade library</h1>
  <p>Schema {source.schema_version} · {source.db_path}</p>
  {#if source.converted_to}
    <p>
      This library was converted to {source.converted_to}. Update any explicit
      paths to open the new file.
    </p>
    <button class="primary" onclick={() => finish(source.converted_to!, "")}>
      Open converted library
    </button>
  {:else}
    <p>
      Close other clients first. Your evidence goes into a new file. Drafts,
      postings, confirmations, presets, settings and histories stay in the
      original. The new library starts with Professional.
    </p>
    <label>
      Destination<input
        placeholder="Suggest an unused path on preview"
        bind:value={destination}
        oninput={() => (preview = undefined)}
      />
    </label>
    <div class="row">
      <button onclick={() => choose("destination")}>Choose new file…</button>
    </div>
    {#if !recovery}
      <label>
        Previous CLI<input
          placeholder="Use retained v0.2.2 if available"
          bind:value={reader}
          oninput={() => (preview = undefined)}
        />
      </label>
      <div class="row">
        <button onclick={() => choose("reader")}>Select reader…</button><small>
          Keep the verified v0.2.2 runtime beside it.
        </small>
      </div>
    {/if}
    <details open={!!recovery}>
      <summary>Finish an interrupted activation</summary>
      <p>
        Enter the published destination above and choose the recovery folder
        containing manifest.json.
      </p>
      <label>
        Recovery folder<input
          bind:value={recovery}
          oninput={() => (preview = undefined)}
        />
      </label>
      <button onclick={() => choose("recovery")}>Choose folder…</button>
    </details>
    {#if preview}
      <p role="status">
        {preview.entries} entries, {preview.bullets} bullets and {preview.links} links
        will carry over.
      </p>
      <p>
        Left behind · {preview.drafts} drafts, {preview.postings} postings, {preview.presets}
        presets and {preview.revisions} revisions.
      </p>
      <p>
        Aliases · {preview.aliases.transferred.length} transferred, {preview
          .aliases.duplicates.length} duplicates, {preview.aliases.conflicts
          .length} conflicts and {preview.aliases.unmatched.length} unmatched.
      </p>
      {#if preview.warning}<p>{preview.warning}</p>{/if}
      {#if preview.ABLEBASE_DB}<p>
          ABLEBASE_DB will still select {preview.ABLEBASE_DB}.
        </p>{/if}
      <details>
        <summary>Aliases, previous settings and verification details</summary>
        <pre>{JSON.stringify(preview, null, 2)}</pre>
      </details>
      {#if !preview.reader_available}<p class="err">
          Choose the previous CLI to continue.
        </p>{/if}
    {/if}
    <div class="row">
      <button class="primary" onclick={() => run()}>Preview upgrade</button>
      {#if preview?.reader_available}<button onclick={() => run(true)}>
          {recovery ? "Finish activation" : "Convert and activate"}
        </button>{/if}
    </div>
  {/if}
  {#if error}<p role="alert" class="err">{error}</p>{/if}
  <div><button onclick={cancel}>Cancel</button></div>
</fieldset>

<style>
  fieldset {
    min-width: 0;
    max-width: 48rem;
    margin: auto;
    overflow-wrap: anywhere;
  }
  pre {
    white-space: pre-wrap;
    max-height: 18rem;
    overflow: auto;
  }
</style>
