<script lang="ts">
  import type { EntryForm } from "$lib/entryForm";
  import { primary, split, type Descriptor, type Entry } from "$lib/api";
  let {
    draft = $bindable(),
    custom,
    hidden,
    entries,
    descriptor,
  }: {
    draft: EntryForm;
    custom: boolean;
    hidden: string[];
    entries: Entry[];
    descriptor?: Descriptor;
  } = $props();
  const printable = $derived.by(() => {
    const v = draft.values;
    const keys = descriptor
      ? descriptor.fields.filter((f) => f.printable).map((f) => f.name)
      : ["title"];
    const lines = keys.map((k) => v[k]).filter(Boolean);
    for (const r of draft.rows) {
      if (!["resume", "both"].includes(r.destination)) continue;
      if (r.original?.role === "skills") {
        for (const id of split(r.value)) {
          const skill = entries.find(
            (e) => e.preset === "skill" && e.id === id,
          );
          if (skill) lines.push(primary(skill));
        }
        continue;
      }
      lines.push(
        r.kind === "link" && !r.original?.role
          ? r.label
          : r.original?.value !== undefined
            ? r.value
            : r.label + ": " + r.value,
      );
    }
    return lines;
  });
</script>

<details class="publication">
  <summary>Résumé &amp; portfolio</summary>
  <div class="stack">
    {#if draft.kind !== "profile"}
      <div class="fields">
        <label
          >Résumé preference
          <select bind:value={draft.preference}>
            <option value={0}>Automatic</option>
            <option value={-1}>Prefer</option>
            <option value={1}>Deprioritize</option>
          </select>
        </label>
        <label
          ><input type="checkbox" bind:checked={draft.exclude} />Exclude from
          automatic drafts</label
        >
      </div>
    {/if}
    {#if printable.length}
      <div class="sample">
        <strong>Résumé content</strong>
        <p>{printable.join(" · ")}</p>
        {#each draft.bullets.filter((b) => !b.exclude && b.text.trim()) as b}<p>
            • {b.text}
          </p>{/each}
      </div>
    {/if}
    {#if hidden.length}<small class="muted"
        >Omitted from automatic drafts · {hidden.join(", ")}</small
      >{/if}
    {#if custom}
      <p class="muted">Portfolio export skips custom types.</p>
      {#if draft.description}<label
          >Saved description<textarea bind:value={draft.description}
          ></textarea></label
        >{/if}
    {:else if draft.kind !== "profile"}
      <label
        ><input type="checkbox" bind:checked={draft.portfolio} />Include in
        portfolio</label
      >
      <label
        >Public description<textarea bind:value={draft.description}
        ></textarea></label
      >
    {:else}
      <p class="muted">
        Portfolio includes your profile and email. Phone is omitted.
      </p>
    {/if}
  </div>
</details>

<style>
  .sample {
    border-left: 2px solid var(--line);
    padding-left: 0.85rem;
    overflow-wrap: anywhere;
  }
  .sample strong {
    font-size: 0.92rem;
  }
</style>
