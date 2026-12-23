<script lang="ts">
  import { onMount } from "svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { atPath, type Info, type Conversion } from "$lib/api";
  import { changes } from "$lib/changes.svelte";

  let {
    source,
    finish,
    cancel,
  }: {
    source: Info & { converted_to?: string };
    finish: (path: string, message: string) => Promise<void>;
    cancel: () => void;
  } = $props();

  let destination = $state("");
  let error = $state("");
  let loading = $state(false);
  let preview = $state<Conversion>();

  const aliasItems = (list: unknown[] = []) =>
    list.map((item) => {
      if (item && typeof item === "object") {
        const row = item as Record<string, unknown>;
        return `${String(row.alias ?? "")} → ${String(row.target ?? row.skill_id ?? "")}`;
      }
      return String(item);
    });

  async function chooseDestination() {
    const path = await save({
      defaultPath: destination || undefined,
      filters: [{ name: "SQLite library", extensions: ["db"] }],
    });
    if (typeof path !== "string") return;
    destination = path;
    await run(false);
  }

  async function run(apply = false) {
    loading = !apply;
    changes.busy = true;
    error = "";
    try {
      const result = await atPath(source.db_path, "library.upgrade", {
        destination: destination || undefined,
        ...(apply ? { confirm: true, preview_id: preview?.preview_id } : {}),
      });
      if (result.status === "preview") {
        destination = result.destination;
        preview = result;
      } else {
        changes.busy = false;
        await finish(
          result.destination,
          `Upgraded to ${result.destination}. Original kept at ${source.db_path}.`,
        );
      }
    } catch (e) {
      preview = undefined;
      error = String(e);
    } finally {
      loading = false;
      changes.busy = false;
    }
  }

  onMount(() => {
    if (!source.converted_to) void run(false);
  });
</script>

<div class="panel upgrade-card stack">
  <h1>Upgrade library</h1>

  {#if source.converted_to}
    <p>
      This library was already upgraded. Update any scripts or shortcuts that
      still point to the old file.
    </p>
    <p class="path muted" title={source.converted_to}>{source.converted_to}</p>
    <div class="actions">
      <button type="button" onclick={cancel}>Cancel</button>
      <button
        type="button"
        class="primary"
        onclick={() => finish(source.converted_to!, "")}
      >
        Open upgraded library
      </button>
    </div>
  {:else}
    <p>
      Ablebase will copy your entries, bullets, links, and matching skill
      aliases into a new file. Your original file stays untouched with its old
      drafts and history.
    </p>

    <fieldset class="stack" disabled={changes.busy}>
      {#if preview}
        <div class="summary" role="status">
          <div>
            <strong>Copied</strong>
            <span class="muted">
              {preview.entries} entries · {preview.bullets} bullets · {preview.links}
              links{#if preview.aliases.transferred.length}
                · {preview.aliases.transferred.length} aliases
              {/if}
            </span>
          </div>
          <div>
            <strong>Left in original</strong>
            <span class="muted">
              {preview.drafts} drafts · {preview.postings} postings · {preview.presets}
              presets · {preview.revisions} history items
            </span>
          </div>
        </div>

        <div class="dest-row">
          <div>
            <strong>New file</strong>
            <p class="path muted" title={destination}>{destination}</p>
          </div>
          <button type="button" onclick={chooseDestination}>Change…</button>
        </div>

        {#if preview.warning}
          <p class="warn">{preview.warning}</p>
        {/if}
        {#if preview.ABLEBASE_DB}
          <p class="warn">
            <code>ABLEBASE_DB</code> is set to <code>{preview.ABLEBASE_DB}</code>
            and will keep selecting that path until updated.
          </p>
        {/if}

        {#if preview.aliases.transferred.length || preview.aliases.duplicates.length || preview.aliases.conflicts.length || preview.aliases.unmatched.length}
          <details>
            <summary>
              Aliases ({preview.aliases.transferred.length} copied,
              {preview.aliases.unmatched.length} unmatched{#if preview.aliases.conflicts.length},
                {preview.aliases.conflicts.length} conflicts
              {/if})
            </summary>
            <div class="stack alias-groups">
              {#if preview.aliases.transferred.length}
                <div>
                  <strong>Copied</strong>
                  <ul>
                    {#each aliasItems(preview.aliases.transferred) as row}
                      <li>{row}</li>
                    {/each}
                  </ul>
                </div>
              {/if}
              {#if preview.aliases.conflicts.length}
                <div>
                  <strong>Conflicts (skipped)</strong>
                  <ul>
                    {#each aliasItems(preview.aliases.conflicts) as row}
                      <li>{row}</li>
                    {/each}
                  </ul>
                </div>
              {/if}
              {#if preview.aliases.unmatched.length}
                <div>
                  <strong>Unmatched (skipped)</strong>
                  <ul>
                    {#each aliasItems(preview.aliases.unmatched) as row}
                      <li>{row}</li>
                    {/each}
                  </ul>
                </div>
              {/if}
              {#if preview.aliases.duplicates.length}
                <div>
                  <strong>Already present</strong>
                  <ul>
                    {#each aliasItems(preview.aliases.duplicates) as row}
                      <li>{row}</li>
                    {/each}
                  </ul>
                </div>
              {/if}
            </div>
          </details>
        {/if}
      {:else if loading}
        <p class="muted" role="status">Checking library…</p>
      {/if}

      {#if error}
        <p role="alert" class="err">{error}</p>
      {/if}

      <div class="actions">
        <button type="button" onclick={cancel}>Cancel</button>
        {#if preview}
          <button type="button" class="primary" onclick={() => run(true)}>
            Upgrade
          </button>
        {:else if !loading}
          <button type="button" class="primary" onclick={() => run(false)}>
            Retry
          </button>
        {/if}
      </div>
    </fieldset>
  {/if}
</div>

<style>
  .upgrade-card {
    max-width: 36rem;
    margin: 2rem auto;
    padding: 1.5rem;
    box-shadow: 0 2px 10px rgba(28, 36, 33, 0.05);
  }
  .path {
    font-size: 0.88rem;
    overflow-wrap: anywhere;
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
    gap: 0.75rem;
    padding: 0.85rem 1rem;
    background: var(--paper);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .summary div,
  .dest-row div {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
  }
  .summary strong,
  .dest-row strong {
    font-size: 0.9rem;
  }
  .summary span {
    font-size: 0.88rem;
  }
  .dest-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.65rem 0.85rem;
    background: var(--paper);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .alias-groups ul {
    margin: 0.25rem 0 0;
    padding-left: 1.2rem;
    font-size: 0.9rem;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.6rem;
    padding-top: 0.25rem;
  }
</style>
