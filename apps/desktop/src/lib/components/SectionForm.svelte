<script lang="ts">
  import { type Section, split } from "$lib/api";
  let { section = $bindable() }: { section: Section } = $props();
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
      Order<select bind:value={section.order}>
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
    <summary>Sources, filters and limits</summary>
    <div class="fields">
      {#each ["sources", "tags", "exclude_tags"] as key}
        <label>
          {key === "sources"
            ? "Source kinds"
            : key === "tags"
              ? "Include tags"
              : "Exclude tags"}
          <input
            value={section[key as "sources" | "tags" | "exclude_tags"].join(
              ", ",
            )}
            onchange={(e) => {
              const values = split(e.currentTarget.value);
              section[key as "sources" | "tags" | "exclude_tags"] = values;
              if (key === "sources" && !values.includes("skill")) {
                section.linked_only = false;
                section.skill_target = null;
                section.max_skills_per_heading = null;
              }
              if (key === "sources" && !values.includes("class"))
                section.min_course_number = null;
            }}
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
