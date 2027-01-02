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
      if (
        (r.original?.hidden && r.destination === "library") ||
        !["resume", "both"].includes(r.destination)
      )
        continue;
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

{#if draft.kind !== "profile" && !custom}
  <details open={!!draft.values.notes}>
    <summary>Private notes</summary>
    <small class="muted">For your reference only. Never included in a résumé or portfolio.</small>
    <textarea aria-label="Private notes" placeholder="Reminders or details to verify"
      bind:value={draft.values.notes}></textarea>
  </details>
  <div class="portfolio stack">
    <label>
      <input type="checkbox" bind:checked={draft.portfolio} />
      Show this entry in portfolio
    </label>
    {#if !draft.portfolio}
      <small class="muted">The entry, description, fields and bullets are hidden. Your choices are saved.</small>
    {/if}
    {#if draft.portfolio || draft.description}
      <details open={!!draft.description}>
        <summary>Portfolio description</summary>
        <small class="muted">An introduction for your portfolio only. Use bullets for achievements you want on a résumé.</small>
        <textarea aria-label="Portfolio description" placeholder="A public introduction for this entry"
          bind:value={draft.description}></textarea>
      </details>
    {/if}
  </div>
{:else if custom}
  <p class="muted">Portfolio export skips custom types.</p>
  {#if draft.description}
    <label>Saved description<textarea bind:value={draft.description}></textarea></label>
  {/if}
{:else}
  <p class="muted">Portfolio includes your profile and email. Phone is omitted.</p>
{/if}

<details class="publication">
  <summary>{draft.kind === "profile" ? "Résumé preview" : "Résumé preferences"}</summary>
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
      <details class="sample" open={draft.kind === "profile"}>
        <summary>Preview résumé content</summary>
        <p>{printable.join(" · ")}</p>
        {#each draft.bullets.filter((b) => !b.exclude && b.text.trim()) as b (b.id ?? b)}<p>
            • {b.text}
          </p>{/each}
      </details>
    {/if}
    {#if hidden.length}<small class="muted"
        >Omitted from automatic drafts · {hidden.join(", ")}</small
      >{/if}
  </div>
</details>

<style>
  .portfolio {
    border-top: 1px solid var(--line);
    padding-top: 0.85rem;
  }
  .portfolio details {
    padding: 0 0 0 1.55rem;
    border: 0;
  }
  .portfolio summary,
  .sample summary {
    font-size: 0.93rem;
    font-weight: 500;
  }
  .sample {
    overflow-wrap: anywhere;
  }
</style>
