<script lang="ts">
  import type { Preview, Issue, Params } from "$lib/api";
  import { fieldLabel } from "$lib/text";
  import { ask } from "$lib/changes.svelte";
  let {
    view,
    ack,
    edit,
    open,
  }: {
    view: Preview;
    ack: (ids: string[]) => void;
    edit: (e: Params) => void;
    open: (id: string) => void;
  } = $props();
  const eligible = (issues: Issue[]) =>
    issues
      .filter((i) => i.allowed_actions.includes("acknowledge"))
      .map((i) => i.id);
  const rows = $derived(
    view.document.sections.flatMap((s) =>
      s.placements.flatMap((p) => [p, ...p.children]),
    ),
  );
  const titles: Record<string, string> = {
    contact_changed: "Contact changed",
    missing_source: "Source missing",
    excluded_source: "Source excluded",
    page_overflow: "Over page target",
    library_unavailable: "Library unavailable",
    link_check_failed: "Link unavailable",
    omitted_required_skill: "Required skill omitted",
    hidden_fields: "Private Library fields",
  };
  function display(value: unknown): string {
    if (value == null || value === "") return "Empty";
    if (typeof value === "object")
      return Object.values(value)
        .map(display)
        .filter((v) => v && v !== "Empty")
        .join(" · ");
    return String(value);
  }
  async function remove(id: string) {
    const children = rows.find((p) => p.id === id)?.children ?? [];
    if (
      children.length &&
      !(await ask(
        "Remove this entry and these items from this résumé?\n" +
          children.map((p) => p.fields.name || p.fields.text).join("\n"),
      ))
    )
      return;
    edit({ op: "remove_placement", placement_id: id });
  }
</script>

{#snippet items(issues: Issue[])}
  {#each issues as issue (issue.id)}
    {@const id = issue.placement_id}
    {@const item = rows.find((p) => p.id === id)}
    <article class="stack">
      <strong
        >{titles[issue.code] ??
          item?.fields.title ??
          item?.fields.name ??
          "Wording"}{#if issue.code !== "hidden_fields" && !["source", "text", "page_target", "skills"].includes(issue.field)}
          · {fieldLabel(issue.field)}{/if}</strong
      >
      {#if issue.code === "page_overflow"}<p>
          {issue.draft} pages · target {issue.library}
        </p>
      {:else if issue.code === "omitted_required_skill"}<p>
          {issue.source_name || "Skill no longer in the Library"}
        </p>
      {:else if issue.code === "link_check_failed"}<p>
          {display(issue.draft)} · {display(issue.library)}
        </p>
      {:else if issue.code === "hidden_fields"}<p>
          {display(issue.draft)}
        </p>
        <p>{display(issue.library)}</p>
      {:else if issue.field === "source"}<p>{display(issue.draft)}</p>
      {:else}<div>
          <small>Résumé</small>
          <p>{display(issue.draft)}</p>
        </div>
        <div>
          <small>Library</small>
          <p>{display(issue.library)}</p>
        </div>{/if}
      {#if id || issue.source_id}<details>
          <summary>Details</summary>
          {#if id}<p>Item · {id}</p>{/if}
          {#if issue.source_id}<p>Library ID · {issue.source_id}</p>{/if}
        </details>{/if}
      <div class="row">
        {#if issue.allowed_actions.includes("acknowledge")}<button
            onclick={() => ack([issue.id])}>Keep résumé</button
          >{/if}
        {#if issue.allowed_actions.includes("use_library")}<button
            onclick={() =>
              edit({
                op: "use_library",
                placement_id: id,
                field: issue.field,
                expected_issue_id: issue.id,
              })}>Use Library</button
          >{/if}
        {#if id && item && issue.allowed_actions.includes("remove_placement")}<button
            class="danger"
            onclick={() => remove(id)}>Remove from résumé</button
          >{/if}
        {#if id && issue.allowed_actions.includes("edit")}<button
            onclick={() => open(id)}
            >{issue.field !== "links" && !issue.field.startsWith("links.")
              ? "Edit"
              : "Edit link"}</button
          >{/if}
      </div>
    </article>
  {/each}
  {#if eligible(issues).length > 1}<button onclick={() => ack(eligible(issues))}
      >Keep all eligible résumé values ({eligible(issues).length})</button
    >{/if}
{/snippet}
{#if !view.document.contact_baseline}<small
    >This draft has no saved contact baseline. Check contact details manually.</small
  >{/if}
{#if view.warnings.length}<h3>Warnings ({view.warnings.length})</h3>
  {@render items(view.warnings)}{/if}
{#if view.differences.length}<h3>
    Library differences ({view.differences.length})
  </h3>
  {@render items(view.differences)}
{:else if !view.warnings.length}<p>No differences found.</p>{/if}

<style>
  article {
    border-top: 1px solid var(--line);
    padding-top: 0.8rem;
    gap: 0.5rem;
  }
  p {
    overflow-wrap: anywhere;
  }
  small,
  details {
    color: var(--ink-muted);
  }
</style>
