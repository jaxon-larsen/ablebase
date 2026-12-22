<script lang="ts">
  import {
    type Placement,
    type Summary,
    type Params,
    split,
    api,
  } from "$lib/api";
  import { changes } from "$lib/changes.svelte";
  let {
    item,
    draft,
    done,
    cancel,
  }: {
    item: Placement;
    draft: Summary;
    done: () => Promise<void>;
    cancel: () => void;
  } = $props();
  let action = $state("create"),
    fields = $state<string[]>([]),
    links = $state<string[]>([]),
    skills = $state(""),
    kind = $state("project"),
    error = $state("");
  let preview =
    $state<Awaited<ReturnType<typeof api<"resume.save_evidence">>>>();
  let names = $derived(
    Object.keys(item.fields).filter((k) =>
      [
        "title",
        "organization",
        "location",
        "degree",
        "minor",
        "graduation",
        "issuer",
        "code",
        "semester",
        "venue",
        "status",
        "text",
        "name",
      ].includes(k),
    ),
  );
  function start() {
    action = item.source_id ? "update" : "create";
    fields = [...names];
    links = Object.keys(item.links).filter((k) =>
      ["url", "github"].includes(k),
    );
  }
  start();
  async function share(confirm = false) {
    changes.busy = true;
    error = "";
    try {
      const params: Params = {
        resume_id: draft.resume_id,
        expected_revision: draft.revision,
        action,
        placement_id: item.id,
        fields,
        links,
        skills: split(skills).map((name) => ({ name })),
      };
      if (item.kind === "entry" && action === "create") params.kind = kind;
      if (confirm && preview) {
        params.preview_id = preview.preview_id;
        params.confirm = true;
      }
      const result = await api("resume.save_evidence", params);
      if (result.applied) {
        changes.dirty = false;
        await done();
      } else preview = result;
    } catch (e) {
      error = String(e);
      preview = undefined;
    } finally {
      changes.busy = false;
    }
  }
</script>

<form
  class="stack"
  oninput={() => {
    preview = undefined;
    changes.dirty = true;
  }}
  onsubmit={(e) => {
    e.preventDefault();
    void share();
  }}
>
  <h3>Save to library</h3>
  <label>
    Shared change<select aria-label="Shared change" bind:value={action}>
      <option value="create">Save as new evidence</option>
      {#if item.source_id}<option value="update">
          Update library
        </option>{#if item.kind === "bullet"}<option value="alternative">
            Add alternative wording
          </option>{/if}{/if}
    </select>
  </label>
  {#if item.kind === "entry" && action === "create"}<label>
      Entry type<input bind:value={kind} />
    </label>{/if}
  {#each names as key}<label>
      <input type="checkbox" value={key} bind:group={fields} />{key} · {item
        .fields[key]}
    </label>{/each}
  {#each Object.keys(item.links).filter( (k) => ["url", "github"].includes(k) ) as key}<label>
      <input type="checkbox" value={key} bind:group={links} />{item.links[key]}
    </label>{/each}
  {#if item.kind !== "bullet"}<label>
      Skills to link (comma-separated)<input bind:value={skills} />
    </label>{/if}
  {#if preview}
    <strong>Proposed shared change</strong>
    {#if preview.reuse}
      <p>Reuse existing skill · {preview.reuse}</p>
    {:else}
      {#each Object.entries(preview.patch) as [field, value]}
        {@const before = preview.before?.data[field]}
        <div class="sub">
          <strong>{field.replaceAll("_", " ")}</strong>
          {#if action === "update" && before && before !== value}
            <p class="muted">Current · {before}</p>
          {/if}
          <p>{value || "Clear this field"}</p>
        </div>
      {/each}
    {/if}
    {#if preview.skills.length}
      <p>Link skills · {preview.skills.map((s) => s.name).join(", ")}</p>
    {/if}
    <p>
      Saved résumés keep their wording. Draft undo leaves library changes in
      place.
    </p>
    <button type="button" class="primary" onclick={() => share(true)}>
      Confirm library change
    </button>
  {:else}<button>Preview library change</button>{/if}
  {#if error}<p class="err">{error}</p>{/if}
  <button type="button" onclick={cancel}>Cancel</button>
</form>
