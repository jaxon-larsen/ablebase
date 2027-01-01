<script lang="ts">
  import { type Descriptor, type Fields } from "$lib/api";
  import { linkKeys, type EntryForm } from "$lib/entryForm";
  import { eventDates } from "$lib/text";
  let {
    draft = $bindable(),
    descriptor,
  }: { draft: EntryForm; descriptor?: Descriptor } = $props();
  const labels: Fields = {
    start_date: "Start date",
    end_date: "End date",
    started: "First used",
    years: "Years of experience",
    expires: "Expiration date",
    graduation: "Graduation date",
    aliases: "Other names for this skill",
    needs_context: "Require a nearby word",
    coauthors: "Coauthors",
    code: "Course code",
    notes: "Private notes",
    project_type: "Project type",
  };
  const hints: Fields = {
    aliases: "For Kubernetes, add K8s to match either spelling in job postings.",
    needs_context: "For R, add statistics to require it within 40 characters of R. Leave blank to match R anywhere.",
  };
  const fields = $derived(
    (descriptor?.fields ?? [{ name: "title", label: "Title" }])
      .filter((f) => !linkKeys.includes(f.name) && f.name !== "notes")
      .sort(
        (a, b) =>
          Number(a.name.endsWith("_date")) - Number(b.name.endsWith("_date")),
      ),
  );
  const more = $derived(
    fields.filter(
      (f) =>
        f.detail &&
        draft.kind === "skill" &&
        !["category", "heading"].includes(f.name),
    ),
  );
  const required = [
    "title",
    "organization",
    "full_name",
    "institution",
    "name",
    "code",
  ];
</script>

{#snippet field(f: Descriptor["fields"][number])}
  {@const key = f.name}
  <label
    class:wide={f.multiline ||
      ["aliases", "coauthors", "needs_context"].includes(key)}
  >
    {key === "date" ? eventDates[draft.kind] ?? f.label : labels[key] ?? f.label}
    {#if f.multiline}
      <textarea rows="3" bind:value={draft.values[key]}></textarea>
    {:else if key === "skill_kind"}
      <select
        value={draft.values[key] || "skill"}
        onchange={(e) => (draft.values[key] = e.currentTarget.value)}
      >
        <option value="skill">Skill</option><option value="tool">Tool</option>
      </select>
    {:else if key === "years"}
      <input
        type="number"
        min="0"
        step="any"
        value={draft.values[key]}
        oninput={(e) => (draft.values[key] = e.currentTarget.value)}
      />
    {:else}
      <input
        required={required.includes(key) &&
          !(key === "institution" && draft.kind === "class")}
        placeholder={key === "start_date"
          ? "YYYY-MM"
          : key === "end_date"
            ? "YYYY-MM or Present"
            : key === "started" ? "YYYY or YYYY-MM"
            : ["aliases", "coauthors", "needs_context"].includes(key)
              ? "Separate with commas"
              : undefined}
        aria-describedby={hints[key] ? "hint-" + key : undefined}
        bind:value={draft.values[key]}
      />
    {/if}
  </label>
  {#if hints[key]}
    <small class="wide muted" id={"hint-" + key}>{hints[key]}</small>
  {/if}
{/snippet}
<div class="facts">
  {#each fields.filter((f) => !more.includes(f)) as f}{@render field(f)}{/each}
</div>
{#if more.length}
  <div class="facts">
    {#each more.filter((f) => !hints[f.name]) as f}{@render field(f)}{/each}
  </div>
  <details open={!!(draft.exact || draft.values.aliases || draft.values.needs_context)}>
    <summary>Job matching</summary>
    <div class="facts">
      {#each more.filter((f) => hints[f.name]) as f}{@render field(f)}{/each}
      {#if draft.kind === "skill"}<label
          ><input type="checkbox" bind:checked={draft.exact} />Match exact case</label
        >{/if}
    </div>
  </details>
{/if}

<style>
  small {
    margin-top: -0.65rem;
    font-size: 0.87rem;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.85rem 1rem;
  }
  .wide,
  .facts label:last-child:nth-child(odd) {
    grid-column: 1/-1;
  }
  @media (max-width: 530px) {
    .facts {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
