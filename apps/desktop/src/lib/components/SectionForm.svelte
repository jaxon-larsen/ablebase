<script lang="ts">
  import { type Section, split } from "$lib/api";
  let { section = $bindable(), choices }: { section: Section; choices: Section[] } = $props();
  const types = $derived(new Map(choices.flatMap((choice) =>
    choice.sources.map((key) => [key, key === "bullet" ? "Individual bullets"
      : key === "other" ? "All custom types" : choice.title] as const),
  )));
  function setSources(values: string[]) {
    section.sources = [...new Set(values)];
    if (!values.includes("skill")) {
      section.linked_only = false;
      section.skill_target = null;
      section.max_skills_per_heading = null;
    }
    if (!values.includes("class")) section.min_course_number = null;
  }
  const caps = [
    ["max_entries", "Max entries"],
    ["max_bullets", "Total bullets"],
    ["per_entry", "Bullets per entry"],
    ["skill_target", "Skill target"],
    ["max_skills_per_heading", "Skills per heading"],
    ["min_course_number", "Minimum course number"],
  ] as const;
</script>

<div class="stack">
  <div class="fields">
    <label>Section title<input required bind:value={section.title} /></label>
    <label>
      Order within section<select bind:value={section.order}>
        <option value="">Default</option><option value="name">
          Name
        </option><option value="rank">Relevance</option><option value="date">
          Date
        </option>
      </select>
    </label>
  </div>
  <label>
    <input type="checkbox" bind:checked={section.hidden} />Hide section
  </label>
  <label
    ><input type="checkbox" bind:checked={section.manual_only} />Choose content
    manually</label
  >
  <details>
    <summary>Selection rules</summary>
    <details>
      <summary>Entry types · {section.sources.map((key) => types.get(key) ?? key).join(", ") || "None selected"}</summary>
      <div class="types">
        {#each types as [key, title]}
          <label>
            <input type="checkbox" checked={section.sources.includes(key)}
              onchange={(e) => setSources(e.currentTarget.checked
                ? [...section.sources, key]
                : section.sources.filter((value) => value !== key))} />
            {title}
          </label>
        {/each}
      </div>
      <label>Specific custom types
        <input placeholder="Separate names with commas"
          value={section.sources.filter((key) => !types.has(key)).join(", ")}
          onchange={(e) => setSources([
            ...section.sources.filter((key) => types.has(key)),
            ...split(e.currentTarget.value),
          ])} />
      </label>
    </details>
    <div class="fields">
      {#each ["tags", "exclude_tags"] as key}
        <label>
          {key === "tags" ? "Include tags" : "Exclude tags"}
          <input
            value={section[key as "tags" | "exclude_tags"].join(", ")}
            onchange={(e) => (section[key as "tags" | "exclude_tags"] = split(e.currentTarget.value))}
          />
        </label>
      {/each}
      {#if section.sources.includes("skill")}
        <label>
          <input type="checkbox" bind:checked={section.linked_only} />Only
          skills linked to evidence
        </label>
      {/if}
      {#each caps as [key, title]}
        {#if key === "min_course_number" ? section.sources.includes("class") : key.includes("skill") ? section.sources.includes("skill") : true}
          <label>
            {title}<input
              type="number"
              min="0"
              step="1"
              placeholder="Unset"
              value={section[key] ?? ""}
              oninput={(e) =>
                (section[key] =
                  e.currentTarget.value === ""
                    ? null
                    : e.currentTarget.valueAsNumber)}
            />
          </label>
        {/if}
      {/each}
    </div>
  </details>
</div>

<style>
  .types {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr));
    gap: 0.45rem;
    margin-block: 0.75rem;
  }
  summary {
    overflow-wrap: anywhere;
  }
</style>
